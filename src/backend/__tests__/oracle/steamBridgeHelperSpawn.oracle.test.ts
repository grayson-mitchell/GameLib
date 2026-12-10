/**
 * The native helper's spawn, line handling, relay and registry oracle (Phase 96-03, D-02, SC2): the
 * `helper_spawn` golden family the Rust `helper/spawn.rs`, `helper/lines.rs` and `helper/registry.rs`
 * owners are held to (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `ensureHelperSpawned`, `classifyInitFlatError` and `createBridgeHelperRegistry` over a
 * scripted long-lived runner (`helperRig.ts`): no process is spawned and no socket is opened, every stream
 * is a string the case wrote. Each step records the long-lived spawn in the step's `spawns` (argv with the
 * program first, then `reply` = id, cwd, sorted env KEYS and `replaceEnv`), and its result holds the entry
 * state (port, init outcome, init error, whether the map still holds it, and whether the port and init
 * promises have settled), the `backend/logger` lines the step produced with their level, and for the
 * registry operations the kills and unregisters each handle saw.
 *
 * The census attributes helper output through the relay text, so every relay line is held as recorded:
 * `bridge helper [<appId>]: <trimmed line>`, INFO for stdout and WARN for stderr, one log line per line.
 *
 * Values bound to the machine or to a run never reach a golden (T-96-05): the registry's `spawnEnv` is a
 * fixed synthetic object (never `process.env`), the env is recorded as KEYS only, and the per-spawn secret,
 * the helper path and the state dir are `<secret>`, `<HELPER>` and `<STATE>` wherever they appear.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 */
import { BRIDGE_SECRET_ENV } from 'backend/storeManagers/steam/bridge/protocol'
import {
  classifyInitFlatError,
  ensureHelperSpawned
} from 'backend/storeManagers/steam/bridge/helperSpawn'
import {
  DEFAULT_STEAM_WAIT_SCHEDULE,
  createBridgeHelperRegistry,
  type BridgeHelperEntry
} from 'backend/storeManagers/steam/bridge/helperRegistry'
import {
  captureHelperLogs,
  createScriptedHelperRunner,
  normaliseHelperSpawn,
  peekSettled,
  runChunkTimeline,
  scrubHelperText,
  type HelperSpawnRecord,
  type ScriptedHelperHandle,
  type TimelineItem
} from 'backend/testUtils/steamBridgeOracle/helperRig'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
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

// Only the fixed synthetic state dir is faked; every other `mkdirSync` (the harness's fake HOME) is real.
const mockMkdirCalls: Array<{
  path: string
  recursive: boolean
  mode: string | null
}> = []
jest.mock('node:fs', () => {
  const actual = jest.requireActual<typeof import('node:fs')>('node:fs')
  return {
    ...actual,
    mkdirSync: (path: unknown, options: unknown) => {
      if (typeof path === 'string' && path.startsWith('/fixed/')) {
        const o = (options ?? {}) as { recursive?: boolean; mode?: number }
        mockMkdirCalls.push({
          path,
          recursive: o.recursive === true,
          mode: typeof o.mode === 'number' ? `0${o.mode.toString(8)}` : null
        })
        return undefined
      }
      return (actual.mkdirSync as (p: unknown, o: unknown) => unknown)(
        path,
        options
      )
    }
  }
})

const FAMILY = 'helper_spawn'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const HELPER_SPAWN_FLOOR = 35

const HELPER_PATH = '/fixed/bin/steam-bridge-helper'
const STATE_DIR = '/fixed/state/steam-bridge'
const PINNED_DYLIB = '/fixed/pin/libsteam_api.dylib'

const A = '206060'
const B = '1245620'
const STAMP = '[2026-10-17T00:00:00Z]'

/** The helper's own stderr lines, byte for byte (bridge_helper.c's `logts` format). */
const listen = (port: number, appId = A, mode = 'full'): string =>
  `${STAMP} LISTEN 127.0.0.1:${port} appid=${appId} mode=${mode}\n`
const ready = (init: string, appId = A): string =>
  `${STAMP} READY  init=${init} appid=${appId}\n`
const initFailed = (err: string, appId = A, newline = '\n'): string =>
  `${STAMP} INIT   InitFlat failed r=1 err=${err} appid=${appId} (is Steam running + signed in?) -- serving ...${newline}`

