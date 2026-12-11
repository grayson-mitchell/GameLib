/**
 * The one awaited answer to "is a launch of this app live, and in which phase?" (96.2-18, RESEARCH Pitfall 8).
 *
 * Two monitors can hold an app's launch: the bottled-Steam process monitor (TypeScript until 96.3) and the bridged
 * session's (Rust's since 96.2-10, which the TS monitors never see). A reader that asked only the first would answer
 * `null` for a live bridged session, so a status reader would lose the session and an engine switch would run under a
 * running game. Every TS reader of the phase asks here instead: the TS monitor first (a pure read, no Rust call), else
 * the session registry through `steambridge_session_phase`. 97 takes the engine facts that call it into Rust; 96.3 takes
 * the bottled-Steam monitor, after which this module is the Rust question alone.
 *
 * Nothing here is a timer, a handle or a listener (the sidecar exit contract); it only reads.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLaunchRuntime } from '../steamLaunchRuntime'
import { steambridgeSessionPhase } from '../session/bridgeShims'
import { parseSessionPhaseReply } from '../session/bridgeReplies'

/** What the question reads: the TS monitors' phase probe and the boot's Rust transport. */
export type LivePhaseDeps = RustInvokeDeps & {
  steamLaunchRuntime: {
    monitors: Pick<
      SteamLaunchRuntime['monitors'],
      'getBottleProcessMonitorPhase'
    >
  }
}

/** A launch's phase while it is live: the engine decision's `MonitorPhase` (`backend/enginewine/decision`), spelled here. */
export type LivePhase = 'starting' | 'running'

/** A Steam appId: one to ten digits, the only shape `steambridge_session_phase` accepts (anything else is `bad-args`). */
const STEAM_APP_ID = /^[0-9]{1,10}$/

/**
 * The live launch phase of one app: a live bottled-Steam monitor's phase without asking Rust, else Rust's session phase,
 * else `null`. A rejection or an unreadable answer reads `null` with one warning holding a category word (the narrower's);
 * `bad-args` (a non-Steam id) reads the same as "no session", which no reader needs to tell apart: every reader treats
 * `null` as "nothing live" and the id is not asked for in the first place (a non-Steam appId answers `null` here without a
 * Rust call).
 */
export async function liveLaunchPhase(
  deps: LivePhaseDeps,
  appId: string
): Promise<LivePhase | null> {
  const bottled =
    deps.steamLaunchRuntime.monitors.getBottleProcessMonitorPhase(appId)
  if (bottled) return bottled
  if (!STEAM_APP_ID.test(appId)) return null
  return steambridgeSessionPhase(deps, { appId }).then(
    parseSessionPhaseReply,
    parseSessionPhaseReply
  )
}
