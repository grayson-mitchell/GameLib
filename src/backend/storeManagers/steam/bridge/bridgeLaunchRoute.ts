/**
 * The bridge and bottle launch sequence after the route answer (D-04, 90.2-16): the live-monitor single-flight, the
 * bridge bottle's update gate then `launchBridgeGame`, the bottle-setup request, and the CrossOver pre-flight then
 * `tellBottledSteamToLaunch`. Moved unchanged out of `gameLaunch.ts`'s `launch()` (the bottle-eligible branch), which
 * 90.2 deletes (D-08); `launch()` calls it until the router's launch branch replaces `gameLaunch.ts`. Phase 96 deletes
 * this file when the bridge launch and bottle lifecycle port.
 */
import { logInfo, LogPrefix } from 'backend/logger'
import { findBridgeInstallBottle } from '../bridgeBottle'
import { gateBridgeLaunchOnUpdate } from './bridgeLaunchUpdateGate'
import { tellBottledSteamToLaunch } from '../bottledSteam'
import { DEFAULT_STEAM_BOTTLE_NAME } from '../constants'
import { readBridgeVerdict } from './bridgeVerdict'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import { notifyCrossoverRequired, sendLaunchDone } from './bridgeLaunchNotices'

/**
 * The bottle-eligible half of a Steam launch: where this install's bits live decides it (bridge bottle, or bottled
 * Steam). Resolves true when the launch was dispatched or is already live, false when it did not start.
 */
export async function launchBridgeRoute(
  steamGame: SteamGameHandle
): Promise<boolean> {
  // quick/261024-gvu: single-flight. While a bottle/bridge monitor for this
  // appId is live (starting or running) a second Play must not queue another
  // `-applaunch` / wine exe; the monitor keeps owning the status.
  const livePhase =
    steamGame.deps.steamLaunchRuntime.monitors.getBottleProcessMonitorPhase(
      steamGame.appId
    )
  if (livePhase) {
    logInfo(
      `SteamGame: appId ${steamGame.appId} launch already ${livePhase} — not dispatching another`,
      LogPrefix.Steam
    )
    return true
  }
  // Phase 51 Plan 09 (D-51-09): LOCATION, not eligibility — launch()
  // must dispatch to wherever this install's bits actually live, never
  // to where a NEW install would be routed (isBridgeEligible() / bridgeRoute()
  // answers the latter question, which a never-scanned title now defaults
  // to 'bridge' on (rule 11, pending-scan) even
  // though nothing has been installed there yet). findBridgeInstallBottle
  // is non-null only when a bridge bottle actually holds this appId's
  // manifest — the FIRST check inside this block, mirroring install()'s
  // own bridge sub-branch above (BLOCKER 1 rationale: the bridge has its
  // own readiness gate, ensureBridgeHelperReady(), independent of the
  // unrelated Phase 17 GameLibSteam bottle's own state).
  //
  // The session circuit breaker (finding #3) is about where a NEW install
  // goes, not where the bits are. It must NOT divert a launch of bits that
  // sit in a bridge bottle: bottled Steam has no copy of them, so
  // `-applaunch` answers AppError_18 and Steam starts a full re-download
  // into its own library (Gothic 1 Remake 1297900, 2026-11-21: a 33 GB
  // bridge copy was complete, a shim-placement failure set the breaker, and
  // the next Play fetched the game again). Such a launch retries the bridge,
  // which re-resolves everything and surfaces its own steamBridgeSetupRequired
  // message on a real failure.
  //
  // The one exception is a persisted Steam CEG verdict: CEG needs the
  // Windows Steam client, so bottled Steam is the only place the title can
  // run, and it is the user's explicit "Fall back to bottled Steam" choice
  // in the setup dialog that re-enters launch() after the breaker is set.
  const bridgeBottleName = findBridgeInstallBottle(
    steamGame.deps.paths,
    steamGame.appId
  )
  if (bridgeBottleName !== null) {
    const failedThisSession =
      steamGame.deps.steamSession.libraryState.library.bridgeFailedHas(
        steamGame.appId
      )
    const needsWindowsSteamClient =
      readBridgeVerdict(steamGame.deps, steamGame.appId)?.drm === 'ceg'
    if (!(failedThisSession && needsWindowsSteamClient)) {
      if (failedThisSession) {
        logInfo(
          `SteamGame: appId ${steamGame.appId} bridge failed earlier this session but its bits live in ${bridgeBottleName}; retrying the bridge launch, never bottled Steam`,
          LogPrefix.Steam
        )
      }
      if ((await gateBridgeLaunchOnUpdate(steamGame)) === 'abort') {
        return false
      }
      return launchBridgeGame(steamGame)
    }
  }

  if (!steamGame.deps.steamBottle.isBottleReady()) {
    logInfo(
      `SteamGame: appId ${steamGame.appId} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of launching`,
      LogPrefix.Steam
    )
    steamGame.deps.sendFrontendMessage('steamBottleSetupRequired', {
      appName: steamGame.appId
    })
    return false
  }

  logInfo(
    `SteamGame: launching appId ${steamGame.appId} via the bottled Steam client`,
    LogPrefix.Steam
  )
  // Phase 59: bottled Steam stays CrossOver-only (no built-in engine).
  // A clear message beats a hang behind CrossOver's own dialog.
  const { preflightCrossover } = await import('backend/enginewine/decision')
  const { preflightFrom } = await import('../engine/engineDecisionReply')
  const { steamWineBinHints } = await import('../engine/steamEngineDeps')
  const pre = preflightFrom(
    await preflightCrossover(steamGame.deps, {
      bottleName:
        steamGame.deps.steamBottle.getSteamBottleSettings()
          ?.wineCrossoverBottle ?? DEFAULT_STEAM_BOTTLE_NAME,
      hintWineBins: steamWineBinHints(steamGame.deps)
    })
  )
  if (pre.kind !== 'healthy') {
    notifyCrossoverRequired(steamGame, 'bottled', pre)
    sendLaunchDone(steamGame)
    return false
  }
  const result = await tellBottledSteamToLaunch(steamGame.deps, steamGame.appId)
  return result.status === 'done'
}