const STEAM_NOT_RUNNING = 'Could not determine Steam client install directory'
const NOT_SIGNED_IN = 'ConnectToGlobalUser failed'

const err = (chunk: string): TimelineItem => ({ pipe: 'stderr', chunk })
const out = (chunk: string): TimelineItem => ({ pipe: 'stdout', chunk })
const exitWith = (code: number | null): TimelineItem => ({
  exit: { code, signal: null }
})
const CLOSE: TimelineItem = { close: true }

type Step =
  | {
      op: 'spawn'
      appId: string
      identityOnly?: boolean
      steamApiDylib?: string | null
    }
  | { op: 'chunks'; appId: string; handle?: number; timeline: TimelineItem[] }
  | { op: 'stop'; appId: string }
  | { op: 'hasLive' }
  | { op: 'shutdownAll' }
  | { op: 'getConnection'; appId: string }
  | { op: 'classifyInitFlatError' }

interface SpawnCase {
  id: string
  tag: GateTag
  steps: Step[]
}

const ID = (name: string): string => `helper_spawn--${name}`

const spawn = (
  appId: string,
  options: { identityOnly?: boolean; steamApiDylib?: string | null } = {}
): Step => ({ op: 'spawn', appId, ...options })
const chunks = (
  appId: string,
  timeline: TimelineItem[],
  handle?: number
): Step => ({
  op: 'chunks',
  appId,
  ...(handle === undefined ? {} : { handle }),
  timeline
})
const stop = (appId: string): Step => ({ op: 'stop', appId })

/** A spawn followed by the LISTEN and READY lines of a healthy full-mode helper. */
const healthyStart = (appId = A, port = 64321): Step[] => [
  spawn(appId),
  chunks(appId, [err(listen(port, appId))]),
  chunks(appId, [err(ready('ok', appId))])
]

const CLASSIFY_VECTORS: Array<string | null> = [
  null,
  '',
  STEAM_NOT_RUNNING,
  NOT_SIGNED_IN,
  'Something else entirely',
  `${STEAM_NOT_RUNNING} and ${NOT_SIGNED_IN}`
]

