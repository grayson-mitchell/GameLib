/**
 * The Epic `Game` (Phase 91.2, 91.2-11, D-42 wave G): what `libraryManagers.legendary.getGame` answers. A thin router with no
 * state and no orchestration, copying `steamRouter.ts`. Every member is one Rust shim call (`legendaryrust/libraryShims.ts`,
 * `legendaryrust/flows.ts`), one read of the Rust-fed library mirror (`deps.legendaryRuntime.mirror`), one cross-store util or a
 * fixed no-op; what stays here after a Rust call is what acts on TS-owned state (the desktop shortcuts, the Steam non-Steam entry,
 * the macOS arch check).
 *
 * `legendaryShimSchedule.test.ts` schedules it `deletedBy: 98`, with `LegendaryRouterLibrary`; `legendaryRouter.test.ts` holds it
 * to the thin shape. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import { existsSync } from 'graceful-fs'
import { z } from 'zod'
import type {
  ExecResult,
  ExtraInfo,
  GameSettings,
  InstallArgs,
  InstallPlatform,
  LaunchOption
} from 'common/types'
import type { LegendaryGameInfo } from 'common/types/legendary'
import type { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type {
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_SYNC_SAVES
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeNonSteamGame,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import { checkInstalledMacArch } from 'backend/macArch/recovery'
import { isMac, isWindows } from 'backend/constants/environment'
import { shutdownWine } from 'backend/utils'
import { collectKnownInstalls } from 'backend/safety/knownInstalls'
import { engineKeyFor } from 'backend/enginewine/twin'
import { launchSettingsFor } from 'backend/launchEngineStep'
import { trackedKill } from 'backend/launchrust/runner'
import { bestEffortTrackedKill } from 'backend/storeManagers/storeManagerCommon/bestEffortKill'
import { legendaryInstall, legendaryUpdate } from 'backend/legendaryrust/flows'
import {
  legendaryApplyMacArch,
  legendaryExtraInfo,
  legendaryForceUninstall,
  legendaryImport,
  legendaryMoveInstall,
  legendaryRefreshInstalled,
  legendaryRepair,
  legendarySyncSaves,
  legendaryUninstall
} from 'backend/legendaryrust/libraryShims'

/** What the Rust install, update and move answer (`{ status, error? }`, `gamelib-legendary`'s `Status`). */
const statusAnswer = z.object({
  status: z.enum(['done', 'error', 'abort']),
  error: z.string().optional()
})

/** What a Rust run answers (`gamelib-legendary`'s `ExecResult`): the uninstall, repair and import. */
const execAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  error: z.string().optional(),
  abort: z.boolean().optional()
})

/** The game page's extra info: the shape is Rust's, only the array every reader indexes is checked here. */
const extraInfoAnswer = z.looseObject({ reqs: z.array(z.unknown()) })

type ImportRequest = RustInvokeArgsOf<typeof RUST_LEGENDARY_IMPORT>[0]
type SyncSavesRequest = RustInvokeArgsOf<typeof RUST_LEGENDARY_SYNC_SAVES>[0]

export class LegendaryRouterGame implements Game {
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

  /** The library mirror's entry, or the TS miss sentinel (and its one error line) for a title the mirror does not hold. */
  getGameInfo(): LegendaryGameInfo {
    const info = this.deps.legendaryRuntime.mirror.getGame(this.appName)
    if (info) return info
    logError(
      [
        'Could not get game info for',
        `${this.appName},`,
        'returning empty object. Something is probably gonna go wrong soon'
      ],
      LogPrefix.Legendary
    )
    return {
      app_name: '',
      runner: 'legendary',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    }
  }

  /** The game page's description, requirements and store link, fetched in Rust. */
  async getExtraInfo(): Promise<ExtraInfo> {
    const answer = extraInfoAnswer.parse(
      await legendaryExtraInfo(this.deps, { appName: this.appName })
    )
    return answer as ExtraInfo
  }

