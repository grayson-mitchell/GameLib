/**
 * The sideload `Game` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.sideload.getGame` answers once 92.3-12 constructs it. A
 * thin router with no state and no orchestration, in the GOG router's shape. The library entry is read through the read-only
 * `sideloadedStore` view (Decision F); `stop` and `uninstall` are one Rust shim call each (`sideloadrust/libraryShims.ts`); the
 * members a sideloaded game never had (install, update, repair, move, import, saves, force uninstall) keep the fixed answer and the
 * warning the TypeScript manager gave; launch is Rust's Play funnel (`SideloadHooks`, 92.3-10).
 *
 * The removal census (`collectKnownInstalls`, `protectedRootsFor`, `titleForKnownKey` per key) is built here and handed to
 * `sideload_uninstall` unchanged until 92.3-13 moves it to the shell: a census that could not be read goes as `null`, which Rust
 * refuses the removal on. A refused or failed uninstall answers with its notice already sent, so no second one goes.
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
  removeNonSteamGame,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import {
  collectKnownInstalls,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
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
   * The removal census Rust's guard reads: every other store's install, the protected roots and each census key's title. Built when
   * the call starts. `knownInstalls: null` is a census that could not be read, which Rust refuses the removal on.
   */
  private removal(deleteFiles: boolean | undefined): UninstallRequest {
    const knownInstalls = collectKnownInstalls(this.deps, {
      runner: 'sideload',
      appName: this.appName
    })
    const protectedRoots = protectedRootsFor(this.deps)
    const request = {
      appName: this.appName,
      ...(deleteFiles !== undefined && { deleteFiles }),
      knownInstalls,
      protectedRoots
    }
    if (knownInstalls === null) return request
    const knownTitles: Record<string, string> = {}
    for (const { key } of knownInstalls) {
      const title = titleForKnownKey(this.deps, key)
      if (title) knownTitles[key] = title
    }
    return { ...request, knownTitles }
  }

  /**
   * The uninstall in Rust (`sideload_uninstall`: the guarded folder removal, the library entry, the notice, the status updates), then
   * the TS post-steps that act on TS-owned state: the desktop shortcuts and the Steam non-Steam entry, read from the entry as it was
   * BEFORE the call (the crate drops the entry first, so its own shortcut ports find no title; 92.3-13 has it call them first). A
   * `refused` or `failed` answer runs neither and sends no notice: Rust has already sent it. A post-step that rejects is logged and
   * never fails an uninstall that worked.
   */
  async uninstall({ deleteFiles }: RemoveArgs): Promise<ExecResult> {
    const before = structuredClone(this.getGameInfo())
    const asBefore: Game = Object.assign(Object.create(this) as Game, {
      getGameInfo: () => before
    })
    const answer = uninstallAnswer.parse(
      await sideloadUninstall(this.deps, [this.removal(deleteFiles)])
    )
    if (answer.refused || answer.failed) return answer
    for (const [what, step] of [
      ['removing the shortcuts of', removeShortcutsUtil],
      ['removing from Steam', removeNonSteamGame]
    ] as const) {
      try {
        await step(this.deps, asBefore)
      } catch (error) {
        logWarning(
          [`${what} ${this.appName} failed:`, error],
          LogPrefix.Backend
        )
      }
    }
    return answer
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
