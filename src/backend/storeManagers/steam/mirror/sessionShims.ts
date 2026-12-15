import { z } from 'zod'
import {
  RUST_STEAMLIB_BRIDGE_FAILED,
  RUST_STEAMLIB_BRIDGE_RUNNING,
  RUST_STEAMLIB_SESSION_NATIVE
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'

/**
 * The typed async shims over the owner's session flags (`gamelib-steamlib` `session.rs`, Phase 89, D-26, D-03 group 2).
 * Three flags live there: which apps have a native install in flight, which apps' bridge failed this session, and
 * (90.2-07, ruling 5) which apps have a bridged launch starting or running. The
 * promise-bearing join tables (`nativeInstallsInFlight`, `bridgeLaunchesInFlight`) stay in the TS
 * and are never awaited here: a shim awaits Rust, so it must never run inside the single-flight guard (RESEARCH
 * Pitfall 1). Each shim is scheduled for deletion in `steamLibShimSchedule.test.ts` (Phase 90 moves the TS callers into
 * Rust).
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */

/** The three ops a native install sends (the owner's `NativeOp`). */
export type SessionNativeOp = 'begin' | 'end' | 'aborted'

/**
 * One native-install run token (`steamlib_session_native`). The owner keeps a max register per op, so a stale or
 * out-of-order token moves nothing. It applies no reply: the in-flight flag is read by the install poll through the
 * owner, not by the sidecar, so there is nothing to put in the mirror. The caller sends it fire and forget.
 */
export async function steamlibSessionNative(
  deps: RustInvokeDeps,
  input: { appId: string; token: number; op: SessionNativeOp }
): Promise<void> {
  await deps.requestRustInvoke(RUST_STEAMLIB_SESSION_NATIVE, [input])
}

/** What the session ops answer: the owner's `rev` and the app's flags (read-your-writes). Strict, like the frames. */
const sessionReply = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  inFlight: z.boolean(),
  aborted: z.boolean(),
  bridgeFailed: z.boolean()
})

/**
 * The call a bridge-failed op makes: send `args` on `channel`, validate the session answer and apply the app's flag to
 * the mirror at the answer's `rev`. An answer that is not the one this takes is logged by channel and not applied,
 * because the owner's frame for the same op carries the whole set and fills the mirror anyway. A rejection from Rust
 * propagates (there is no TS fallback, D-16).
 */
async function callAndApplyFlag<C extends typeof RUST_STEAMLIB_BRIDGE_FAILED>(
  deps: RustInvokeDeps & SteamLibraryStateDeps,
  channel: C,
  appId: string,
  args: RustInvokeArgsOf<C>
): Promise<void> {
  const answer = await deps.requestRustInvoke(channel, args)
  const parsed = sessionReply.safeParse(answer)
  if (!parsed.success) {
    logWarning(
      `steam library shim: ${channel} answered a reply that is not { rev, inFlight, aborted, bridgeFailed }`,
      LogPrefix.Steam
    )
    return
  }
  deps.steamSession.libraryState.library.applyBridgeFailedReply(
    parsed.data.rev,
    appId,
    parsed.data.bridgeFailed
  )
}

/**
 * Marks or clears `appId` in the owner's bridge-failed set (`steamlib_bridge_failed`, `bridgeFailedThisSession`). The
 * answer carries the app's flag at the `rev` it was read, and it is applied to the mirror before the promise resolves
 * (D-02), so a caller that awaits it reads its own write from `mirror.bridgeFailedHas`. The owner's frame for the same
 * op carries the whole set and crosses the answer on the pipe; the mirror keeps whichever is newer per app.
 *
 * `mark` then `clear` do not commute, so the callers await each call: one appId never has two in flight.
 */
export async function steamlibBridgeFailed(
  deps: RustInvokeDeps & SteamLibraryStateDeps,
  appId: string,
  op: 'mark' | 'clear'
): Promise<void> {
  return callAndApplyFlag(deps, RUST_STEAMLIB_BRIDGE_FAILED, appId, [
    { appId, op }
  ])
}

/**
 * Adds `appId` to the owner's bridge-running set (`steamlib_bridge_running`, 90.2-07, ruling 5): a bridged launch of
 * it is in `bridgeLaunchesInFlight` (96.2-22; Rust's sessions are the owner's other set). The Mac Steam restart check reads the set in Rust, so the
 * TS never answers a call from Rust about its tables. Applies no reply: the mirror holds nothing of it.
 */
export async function steamlibBridgeRunningSet(
  deps: RustInvokeDeps,
  appId: string
): Promise<void> {
  await deps.requestRustInvoke(RUST_STEAMLIB_BRIDGE_RUNNING, [
    { appId, op: 'set' }
  ])
}

/**
 * Removes `appId` from the owner's bridge-running set (`steamlib_bridge_running`, 90.2-07, ruling 5): no bridged launch
 * of it is left in either table. Applies no reply.
 */
export async function steamlibBridgeRunningClear(
  deps: RustInvokeDeps,
  appId: string
): Promise<void> {
  await deps.requestRustInvoke(RUST_STEAMLIB_BRIDGE_RUNNING, [
    { appId, op: 'clear' }
  ])
}
