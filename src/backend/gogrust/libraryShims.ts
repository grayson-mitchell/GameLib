import {
  RUST_GOG_UNINSTALL,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG library and game transport (Phase 92.1, 92.1-03, D-12, D-21, D-22): the thin GOG router's calls (92.1-07), the mirror's boot
 * pull (92.1-06), the sign-in probe (92.1-12) and the cache, save and download-manager cut-overs (92.1-14) reach the library and game
 * ops Rust owns (`gamelib-gog`, wired in 92.1-01 and 92.1-02) through the shims here, one per channel. Each body is one returned typed
 * call (the 86 shape rule, `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each shim (the phase of
 * its last caller).
 *
 * Every argument list is the channel's own zod tuple (`RustInvokeArgsOf`), so a tuple change is a type error here, and every answer is
 * `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13, 83
 * D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller. Nothing in this file
 * holds state, a timer or work at import (the sidecar exit contract).
 */

/** The positional arguments a call on channel `C` sends: the channel's own zod tuple. */
type Args<C extends RustInvokeChannel> = RustInvokeArgsOf<C>

/**
 * The thin router's `uninstall`: `gogdl` removes the install under the removal census, `[appName, { shouldRemovePrefix? }, { knownInstalls
 * | null, protectedRoots?, knownTitles? }]`. A census that could not be read (`knownInstalls: null`) refuses on the crate's
 * `gamelib-safety` guard and deletes nothing. Unbounded.
 */
export async function gogUninstall(
  deps: RustInvokeDeps,
  args: Args<typeof RUST_GOG_UNINSTALL>
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_UNINSTALL, args)
}
