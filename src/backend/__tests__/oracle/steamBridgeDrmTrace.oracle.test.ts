/**
 * The DRM trace grammar oracle (Phase 97.1-02, D-13): the `drm_trace` golden family the Rust `drm::trace` module is held
 * to (record before port, 95 D-03). It drives the real `drmTrace.ts` exports over text: pure, no rig, no spawn, no wine
 * (the DRM boundary: nothing here reads a game or a CrossOver).
 *
 * A step records `{ op, input, result }`:
 * - `parse_drm_trace_line`: `input` is `{ line }`, `result` is the event or `null`;
 * - `format_drm_trace_line`: `input` is `{ event }`, `result` is the canonical line;
 * - `extract_drm_evidence`: `input` is `{ appId, text }`, `result` is the `DrmEvidence`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  extractDrmEvidence,
  formatDrmTraceLine,
  parseDrmTraceLine,
  type DrmTraceEvent
} from 'backend/storeManagers/steam/bridge/drm/drmTrace'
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

const FAMILY = 'drm_trace'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_TRACE_FLOOR = 2

const ID = (name: string): string => `${FAMILY}--${name}`

const APP = '219990'
/** The logger header every app-log line carries. */
const H = '(12:00:00) [INFO]:    [Steam]:        '
const ANCHOR = `[bridge-drm] appId=${APP} mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/g/a b/Library/Application Support/GameLib/steam-bridge/drm/trace/${APP}-1.log`

const relog = (tail: string, id = APP): string =>
  `${H}bridge drm [${id}]: [drm-trace] appId=${id} ${tail}`

interface Ctx {
  parse(line: string): void
  format(event: DrmTraceEvent): void
  evidence(appId: string, text: string): void
}

interface TraceCase {
  id: string
  run(ctx: Ctx): void
}

const CASES: TraceCase[] = [
  {
    id: ID('parse-and-format-a-create-interface-line'),
    run: (c) => {
      const line = `[drm-trace] appId=${APP} pid=200 role=game event=create-interface iface=SteamClient021`
      c.parse(line)
      const event = parseDrmTraceLine(line)
      if (event === null) throw new Error('the tracer line must parse')
      c.format(event)
    }
  },
  {
    id: ID('evidence-after-the-last-anchor'),
    run: (c) => {
      // Events before the last anchor are an earlier launch and are not counted.
      c.evidence(
        APP,
        [
          `${H}${ANCHOR}`,
          relog(
            'pid=200 role=game event=create-interface iface=SteamClient019'
          ),
          relog(
            'pid=200 role=game event=call name=ISteamUser_SteamUser020_BLoggedOn'
          ),
          `${H}${ANCHOR}`,
          relog(
            'pid=300 role=game event=create-interface iface=SteamClient021'
          ),
          relog(
            'pid=300 role=game event=call name=ISteamUser_SteamUser023_GetSteamID'
          ),
          relog(
            'pid=100 role=helper event=create-interface iface=SteamClient021'
          )
        ].join('\n')
      )
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: TraceCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  def.run({
    parse: (line) => {
      steps.push(
        recordStep(p, 'parse_drm_trace_line', { line }, parseDrmTraceLine(line))
      )
    },
    format: (event) => {
      steps.push(
        recordStep(
          p,
          'format_drm_trace_line',
          { event },
          formatDrmTraceLine(event)
        )
      )
    },
    evidence: (appId, text) => {
      steps.push(
        recordStep(
          p,
          'extract_drm_evidence',
          { appId, text },
          extractDrmEvidence(appId, text)
        )
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: drm_trace', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const steps = runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
      return Promise.resolve()
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_TRACE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_TRACE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_TRACE_FLOOR)
  })
})
