/**
 * The pure DRM vectors oracle (Phase 97.1-03, D-13): the `drm_pure` golden family the Rust `drm::{mode, env, paths,
 * registry}` modules are held to (record before port, 95 D-03). It drives the real `steamclientLayerMode.ts`,
 * `gameDrmLaunch.ts`, `drmPaths.ts` and `drmRegistry.ts` exports. Pure values in, values out: no rig, no spawn, no wine,
 * no CrossOver and no file (the DRM boundary: nothing here reads a game or the installed CrossOver).
 *
 * A step records `{ op, input, result }`:
 * - `format_bridge_drm_anchor`: `input` is `{ fields }`, `result` is the anchor line or `null`;
 * - `drm_notice_reason`: `input` is `{ step }`, `result` is `drm-<step>`;
 * - `drm_step_error`: `input` is `{ step, cause }`, `result` is `{ status: 'error', step, cause }` (the cause normalised);
 * - `drm_bottle_win_path`: `input` is `{ bottleDir, hostPath }`, `result` is the `C:\` path or `null`;
 * - `drm_wine_debug_from_env`: `input` is `{ value }` (`null` for an unset variable), `result` is the value or `null`;
 * - `drm_env_constants`: `input` is `{}`, `result` is the channel words and the Mac Steam client sub-path;
 * - `drm_launch_environment`: `input` is the builder's input (the live form `bin/wine+CX_BOTTLE`, the `not-needed` path
 *   channel and the `dll-option` overrides channel are fixed, so they are not in it) plus `wineDebug` (the raw
 *   `GAMELIB_DRM_WINEDEBUG` value or `null`) and the two Windows paths. `result` is what `gameBridgeWineLaunch.ts` hands
 *   the wine command: `{ status: 'ok', env, wrapperArgs, commandParts }` or `{ status: 'error', cause }`. The record is
 *   composed in this file from the real `buildDrmLaunchEnvironment`, `drmWineDebugFromEnv` and the `commandParts` line of
 *   the launch, in the order that launch runs them;
 * - `build_drm_paths`: `input` is `{ appFolder, valveClient, runner, component, trace }` (the values each getter is probed
 *   with), `result` is `null` or the roots and every getter's answer;
 * - `steamclient_layer_component_id`, `new_drm_launch_id`: one value in, the answer out;
 * - `drm_registry_constants`: `input` is `{}`, `result` is every exported constant of `drmRegistry.ts`;
 * - `build_drm_registry_commands`: `input` is `{}`, `result` is the four argv arrays;
 * - `drm_registry_mismatches`, `drm_registry_staged_in_user_reg`: `input` is `{ text }`;
 * - `drm_registry_mismatches_sized`: the same over a generated text (`input` is `{ chars }`: that many spaces), so the
 *   64 MiB cap is held without a 64 MiB golden;
 * - `is_phase52_forwarder_bytes`: `input` is `{ bytes }` (base64), `result` is a boolean.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  DRM_DLLOVERRIDES_CHANNEL,
  DRM_DLLPATH_CHANNEL,
  MAC_STEAM_CLIENT_SUBPATH,
  buildDrmLaunchEnvironment,
  drmBottleWinPath,
  drmWineDebugFromEnv
} from 'backend/storeManagers/steam/gameDrmLaunch'
import { DRM_LAUNCH_FORM } from 'backend/storeManagers/steam/bridgeBottle'
import {
  drmNoticeReason,
  drmStepError,
  formatBridgeDrmAnchor,
  type BridgeDrmAnchorFields,
  type DrmStep
} from 'backend/storeManagers/steam/bridge/drm/steamclientLayerMode'
import {
  buildDrmPaths,
  newDrmLaunchId,
  steamclientLayerComponentId
} from 'backend/storeManagers/steam/bridge/drm/drmPaths'
import {
  DRM_COMPONENT_FILES,
  DRM_HELPER_WIN,
  DRM_REG_ADD_RETRIES,
  DRM_REG_ADD_TIMEOUT_MS,
  DRM_STEAM_DIR_SEGMENTS,
  DRM_STEAM_DIR_WIN,
  DRM_STEAMCLIENT64_WIN,
  DRM_VALVE_FILES,
  MAX_USER_REG_BYTES,
  buildDrmRegistryCommands,
  drmRegistryMismatches,
  drmRegistryStagedInUserReg,
  isPhase52ForwarderBytes
} from 'backend/storeManagers/steam/bridge/drm/drmRegistry'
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

const FAMILY = 'drm_pure'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_PURE_FLOOR = 2

const ID = (name: string): string => `${FAMILY}--${name}`

const APP = '219990'
/** A synthetic home, never the profile's: a recorded path must not hold a real one. */
const HOME = '/h'
const APP_FOLDER = '/g/a b/Library/Application Support/GameLib'
const TRACE_FILE = `${APP_FOLDER}/steam-bridge/drm/trace/${APP}-1700000000000.log`
const MAC_STEAM_CLIENT_DIR = [HOME, ...MAC_STEAM_CLIENT_SUBPATH].join('/')
const BOTTLE_DIR = `${APP_FOLDER}/bottles/GameLibSteamBridge-${APP}`
const STEAM_DIR_HOST = `${BOTTLE_DIR}/drive_c/${DRM_STEAM_DIR_SEGMENTS.join('/')}`
const RUNNER_LIB = `${APP_FOLDER}/steam-bridge/drm/runners/crossover-26.3.0.39832/CrossOver/lib/wine`
const WINDOWS_DLL_DIR = `${RUNNER_LIB}/x86_64-windows`
const UNIX_DLL_DIR = `${RUNNER_LIB}/x86_64-unix`
const GAME_EXE = `${BOTTLE_DIR}/drive_c/Program Files (x86)/Steam/steamapps/common/Demo/Demo.exe`

