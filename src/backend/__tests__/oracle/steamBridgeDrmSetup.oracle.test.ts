/**
 * The DRM setup oracle (Phase 97.1-09, D-09, D-12, STM-05): the `drm_setup` golden family the Rust
 * `drm::setup::{run_setup, ensure_downloads}` is held to (record before port, 95 D-03). It drives the real `drmLaunchSetup`
 * and `prefetchDrmDownloads` (`bridge/drm/drmLaunchSetup.ts`) with every sub-step the TypeScript lets a caller override
 * scripted by `steamBridgeOracle/drmRig.ts` (`createSetupRig`): the Mac Steam check, the CrossOver allowlist, the component, the
 * runner, the Valve client, the bottle settings, the two wineserver ends and the stage. The shapes each sub-step answers were
 * pinned by the 97.1-04 to 97.1-08 families; this family pins what only the orchestrator decides: the order, the failure arms,
 * the registry effects, the progress frames and the single `done`. No process is spawned and nothing reaches the network.
 *
 * A step records `{ op, input, result, rust, emits, ... }`:
 * - `drm_launch_setup`: `input` is `{ appId, appFolder, bottleName, exePath, installRoot, installdir, drmWrapper, cegMarkers,
 *   drmExe, script, seedRegistry }` (`script` is the scripted answers, `seedRegistry` the runner dir registered before the
 *   step, absent when the registry carries over from the earlier step); `result` is `{ setup, registryAfter }`, where `setup`
 *   is the ready value (its pass-through members by identifying fields), `{ status: 'not-applicable', mode: 'tcp' }` or
 *   `{ status: 'error', step, cause }`, and `registryAfter` the runner dir registered afterwards (or null);
 * - `drm_prefetch_downloads`: `input` is `{ appId, appFolder, drmWrapper, cegMarkers, script }`; `result` is `{ setup }` with
 *   `{ status: 'ok' }`, `{ status: 'not-applicable' }` or `{ status: 'error', step, cause }`.
 *
 * `rust` holds every sub-step call in call order (`drm_setup_<dep>`, the identifying arguments, the scripted reply); `emits`
 * holds the `gameStatusUpdate` frames (the two `drm-setup` contexts, and the one terminal `done` of a failure after progress).
 *
 * What the TypeScript did not do and the Rust does is not recorded: the failure notice (the TypeScript's launch body sent it,
 * the Rust setup does; the `notices` family pins its words) and the quit arm.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import {
  createSteamDrm,
  type DrmLaunchSetupInput
} from 'backend/storeManagers/steam/bridge/drm/drmLaunchSetup'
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
import {
  createSetupRig,
  SETUP_DEFAULTS,
  setupScriptWithDefaults,
  type SetupScript
} from 'backend/testUtils/steamBridgeOracle/drmRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_setup'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_SETUP_FLOOR = 43

const ID = (name: string): string => `${FAMILY}--${name}`

// ---------------------------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------------------------

const APP = '1234'
const FOLDER = '/home/tester/GameLib'
const BOTTLE = 'GameLibSteamBridge-1234'
const INSTALL =
  '/home/tester/bottles/GameLibSteamBridge-1234/drive_c/Program Files (x86)/Steam/steamapps/common/Grim Dawn'
const EXE = `${INSTALL}/Game.exe`
const SHIPPING = `${INSTALL}/Binaries/Win64/Game-Win64-Shipping.exe`

const R1 = SETUP_DEFAULTS.runnerDir
const R2 = '/home/tester/GameLib/steam-bridge/drm/runners/crossover-26.2.0.1000'

/** Every download is fresh: the component and the runner report `Compatibility runner`, the Valve client its own. */
const DOWNLOADS: SetupScript = {
  component: {
    dir: SETUP_DEFAULTS.componentDir,
    source: 'download',
    fetchStart: true
  },
  runner: { dir: R1, source: 'clone', cloneStart: true },
  valve: {
    dir: SETUP_DEFAULTS.valveDir,
    version: SETUP_DEFAULTS.valveVersion,
    source: 'download',
    fetchStart: true
  }
}

const err = (step: string, cause: string) => ({ error: { step, cause } })

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

type Wrapper = 'steamstub' | 'none' | null

interface LaunchOver {
  appId?: string
  appFolder?: string
  bottleName?: string
  exePath?: string
  drmWrapper?: Wrapper
  cegMarkers?: string[]
  drmExe?: string | null
}

interface LaunchStep {
  kind: 'launch'
  over?: LaunchOver
  script?: SetupScript
  /** The runner dir registered before the step; absent carries the registry over. */
  seedRegistry?: string | null
}

