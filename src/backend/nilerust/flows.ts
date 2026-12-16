import {
  RUST_NILE_INSTALL,
  RUST_NILE_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Amazon install and update transport (Phase 92.3, 92.3-07, D-12): the thin router's `install` and `update` run in Rust
 * (`gamelib-nile`), and these two shims are the typed download-manager hand-off, the TypeScript end of it. Each body is one returned
 * typed call (the 86 shape rule, `checkShimShape`); `nileShimSchedule.test.ts` pins that and the phase that deletes each one (93, with
 * the TypeScript download manager). Repair is not here: the download manager reaches it through the router's `repair`, which is
 * `libraryShims.ts`' `nileRepair` (98).
 *
 * The answer is `unknown`, because the transport is untyped; the caller reads `{ status, error? }` out of it. There is no TypeScript
 * fallback (D-13, 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the install or
 * update that asked. Nothing in this file holds state, a timer or work at import (the sidecar exit contract).
 */

/**
 * `NileGame.install`'s nile run (D-12): one Amazon title, run to its end in Rust. It runs as long as the install, so the channel is
 * unbounded (`UNBOUNDED_RUST_CHANNELS`); the queue's cancel reaches it through `nile_stop`. Rejects with Rust's category word when
 * the call could not be made.
 */
export async function nileInstall(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_NILE_INSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_INSTALL, args)
}

/**
 * `NileGame.update` (D-12): `[appName, maxWorkers?]`, one Amazon update run to its end in Rust (`maxWorkers` may be `null` or left
 * out). Unbounded as {@link nileInstall} is. Rejects with Rust's category word when the call could not be made.
 */
export async function nileUpdate(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_NILE_UPDATE>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_UPDATE, args)
}
