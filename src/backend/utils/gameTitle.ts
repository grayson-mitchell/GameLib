/**
 * Quick task 260905-mv5 (D-02): the single title-fallback chain for every
 * backend consumer that reads a possibly-`{}` Steam `GameInfo` (D-01, the
 * cross-runner sentinel `getGameInfo()` can return on a double cache miss --
 * kept as-is, not relitigated here).
 *
 * Relocated out of `backend/downloadmanager/utils.ts` (where `resolveGameTitle`
 * originated, quick task 260905-luf) so `backend/utils.ts` can reach the same
 * fallback logic without importing `backend/downloadmanager/utils.ts` --
 * that module itself imported FROM `backend/utils.ts` (`isEpicServiceOffline`, `sendGameStatusUpdate`), so a runtime import in the
 * other direction would close a cycle (HAZARD B, plan evidence).
 *
 * This module is deliberately ZERO-RUNTIME-IMPORT: every import below is
 * `import type`, erased entirely at compile time. That is what makes it
 * cycle-free to import from `backend/utils.ts` -- there is nothing here for
 * a bundler or the CommonJS loader to actually load at runtime, only type
 * information.
 */

import type { GameInfo, Runner } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'

// Type-only reference, erased at compile time: no runtime import of the store managers here.
type LibraryManagers = ManagerDeps['libraryManagers']

/**
 * The one fallback chain every title consumer in this file delegates to.
 * `live` wins when present (truthy); else `fallback`; else the raw
 * `appName`. Never returns an empty string when `appName` is non-empty: an
 * empty-string `live` (falsy) is treated as absent, same as `undefined`.
 */
function pickTitle(
  live: string | undefined,
  appName: string,
  fallback?: string
): string {
  return live || fallback || appName
}

/**
 * Quick task 260905-luf (D-01): the single fallback chain for every
 * DownloadManager title consumer that reads a possibly-`{}` Steam GameInfo.
 * Re-exported unchanged (same name, same signature, same behaviour) from
 * `backend/downloadmanager/utils.ts` so its 3 existing `jest.mock()` callers
 * (`downloadqueue.test.ts`, `downloadQueueFlows.test.ts`, `utils.test.ts`)
 * keep working without modification.
 */
export function resolveGameTitle(
  libraryManagers: LibraryManagers,
  runner: Runner,
  appName: string,
  fallback?: GameInfo
): string {
  const { title } = libraryManagers[runner].getGame(appName).getGameInfo()
  return pickTitle(title, appName, fallback?.title)
}
