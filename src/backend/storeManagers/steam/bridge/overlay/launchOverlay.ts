/**
 * Launch overlay helpers lifted out of SteamGame (62-07, D-06 mechanical
 * lift: this -> steamGame). A call a test spies on stays a
 * `steamGame.X()` call (quick-261107-an2).
 *
 * 90.2-16 (H6): moved unchanged from `steam/gameLaunchOverlay.ts`, which 90.2 deletes (D-08). Its callers are the bridge
 * launches (TCP and DRM mode); Phase 97 deletes it when the bridge overlay ports.
 */
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { publishOverlayNotice } from 'backend/enginewine/state'
import type { EngineSelection, OverlayNoticeStep } from 'common/types/engine'
import { createRustRunTool } from '../../engine/rustRunTool'
import i18next from 'i18next'
import { lstatSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { GameSettings } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { endPerGameBridgeBottleSessionWith } from '../../bridgeBottleLifecycle'
import {
  getBridgeBottleSettings,
  type DrmBridgeRunners
} from '../../bridgeBottle'
// Phase 60: Steam overlay in bridged games (macOS).
import {
  overlayInputProbeFromEnv,
  prepareOverlayEnv,
  prepareOverlayLaunch,
  type OverlayLaunchPayload
} from './overlayLaunch'
import {
  resolveOverlayEnabled,
  readStoredOverlayOverride
} from './overlayPolicy'
import { buildOverlayPaths } from './overlayPaths'
import {
  formatOverlayNoticeLine,
  OVERLAY_STEP_TEXT,
  OVERLAY_STEPS,
  type OverlayStep
} from './overlayNotice'
import { STEAM_ENGINE_RUNNER } from '../../engine/steamEngineDeps'
import { readKnownFixes } from 'backend/launchrust/knownFixTwins'
import type { OverlayRunnerReady } from './overlayRunnerClone'
import { DRM_END_SESSION_TIMEOUT_MS } from '../drm/drmLaunchSetup'
import { MAC_STEAM_CLIENT_SUBPATH } from '../../gameDrmLaunch'
import type { SteamGameHandle } from '../../router/steamGameHandle'
// 60-18 `## G1 experiment verdict`: verdict code and `fix routes:` line. The
// DRM route is never in the set (D-04: unchanged).
const OVERLAY_INPUT_FIX_CODE = 'X-RELEASE+BLOCK'
const OVERLAY_INPUT_FIX_ROUTES: readonly string[] = Object.freeze([
  'tcp-clone',
  'env'
])

/**
 * Phase 60 (D-01/D-03): whether the overlay is on for this launch, and why.
 * Never throws: a failure here means no overlay, never a blocked launch.
 */
export function resolveLaunchOverlay(steamGame: SteamGameHandle): {
  enabled: boolean
  source: string
} {
  try {
    const r = resolveOverlayEnabled({
      platform: process.platform,
      userOverride: readStoredOverlayOverride(steamGame.appId, steamGame.deps),
      knownFixOff:
        readKnownFixes(steamGame.deps, steamGame.appId, 'steam')
          ?.steamGameOverlay === 'off'
    })
    logInfo(
      `SteamGame: appId ${steamGame.appId} overlay=${r.enabled ? 'on' : 'off'} source=${r.source}`,
      LogPrefix.Steam
    )
    return r
  } catch (error) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} overlay policy failed, launching without the overlay: ${String(error)}`,
      LogPrefix.Steam
    )
    return { enabled: false, source: 'default' }
  }
}

/**
 * Phase 60 (D-08/D-09): an overlay setup failure is a log line plus a toast
 * in-app (SteamEngineLaunchNotice) and an OS notification on EVERY affected
 * launch, never a dialog, never deduped. Deliberately the
 * opposite of DRM's fail-closed rule (D-56-13): the overlay is an
 * enhancement, so the game still launches.
 */
export async function notifyOverlaySetupFailed(
  steamGame: SteamGameHandle,
  step: OverlayStep,
  cause: string
): Promise<void> {
  logWarning(
    formatOverlayNoticeLine(steamGame.appId, step, cause),
    LogPrefix.Steam
  )
  // 87-54: the push is Rust's now. A refused push is only the missing in-app toast; the OS notification below still
  // goes out and the launch carries on without the overlay.
  let pushed: unknown = false
  if ((OVERLAY_STEPS as readonly string[]).includes(step)) {
    try {
      pushed = await publishOverlayNotice(steamGame.deps, {
        runner: STEAM_ENGINE_RUNNER,
        appName: steamGame.appId,
        step: step as OverlayNoticeStep
      })
    } catch (error) {
      logWarning(
        `SteamGame: appId ${steamGame.appId} overlay notice could not be pushed: ${String(error)}`,
        LogPrefix.Steam
      )
    }
  }
  logInfo(
    `SteamGame: appId ${steamGame.appId} overlay notice surface=in-app pushed=${pushed === true}`,
    LogPrefix.Steam
  )
  // An OS notification shows plain text, so the step sentence is placed unescaped (quick 261204-bjt).
  notify(steamGame.deps, {
    title: i18next.t(
      'gamelib:steam.overlay.toast.title',
      'Steam overlay unavailable'
    ),
    body: i18next.t(
      'gamelib:steam.overlay.toast.body',
      '{{step}} The game is launching without the Steam overlay.',
      {
        step: i18next.t(
          'gamelib:' + OVERLAY_STEP_TEXT[step].key,
          OVERLAY_STEP_TEXT[step].en
        ),
        interpolation: { escapeValue: false }
      }
    )
  })
}

function overlayInputLine(
  steamGame: SteamGameHandle,
  applied: boolean,
  reason?: string
): string {
  return `SteamGame: appId ${steamGame.appId} overlay input fix=${OVERLAY_INPUT_FIX_CODE} applied=${applied}${
    reason ? ` reason=${reason}` : ''
  }`
}

/**
 * 60-20 (G1): route-scoped overlay_input.dylib. Synchronous, no handle or
 * timer, never throws, never raises a notice (D-08). Together with
 * logOverlayInputOutcome it logs exactly one `overlay input fix=` line per
 * overlay launch: a refusal (route, disabled, experiment, probe, missing) is
 * logged here; a candidate path is returned unlogged and its outcome is logged
 * once the launch values are known (60-REVIEW WR-04). The DRM route only logs:
 * its result is not spread into the launch (D-04).
 */
export function overlayInputArg(
  steamGame: SteamGameHandle,
  route: 'tcp-clone' | 'env' | 'drm'
): { inputModulePath: string } | Record<string, never> {
  const line = (applied: boolean, reason?: string) =>
    overlayInputLine(steamGame, applied, reason)
  const { builtOverlayInputPath, builtOverlayInputProbePath } =
    steamGame.deps.paths
  try {
    if (!OVERLAY_INPUT_FIX_ROUTES.includes(route)) {
      logInfo(line(false, 'route'), LogPrefix.Steam)
      return {}
    }
    if (process.env.GAMELIB_OVERLAY_INPUT_FIX === 'off') {
      logInfo(line(false, 'disabled'), LogPrefix.Steam)
      return {}
    }
    const armed = overlayInputProbeFromEnv(process.env, {
      appId: steamGame.appId,
      traceRoot: '/',
      dylibPath: builtOverlayInputProbePath,
      now: 0
    })
    // 60-REVIEW WR-02: never load the fix beside the probe. Both hook the same
    // entry points, so each one's winemac caller check sees the other image
    // and the fix degrades to set_active only. Order: route, disabled,
    // experiment, probe, missing.
    if (armed) {
      logInfo(
        line(false, armed.experiment ? 'experiment' : 'probe'),
        LogPrefix.Steam
      )
      return {}
    }
    if (
      !lstatSync(builtOverlayInputPath, { throwIfNoEntry: false })?.isFile()
    ) {
      logWarning(line(false, 'missing'), LogPrefix.Steam)
      return {}
    }
    return { inputModulePath: builtOverlayInputPath }
  } catch (e) {
    logWarning(line(false, `missing: ${String(e)}`), LogPrefix.Steam)
    return {}
  }
}

/**
 * 60-REVIEW WR-04: the outcome line for a candidate from overlayInputArg,
 * read from the values the launch actually carries (CX_ENV tokens or env
 * values). applied=true only when DYLD_INSERT_LIBRARIES names the module;
 * otherwise (prepare error, runner refused, unsafe path dropped by the value
 * builder, a throw) applied=false reason=not-injected. Never throws.
 */
function logOverlayInputOutcome(
  steamGame: SteamGameHandle,
  arg: { inputModulePath: string } | Record<string, never>,
  carried: readonly string[]
): void {
  try {
    if (!('inputModulePath' in arg)) return
    const path = arg.inputModulePath
    const key = 'DYLD_INSERT_LIBRARIES='
    const applied = carried.some((entry) => {
      if (!entry.startsWith(key)) return false
      let v = entry.slice(key.length)
      if (v.length >= 2 && v.startsWith("'") && v.endsWith("'")) {
        v = v.slice(1, -1)
      }
      return v.split(':').includes(path)
    })
    if (applied) logInfo(overlayInputLine(steamGame, true), LogPrefix.Steam)
    else
      logWarning(
        overlayInputLine(steamGame, false, 'not-injected'),
        LogPrefix.Steam
      )
  } catch {
    // Diagnostics only: never affects the launch.
  }
}

/**
 * 60-11 (G1): the dev-only input probe. Armed only when the sidecar was
 * started with GAMELIB_OVERLAY_INPUT_PROBE=1. Never blocks a launch and never
 * raises a notice: a missing or unusable probe just logs a warning.
 */
export function overlayProbeArg(steamGame: SteamGameHandle):
  | {
      probe: { dylibPath: string; logPath: string; experiment?: string }
    }
  | Record<string, never> {
  const { appFolder, userHome, builtOverlayInputProbePath } =
    steamGame.deps.paths
  try {
    const traceRoot = buildOverlayPaths(appFolder)?.traceRoot
    if (!traceRoot) return {}
    const probe = overlayInputProbeFromEnv(process.env, {
      appId: steamGame.appId,
      traceRoot,
      dylibPath: builtOverlayInputProbePath,
      now: Date.now()
    })
    if (!probe) return {}
    if (!lstatSync(probe.dylibPath, { throwIfNoEntry: false })?.isFile()) {
      logWarning(
        `SteamGame: appId ${steamGame.appId} overlay input probe=missing`,
        LogPrefix.Steam
      )
      return {}
    }
    mkdirSync(traceRoot, { recursive: true, mode: 0o700 })
    logInfo(
      `SteamGame: appId ${steamGame.appId} overlay input probe=on log=${probe.logPath.replace(userHome, '~')} experiment=${probe.experiment ?? 'off'}`,
      LogPrefix.Steam
    )
    if (
      process.env.GAMELIB_OVERLAY_RELEASE_EXPERIMENT !== undefined &&
      !probe.experiment
    ) {
      logWarning(
        `SteamGame: appId ${steamGame.appId} overlay release experiment=invalid (ignored)`,
        LogPrefix.Steam
      )
    }
    return { probe }
  } catch (e) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} overlay input probe=unavailable: ${String(e)}`,
      LogPrefix.Steam
    )
    return {}
  }
}

