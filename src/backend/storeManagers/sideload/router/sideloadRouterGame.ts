/**
 * The sideload `Game` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.sideload.getGame` answers once 92.3-12 constructs it. A
 * thin router with no state and no orchestration, in the GOG router's shape. The library entry is read through the read-only
 * `sideloadedStore` view (Decision F); `stop` is one Rust shim call (`sideloadrust/libraryShims.ts`) and uninstall is Rust's
 * (98.2-11); the members a sideloaded game never had (repair, move, import, saves) keep the fixed answer and the warning the
 * TypeScript manager gave; launch is Rust's Play funnel (`SideloadHooks`, 92.3-10).
 *
 * `sideloadShimSchedule.test.ts` schedules it `deletedBy: 98` with `SideloadRouterLibrary` and the view; `sideloadRouter.test.ts`
 * holds it to the thin shape and to what the TypeScript manager answered. Exit contract: no timers, no handles, no work at import, no
 * module-level state.
 */
import { existsSync } from 'graceful-fs'
import type {
  ExecResult,
  GameInfo,
  GameSettings,
  LaunchOption
} from 'common/types'
import type { Game, InstallResult } from 'common/types/game_manager'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logWarning, LogPrefix } from 'backend/logger'
import { addShortcuts as addShortcutsUtil } from 'backend/humbleshortcuts/shortcuts'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import { sideloadStop } from 'backend/sideloadrust/libraryShims'
import { sideloadedStoreView } from './sideloadedStoreView'

export class SideloadRouterGame implements Game {
  readonly appName: string
  readonly deps: ManagerDeps

  constructor(appName: string, deps: ManagerDeps) {
    this.appName = appName
    this.deps = deps
  }

  /** The `sideloadedStore` entry, or `{}` for an app it does not hold (the TS answered the same, silently). */
  getGameInfo(): GameInfo {
    return sideloadedStoreView(this.deps).game(this.appName) ?? ({} as GameInfo)
  }

  async getSettings(): Promise<GameSettings> {
    const gameConfig = this.deps.gameConfigs.get(this.appName)
    return await gameConfig.getSettings()
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  /** A browser game is available, one with an executable is when the file is there, and one with neither is not (the TS never answered). */
  isGameAvailable(): Promise<boolean> {
    const { install } = this.getGameInfo()
    if (install?.platform === 'Browser') return Promise.resolve(true)
    return Promise.resolve(
      Boolean(install?.executable && existsSync(install.executable))
    )
  }

  /** A sideloaded game's launch is Rust's Play funnel (`SideloadHooks`, 92.3-10); nothing in TS asks one to launch. */
  launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    logWarning(
      `SideloadRouterGame.launch is Rust's Play funnel, not this router's (appName: ${this.appName})`,
      LogPrefix.Sideload
    )
    return Promise.resolve(false)
  }

  /**
   * Ends the game's tracked run in Rust and, for a game under wine, its wine run and wineserver (`sideload_stop`). Best effort, as the
   * TS was: a rejected call is logged and `stop` still resolves.
   */
  async stop(_stopWine?: boolean): Promise<void> {
    try {
      await sideloadStop(this.deps, this.appName)
    } catch (error) {
      logWarning(
        ['Ending the tracked run failed; stopping goes on:', error],
        LogPrefix.Sideload
      )
    }
  }

  /** Native when the host runs the game as it is: a browser game anywhere, anything on Windows, a Mac build on macOS, a Linux build on Linux. */
  isNative(): boolean {
    const platform = this.getGameInfo().install?.platform
    if (!platform) return false
    if (platform === 'Browser') return true
    if (isWindows) return true
    if (isMac && platform === 'Mac') return true
    return isLinux && platform.toLowerCase() === 'linux'
  }

  onInstallOrUpdateOutput(): void {
    logWarning(
      `onInstallOrUpdateOutput not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
  }

  moveInstall(): Promise<InstallResult> {
    logWarning(
      `moveInstall not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve({ status: 'error' })
  }

  repair(): Promise<ExecResult> {
    logWarning(
      `repair not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve({ stderr: '', stdout: '' })
  }

  syncSaves(): Promise<string> {
    logWarning(
      `syncSaves not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve('')
  }

  importGame(): Promise<ExecResult> {
    return Promise.resolve({ stderr: '', stdout: '' })
  }
}
