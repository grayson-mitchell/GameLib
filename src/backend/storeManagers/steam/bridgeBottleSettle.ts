/**
 * The early cancel of a bridged game's exit settle (debug orphan-winedevice-stale-claim), as a thin forward call to the
 * Rust registry (`steambridge_bottle_settle`, 96.1-05 and 96.1-06).
 *
 * Who schedules: Rust, in process (96.2-09). When a bridged game exits on its own, Rust waits past Wine's own shutdown,
 * then ends what is left of the bottle's Wine processes in `idle-only` mode: nothing is touched while any member is not
 * Wine plumbing (a game the monitor never matched, a launcher, a user's `winecfg`), so it can never end a program somebody
 * is using. The delay, the numeric-appId and bottle-name rule, the replaced-pending rule and the quit refusal are Rust's,
 * and the op cancels again in process when its own launch begins (96.2-07). TS no longer schedules anything.
 *
 * Why the gate still cancels (plan-time finding of 96.2-22): the Phase 97 head, still TS, runs the wine-spawning known
 * fixes (Q1) BEFORE the op's own cancel. A settle left pending from the previous exit could reap what those fixes just
 * started, so `launchBridgeGame` cancels first. That cancel is 97's: it goes with the 97 head when the head ports.
 *
 * This file holds no state. There is no timer, no map, no set and no ordering tail: the tail existed so a relaunch's cancel
 * could never overtake the exit's TS schedule (T-96.1-23), and with no TS schedule there is nothing left to order. Each
 * call is one independent request to Rust.
 */
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steambridgeBottleSettle } from './session/bridgeShims'
import { parseBottleSettleReply } from './session/bridgeReplies'

/** The early cancel of the exit settle (the `bottleSettles` member of the boot's game session; 97's). */
export interface BottleSettles {
  /**
   * Asks Rust to cancel the pending settle for `appId` and to wait for one already running. Call it before a launch of the
   * same appId touches the bottle. Never rejects; a no-op when nothing is pending.
   */
  cancel(deps: RustInvokeDeps, appId: string): Promise<void>
}

/** The category word of a rejection, or `unknown`; never a path. */
function rejectionWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/** One per boot (`createSteamGameSessionState`); it carries no state, so two of them differ only by identity. */
export function createBottleSettles(): BottleSettles {
  return {
    async cancel(deps, appId) {
      try {
        const cancelled = parseBottleSettleReply(
          await steambridgeBottleSettle(deps, { action: 'cancel', appId }),
          'cancelled'
        )
        if (!cancelled) {
          logWarning(
            `bottle settle for appId ${appId}: a settle reap is still running`,
            LogPrefix.Steam
          )
        }
      } catch (error) {
        logWarning(
          `bottle settle for appId ${appId} was not cancelled (${rejectionWord(error)})`,
          LogPrefix.Steam
        )
      }
    }
  }
}
