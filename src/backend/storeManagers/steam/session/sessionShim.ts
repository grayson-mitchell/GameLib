import type { SteamStoresDeps } from '../library/installRoot'

/**
 * The surviving TypeScript face of the Steam session (Phase 90, P-01). Since 98.3-14 it holds no lease: no TypeScript takes
 * one (the bridge install's is Rust's), so `acquireAuthenticated`, `dropLeases`, the lease table and the lease client are
 * deleted. What is left is a read of the config mirror and the stdin-EOF hook. It holds NO session policy: the token read,
 * the logon, the credential verdict, the shutdown and sign-out fences and the idle close are `gamelib-steamsvc`'s. It reads
 * and returns no token (T-90-49) and imports nothing from the token store.
 *
 * Sidecar exit contract: no timer, socket or child, nothing at load.
 */

export interface SteamSessionShim {
  /** The config mirror's `isLoggedIn`. */
  isLoggedIn(): boolean
  /** Stdin EOF: nothing is held, so there is nothing to drop. The shell owns the teardown. */
  releaseForShutdown(): Promise<void>
}

export type SteamSessionShimDeps = {
  stores: SteamStoresDeps['stores']
}

export function createSteamSessionShim(
  deps: SteamSessionShimDeps
): SteamSessionShim {
  const { stores } = deps
  return {
    isLoggedIn: () =>
      Boolean(stores.steam.configStore.get_nodefault('isLoggedIn')),

    releaseForShutdown() {
      // No IPC and no state: the shell's stdin-EOF / exit hook owns the Rust session teardown.
      return Promise.resolve()
    }
  }
}
