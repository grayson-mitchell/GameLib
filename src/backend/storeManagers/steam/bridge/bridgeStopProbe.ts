/**
 * The bridge half of `SteamGame.stop()` (D-04, 90.2-16), moved unchanged out of `games.ts`, which 90.2 replaces with the
 * router: the bridge-launched game's per-game bottle stop, its helper and its bottle process monitor, then a pending
 * bottle or bridge launch monitor. `stop()` calls it at the same place in its cascade (after the direct-launch kill,
 * before the launch watch). Phase 96 deletes this file when the bridge launch and bottle lifecycle port.
 */
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { stopPerGameBridgeBottle } from '../bridgeBottleLifecycle'
import { syncBridgeRunning } from '../gameSessionState'
import * as bridgeBottle from '../bridgeBottle'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { steambridgeHelperStop } from '../session/bridgeShims'
import { parseHelperStopReply } from '../session/bridgeReplies'

/**
 * Stops this game's bridge session, if it has one. Resolves true when a bridge launch record or a live bottle/bridge
 * launch monitor was found and ended (the cascade stops there), false when there was nothing of the bridge's to stop.
 */
export async function stopBridgeSession(
  steamGame: SteamGameHandle
): Promise<boolean> {
  // quick 261024-urq: bridge route. GameLib spawned the Wine command itself,
  // so (unlike bottled Steam) it can and must end it. Kill only the game's
  // OWN per-game bottle: the recorded bottle must equal
  // bridgeBottleNameFor(appId) (T-urq-02).
  const bridgeRecord =
    steamGame.deps.steamSession.gameSession.bridgeLaunchBottles.get(
      steamGame.appId
    )
  if (bridgeRecord) {
    steamGame.deps.steamSession.gameSession.bridgeLaunchBottles.delete(
      steamGame.appId
    )
    syncBridgeRunning(steamGame.deps, steamGame.appId)
    if (
      bridgeRecord.bottle === bridgeBottle.bridgeBottleNameFor(steamGame.appId)
    ) {
      logInfo(
        `SteamGame.stop: stopping bridge-launched appId ${steamGame.appId} — wineserver -k in its per-game bottle ${bridgeRecord.bottle}`,
        LogPrefix.Steam
      )
      const result = await stopPerGameBridgeBottle(
        steamGame.deps,
        steamGame.appId
      )
      if (result.status !== 'stopped') {
        logWarning(
          `SteamGame.stop: per-game bridge bottle stop for appId ${steamGame.appId} returned ${result.status}${'error' in result ? ` (${result.error})` : ''}`,
          LogPrefix.Steam
        )
      }
    } else {
      logWarning(
        `SteamGame.stop: appId ${steamGame.appId} runs in bottle ${bridgeRecord.bottle}, which is not its own per-game bridge bottle; refusing the bottle-wide wineserver -k (it could kill other games) — the game process is not killed`,
        LogPrefix.Steam
      )
    }
    // A rejection reads as a no-op stop with one word logged (96-17), so the cascade goes on.
    await steambridgeHelperStop(steamGame.deps, {
      appId: steamGame.appId
    }).then(parseHelperStopReply, parseHelperStopReply)
    steamGame.deps.steamLaunchRuntime.monitors.stopBottleProcessMonitor(
      steamGame.appId
    )
    return true
  }

  // quick/261024-gvu: a pending bottle/bridge monitor holds `launching`
  // with no deadline (LD-4); ending it is the user's escape hatch. This does
  // NOT kill the game process (Steam/Wine still owns it) — it only ends
  // GameLib's wait/tracking and emits the terminal `done`.
  const { getBottleProcessMonitorPhase, stopBottleProcessMonitor } =
    steamGame.deps.steamLaunchRuntime.monitors
  const livePhase = getBottleProcessMonitorPhase(steamGame.appId)
  if (livePhase) {
    logInfo(
      `SteamGame.stop: ending ${livePhase} launch monitor for appId ${steamGame.appId} (the game process itself is not killed)`,
      LogPrefix.Steam
    )
    stopBottleProcessMonitor(steamGame.appId)
    return true
  }

  return false
}
