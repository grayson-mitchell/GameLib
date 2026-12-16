/**
 * The sideload `Game` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.sideload.getGame` answers once 92.3-12 constructs it. A
 * thin router with no state and no orchestration, in the GOG router's shape. The library entry is read through the read-only
 * `sideloadedStore` view (Decision F); `stop` and `uninstall` are one Rust shim call each (`sideloadrust/libraryShims.ts`); the
 * members a sideloaded game never had (install, update, repair, move, import, saves, force uninstall) keep the fixed answer and the
 * warning the TypeScript manager gave; launch is Rust's Play funnel (`SideloadHooks`, 92.3-10).
 *
 * The removal census is the shell's since 92.3-13: it builds `knownInstalls` and `knownTitles` from all five stores and puts them
 * into the `sideload_uninstall` request, so this router sends only `protectedRootsFor`. A census the shell could not read is `null`,
 * which Rust refuses the removal on. The shortcut and Steam removals are Rust's too (the crate runs them before it drops the entry),
 * so a refused or failed uninstall answers with its notice already sent and a done one has nothing left for TypeScript to do.
 *
 * `sideloadShimSchedule.test.ts` schedules it `deletedBy: 98` with `SideloadRouterLibrary` and the view; `sideloadRouter.test.ts`
 * holds it to the thin shape and to what the TypeScript manager answered. Exit contract: no timers, no handles, no work at import, no
 * module-level state.
 */
import { existsSync } from 'graceful-fs'
import { z } from 'zod'
import type {
  ExecResult,
  ExtraInfo,
  GameInfo,
  GameSettings,
  LaunchOption
} from 'common/types'
import type { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RUST_SIDELOAD_UNINSTALL } from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logWarning, LogPrefix } from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import {
  sideloadStop,
  sideloadUninstall
} from 'backend/sideloadrust/libraryShims'
import { sideloadedStoreView } from './sideloadedStoreView'

/** What `sideload_uninstall` answers: the run's text, and `refused` or `failed` for a removal whose notice Rust has already sent. */
const uninstallAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  refused: z.boolean().optional(),
  failed: z.boolean().optional()
})

type UninstallRequest = RustInvokeArgsOf<typeof RUST_SIDELOAD_UNINSTALL>[0]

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
    return gameConfig.config || (await gameConfig.getSettings())
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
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

  /**
   * What Rust's guard reads of the removal from here: the game, whether its files go and the protected roots. The census (every
   * other store's install and each key's title) is the shell's, put into this request before the crate reads it (92.3-13).
   */
  private removal(deleteFiles: boolean | undefined): UninstallRequest {
    return {
      appName: this.appName,
      ...(deleteFiles !== undefined && { deleteFiles }),
      protectedRoots: protectedRootsFor(this.deps)
    }
  }

  /**
   * The uninstall in Rust (`sideload_uninstall`: the guarded folder removal, the shortcuts and Steam entry while the library entry is
   * still there, the library entry, the notice, the status updates). A `refused` or `failed` answer sends no notice here: Rust has
   * already sent it.
   */
  async uninstall({ deleteFiles }: RemoveArgs): Promise<ExecResult> {
    return uninstallAnswer.parse(
      await sideloadUninstall(this.deps, [this.removal(deleteFiles)])
    )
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

  getExtraInfo(): Promise<ExtraInfo> {
    logWarning(
      `getExtraInfo not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve({
      about: {
        description: '',
        shortDescription: ''
      },
      reqs: [],
      storeUrl: ''
    })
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

  forceUninstall(): Promise<void> {
    logWarning(
      `forceUninstall not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve()
  }

  install(): Promise<InstallResult> {
    logWarning(
      `install not implemented on Sideload Game Manager. called for ID = ${this.appName}`
    )
    return Promise.resolve({ status: 'error' })
  }

  importGame(): Promise<ExecResult> {
    return Promise.resolve({ stderr: '', stdout: '' })
  }

  update(): Promise<InstallResult> {
    return Promise.resolve({ status: 'error' })
  }
}
