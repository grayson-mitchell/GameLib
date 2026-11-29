import { RUST_STEAMLIB_SESSION_NATIVE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The typed async shims over the owner's session flags (`gamelib-steamlib` `session.rs`, Phase 89, D-26, D-03 group 2).
 * Two flags live there: which apps have a native install in flight, and which apps' bridge failed this session. The
 * promise-bearing join tables (`nativeInstallsInFlight`, `bridgeLaunchesInFlight`, `bridgeLaunchBottles`) stay in the TS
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
