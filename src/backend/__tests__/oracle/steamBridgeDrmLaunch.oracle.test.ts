/**
 * The DRM-mode Play oracle (Phase 97.1-10): the `drm_launch` golden family the Rust head's DRM arm (`head::run` with the
 * two-phase `DrmSeam`, `drm::launch`, `drm::preflight`) is held to (record before port, 95 D-03). It drives the real
 * `launchBridgeGame` (the G26 gate, `launchBridgeGameBody`, `launchDrmModeGame` and `fireBridgeWineLaunch`'s DRM branch) over
 * the 97-01 head rig, with the one scripted step of the DRM arm, `drmLaunchSetup` (97.1-09 holds the setup itself): it
 * answers the ready value of a setup script, so the replay builds the same ready by running its own setup over that script.
 *
 * What a step records is the `launch_head` step's (`steamBridgeLaunchHead.oracle.test.ts`): every `rustInvoke`, in order, the
 * lifted `launchInput` (the exact `steambridge_launch` payload the Rust head must build), the frames, toasts and window
 * raises, the wine commands and the `drmSetups` the head handed the setup, and the logs. `seed.files` carries Mac Steam's
 * `steamclient.dylib`, the title's bottle and its per-title overlay choice (`off`, except an `overlay-on-*` case, 97.2-06), so a
 * Rust replay seeds its ports from the golden alone. `seed.config.setupScript` is the setup script of the case.
 *
 * An `overlay-on-*` case (97.2-06) is the overlay on the DRM clone: it seeds the overlay's dylibs (Mac Steam's two and the
 * built three, `overlayRig.ts`), the DRM clone's `wineloaderResigned` comes from the setup script's runner, and a case that arms
 * a process variable of the overlay (the dev probe) records it in `seed.config.overlayEnv`.
 *
 * The trace file's launch id is the pinned clock's, so the anchor, the trace file and the wine log are the same every run.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { launchBridgeGame } from 'backend/storeManagers/steam/gameBridgeLaunchGate'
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
  headExePath,
  scriptHeadScans,
  seedHeadBottle,
  seedOverlayOverride,
  type HeadBottleOptions,
  type HeadScript
} from 'backend/testUtils/steamBridgeOracle/headRig'
import {
  SETUP_DEFAULTS,
  createDrmLaunchRig,
  drmReadyOf,
  seedMacSteamDylib,
  setupScriptWithDefaults,
  type DrmLaunchScript
} from 'backend/testUtils/steamBridgeOracle/drmRig'
import {
  overlayWorldPaths,
  seedOverlayDylibs,
  type OverlayWorldSpec
} from 'backend/testUtils/steamBridgeOracle/overlayRig'
import { RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE } from 'common/types/sidecarTransport'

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

const FAMILY = 'drm_launch'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_LAUNCH_FLOOR = 22

const OTHER_SESSION_SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'

/** What a case's scripted replies are built from. */
interface CaseContext {
  exePath: string
  appId: string
  home: string
}

/** What an `overlay-on-*` case scripts of the overlay on the DRM clone (97.2-06). */
interface DrmOverlay {
  /** The dylibs of the overlay's world. Default every one present. */
  dylibs?: Pick<
    OverlayWorldSpec,
    'steamDylibs' | 'shim' | 'inputDylib' | 'probeDylib'
  >
  /** The overlay's process variables the case arms (the dev probe). */
  env?: { probe?: string; experiment?: string }
}

interface DrmLaunchCase {
  id: string
  tag: GateTag
  /** The head rig's script (connectivity, settings, wine answers). */
  script?: HeadScript
  /** The setup the `drmLaunchSetup` call answers. Default: a ready setup with every default spelled out. */
  setup?: DrmLaunchScript
  bottle?: HeadBottleOptions
  /** Files under the fake HOME outside the game's folder (path relative to `<HOME>`, content). */
  extraFiles?: Record<string, string>
  /** Leave Mac Steam's `steamclient.dylib` out of the fake HOME. */
  noDylib?: boolean
  /** Rust channel replies, by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: (ctx: CaseContext) => Record<string, unknown>
  /** The Steam overlay on for the title (97.2-06): the world it runs in. Without it the title's stored choice is `off`. */
  overlay?: DrmOverlay
}

