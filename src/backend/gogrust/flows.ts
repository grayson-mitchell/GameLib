import {
  RUST_GOG_INSTALL,
  RUST_GOG_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG install and update transport (Phase 92.1, 92.1-03, D-12): the thin router's `install` and `update` run in Rust
 * (`gamelib-gog`), and these two shims are the typed download-manager hand-off, the TypeScript end of it. Each body is one returned
 * typed call (the 86 shape rule, `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each one (93, with the
 * TypeScript download manager).
 *
 * The answer is `unknown`, because the transport is untyped; the caller reads `{ status, error? }` out of it. There is no TypeScript
 * fallback (D-13, 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the install or
 * update that asked. Nothing in this file holds state, a timer or work at import (the sidecar exit contract).
 */

/**
 * `GOGGame.install`'s `gogdl` run (D-12): one GOG title, run to its end in Rust. It runs as long as the install, so the channel is
 * unbounded (`UNBOUNDED_RUST_CHANNELS`); the queue's cancel reaches it through the abort registry's forward. Rejects with Rust's
 * category word when the call could not be made.
 */
export async function gogInstall(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_INSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_INSTALL, args)
}

/**
 * `GOGGame.update` (D-12): `[appName, overwrites | null]`, one GOG update run to its end in Rust (`overwrites` may be `null` or left out
 * for a plain update; the `gog-redist` entry's update carries `dependencies`). Unbounded as {@link gogInstall} is. Rejects with Rust's
 * category word when the call could not be made.
 */
export async function gogUpdate(
  deps: RustInvokeDeps,
  args: RustInvokeArgsOf<typeof RUST_GOG_UPDATE>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_UPDATE, args)
}
