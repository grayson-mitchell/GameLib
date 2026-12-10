/**
 * The bridged Play's launch body oracle (Phase 96-20, 96-21): the `launch_flow` golden family the 96.2 Rust launch op is
 * held to (record before port, 95.3 Pitfall 1). It drives the real `launchBridgeGameBody` over a fake HOME that holds the
 * app's per-game bridge bottle, after the helper cutover (96-17): `ensureLaunchHelperReady` is one
 * `steambridge_helper_ensure` call, so every helper call the launch makes is the recorded rustInvoke the 96.2 launch op
 * replaces with an in-process call.
 *
 * Nothing real runs (T-96-48): the command runner, the process monitors and every rustInvoke are scripted (`launchRig.ts`),
 * the harness rejects an unscripted channel by name, and the bottle is a directory tree inside the profile's fake HOME.
 * Each step records its input, the answer, the rustInvoke calls in order, the frames and notices the launch sent, the
 * `gamelib_bridge.cfg` it wrote (the secret as `<secret>`), the wine launches it asked for (the final settings, the
 * command parts, the start folder, `wait`), the monitor starts and every `backend/logger` line. D-06: the data the Rust
 * launch op takes as input is recorded as data; the DRM-mode and overlay preparation are 97's and appear only as what
 * they hand over. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 */
import { launchBridgeGameBody } from 'backend/storeManagers/steam/gameBridgeLaunch'
import type { BridgeLaunchOptions } from 'backend/storeManagers/steam/gameBridgeLaunch'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { bridgeDeadlines } from 'backend/enginewine/deadline'
import { logError, logInfo, logWarning } from 'backend/logger'
import { checkConnectivityNow } from 'backend/connectivityNow'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles as seedProfileFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { captureBottleLogs } from 'backend/testUtils/steamBridgeOracle/bottleRig'
import {
  LAUNCH_APP,
  LAUNCH_PORT,
  LAUNCH_SECRET,
  buildLaunchHandle,
  readWrittenCfg,
  redactStep,
  scriptLaunchScans,
  seedLaunchBottle,
  seedOverlayOverride,
  type LaunchBottleOptions,
  type LaunchScript
} from 'backend/testUtils/steamBridgeOracle/launchRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

jest.mock('backend/connectivityNow', () => ({
  checkConnectivityNow: jest.fn()
}))

const FAMILY = 'launch_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
const LAUNCH_FLOW_FLOOR = 1

const SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'

/** What the scripted `steambridge_helper_ensure` answers when a case does not say otherwise. */
const ENSURE_READY = {
  status: 'ready',
  ready: true,
  port: LAUNCH_PORT,
  secret: LAUNCH_SECRET
}

/** The placement of a shim that was already in place (no verdict, nothing to persist). */
const PLACED_ALREADY = (shimPath: string) => ({
  status: 'already-placed',
  shimPath,
  drmWrapper: 'none',
  drm: null,
  exeArch: 'x86'
})

const CROSSOVER_SELECTION = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '24.0.2',
  binDir: '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'
}

/** The engine decision of a healthy CrossOver install with no stored override. */
const CROSSOVER_DECISION = {
  kind: 'use',
  selection: CROSSOVER_SELECTION,
  preflight: {
    kind: 'healthy',
    binDir: CROSSOVER_SELECTION.binDir,
    build: '24.0.2',
    trialDaysRemaining: null
  },
  pin: null,
  needsDownload: false,
  override: 'automatic',
  logLines: ['engine=crossover 24.0.2']
}

