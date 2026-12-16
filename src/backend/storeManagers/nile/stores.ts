import CacheStore from 'backend/cache'
import type { NileGameInfo } from 'common/types/nile'
import { NileInstallInfo } from 'common/types/nile'
import type { StoreFamilyDeps } from 'backend/stores/storeRoot'

/**
 * The two Amazon caches the sidecar still opens: `utils.ts` `clearCache` (TypeScript until 98) empties both on a sign-out
 * and writes the installed games back. `nileConfigStore` (the sign-in verdict) lost its last TS reader with the TS sign-in
 * probe (92.3-19) and its registration went here (92.3-20); Rust opens `nile_store/config.json` itself.
 */
export function createNileStores(deps: StoreFamilyDeps) {
  const installStore = new CacheStore<NileInstallInfo>(
    'nile_install_info',
    undefined,
    { root: deps.root, kind: 'cache' }
  )
  const libraryStore = new CacheStore<NileGameInfo[], 'library'>(
    'nile_library',
    null,
    { root: deps.root, kind: 'user-state' }
  )

  return { installStore, libraryStore }
}
