/**
 * The Epic `LibraryManager` (Phase 91.2, 91.2-11, D-42 wave G): what `libraryManagers.legendary` is. A thin router with no state and
 * no orchestration, copying the Steam library manager. It reads the library only from the Rust-fed mirror
 * (`deps.legendaryRuntime.mirror`), and every Rust call is one shim in `legendaryrust/libraryShims.ts`. `init` is a no-op: the shell
 * boot already ran the init and the sweep, so a second one here would double the 45 s sweep.
 *
 * `legendaryShimSchedule.test.ts` schedules it `deletedBy: 98`, with `LegendaryRouterGame`; `legendaryRouter.test.ts` holds it to the
 * thin shape and to the member surface the rest of the backend calls. Exit contract: no timers, no handles, no work at import, no
 * module-level state.
 */
import { z } from 'zod'
import type { ExecResult, InstallPlatform, LaunchOption } from 'common/types'
import type {
  LegendaryGameInfo,
  LegendaryInstallInfo
} from 'common/types/legendary'
import type { LibraryManager } from 'common/types/game_manager'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RUST_LEGENDARY_GET_INSTALL_INFO } from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  legendaryChangeInstallPath,
  legendaryGetInstallInfo,
  legendaryLaunchOptions,
  legendaryListUpdateable,
  legendaryRefresh,
  legendaryRefreshInstalled
} from 'backend/legendaryrust/libraryShims'
import { LegendaryRouterGame } from './legendaryRouterGame'

/** What `legendary_refresh` answers: the empty run result (a signed-out account answers it without running anything). */
const refreshAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string()
})

type InstallInfoRequest = RustInvokeArgsOf<
  typeof RUST_LEGENDARY_GET_INSTALL_INFO
>[0]

export class LegendaryRouterLibrary implements LibraryManager {
  constructor(private readonly deps: ManagerDeps) {}

  /** A no-op: the shell boot already ran Rust's library init and the Mac arch sweep. */
  init(): Promise<void> {
    return Promise.resolve()
  }

  getGame(id: string): LegendaryRouterGame {
    return new LegendaryRouterGame(id, this.deps)
  }

  /** Rust's refresh (the account list and every title's metadata); it persists the library and feeds the mirror. */
  async refresh(): Promise<ExecResult | null> {
    logInfo('Refreshing library...', LogPrefix.Legendary)
    return refreshAnswer.parse(await legendaryRefresh(this.deps))
  }

  /** Rust's `installed.json` and third-party re-read into the installed map; resolves once the mirror has it. */
  async refreshInstalled(): Promise<void> {
    await legendaryRefreshInstalled(this.deps)
  }

  /** The mirror's entry, or `undefined` for a title it does not hold. */
  getGameInfo(
    appName: string,
    _forceReload?: boolean
  ): LegendaryGameInfo | undefined {
    const info = this.deps.legendaryRuntime.mirror.getGame(appName)
    if (!info) {
      logWarning(
        ['Requested game', appName, 'was not found in library'],
        LogPrefix.Legendary
      )
    }
    return info
  }

  getListOfGames(): LegendaryGameInfo[] {
    return this.deps.legendaryRuntime.mirror.games()
  }

  /** Whether the account holds the title (the mirror's account set). */
  hasGame(appName: string): boolean {
    return this.deps.legendaryRuntime.mirror.allGames().has(appName)
  }

  async getInstallInfo(
    appName: string,
    installPlatform: InstallPlatform
  ): Promise<LegendaryInstallInfo> {
    const answer = await legendaryGetInstallInfo(this.deps, {
      appName,
      // The transport's zod tuple refuses any platform but these three before a frame is written.
      installPlatform: installPlatform as InstallInfoRequest['installPlatform']
    })
    return answer as LegendaryInstallInfo
  }

  async listUpdateableGames(): Promise<string[]> {
    return z.array(z.string()).parse(await legendaryListUpdateable(this.deps))
  }

  async changeGameInstallPath(appName: string, newPath: string): Promise<void> {
    await legendaryChangeInstallPath(this.deps, { appName, newPath })
  }

  changeVersionPinnedStatus(_appName: string, _status: boolean): void {
    logWarning(
      'changeVersionPinnedStatus not implemented on Legendary Library Manager',
      LogPrefix.Legendary
    )
  }

  /** A no-op: the mirror takes the install state from Rust's frame. */
  installState(_appName: string, _state: boolean): void {
    // Nothing to do here.
  }

  async getLaunchOptions(appName: string): Promise<LaunchOption[]> {
    const answer = await legendaryLaunchOptions(this.deps, { appName })
    return z.array(z.unknown()).parse(answer) as LaunchOption[]
  }
}
