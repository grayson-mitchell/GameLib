import { RUST_GOG_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The GOG library transport (Phase 92.1, 92.1-03, D-12, D-21, D-22): the mirror's boot pull (92.1-06) reaches the library op Rust
 * owns (`gamelib-gog`, wired in 92.1-01 and 92.1-02) through the shim here. (98.4-08: the thin router's `gogInstallInfo` and
 * `gogRefreshInstalled`, and `saveShims.ts`'s `gogSyncSaves`, are deleted with the router.) Each body is one returned typed
 * call (the 86 shape rule, `checkShimShape`); `gogShimSchedule.test.ts` pins that and the phase that deletes each shim (the phase of
 * its last caller).
 *
 * Every answer is `unknown`, because the transport is untyped; the caller reads what it needs out of it. There is no TypeScript fallback (D-13, 83
 * D-04): a rejected call (an argument the crate refused, the shell not ready, a lost reply) rejects the caller. Nothing in this file
 * holds state, a timer or work at import (the sidecar exit contract).
 */

/**
 * The boot pull of the library mirror (92.1-06): `[]`, answering the whole Rust library state as `{ rev, games, installed,
 * missingInstallFolders }`. The caller bounds its own wait.
 */
export async function gogLibrarySnapshot(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_GOG_LIBRARY_SNAPSHOT, [])
}
