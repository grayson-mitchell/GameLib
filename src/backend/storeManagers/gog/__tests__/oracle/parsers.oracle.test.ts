/**
 * The GOG progress parser oracle (92-11, D-13, D-18): the chunk-stateful `GOGGame.onInstallOrUpdateOutput` (games.ts) and the
 * resume fold it applies (`resumeProgress.ts`), recorded from the deployed TypeScript as `golden/parsers/<case>.json` in the
 * `gamelib-gog` fixtures. 92-13 replays them in Rust.
 *
 * The parser keeps state between calls (`tmpProgress`): each of its five fields is filled first-match while it is unfilled,
 * the update is emitted when all five are set, and the fields then reset. The same output cut differently therefore emits at
 * different chunks, so a line-oriented port, or one that drops a partial value, would answer differently. Every committed
 * gogdl transcript is handed to the real `profile.game(app).onInstallOrUpdateOutput` at its recorded fragmentation, and the
 * Mac download family at three more (`line`, `whole`, `split-mid-line`) and with CRLF.
 *
 * Shape: `{ family: 'parsers', case, platform, fn, app, variant, runs: [{ transcript, source, action, recipe, steps: [{ pipe,
 * text, parsed, progressUpdate?, bus?, log?, held }] }] }`.
 *   - `fn` is the function under test (`onInstallOrUpdateOutput`, or `createGogResumeBaselines` for `resume--`);
 *   - `parsed` is the exported `parseGogdlProgress(text)` for that piece (`null` when its `Progress:` line is absent);
 *   - `progressUpdate` and `bus` are the `progressUpdate` frontend message and the `progressUpdate-<app>` event the call sent
 *     (absent when it sent none); `log` is the `Progress for` line the call logged;
 *   - `held` is `game['tmpProgress']` after the call: an `undefined` field is absent, `NaN` and `Infinity` are recorded by
 *     name.
 *
 * Case ids: `progress--<transcript dir>--<variant>` (the platform is the directory's `--linux` / `--win32` suffix, macOS
 * otherwise), `carry-over--*` (one game, one runtime, several runs), `boundary--*` (inline, synthetic) and `resume--*`.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20). `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the
 * manifest; the default compares. Nothing is mocked at the module level and nothing is spawned.
 */
import * as logger from 'backend/logger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  fragment,
  listTranscriptIds,
  loadTranscript,
  syncManifest,
  withGogOracleProfile,
  writeOrCompareGolden,
  type FragmentMode,
  type FragmentPiece,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import {
  createGogResumeBaselines,
  parseGogdlProgress
} from 'backend/storeManagers/gog/resumeProgress'
import type { GogGameInfo } from 'common/types/gog'

const FAMILY = 'parsers'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const PARSERS_FLOOR = 105

const APP = '1313144493'
const TITLE = 'Capture Title'

type Action = 'installing' | 'updating'

/** One run of the parser: the pieces handed to it in order, on the game `app`. */
interface RunSpec {
  transcript: string
  source: string
  action: Action
  app?: string
  /** Done to the game's resume baseline just before the run (the install error path clears it). */
  before?: 'clear-resume-baseline'
  recipe: Record<string, unknown>
  pieces: readonly FragmentPiece[]
}

interface ParserCase {
  fn: 'onInstallOrUpdateOutput'
  /** `progress--<dir>--<variant>`, `carry-over--*` and `boundary--*`. */
  id: string
  platform: OraclePlatform
  variant: string
  runs: readonly RunSpec[]
}

/** A value as JSON keeps it: a non-finite number is its name, `undefined` fields are dropped by `JSON.stringify`. */
function jsonSafe(value: unknown): unknown {
  if (typeof value === 'number' && !Number.isFinite(value)) return String(value)
  if (Array.isArray(value)) return value.map(jsonSafe)
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        jsonSafe(v)
      ])
    )
  }
  return value
}

/** A deep copy taken at call time, so a later mutation of the same object cannot rewrite what was recorded. */
const snapshot = (value: unknown): unknown => jsonSafe(structuredClone(value))

const gameEntry = (app: string, title: string): GogGameInfo => ({
  runner: 'gog',
  app_name: app,
  title,
  art_cover: '',
  art_square: '',
  folder_name: title,
  install: { is_dlc: false },
  is_installed: false,
  canRunOffline: false
})

const platformOf = (dir: string): OraclePlatform =>
  dir.endsWith('--win32')
    ? 'win32'
    : dir.endsWith('--linux')
      ? 'linux'
      : 'darwin'

