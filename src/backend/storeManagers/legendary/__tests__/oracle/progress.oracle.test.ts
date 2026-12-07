/**
 * The legendary install and update progress oracle (91-07, D-13, Pitfall 1): the chunk-stateful parser
 * `LegendaryGame.onInstallOrUpdateOutput` (games.ts) recorded from the TypeScript over the real 91-04
 * transcripts, so the Rust parser is held to which pipe chunk emits a progress update.
 *
 * The parser keeps state between calls (`tmpProgress`, `currentDownloadSize`) and takes the first match of
 * each field it has not filled yet, so the same output cut differently emits at different chunks. A line
 * oriented port, or one that drops a partial value, would answer differently. Every real transcript is
 * therefore recorded at four fragmentations (`recorded`, `line`, `whole`, `split-mid-line`), with CRLF, and
 * with its paths rewritten to a Windows and a Linux form (D-05: real Windows and Linux output stays Phase 99).
 *
 * Every case is a golden `progress/<case>.json`: `{ fn, app, variant, runs: [{ transcript, source, action,
 * totalDownloadSize, recipe, steps }] }`. A step is one piece handed to the parser (its pipe and text), and
 * what the call did: the `progressUpdate` frontend message, the `progressUpdate-<app>` bus emit, the
 * `Progress for` log line, `getCurrentDownloadSize()` and the progress it still held afterwards. A number
 * JSON cannot hold (`Infinity`, `NaN`) is recorded as its name; an `undefined` field is absent.
 *
 *   - `progress--<transcript>--<variant>`: the real (or synthetic) transcript at one of the seven variants;
 *   - `progress--carry-over--*`: two runs on the same game instance (the quirks that outlive a run);
 *   - `progress--boundary--*`: inline chunks for the percent rule and the five-field emit rule.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens; the default compares. Deleted with the TS in 91.1;
 * the goldens stay.
 */
import {
  spyLogs,
  type LogLine
} from 'backend/testUtils/legendaryOracle/oracleCommon'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  assertManifest,
  expectEmptyCasesToFail,
  fragment,
  loadTranscript,
  syncManifest,
  withLegendaryOracleProfile,
  writeOrCompareGolden,
  type FragmentMode,
  type FragmentPiece
} from 'backend/testUtils/legendaryOracle/harness'
import type { ManagerDeps } from 'backend/services/types'
import LegendaryLibraryManager from '../../library'

const SLICE = 'progress'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const PROGRESS_FLOOR = 55
/** Windows and Linux variants: two per transcript, six transcripts. */
const PATH_VARIANT_CASES = 12

const APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'
const TITLE = 'Our Free World Demo'

type Action = 'installing' | 'updating'

/** The metadata `LegendaryLibraryManager` reads for the capture title (what `legendary list` caches). */
const METADATA = {
  app_name: APP,
  app_title: TITLE,
  asset_infos: {},
  base_urls: [],
  metadata: {
    title: TITLE,
    namespace: 'oracle-namespace',
    developer: 'Oracle Studio',
    description: 'The capture title.',
    shortDescription: 'The capture title.',
    categories: [{ path: 'games' }],
    releaseInfo: [{ appId: APP, platform: ['Windows'] }],
    keyImages: [],
    customAttributes: {}
  }
}

/** The title's manifest `download_size` in bytes, from the 91-04 `info --json` capture of the installed title. */
function manifestDownloadSize(): number {
  const text = loadTranscript('info-json-installed').text
  const parsed = JSON.parse(text.slice(text.indexOf('{'))) as {
    manifest: { download_size: number }
  }
  return parsed.manifest.download_size
}

// ---------------------------------------------------------------------------------------------
// Replay
// ---------------------------------------------------------------------------------------------

/** One run of the parser: the transcript (or inline text) cut into pieces, handed to it in order. */
interface ReplayRun {
  transcript: string
  source: string
  action: Action
  /** What `install()` / `update()` pass: `info.manifest?.download_size`, in bytes. */
  total: number
  pieces: FragmentPiece[]
  /** How the pieces were derived, so a reader of the golden can follow it. */
  recipe: Record<string, unknown>
}

interface Sent {
  channel: string
  payload: unknown
}

/** A value as JSON will keep it: a non-finite number becomes its name, `undefined` is dropped later. */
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