const CASES: SpawnCase[] = [
  // ---- spawns ----
  {
    id: ID('full-unpinned-listen-ready-relay'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [err(listen(64321))]),
      chunks(A, [err(ready('ok')), out('serving requests\n')])
    ]
  },
  {
    id: ID('full-pinned'),
    tag: 'none',
    steps: [
      spawn(A, { steamApiDylib: PINNED_DYLIB }),
      chunks(A, [err(listen(64321))]),
      chunks(A, [err(ready('ok'))])
    ]
  },
  {
    id: ID('identity-only'),
    tag: 'none',
    steps: [
      spawn(A, { identityOnly: true }),
      // The helper echoes the --appid it was given (480), never the registry key: a LISTEN for the real
      // appId is ignored, the one for 480 is accepted.
      chunks(A, [err(listen(64400, A, 'identity'))]),
      chunks(A, [err(listen(64400, '480', 'identity'))]),
      chunks(A, [err(ready('ok', '480'))])
    ]
  },
  {
    id: ID('live-entry-reused'),
    tag: 'none',
    steps: [
      spawn(A),
      // The live entry is returned whatever the second caller's identity-only flag: no second spawn.
      spawn(A, { identityOnly: true }),
      spawn(A)
    ]
  },
  {
    id: ID('two-appids-two-entries'),
    tag: 'two-games-at-once',
    steps: [
      spawn(A),
      spawn(B),
      chunks(A, [err(listen(64321, A))]),
      chunks(B, [err(listen(64322, B))]),
      { op: 'hasLive' }
    ]
  },
  {
    id: ID('empty-pin-string-is-unpinned'),
    tag: 'none',
    steps: [spawn(A, { steamApiDylib: '' })]
  },
  // ---- LISTEN rules ----
  {
    id: ID('listen-wrong-appid-ignored'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(listen(64321, '999'))])]
  },
  {
    id: ID('listen-port-1023-ignored'),
    tag: 'none',
    // 1023 is below the ephemeral range and is ignored; the next line, 1024, is the lowest accepted.
    steps: [
      spawn(A),
      chunks(A, [err(listen(1023))]),
      chunks(A, [err(listen(1024))])
    ]
  },
  {
    id: ID('listen-port-65536-ignored'),
    tag: 'none',
    // 65536 is past the top and is ignored; the next line, 65535, is the highest accepted.
    steps: [
      spawn(A),
      chunks(A, [err(listen(65536))]),
      chunks(A, [err(listen(65535))])
    ]
  },
  {
    id: ID('listen-split-across-chunks'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [err(`${STAMP} LISTEN 127.0.0.1:64`)]),
      chunks(A, [err(' 321 appid=206060 mode=full\n')]),
      chunks(A, [err('321 appid=206060 mode=full\n')])
    ]
  },
  {
    id: ID('listen-then-second-listen'),
    tag: 'none',
    // The entry keeps the latest port; the port promise settled with the first.
    steps: [
      spawn(A),
      chunks(A, [err(listen(64321))]),
      chunks(A, [err(listen(64322))])
    ]
  },
  // ---- READY rules ----
  {
    id: ID('ready-failed'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(ready('failed'))])]
  },
  {
    id: ID('ready-dylib-missing'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(ready('dylib-missing'))])]
  },
  {
    id: ID('ready-one-space-ignored'),
    tag: 'none',
    // The two spaces after READY are part of the grammar (logts pads the category to 6).
    steps: [
      spawn(A),
      chunks(A, [err(`${STAMP} READY init=ok appid=${A}\n`)]),
      chunks(A, [err(ready('unknown'))])
    ]
  },
  {
    id: ID('ready-before-listen'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [err(ready('ok'))]),
      chunks(A, [err(listen(64321))])
    ]
  },
  {
    id: ID('ready-wrong-appid-ignored'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(ready('ok', '999'))])]
  },
  // ---- INIT failure ----
  {
    id: ID('init-failed-steam-not-running-text'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(initFailed(STEAM_NOT_RUNNING))])]
  },
  {
    id: ID('init-failed-not-signed-in-text'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(initFailed(NOT_SIGNED_IN))])]
  },
  {
    id: ID('init-failed-other-text'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(initFailed('some other failure'))])]
  },
  {
    id: ID('init-failed-wrong-appid-ignored'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [err(initFailed(NOT_SIGNED_IN, '999'))])]
  },
  {
    id: ID('init-failed-trailing-line-flushed-after-exit'),
    tag: 'none',
    // B-WR-1: exit first (the entry leaves the map), then the unterminated INIT line, then the stdio
    // close flushes it: `initError` is set on the entry's own object though it is no longer in the map.
    steps: [
      spawn(A),
      chunks(A, [exitWith(1)]),
      chunks(A, [err(initFailed(NOT_SIGNED_IN, A, ''))]),
      chunks(A, [CLOSE])
    ]
  },
  // ---- relay ----
  {
    id: ID('relay-stdout-info-stderr-warn'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [out('from stdout\n'), err('from stderr\n')])]
  },
  {
    id: ID('relay-empty-and-whitespace-lines-skipped'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [
        out('\n   \n\t\nreal stdout\n'),
        err('\n  \nreal stderr\n \n')
      ])
    ]
  },
  {
    id: ID('relay-crlf-trimmed'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [
        out('line one\r\nline two\r\n'),
        err(listen(64321).replace('\n', '\r\n'))
      ])
    ]
  },
  {
    id: ID('relay-interleaved-stdout-stderr'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [out('a1\n'), err('b1\n'), out('a2\n'), err('b2\n')])
    ]
  },
  {
    id: ID('relay-multi-line-chunk-one-log-per-line'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [out('one\ntwo\nthree\n'), err('four\nfive\n')])
    ]
  },
  {
    id: ID('relay-unterminated-stdout-flushed-on-close'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [out('stdout tail with no newline'), err('stderr tail')]),
      chunks(A, [CLOSE])
    ]
  },
  // ---- exit and registry ----
  {
    id: ID('exit-logs-and-leaves-the-map'),
    tag: 'none',
    steps: [...healthyStart(), chunks(A, [exitWith(1)]), { op: 'hasLive' }]
  },
  {
    id: ID('exit-of-a-replaced-child-keeps-the-new-entry'),
    tag: 'none',
    // stop() drops the first entry and a second spawn takes its place; the first child's late exit must
    // not delete the second entry.
    steps: [
      spawn(A),
      stop(A),
      spawn(A),
      chunks(A, [exitWith(0)], 0),
      { op: 'hasLive' }
    ]
  },
  {
    id: ID('exit-with-no-listen-settles-port-null-and-init-false'),
    tag: 'none',
    steps: [spawn(A), chunks(A, [exitWith(2)])]
  },
  {
    id: ID('stop-kills-and-logs'),
    tag: 'none',
    steps: [...healthyStart(), stop(A), { op: 'hasLive' }]
  },
  {
    id: ID('stop-unknown-appid-is-a-no-op'),
    tag: 'none',
    steps: [stop('999'), spawn(A), stop('999'), { op: 'hasLive' }]
  },
  {
    id: ID('shutdown-all-stops-every-helper'),
    tag: 'none',
    steps: [spawn(A), spawn(B), { op: 'shutdownAll' }, { op: 'hasLive' }]
  },
  {
    id: ID('get-connection-only-with-port-and-secret'),
    tag: 'none',
    steps: [
      { op: 'getConnection', appId: A },
      spawn(A),
      { op: 'getConnection', appId: A },
      chunks(A, [err(listen(64321))]),
      { op: 'getConnection', appId: A },
      stop(A),
      { op: 'getConnection', appId: A }
    ]
  },
  // ---- the classifier ----
  {
    id: ID('classify-init-flat-error-vectors'),
    tag: 'none',
    steps: [{ op: 'classifyInitFlatError' }]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** A plain, JSON-safe copy (`undefined` becomes `null`). */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

async function runCase(
  p: SteamBridgeOracleProfile,
  def: SpawnCase
): Promise<GoldenStep[]> {
  const logs = captureHelperLogs()
  mockMkdirCalls.length = 0

  const secrets = new Set<string>()
  const scrub = <T>(value: T): T => {
    let text = JSON.stringify(value) ?? 'null'
    for (const secret of secrets) {
      text = scrubHelperText(text, {
        helperPath: HELPER_PATH,
        stateDir: STATE_DIR,
        secret
      })
    }
    text = scrubHelperText(text, {
      helperPath: HELPER_PATH,
      stateDir: STATE_DIR,
      secret: ''
    })
    return JSON.parse(text) as T
  }

  const rig = createScriptedHelperRunner((record: HelperSpawnRecord) => {
    const secret = record.env[BRIDGE_SECRET_ENV]
    if (secret) secrets.add(secret)
    const normalised = normaliseHelperSpawn(record, {
      helperPath: HELPER_PATH,
      stateDir: STATE_DIR,
      secret: secret ?? ''
    })
    p.scriptSpawn(normalised.reply)
    void p.runHelper(normalised.argv)
  })

  const registry = createBridgeHelperRegistry({
    steamWaitSchedule: DEFAULT_STEAM_WAIT_SCHEDULE,
    helperPath: () => HELPER_PATH,
    // A fixed synthetic env, never `process.env` (T-96-05).
    spawnEnv: () => ({ PATH: '/usr/bin' })
  })
  const deps = {
    runner: rig.runner,
    openExternal: { openExternal: () => Promise.resolve() },
    bridgeHelpers: registry,
    paths: { steamBridgeHelperStateDir: STATE_DIR }
  }

  // Every entry a spawn created, per appId, in spawn order.
  const entries = new Map<string, BridgeHelperEntry[]>()
  const entryOf = (appId: string, handle?: number): BridgeHelperEntry => {
    const list = entries.get(appId) ?? []
    const entry = list[handle ?? list.length - 1]
    if (!entry) throw new Error(`no spawned entry for ${appId} #${handle}`)
    return entry
  }

  const entryState = async (entry: BridgeHelperEntry) => ({
    appId: entry.appId,
    port: entry.port,
    initOutcome: entry.initOutcome,
    initError: entry.initError,
    identityOnly: entry.identityOnly,
    inMap: registry.helpers.get(entry.appId) === entry,
    portReady: await peekSettled(entry.portReady),
    initReady: await peekSettled(entry.initReady)
  })

  const takeLogs = () => scrub(logs.take())
  const takeMkdirs = () =>
    scrub(
      mockMkdirCalls.splice(0).map((c) => ({
        path: c.path,
        recursive: c.recursive,
        mode: c.mode
      }))
    )
  const handleStates = () =>
    rig.handles.map((h, index) => ({
      index,
      id: h.id,
      kills: h.kills,
      unregisters: h.unregisters()
    }))

  const steps: GoldenStep[] = []
  for (const step of def.steps) {
    switch (step.op) {
      case 'spawn': {
        const before = registry.helpers.get(step.appId)
        const options: {
          identityOnly?: boolean
          steamApiDylib?: string | null
        } = {}
        if (step.identityOnly !== undefined)
          options.identityOnly = step.identityOnly
        if (step.steamApiDylib !== undefined)
          options.steamApiDylib = step.steamApiDylib
        const entry = ensureHelperSpawned(deps, step.appId, options)
        const list = entries.get(step.appId) ?? []
        if (!list.includes(entry)) list.push(entry)
        entries.set(step.appId, list)
        const result = {
          entry: await entryState(entry),
          reusedLiveEntry: before === entry,
          spawnCount: rig.spawns.length,
          mkdirs: takeMkdirs(),
          logs: takeLogs()
        }
        steps.push(
          recordStep(
            p,
            'spawn',
            {
              appId: step.appId,
              identityOnly: step.identityOnly ?? null,
              steamApiDylib: step.steamApiDylib ?? null
            },
            result
          )
        )
        break
      }
      case 'chunks': {
        const entry = entryOf(step.appId, step.handle)
        await runChunkTimeline(
          entry.child as ScriptedHelperHandle,
          step.timeline
        )
        const held = registry.helpers.get(step.appId)
        const result = {
          entry: await entryState(entry),
          mapHoldsSpawn: held
            ? (entries.get(step.appId) ?? []).indexOf(held)
            : null,
          logs: takeLogs()
        }
        steps.push(
          recordStep(
            p,
            'chunks',
            {
              appId: step.appId,
              handle: step.handle ?? null,
              timeline: step.timeline
            },
            result
          )
        )
        break
      }
      case 'stop': {
        registry.stop(step.appId)
        steps.push(
          recordStep(
            p,
            'stop',
            { appId: step.appId },
            { handles: handleStates(), logs: takeLogs() }
          )
        )
        break
      }
      case 'shutdownAll': {
        registry.shutdownAll()
        steps.push(
          recordStep(
            p,
            'shutdownAll',
            {},
            { handles: handleStates(), logs: takeLogs() }
          )
        )
        break
      }
      case 'hasLive': {
        steps.push(recordStep(p, 'hasLive', {}, { value: registry.hasLive() }))
        break
      }
      case 'getConnection': {
        steps.push(
          recordStep(
            p,
            'getConnection',
            { appId: step.appId },
            { connection: scrub(registry.getConnection(step.appId)) }
          )
        )
        break
      }
      case 'classifyInitFlatError': {
        steps.push(
          recordStep(
            p,
            'classifyInitFlatError',
            { vectors: CLASSIFY_VECTORS },
            {
              outcomes: CLASSIFY_VECTORS.map((input) => ({
                input,
                answer: classifyInitFlatError(input)
              }))
            }
          )
        )
        break
      }
    }
  }
  // T-96-05: the secret is 64 lowercase hex, and no recorded byte holds it.
  const recorded = JSON.stringify(steps)
  for (const secret of secrets) {
    expect(secret).toMatch(/^[0-9a-f]{64}$/)
    expect(recorded).not.toContain(secret)
  }
  expect(recorded).not.toContain(STATE_DIR)
  expect(recorded).not.toContain(HELPER_PATH)
  return steps.map((s) => plain(s) as GoldenStep)
}

describe('steam bridge oracle: helper_spawn', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: def.tag, steps }),
        MODE
      )
    })
  })

  it('records the spawn adjacency, ordering and empty-line edges', () => {
    for (const id of [
      ID('two-appids-two-entries'),
      ID('live-entry-reused'),
      ID('ready-before-listen'),
      ID('listen-split-across-chunks'),
      ID('relay-interleaved-stdout-stderr'),
      ID('init-failed-trailing-line-flushed-after-exit'),
      ID('relay-empty-and-whitespace-lines-skipped'),
      ID('exit-with-no-listen-settles-port-null-and-init-false')
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_SPAWN_FLOOR)
  })
})
