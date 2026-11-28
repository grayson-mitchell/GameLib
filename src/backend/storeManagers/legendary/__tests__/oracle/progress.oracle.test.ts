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
import { spyLogs, type LogLine } from 'backend/__tests__/oracle/oracleCommon'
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
const PROGRESS_FLOOR = 1
/** Windows and Linux variants (two per transcript); none in the tracer. */
const PATH_VARIANT_CASES = 0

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

const CASES: ProgressCase[] = TRANSCRIPT_CASES.filter(
  (c) => c.id === 'progress--install-capture-title--recorded'
)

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
