/**
 * The one awaited answer to "is a launch of this app live, and in which phase?" (96.2-18, RESEARCH Pitfall 8; 96.3-14).
 *
 * Rust's session registry holds every live session, bridged and bottled alike since 96.3-02 (its `Kind`), so the question
 * is answered by `steambridge_session_phase` alone: the TypeScript bottled-Steam monitor, which the bridged session never
 * showed, is no longer read. Every TS reader of the phase asks here. 97 takes the engine facts that call it into Rust.
 *
 * Nothing here is a timer, a handle or a listener (the sidecar exit contract); it only reads.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steambridgeSessionPhase } from '../session/bridgeShims'
import { parseSessionPhaseReply } from '../session/bridgeReplies'

/** What the question reads: the boot's Rust transport. */
export type LivePhaseDeps = RustInvokeDeps

/** A launch's phase while it is live: the engine decision's `MonitorPhase` (`backend/enginewine/decision`), spelled here. */
type LivePhase = 'starting' | 'running'

/**
 * What {@link liveLaunchPhase} reads: a live phase, `null` (nothing live), or `'unknown'` (Rust's answer could not be read:
 * a rejection such as `steambridge:not-ready`, `steambridge:shutting-down` or a timeout, or a reply that is not a phase).
 * Every reader is a guard, so `'unknown'` is a refusal and never "nothing live" (96.2 WR-02).
 */
export type LivePhaseReading = LivePhase | 'unknown' | null

/** A Steam appId: one to ten digits, the only shape `steambridge_session_phase` accepts (anything else is `bad-args`). */
const STEAM_APP_ID = /^[0-9]{1,10}$/

/**
 * The live launch phase of one app: Rust's session phase, else `null`. A rejection or an unreadable answer reads
 * `'unknown'` with one warning holding a category word (the narrower's), never `null`: every reader is a guard (the
 * engine switch, the verify/update gate, the handed route's single-flight guard), and a running game must not read as
 * idle because Rust could not answer (96.2 WR-02). A non-Steam appId is not asked for in the first place and answers
 * `null` here without a Rust call.
 */
export async function liveLaunchPhase(
  deps: LivePhaseDeps,
  appId: string
): Promise<LivePhaseReading> {
  if (!STEAM_APP_ID.test(appId)) return null
  return steambridgeSessionPhase(deps, { appId }).then(
    parseSessionPhaseReply,
    parseSessionPhaseReply
  )
}
