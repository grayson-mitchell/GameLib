/**
 * The Steam `Game` (Phase 90.2, 90.2-24, SC3, D-04): what `libraryManagers.steam.getGame` answers. A thin router with
 * no state and no orchestration. Launch is one Rust shim call; every other member is one member read, a scheduled
 * bridge function or a cross-store util. Install, update, uninstall and Stop are Rust's and are not members (98.3).
 *
 * `steamLaunchShimSchedule.test.ts` holds it to that shape (the D-04 source gate) and schedules it `deletedBy: 98`,
 * with `LibraryManager.getGame`. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import type { SteamGameInfo } from 'common/types/steam'
import type { GameInfo, GameSettings, LaunchOption } from 'common/types'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import type { Game } from 'common/types/game_manager'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SteamGameHandle } from './steamGameHandle'
import { findSteamGameInfo, isBottleEligibleFromMirror } from './memberReads'
import { steamlaunchPlay } from '../session/launchShims'
import { getBottleGameSettings } from '../bridge/bottleGameSettings'
import { syncSaves } from '../gameMaintenance'

export class SteamRouterGame implements Game, SteamGameHandle {
  readonly appId: string
  readonly deps: ManagerDeps

  constructor(appId: string, deps: ManagerDeps) {
    this.appId = appId
    this.deps = deps
  }

  /** The bottle's settings for a bottle-eligible game (D-11), else this game's own config. */
  async getSettings(): Promise<GameSettings> {
    if (isBottleEligibleFromMirror(this.deps, this.appId)) {
      return getBottleGameSettings(this)
    }
    const gameConfig = this.deps.gameConfigs.get(this.appId)
    return await gameConfig.getSettings()
  }

  /** The library mirror's entry, or the `{}` sentinel on a miss (260905-luf, WR-07). */
  getGameInfo(): GameInfo {
    return findSteamGameInfo(this.deps, this.appId) ?? ({} as GameInfo)
  }

  /** The library mirror's entry, or `undefined` on a miss; fires the Rust enrichment on the need test. */
  findGameInfo(): SteamGameInfo | undefined {
    return findSteamGameInfo(this.deps, this.appId)
  }

  onInstallOrUpdateOutput(
    _action: 'installing' | 'updating',
    _data: string,
    _totalDownloadSize: number
  ): void {
    logWarning(
      `SteamGame.onInstallOrUpdateOutput not implemented until Phase 2 (appId: ${this.appId})`,
      LogPrefix.Steam
    )
  }

  /**
   * Sync, so it reads the metadata mirror (the TS copy of Rust's `route::is_native`), per OS (D-11): true unless the game
   * is bottle-eligible, which off macOS none is.
   */
  isNative(): boolean {
    return !isBottleEligibleFromMirror(this.deps, this.appId)
  }

  /** One press of Play, in Rust (`steamlaunch_play`, D-04): the launch's own boolean (the bridge head is Rust's too). */
  async launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    return steamlaunchPlay(this.deps, this.appId)
  }

  syncSaves(
    arg: string,
    path: string,
    gogSaves?: GOGCloudSavesLocation[]
  ): Promise<string> {
    return syncSaves(this, arg, path, gogSaves)
  }
}
