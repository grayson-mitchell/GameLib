/**
 * The Amazon `Game` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.nile.getGame` answers once 92.3-12 constructs it. A thin
 * router with no state and no orchestration, copying `gogRouterGame.ts`. Every member is one Rust shim call (`nilerust/libraryShims.ts`,
 * `nilerust/flows.ts`), one read of the Rust-fed library mirror (`deps.nileRuntime.mirror`), one cross-store util or a fixed no-op; what
 * stays here after a Rust call is what acts on TS-owned state (the desktop shortcuts, the Steam non-Steam entry) and the abort
 * registry entry the install stall watchdog asks about.
 *
 * The move census is the shell's since 92.3-13: it builds `knownInstalls` from all five stores and puts it into the
 * `nile_move_install` arguments, so this router sends only `protectedRootsFor`. A census the shell could not read is `null`, which
 * Rust refuses the move on (delta `nile-move-refuses-without-a-census`).
 *
 * `nileShimSchedule.test.ts` schedules it `deletedBy: 98` with `NileRouterLibrary` (the cross-runner channels that reach it keep a Steam
 * TypeScript leg until 98, H2); `nileRouter.test.ts` holds it to the thin shape and to the TypeScript manager's recorded answers. Exit
 * contract: no timers, no handles, no work at import, no module-level state.
 */
import { existsSync } from 'graceful-fs'
import { z } from 'zod'
import type {
  ExecResult,
  ExtraInfo,
  GameSettings,
  InstallArgs,
  LaunchOption
} from 'common/types'
import type { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import type { NileGameInfo } from 'common/types/nile'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeNonSteamGame,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import { isWindows } from 'backend/constants/environment'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { nileInstall, nileUpdate } from 'backend/nilerust/flows'
import {
  nileForceUninstall,
  nileImport,
  nileMoveInstall,
  nileRepair,
  nileStop,
  nileStopGame,
  nileUninstall
} from 'backend/nilerust/libraryShims'

/** What the Rust install, update and move answer (`{ status, error? }`). */
const statusAnswer = z.object({
  status: z.enum(['done', 'error', 'abort']),
  error: z.string().optional()
})

/** What a Rust run answers (`ExecResult`): the import, the repair and the uninstall. */
const execAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  error: z.string().optional(),
  abort: z.boolean().optional()
})

type MoveCensus = Parameters<typeof nileMoveInstall>[1][2]

export class NileRouterGame implements Game {
  readonly appName: string
  readonly deps: ManagerDeps

  constructor(appName: string, deps: ManagerDeps) {
    this.appName = appName
    this.deps = deps
  }

  async getSettings(): Promise<GameSettings> {
    const gameConfig = this.deps.gameConfigs.get(this.appName)
    return gameConfig.config || (await gameConfig.getSettings())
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

  /** The game page's description and release date, read off the mirror entry as the TS read them off the library's. */
  async getExtraInfo(): Promise<ExtraInfo> {
    const info = this.getGameInfo()
    return Promise.resolve({
      reqs: [],
      about: info.description
        ? {
            description: info.description,
            shortDescription: info.description
          }
        : undefined,
      releaseDate: info.extra?.releaseDate
    })
  }

  /**
   * `nile import` in Rust. After an answer with no error (and no abort): the desktop shortcuts are added, started and not awaited (the
   * TS order, 92.2-20), and a shortcut failure is logged and never fails an import that worked. Rust writes the install state and
   * logs a failed import itself.
   */
  async importGame(folderPath: string): Promise<ExecResult> {
    const answer = execAnswer.parse(
      await nileImport(this.deps, [this.appName, folderPath])
    )
    if (answer.abort || answer.error) return answer
    void this.addShortcuts().catch((error: unknown) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Nile
      )
    )
    return answer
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
   * Holds the app name's controller in the abort registry for as long as a Rust install, update or repair runs: the stall watchdog and
   * the queue's terminal-error branch ask the registry `has(appName)` before they abort, and a Rust run registers nothing there.
   */
  private async withAbortRegistered<T>(run: () => Promise<T>): Promise<T> {
    this.deps.aborts.create(this.appName)
    try {
      return await run()
    } finally {
      this.deps.aborts.delete(this.appName)
    }
  }

  /** The `{ status, error? }` answer as an `InstallResult`: `done` also starts the desktop shortcuts, not awaited (92.2-18). */
  private afterRun(answer: z.infer<typeof statusAnswer>): InstallResult {
    if (answer.status === 'abort') return { status: 'abort' }
    if (answer.status === 'error') {
      return answer.error === undefined
        ? { status: 'error' }
        : { status: 'error', error: answer.error }
    }
    void this.addShortcuts().catch((error: unknown) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Nile
      )
    )
    return { status: 'done' }
  }

