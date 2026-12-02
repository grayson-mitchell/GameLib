import {
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Epic install and update transport (Phase 91, 91-20, D-12): `LegendaryGame.install` and `update` run in Rust
 * (`gamelib-legendary`), and these two shims are the TypeScript end of it. Each body is one returned typed call (the 86 shape
 * rule, `checkShimShape`); `legendaryShimSchedule.test.ts` pins that and the phase that deletes each one (93).
 *
 * The answer is `unknown`, because the transport is untyped; `LegendaryGame` reads `{ status, error? }` out of it. There is no
 * TypeScript fallback (D-13, 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply)
 * rejects the install or update that asked.
 */

/** One Epic install, as the `legendary_install` zod schema takes it. */
export type LegendaryInstallRequest = RustInvokeArgsOf<
  typeof RUST_LEGENDARY_INSTALL
>[0]

/** One Epic update, as the `legendary_update` zod schema takes it. */
export type LegendaryUpdateRequest = RustInvokeArgsOf<
  typeof RUST_LEGENDARY_UPDATE
>[0]

/**
 * `LegendaryGame.install`'s legendary run (91-20, D-12): `legendary install` for one Epic title, run to its end in Rust
 * (the install info, the argv, the progress parse and the out-of-memory retry), answering `{ status: 'done' | 'error' |
 * 'abort', error? }` as `unknown`. It runs as long as the install, so the channel is unbounded (`UNBOUNDED_RUST_CHANNELS`);
 * the queue's cancel (`callAbortController(appName)`) reaches it through the abort registry's forward. Rejects with Rust's
 * category word when the call could not be made.
 */
export async function legendaryInstall(
  deps: RustInvokeDeps,
  args: LegendaryInstallRequest
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_INSTALL, [args])
}

/**
 * `LegendaryGame.update` (91-20, D-12): `legendary update` for one Epic title, run to its end in Rust, answering `{ status:
 * 'done' | 'error' }` as `unknown`. Unbounded as {@link legendaryInstall} is. Rejects with Rust's category word when the call
 * could not be made.
 */
export async function legendaryUpdate(
  deps: RustInvokeDeps,
  args: LegendaryUpdateRequest
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_LEGENDARY_UPDATE, [args])
}
