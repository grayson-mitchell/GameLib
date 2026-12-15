import { TypeCheckedStoreBackend } from '../typed_store'
import type { StoreFamilyDeps } from 'backend/stores/storeRoot'

/**
 * The one GOG store the sidecar still opens (92.1-16, D-19, D-22): `gogConfigStore`, the sign-in verdict (`expired`),
 * the `isLoggedIn` mirror and the `userData` document, read by the sign-in probe pass and verdict until 92.2 deletes
 * the TS mirror. Moved here unchanged from `storeManagers/gog/stores.ts`, the way `humbleConfigStore.ts` moved.
 *
 * The other eight GOG stores (`installed`, `privateBranches`, `saveTimestamps` and the `store_cache/gog_*` caches) are
 * Rust's alone now: the TS registrations are gone with the GOG TypeScript and their `storeTable.json` rows stay
 * (`genStoreTable.ts` `EXTRA_ROWS`) because the Rust host opens the files.
 */
export function createGogConfigStores(deps: StoreFamilyDeps) {
  const configStore = new TypeCheckedStoreBackend(
    'gogConfigStore',
    {
      cwd: 'gog_store'
    },
    { kind: 'user-state' },
    deps
  )

  return { configStore }
}
