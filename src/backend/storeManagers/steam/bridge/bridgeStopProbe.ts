/**
 * The bridge half of `SteamGame.stop()` (D-04, 90.2-16; 96.2-18): a one-call adapter over the Rust session's Stop
 * (`steambridge_session_stop`: the own-bottle stop, the helper, the running flag and the monitors), which the router calls
 * at the same place in its cascade (after the direct-launch kill, before the launch watch). When Rust has no session to
 * stop, a live bottled-Steam launch monitor is the one thing left of the TypeScript Stop: that arm is 96.3's. 98 deletes
 * this file when the router cuts over (D-03).
 */
import { logInfo, LogPrefix } from 'backend/logger'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { steambridgeSessionStop } from '../session/bridgeShims'
import { parseSessionStopReply } from '../session/bridgeReplies'

/**
 * Stops this game's bridge session, if it has one. Resolves true when Rust ended a bridged session or a live bottled-Steam
 * launch monitor was found and ended (the cascade stops there), false when there was nothing of the bridge's to stop.
 */
export async function stopBridgeSession(
  steamGame: SteamGameHandle
): Promise<boolean> {
  // A rejection reads as `stopped: false` with one word logged (96.2-12), so the bottled fallback still runs.
  const stopped = await steambridgeSessionStop(steamGame.deps, {
    appId: steamGame.appId
  }).then(parseSessionStopReply, parseSessionStopReply)
  if (stopped) return true

  // quick/261024-gvu: a pending bottled-Steam monitor holds `launching` with no deadline (LD-4); ending it is the user's
  // escape hatch. This does NOT kill the game process (Steam/Wine still owns it) — it only ends GameLib's wait/tracking
  // and emits the terminal `done`.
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