/**
 * Whether this launch's engine pre-flight ran the stock `wine --demo-status` probe, which boots the bottle's
 * CrossOver wineserver and leaves it up for about 3 s. Every CrossOver launch probes. A built-in engine launch
 * probed only when the engine was picked from the probe's verdict (`cx-expired`, `cx-broken`, `cx-inconclusive`):
 * an engine override is decided before any probe (`decide_launch_engine`), and `cx-missing` found no CrossOver
 * to probe. With no selection registered there is nothing to say, so no stop (the pre-fix behaviour).
 */
function probeStartedStockServer(
  sel: EngineSelection | undefined,
  fallbackEngine: boolean
): boolean {
  if (!fallbackEngine) return true
  return (
    sel !== undefined &&
    sel.reason !== 'override' &&
    sel.reason !== 'cx-missing'
  )
}

export async function prepareTcpOverlay(
  steamGame: SteamGameHandle,
  settings: GameSettings,
  previousRunner: ReturnType<DrmBridgeRunners['getDrmBridgeRunner']>,
  // quick 261117-p38: a without-Steam launch never injects the overlay (it needs
  // Mac Steam), but the runner-change cleanup below still runs.
  opts?: { overlayOff?: boolean }
): Promise<{
  settings: GameSettings
  overlayLaunch?: OverlayLaunchPayload
}> {
  let registered = false
  // 60-REVIEW WR-04: the input-fix candidate and the values the launch really
  // carries; the one outcome line is logged in `finally`, after every exit.
  let inputArg: { inputModulePath: string } | Record<string, never> | undefined
  let carried: readonly string[] = []
  const { appFolder, userHome, builtOverlayShimPath } = steamGame.deps.paths
  // A previous overlay runner is gone from the registry by now (drmLaunchSetup
  // clears it for every non-DRM title), so the settings are read again to name
  // the runner the current engine selection really implies.
  const settingsAfterRunnerClear = (): GameSettings =>
    previousRunner?.kind === 'overlay'
      ? getBridgeBottleSettings(steamGame.deps, steamGame.appId)
      : settings
  try {
    const { isNonCrossover } = await import('backend/enginewine/twin')
    const sel = engineSelectionView.get(steamGame.appId)
    const fallbackEngine = sel
      ? isNonCrossover(sel)
      : settings.wineVersion.type !== 'crossover'
    let ok:
      | {
          runner: OverlayRunnerReady
          tokens: string[]
        }
      | undefined
    let envVars:
      | Extract<OverlayLaunchPayload, { kind: 'env' }>['vars']
      | undefined
    if (fallbackEngine) {
      if (!opts?.overlayOff && resolveLaunchOverlay(steamGame).enabled) {
        inputArg = overlayInputArg(steamGame, 'env')
        const result = await prepareOverlayEnv({
          appId: steamGame.appId,
          shimPath: builtOverlayShimPath,
          steamBinDir: join(userHome, ...MAC_STEAM_CLIENT_SUBPATH),
          ...inputArg,
          ...overlayProbeArg(steamGame)
        })
        if (result.status === 'error') {
          await notifyOverlaySetupFailed(steamGame, result.step, result.cause)
        } else {
          envVars = result.vars
          logInfo(
            `SteamGame: appId ${steamGame.appId} overlay=env reason=fallback-engine (D-07)`,
            LogPrefix.Steam
          )
        }
      }
    } else if (!opts?.overlayOff && resolveLaunchOverlay(steamGame).enabled) {
      inputArg = overlayInputArg(steamGame, 'tcp-clone')
      const result = await prepareOverlayLaunch(
        {
          appId: steamGame.appId,
          appFolder,
          shimPath: builtOverlayShimPath,
          steamBinDir: join(userHome, ...MAC_STEAM_CLIENT_SUBPATH),
          ...inputArg,
          ...overlayProbeArg(steamGame)
        },
        {
          runTool: createRustRunTool(steamGame.deps),
          requestRustInvoke: steamGame.deps.requestRustInvoke,
          runner: steamGame.deps.runner,
          bridgeRuntime: steamGame.deps.bridgeRuntime
        }
      )
      if (result.status === 'error') {
        await notifyOverlaySetupFailed(steamGame, result.step, result.cause)
      } else {
        ok = { runner: result.runner, tokens: result.tokens }
      }
    }
    const nextRunnerDir = ok?.runner.runnerDir
    const runnerChanged = nextRunnerDir !== previousRunner?.runner.runnerDir
    // A runner change ends the PREVIOUS runner's wineserver (a clone never joins a stock
    // wineserver or the reverse).
    if (runnerChanged && previousRunner) {
      await endPerGameBridgeBottleSessionWith(
        steamGame.deps,
        steamGame.appId,
        settings.wineCrossoverBottle,
        join(previousRunner.runner.cxRoot, 'bin'),
        DRM_END_SESSION_TIMEOUT_MS
      )
    }
    // Debug gothic-remake-relaunch-after-qu (RF1 on the bridge path): every CrossOver launch's engine
    // pre-flight runs the stock `wine --demo-status` probe, which boots this bottle's STOCK wineserver
    // without the launch's sync environment and leaves it up about 3 s after the probe ends. A game
    // client started with WINEMSYNC=1 (the macOS default) that meets that server exits at once with no
    // output, so the Play button flickers to Launching and back. The stop used to run only on a runner
    // change, which is true for the first launch of a boot and false for every later one (the overlay
    // registry entry outlives the game), so a relaunch in the same boot never started. Stop the probe's
    // server on every CrossOver launch, after the previous runner's. Nothing of this game's runs in the
    // bottle at this point: a live monitor for the appId answers a second Play before it gets here.
    // Debug steam-fallback-engine-relaunch: the same holds for a built-in engine chosen BECAUSE the probe
    // said expired / broken / inconclusive. The Staging client does not join that CrossOver server, it exits
    // 1 within 0.05 s ("version mismatch 1809/965"), and the engine switch's own kill only runs on a real
    // change (launch 1: crossover -> pin), so a relaunch met the probe's server whenever it spawned inside
    // that server's last second or so. An override to a pin or a Wine Manager build is never probed (no
    // server to stop) and cx-missing has no CrossOver to ask.
    if (probeStartedStockServer(sel, fallbackEngine)) {
      await endPerGameBridgeBottleSessionWith(
        steamGame.deps,
        steamGame.appId,
        settings.wineCrossoverBottle,
        undefined,
        DRM_END_SESSION_TIMEOUT_MS
      )
    }
    if (ok) {
      if (
        steamGame.deps.steamLaunchRuntime.drmRunners.setOverlayBridgeRunner(
          steamGame.appId,
          ok.runner
        )
      ) {
        registered = true
        const launched = {
          settings: getBridgeBottleSettings(steamGame.deps, steamGame.appId),
          overlayLaunch: {
            kind: 'cx-env' as const,
            tokens: ok.tokens,
            runnerBin: ok.runner.wrapperBin
          }
        }
        carried = ok.tokens
        return launched
      }
      await notifyOverlaySetupFailed(
        steamGame,
        'clone',
        'overlay runner registration refused'
      )
    }
    // Stock CrossOver (or the fallback engine) again: a previous overlay
    // entry was already cleared by drmLaunchSetup, so a stale clone
    // wineVersion must not ride along. That holds for the fallback engine
    // too: `settings` came from selectLaunchEngine BEFORE the clear, when the
    // registered clone still outranked the engine selection in
    // getBridgeBottleSettings, so it names the clone's runner and not the
    // engine's (debug engine-override-ignored-bridge).
    const launchSettings = settingsAfterRunnerClear()
    if (envVars) {
      carried = envVars.map((v) => `${v.key}=${v.value}`)
      return {
        settings: launchSettings,
        overlayLaunch: { kind: 'env', vars: envVars }
      }
    }
    return { settings: launchSettings }
  } catch (error) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} overlay setup threw, launching without the overlay: ${String(error)}`,
      LogPrefix.Steam
    )
    if (registered) {
      steamGame.deps.steamLaunchRuntime.drmRunners.clearDrmBridgeRunner(
        steamGame.appId
      )
    }
    try {
      return { settings: settingsAfterRunnerClear() }
    } catch {
      // The read can only throw for a bad appId; keep what we were handed.
      return { settings }
    }
  } finally {
    if (inputArg) logOverlayInputOutcome(steamGame, inputArg, carried)
  }
}
