import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { SteamUpdateState } from './updateTypes'

/**
 * What is left of the update-state module over the owner's cache (`gamelib-steamlib` `updates.rs`, Phase 89, D-31): one
 * mirror read. The per-boot cache that `steamInstallRuntime.updateStates` held is Rust's, and the owner decides what the
 * badge says. The renderer keeps its pull (`getSteamUpdateInfo`), which answers from the mirror; no push is added for
 * badges (D-18).
 *
 * 90.1-26: the needs-PICS read, the observation and the size estimate went with the detection pass, which is
 * `gamelib-steaminstall`'s (it calls the owner in-process). 95.3-18: the invalidate shim and the reply-applying helper
 * went after 95.3-17 moved the bridge update into Rust and removed their last caller; that channel retires in 95.3-20.
 * What stays is the read the auto-update marker uses (scheduled with that caller, Phase 98).
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */

/**
 * The state Rust holds for `appId`, read from the mirror it answers into (D-31: the badge's pull reads this).
 * Relocated verbatim from `updateDetection.ts` (90.1-23, S6; that file is deleted in 90.1-26); a mirror read, not a
 * shim, scheduled with its last TS caller in `steamLibShimSchedule.test.ts`.
 */
export function getLastKnownSteamUpdateState(
  deps: SteamLibraryStateDeps,
  appId: string
): SteamUpdateState | undefined {
  return deps.steamSession.libraryState.library.updateState(appId)
}
