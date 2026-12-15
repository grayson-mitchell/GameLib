import { TypeCheckedStoreBackend } from '../typed_store'
import type { StoreFamilyDeps } from 'backend/stores/storeRoot'

/**
 * The `humbleConfigStore` TS mirror, kept until Phase 92.2 (moved 92 -> 92.2; 82-STATE-OWNERSHIP.md; D-24: Rust is its sole writer and
 * TS reads it). Moved here unchanged from `backend/humble/stores.ts` by 94-30. The ten `store_cache/humble_*` stores that
 * file also built are deleted (Rust owns the library, the sync state and the claim records; their `storeTable.json`
 * rows stay for the Rust host).
 */
export function createHumbleStores(deps: StoreFamilyDeps) {
  const configStore = new TypeCheckedStoreBackend(
    'humbleConfigStore',
    {
      cwd: 'humble_store'
    },
    { kind: 'user-state', tokenBearing: true },
    deps
  )

  return {
    configStore
  }
}
