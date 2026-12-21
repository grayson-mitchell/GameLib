import { RUST_NILE_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Amazon library transport (Phase 92.3, 92.3-07, D-12, D-20, D-21): the mirror's boot pull reaches the library op Rust owns
 * (`gamelib-nile`, wired in 92.3-01) through the shim here. (98.4-08: the thin router's `nileInstallInfo`, `nileInstallState` and
 * `nileRefreshInstalled` are deleted with the router pair.) Each body is one returned typed call (the 86 shape rule, `checkShimShape`); `nileShimSchedule.test.ts` pins that and the
 * phase that deletes each shim: 98, with the router pair (the cross-runner channels keep a Steam TypeScript leg until then). The
 * install and update shims are `flows.ts`, the download manager's hand-off, deleted in 93.
 *
 * Every answer is `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13,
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