/** A deep copy taken at call time, so a later mutation of the same object cannot rewrite what was sent. */
const snapshot = (value: unknown): unknown => jsonSafe(structuredClone(value))

async function replay(runs: readonly ReplayRun[]) {
  return withLegendaryOracleProfile(
    (profile) => {
      const frontend: Sent[] = []
      const bus: Sent[] = []
      const logs: LogLine[] = []
      const deps = createTestManagerDeps({
        paths: profile.paths,
        sendFrontendMessage: ((channel: string, payload: unknown) => {
          frontend.push({ channel, payload: snapshot(payload) })
        }) as unknown as ManagerDeps['sendFrontendMessage']
      })
      const manager = new LegendaryLibraryManager(deps)
      ;(
        deps as { libraryManagers: ManagerDeps['libraryManagers'] }
      ).libraryManagers = { ...deps.libraryManagers, legendary: manager }
      const busEvent = `progressUpdate-${APP}`
      deps.appRuntime.events.on(
        busEvent as never,
        ((payload: unknown) => {
          bus.push({ channel: busEvent, payload: snapshot(payload) })
        }) as never
      )
      manager.loadGamesInAccount()
      const game = manager.getGame(APP)
      const pending = () =>
        snapshot((game as unknown as { tmpProgress?: unknown }).tmpProgress)

      let current = 0
      const restore = spyLogs(logs, () => current, ['debug', 'info', 'warning'])
      try {
        const recorded = runs.map((run) => {
          const steps = run.pieces.map((piece) => {
            const before = {
              frontend: frontend.length,
              bus: bus.length,
              logs: logs.length
            }
            game.onInstallOrUpdateOutput(run.action, piece.text, run.total)
            current += 1
            return {
              pipe: piece.pipe,
              text: piece.text,
              frontend: frontend.slice(before.frontend),
              bus: bus.slice(before.bus),
              logs: logs
                .slice(before.logs)
                .map(({ level, prefix, text }) => ({ level, prefix, text })),
              currentDownloadSize: snapshot(game.getCurrentDownloadSize()),
              pending: pending()
            }
          })
          return {
            transcript: run.transcript,
            source: run.source,
            action: run.action,
            totalDownloadSize: snapshot(run.total),
            recipe: run.recipe,
            emitted: steps.filter((step) => step.frontend.length > 0).length,
            steps
          }
        })
        return { runs: recorded }
      } finally {
        restore()
      }
    },
    {
      seed: { [`metadata/${APP}.json`]: JSON.stringify(METADATA) }
    }
  )
}

type Replayed = Awaited<ReturnType<typeof replay>>

/** What a case did, without the pieces: the part a platform rewrite must leave unchanged. */
function eventsOf(result: Replayed) {
  return result.runs.map((run) =>
    run.steps.map((step) => ({
      frontend: step.frontend,
      bus: step.bus,
      logs: step.logs,
      currentDownloadSize: step.currentDownloadSize,
      pending: step.pending
    }))
  )
}

// ---------------------------------------------------------------------------------------------
// Transcript variants
// ---------------------------------------------------------------------------------------------

type Platform = 'macos' | 'windows' | 'linux'

interface Variant {
  id: string
  fragmentation: FragmentMode
  crlf: boolean
  platform: Platform
}

const VARIANTS: readonly Variant[] = [
  { id: 'recorded', fragmentation: 'recorded', crlf: false, platform: 'macos' },
  { id: 'line', fragmentation: 'line', crlf: false, platform: 'macos' },
  { id: 'whole', fragmentation: 'whole', crlf: false, platform: 'macos' },
  {
    id: 'split-mid-line',
    fragmentation: 'split-mid-line',
    crlf: false,
    platform: 'macos'
  },
  {
    id: 'recorded-crlf',
    fragmentation: 'recorded',
    crlf: true,
    platform: 'macos'
  },
  { id: 'windows', fragmentation: 'recorded', crlf: true, platform: 'windows' },
  { id: 'linux', fragmentation: 'recorded', crlf: false, platform: 'linux' }
]