const ID = (name: string): string => `drm_launch--${name}`

/** An exe whose text carries a SteamStub `.bind` section and no CEG marker: the DRM-mode arm. */
const BIND_EXE = 'MZ launch fixture exe .bind\n'

/** The app's own bridge bottle, under the fake HOME. */
const BOTTLE_REL = `Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-${HEAD_APP}`

const CROSSOVER_SELECTION = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '24.0.2',
  binDir: '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'
}

/** The CrossOver pre-flight of a healthy install. */
const HEALTHY_PREFLIGHT = {
  kind: 'healthy',
  binDir: CROSSOVER_SELECTION.binDir,
  build: '24.0.2',
  trialDaysRemaining: null
}

/** The op's answer for a game that started: a DRM launch has no helper of GameLib's, so the member is absent. */
const LAUNCH_STARTED = { started: true, generation: 1 }

/** A setup whose one sub-step fails with `step` and `cause` (no progress frame: nothing was fetched or cloned first). */
const failing = (
  part: 'component' | 'valve' | 'stage',
  step: string,
  cause: string
): DrmLaunchScript => ({
  setup: setupScriptWithDefaults({ [part]: { error: { step, cause } } }),
  answer: { status: 'error', step, cause }
})

/** The pre-flight CrossOver answers when it is not healthy. */
const NOT_HEALTHY = (kind: string) => () => ({
  engine_preflight_crossover: { kind }
})

/** The bottle prepare's refusal for `reason`. */
const SWITCH_REFUSED = (reason: string) => () => ({
  engine_bottle_prepare: {
    ok: false,
    reason,
    detail: `scripted: ${reason}`
  }
})

