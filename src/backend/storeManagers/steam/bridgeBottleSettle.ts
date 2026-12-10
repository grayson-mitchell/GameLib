/**
 * The exit settle of a bridged game's per-game bottle (debug orphan-winedevice-stale-claim), as a thin adapter over the
 * Rust registry (`steambridge_bottle_settle`, 96.1-05 and 96.1-06).
 *
 * When a bridged game exits on its own, nothing in GameLib looks at the bottle again: Wine is trusted to shut its session
 * down (about 3 to 4 s after the last user process). When it does not (the HID-hosting `winedevice.exe` of the session
 * outlived its wineserver on 2026-11-28 and stayed for days), the survivor is an orphan of launchd that ignores SIGTERM and
 * that Mac Steam still tracks as the game, so the Mac keeps announcing "playing" and a launch on another device
 * disconnects it. Rust waits past Wine's own shutdown, then ends what is left of the bottle's Wine processes in
 * `idle-only` mode: nothing is touched while any member is not Wine plumbing (a game the monitor never matched, a launcher,
 * a user's `winecfg`), so it can never end a program somebody is using. The delay, the numeric-appId and bottle-name rule,
 * the replaced-pending rule and the quit refusal are Rust's; this file holds none of them and no timer.
 *
 * What stays here is the order. `schedule` and `cancel` ride the rustInvoke worker pool, where two calls can overtake each
 * other, and a relaunch's cancel must never be read before the exit's schedule it is meant to drop. Each registry therefore
 * chains every call onto a per-instance tail, so the calls reach Rust in the order they were made (T-96.1-23).
 */
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steambridgeBottleSettle } from './session/bridgeShims'
import { parseBottleSettleReply } from './session/bridgeReplies'

/**
 * Past Wine's own orderly shutdown (measured 3 to 4 s after the last user process, CrossOver 26.3). Rust's `SETTLE_DELAY_MS`
 * is the same 6 s and is the one that runs; this copy is what the launch oracle records a schedule with.
 */
export const BOTTLE_SETTLE_DELAY_MS = 6_000

/** The exit settles of one boot (the `bottleSettles` member of the boot's game session). */
export interface BottleSettles {
  /**
   * Asks Rust to schedule the settle for `appId`'s bottle after its default delay. Resolves `true` when Rust armed it and
   * `false` when it did not (`bottleName` is not exactly this appId's per-game bottle, the app is quitting, or the call
   * could not be read). A settle already pending for the appId is replaced. Never rejects.
   */
  schedule(
    deps: RustInvokeDeps,
    appId: string,
    bottleName: string
  ): Promise<boolean>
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

/** One per boot (`createSteamGameSessionState`): the tail is instance state, never module state. */
export function createBottleSettles(): BottleSettles {
  let tail: Promise<void> = Promise.resolve()
  /** Runs `run` after every call made before it. `run` never rejects, so the tail never does. */
  const inOrder = <T>(run: () => Promise<T>): Promise<T> => {
    const result = tail.then(run)
    tail = result.then(
      () => undefined,
      () => undefined
    )
    return result
  }
  return {
    schedule(deps, appId, bottleName) {
      return inOrder(async () => {
        try {
          return parseBottleSettleReply(
            await steambridgeBottleSettle(deps, {
              action: 'schedule',
              appId,
              bottleName
            }),
            'scheduled'
          )
        } catch (error) {
          logWarning(
            `bottle settle for appId ${appId} was not scheduled (${rejectionWord(error)})`,
            LogPrefix.Steam
          )
          return false
        }
      })
    },
    cancel(deps, appId) {
      return inOrder(async () => {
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
      })
    }
  }
}