/** The scratch root the 91-03 capture tool wrote as a placeholder, which a rewrite replaces. */
const SCRATCH_PATH = /<SCRATCH>([\\/][^\s"']*)?/g

/** The same path as another OS would print it: `<SCRATCH>/installs/x` becomes a user-profile path. */
function rewritePaths(text: string, platform: Platform): string {
  if (platform === 'macos') return text
  return text.replace(SCRATCH_PATH, (_match, rest: string | undefined) => {
    const tail = rest ?? ''
    return platform === 'windows'
      ? `C:\\Users\\<user>\\gamelib-scratch${tail.replace(/\//g, '\\')}`
      : `/home/<user>/gamelib-scratch${tail}`
  })
}

/** The real and synthetic transcripts that carry progress, and the action `games.ts` feeds each with. */
const PROGRESS_TRANSCRIPTS: ReadonlyArray<{ name: string; action: Action }> = [
  { name: 'install-capture-title', action: 'installing' },
  { name: 'install-aborted', action: 'installing' },
  { name: 'install-memory-error', action: 'installing' },
  // TS `repair()` passes no `onOutput`; the transcript is replayed to pin what the parser does with it.
  { name: 'repair-capture-title', action: 'installing' },
  { name: 'update-capture-title', action: 'updating' },
  { name: 'update-progress-synthetic', action: 'updating' }
]

function transcriptRun(
  name: string,
  action: Action,
  variant: Variant,
  total: number
): ReplayRun {
  const transcript = loadTranscript(name)
  const chunks = transcript.chunks.map((chunk) => ({
    pipe: chunk.pipe,
    text: rewritePaths(chunk.text, variant.platform)
  }))
  return {
    transcript: name,
    source: String(transcript.meta.source),
    action,
    total,
    pieces: fragment(chunks, variant.fragmentation, { crlf: variant.crlf }),
    recipe: {
      fragmentation: variant.fragmentation,
      crlf: variant.crlf,
      pathStyle: variant.platform
    }
  }
}

interface ProgressCase {
  id: string
  /** Set on a `windows` or `linux` case: the id of the macOS case its events must equal. */
  sameEventsAs?: string
  /** The runs the golden records. */
  runs: () => ReplayRun[]
  /** The golden's `variant` field. */
  variant: Record<string, unknown>
}

const caseOf = (
  name: string,
  action: Action,
  variant: Variant,
  total: () => number
): ProgressCase => ({
  id: `progress--${name}--${variant.id}`,
  sameEventsAs:
    variant.platform === 'macos' ? undefined : `progress--${name}--recorded`,
  variant: {
    transcript: name,
    fragmentation: variant.fragmentation,
    crlf: variant.crlf,
    pathStyle: variant.platform
  },
  runs: () => [transcriptRun(name, action, variant, total())]
})

const TRANSCRIPT_CASES: ProgressCase[] = PROGRESS_TRANSCRIPTS.flatMap(
  ({ name, action }) =>
    VARIANTS.map((variant) =>
      caseOf(name, action, variant, manifestDownloadSize)
    )
)

// ---------------------------------------------------------------------------------------------
// Carry-over: two runs on the same game instance
// ---------------------------------------------------------------------------------------------

const RECORDED = VARIANTS[0] as Variant

/** The transcript as `recorded` pieces, optionally cut or filtered, as one run of a carry-over case. */
function carryRun(
  name: string,
  action: Action,
  total: number,
  shape: {
    firstChunks?: number
    dropChunksContaining?: string
  } = {}
): ReplayRun {
  const run = transcriptRun(name, action, RECORDED, total)
  let pieces = run.pieces
  if (shape.firstChunks !== undefined)
    pieces = pieces.slice(0, shape.firstChunks)
  if (shape.dropChunksContaining !== undefined) {
    const needle = shape.dropChunksContaining
    pieces = pieces.filter((piece) => !piece.text.includes(needle))
  }
  return { ...run, pieces, recipe: { ...run.recipe, ...shape } }
}

const CARRY_CASES: ProgressCase[] = [
  {
    // `tmpProgress` persists across runs: the first run stops after the ETA chunk, and the second run's
    // first emit still carries that run's ETA.
    id: 'progress--carry-over--eta-persists',
    variant: { carryOver: 'tmpProgress' },
    runs: () => [
      carryRun('install-capture-title', 'installing', manifestDownloadSize(), {
        firstChunks: 12
      }),
      carryRun('install-capture-title', 'installing', manifestDownloadSize())
    ]
  },
  {
    // `currentDownloadSize` is kept across runs: the second run never prints `Download size:`.
    id: 'progress--carry-over--download-size-kept',
    variant: { carryOver: 'currentDownloadSize' },
    runs: () => [
      carryRun('install-capture-title', 'installing', manifestDownloadSize()),
      carryRun('install-capture-title', 'installing', manifestDownloadSize(), {
        dropChunksContaining: 'Download size:'
      })
    ]
  },
  {
    id: 'progress--carry-over--aborted-then-full',
    variant: { carryOver: 'aborted run then a full run' },
    runs: () => [
      carryRun('install-aborted', 'installing', manifestDownloadSize()),
      carryRun('install-capture-title', 'installing', manifestDownloadSize())
    ]
  },
  {
    id: 'progress--carry-over--install-then-update',
    variant: { carryOver: 'installing then updating on one instance' },
    runs: () => [
      carryRun('install-capture-title', 'installing', manifestDownloadSize()),
      carryRun('update-progress-synthetic', 'updating', manifestDownloadSize())
    ]
  }
]

// ---------------------------------------------------------------------------------------------
// Boundary cases: inline chunks for the percent rule and the five-field emit rule
// ---------------------------------------------------------------------------------------------

const MIB = 1024 * 1024

const sizeLine = (mib: string) =>
  `[cli] INFO: Download size: ${mib} MiB (Compression savings: 33.0%)\n`
const etaLine = (eta: string) =>
  `[DLManager] INFO: = Progress: 8.26% (18/218), Running for 00:00:01, ETA: ${eta}\n`
const downloadedLines = (downloaded: string, down: string) =>
  `[DLManager] INFO:  - Downloaded: ${downloaded} MiB, Written: 18.00 MiB\n` +
  `[DLManager] INFO:  - Cache usage: 37.00 MiB, active tasks: 32\n` +
  `[DLManager] INFO:  + Download\t- ${down} MiB/s (raw) / 22.77 MiB/s (decompressed)\n`
const diskLine = (disk: string) =>
  `[DLManager] INFO:  + Disk\t- ${disk} MiB/s (write) / 0.00 MiB/s (read)\n`

const inlineCase = (
  name: string,
  total: number,
  texts: string[],
  note: string
): ProgressCase => ({
  id: `progress--boundary--${name}`,
  variant: { boundary: note },
  runs: () => [
    {
      transcript: 'inline',
      source: 'synthetic',
      action: 'installing',
      total,
      pieces: texts.map((text) => ({ pipe: 'stderr' as const, text })),
      recipe: { note }
    }
  ]
})

/** The four lines a full progress report spans, as the pieces legendary writes them in. */
const report = (
  size: string | null,
  eta: string,
  downloaded: string,
  down: string,
  disk: string
): string[] => [
  ...(size === null ? [] : [sizeLine(size)]),
  etaLine(eta),
  downloadedLines(downloaded, down),
  diskLine(disk)
]

const BOUNDARY_CASES: ProgressCase[] = [
  inlineCase(
    'negative-percent',
    100 * MIB,
    report('500.00', '00:00:05', '1.00', '2.00', '3.00'),
    'the cache share is negative, so percent is undefined and nothing is sent'
  ),
  inlineCase(
    'percent-over-100',
    manifestDownloadSize(),
    report('138.60', '00:00:05', '200.00', '2.00', '3.00'),
    'downloaded more than the total: percent is not clamped'
  ),
  inlineCase(
    'zero-total',
    0,
    report('0.00', '00:00:05', '5.00', '2.00', '3.00'),
    'a zero total divides by zero: percent is Infinity and is sent'
  ),
  inlineCase(
    'zero-total-zero-downloaded',
    0,
    report('0.00', '00:00:05', '0.00', '2.00', '3.00'),
    'zero over zero is NaN, which is not >= 0: percent is undefined and nothing is sent'
  ),
  inlineCase(
    'undefined-total',
    undefined as unknown as number,
    report('10.00', '00:00:05', '5.00', '2.00', '3.00'),
    'install() passes info.manifest?.download_size, which can be undefined: NaN percent, nothing is sent'
  ),
  inlineCase(
    'zero-speeds',
    manifestDownloadSize(),
    report('138.60', '00:00:05', '5.00', '0.00', '0.00'),
    'a speed of 0 counts as filled for the emit but is parsed again on the next chunk (falsy)'
  ),
  inlineCase(
    'eta-first-wins',
    manifestDownloadSize(),
    [
      sizeLine('138.60'),
      etaLine('00:00:11'),
      etaLine('00:00:06') + downloadedLines('5.00', '2.00'),
      diskLine('3.00')
    ],
    'an ETA already held is not replaced by a later one before the next emit'
  ),
  inlineCase(
    'no-download-size-line',
    manifestDownloadSize(),
    report(null, '00:00:05', '5.00', '2.00', '3.00'),
    'no Download size: line, so the cache share is the whole total and percent is over 100'
  ),
  inlineCase(
    'two-reports-one-chunk',
    manifestDownloadSize(),
    [
      sizeLine('138.60') +
        etaLine('00:00:11') +
        downloadedLines('5.00', '2.00') +
        diskLine('3.00') +
        etaLine('00:00:06') +
        downloadedLines('50.00', '4.00') +
        diskLine('6.00')
    ],
    'two reports in one chunk: the first match of each field wins and only one update is sent'
  )
]

const CASES: ProgressCase[] = [
  ...TRANSCRIPT_CASES,
  ...CARRY_CASES,
  ...BOUNDARY_CASES
]

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

describe('legendary progress oracle (91-07)', () => {
  const ids = CASES.map((c) => c.id)
  const resultsById = new Map<string, Replayed>()

  beforeAll(() => {
    syncManifest(SLICE, ids, PROGRESS_FLOOR)
  })

  it('the case list is at or above the floor and the committed manifest agrees', () => {
    assertManifest(SLICE, ids, PROGRESS_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(SLICE, PROGRESS_FLOOR)
  })

  it.each(CASES.map((c) => [c.id, c] as const))(
    '%s is recorded from the TypeScript',
    async (id, c) => {
      const result = await replay(c.runs())
      resultsById.set(id, result)
      writeOrCompareGolden(SLICE, id, {
        fn: 'LegendaryGame.onInstallOrUpdateOutput',
        app: APP,
        variant: c.variant,
        ...result
      })
    }
  )

  it('every windows and linux variant records the events of its macOS case (D-05)', async () => {
    const pathCases = CASES.filter((c) => c.sameEventsAs !== undefined)
    expect(pathCases.length).toBe(PATH_VARIANT_CASES)
    for (const c of pathCases) {
      const mac = CASES.find((other) => other.id === c.sameEventsAs)
      expect(mac).toBeDefined()
      const rewritten = await replay(c.runs())
      const reference = await replay(mac!.runs())
      expect(eventsOf(rewritten)).toEqual(eventsOf(reference))
    }
  })

  it('every progress transcript is recorded at every variant', () => {
    for (const { name } of PROGRESS_TRANSCRIPTS) {
      for (const variant of VARIANTS) {
        expect(ids).toContain(`progress--${name}--${variant.id}`)
      }
    }
    expect(TRANSCRIPT_CASES.length).toBe(
      PROGRESS_TRANSCRIPTS.length * VARIANTS.length
    )
  })

  it('the fragmentation changes what is emitted (a line-split transcript alone would hide it)', () => {
    const emitted = (variant: string) =>
      resultsById.get(`progress--install-capture-title--${variant}`)?.runs[0]
        ?.emitted
    expect(emitted('recorded')).toBe(8)
    expect(emitted('whole')).toBe(1)
    expect(new Set(VARIANTS.map((v) => emitted(v.id))).size).toBeGreaterThan(2)
  })

  it('the recorded install case emits a progressUpdate with all five fields set', () => {
    const result = resultsById.get('progress--install-capture-title--recorded')
    expect(result).toBeDefined()
    const sent = result!.runs[0]!.steps.flatMap((step) => step.frontend)
    expect(sent.length).toBeGreaterThan(0)
    const payload = sent[0]!.payload as {
      progress: Record<string, unknown>
    }
    for (const field of ['bytes', 'eta', 'percent', 'diskSpeed', 'downSpeed']) {
      expect(payload.progress[field]).toBeDefined()
      expect(payload.progress[field]).not.toBe('')
    }
  })
})
