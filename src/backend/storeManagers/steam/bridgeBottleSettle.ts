/**
 * The exit settle of a bridged game's per-game bottle (debug orphan-winedevice-stale-claim).
 *
 * When a bridged game exits on its own, nothing in GameLib looks at the bottle again: Wine is trusted to shut its
 * session down (about 3 to 4 s after the last user process). When it does not (the HID-hosting `winedevice.exe` of the
 * session outlived its wineserver on 2026-11-28 and stayed for days), the survivor is an orphan of launchd that ignores
 * SIGTERM and that Mac Steam still tracks as the game, so the Mac keeps announcing "playing" and a launch on another
 * device disconnects it. This waits past Wine's own shutdown, then asks Rust to end what is left of the bottle's Wine
 * processes in `idle-only` mode: nothing is touched while any member is not Wine plumbing (a game the monitor never
 * matched, a launcher, a user's `winecfg`), so it can never end a program somebody is using.
 *
 * Only a game's own per-game bottle is ever settled (`GameLibSteamBridge-<appId>`, one game per bottle). A relaunch of
 * the same appId cancels a pending settle and waits for one already running (`BottleSettles.cancel`), so a settle can
 * never end the services of the session it raced. The timer is unref'd (the sidecar exits by event-loop drain).
 */
import { logWarning, LogPrefix } from 'backend/logger'
import { reapBottleSurvivors } from './bridgeBottleReap'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { bridgeBottleNameFor } from './bridgeBottle'

/** Past Wine's own orderly shutdown (measured 3 to 4 s after the last user process, CrossOver 26.3). */
export const BOTTLE_SETTLE_DELAY_MS = 6_000

interface PendingSettle {
  timer: ReturnType<typeof setTimeout> | undefined
  /** The reap while it runs; never rejects. */
  running: Promise<void> | undefined
}

/** The pending exit settles of one boot, by appId (the `bottleSettles` member of the boot's game session). */
export interface BottleSettles {
  /**
   * Schedules the settle for `appId`'s bottle after `delayMs`. Returns false, and schedules nothing, unless
   * `bottleName` is exactly this appId's per-game bottle. A settle already pending for the appId is replaced.
   * Never throws.
   */
  schedule(
    deps: RustInvokeDeps,
    appId: string,
    bottleName: string,
    delayMs?: number
  ): boolean
  /**
   * Cancels the pending settle for `appId`, and resolves once one that is already running has finished. Call it
   * before a launch of the same appId touches the bottle. Never rejects; a no-op when nothing is pending.
   */
  cancel(appId: string): Promise<void>
}

/** One per boot (`createSteamGameSessionState`): the pending settles are instance state, never module state. */
export function createBottleSettles(): BottleSettles {
  const settles = new Map<string, PendingSettle>()
  return {
    schedule(deps, appId, bottleName, delayMs = BOTTLE_SETTLE_DELAY_MS) {
      const perGame = bridgeBottleNameFor(appId)
      if (!perGame || perGame !== bottleName) return false
      const earlier = settles.get(appId)
      if (earlier?.timer) clearTimeout(earlier.timer)

      const pending: PendingSettle = { timer: undefined, running: undefined }
      settles.set(appId, pending)
      pending.timer = setTimeout(() => {
        pending.timer = undefined
        pending.running = reapBottleSurvivors(deps, bottleName, {
          scope: 'idle-only'
        })
          .then(() => undefined)
          .catch((error: unknown) => {
            logWarning(
              [`bottle settle for appId ${appId} failed`, error],
              LogPrefix.Steam
            )
          })
          .finally(() => {
            if (settles.get(appId) === pending) settles.delete(appId)
          })
      }, delayMs)
      pending.timer.unref?.()
      return true
    },
    async cancel(appId) {
      const pending = settles.get(appId)
      if (!pending) return
      if (pending.timer) {
        clearTimeout(pending.timer)
        pending.timer = undefined
      }
      if (pending.running) await pending.running
      if (settles.get(appId) === pending) settles.delete(appId)
    }
  }
}