const CASES: DrmLaunchCase[] = [
  // ---- the tracer: one DRM-mode Play from the head's DRM arm to the launch op's payload ----
  {
    id: ID('grim-dawn-shape-plays'),
    tag: 'drm-mode-launch',
    bottle: { exe: BIND_EXE }
  },
  // ---- the overlay on the DRM clone (97.2-06) ----
  {
    // The title's own `on`, the DRM clone's wineloader re-signed, Mac Steam's dylibs and the built shim there: the launch's
    // CX_ENV holds the DRM tokens, then the overlay's, and the op's input carries the overlay arm.
    id: ID('overlay-on-tokens'),
    tag: 'overlay-launch',
    bottle: { exe: BIND_EXE },
    overlay: {}
  },
  {
    // The DRM clone's wineloader is not re-signed: injected dylibs would not load safely (Phase 60 D-05/D-08), so the `resign`
    // notice goes out and the DRM launch goes on with no tokens and no overlay arm.
    id: ID('overlay-on-wineloader-not-resigned'),
    tag: 'overlay-launch',
    bottle: { exe: BIND_EXE },
    setup: {
      setup: setupScriptWithDefaults({
        runner: {
          dir: SETUP_DEFAULTS.runnerDir,
          source: 'cache',
          wineloaderResigned: false
        }
      })
    },
    overlay: {}
  },
  {
    // The built overlay shim is not there: the `shim` notice, and the DRM launch goes on without the overlay (fail open).
    id: ID('overlay-on-shim-missing'),
    tag: 'overlay-launch',
    bottle: { exe: BIND_EXE },
    overlay: { dylibs: { shim: 'missing' } }
  },
  {
    // Mac Steam's `steamloader.dylib` is not there: the `steam-dylibs` notice, and the launch goes on without the overlay.
    id: ID('overlay-on-steam-dylibs-missing'),
    tag: 'overlay-launch',
    bottle: { exe: BIND_EXE },
    overlay: {
      dylibs: { steamDylibs: { loader: 'missing', renderer: 'file' } }
    }
  },
  {
    // The dev input probe is armed: its dylib rides last in `DYLD_INSERT_LIBRARIES` (the ported probe on the DRM route).
    id: ID('overlay-on-probe-armed'),
    tag: 'overlay-launch',
    bottle: { exe: BIND_EXE },
    overlay: { env: { probe: '1' } }
  },
  // ---- the preflight's refusals: each sends the terminal `done` once ----
  {
    // Offline, the bottle was set up by the built-in engine (a non-CrossOver marker and its DXVK-macOS) whose pin is not on
    // disk: returning it to CrossOver would need a download. The override is `crossover` here, so a missing CrossOver alone
    // never refuses.
    id: ID('offline-restore-needs-an-absent-pin-refused'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    script: { offline: true },
    extraFiles: {
      [`${BOTTLE_REL}/.gamelib-engine.json`]: `${JSON.stringify({
        kind: 'pinned',
        id: 'wine-staging-fixture',
        wineserverBin: '/fixed/staging/bin/wineserver',
        version: 1
      })}\n`,
      [`${BOTTLE_REL}/current_dxvk-macOS`]: '2.5.3\n'
    },
    rust: () => ({ engine_is_crossover_missing: false })
  },
  {
    // Offline, but the bottle is on CrossOver already: nothing to download, so the launch goes on.
    id: ID('offline-on-crossover-plays'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    script: { offline: true },
    rust: () => ({ engine_is_crossover_missing: false })
  },
  {
    id: ID('crossover-expired-needs-crossover'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: NOT_HEALTHY('expired')
  },
  {
    id: ID('crossover-missing-needs-crossover'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: NOT_HEALTHY('missing')
  },
  {
    id: ID('switch-refused-marker-newer'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: SWITCH_REFUSED('marker-newer')
  },
  {
    id: ID('switch-refused-shared-bottle'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: SWITCH_REFUSED('shared-bottle')
  },
  {
    id: ID('switch-refused-dxvk-failed'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: SWITCH_REFUSED('dxvk-failed')
  },
  {
    id: ID('switch-refused-other-reason'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: SWITCH_REFUSED('game-running')
  },
  // ---- the setup's failures: its own notice, no failed mark, no second `done` ----
  {
    id: ID('setup-fails-mac-steam-not-running'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    setup: {
      setup: setupScriptWithDefaults({ steam: false }),
      answer: {
        status: 'error',
        step: 'steam-not-running',
        cause: 'Mac Steam is not running'
      }
    }
  },
  {
    id: ID('setup-fails-component-missing'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    setup: failing('component', 'component-missing', 'scripted: no component')
  },
  {
    id: ID('setup-fails-valve-fetch'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    setup: failing('valve', 'valve-fetch', 'scripted: no Valve client')
  },
  {
    id: ID('setup-fails-bottle-stage'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    setup: failing('stage', 'bottle-stage', 'scripted: the stage failed')
  },
  // ---- the launch preparation's refusals ----
  {
    id: ID('other-session-playing'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: () => ({
      steambridge_other_session: { kind: 'playing', otherAppId: 440 }
    })
  },
  {
    // An unreadable reading is not a block: only a positive `playing` is.
    id: ID('other-session-unknown-still-plays'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    rust: () => ({
      steambridge_other_session: { kind: 'unknown', reason: 'signed-out' }
    })
  },
  {
    id: ID('mac-steam-dylib-missing'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    noDylib: true
  },
  {
    // The anchor refuses a CrossOver build that is not a build.
    id: ID('invalid-anchor-fields'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    setup: { setup: setupScriptWithDefaults({ crossover: { build: 'bad' } }) }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The replies every case starts from: a SteamStub title in a healthy CrossOver bottle, Steam running, no other session. */
function scriptDefaults(p: SteamBridgeOracleProfile, ctx: CaseContext): void {
  scriptHeadScans(p)
  p.scriptRust('steambridge_bottle_settle', { cancelled: true })
  p.scriptRust('steamlib_bridge_running', null)
  p.scriptRust('steambridge_session_phase', { phase: null })
  p.scriptRust('steambridge_resolve_launch_exe', { exe: ctx.exePath })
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
  p.scriptRust('engine_selection_clear', null)
  // The DRM arm's own preflight: the marker reconcile, the CrossOver-only pre-flight, the bottle's return to CrossOver.
  p.scriptRust('engine_bottle_reconcile_marker', 'crossover')
  p.scriptRust('engine_preflight_crossover', HEALTHY_PREFLIGHT)
  p.scriptRust('engine_is_crossover_missing', false)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('steambridge_other_session', { kind: 'clear' })
  p.scriptRust('steambridge_launch', LAUNCH_STARTED)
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

/** The setup script every case without its own runs: every dep a success, the answers spelled out. */
const DEFAULT_SETUP: DrmLaunchScript = { setup: setupScriptWithDefaults({}) }

async function runCase(
  p: SteamBridgeOracleProfile,
  def: DrmLaunchCase
): Promise<{
  seed: Record<string, string>
  config: Record<string, unknown>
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
  const savedDebug = process.env.GAMELIB_DRM_WINEDEBUG
  delete process.env.GAMELIB_DRM_WINEDEBUG
  // The overlay's own process variables: a case arms what it names, every other case runs with none (97.2-06).
  const overlayEnvNames = {
    probe: 'GAMELIB_OVERLAY_INPUT_PROBE',
    experiment: 'GAMELIB_OVERLAY_RELEASE_EXPERIMENT',
    inputFix: 'GAMELIB_OVERLAY_INPUT_FIX'
  } as const
  const savedOverlayEnv = Object.values(overlayEnvNames).map(
    (name) => [name, process.env[name]] as const
  )
  for (const name of Object.values(overlayEnvNames)) delete process.env[name]
  if (def.overlay?.env?.probe !== undefined)
    process.env[overlayEnvNames.probe] = def.overlay.env.probe
  if (def.overlay?.env?.experiment !== undefined)
    process.env[overlayEnvNames.experiment] = def.overlay.env.experiment

  try {
    const appId = def.script?.appId ?? HEAD_APP
    const seeded = seedHeadBottle(p, appId, def.bottle)
    const dylibSeed = def.noDylib ? {} : seedMacSteamDylib(p)
    const extraSeed = seedProfileFiles(p, def.extraFiles ?? {})
    // The user's own `off` keeps the overlay out of every case but the `overlay-on-*` ones.
    const overlaySeed = seedOverlayOverride(
      p,
      appId,
      def.overlay ? 'on' : 'off'
    )
    const overlayWorld = def.overlay
      ? seedOverlayDylibs(p, def.overlay.dylibs ?? {})
      : undefined
    const exePath = headExePath(p, appId)
    const ctx: CaseContext = { exePath, appId, home: p.home }
    seedProfileFiles(p, {})
    scriptDefaults(p, ctx)
    if (overlayWorld) {
      p.scriptRust(RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE, true)
    }
    for (const [channel, reply] of Object.entries(def.rust?.(ctx) ?? {})) {
      p.scriptRust(channel, reply)
    }
    const setup = def.setup ?? DEFAULT_SETUP
    const ready = setup.answer ? null : drmReadyOf(appId, setup)
    const logs = captureLogs()
    const drmRig = createDrmLaunchRig(
      p,
      def.script ?? {},
      checkConnectivityNow as unknown as jest.Mock,
      appId,
      setup
    )
    // The head rig's paths hold no built overlay dylib: an overlay case runs the same head over the world's.
    const rig = overlayWorld
      ? {
          ...drmRig,
          handle: {
            ...drmRig.handle,
            deps: {
              ...drmRig.deps,
              paths: overlayWorldPaths(p, overlayWorld)
            }
          }
        }
      : drmRig

    const answer = await launchBridgeGame(rig.handle)
    await settleTails()
    const step = recordStep(
      p,
      'play',
      { appId, offline: def.script?.offline === true },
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
    return {
      seed: {
        ...seeded.seed,
        ...dylibSeed,
        ...extraSeed,
        ...overlaySeed,
        ...(overlayWorld?.files ?? {})
      },
      config: {
        setupScript: setup.setup,
        bottleSettings: ready?.bottleSettings ?? null,
        answer: setup.answer ?? null,
        ...(def.overlay?.env ? { overlayEnv: def.overlay.env } : {})
      },
      steps: [step]
    }
  } finally {
    engineSelectionView.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[OTHER_SESSION_SWITCH]
    else process.env[OTHER_SESSION_SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
    if (savedDebug === undefined) delete process.env.GAMELIB_DRM_WINEDEBUG
    else process.env.GAMELIB_DRM_WINEDEBUG = savedDebug
    for (const [name, value] of savedOverlayEnv) {
      if (value === undefined) delete process.env[name]
      else process.env[name] = value
    }
  }
}

describe('steam bridge oracle: drm_launch', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, config, steps } = await runCase(p, def)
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
          seed: { files: seed, config },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_LAUNCH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_LAUNCH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_LAUNCH_FLOOR)
  })
})
