import { z } from 'zod'
import { steamUpdateState } from 'common/types/ipc/sidecarInternal'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMLIB_UPDATE_INVALIDATE,
  type RustSteamLibChannel
} from 'common/types/sidecarTransport'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { SteamUpdateState } from './updateTypes'

/**
 * The typed async shims over the owner's update-state cache (`gamelib-steamlib` `updates.rs`, Phase 89, D-03 group 3,
 * D-24, D-31). The per-boot cache that `steamInstallRuntime.updateStates` held is Rust's: `detectSteamUpdates` keeps the
 * ACF read, the one batched anonymous PICS call and the Steam-process probe, and sends the owner one observation per
 * app per pass. The owner decides what the badge says and holds the state, the time PICS last answered and the size
 * estimate.
 *
 * Each op answers `{ rev, appId, state }`: the `rev` its frame was queued at and the state the op left for the app
 * (`null` when the owner holds none). The reply is applied to the sidecar's mirror before the promise resolves (D-02), so
 * `mirror.updateState(appId)` reads the caller's own write. The owner's `steamLibraryChanged` frame for the same op
 * crosses the reply on the pipe; the mirror keeps whichever carries the newer `rev` per app. The renderer keeps its
 * pull (`getSteamUpdateInfo`), which now answers from the mirror (D-31): no push is added for badges (D-18).
 *
 * Each shim is scheduled for deletion in `steamLibShimSchedule.test.ts` (Phase 90 moves the TS callers into Rust).
 * 90.1-26: the needs-PICS read, the observation and the size estimate are deleted with `updateDetection.ts`, their one
 * caller (the detection pass and the estimate are `gamelib-steaminstall`'s, which calls the owner in-process).
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */

/** What every update op answers. Strict, like the frames: a reply that does not match is not applied. */
const updateReply = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  appId: z.string().regex(/^\d{1,10}$/),
  state: steamUpdateState.nullable()
})

/** What a shim needs: the one rustInvoke call and the mirror the reply lands in. */
type ShimDeps = RustInvokeDeps & SteamLibraryStateDeps

/**
 * The one call every update op makes: send `args` on `channel`, validate the `{ rev, appId, state }` answer, apply it
 * to the mirror, then return the state. A rejection from Rust propagates (there is no TS fallback, D-16); an answer
 * that does not match is logged by channel and not applied, because the frame the owner queued for the same op fills
 * the mirror anyway.
 */
async function callAndApplyUpdate<C extends RustSteamLibChannel>(
  deps: ShimDeps,
  channel: C,
  args: RustInvokeArgsOf<C>
): Promise<SteamUpdateState | null> {
  const answer = await deps.requestRustInvoke(channel, args)
  const parsed = updateReply.safeParse(answer)
  if (!parsed.success) {
    logWarning(
      `steam library shim: ${channel} answered a reply that is not { rev, appId, state }`,
      LogPrefix.Steam
    )
    return null
  }
  const { rev, appId, state } = parsed.data
  deps.steamSession.libraryState.library.applyUpdateReply(rev, appId, state)
  return state
}

/** Forgets an app's update state and the time PICS last answered for it (after an update, or one found already current). */
export async function steamlibUpdateInvalidate(
  deps: ShimDeps,
  appId: string
): Promise<SteamUpdateState | null> {
  return callAndApplyUpdate(deps, RUST_STEAMLIB_UPDATE_INVALIDATE, [{ appId }])
}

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
