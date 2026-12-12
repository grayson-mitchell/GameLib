/**
 * The bridged Play's launch head oracle (Phase 97-01): the `launch_head` golden family the 97 Rust head (`head::run`, 97-10)
 * and its engine (97-09) are held to (record before port, 95 D-03). It drives the real `launchBridgeGame` (the G26 gate,
 * `launchBridgeGameBody` and `fireBridgeWineLaunch`) over a fake HOME that holds the app's per-game bridge bottle
 * (`GameLibSteamBridge-<appId>`), and `launchBridgeWithoutSteam` for the without-Steam route Rust hands over.
 *
 * What a step records, in order within each list (T-97-01: nothing real runs, no wine, no CrossOver, no helper, no Steam;
 * every rustInvoke is scripted and the harness rejects an unscripted channel by name):
 * - `rust`: every rustInvoke the head made, `{ channel, args, reply }`, in call order. The settle cancel, the running-set
 *   report, the exe resolve, the engine decision, the shim placement and the verdict reads are all here.
 * - `launchInput`: the exact `steambridge_launch` payload (the `LaunchInput` the Rust head must build), or `null` when the
 *   head never reached the op. It is the same value as the `steambridge_launch` entry's args in `rust`, lifted so a replay
 *   reads it without searching.
 * - `emits` (the frames the head sent, dialogs included: `showDialog` with an ack id counted `ack-N`), `notifies` (the
 *   toasts), `windowRaises` (the main-window raises), `wineCommands` (the known-fix verbs and registry writes the head ran
 *   itself; the launch's own wine spawn is the op's), `drmSetups` (the input the DRM-mode setup was handed, 97.1's) and
 *   `logs` (every `backend/logger` line, in call order).
 * - `files.created` / `files.removed`, and `seed` (the bottle files, the overlay choice, the fix files, the stores), so a
 *   Rust replay seeds its ports from the golden alone.
 *
 * The overlay is 97.2's to record and port (D-13): every case that reaches the TCP arm seeds the per-title
 * `steamOverlayOverride: 'off'`, so `prepareTcpOverlay` prepares no overlay clone and the payload's `arms.overlay` is
 * false. The connectivity reading is the case's own (`backend/connectivityNow` is mocked, so no DNS lookup runs).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { launchBridgeGame } from 'backend/storeManagers/steam/gameBridgeLaunchGate'
import type { BridgeLaunchOptions } from 'backend/storeManagers/steam/gameBridgeLaunch'
import { engineSelectionView } from 'backend/enginewine/selectionView'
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
import {
  HEAD_APP,
  createHeadRig,
  headExePath,
  scriptHeadScans,
  seedBridgeVerdictStore,
  seedGameEnv,
  seedHeadBottle,
  seedKnownFix,
  seedKnownFixProfile,
  seedOverlayOverride,
  type HeadBottleOptions,
  type HeadScript
} from 'backend/testUtils/steamBridgeOracle/headRig'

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

const FAMILY = 'launch_head'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const LAUNCH_HEAD_FLOOR = 1

const OTHER_SESSION_SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'

/** What a case's scripted replies are built from: the app's exe, the shim beside it and the profile root. */
interface CaseContext {
  exePath: string
  shimPath: string
  appId: string
  home: string
}

/** One thing a case does with the head. */
type HeadCall = { op: 'play'; opts?: BridgeLaunchOptions }