interface LaunchCase {
  id: string
  tag: GateTag
  script?: LaunchScript
  bottle?: LaunchBottleOptions
  /** Leave the Steam overlay on its default (on). The default is the user's own `off`, so no overlay payload rides along. */
  overlayDefault?: boolean
  /** Leave the bottle tree out: the launch finds no bridge bottle on disk. */
  noBottle?: boolean
  /** Remove the exe after seeding: the bottle is ready but the exe is gone. */
  noExe?: boolean
  opts?: BridgeLaunchOptions
  /** Rust channel replies, by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: Record<string, unknown>
}

const ID = (name: string): string => `launch_flow--${name}`

const CASES: LaunchCase[] = [
  {
    id: ID('tcp-bridge-launch-succeeds'),
    tag: 'launch-verified-relaunch'
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The replies every case starts from: a title whose shim is in place and whose helper answers ready. */
function scriptDefaults(
  p: SteamBridgeOracleProfile,
  exePath: string,
  appId: string
): void {
  scriptLaunchScans(p)
  const shimPath = exePath.replace(/[^/]+$/, 'steam_api.dll')
  p.scriptRust('steambridge_resolve_launch_exe', { exe: exePath })
  p.scriptRust('steambridge_place_shim', PLACED_ALREADY(shimPath))
  p.scriptRust('steambridge_helper_ensure', ENSURE_READY)
  p.scriptRust('steambridge_helper_stop', { stopped: true })
  p.scriptRust('steambridge_redist_install', {
    status: 'settled',
    installed: [],
    failed: []
  })
  p.scriptRust('steamlib_bridge_failed', null)
  p.scriptRust('steamlib_bridge_running', null)
  // The engine: CrossOver is healthy, the bottle is already on it, no deadline fires.
  p.scriptRust('engine_decide_launch', CROSSOVER_DECISION)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('engine_state_record_decision', true)
  p.scriptRust('engine_ledger_mark_running', true)
  p.scriptRust('engine_ledger_mark_stopped', null)
  p.scriptRust('engine_selection_clear', null)
  p.scriptRust('engine_deadline_arm', null)
  p.scriptRust('engine_deadline_cancel', true)
  p.scriptRust('engine_state_publish_overlay_notice', false)
  void appId
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: LaunchCase
): Promise<{ seed: Record<string, string>; steps: GoldenStep[] }> {
  // The recording is platform-stable: pin the host platform and clear the shell overrides a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env[SWITCH]
  delete process.env[SWITCH]
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  try {
    const appId = def.script?.appId ?? LAUNCH_APP
    const seeded = def.noBottle
      ? { exePath: '', seed: {} as Record<string, string> }
      : seedLaunchBottle(p, appId, def.bottle)
    seedProfileFiles(p, {})
    const overlaySeed = def.overlayDefault
      ? {}
      : seedOverlayOverride(p, appId, 'off')
    scriptDefaults(p, seeded.exePath, appId)
    for (const [channel, reply] of Object.entries(def.rust ?? {})) {
      p.scriptRust(channel, reply)
    }
    const logs = captureBottleLogs({
      info: logInfo,
      warn: logWarning,
      error: logError
    })
    const rig = buildLaunchHandle(
      p,
      def.script ?? {},
      checkConnectivityNow as unknown as jest.Mock
    )

    const answer = await launchBridgeGameBody(rig.handle, def.opts)
    // Let the fire-and-forget tails (a deadline arm, a ledger write) settle before the step closes.
    await new Promise<void>((resolve) => setImmediate(resolve))

    const step = recordStep(p, 'launch', { appId, opts: def.opts ?? null }, {})
    step.result = {
      answer,
      cfg: readWrittenCfg(p, appId),
      wineLaunches: rig.takeWineLaunches(),
      monitorStarts: rig.takeMonitorStarts(),
      drmSetups: rig.takeDrmSetups(),
      logs: logs.take()
    }
    return {
      seed: { ...seeded.seed, ...overlaySeed },
      steps: [redactStep(step)]
    }
  } finally {
    engineSelectionView.reset()
    bridgeDeadlines.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[SWITCH]
    else process.env[SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: launch_flow', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(recorded).not.toContain(LAUNCH_SECRET)
      expect(recorded).not.toMatch(/[0-9a-f]{64}/)
      // A launch that reaches a channel the case did not script would be swallowed by a caller that logs and goes on.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { files: seed },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOW_FLOOR)
  })
})
