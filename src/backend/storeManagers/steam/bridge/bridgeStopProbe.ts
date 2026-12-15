/**
 * The bridge half of `SteamGame.stop()` (D-04, 90.2-16; 96.2-18; 96.3-14): a one-call adapter over the Rust session's Stop
 * (`steambridge_session_stop`), which the router calls at the same place in its cascade (after the direct-launch kill,
 * before the launch watch). Rust's session registry holds bridged and bottled sessions alike since 96.3-02, and Stop on a
 * bottled session follows OD-B since 96.3-06 (the game's stamped pids only), so this is the Rust question alone: no
 * TypeScript monitor is consulted. 98 deletes this file when the router cuts over (D-03).
 */
import type { SteamGameHandle } from '../router/steamGameHandle'
import { steambridgeSessionStop } from '../session/bridgeShims'
import { parseSessionStopReply } from '../session/bridgeReplies'

/**
 * Stops this game's session, if Rust has one. Resolves true when Rust ended a session (the cascade stops there), false when
 * there was nothing to stop or Rust could not answer (a rejection reads as `stopped: false` with one word logged, 96.2-12).
 */
export async function stopBridgeSession(
  steamGame: SteamGameHandle
): Promise<boolean> {
  return steambridgeSessionStop(steamGame.deps, {
    appId: steamGame.appId
  }).then(parseSessionStopReply, parseSessionStopReply)
}
