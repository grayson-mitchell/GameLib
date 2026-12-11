import { RUST_HUMBLE_RECOMPUTE_OWNERSHIP } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The Humble ownership recompute after a Steam library refresh (Phase 94, 94-29, D-04, D-24). Rust owns the
 * Humble library and the derivation of which keys the user already owns on Steam (`gamelib-humble`'s
 * `library::ownership`); the TypeScript Steam refresh (`steamFlowRegistration.ts`) only has to say when. The one
 * `humble_recompute_ownership` call resolves `null` once the flags are re-derived and persisted. A caller keeps
 * its own try/catch: a failed recompute is a warning, never a failed refresh.
 *
 * Sidecar exit contract: a single `rustInvoke` call on the transport's own (unref'd, bounded) timer, no handle
 * of its own. Deleted in Phase 92.2 (moved 92 -> 92.2), when Rust holds the Steam library and runs the recompute itself.
 */
export function recomputeHumbleOwnership(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_HUMBLE_RECOMPUTE_OWNERSHIP, [])
}
