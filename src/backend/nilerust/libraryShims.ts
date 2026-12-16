import { RUST_NILE_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Amazon library and game transport (Phase 92.3, 92.3-07, D-12, D-20, D-21): the thin nile router's calls (92.3-09) and the
 * mirror's boot pull reach the library and game ops Rust owns (`gamelib-nile`, wired in 92.3-01) through the shims here, one per
 * channel. Each body is one returned typed call (the 86 shape rule, `checkShimShape`); `nileShimSchedule.test.ts` pins that and the
 * phase that deletes each shim.
 *
 * Every argument list is the channel's own zod tuple (`RustInvokeArgsOf`), so a tuple change is a type error here, and every answer
 * is `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13,
 * 83 D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller. Nothing in this
 * file holds state, a timer or work at import (the sidecar exit contract).
 */

/**
 * The boot pull of the library mirror (92.3-07): `[]`, answering the whole Rust library state as `{ rev, entries, installed }`. The
 * caller bounds its own wait. Deleted in 98 with the mirror it feeds and the router pair.
 */
export async function nileLibrarySnapshot(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_NILE_LIBRARY_SNAPSHOT, [])
}
