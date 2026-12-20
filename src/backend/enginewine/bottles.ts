import type { SafetyKnownInstall } from 'common/types/safety'
import { RUST_ENGINE_BOTTLE_REMOVE_BRIDGE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The engine's bottle operations live in Rust (Phase 87, `gamelib-engine` `bottles`). The one shim left here is the
 * guarded removal of a Steam game's own per-game bridge bottle; the engine switch shim went with the TS bridge install
 * (98.3-13). The body is one returned typed call (D-06). The shim schedule in `engineWineShimSchedule.test.ts` pins the
 * shape and the phase that deletes it.
 */

/**
 * What `engine_bottle_remove_bridge` is asked (95.1-14, 95.1-15): the Steam appId and the facts the removal guard
 * decides from. The bottle's name and path are never members; Rust computes `GameLibSteamBridge-<appId>` itself
 * and answers `bad-args` to a planted one.
 */
export interface RemoveBridgeRequest {
  appId: string
  /** Every library entry with an install location; `null` when the list could not be read (the guard then refuses). */
  knownInstalls: SafetyKnownInstall[] | null
  /** The key of the game being removed; its own entry is not a sibling. */
  selfKey?: string | null
  protectedRoots: string[]
  /** The stored Phase 17 bottle name and the shared CrossOver bottle, trimmed and non-empty. */
  protectedNames: string[]
}

/**
 * Removes a Steam game's own per-game bridge bottle, and only that one, behind the safety guard. Resolves
 * `{outcome: 'removed' | 'absent' | 'refused' | 'invalid' | 'failed', reason?, otherKey?}`. Rejects with Rust's
 * category word when the call could not be made.
 */
export async function removeBridgeBottle(
  deps: RustInvokeDeps,
  request: RemoveBridgeRequest
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_ENGINE_BOTTLE_REMOVE_BRIDGE, [request])
}