interface EnvInput {
  appId: string
  traceFile: string
  macSteamClientDir: string
  steamDirHost: string
  windowsDllDir: string
  unixDllDir: string
  base: Array<{ key: string; value: string }>
  overlayTokens?: string[]
  wineDebug: string | null
  helperWinPath: string
  gameWinPath: string
}

/** A launch input every field of which is valid; a case changes what it is about. */
const ENV: EnvInput = {
  appId: APP,
  traceFile: TRACE_FILE,
  macSteamClientDir: MAC_STEAM_CLIENT_DIR,
  steamDirHost: STEAM_DIR_HOST,
  windowsDllDir: WINDOWS_DLL_DIR,
  unixDllDir: UNIX_DLL_DIR,
  base: [
    { key: 'WINEESYNC', value: '1' },
    { key: 'MTL_HUD_ENABLED', value: '0' }
  ],
  wineDebug: null,
  helperWinPath: DRM_HELPER_WIN,
  gameWinPath:
    'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Demo\\Demo.exe'
}

const withEnv = (change: Partial<EnvInput>): EnvInput => ({ ...ENV, ...change })

/**
 * What `gameBridgeWineLaunch.ts` does with a DRM launch, in its order: the environment builder over the live form and
 * channels, the allowlisted `GAMELIB_DRM_WINEDEBUG` appended after it, then the command parts. A refusal answers the
 * builder's own cause.
 */
function launchEnvironment(input: EnvInput):
  | {
      status: 'ok'
      env: Array<{ key: string; value: string }>
      wrapperArgs: string[]
      commandParts: string[]
    }
  | { status: 'error'; cause: string } {
  const built = buildDrmLaunchEnvironment({
    appId: input.appId,
    traceFile: input.traceFile,
    macSteamClientDir: input.macSteamClientDir,
    steamDirHost: input.steamDirHost,
    windowsDllDir: input.windowsDllDir,
    unixDllDir: input.unixDllDir,
    launchForm: DRM_LAUNCH_FORM,
    dllPathChannel: DRM_DLLPATH_CHANNEL,
    dllOverridesChannel: DRM_DLLOVERRIDES_CHANNEL,
    base: input.base,
    ...(input.overlayTokens ? { overlayTokens: input.overlayTokens } : {})
  })
  if (built.status === 'error') return { status: 'error', cause: built.cause }
  let env = built.enviromentOptions
  const wineDebug = drmWineDebugFromEnv(input.wineDebug ?? undefined)
  if (wineDebug) env = [...env, { key: 'WINEDEBUG', value: wineDebug }]
  return {
    status: 'ok',
    env,
    wrapperArgs: built.commandPrefix,
    commandParts: [
      ...built.commandPrefix,
      input.helperWinPath,
      input.gameWinPath
    ]
  }
}

interface PathsProbe {
  appFolder: string
  valveClient: string[]
  runner: string[]
  component: string[]
  trace: Array<[string, string]>
}

interface Ctx {
  anchor(fields: BridgeDrmAnchorFields): void
  noticeReason(step: DrmStep): void
  stepError(step: DrmStep, cause: string): void
  bottleWinPath(bottleDir: string, hostPath: string): void
  wineDebug(value: string | null): void
  envConstants(): void
  launch(input: EnvInput): void
  paths(probe: PathsProbe): void
  componentId(build: string): void
  launchId(now: number): void
  registryConstants(): void
  registryCommands(): void
  mismatches(text: string): void
  mismatchesSized(chars: number): void
  forwarder(bytes: Buffer): void
}

interface PureCase {
  id: string
  run(ctx: Ctx): void
}

const ANCHOR: BridgeDrmAnchorFields = {
  appId: APP,
  crossover: '26.3.0.39832',
  client: '1761084000',
  trace: TRACE_FILE
}

