import { TypeCheckedStoreBackend } from 'backend/typed_store'
import type { StoreFamilyDeps } from 'backend/stores/storeRoot'

/**
 * The one Epic store the sidecar still opens (91.2-14, D-42). The four `store_cache/legendary_*` caches
 * (`install_info`, `library`, `games_override`, `gameinfo`) are Rust's alone now: the TS registrations are gone
 * and their `storeTable.json` rows stay because the Rust host opens the files.
 */
export function createLegendaryStores(deps: StoreFamilyDeps) {
  /**
   * Epic's persisted sign-in verdict (`expired`) — Phase 49 D-05.
   *
   * Deliberately NOT named `configStore`: that name is the GLOBAL `configStore`, and this store lives in its own
   * `legendary_store` directory, distinct from `legendaryConfigPath` (legendary's own data dir), so legendary can
   * never see or delete it. Deleted in Phase 92.
   */
  const legendaryConfigStore = new TypeCheckedStoreBackend(
    'legendaryConfigStore',
    { cwd: 'legendary_store' },
    { kind: 'user-state' },
    deps
  )

  return { legendaryConfigStore }
}
