// Maintenance cluster (repair, syncSaves; the move is Rust's since 98.2-20) lifted out of SteamGame (62-08, mechanical this->steamGame).
// Public SteamGame entry points keep a delegating stub on the class; internal
// helpers are called directly by sibling lifted modules (this one may import
// gameEligibility and gameInstall), importing forward only
// (gameEligibility/gameLaunchOverlay -> gameInstall -> gameLaunch ->
// gameBridgeLaunch). A call a test spies on stays a `steamGame.X()` call
// (quick-261107-an2).
import { ExecResult } from 'common/types'
import { GOGCloudSavesLocation } from 'common/types/gog'
import { logWarning, LogPrefix } from 'backend/logger'
import { findBridgeInstallBottle } from './bridgeBottle'
import { driveBridgeVerify } from './bridgeMaintenanceDriver'
import { readAcfUpdateState } from './library/acfUpdateState'
import { steaminstallValidate } from './session/installShims'
import { parseExecReply } from './session/installReplies'
import type { SteamGameHandle } from './router/steamGameHandle'

// repair() is Verify (quick 261120-p2j), routed like SteamGame.update(): a bridge install runs a
// chunk-level depot verify that runs in Rust (bridgeMaintenanceDriver.ts, 95.3); a Steam-registered install asks Mac Steam to
// StartValidatingApp, or opens steam://validate (steaminstall_validate, 90.1-25); anything else is a Phase 17
// bottle install that verifies inside its own bottle.
export async function repair(steamGame: SteamGameHandle): Promise<ExecResult> {
  // Same route predicates as SteamGame.update(): bridge first, then Steam-registered.
  if (!findBridgeInstallBottle(steamGame.deps.paths, steamGame.appId)) {
    if (
      (await readAcfUpdateState(steamGame.deps, steamGame.appId, 'native')) !==
      null
    ) {
      // 90.1-25: Rust rejects with the user-facing message (a running game, files Steam still reports bad), which the
      // repair dispatcher shows, so only a reply is narrowed and a rejection propagates.
      return parseExecReply(
        await steaminstallValidate(steamGame.deps, steamGame.appId)
      )
    }
    throw new Error(
      `Steam verifies this game inside its bottle (appId ${steamGame.appId})`
    )
  }
  return driveBridgeVerify(steamGame)
}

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
