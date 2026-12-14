/**
 * The overlay's TCP preparation oracle (Phase 97.2-04, D-05, D-07): the `overlay_prepare` golden family the Rust
 * `overlay::{prepare, steps, input_fix, notice}` modules are held to (record before port, 95 D-03). It drives the real
 * `prepareTcpOverlay` (`launchOverlay.ts`) with everything it calls (`prepareOverlayLaunch`, `prepareOverlayEnv`,
 * `overlayInputArg`, `overlayProbeArg`, `notifyOverlaySetupFailed`, the clone core's `ensureOverlayRunnerClone`) over a fake
 * HOME and the scripted seams of `steamBridgeOracle/overlayRig.ts`: no process runs, no real CrossOver is read.
 *
 * Every case is one `prepare_tcp` step. `input` is what the head hands the preparation (the settings, the runner the title
 * held before, the registered engine selection, the without-Steam flag, the bottle facts) plus what the case scripted (the
 * policy's files, the three overlay variables, `platform`); `result` is `{ settings, overlayLaunch, calls, logs, registry }`:
 * the answer, every effect in the order it was made (`calls`, each with `logsBefore`, the count of log lines logged before it),
 * every log line (`logs`, `{ level, line }`) and the runner the registry holds afterwards. The rig's header names the call
 * kinds. The golden's `seed` carries the tree the case built, so a Rust replay rebuilds it from the golden alone.
 *
 * The deltas (`overlay_prepare/deltas.json`, mirrored by `DELTAS` in the Rust replay), each with its reason:
 * - `thrown-text` (RESEARCH delta 3, T-28-04): the TypeScript logged a thrown error's text; the Rust logs fixed words;
 * - `probe-log-path` (T-28-04): the TypeScript's `probe=on` line carried the probe log's path with the home shortened to `~`;
 *   the Rust drops it.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import { logInfo, logWarning } from 'backend/logger'
import {
  PREPARE_APP,
  prepareTools,
  runPrepareCase,
  type PrepareSpec
} from 'backend/testUtils/steamBridgeOracle/overlayRig'
import {
  GOLDEN_ROOT,
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordDelta,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag
} from 'backend/testUtils/steamBridgeOracle/harness'

// The backend jest project shadows i18next with a key-echoing mock; the copy of record is the real one over the shipped
// en catalog (`public/locales`), as the sidecar initialises it.
jest.unmock('i18next')

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

// The tool runner `prepareTcpOverlay` builds from its deps is the rig's scripted one (the production one is a rust invoke).
jest.mock('backend/storeManagers/steam/engine/rustRunTool', () => ({
  createRustRunTool:
    () =>
    (...args: unknown[]) =>
      (
        jest.requireActual(
          'backend/testUtils/steamBridgeOracle/overlayRig'
        ) as typeof import('backend/testUtils/steamBridgeOracle/overlayRig')
      ).prepareToolHolder.runTool!(
        ...(args as Parameters<
          NonNullable<
            typeof import('backend/testUtils/steamBridgeOracle/overlayRig').prepareToolHolder.runTool
          >
        >)
      )
}))

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

/** The sidecar's i18next init (locale en), as `meta/genI18nGolden.ts` and `sidecar/bootstrap.ts` do it. */
async function initSidecarI18next(): Promise<void> {
  // eslint-disable-next-line import-x/no-named-as-default-member
  await i18next.use(Backend).init({
    initImmediate: false,
    backend: {
      allowMultiLoading: false,
      loadPath: (lng: string, namespace: string) =>
        join(LOCALES_DIR, ...localeFileSegments(lng, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions('en'),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
}

beforeAll(async () => {
  await initSidecarI18next()
})

const FAMILY = 'overlay_prepare'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const OVERLAY_PREPARE_FLOOR = 1

const ID = (name: string): string => `${FAMILY}--${name}`

type DeltaKind = 'thrown-text' | 'probe-log-path'

const DELTA_REASONS: Record<DeltaKind, string> = {
  'thrown-text':
    "97.2-04 (T-28-04, RESEARCH delta 3). The recorded TypeScript logged a thrown error's text after the fixed words (`overlay policy failed, launching without the overlay: ${String(error)}`, `overlay setup threw, ...: ${String(error)}`, `overlay notice could not be pushed: ${String(error)}`, `overlay input fix=... reason=missing: ${String(e)}`), and a Node filesystem error carries the absolute path. The Rust logs the fixed words only, never the thrown text. The replay holds each such Rust line to the recorded line cut at the fixed words.",
  'probe-log-path':
    "97.2-04 (T-28-04). The recorded TypeScript's `overlay input probe=on` line carried the probe log's path with the home shortened to `~` (`log=~/Library/...`). The Rust line is `overlay input probe=on experiment=<x|off>`: the path is dropped, because a log line carries no path (the home is the user's name). The replay holds the Rust line to the recorded line without its `log=` field."
}

interface PrepareCase {
  id: string
  tag: GateTag
  platform?: 'darwin' | 'linux'
  /** Names the deltas this case carries. */
  deltas?: DeltaKind[]
  spec: PrepareSpec
}

const CROSSOVER_HEALTHY: PrepareSpec['selection'] = {
  kind: 'crossover',
  reason: 'cx-healthy'
}

const CASES: PrepareCase[] = [
  // ----- the tracer: one CrossOver TCP launch with a cached overlay clone ------------------------------------
  {
    id: ID('tcp-clone-cached'),
    tag: 'overlay-launch',
    spec: {
      override: 'on',
      clone: 'cached',
      selection: CROSSOVER_HEALTHY,
      tools: [prepareTools.detect(), ...prepareTools.verify()]
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

const DELTAS: Record<string, string> = Object.fromEntries(
  CASES.filter((c) => c.deltas !== undefined && c.deltas.length > 0).map(
    (c) => [
      c.id,
      (c.deltas as DeltaKind[]).map((d) => DELTA_REASONS[d]).join('\n')
    ]
  )
)

describe('steam bridge oracle: overlay_prepare', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(
      async (p) => {
        const { seed, step } = await runPrepareCase(p, def.spec, {
          logInfo: logInfo as jest.Mock,
          logWarning: logWarning as jest.Mock
        })
        const recorded = JSON.stringify(step)
        expect(recorded).not.toContain('/Users/')
        expect(step.input).toMatchObject({ appId: PREPARE_APP })
        writeOrCompareGolden(
          FAMILY,
          def.id,
          goldenCase(p, {
            family: FAMILY,
            case: def.id,
            tag: def.tag,
            seed: { config: seed.config, files: seed.files },
            steps: [step]
          }),
          MODE
        )
      },
      { platform: def.platform ?? 'darwin' }
    )
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, OVERLAY_PREPARE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OVERLAY_PREPARE_FLOOR, MODE)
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
    expectEmptyCasesToFail(FAMILY, OVERLAY_PREPARE_FLOOR)
  })
})