  /**
   * `legendary import` in Rust; the desktop shortcuts are added only when the import answered no error (the TS added them for a
   * failed import too).
   */
  async importGame(
    folderPath: string,
    platform: InstallPlatform
  ): Promise<ExecResult> {
    logInfo(`Importing ${this.appName}.`, LogPrefix.Legendary)
    const answer = execAnswer.parse(
      await legendaryImport(this.deps, {
        appName: this.appName,
        folderPath,
        // The transport's zod tuple refuses any platform but these three before a frame is written.
        platform: platform as ImportRequest['platform']
      })
    )
    if (answer.error) {
      logError(
        ['Failed to import', `${this.appName}:`, answer.error],
        LogPrefix.Legendary
      )
    } else {
      void this.addShortcuts().catch((error: unknown) =>
        logWarning(
          ['Could not add shortcuts for', this.appName, error],
          LogPrefix.Legendary
        )
      )
    }
    return answer
  }

  onInstallOrUpdateOutput(
    _action: 'installing' | 'updating',
    _data: string,
    _totalDownloadSize: number
  ): void {
    logWarning(
      `LegendaryRouterGame.onInstallOrUpdateOutput is Rust's (appName: ${this.appName})`,
      LogPrefix.Legendary
    )
  }

  /**
   * Holds the app name's controller in the abort registry for as long as a Rust install or update runs: the stall watchdog and the
   * queue's terminal-error branch ask the registry `has(appName)` before they abort, and a Rust run registers nothing there.
   */
  private async withAbortRegistered<T>(run: () => Promise<T>): Promise<T> {
    this.deps.aborts.create(this.appName)
    try {
      return await run()
    } finally {
      this.deps.aborts.delete(this.appName)
    }
  }

