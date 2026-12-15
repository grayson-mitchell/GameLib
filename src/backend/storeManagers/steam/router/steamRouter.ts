/**
 * The Steam `Game` (Phase 90.2, 90.2-24, SC3, D-04): what `libraryManagers.steam.getGame` answers. A thin router with
 * no state and no orchestration. Each routed member (launch, launchWithoutSteam, install, update, uninstall, stop) is
 * one Rust shim call and one branch on its answer, between the Rust result and one scheduled bridge or bottle function;
 * every other member is one call to a shim, a member read, a scheduled bridge function or a cross-store util.
 *
 * `steamLaunchShimSchedule.test.ts` holds it to that shape (the D-04 source gate) and schedules it `deletedBy: 98`,
 * with `LibraryManager.getGame`. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import type { SteamGameInfo } from 'common/types/steam'
import type {
  ExecResult,
  ExtraInfo,
  GameInfo,
  GameSettings,
  InstallArgs,
  LaunchOption
} from 'common/types'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import type { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import type { EnginePin, NonCrossoverEngine } from 'common/types/engine'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import type { SteamGameHandle } from './steamGameHandle'
import {
  findSteamGameInfo,
  isBottleEligibleFromMirror,
  isNativeFromMirror,
  isSteamGameAvailable,
  steamExtraInfo
} from './memberReads'
import { gatherRemovalFacts } from './uninstallFacts'
import {
  steamlaunchDirectLaunchVerdict,
  steamlaunchInstall,
  steamlaunchLaunchWithoutSteamOnce,
  steamlaunchPlay,
  steamlaunchStop,
  steamlaunchUninstall,
  steamlaunchUpdate
} from '../session/launchShims'
import { steamlibInstallClear } from '../mirror/libraryShims'
import { clearAutoUpdateAttempt } from '../autoUpdateAttempts'
import { getBottleGameSettings } from '../bridge/bottleGameSettings'
import { launchBridgeRouteInFlight } from '../bridge/bridgeLaunchRoute'
import { prepareBridgeLaunch } from '../bridge/bridgeLaunchUpdateGate'
import { bridgeDirectLaunchVerdict } from '../bridge/directLaunchBridge'
import { stopBridgeSession } from '../bridge/bridgeStopProbe'
import {
  installBottleOrBridge,
  removeDemotedNativeOrphan,
  settleInstallAnswer
} from '../bottleInstallRoute'
import {
  driveBridgeUninstall,
  driveBridgeUpdate
} from '../bridgeMaintenanceDriver'
import { ensureBuiltInEngineForInstall } from '../engine/pinnedEngine'
import { moveInstall, repair, syncSaves } from '../gameMaintenance'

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
    return gameConfig.config || gameConfig.getSettings()
  }

  /** The library mirror's entry, or the `{}` sentinel on a miss (260905-luf, WR-07). */
  getGameInfo(): GameInfo {
    return findSteamGameInfo(this.deps, this.appId) ?? ({} as GameInfo)
  }

  /** The library mirror's entry, or `undefined` on a miss; fires the Rust enrichment on the need test. */
  findGameInfo(): SteamGameInfo | undefined {
    return findSteamGameInfo(this.deps, this.appId)
  }

  getExtraInfo(): Promise<ExtraInfo> {
    return steamExtraInfo(this.deps, this.appId)
  }

  importGame(): Promise<ExecResult> {
    logWarning(
      `SteamGame.importGame not implemented until Phase 2 (appId: ${this.appId})`,
      LogPrefix.Steam
    )
    return Promise.resolve({
      stdout: '',
      stderr: 'Steam library not implemented until Phase 2'
    })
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
   * The install route in Rust (`steamlaunch_install`, 90.2-18): an install Rust ran or refused, or the bridge install
   * the TS half runs with Rust's answer. A demoted native orphan is removed FIRST (quick-260821-le0's order, 96.3-13
   * PD-08): the bottled terminal runs inside `steamlaunch_install` now, so the removal can no longer follow Rust's
   * answer. It needs the removal facts only the TS holds (90.2-19) and its three gates make it a no-op for almost
   * every install; `settleInstallAnswer` re-checks the same gates for a finished answer that still flags one.
   */
  async install(args: InstallArgs): Promise<InstallResult> {
    await removeDemotedNativeOrphan(this)
    const answer = await steamlaunchInstall(this.deps, this.appId, args)
    return 'result' in answer
      ? settleInstallAnswer(this, answer)
      : installBottleOrBridge(this, args, answer)
  }

  /** The engine switch's pin source: the pinned built-in engine, `null` when it could not be had. */
  restorePinEngine = async (
    pin: EnginePin
  ): Promise<NonCrossoverEngine | null> => {
    const result = await ensureBuiltInEngineForInstall(this, pin)
    return 'status' in result ? null : result
  }

  /** Sync, so it reads the metadata mirror (the TS copy of Rust's `route::is_native`). */
  isNative(): boolean {
    return isNativeFromMirror(this.deps, this.appId)
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
  }

  /**
   * One press of Play, in Rust (`steamlaunch_play`, D-04): the launch's own boolean, or the flight Rust adopted for the
   * TS bridge branch, which runs the handed route and ends that flight (`launchBridgeRouteInFlight`, D-16).
   */
  async launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    if ((await prepareBridgeLaunch(this)) === 'stop') return false
    const answer = await steamlaunchPlay(this.deps, this.appId)
    return typeof answer === 'boolean'
      ? answer
      : launchBridgeRouteInFlight(this, answer)
  }

  /** Whether this game may launch without Steam: Rust's verdict, or the TS bridge arm over the input Rust handed it. */
  async getDirectLaunchVerdict() {
    const answer = await steamlaunchDirectLaunchVerdict(this.deps, this.appId)
    return answer.kind === 'answered'
      ? answer.verdict
      : bridgeDirectLaunchVerdict(this, answer.input)
  }

  /**
   * The refused-restart notice's one-shot "Launch without Steam" (Phase 81 D-05), in Rust: the launch's boolean, or the
   * flight Rust adopted for the bridge arm (`launchBridgeRouteInFlight`, which ends it).
   */
  async launchWithoutSteam(): Promise<boolean> {
    const answer = await steamlaunchLaunchWithoutSteamOnce(
      this.deps,
      this.appId
    )
    return typeof answer === 'boolean'
      ? answer
      : launchBridgeRouteInFlight(this, answer)
  }

  moveInstall(newInstallPath: string): Promise<InstallResult> {
    return moveInstall(this, newInstallPath)
  }

  /** Verify (quick 261120-p2j): the bridge depot verify, or Steam's own validate. */
  repair(): Promise<ExecResult> {
    return repair(this)
  }

  syncSaves(
    arg: string,
    path: string,
    gogSaves?: GOGCloudSavesLocation[]
  ): Promise<string> {
    return syncSaves(this, arg, path, gogSaves)
  }

  /**
   * The uninstall route in Rust over the removal facts only the TS holds (`steamlaunch_uninstall`, 90.2-18/19): the
   * uninstall Rust ran or refused (a native one, a title in the GameLibSteam bottle, and the guided-setup request of an
   * unprovisioned bottle since 96.3-11), or the bridge removal the TS half runs.
   */
  async uninstall(_args: RemoveArgs): Promise<ExecResult> {
    const answer = await steamlaunchUninstall(
      this.deps,
      this.appId,
      gatherRemovalFacts(this.deps, this.appId)
    )
    return 'result' in answer ? answer.result : driveBridgeUninstall(this)
  }

  /**
   * The update route in Rust (`steamlaunch_update`): the update Rust ran or refused, or the bridge update. The per-boot
   * auto-update marker stays TS: a user update re-arms auto-update for this game (CR-02).
   */
  async update(
    overwrites?: Parameters<Game['update']>[0]
  ): Promise<InstallResult> {
    const unattended = overwrites?.unattended === true
    if (!unattended) clearAutoUpdateAttempt(this.deps, this.appId)
    const answer = await steamlaunchUpdate(
      this.deps,
      this.appId,
      unattended,
      overwrites?.steamOptInDlc
    )
    return 'result' in answer ? answer.result : driveBridgeUpdate(this, answer)
  }

  /**
   * Marks the game not installed and keeps its library entry (GAP-18-06-FORCEUNINSTALL-ORPHAN): the owner's
   * `install_clear` op drops the install fields, persists and pushes; this resolves once the reply is in the mirror.
   */
  async forceUninstall(): Promise<void> {
    await steamlibInstallClear(this.deps, this.appId)
    logInfo(
      `SteamGame: force-uninstalled appId ${this.appId} — kept in-memory library entry marked not-installed`,
      LogPrefix.Steam
    )
  }

  /**
   * Stop, in the TS order (90.2-11): Rust's before-bridge phase (an install abort, the delegated-install cancel, a
   * direct-launch kill), then the bridge's own stop, then Rust's after-bridge phase (the Steam-launched stop, the watch
   * and its done frame). Each step that stopped something ends the cascade.
   */
  async stop(_stopWine?: boolean): Promise<void> {
    const before = await steamlaunchStop(this.deps, this.appId, 'before-bridge')
    if (!('stopped' in before) || before.stopped !== null) return
    if (await stopBridgeSession(this)) return
    await steamlaunchStop(this.deps, this.appId, 'after-bridge')
  }

  isGameAvailable(): Promise<boolean> {
    return isSteamGameAvailable(this.deps, this.appId)
  }
}
