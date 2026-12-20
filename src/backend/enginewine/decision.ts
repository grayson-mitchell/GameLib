import { RUST_ENGINE_CX_RESOLVE_BIN_DIR } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The engine decision lives in Rust (Phase 87, `gamelib-engine` `decision`). The one TS question left is where
 * CrossOver is; the launch and creation decision shims went with the TS bridge install (98.3-13). The body is one
 * returned typed call (D-06). The shim schedule in `engineWineShimSchedule.test.ts` pins the shape and the phase that
 * deletes it.
 */

/** The CrossOver bin-dir lookup's argument: the wine binaries the caller already knows (the persisted `wineVersion.bin`). */
export interface ResolveBinDirRequest {
  hintWineBins?: string[]
}

/**
 * Where CrossOver's `bin` directory is (D-04): the hinted wine binaries, the memo, the two default install locations,
 * then the shell's Spotlight search. Resolves the path, or `null` for "not installed"; rejects with Rust's category word
 * when the call could not be made. The bridge's call sites go through `storeManagers/steam/engine/crossoverBinDir.ts`,
 * which folds a rejection into "not installed" as the TS locator's `resolveCrossoverBinDirAsync` did.
 */
export async function resolveCrossoverBinDir(
  deps: RustInvokeDeps,
  args: ResolveBinDirRequest
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_ENGINE_CX_RESOLVE_BIN_DIR, [args])
}
