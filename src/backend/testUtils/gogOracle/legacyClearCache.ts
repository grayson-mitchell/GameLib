import { isStore } from 'common/storeCapabilities'
import type { ClearCacheDeps } from 'backend/utils'
import type { Stores } from 'backend/services/types'
import { clearWikiGameInfoCache } from 'backend/info/wiki'
import { LogPrefix, logWarning } from 'backend/logger'

/**
 * The TypeScript `clearCache` and `clearAchievementCache` as they stood before 92.1-14 moved the GOG caches into Rust, kept here as the
 * oracle recorder's own copy (the `buildOracleLaunchHooks` precedent). The island's `GOGUser` calls `backend/utils`'s `clearCache`, so the oracle
 * suites mock that one export with this body and keep replaying the TypeScript's GOG store clears until 92.1-16 deletes the island and
 * this file with it.
 */
export type LegacyClearCacheDeps = Omit<ClearCacheDeps, 'stores'> & {
  stores: Pick<Stores, 'gog'>
}

interface LegacyClearCacheOptions {
  keepInstalled?: boolean
}

function installedGogLibrary(gog: LegacyClearCacheDeps['stores']['gog']) {
  const installed = new Set(
    gog.installedGamesStore.get('installed', []).map((game) => game.appName)
  )
  return gog.libraryStore
    .get('games', [])
    .filter((game) => installed.has(game.app_name))
}

export function legacyClearCache(
  deps: LegacyClearCacheDeps,
  library: 'gog',
  options: LegacyClearCacheOptions = {}
): Promise<void> {
  const { gog } = deps.stores
  const wiki = clearWikiGameInfoCache(deps).then(
    () => undefined,
    (error: unknown) => {
      logWarning(
        ['Could not clear the wiki game info cache:', error],
        LogPrefix.Backend
      )
    }
  )
  if (!isStore(library, 'gog')) throw new Error('legacyClearCache: gog only')
  const keptGog = options.keepInstalled ? installedGogLibrary(gog) : []
  gog.apiInfoCache.clear()
  gog.libraryStore.clear()
  if (keptGog.length > 0) gog.libraryStore.set('games', keptGog)
  gog.installInfoStore.clear()
  gog.achievementStore.clear()
  return wiki
}

export function legacyClearAchievementCache(
  deps: { stores: Pick<Stores, 'gog'> },
  appName: string
) {
  deps.stores.gog.achievementStore.delete(appName)
}
