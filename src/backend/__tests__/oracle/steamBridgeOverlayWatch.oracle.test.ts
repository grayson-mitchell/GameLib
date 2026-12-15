/**
 * The overlay attach watch oracle (Phase 97.2-03, D-13): the `overlay_watch` golden family the Rust
 * `overlay::attach_watch` module is held to (record before port, 95 D-03). It drives the real `findOverlayAttach`,
 * `macSteamConsoleLogPath` and `watchOverlayAttach` (`overlayAttachWatch.ts`). Nothing reads a file and no real timer runs:
 * the watch's `WatchDeps` are injected (a scripted `readTail`, a virtual clock for `now` and `setTimeout`, a capturing
 * `log`, a real abort registry), so each recorded sequence is deterministic and takes no wall time. `withSteamBridgeOracleProfile`
 * pins `TZ=UTC`, so the log stamps read as UTC, and the Rust replay's zone is UTC too (the bottled monitor's convention).
 *
 * A step records `{ op, input, result }`:
 * - `find_overlay_attach`: `input` is `{ tail, launchStartedAt, gamePid? }`, `result` is `null` or `{ overlayPid, gamePid,
 *   line }`;
 * - `mac_steam_console_log_path`: `input` is `{ userHome }`, `result` is the path;
 * - `watch_overlay_attach`: `input` is `{ appId, launchStartedAt, gamePid?, timeoutMs?, tails, rest, abortAfterRead? }`:
 *   read `n` answers `tails[n - 1]` (`rest` once `tails` runs out), and read `abortAfterRead` aborts the watch's registry
 *   from inside the read. `result` is `{ outcome, readsAtMs, maxBytes, logs }`: `outcome` is the watch's own answer
 *   (`attached`, `aborted?`, `match?`, `elapsedMs?`), `readsAtMs` the virtual time of each read, `maxBytes` the tail size
 *   each read asked for, `logs` every line the watch logged.
 *
 * The one delta (`overlay_watch/deltas.json`, mirrored by `DELTAS` in the Rust replay):
 * - `raw-line` (RESEARCH delta 1, T-28-04): the TypeScript kept the matched console line (`match.line`, control characters
 *   dropped, 512 characters) and logged it after the pids. The line carries `/Users/<name>/...`; the Rust keeps and logs
 *   neither. Every case that records a match carries it: the replay compares the pids, the elapsed time and the log line
 *   up to `after <ms>ms`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import {
  findOverlayAttach,
  macSteamConsoleLogPath,
  watchOverlayAttach
} from 'backend/storeManagers/steam/bridge/overlay/overlayAttachWatch'
import { createAbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import {
  GOLDEN_ROOT,
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordDelta,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'overlay_watch'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const OVERLAY_WATCH_FLOOR = 51

const ID = (name: string): string => `${FAMILY}--${name}`

type DeltaKind = 'raw-line'

const DELTA_REASONS: Record<DeltaKind, string> = {
  'raw-line':
    "RESEARCH delta 1 (T-28-04). The recorded TypeScript kept the matched Mac Steam console line (`match.line`, control characters dropped, at most 512 characters) and its watch logged that line after the pids. The line carries `/Users/<name>/Library/...`, the operator's home. The Rust `find_overlay_attach` answers the two pids and nothing else, and `watch_overlay_attach` logs `overlay attach: attached gameoverlayui pid=<n> game pid=<n> after <ms>ms`, ending there. The replay compares the pids, the elapsed time and the log line up to `after <ms>ms` (the recorded line with its `: <line>` tail removed); the answer, the read times and every other line are the recorded ones."
}

/** The launch time every case works from: 2026-12-14 09:00:10 UTC. */
const LAUNCH = Date.UTC(2026, 11, 14, 9, 0, 10)

const pad = (n: number): string => String(n).padStart(2, '0')

