import { RUST_ENGINE_CANCEL } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The cancel shim of the Steam bridge's tool runs (Phase 87, `gamelib-engine` `crossover::run_tool`). The tool run itself
 * is Rust's; an `AbortSignal` cannot cross `rustInvoke` (Pitfall 10), so a run is named with a cancel id and an abort sends
 * `engine_cancel` for it. 97.3-09 deleted `rustRunTool` and `steam/engine/rustRunTool.ts` with the TS bridge head; the
 * pinned-engine download's cancel (`pinnedEngine.ts`) is the one caller left. The body is one returned typed call (D-06).
 * The shim schedule in `engineWineShimSchedule.test.ts` pins the shape and the phase that deletes it.
 */

/** Cancels the run that registered `cancelId`. Resolves `true` when one was in flight, `false` when none was. */
export async function cancelRunTool(
  deps: RustInvokeDeps,
  cancelId: string
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_ENGINE_CANCEL, [{ cancelId }])
}