interface HeadCase {
  id: string
  tag: GateTag
  script?: HeadScript
  bottle?: HeadBottleOptions
  /** Leave the bottle tree out: the head finds no bridge bottle on disk. */
  noBottle?: boolean
  /** Files under the fake HOME outside the bottle (path relative to `<HOME>`, content). */
  extraFiles?: Record<string, string>
  /** The title's local tier-2 known-fix profile: its `shimFeatures` become `fix.` lines in the helper payload. */
  knownFixProfile?: Record<string, unknown>
  /** The title's local tier-1 known fix: its env, launch arguments, verbs and exe override reach the payload. */
  knownFix?: Record<string, unknown>
  /** The title's per-game env (Settings > Advanced > Environment variables). */
  gameEnv?: Array<{ key: string; value: string }>
  /** The persisted `bridge` verdict of the app's Steam metadata entry. */
  bridgeVerdict?: (ctx: CaseContext) => Record<string, unknown>
  /** What the head does, in order. Default one plain Play. */
  calls?: HeadCall[]
  /** Rust channel replies, by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: (ctx: CaseContext) => Record<string, unknown>
}

const ID = (name: string): string => `launch_head--${name}`

/** A scan verdict as the placement persists it: a clean 32-bit title, nothing stubbed. */
const CLEAN_VERDICT = {
  status: 'clean',
  arch: 'x86',
  missingSymbols: [],
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: '53858936e3f3',
  scannedAt: '2026-11-29T12:00:00.000Z'
}

/** A fresh placement that carries a verdict with an interface-version pool the helper payload must hand to the shim. */
const PLACED_WITH_VERDICT = (shimPath: string) => ({
  status: 'placed',
  shimPath,
  verdict: {
    ...CLEAN_VERDICT,
    interfaceVersions: {
      SteamUser: 'SteamUser019',
      SteamUtils: 'SteamUtils008'
    }
  },
  exeArch: 'x86',
  drmWrapper: 'none',
  drm: null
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

const CASES: HeadCase[] = [
  // ---- the tracer: one TCP Play from the settle cancel to the launch op's payload ----
  {
    id: ID('tcp-plain-plays'),
    tag: 'launch-verified-relaunch'
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The replies every case starts from: a healthy CrossOver title whose shim was just placed, online, no engine override. */
function scriptDefaults(p: SteamBridgeOracleProfile, ctx: CaseContext): void {
  scriptHeadScans(p)
  p.scriptRust('steambridge_bottle_settle', { cancelled: true })
  p.scriptRust('steamlib_bridge_running', null)
  p.scriptRust('steambridge_session_phase', { phase: null })
  p.scriptRust('steambridge_resolve_launch_exe', { exe: ctx.exePath })
  p.scriptRust('steambridge_place_shim', PLACED_WITH_VERDICT(ctx.shimPath))
  // The owner's session answer carries the app's flag at a rising `rev`, as the mirror applies it.
  let rev = 0
  p.scriptRust('steamlib_bridge_failed', (args: unknown) => {
    rev += 1
    return {
      rev,
      inFlight: false,
      aborted: false,
      bridgeFailed: (args as [{ op: string }])[0].op === 'mark'
    }
  })
  p.scriptRust('knownfix_report_detected', 'disabled')
  // The engine: CrossOver is healthy, the bottle is already on it.
  p.scriptRust('engine_decide_launch', CROSSOVER_DECISION)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('engine_state_record_decision', true)
  p.scriptRust('engine_is_crossover_missing', false)
  p.scriptRust('engine_preflight_crossover', CROSSOVER_DECISION.preflight)
  p.scriptRust('engine_selection_clear', null)
  // The runner check a TCP launch makes ends the bottle's old wineserver session first: nothing was running.
  p.scriptRust('steambridge_bottle_stop', { killed: true })
  // The launch op: started, generation 1, the helper ready.
  p.scriptRust('steambridge_launch', {
    started: true,
    generation: 1,
    helper: 'ready'
  })
}

/** The `{ level, message }` list of the logger mock's calls since the last take, in call order across the three levels. */
function captureLogs(): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', logInfo as unknown as jest.Mock],
    ['warn', logWarning as unknown as jest.Mock],
    ['error', logError as unknown as jest.Mock]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/** Lets the head's fire-and-forget tails (the running-set sync, a dialog's dynamic import) settle. */
async function settleTails(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: HeadCase
): Promise<{
  seed: Record<string, string>
  stores: Record<string, unknown>
  steps: GoldenStep[]
}> {
  // The recording is platform-stable: pin the host platform and clear the shell overrides a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env[OTHER_SESSION_SWITCH]
  delete process.env[OTHER_SESSION_SWITCH]
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  try {
    const appId = def.script?.appId ?? HEAD_APP
    const seeded = def.noBottle
      ? { seed: {} as Record<string, string> }
      : seedHeadBottle(p, appId, def.bottle)
    const extraSeed = seedProfileFiles(p, def.extraFiles ?? {})
    const fixSeed = def.knownFixProfile
      ? seedKnownFixProfile(p, appId, def.knownFixProfile)
      : {}
    const tierOneSeed = def.knownFix ? seedKnownFix(p, appId, def.knownFix) : {}
    // The user's own `off` keeps the overlay (97.2's) out of every case.
    const overlaySeed = seedOverlayOverride(p, appId, 'off')
    const envSeed = def.gameEnv ? seedGameEnv(p, appId, def.gameEnv) : {}
    const exePath = headExePath(p, appId)
    const ctx: CaseContext = {
      exePath,
      shimPath: exePath.replace(/[^/]+$/, 'steam_api.dll'),
      appId,
      home: p.home
    }
    const storeSeed: Record<string, unknown> = def.bridgeVerdict
      ? seedBridgeVerdictStore(p, appId, def.bridgeVerdict(ctx))
      : {}
    // The stores' own files are part of the seeded tree, not of the first step.
    seedProfileFiles(p, {})
    scriptDefaults(p, ctx)
    for (const [channel, reply] of Object.entries(def.rust?.(ctx) ?? {})) {
      p.scriptRust(channel, reply)
    }
    const logs = captureLogs()
    const rig = createHeadRig(
      p,
      def.script ?? {},
      checkConnectivityNow as unknown as jest.Mock
    )

    const steps: GoldenStep[] = []
    for (const call of def.calls ?? [{ op: 'play' as const }]) {
      const answer = await launchBridgeGame(rig.handle, call.opts)
      await settleTails()
      const step = recordStep(
        p,
        call.op,
        {
          appId,
          offline: def.script?.offline === true,
          opts: call.opts ?? null
        },
        {}
      )
      const launched = step.rust.find(
        (entry) => entry.channel === 'steambridge_launch'
      )
      step.result = {
        answer,
        launchInput: launched ? (launched.args[0] ?? null) : null,
        wineCommands: rig.takeWineCommands(),
        drmSetups: rig.takeDrmSetups(),
        windowRaises: rig.takeWindowRaises(),
        logs: logs.take()
      }
      steps.push(step)
    }
    return {
      seed: {
        ...seeded.seed,
        ...extraSeed,
        ...fixSeed,
        ...tierOneSeed,
        ...overlaySeed,
        ...envSeed
      },
      stores: storeSeed,
      steps
    }
  } finally {
    engineSelectionView.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[OTHER_SESSION_SWITCH]
    else process.env[OTHER_SESSION_SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: launch_head', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, stores, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      // A head that reaches a channel the case did not script would be swallowed by a caller that logs and goes on.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { files: seed, stores },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_HEAD_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_HEAD_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_HEAD_FLOOR)
  })
})
