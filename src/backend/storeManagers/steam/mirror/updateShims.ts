import { z } from 'zod'
import { steamUpdateState } from 'common/types/ipc/sidecarInternal'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMLIB_UPDATE_INVALIDATE,
  RUST_STEAMLIB_UPDATE_NEEDS_PICS,
  RUST_STEAMLIB_UPDATE_OBSERVE,
  RUST_STEAMLIB_UPDATE_SET_ESTIMATE,
  type RustSteamLibChannel
} from 'common/types/sidecarTransport'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { SteamUpdateEstimate, SteamUpdateState } from './updateTypes'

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
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */

/** One candidate of a detection pass, as the owner decodes it (`UpdateObservation`). */
export type SteamUpdateObservation = RustInvokeArgsOf<
  typeof RUST_STEAMLIB_UPDATE_OBSERVE
>[0]

/** What every update op answers. Strict, like the frames: a reply that does not match is not applied. */
const updateReply = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  appId: z.string().regex(/^\d{1,10}$/),
  state: steamUpdateState.nullable()
})

/** What `steamlib_update_needs_pics` answers. */
const needsPicsReply = z.strictObject({ needsPics: z.boolean() })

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

/**
 * Whether the next detection pass has to ask PICS about this app (`steamlib_update_needs_pics`). The owner holds the
 * cache, so it says which apps the one batched call must name: a build answered inside the TTL is reused and needs no
 * call. A read: nothing is applied to the mirror. An answer that does not match is taken as "ask", the safe side.
 */
export async function steamlibUpdateNeedsPics(
  deps: RustInvokeDeps,
  obs: SteamUpdateObservation
): Promise<boolean> {
  const answer = await deps.requestRustInvoke(RUST_STEAMLIB_UPDATE_NEEDS_PICS, [
    obs
  ])
  const parsed = needsPicsReply.safeParse(answer)
  return parsed.success ? parsed.data.needsPics : true
}

/**
 * One app of one detection pass: the ACF fields, the PICS outcome and the probes. The owner decides the state, holds it
 * and answers it. The calls of one pass are awaited one after the other, so an app's `prior` is the one its last
 * observation left.
 */
export async function steamlibUpdateObserve(
  deps: ShimDeps,
  obs: SteamUpdateObservation
): Promise<SteamUpdateState | null> {
  return callAndApplyUpdate(deps, RUST_STEAMLIB_UPDATE_OBSERVE, [obs])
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
 * Relocated verbatim from `updateDetection.ts` (90.1-23, S6), which re-exports it for its remaining importers until
 * that file is deleted; a mirror read, not a shim, scheduled with its last TS caller in `steamLibShimSchedule.test.ts`.
 */
export function getLastKnownSteamUpdateState(
  deps: SteamLibraryStateDeps,
  appId: string
): SteamUpdateState | undefined {
  return deps.steamSession.libraryState.library.updateState(appId)
}

/** Attaches a computed size estimate to the app's update state; an app with no state keeps none. */
export async function steamlibUpdateSetEstimate(
  deps: ShimDeps,
  appId: string,
  estimate: SteamUpdateEstimate
): Promise<SteamUpdateState | null> {
  return callAndApplyUpdate(deps, RUST_STEAMLIB_UPDATE_SET_ESTIMATE, [
    { appId, estimate }
  ])
}
