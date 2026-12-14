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
 *   the Rust drops it;
 * - `cp-stderr` (97.2-09, T-28-04): the TypeScript's clone cause ended in `cp`'s stderr text; the Rust cause is the two exit
 *   codes.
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
import { cpReply, toolReply } from 'backend/testUtils/steamBridgeOracle/drmRig'
import {
  PREPARE_APP,
  PREPARE_BUILD,
  prepareTools,
  runInputArgCase,
  runPrepareCase,
  runTokensCase,
  type InputArgSpec,
  type PrepareSpec,
  type TokensSpec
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
      jest.requireActual('backend/testUtils/steamBridgeOracle/overlayRig')
        .prepareToolHolder.runTool!(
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
const OVERLAY_PREPARE_FLOOR = 67

const ID = (name: string): string => `${FAMILY}--${name}`

type DeltaKind = 'thrown-text' | 'probe-log-path' | 'cp-stderr'

const DELTA_REASONS: Record<DeltaKind, string> = {
  'thrown-text':
    "97.2-04 (T-28-04, RESEARCH delta 3). The recorded TypeScript logged a thrown error's text after the fixed words (`overlay policy failed, launching without the overlay: ${String(error)}`, `overlay setup threw, ...: ${String(error)}`, `overlay notice could not be pushed: ${String(error)}`, `overlay input fix=... reason=missing: ${String(e)}`), and a Node filesystem error carries the absolute path. The Rust logs the fixed words only, never the thrown text. The replay holds each such Rust line to the recorded line cut at the fixed words.",
  'probe-log-path':
    "97.2-04 (T-28-04). The recorded TypeScript's `overlay input probe=on` line carried the probe log's path with the home shortened to `~` (`log=~/Library/...`). The Rust line is `overlay input probe=on experiment=<x|off>`: the path is dropped, because a log line carries no path (the home is the user's name). The replay holds the Rust line to the recorded line without its `log=` field.",
  'cp-stderr':
    "97.2-09 (T-28-04, T-97.2-31). The recorded TypeScript clone cause ended in the first 120 units of `cp`'s stderr (`clone failed (cp -c 1, cp -R 1): plain copy failed`), the OS's own text, which names the source and the partial directory under the user's home; it reached the `[bridge-notice]` line in gamelib.log. The Rust cause is the two exit codes (`clone failed (cp -c 1, cp -R 1)`), so the notice line ends at the closing parenthesis. Every call, the answer and the registry are identical. The oracle for these goldens is recorded by steamBridgeOverlayPrepare.oracle.test.ts and this case is never hand-edited; this delta is its record."
}

interface PrepareCase {
  id: string
  tag: GateTag
  platform?: 'darwin' | 'linux'
  /** Names the deltas this case carries. */
  deltas?: DeltaKind[]
  spec: PrepareSpec
  /** A direct `overlayInputArg` case (the DRM route no preparation reaches): `spec` is unused. */
  inputArg?: InputArgSpec
  /** A direct `prepareOverlayTokens` case (the DRM route's token function, 97.2-06): `spec` is unused. */
  tokens?: TokensSpec
}

const CROSSOVER_HEALTHY: PrepareSpec['selection'] = {
  kind: 'crossover',
  reason: 'cx-healthy'
}

const DETECT = prepareTools.detect()
/** A cached overlay clone: the detect, then the verify's two dumps. */
const CACHED = [DETECT, ...prepareTools.verify()]
/** No clone yet: the detect, a fresh build, then the verify of what was built. */
const FRESH = [DETECT, ...prepareTools.build(), ...prepareTools.verify()]

/** The overlay on, a healthy CrossOver selection and a clone that verifies: the base most cases change one member of. */
const ON: PrepareSpec = {
  override: 'on',
  clone: 'cached',
  selection: CROSSOVER_HEALTHY,
  tools: CACHED
}

/** A case of the overlay turned on that reaches the clone or the env route (a 97.3 live gate item, D-05). */
const launch = (
  name: string,
  spec: PrepareSpec,
  extra: Partial<PrepareCase> = {}
): PrepareCase => ({
  id: ID(name),
  tag: 'overlay-launch',
  spec: { ...ON, ...spec },
  ...extra
})

/** A case that never reaches an overlay route (off, or not macOS). */
const quiet = (
  name: string,
  spec: PrepareSpec,
  extra: Partial<PrepareCase> = {}
): PrepareCase => ({ id: ID(name), tag: 'none', spec, ...extra })

const CASES: PrepareCase[] = [
  // ----- the tracer: one CrossOver TCP launch with a cached overlay clone ------------------------------------
  launch('tcp-clone-cached', {}),

  // ----- the CrossOver clone: built, and the runner change ----------------------------------------------------
  launch('tcp-clone-built', { clone: 'none', tools: FRESH }),
  launch('tcp-clone-built-by-the-plain-copy', {
    clone: 'none',
    tools: [
      DETECT,
      cpReply('half-copy', toolReply.failed(1, 'clonefile failed')),
      ...prepareTools.build(),
      ...prepareTools.verify()
    ]
  }),
  launch('runner-change-ends-the-previous-overlay-runner', {
    previous: { kind: 'overlay', build: '25.1.0.1' }
  }),
  launch('runner-change-ends-the-previous-drm-runner', {
    previous: { kind: 'drm', build: '25.1.0.1' }
  }),
  launch('the-same-runner-ends-only-the-stock-server', {
    previous: { kind: 'overlay', build: PREPARE_BUILD }
  }),
  launch('crossover-without-a-selection-ends-the-stock-server', {
    selection: undefined
  }),
  launch('crossover-inconclusive-selection-ends-the-stock-server', {
    selection: { kind: 'crossover', reason: 'cx-inconclusive' }
  }),

  // ----- each step error: the notice's four effects, in order -------------------------------------------------
  launch('step-steam-dylib-missing', {
    steamDylibs: { loader: 'missing', renderer: 'file' },
    tools: []
  }),
  launch('step-steam-dylib-is-not-a-file', {
    steamDylibs: { loader: 'file', renderer: 'dir' },
    tools: []
  }),
  launch('step-shim-missing', { shim: 'missing', tools: [] }),
  launch('step-shim-is-not-a-file', { shim: 'dir', tools: [] }),
  launch('step-env-unsafe-shim-path', { unsafeShim: true }),
  launch('step-crossover-detect-not-found', { cxBinDir: 'none', tools: [] }),
  launch('step-crossover-detect-unexpected-location', {
    cxBinDir: 'foreign',
    tools: []
  }),
  launch('step-crossover-detect-unreadable-version', {
    tools: [toolReply.failed(1, 'plutil: error')]
  }),
  launch('step-crossover-detect-invalid-version', {
    tools: [toolReply.ok('banana\n')]
  }),
  launch(
    'step-clone-both-copies-fail',
    {
      clone: 'none',
      tools: [
        DETECT,
        toolReply.failed(1, 'clonefile failed'),
        toolReply.failed(1, 'plain copy failed')
      ]
    },
    { deltas: ['cp-stderr'] }
  ),
  launch('step-resign-the-loader-dump-is-unreadable', {
    clone: 'none',
    tools: [DETECT, cpReply(), toolReply.failed(1, 'dump failed')]
  }),
  launch('step-clone-a-quarantine-attribute-remains', {
    clone: 'none',
    tools: [
      DETECT,
      ...prepareTools.build().slice(0, -1),
      toolReply.ok('com.apple.quarantine\n')
    ]
  }),
  launch('step-error-with-a-previous-overlay-runner-reads-the-settings-again', {
    steamDylibs: { loader: 'missing', renderer: 'file' },
    tools: [],
    previous: { kind: 'overlay', build: '25.1.0.1' }
  }),

  // ----- the notice's push ------------------------------------------------------------------------------------
  launch(
    'notice-push-is-refused-and-the-toast-still-goes-out',
    { shim: 'missing', tools: [], publish: 'reject' },
    { deltas: ['thrown-text'] }
  ),
  launch('notice-push-publishes-nothing', {
    shim: 'missing',
    tools: [],
    publish: false
  }),

  // ----- registration refused ---------------------------------------------------------------------------------
  launch('registration-refused', { refuseRegistration: true }),

  // ----- the stock-server rule on a fallback engine -----------------------------------------------------------
  launch('fallback-engine-cx-expired-ends-the-stock-server', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-expired' }
  }),
  launch('fallback-engine-cx-broken-ends-the-stock-server', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-broken' }
  }),
  launch('fallback-engine-cx-inconclusive-ends-the-stock-server', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-inconclusive' }
  }),
  launch('fallback-engine-override-ends-no-stock-server', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'override' }
  }),
  launch('fallback-engine-cx-missing-ends-no-stock-server', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-missing' }
  }),
  launch('a-plain-wine-without-a-selection-ends-no-stock-server', {
    clone: 'none',
    tools: [],
    selection: undefined,
    wine: 'plain'
  }),

  // ----- no overlay: off, not macOS, the user, a known fix ---------------------------------------------------
  quiet('overlay-off-the-without-steam-arm-ends-the-stock-server', {
    overlayOff: true,
    selection: CROSSOVER_HEALTHY
  }),
  quiet('overlay-off-the-without-steam-arm-still-ends-the-previous-runner', {
    overlayOff: true,
    selection: CROSSOVER_HEALTHY,
    previous: { kind: 'overlay', build: '25.1.0.1' }
  }),
  quiet('overlay-off-the-without-steam-arm-with-a-previous-drm-runner', {
    overlayOff: true,
    selection: CROSSOVER_HEALTHY,
    previous: { kind: 'drm', build: '25.1.0.1' }
  }),
  quiet(
    'not-macos-has-no-overlay',
    { override: 'on', selection: CROSSOVER_HEALTHY },
    { platform: 'linux' }
  ),
  quiet('the-user-turns-the-overlay-off', {
    override: 'off',
    selection: CROSSOVER_HEALTHY
  }),
  quiet('the-user-turns-the-overlay-off-with-a-previous-overlay-runner', {
    override: 'off',
    selection: CROSSOVER_HEALTHY,
    previous: { kind: 'overlay', build: '25.1.0.1' }
  }),
  quiet('a-known-fix-turns-the-overlay-off', {
    knownFixOff: true,
    selection: CROSSOVER_HEALTHY
  }),
  launch('the-user-beats-a-known-fix', { knownFixOff: true }),

  // ----- the fallback engine's env route ---------------------------------------------------------------------
  launch('fallback-engine-env-step-error', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-expired' },
    unsafeShim: true
  }),
  launch('fallback-engine-previous-overlay-runner-reads-the-settings-again', {
    clone: 'none',
    tools: [],
    selection: { kind: 'pinned', reason: 'cx-expired' },
    previous: { kind: 'overlay', build: '25.1.0.1' }
  }),

  // ----- the input fix: one outcome line each ----------------------------------------------------------------
  launch('input-fix-disabled-by-the-variable', { env: { inputFix: 'off' } }),
  launch('input-fix-only-the-word-off-disables-it', {
    env: { inputFix: 'on' }
  }),
  launch('input-fix-dylib-missing', { inputDylib: 'missing' }),
  launch('input-fix-dylib-is-a-directory', { inputDylib: 'dir' }),
  launch('input-fix-candidate-the-values-drop-is-not-injected', {
    unsafeInput: true
  }),
  launch(
    'input-fix-dylib-that-cannot-be-read-is-missing',
    { builtFolderIsFile: true, tools: [] },
    { deltas: ['thrown-text'] }
  ),

  // ----- the ported probe and the release experiment ---------------------------------------------------------
  launch(
    'probe-armed',
    { env: { probe: '1' } },
    { deltas: ['probe-log-path'] }
  ),
  launch(
    'probe-armed-with-a-valid-experiment',
    { env: { probe: '1', experiment: 'cb:release' } },
    { deltas: ['probe-log-path'] }
  ),
  launch(
    'probe-armed-with-the-block-experiment',
    { env: { probe: '1', experiment: 'cb:release+block' } },
    { deltas: ['probe-log-path'] }
  ),
  launch(
    'probe-armed-with-an-invalid-experiment',
    { env: { probe: '1', experiment: 'key:release+block' } },
    { deltas: ['probe-log-path'] }
  ),
  launch('probe-armed-but-its-dylib-is-missing', {
    env: { probe: '1' },
    probeDylib: 'missing'
  }),
  launch('probe-not-armed-by-another-value', {
    env: { probe: 'true', experiment: 'cb:release' }
  }),
  launch(
    'probe-armed-but-the-trace-root-cannot-be-made',
    {
      clone: 'none',
      tools: [],
      selection: { kind: 'pinned', reason: 'override' },
      env: { probe: '1' },
      blockTraceRoot: true
    },
    { deltas: ['thrown-text'] }
  ),

  // ----- the catch-alls --------------------------------------------------------------------------------------
  quiet(
    'the-policy-read-fails',
    { override: 'on', selection: CROSSOVER_HEALTHY, policyThrows: true },
    { deltas: ['thrown-text'] }
  ),
  launch(
    'a-step-throws-after-the-registration',
    { throwOnSettingsCall: 1 },
    { deltas: ['thrown-text'] }
  ),
  launch(
    'a-step-throws-after-the-registration-with-a-previous-overlay-runner',
    {
      throwOnSettingsCall: 1,
      previous: { kind: 'overlay', build: '25.1.0.1' }
    },
    { deltas: ['thrown-text'] }
  ),
  launch(
    'a-second-read-throws-and-the-handed-settings-are-kept',
    {
      throwOnSettingsCall: [1, 2],
      previous: { kind: 'overlay', build: '25.1.0.1' }
    },
    { deltas: ['thrown-text'] }
  ),
  launch(
    'the-settings-read-throws-on-the-fallback-engine',
    {
      clone: 'none',
      tools: [],
      selection: { kind: 'pinned', reason: 'cx-expired' },
      previous: { kind: 'overlay', build: '25.1.0.1' },
      throwOnSettingsCall: 1
    },
    { deltas: ['thrown-text'] }
  ),

  // ----- the input dylib's route, asked directly (the DRM route no preparation reaches) ----------------------
  quiet('input-arg-drm-route-only-logs', {}, { inputArg: { route: 'drm' } }),
  quiet(
    'input-arg-drm-route-wins-over-the-disabled-variable',
    {},
    { inputArg: { route: 'drm', env: { inputFix: 'off' } } }
  ),
  quiet(
    'input-arg-tcp-clone-route-answers-the-dylib-and-logs-nothing',
    {},
    { inputArg: { route: 'tcp-clone' } }
  ),
  quiet(
    'input-arg-env-route-with-the-probe-armed-refuses-the-dylib',
    {},
    {
      inputArg: { route: 'env', env: { probe: '1', experiment: 'key:release' } }
    }
  ),

  // ----- the DRM route's token function, asked directly (97.2-06) ---------------------------------------------
  quiet('drm-tokens-answers-the-tokens', {}, { tokens: {} }),
  quiet(
    'drm-tokens-with-the-input-module',
    {},
    { tokens: { inputModule: true } }
  ),
  quiet(
    'drm-tokens-drops-the-input-module-beside-a-probe',
    {},
    { tokens: { inputModule: true, probe: {} } }
  ),
  quiet(
    'drm-tokens-with-the-probe-and-an-experiment',
    {},
    { tokens: { probe: { experiment: 'key:release' } } }
  ),
  quiet('drm-tokens-shim-missing', {}, { tokens: { shim: 'missing' } }),
  quiet(
    'drm-tokens-steam-dylibs-missing',
    {},
    { tokens: { steamDylibs: { loader: 'missing', renderer: 'file' } } }
  )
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
        const logger = {
          logInfo: logInfo as jest.Mock,
          logWarning: logWarning as jest.Mock
        }
        const { seed, step } = def.inputArg
          ? runInputArgCase(p, def.inputArg, logger)
          : def.tokens
            ? await runTokensCase(p, def.tokens)
            : await runPrepareCase(p, def.spec, logger)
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
