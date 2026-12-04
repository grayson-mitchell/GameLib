/**
 * Core launch cluster lifted out of SteamGame (62-07, D-06 mechanical
 * lift: this -> steamGame).
 * Public SteamGame entry points keep a delegating stub on the class;
 * internal helpers are called directly by sibling lifted modules, importing
 * forward only (gameEligibility -> gameInstall -> gameLaunch ->
 * gameBridgeLaunch). A call a test spies on stays a `steamGame.X()` call
 * (quick-261107-an2).
 *
 * 90.2-16 (H6): the bridge and bottle half moved out unchanged — the bottle-eligible branch to
 * `bridge/bridgeLaunchRoute.ts`, the notices and engine choice to `bridge/bridgeLaunchNotices.ts`, the DRM mode launch
 * to `bridge/drm/drmModeLaunch.ts` — so what is left is the non-bridge launch the router replaces (90.2 deletes this).
 */
import { LaunchOption } from 'common/types'
import { logInfo, LogPrefix } from 'backend/logger'
import type LogWriter from 'backend/logger/targetWriter'
import { isWindows } from 'backend/constants/environment'
import { gatePlayOnAdoption } from './playAdoption'
import { buildSteamProtocolUrl } from './gameProtocolUrl'
import { watchSteamLaunch } from './steamLaunchedDeps'
import type SteamGame from './games'
import {
  clearStaleBridgeVerdict,
  ensurePlatformsCaptured
} from './gameEligibility'
import { isBottleEligibleFromMirror } from './router/memberReads'
import { launchBridgeRoute } from './bridge/bridgeLaunchRoute'

export async function launch(
  steamGame: SteamGame,
  _logWriter: LogWriter,
  _launchArguments?: LaunchOption,
  _args?: string[],
  _skipVersionCheck?: boolean
): Promise<boolean> {
  // quick-260817-d61: Play is a deliberate Steam action — unlock the
  // keyring deferral gate before ensurePlatformsCaptured() or anything
  // else in this method runs.
  steamGame.deps.steamSession.authTrigger.noteSteamAuthTrigger('user-play')
  // D-51-07: same auto-clear as install()'s top, before any routing
  // decision below reads the persisted verdict.
  clearStaleBridgeVerdict(steamGame)
  await ensurePlatformsCaptured(steamGame)
  if (isBottleEligibleFromMirror(steamGame.deps, steamGame.appId)) {
    return launchBridgeRoute(steamGame)
  }

  // On Windows, `rungameid` makes Steam show its "Starting game / LAUNCHING —
  // Open Steam" window on every Play, even with `steam.exe -silent`.
  // `steam://launch/<id>/Dialog` (Playnite's form) does not show it. The
  // operator measured this on 2026-10-29 with WazHack 264160 (quick
  // 261029-i1n). macOS and Linux stay on `rungameid` because the window has
  // not been seen there.
  const url = buildSteamProtocolUrl(
    isWindows ? 'launch' : 'rungameid',
    steamGame.appId
  )
  if (!url) {
    // Non-numeric appId — rejection already logged by buildSteamProtocolUrl
    return false
  }

  logInfo(
    `SteamGame: launching appId ${steamGame.appId} via ${url}`,
    LogPrefix.Steam
  )
  // activate:false asks the opener not to bring Steam forward. Its purpose is
  // macOS Console mode, where activating Steam pulls GameLib out of its
  // fullscreen Space and the desktop Space flashes before the game appears.
  // The option is currently dropped before it reaches the Rust opener (todo
  // 2026-10-29-open-external-drops-activate-false). It is not what controls
  // Windows Steam's "Starting game" window: the `rungameid` verb causes that,
  // which is why Windows uses the `launch` verb above. No effect on Linux.
  // Quick 261029-ji2 / Phase 81 D-14: a GameLib-downloaded install that the still-running
  // Steam never adopted makes rungameid open the install dialog, so Steam is restarted once
  // first (or opened, when signed out). The gate lives in playAdoption.ts and only acts for
  // installs with a pending-adoption record (see runNativeDepotDownload).
  const gate = await gatePlayOnAdoption(steamGame)
  if (gate === 'launched') return true
  if (gate === 'opened-steam' || gate === 'refused') return false
  await steamGame.deps.openExternal.openExternal(url, { activate: false })
  // The launch IPC must not resolve before the watch's `launching` frame, or the Play click
  // latch drops onto Play for a frame (quick 261119-p3z).
  await watchSteamLaunch(steamGame.deps, steamGame.appId)
  return true
}