  /**
   * The install in Rust (`nile_install`, D-12), inside the abort registry so the stall watchdog can abort it. Rust runs the Windows
   * setup and writes the install state (a withdrawn install answers `error`); after a `done` the desktop shortcuts are added. A
   * rejected call rejects the install (D-13).
   */
  async install({
    path,
    platformToInstall
  }: InstallArgs): Promise<InstallResult> {
    const { maxWorkers } = this.deps.config.getSettings()
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        nileInstall(this.deps, [
          {
            appName: this.appName,
            path,
            // The strict decode takes no other field; an unset one is left out, not sent as `undefined`.
            ...(platformToInstall !== undefined && {
              platformToInstall: String(platformToInstall)
            }),
            ...(maxWorkers ? { maxWorkers } : {})
          }
        ])
      )
    )
    return this.afterRun(answer)
  }

  /** The update in Rust (`nile_update`, D-12), inside the abort registry; after a `done` the desktop shortcuts are added. */
  async update(): Promise<InstallResult> {
    const { maxWorkers } = this.deps.config.getSettings()
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        nileUpdate(this.deps, [this.appName, maxWorkers || null])
      )
    )
    return this.afterRun(answer)
  }

  /** The TS answered `isWindows` whatever the title (nile runs Windows games; elsewhere they run under wine). */
  isNative(): boolean {
    return isWindows
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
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

  /**
   * What Rust's guard reads of the move from here: the protected roots, built when the call starts. The census (every other store's
   * install) is the shell's, put into this object before the crate reads it (92.3-13).
   */
  private census(): MoveCensus {
    return { protectedRoots: protectedRootsFor(this.deps) }
  }

  /**
   * The move in Rust (`nile_move_install`) under the census, with no runner host; Rust moves the files, records the new path and
   * sends the progress. A move whose install-path record cannot be written is not undone: `nile_change_install_path` has no failure
   * answer, as in the TS (coordinator 2026-12-16).
   */
  async moveInstall(newInstallPath: string): Promise<InstallResult> {
    const answer = statusAnswer.parse(
      await nileMoveInstall(this.deps, [
        this.appName,
        newInstallPath,
        this.census()
      ])
    )
    return answer.status === 'error'
      ? { status: 'error', error: answer.error }
      : { status: 'done' }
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
   * The uninstall in Rust (`nile_uninstall`: nile's removal, the install state, the renderer refresh), then the TS post-steps that act
   * on TS-owned state: the desktop shortcuts and the Steam non-Steam entry, only when the run neither failed nor aborted. The
   * shortcut inputs (the entry's `installPath` and the rest) are read BEFORE the call: after it the library holds no install path
   * (92.2-20). Rust has already removed the game when they run, so a post-step that rejects is logged and never turned into a
   * failed uninstall, and one step's rejection never skips the other (92.3 WR-08).
   */
  async uninstall(_args?: RemoveArgs): Promise<ExecResult> {
    const before = structuredClone(this.getGameInfo())
    // The same game, answering the entry as it was before Rust removed the install.
    const asBefore: Game = Object.assign(Object.create(this) as Game, {
      getGameInfo: () => before
    })
    const answer = execAnswer.parse(
      await nileUninstall(this.deps, [this.appName])
    )
    if (answer.error || answer.abort) return answer
    for (const step of [removeShortcutsUtil, removeNonSteamGame]) {
      try {
        await step(this.deps, asBefore)
      } catch (error) {
        logWarning(
          ['Could not clean up the shortcuts of', this.appName, error],
          LogPrefix.Nile
        )
      }
    }
    return answer
  }

  /** Takes the entry out of nile's `installed.json` in Rust and deletes no file. */
  async forceUninstall(): Promise<void> {
    try {
      await nileForceUninstall(this.deps, [this.appName])
    } catch (error) {
      logError(
        [`Could not force-uninstall ${this.appName}:`, error],
        LogPrefix.Nile
      )
    }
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