  /**
   * The install in Rust (`legendary_install`, D-12). After a `done`, what acts on TS-owned state: the desktop shortcuts and, on
   * macOS for a Mac install, the installed list refresh and the arch check. A rejected call rejects the install (D-13).
   */
  async install({
    path,
    sdlList,
    platformToInstall
  }: InstallArgs): Promise<InstallResult> {
    const gameInfo = this.getGameInfo()
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        legendaryInstall(this.deps, {
          appName: this.appName,
          path,
          sdlList,
          platformToInstall
        })
      )
    )
    if (answer.status === 'abort') return { status: 'abort' }
    if (answer.status === 'error') {
      return answer.error === undefined
        ? { status: 'error' }
        : { status: 'error', error: answer.error }
    }
    // A third-party launcher title (EA App, Ubisoft Connect) is recorded by Rust and has no shortcut or arch check.
    if (gameInfo.thirdPartyManagedApp) return { status: 'done' }
    void this.addShortcuts().catch((error: unknown) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Legendary
      )
    )
    if (isMac && platformToInstall === 'Mac') {
      // Fire-and-forget: never delays the done status (quick 261029-t39).
      void this.checkMacArch(gameInfo).catch((error: unknown) =>
        logWarning(
          ['Could not check the arch of', this.appName, error],
          LogPrefix.Legendary
        )
      )
    }
    return { status: 'done' }
  }

  /** The macOS arch check of a fresh native install: the installed list is re-read in Rust, then the mirror's install is checked. */
  private async checkMacArch(gameInfo: LegendaryGameInfo): Promise<void> {
    await legendaryRefreshInstalled(this.deps)
    const installed = this.getGameInfo().install
    const installPath = installed.install_path
    if (!installPath) return
    await checkInstalledMacArch({
      deps: this.deps,
      runner: 'legendary',
      appName: this.appName,
      installPath,
      executable: installed.executable,
      title: gameInfo.title,
      apply: (appName, verdict) => {
        void legendaryApplyMacArch(this.deps, { appName, verdict }).catch(
          (error: unknown) =>
            logWarning(
              ['Could not apply the arch verdict for', appName, error],
              LogPrefix.Legendary
            )
        )
      },
      prompt: true
    })
  }

  /** The update in Rust (`legendary_update`, D-12); a rejected call rejects the update (D-13). */
  async update(): Promise<InstallResult> {
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        legendaryUpdate(this.deps, { appName: this.appName })
      )
    )
    return { status: answer.status === 'error' ? 'error' : 'done' }
  }

  isNative(): boolean {
    if (isWindows) return true
    return isMac && this.getGameInfo().install?.platform === 'Mac'
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
  }

  /**
   * Epic's launch is Rust's Play funnel (Phase 88); nothing in TS asks the Epic game to launch, so this answers false and says so.
   */
  launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    logWarning(
      `LegendaryRouterGame.launch is Rust's Play funnel, not this router's (appName: ${this.appName})`,
      LogPrefix.Legendary
    )
    return Promise.resolve(false)
  }

  /** The move in Rust (`legendary_move_install`); Rust records the new path. */
  async moveInstall(newInstallPath: string): Promise<InstallResult> {
    const answer = statusAnswer.parse(
      await legendaryMoveInstall(this.deps, {
        appName: this.appName,
        newInstallPath,
        // Every other store's installs (null when a manager could not list): the old folder's delete must not take one.
        knownInstalls: collectKnownInstalls(this.deps, {
          runner: 'legendary',
          appName: this.appName
        })
      })
    )
    return answer.status === 'error'
      ? { status: 'error', error: answer.error }
      : { status: 'done' }
  }

  async repair(): Promise<ExecResult> {
    const answer = execAnswer.parse(
      await legendaryRepair(this.deps, { appName: this.appName })
    )
    if (answer.error) {
      logError(
        ['Failed to repair', `${this.appName}:`, answer.error],
        LogPrefix.Legendary
      )
    }
    return answer
  }

  async syncSaves(arg: string, path: string): Promise<string> {
    const answer = await legendarySyncSaves(this.deps, {
      appName: this.appName,
      // The transport's zod tuple refuses any other option before a frame is written.
      arg: arg as SyncSavesRequest['arg'],
      path
    })
    return z.string().parse(answer)
  }

  /**
   * The uninstall in Rust (`legendary_uninstall`: the run, the not-installed mark and the renderer refresh), then the TS post-steps
   * that act on TS-owned state: the desktop shortcuts and the Steam non-Steam entry. They run for a title the mirror never held too.
   */
  async uninstall(_args: RemoveArgs): Promise<ExecResult> {
    const answer = execAnswer.parse(
      await legendaryUninstall(this.deps, { appName: this.appName })
    )
    if (answer.error) {
      logError(
        ['Failed to uninstall', `${this.appName}:`, answer.error],
        LogPrefix.Legendary
      )
    } else if (!answer.abort) {
      await removeShortcutsUtil(this.deps, this)
      await removeNonSteamGame(this.deps, this)
    }
    return answer
  }

  /** `legendary uninstall --keep-files` in Rust: marks the title not installed and leaves its files. */
  async forceUninstall(): Promise<void> {
    try {
      await legendaryForceUninstall(this.deps, { appName: this.appName })
    } catch (error) {
      logError(
        [`Could not force-uninstall ${this.appName}:`, error],
        LogPrefix.Legendary
      )
    }
  }

  /** End the tracked legendary run for this app through the Rust registry, then the Wine session of a non-native title. */
  async stop(stopWine = true): Promise<void> {
    await bestEffortTrackedKill(
      trackedKill(
        { requestRustInvoke: this.deps.requestRustInvoke },
        { runner: 'legendary', key: this.appName }
      ),
      LogPrefix.Legendary
    )
    if (stopWine && !this.isNative()) {
      const gameSettings = await launchSettingsFor(
        this.deps,
        engineKeyFor(this.getGameInfo().runner, this.appName),
        await this.getSettings()
      )
      await shutdownWine(this.deps, gameSettings)
    }
  }

  isGameAvailable(): Promise<boolean> {
    const info = this.deps.legendaryRuntime.mirror.getGame(this.appName)
    return Promise.resolve(
      Boolean(
        info?.is_installed &&
        info.install.install_path &&
        existsSync(info.install.install_path)
      )
    )
  }
}