interface PrefetchStep {
  kind: 'prefetch'
  over?: LaunchOver
  script?: SetupScript
}

type Step = LaunchStep | PrefetchStep

interface SetupCase {
  id: string
  tag?: GateTag
  steps: Step[]
}

const launch = (
  script: SetupScript = {},
  seedRegistry?: string | null,
  over: LaunchOver = {}
): LaunchStep => ({ kind: 'launch', script, over, seedRegistry })

const prefetch = (
  script: SetupScript = {},
  over: LaunchOver = {}
): PrefetchStep => ({ kind: 'prefetch', script, over })

const CASES: SetupCase[] = [
  // The success arms and the progress frames.
  { id: ID('ready'), steps: [launch(DOWNLOADS, null)] },
  { id: ID('ready-all-cached'), steps: [launch({}, null)] },
  {
    id: ID('the-component-and-the-runner-share-one-context-frame'),
    steps: [
      launch(
        {
          component: {
            dir: SETUP_DEFAULTS.componentDir,
            source: 'download',
            fetchStart: true
          },
          runner: { dir: R1, source: 'clone', cloneStart: true }
        },
        null
      )
    ]
  },
  {
    id: ID('ready-with-only-the-valve-client-downloaded'),
    steps: [
      launch(
        {
          valve: {
            dir: SETUP_DEFAULTS.valveDir,
            version: SETUP_DEFAULTS.valveVersion,
            source: 'download',
            fetchStart: true
          }
        },
        null
      )
    ]
  },
  {
    id: ID('ready-with-only-the-runner-cloned'),
    steps: [
      launch({ runner: { dir: R1, source: 'clone', cloneStart: true } }, null)
    ]
  },

  // Step 1: Mac Steam.
  {
    id: ID('steam-not-running'),
    steps: [launch({ steam: false }, R1)]
  },
  {
    id: ID('steam-probe-error'),
    steps: [launch({ steam: { throws: 'pgrep exited 2' } }, R1)]
  },

  // Step 2: the CrossOver allowlist.
  {
    id: ID('unsupported-crossover-clears-the-registered-runner'),
    steps: [
      launch(
        {
          crossover: err(
            'unsupported-crossover',
            'installed 25.1.0 supported 26.3.0.39832'
          )
        },
        R1
      )
    ]
  },
  {
    id: ID('unsupported-crossover-with-nothing-registered'),
    steps: [
      launch(
        { crossover: err('unsupported-crossover', 'CrossOver not found') },
        null
      )
    ]
  },

  // Step 3: the component.
  {
    id: ID('component-missing-before-any-progress'),
    steps: [
      launch(
        { component: err('component-missing', 'download failed: network') },
        R1
      )
    ]
  },
  {
    id: ID('component-missing-after-progress-sends-one-done'),
    steps: [
      launch(
        {
          component: {
            ...err('component-missing', 'download failed: network'),
            fetchStart: true
          }
        },
        R1
      )
    ]
  },
  {
    id: ID('component-verify-after-progress-sends-one-done'),
    steps: [
      launch(
        {
          component: {
            ...err('component-verify', 'archive hash mismatch'),
            fetchStart: true
          }
        },
        R1
      )
    ]
  },

  // Step 4: the runner.
  {
    id: ID('runner-clone-clears-the-registered-runner'),
    steps: [
      launch(
        {
          component: {
            dir: SETUP_DEFAULTS.componentDir,
            source: 'download',
            fetchStart: true
          },
          runner: {
            ...err('runner-clone', 'cp failed'),
            cloneStart: true
          }
        },
        R1
      )
    ]
  },
  {
    id: ID('runner-patch-clears-the-registered-runner'),
    steps: [
      launch(
        {
          runner: {
            ...err('runner-patch', 'ntdll patch failed'),
            cloneStart: true
          }
        },
        R1
      )
    ]
  },
  {
    id: ID('runner-clone-with-nothing-registered'),
    steps: [launch({ runner: err('runner-clone', 'cp failed') }, null)]
  },

  // Step 5: the Valve client.
  {
    id: ID('valve-fetch-after-progress-sends-one-done'),
    steps: [
      launch(
        {
          valve: {
            ...err('valve-fetch', 'all Valve CDN bases failed: network'),
            fetchStart: true
          }
        },
        R1
      )
    ]
  },
  {
    id: ID('valve-verify-after-an-earlier-download-sends-one-done'),
    steps: [
      launch(
        {
          ...DOWNLOADS,
          valve: {
            ...err('valve-verify', 'package hash mismatch'),
            fetchStart: true
          }
        },
        R1
      )
    ]
  },
  {
    id: ID('valve-fetch-before-any-progress'),
    steps: [
      launch({ valve: err('valve-fetch', 'all Valve CDN bases failed') }, R1)
    ]
  },

  // Step 6: the bottle.
  {
    id: ID('bottle-stage-failure-keeps-the-runner-it-registered'),
    steps: [
      launch(
        { stage: err('bottle-stage', 'bottle is not a 64-bit prefix') },
        null
      )
    ]
  },
  {
    id: ID('bottle-stage-failure-after-progress-sends-one-done'),
    steps: [
      launch(
        { ...DOWNLOADS, stage: err('bottle-stage', 'reg add timed out') },
        null
      )
    ]
  },
  {
    id: ID('bottle-settings-failure-touches-nothing'),
    steps: [launch({ settings: { throws: 'invalid DRM runner' } }, R2)]
  },
  {
    id: ID('a-runner-change-ends-the-previous-runners-wineserver'),
    steps: [launch({}, R2)]
  },
  {
    id: ID('the-same-runner-ends-only-the-stock-wineserver'),
    steps: [launch({}, R1)]
  },
  {
    id: ID('a-relaunch-in-the-same-boot-ends-the-stock-wineserver-again'),
    steps: [launch({}, null), launch({})]
  },
  {
    id: ID('a-failed-relaunch-leaves-the-registered-runner'),
    steps: [
      launch({}, null),
      launch({ steam: false }),
      launch({ valve: err('valve-fetch', 'all Valve CDN bases failed') })
    ]
  },
  {
    id: ID('the-extra-exe-dir-is-the-shipping-exes-folder'),
    steps: [launch({}, null, { drmExe: SHIPPING })]
  },
  {
    id: ID('a-drm-exe-that-is-the-exe-adds-no-dir'),
    steps: [launch({}, null, { drmExe: EXE })]
  },

  // The mode gate.
  {
    id: ID('a-title-without-a-wrapper-clears-a-stale-runner'),
    steps: [launch({}, R1, { drmWrapper: 'none' })]
  },
  {
    id: ID('an-exe-that-did-not-read-stays-on-tcp'),
    steps: [launch({}, R1, { drmWrapper: null })]
  },
  {
    id: ID('a-ceg-exe-never-takes-the-drm-mode'),
    steps: [launch({}, R1, { cegMarkers: ['CEG'] })]
  },
  {
    id: ID('not-applicable-with-nothing-registered'),
    steps: [launch({}, null, { drmWrapper: 'none' })]
  },

  // Invalid input.
  {
    id: ID('invalid-app-id'),
    steps: [launch({}, R1, { appId: 'abc' })]
  },
  {
    id: ID('invalid-bottle-name'),
    steps: [launch({}, R1, { bottleName: '' })]
  },
  {
    id: ID('invalid-app-folder'),
    steps: [launch({}, R1, { appFolder: 'relative/GameLib' })]
  },
  {
    id: ID('invalid-exe-path'),
    steps: [launch({}, R1, { exePath: 'Game.exe' })]
  },

  // The prefetch half (D-15).
  { id: ID('prefetch-ok'), steps: [prefetch(DOWNLOADS)] },
  { id: ID('prefetch-all-cached-sends-no-progress'), steps: [prefetch({})] },
  {
    id: ID('prefetch-not-applicable'),
    steps: [prefetch({}, { drmWrapper: 'none' })]
  },
  {
    id: ID('prefetch-unsupported-crossover'),
    steps: [
      prefetch({
        crossover: err(
          'unsupported-crossover',
          'installed 25.1.0 supported 26.3.0.39832'
        )
      })
    ]
  },
  {
    id: ID('prefetch-component-missing'),
    steps: [
      prefetch({
        component: {
          ...err('component-missing', 'download failed: network'),
          fetchStart: true
        }
      })
    ]
  },
  {
    id: ID('prefetch-runner-clone'),
    steps: [
      prefetch({
        ...DOWNLOADS,
        runner: { ...err('runner-clone', 'cp failed'), cloneStart: true }
      })
    ]
  },
  {
    id: ID('prefetch-valve-fetch'),
    steps: [
      prefetch({
        valve: {
          ...err('valve-fetch', 'all Valve CDN bases failed'),
          fetchStart: true
        }
      })
    ]
  },
  {
    id: ID('prefetch-invalid-input'),
    steps: [prefetch({}, { appId: 'x' })]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------------------------

interface StepResultOk {
  status: 'ok'
  mode: string
  appId: string
  crossover: { crossoverBuild: string }
  component: { componentDir: string; source: string }
  runner: { runnerDir: string; source: string }
  valveClient: { clientDir: string; manifestVersion: string; source: string }
  bottle: Record<string, unknown>
  bottleSettings: unknown
  launchForm: string
  anchor: { crossover: string; client: string }
  progressSent: boolean
}

/** The setup's answer by the fields that identify each pass-through member (the Rust writes the same shape). */
function digest(result: { status: string }): unknown {
  if (result.status !== 'ok') return result
  const r = result as unknown as StepResultOk
  return {
    status: 'ok',
    mode: r.mode,
    appId: r.appId,
    crossover: { crossoverBuild: r.crossover.crossoverBuild },
    component: {
      componentDir: r.component.componentDir,
      source: r.component.source
    },
    runner: { runnerDir: r.runner.runnerDir, source: r.runner.source },
    valveClient: {
      clientDir: r.valveClient.clientDir,
      manifestVersion: r.valveClient.manifestVersion,
      source: r.valveClient.source
    },
    bottle: r.bottle,
    bottleSettings: r.bottleSettings,
    launchForm: r.launchForm,
    anchor: r.anchor,
    progressSent: r.progressSent
  }
}

const wrapperOf = (w: Wrapper | undefined): 'steamstub' | 'none' | undefined =>
  w === null ? undefined : (w ?? 'steamstub')

function inputOf(over: LaunchOver | undefined) {
  const o = over ?? {}
  return {
    appId: o.appId ?? APP,
    appFolder: o.appFolder ?? FOLDER,
    bottleName: o.bottleName ?? BOTTLE,
    exePath: o.exePath ?? EXE,
    installRoot: INSTALL,
    installdir: 'Grim Dawn',
    drmWrapper: o.drmWrapper === undefined ? 'steamstub' : o.drmWrapper,
    cegMarkers: o.cegMarkers ?? [],
    drmExe: o.drmExe ?? null
  }
}

/** The one DRM instance of a case: its in-flight map is the TypeScript's per-boot state. */
function newDrm(p: SteamBridgeOracleProfile) {
  return createSteamDrm({
    requestRustInvoke: p.requestRustInvoke,
    runner: { run: jest.fn() },
    aborts: { create: jest.fn(), delete: jest.fn() }
  } as never)
}

async function runStep(
  p: SteamBridgeOracleProfile,
  drm: ReturnType<typeof newDrm>,
  step: Step,
  registered: { dir: string | null }
): Promise<GoldenStep> {
  const input = inputOf(step.over)
  const script = setupScriptWithDefaults(step.script ?? {})
  if (step.kind === 'prefetch') {
    const rig = createSetupRig(p, script, null)
    const result = await drm.prefetchDrmDownloads(
      {
        appId: input.appId,
        appFolder: input.appFolder,
        drmWrapper: wrapperOf(input.drmWrapper),
        cegMarkers: input.cegMarkers
      },
      rig.deps as never
    )
    return recordStep(
      p,
      'drm_prefetch_downloads',
      {
        appId: input.appId,
        appFolder: input.appFolder,
        drmWrapper: input.drmWrapper,
        cegMarkers: input.cegMarkers,
        script
      },
      { setup: result }
    )
  }
  if (step.seedRegistry !== undefined) registered.dir = step.seedRegistry
  const rig = createSetupRig(p, script, registered.dir)
  const setupInput: DrmLaunchSetupInput = {
    appId: input.appId,
    appFolder: input.appFolder,
    bottleName: input.bottleName,
    exePath: input.exePath,
    installRoot: input.installRoot,
    installdir: input.installdir,
    drmWrapper: wrapperOf(input.drmWrapper),
    cegMarkers: input.cegMarkers,
    ...(input.drmExe ? { drmExe: input.drmExe } : {})
  }
  const result = await drm.drmLaunchSetup(setupInput, rig.deps as never)
  registered.dir = rig.registered()
  return recordStep(
    p,
    'drm_launch_setup',
    {
      ...input,
      script,
      ...(step.seedRegistry !== undefined
        ? { seedRegistry: step.seedRegistry }
        : {})
    },
    { setup: digest(result), registryAfter: rig.registered() }
  )
}

describe('steam bridge oracle: drm_setup', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const drm = newDrm(p)
      const registered = { dir: null as string | null }
      const steps: GoldenStep[] = []
      for (const step of def.steps) {
        steps.push(await runStep(p, drm, step, registered))
      }
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(recorded).not.toMatch(/\/private\/var/)
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed: { config: null, library: null, stores: {}, files: {} },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_SETUP_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_SETUP_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_SETUP_FLOOR)
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