/** `[YYYY-MM-DD HH:MM:SS]` of `ms`, in UTC (the pinned zone). */
const stamp = (ms: number): string => {
  const d = new Date(ms)
  return `[${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())}]`
}

/** A synthetic home, never the profile's: a recorded path must not hold a real one. */
const STEAM_BIN =
  '/h/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS'

/** A real-shaped attach line, stamped `ms`. */
const attach = (
  ms: number,
  overlayPid: number | string = 41644,
  gamePid: number | string = 41590,
  dir: string = STEAM_BIN
): string =>
  `${stamp(ms)} GameOverlay: started '${dir}/gameoverlayui' (pid ${overlayPid}) for game process ${gamePid}`

const NOISE = `${stamp(LAUNCH)} Steam Runtime: nothing to see here`

interface FindInput {
  tail: string
  launchStartedAt: number
  gamePid?: number
}

interface WatchInput {
  appId: string
  launchStartedAt: number
  gamePid?: number
  timeoutMs?: number
  /** Read `n` answers `tails[n - 1]`. */
  tails: string[]
  /** What a read past `tails` answers. */
  rest: string
  /** The read that aborts the watch from inside itself. */
  abortAfterRead?: number
}

interface Ctx {
  find(input: FindInput): void
  consolePath(userHome: string): void
  watch(input: WatchInput): Promise<void>
}

interface WatchCase {
  id: string
  /** Set on a case whose recording holds a matched line. */
  delta?: DeltaKind
  run: (c: Ctx) => Promise<void>
}

const find = (
  id: string,
  inputs: FindInput[],
  delta?: DeltaKind
): WatchCase => ({
  id: ID(id),
  delta,
  run: (c) => {
    for (const input of inputs) c.find(input)
    return Promise.resolve()
  }
})

const at = (tail: string, gamePid?: number): FindInput => ({
  tail,
  launchStartedAt: LAUNCH,
  ...(gamePid === undefined ? {} : { gamePid })
})

const APP = '620'

const watchOf = (
  over: Partial<WatchInput> & { tails: string[] }
): WatchInput => ({
  appId: APP,
  launchStartedAt: LAUNCH,
  rest: '',
  ...over
})

const watchCase = (
  id: string,
  inputs: WatchInput[],
  delta?: DeltaKind
): WatchCase => ({
  id: ID(id),
  delta,
  run: async (c) => {
    for (const input of inputs) await c.watch(input)
  }
})

/** `n` empty reads then `line`. */
const emptyThen = (n: number, line: string): string[] => [
  ...Array.from({ length: n }, () => ''),
  line
]

const LINE_AFTER = attach(LAUNCH + 2000)