const CASES: PureCase[] = [
  {
    id: ID('launch-environment-for-a-steamstub-title'),
    run: (c) => {
      // The chain a launch takes: the game's Windows path first, then the environment and the command parts.
      c.bottleWinPath(BOTTLE_DIR, GAME_EXE)
      c.launch(ENV)
    }
  },
  {
    id: ID('anchor-line'),
    run: (c) => {
      c.anchor(ANCHOR)
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: PureCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  def.run({
    anchor: (fields) => {
      rec('format_bridge_drm_anchor', { fields }, formatBridgeDrmAnchor(fields))
    },
    noticeReason: (step) => {
      rec('drm_notice_reason', { step }, drmNoticeReason(step))
    },
    stepError: (step, cause) => {
      rec('drm_step_error', { step, cause }, drmStepError(step, cause))
    },
    bottleWinPath: (bottleDir, hostPath) => {
      rec(
        'drm_bottle_win_path',
        { bottleDir, hostPath },
        drmBottleWinPath(bottleDir, hostPath)
      )
    },
    wineDebug: (value) => {
      rec(
        'drm_wine_debug_from_env',
        { value },
        drmWineDebugFromEnv(value ?? undefined) ?? null
      )
    },
    envConstants: () => {
      rec(
        'drm_env_constants',
        {},
        {
          dllpathChannel: DRM_DLLPATH_CHANNEL,
          dlloverridesChannel: DRM_DLLOVERRIDES_CHANNEL,
          launchForm: DRM_LAUNCH_FORM,
          macSteamClientSubpath: [...MAC_STEAM_CLIENT_SUBPATH]
        }
      )
    },
    launch: (input) => {
      rec('drm_launch_environment', input, launchEnvironment(input))
    },
    paths: (probe) => {
      const paths = buildDrmPaths(probe.appFolder)
      rec(
        'build_drm_paths',
        probe,
        paths === null
          ? null
          : {
              root: paths.root,
              valveClientRoot: paths.valveClientRoot,
              runnersRoot: paths.runnersRoot,
              componentRoot: paths.componentRoot,
              traceRoot: paths.traceRoot,
              valveClientDirs: probe.valveClient.map((v) =>
                paths.valveClientDir(v)
              ),
              runnerDirs: probe.runner.map((b) => paths.runnerDir(b)),
              runnerAppPaths: probe.runner.map((b) => paths.runnerAppPath(b)),
              componentDirs: probe.component.map((i) => paths.componentDir(i)),
              traceFiles: probe.trace.map(([a, l]) => paths.traceFile(a, l))
            }
      )
    },
    componentId: (build) => {
      rec(
        'steamclient_layer_component_id',
        { build },
        steamclientLayerComponentId(build)
      )
    },
    launchId: (now) => {
      rec('new_drm_launch_id', { now }, newDrmLaunchId(now))
    },
    registryConstants: () => {
      rec(
        'drm_registry_constants',
        {},
        {
          steamDirSegments: [...DRM_STEAM_DIR_SEGMENTS],
          steamDirWin: DRM_STEAM_DIR_WIN,
          steamclient64Win: DRM_STEAMCLIENT64_WIN,
          helperWin: DRM_HELPER_WIN,
          valveFiles: [...DRM_VALVE_FILES],
          componentFiles: [...DRM_COMPONENT_FILES],
          regAddTimeoutMs: DRM_REG_ADD_TIMEOUT_MS,
          regAddRetries: DRM_REG_ADD_RETRIES,
          maxUserRegBytes: MAX_USER_REG_BYTES
        }
      )
    },
    registryCommands: () => {
      rec('build_drm_registry_commands', {}, buildDrmRegistryCommands())
    },
    mismatches: (text) => {
      rec('drm_registry_mismatches', { text }, drmRegistryMismatches(text))
      rec(
        'drm_registry_staged_in_user_reg',
        { text },
        drmRegistryStagedInUserReg(text)
      )
    },
    mismatchesSized: (chars) => {
      rec(
        'drm_registry_mismatches_sized',
        { chars },
        drmRegistryMismatches(' '.repeat(chars))
      )
    },
    forwarder: (bytes) => {
      rec(
        'is_phase52_forwarder_bytes',
        { bytes: bytes.toString('base64') },
        isPhase52ForwarderBytes(bytes)
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: drm_pure', () => {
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
    syncManifest(FAMILY, CASE_IDS, DRM_PURE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_PURE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_PURE_FLOOR)
  })

  it('pins the live launch form the Rust port builds', () => {
    expect(DRM_LAUNCH_FORM).toBe('bin/wine+CX_BOTTLE')
    expect(DRM_DLLPATH_CHANNEL).toBe('not-needed')
    expect(DRM_DLLOVERRIDES_CHANNEL).toBe('dll-option')
  })
})
