// Maintenance cluster (syncSaves; the move is Rust's since 98.2-20 and Verify since 98.3-08) lifted out of SteamGame (62-08,
// mechanical this->steamGame). Public SteamGame entry points keep a delegating stub on the class; internal helpers are
// called directly by sibling lifted modules, importing forward only (gameEligibility/gameLaunchOverlay -> gameInstall ->
// gameLaunch -> gameBridgeLaunch). A call a test spies on stays a `steamGame.X()` call (quick-261107-an2).
import { GOGCloudSavesLocation } from 'common/types/gog'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SteamGameHandle } from './router/steamGameHandle'

export async function syncSaves(
  steamGame: SteamGameHandle,
  _arg: string,
  _path: string,
  _gogSaves?: GOGCloudSavesLocation[]
): Promise<string> {
  logWarning(
    `SteamGame.syncSaves not implemented until Phase 2 (appId: ${steamGame.appId})`,
    LogPrefix.Steam
  )
  return 'Steam library not implemented until Phase 2'
}