const FIND_CASES: WatchCase[] = [
  // ----- findOverlayAttach: the tracer, then the cutoff -------------------------------------------
  find(
    'find-one-line-after-the-cutoff',
    [
      at(
        [
          'a line with no stamp at all',
          attach(LAUNCH - 60_000),
          LINE_AFTER
        ].join('\n')
      )
    ],
    'raw-line'
  ),
  find(
    'find-a-line-exactly-at-the-cutoff-counts',
    [
      at(attach(LAUNCH - 5000)),
      { ...at(attach(LAUNCH - 5000)), launchStartedAt: LAUNCH }
    ],
    'raw-line'
  ),
  find('find-a-line-one-millisecond-before-the-cutoff-is-out', [
    { tail: attach(LAUNCH - 5000), launchStartedAt: LAUNCH + 1 },
    { tail: attach(LAUNCH - 6000), launchStartedAt: LAUNCH }
  ]),
  find(
    'find-a-line-after-the-launch-counts',
    [
      at(attach(LAUNCH)),
      at(attach(LAUNCH + 1000)),
      at(attach(LAUNCH + 3_600_000))
    ],
    'raw-line'
  ),
  find('find-an-empty-tail-and-noise-find-nothing', [
    at(''),
    at('\n'),
    at('\n\n\n'),
    at(NOISE),
    at([NOISE, NOISE].join('\n'))
  ]),

  // ----- the game_pid preference and the first-line-wins rule (Pitfall 8) -------------------------
  find(
    'find-without-a-game-pid-the-first-line-wins',
    [
      at([attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n')),
      at([attach(LAUNCH, 2, 222), attach(LAUNCH, 1, 111)].join('\n'))
    ],
    'raw-line'
  ),
  find(
    'find-with-a-game-pid-the-matching-line-wins',
    [
      at([attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n'), 222),
      at([attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n'), 111),
      at(
        [
          attach(LAUNCH, 1, 111),
          attach(LAUNCH, 2, 222),
          attach(LAUNCH, 3, 222)
        ].join('\n'),
        222
      )
    ],
    'raw-line'
  ),
  find(
    'find-a-game-pid-that-no-line-names-falls-back-to-the-first-line',
    [
      at([attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n'), 999),
      at(attach(LAUNCH, 5, 6), 0)
    ],
    'raw-line'
  ),
  find(
    'find-a-stale-line-never-wins-the-game-pid-preference',
    [
      at(
        [attach(LAUNCH - 60_000, 1, 222), attach(LAUNCH, 2, 111)].join('\n'),
        222
      )
    ],
    'raw-line'
  ),

  // ----- the path -----------------------------------------------------------------------------------
  find(
    'find-a-path-of-1024-characters-counts',
    [
      at(attach(LAUNCH, 7, 8, 'a'.repeat(1024))),
      at(attach(LAUNCH, 7, 8, `/${'b'.repeat(1023)}`))
    ],
    'raw-line'
  ),
  find('find-a-path-of-1025-characters-is-out', [
    at(attach(LAUNCH, 7, 8, 'a'.repeat(1025))),
    at(attach(LAUNCH, 7, 8, `/${'b'.repeat(1024)}`))
  ]),
  find(
    'find-a-short-path-counts-and-an-empty-one-does-not',
    [at(attach(LAUNCH, 7, 8, 'x')), at(attach(LAUNCH, 7, 8, '/'))],
    'raw-line'
  ),
  find('find-an-empty-path-is-out', [
    at(
      `${stamp(LAUNCH)} GameOverlay: started '/gameoverlayui' (pid 7) for game process 8`
    )
  ]),
  find(
    'find-the-path-length-counts-utf16-units',
    [
      // 512 four-byte characters are 1024 UTF-16 units: in. 513 are 1026: out.
      at(attach(LAUNCH, 7, 8, '\u{1F3AE}'.repeat(512))),
      at(attach(LAUNCH, 7, 8, 'café über/Games')),
      at(attach(LAUNCH, 7, 8, 'é'.repeat(1024)))
    ],
    'raw-line'
  ),
  find('find-a-path-over-1024-utf16-units-is-out', [
    at(attach(LAUNCH, 7, 8, '\u{1F3AE}'.repeat(513))),
    at(attach(LAUNCH, 7, 8, 'é'.repeat(1025)))
  ]),
  find('find-a-quote-in-the-path-is-out', [
    at(attach(LAUNCH, 7, 8, `${STEAM_BIN}/it's here`)),
    at(attach(LAUNCH, 7, 8, "'"))
  ]),
  find(
    'find-a-path-that-ends-in-gameoverlayui-inside-it-still-matches',
    [at(attach(LAUNCH, 7, 8, '/x/gameoverlayui/y'))],
    'raw-line'
  ),
  find(
    'find-a-path-with-spaces-and-control-characters-matches',
    [
      at(attach(LAUNCH, 7, 8, '/h/with space/and\ttab')),
      at(attach(LAUNCH, 7, 8, '/h/bell\u0007/esc\u001b/del\u007f'))
    ],
    'raw-line'
  ),
  find('find-the-wrong-binary-name-is-out', [
    at(attach(LAUNCH).replace('/gameoverlayui', '/other')),
    at(attach(LAUNCH).replace('/gameoverlayui', '/gameoverlayuiX')),
    at(attach(LAUNCH).replace('/gameoverlayui', 'gameoverlayui')),
    at(attach(LAUNCH).replace('/gameoverlayui', '/GameOverlayUI'))
  ]),

  // ----- the pids -----------------------------------------------------------------------------------
  find(
    'find-a-pid-of-ten-digits-counts',
    [
      at(attach(LAUNCH, '1234567890', 9)),
      at(attach(LAUNCH, 9, '9999999999')),
      at(attach(LAUNCH, '0000000001', '0000000002'))
    ],
    'raw-line'
  ),
  find('find-a-pid-of-eleven-digits-is-out', [
    at(attach(LAUNCH, '12345678901', 9)),
    at(attach(LAUNCH, 9, '12345678901'))
  ]),
  find('find-a-pid-that-is-not-ascii-digits-is-out', [
    at(attach(LAUNCH, 'abc', 9)),
    at(attach(LAUNCH, 9, 'abc')),
    at(attach(LAUNCH, '１２', 9)),
    at(attach(LAUNCH, '-5', 9)),
    at(attach(LAUNCH, '1.5', 9)),
    at(attach(LAUNCH, '', 9)),
    at(attach(LAUNCH, 9, ''))
  ]),

  // ----- the rest of the line's shape ---------------------------------------------------------------
  find('find-a-line-with-a-different-shape-is-out', [
    at(attach(LAUNCH).replace(' (pid 41644)', '')),
    at(attach(LAUNCH).replace(' for game process 41590', '')),
    at(attach(LAUNCH).replace('GameOverlay: started', 'GameOverlay:  started')),
    at(attach(LAUNCH).replace('GameOverlay: started', 'GameOverlay: stopped')),
    at(attach(LAUNCH).replace('] GameOverlay', ']GameOverlay')),
    at(attach(LAUNCH).replace('] GameOverlay', ']  GameOverlay')),
    at(attach(LAUNCH).replace('GameOverlay:', 'gameoverlay:')),
    at(`${attach(LAUNCH)} extra`),
    at(`${attach(LAUNCH)} `),
    at(`${attach(LAUNCH)}.`),
    at(
      attach(LAUNCH)
        .replace("started '", 'started "')
        .replace("/gameoverlayui'", '/gameoverlayui"')
    )
  ]),
  find(
    'find-one-trailing-carriage-return-counts',
    [
      at(`${attach(LAUNCH)}\r`),
      at(`${NOISE}\r\n${attach(LAUNCH)}\r\n`),
      at(`${attach(LAUNCH)}\r\n${attach(LAUNCH, 2, 3)}\r`)
    ],
    'raw-line'
  ),
  find('find-two-trailing-carriage-returns-do-not', [
    at(`${attach(LAUNCH)}\r\r`),
    at(`${attach(LAUNCH)}\r \r`)
  ]),
  find('find-a-carriage-return-inside-the-line-does-not-count', [
    at(attach(LAUNCH).replace(' (pid', '\r (pid'))
  ]),
  find(
    'find-a-line-with-a-stamp-and-no-attach-between-two-that-have-one',
    [
      at(
        [
          attach(LAUNCH - 100_000, 1, 1),
          NOISE,
          attach(LAUNCH + 500, 2, 2),
          NOISE
        ].join('\n')
      )
    ],
    'raw-line'
  ),
  find('find-a-line-with-no-stamp-never-counts', [
    at(attach(LAUNCH).slice('[2026-12-14 09:00:10]'.length)),
    at(attach(LAUNCH).replace('[', '(').replace(']', ')')),
    at(attach(LAUNCH).replace('2026-12-14', '2026-12-1')),
    at(attach(LAUNCH).replace('2026-12-14 09:00:10', '2026/12/14 09:00:10')),
    at(attach(LAUNCH).replace('09:00:10', '09:00')),
    at(` ${attach(LAUNCH)}`),
    at(attach(LAUNCH).replace('[2026', '[ 2026'))
  ]),
  find(
    'find-a-stamp-can-be-in-any-year-before-the-cutoff-or-after',
    [
      at(attach(Date.UTC(2025, 11, 14, 9, 0, 10))),
      at(attach(Date.UTC(2027, 0, 1, 0, 0, 0))),
      at(attach(Date.UTC(2026, 11, 14, 23, 59, 59)))
    ],
    'raw-line'
  ),
  find(
    'find-a-launch-time-between-two-seconds-uses-the-exact-cutoff',
    [
      { tail: attach(LAUNCH - 4000), launchStartedAt: LAUNCH + 999 },
      { tail: attach(LAUNCH - 4000), launchStartedAt: LAUNCH + 1000 },
      { tail: attach(LAUNCH - 4000), launchStartedAt: LAUNCH + 1001 }
    ],
    'raw-line'
  ),

  // ----- the console log's path ---------------------------------------------------------------------
  {
    id: ID('console-log-path-under-the-user-home'),
    run: (c) => {
      c.consolePath('/h')
      c.consolePath('/h/with space')
      c.consolePath('/h/trailing/')
      return Promise.resolve()
    }
  }
]

const WATCH_CASES: WatchCase[] = [
  // ----- watchOverlayAttach -------------------------------------------------------------------------
  watchCase(
    'watch-attached-at-read-1-after-0ms',
    [watchOf({ tails: [LINE_AFTER] })],
    'raw-line'
  ),
  watchCase(
    'watch-attached-at-read-4-after-3000ms',
    [watchOf({ tails: emptyThen(3, LINE_AFTER) })],
    'raw-line'
  ),
  watchCase('watch-never-attached-reads-ten-times-in-ten-seconds', [
    watchOf({ tails: [] }),
    watchOf({ tails: [NOISE, '', NOISE] })
  ]),
  watchCase(
    'watch-attached-on-the-last-of-ten-reads',
    [watchOf({ tails: emptyThen(9, LINE_AFTER) })],
    'raw-line'
  ),
  watchCase('watch-attached-at-read-11-is-never-read', [
    watchOf({ tails: emptyThen(10, LINE_AFTER) })
  ]),
  watchCase('watch-drm-timeout-reads-thirty-times', [
    watchOf({ tails: [], timeoutMs: 30_000 })
  ]),
  watchCase(
    'watch-drm-timeout-attached-at-read-14-after-13000ms',
    [watchOf({ tails: emptyThen(13, LINE_AFTER), timeoutMs: 30_000 })],
    'raw-line'
  ),
  watchCase('watch-a-timeout-of-0-clamps-to-one-read', [
    watchOf({ tails: [], timeoutMs: 0 }),
    watchOf({ tails: [], timeoutMs: 999 }),
    watchOf({ tails: [], timeoutMs: 1000 })
  ]),
  watchCase(
    'watch-a-timeout-of-0-still-answers-on-its-one-read',
    [watchOf({ tails: [LINE_AFTER], timeoutMs: 0 })],
    'raw-line'
  ),
  watchCase('watch-a-timeout-of-120000-clamps-to-sixty-reads', [
    watchOf({ tails: [], timeoutMs: 120_000 }),
    watchOf({ tails: [], timeoutMs: 60_001 })
  ]),
  watchCase('watch-a-timeout-between-seconds-rounds-the-words-up-the-reads', [
    watchOf({ tails: [], timeoutMs: 2500 }),
    watchOf({ tails: [], timeoutMs: 1001 }),
    watchOf({ tails: [], timeoutMs: 1500 }),
    watchOf({ tails: [], timeoutMs: 3499 })
  ]),
  watchCase(
    'watch-attached-on-the-last-read-of-a-short-timeout',
    [
      watchOf({ tails: emptyThen(2, LINE_AFTER), timeoutMs: 3000 }),
      watchOf({ tails: emptyThen(3, LINE_AFTER), timeoutMs: 3000 })
    ],
    'raw-line'
  ),
  watchCase(
    'watch-a-stale-line-is-ignored-until-a-fresh-one-lands',
    [
      watchOf({
        tails: [
          attach(LAUNCH - 60_000),
          attach(LAUNCH - 60_000),
          `${attach(LAUNCH - 60_000)}\n${attach(LAUNCH + 2500, 5, 6)}`
        ]
      })
    ],
    'raw-line'
  ),
  watchCase(
    'watch-prefers-the-line-of-the-game-pid',
    [
      watchOf({
        gamePid: 222,
        tails: [[attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n')]
      }),
      watchOf({
        tails: [[attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n')]
      }),
      watchOf({
        gamePid: 999,
        tails: [[attach(LAUNCH, 1, 111), attach(LAUNCH, 2, 222)].join('\n')]
      })
    ],
    'raw-line'
  ),
  watchCase(
    'watch-a-tail-that-keeps-growing-answers-the-first-matching-read',
    [
      watchOf({
        tails: ['', attach(LAUNCH, 1, 11)],
        rest: [attach(LAUNCH, 1, 11), attach(LAUNCH, 2, 22)].join('\n')
      })
    ],
    'raw-line'
  ),
  watchCase('watch-an-abort-during-read-2-ends-it-without-a-line', [
    watchOf({ tails: [], abortAfterRead: 2 }),
    watchOf({ tails: [], timeoutMs: 30_000, abortAfterRead: 5 })
  ]),
  watchCase('watch-an-abort-during-the-matching-read-is-still-aborted', [
    watchOf({ tails: emptyThen(1, LINE_AFTER), abortAfterRead: 2 })
  ]),
  watchCase('watch-an-abort-during-read-1-ends-it-at-once', [
    watchOf({ tails: [LINE_AFTER], abortAfterRead: 1 })
  ]),
  watchCase('watch-a-bad-app-id-reads-nothing', [
    watchOf({ appId: '', tails: [LINE_AFTER] }),
    watchOf({ appId: 'abc', tails: [LINE_AFTER] }),
    watchOf({ appId: '12345678901', tails: [LINE_AFTER] }),
    watchOf({ appId: '6 2', tails: [LINE_AFTER] }),
    watchOf({ appId: '-1', tails: [LINE_AFTER] }),
    watchOf({ appId: '620\n', tails: [LINE_AFTER] }),
    watchOf({ appId: '６２', tails: [LINE_AFTER] })
  ]),
  watchCase(
    'watch-an-app-id-of-ten-digits-is-fine',
    [watchOf({ appId: '1234567890', tails: [LINE_AFTER] })],
    'raw-line'
  )
]

const CASES: WatchCase[] = [...FIND_CASES, ...WATCH_CASES]

const CASE_IDS = CASES.map((c) => c.id)

const DELTAS: Record<string, string> = Object.fromEntries(
  CASES.filter((c) => c.delta !== undefined).map((c) => [
    c.id,
    DELTA_REASONS[c.delta as DeltaKind]
  ])
)

/** The virtual time of one watch: `setTimeout` and `now` over a clock the test advances by hand. */
function virtualClock() {
  let nowMs = 0
  let seq = 0
  const timers = new Map<number, { at: number; fn: () => void }>()
  return {
    now: (): number => nowMs,
    setTimeout: (fn: () => void, ms: number) => {
      const id = ++seq
      timers.set(id, { at: nowMs + ms, fn })
      return { id, unref: (): void => undefined }
    },
    clearTimeout: (handle: unknown): void => {
      timers.delete((handle as { id: number }).id)
    },
    /** Runs the watch to its answer: let the promises settle, then fire the earliest timer, until it is answered. */
    async settle(done: () => boolean): Promise<void> {
      for (let guard = 0; guard < 10_000; guard += 1) {
        await new Promise<void>((resolve) => setImmediate(resolve))
        if (done()) return
        const next = [...timers.entries()].sort(
          ([ia, a], [ib, b]) => a.at - b.at || ia - ib
        )[0]
        if (!next) throw new Error('the watch is waiting on nothing')
        timers.delete(next[0])
        nowMs = next[1].at
        next[1].fn()
      }
      throw new Error('the watch never answered')
    }
  }
}

const CONSOLE_LOG = `${STEAM_BIN}/../../../logs/console_log.txt`

async function runWatch(input: WatchInput): Promise<unknown> {
  const clock = virtualClock()
  const aborts = createAbortRegistry()
  const readsAtMs: number[] = []
  const maxBytes: number[] = []
  const logs: string[] = []
  const deps = {
    aborts,
    readTail: (_path: string, max?: number): Promise<string> => {
      readsAtMs.push(clock.now())
      maxBytes.push(max ?? -1)
      const n = readsAtMs.length
      if (input.abortAfterRead === n) aborts.abortAll()
      return Promise.resolve(input.tails[n - 1] ?? input.rest)
    },
    now: clock.now,
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
    log: (message: string): void => {
      logs.push(message)
    }
  }
  let outcome: unknown
  let answered = false
  const run = watchOverlayAttach(
    {
      appId: input.appId,
      consoleLogPath: CONSOLE_LOG,
      launchStartedAt: input.launchStartedAt,
      ...(input.gamePid === undefined ? {} : { gamePid: input.gamePid }),
      ...(input.timeoutMs === undefined ? {} : { timeoutMs: input.timeoutMs })
    },
    deps
  ).then((r) => {
    outcome = r
    answered = true
  })
  await clock.settle(() => answered)
  await run
  return { outcome, readsAtMs, maxBytes, logs }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: WatchCase
): Promise<GoldenStep[]> {
  const steps: GoldenStep[] = []
  const pending: Promise<void>[] = []
  const c: Ctx = {
    find: (input) => {
      const found = findOverlayAttach(
        input.tail,
        input.launchStartedAt,
        input.gamePid
      )
      steps.push(recordStep(p, 'find_overlay_attach', input, found))
    },
    consolePath: (userHome) => {
      steps.push(
        recordStep(
          p,
          'mac_steam_console_log_path',
          { userHome },
          macSteamConsoleLogPath(userHome)
        )
      )
    },
    watch: async (input) => {
      const result = await runWatch(input)
      steps.push(recordStep(p, 'watch_overlay_attach', input, result))
    }
  }
  await def.run(c)
  await Promise.all(pending)
  return steps
}

const TAG: GateTag = 'none'

/** Whether a recorded step carries a matched console line. */
const carriesLine = (step: GoldenStep): boolean => {
  const r = step.result as {
    line?: unknown
    outcome?: { match?: { line?: unknown } }
  } | null
  return (
    typeof r?.line === 'string' || typeof r?.outcome?.match?.line === 'string'
  )
}

describe('steam bridge oracle: overlay_watch', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      // The delta table and the recordings agree: a case holds a matched line exactly when it carries the delta.
      expect(steps.some(carriesLine)).toBe(def.delta === 'raw-line')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, OVERLAY_WATCH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OVERLAY_WATCH_FLOOR, MODE)
  })

  it('records the deltas the Rust replay is held to, and nothing else', () => {
    if (MODE === 'write') {
      for (const [id, reason] of Object.entries(DELTAS)) {
        recordDelta(FAMILY, id, reason)
      }
    }
    const file = join(GOLDEN_ROOT, FAMILY, 'deltas.json')
    if (Object.keys(DELTAS).length === 0) {
      expect(existsSync(file)).toBe(false)
      return
    }
    const sorted = Object.fromEntries(
      Object.entries(DELTAS).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual(sorted)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OVERLAY_WATCH_FLOOR)
  })
})