// ---------------------------------------------------------------------------------------------
// Replay
// ---------------------------------------------------------------------------------------------

async function recordCase(c: ParserCase): Promise<void> {
  const apps = new Map<string, string>([[APP, TITLE]])
  for (const run of c.runs) {
    if (run.app !== undefined && !apps.has(run.app)) {
      apps.set(run.app, `Second ${TITLE}`)
    }
  }
  const body = await withGogOracleProfile(
    (profile) => {
      profile.seedLibrary(
        [...apps].map(([app, title]) => gameEntry(app, title))
      )
      const infoLogs: string[] = []
      const logSpy = jest.spyOn(logger, 'logInfo').mockImplementation(((
        message: unknown
      ) => {
        infoLogs.push(
          Array.isArray(message) ? message.join(' ') : String(message)
        )
      }) as never)
      const busSeen: Array<{ event: string; payload: unknown }> = []
      const emitSpy = jest.spyOn(profile.deps.appRuntime.events, 'emit')
      emitSpy.mockImplementation(((event: string, payload: unknown) => {
        busSeen.push({ event, payload: snapshot(payload) })
        return true
      }) as never)
      try {
        const runs = c.runs.map((run) => {
          const app = run.app ?? APP
          const game = profile.game(app)
          if (run.before === 'clear-resume-baseline') {
            profile.deps.gogRuntime.resumeBaselines.clearResumeBaseline(app)
          }
          const steps = run.pieces.map((piece) => {
            const before = {
              emits: profile.emits.length,
              bus: busSeen.length,
              logs: infoLogs.length
            }
            game.onInstallOrUpdateOutput(run.action, piece.text)
            const sent = profile.emits
              .slice(before.emits)
              .filter((message) => message.channel === 'progressUpdate')
            const bus = busSeen.slice(before.bus)
            const log = infoLogs
              .slice(before.logs)
              .filter((line) => line.startsWith('Progress for'))
            return {
              pipe: piece.pipe,
              text: piece.text,
              parsed: snapshot(parseGogdlProgress(piece.text) ?? null),
              ...(sent.length > 0 ? { progressUpdate: sent[0]?.payload } : {}),
              ...(bus.length > 0 ? { bus: bus[0] } : {}),
              ...(log.length > 0 ? { log: log[0] } : {}),
              held: snapshot(
                (game as unknown as { tmpProgress?: unknown }).tmpProgress
              )
            }
          })
          return {
            transcript: run.transcript,
            source: run.source,
            action: run.action,
            recipe: run.recipe,
            steps
          }
        })
        return {
          family: FAMILY,
          case: c.id,
          platform: c.platform,
          fn: c.fn,
          app: c.runs[0]?.app ?? APP,
          variant: c.variant,
          runs
        }
      } finally {
        emitSpy.mockRestore()
        logSpy.mockRestore()
      }
    },
    { platform: c.platform }
  )
  writeOrCompareGolden(FAMILY, c.id, body)
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

/** One committed transcript at one fragmentation, as a case. */
function transcriptCase(
  dir: string,
  variant: string,
  mode: FragmentMode,
  crlf = false
): ParserCase {
  const transcript = loadTranscript(dir)
  return {
    fn: 'onInstallOrUpdateOutput',
    id: `progress--${dir}--${variant}`,
    platform: platformOf(dir),
    variant,
    runs: [
      {
        transcript: dir,
        source: String(transcript.meta.source),
        action: dir.startsWith('update-') ? 'updating' : 'installing',
        recipe: { fragment: mode, crlf },
        pieces: fragment(transcript.chunks, mode, { crlf })
      }
    ]
  }
}

/** The tracer (T1): the real Mac download of the capture title, as the pipe delivered it. */
const TRACER = transcriptCase('install-capture-title', 'recorded', 'recorded')

/** The Mac downloads: cut four more ways, the last with CRLF line ends (applied here, never captured). */
const MAC_DOWNLOAD_FAMILY = [
  'install-capture-title',
  'install-interrupted',
  'install-resumed',
  'update-capture-title',
  'repair-capture-title'
] as const

const TRANSCRIPT_CASES: ParserCase[] = listTranscriptIds().flatMap((dir) => [
  transcriptCase(dir, 'recorded', 'recorded'),
  ...((MAC_DOWNLOAD_FAMILY as readonly string[]).includes(dir)
    ? [
        transcriptCase(dir, 'line', 'line'),
        transcriptCase(dir, 'whole', 'whole'),
        transcriptCase(dir, 'split-mid-line', 'split-mid-line'),
        transcriptCase(dir, 'crlf', 'recorded', true)
      ]
    : [])
])

// --- carry-over: one game, one runtime, several runs ---------------------------------------------

/** A transcript as one run, as the pipe delivered it. */
function transcriptRun(dir: string, extra: Partial<RunSpec> = {}): RunSpec {
  const transcript = loadTranscript(dir)
  return {
    transcript: dir,
    source: String(transcript.meta.source),
    action: 'installing',
    recipe: { fragment: 'recorded', crlf: false },
    pieces: fragment(transcript.chunks, 'recorded'),
    ...extra
  }
}

/** Inline synthetic text, one piece per entry, on gogdl's stderr. */
function inlineRun(
  label: string,
  texts: readonly string[],
  extra: Partial<RunSpec> = {}
): RunSpec {
  return {
    transcript: label,
    source: 'synthetic',
    action: 'installing',
    recipe: { inline: true },
    pieces: texts.map((text) => ({ pipe: 'stderr' as const, text })),
    ...extra
  }
}

const carryOver = (id: string, runs: readonly RunSpec[]): ParserCase => ({
  fn: 'onInstallOrUpdateOutput',
  id: `carry-over--${id}`,
  platform: 'darwin',
  variant: id,
  runs
})

const SECOND_APP = '1313144494'

const CARRY_OVER_CASES: ParserCase[] = [
  // The killed-at-20% download, then the resume: the second run's percent folds the bytes finished before the pause.
  carryOver('interrupted-then-resumed', [
    transcriptRun('install-interrupted'),
    transcriptRun('install-resumed')
  ]),
  carryOver('cleared-between-runs', [
    transcriptRun('install-interrupted'),
    transcriptRun('install-resumed', { before: 'clear-resume-baseline' })
  ]),
  // Run 1 ends with percent, eta and bytes held; nothing resets them at a run boundary, so run 2 finishes the update.
  carryOver('held-fields-across-runs', [
    inlineRun('held-1', [
      '[PROGRESS] INFO: = Progress: 12.50 125/1000, Running for: 00:00:01, ETA: 00:00:07\n[PROGRESS] INFO: = Downloaded: 1.25 MiB, Written: 1.00 MiB\n'
    ]),
    inlineRun('held-2', [
      '[PROGRESS] INFO:  + Download\t- 2.50 MiB/s (raw) / 2.50 MiB/s (decompressed)\n[PROGRESS] INFO:  + Disk\t- 1.50 MiB/s (write) / 0.00 MiB/s (read)\n'
    ])
  ]),
  // Two games on one runtime: each keeps its own held fields and its own resume baseline.
  carryOver('two-apps', [
    transcriptRun('install-interrupted'),
    transcriptRun('install-resumed', { app: SECOND_APP }),
    transcriptRun('install-resumed')
  ])
]

// --- boundary: the rules of the five-field parser, one inline text each --------------------------

const PROGRESS_LINE =
  '[PROGRESS] INFO: = Progress: 12.50 125/1000, Running for: 00:00:01, ETA: 00:00:07\n'
const BYTES_LINE =
  '[PROGRESS] INFO: = Downloaded: 1.25 MiB, Written: 1.00 MiB\n'
const SPEEDS = (down: string, disk: string): string =>
  `[PROGRESS] INFO:  + Download\t- ${down} MiB/s (raw) / 2.00 MiB/s (decompressed)\n[PROGRESS] INFO:  + Disk\t- ${disk} MiB/s (write) / 0.00 MiB/s (read)\n`

const boundary = (
  rule: string,
  texts: readonly string[],
  extra: Partial<ParserCase> = {}
): ParserCase => ({
  fn: 'onInstallOrUpdateOutput',
  id: `boundary--${rule}`,
  platform: 'darwin',
  variant: rule,
  runs: [inlineRun(rule, texts)],
  ...extra
})

const BOUNDARY_CASES: ParserCase[] = [
  // 0.00 is falsy, so the percent is read again by the next piece and replaced.
  boundary('zero-percent-refill', [
    `[PROGRESS] INFO: = Progress: 0.00 0/1000, Running for: 00:00:00, ETA: 00:00:07\n${BYTES_LINE}`,
    '[PROGRESS] INFO: = Progress: 2.50 25/1000, Running for: 00:00:02, ETA: 00:00:06\n',
    SPEEDS('1.50', '1.50')
  ]),
  // A percent with no done/total is not folded: the resume rule needs both.
  boundary('percent-without-done-total', [
    `[PROGRESS] INFO: = Progress: 12.50 \n[PROGRESS] INFO: = ETA: 00:00:07\n${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  // `(\S+.)` takes the non-space run and one more character: the first MiB of the line decides.
  boundary('speed-greedy-capture', [
    `${PROGRESS_LINE}${BYTES_LINE}`,
    '[PROGRESS] INFO:  + Download\t- 1.5 MiB/s (raw) / 2.5 MiB/s (decompressed)\n[PROGRESS] INFO:  + Disk\t- 9.75 MiB/s (write) / 3.5 MiB/s (read)\n'
  ]),
  boundary('speed-double-space', [
    `${PROGRESS_LINE}${BYTES_LINE}`,
    '[PROGRESS] INFO:  + Download\t- 1.5  MiB/s\n[PROGRESS] INFO:  + Disk\t- 2.5  MiB/s\n'
  ]),
  // ETA must be dd:dd:dd: a 185-hour ETA (as in the real capture) never fills the field.
  boundary('eta-three-digit-hours', [
    '[PROGRESS] INFO: = Progress: 0.50 1000/462782209, Running for: 00:00:01, ETA: 185:23:51\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  boundary('eta-not-dd-dd-dd', [
    '[PROGRESS] INFO: = Progress: 12.50 125/1000, Running for: 00:00:01, ETA: 7:07\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  // JS `\d` is ASCII only: Rust must use [0-9].
  boundary('arabic-indic-digits', [
    '[PROGRESS] INFO: = Progress: ١٢.٥٠ ١٢٥/١٠٠٠, Running for: 00:00:01, ETA: ٠٠:٠٠:٠٧\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  boundary('fullwidth-digits', [
    '[PROGRESS] INFO: = Progress: １２.５０ １２５/１０００, Running for: 00:00:01, ETA: ００:００:０７\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  // JS `\S` excludes NBSP and U+3000: a value cut by either is not matched.
  boundary('nbsp-vs-S', [
    `${PROGRESS_LINE}[PROGRESS] INFO: = Downloaded: 1.25\u00A0MiB, Written: 1.00 MiB\n`,
    SPEEDS('1.50', '1.50')
  ]),
  boundary('ideographic-space-vs-S', [
    `${PROGRESS_LINE}[PROGRESS] INFO: = Downloaded: 1\u3000.25 MiB, Written: 1.00 MiB\n`,
    SPEEDS('1.50', '1.50')
  ]),
  // All five set emit, and the fields reset: the next piece starts from empty.
  boundary('five-field-emit-and-reset', [
    `${PROGRESS_LINE}${BYTES_LINE}${SPEEDS('1.50', '1.50')}`,
    '[PROGRESS] INFO: = Progress: 25.00 250/1000, Running for: 00:00:02, ETA: 00:00:05\n',
    `[PROGRESS] INFO: = Downloaded: 2.50 MiB, Written: 2.00 MiB\n${SPEEDS('3.00', '3.00')}`
  ]),
  // `Number('1,234')` is NaN: the field stays unfilled and the update is held back.
  boundary('number-with-comma', [
    `${PROGRESS_LINE}${BYTES_LINE}${SPEEDS('1,234', '1.50')}`,
    '[PROGRESS] INFO:  + Download\t- 4.50 MiB/s (raw)\n'
  ]),
  boundary('percent-with-comma', [
    '[PROGRESS] INFO: = Progress: 1,250.00 125/1000, Running for: 00:00:01, ETA: 00:00:07\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ]),
  // The `m` flag only: a field cut across two pieces is never matched.
  boundary('field-cut-across-pieces', [
    '[PROGRESS] INFO: = Progress: 12.',
    '50 125/1000, Running for: 00:00:01, ETA: 00:00:07\n',
    `${BYTES_LINE}${SPEEDS('1.50', '1.50')}`
  ])
]

// --- resume: the baseline fold ----------------------------------------------------------------

interface ResumeCall {
  call: 'resumeAdjustedPercent' | 'clearResumeBaseline'
  app: string
  progress?: { percent: number; done: number; total: number }
}

interface ResumeCase {
  fn: 'createGogResumeBaselines'
  id: string
  platform: OraclePlatform
  variant: string
  calls: readonly ResumeCall[]
}

const fold = (
  app: string,
  percent: number,
  done: number,
  total: number
): ResumeCall => ({
  call: 'resumeAdjustedPercent',
  app,
  progress: { percent, done, total }
})

const resumeCase = (
  variant: string,
  calls: readonly ResumeCall[]
): ResumeCase => ({
  fn: 'createGogResumeBaselines',
  id: `resume--${variant}`,
  platform: 'darwin',
  variant,
  calls
})

const RESUME_CASES: ResumeCase[] = [
  // The first total is the baseline: nothing to fold, the percent passes through.
  resumeCase('first-total', [fold('g', 1.58, 6741368, 425791945)]),
  // The resumed run's total shrank by the bytes already written: they are folded back in.
  resumeCase('fold', [
    fold('g', 1.58, 6741368, 425791945),
    fold('g', 0, 0, 419050577),
    fold('g', 50, 209525288, 419050577)
  ]),
  resumeCase('total-zero', [
    fold('g', 1.58, 6741368, 425791945),
    fold('g', 7, 0, 0)
  ]),
  // 2/40000 of the whole is 0.005 %: Math.round(0.5) rounds up to 0.01.
  resumeCase('rounding-edge-half-up', [
    fold('g', 0, 0, 40000),
    fold('g', 0, 0, 39998),
    fold('g', 0, 0, 39998)
  ]),
  resumeCase('rounding-fraction-down', [
    fold('g', 0, 0, 3200),
    fold('g', 0, 0, 3199)
  ]),
  resumeCase('clear', [
    fold('g', 1.58, 6741368, 425791945),
    { call: 'clearResumeBaseline', app: 'g' },
    fold('g', 0, 0, 419050577)
  ]),
  resumeCase('two-apps', [
    fold('a', 1.58, 6741368, 425791945),
    fold('b', 0, 0, 419050577),
    fold('a', 0, 0, 419050577)
  ])
]

function recordResume(c: ResumeCase): void {
  const baselines = createGogResumeBaselines()
  const calls = c.calls.map((entry) => {
    if (entry.call === 'clearResumeBaseline') {
      baselines.clearResumeBaseline(entry.app)
      return { ...entry }
    }
    const progress = entry.progress as NonNullable<ResumeCall['progress']>
    return {
      ...entry,
      result: snapshot(baselines.resumeAdjustedPercent(entry.app, progress))
    }
  })
  writeOrCompareGolden(FAMILY, c.id, {
    family: FAMILY,
    case: c.id,
    platform: c.platform,
    fn: c.fn,
    variant: c.variant,
    calls
  })
}

const PARSER_CASES: ParserCase[] = [
  ...TRANSCRIPT_CASES,
  ...CARRY_OVER_CASES,
  ...BOUNDARY_CASES
]
const CASES: Array<ParserCase | ResumeCase> = [...PARSER_CASES, ...RESUME_CASES]

describe('golden/parsers: what the GOG progress parser and resume fold answer', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    if (c.fn === 'createGogResumeBaselines') recordResume(c)
    else await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, PARSERS_FLOOR)
    assertManifest(FAMILY, ids, PARSERS_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, PARSERS_FLOOR)
  })

  it('every committed transcript directory has a recorded progress case', () => {
    const ids = new Set(CASES.map((c) => c.id))
    for (const dir of listTranscriptIds()) {
      expect(ids).toContain(`progress--${dir}--recorded`)
    }
    expect(listTranscriptIds()).toContain('install-capture-title')
  })

  it('the Mac download family adds line, whole, split-mid-line and crlf', () => {
    const ids = new Set(CASES.map((c) => c.id))
    for (const dir of MAC_DOWNLOAD_FAMILY) {
      for (const variant of ['line', 'whole', 'split-mid-line', 'crlf']) {
        expect(ids).toContain(`progress--${dir}--${variant}`)
      }
    }
  })

  it('the tracer is a real transcript', () => {
    expect(TRACER.runs[0]?.source).toBe('real')
  })

  it('the resumed run of the killed download says it is continuing', () => {
    const resumed = CARRY_OVER_CASES.find(
      (c) => c.id === 'carry-over--interrupted-then-resumed'
    )?.runs[1]
    expect(
      resumed?.pieces.some((piece) =>
        piece.text.includes('Attempting to continue the download')
      )
    ).toBe(true)
    const interrupted = CARRY_OVER_CASES[0]?.runs[0]
    expect(
      interrupted?.pieces.some((piece) =>
        piece.text.includes('Attempting to continue the download')
      )
    ).toBe(false)
  })

  it('every progress case ids its platform from the directory suffix', () => {
    for (const c of TRANSCRIPT_CASES) {
      expect(c.platform).toBe(platformOf(c.runs[0]?.transcript ?? ''))
    }
  })
})
