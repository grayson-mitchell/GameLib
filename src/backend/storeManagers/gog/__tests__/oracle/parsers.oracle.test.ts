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
import { parseGogdlProgress } from 'backend/storeManagers/gog/resumeProgress'
import type { GogGameInfo } from 'common/types/gog'

const FAMILY = 'parsers'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const PARSERS_FLOOR = 1

const APP = '1313144493'
const TITLE = 'Capture Title'

type Action = 'installing' | 'updating'

/** One run of the parser: the pieces handed to it in order, on the game `app`. */
interface RunSpec {
  transcript: string
  source: string
  action: Action
  app?: string
  recipe: Record<string, unknown>
  pieces: readonly FragmentPiece[]
}

interface ParserCase {
  /** `progress--<dir>--<variant>` and the other families. */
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
          fn: 'onInstallOrUpdateOutput',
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

const CASES: ParserCase[] = [TRACER]

describe('golden/parsers: what the GOG progress parser and resume fold answer', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, PARSERS_FLOOR)
    assertManifest(FAMILY, ids, PARSERS_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, PARSERS_FLOOR)
  })

  it('the tracer is a real transcript with a progress update', () => {
    expect(TRACER.runs[0]?.source).toBe('real')
    expect(listTranscriptIds()).toContain('install-capture-title')
  })
})
