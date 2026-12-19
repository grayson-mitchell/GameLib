/**
 * Phase 82 (FND-02): the Steam-side half of the shared removal guard. Every Steam destructive site
 * (the bridge uninstall and bottle removal of plan 82-08, the direct and copy removals of plan
 * 82-09) builds its Rust request here, so the request shape cannot drift between sites.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { ManagerDeps } from 'backend/services/types'
import {
  collectKnownInstalls,
  knownInstallKey
} from 'backend/safety/knownInstalls'
import {
  protectedRootsFor,
  type ProtectedRootsDeps
} from 'backend/safety/protectedRoots'
import type { SafetyRequest, SafetyTarget } from 'common/types/safety'

/** What a request needs: the settings and app paths for protected roots, and every store's library. */
export interface SteamSafetyDeps extends ProtectedRootsDeps {
  libraryManagers: ManagerDeps['libraryManagers']
}

/** A Steam game as the guard sees it: its id and the deps that carry the request inputs. */
export interface SteamSafetySource {
  appId: string
  deps: SteamSafetyDeps
}

/**
 * The request for removing `targets` on behalf of one Steam game. `knownInstalls` is the cross-store
 * list without this game (`null` when a manager could not be read, which the guard answers as
 * `unknown`); `selfKey` is this game's own key; protected roots come from settings and app paths
 * only (D-08), never from a target.
 */
export function steamSafetyRequest(
  source: SteamSafetySource,
  targets: SafetyTarget[]
): SafetyRequest {
  const { deps, appId } = source
  return {
    targets,
    knownInstalls: collectKnownInstalls(deps, {
      runner: 'steam',
      appName: appId
    }),
    selfKey: knownInstallKey('steam', appId),
    protectedRoots: protectedRootsFor(deps)
  }
}
