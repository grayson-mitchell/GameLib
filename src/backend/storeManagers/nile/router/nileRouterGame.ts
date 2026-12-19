/**
 * The Amazon `Game` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.nile.getGame` answers once 92.3-12 constructs it. A thin
 * router with no state and no orchestration, copying `gogRouterGame.ts`. Every member is one Rust shim call (`nilerust/libraryShims.ts`),
 * one read of the Rust-fed library mirror (`deps.nileRuntime.mirror`), one cross-store util or a fixed no-op; what stays here after a
 * Rust call is what acts on TS-owned state: the abort registry entry of a repair. It has no `install` or `update`: the Rust
 * download queue runs both, with their post-install steps (93-15, 93-21), no `uninstall` (98.2-11), no import or shortcut
 * add (98.2-13) and no move (98.2-20): Rust runs them.
 *
 * `nileShimSchedule.test.ts` schedules it `deletedBy: 98` with `NileRouterLibrary` (the cross-runner channels that reach it keep a Steam
 * TypeScript leg until 98, H2); `nileRouter.test.ts` holds it to the thin shape and to the TypeScript manager's recorded answers. Exit
 * contract: no timers, no handles, no work at import, no module-level state.
 */
import { existsSync } from 'graceful-fs'
import { z } from 'zod'
import type { ExecResult, GameSettings, LaunchOption } from 'common/types'
import type { Game } from 'common/types/game_manager'
import type { NileGameInfo } from 'common/types/nile'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import { isWindows } from 'backend/constants/environment'
import {
  nileRepair,
  nileStop,
  nileStopGame
} from 'backend/nilerust/libraryShims'

/** What a Rust run answers (`ExecResult`): the repair. */
const execAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  error: z.string().optional(),
  abort: z.boolean().optional()
})

export class NileRouterGame implements Game {
  readonly appName: string
  readonly deps: ManagerDeps

  constructor(appName: string, deps: ManagerDeps) {
    this.appName = appName
    this.deps = deps
  }

  async getSettings(): Promise<GameSettings> {
    const gameConfig = this.deps.gameConfigs.get(this.appName)
    return await gameConfig.getSettings()
  }

  /**
   * The library mirror's entry, or the TS miss sentinel for a title the mirror does not hold. A miss logs the two lines the TS library
   * manager logged (`Loading ... from metadata files`, then the not-found error) and the one line the TS game logged after them.
   */
  getGameInfo(): NileGameInfo {
    const info = this.deps.nileRuntime.mirror.game(this.appName)
    if (info) return info
    logInfo(['Loading', this.appName, 'from metadata files'], LogPrefix.Nile)
    logError(
      ['Could not find game with id', this.appName, `in user's library`],
      LogPrefix.Nile
    )
    logError(
      [
        'Could not get game info for',
        `${this.appName},`,
        'returning empty object. Something is probably gonna go wrong soon'
      ],
      LogPrefix.Nile
    )
    return {
      app_name: '',
      runner: 'nile',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    }
  }

  onInstallOrUpdateOutput(
    _action: 'installing' | 'updating',
    _data: string,
    _totalDownloadSize: number
  ): void {
    logWarning(
      `NileRouterGame.onInstallOrUpdateOutput is Rust's (appName: ${this.appName})`,
      LogPrefix.Nile
    )
  }

  /**
   * Holds the app name's controller in the abort registry for as long as a Rust repair runs: a Rust run registers nothing there.
   */
  private async withAbortRegistered<T>(run: () => Promise<T>): Promise<T> {
    this.deps.aborts.create(this.appName)
    try {
      return await run()
    } finally {
      this.deps.aborts.delete(this.appName)
    }
  }

  /** The TS answered `isWindows` whatever the title (nile runs Windows games; elsewhere they run under wine). */
  isNative(): boolean {
    return isWindows
  }

  /** Amazon's launch is Rust's Play funnel (`NileHooks`, 92.3-10); nothing in TS asks an Amazon game to launch. */
  launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    logWarning(
      `NileRouterGame.launch is Rust's Play funnel, not this router's (appName: ${this.appName})`,
      LogPrefix.Nile
    )
    return Promise.resolve(false)
  }

  /** `nile verify` in Rust, inside the abort registry; Rust logs a failed run. */
  async repair(): Promise<ExecResult> {
    return execAnswer.parse(
      await this.withAbortRegistered(() =>
        nileRepair(this.deps, [this.appName])
      )
    )
  }

  /** Amazon Games has no cloud saves. */
  syncSaves(): Promise<string> {
    return Promise.resolve('')
  }

  /**
   * Ends what runs under the app name in Rust: first any install, update or repair (`nile_stop`, the queue's cancel), then the tracked
   * game run and, with `stopWine`, its wine server (`nile_stop_game`). Best effort, as the TS was: a rejected call is logged and the
   * next step still runs.
   */
  async stop(stopWine = true): Promise<void> {
    for (const run of [
      () => nileStop(this.deps, [this.appName]),
      () => nileStopGame(this.deps, [this.appName, stopWine])
    ]) {
      try {
        await run()
      } catch (error) {
        logWarning(
          ['Ending the tracked run failed; stopping goes on:', error],
          LogPrefix.Nile
        )
      }
    }
  }

  isGameAvailable(): Promise<boolean> {
    const info = this.getGameInfo()
    return Promise.resolve(
      Boolean(
        info.is_installed &&
        info.install.install_path &&
        existsSync(info.install.install_path)
      )
    )
  }
}
