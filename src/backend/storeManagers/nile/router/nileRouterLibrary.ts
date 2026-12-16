/**
 * The Amazon `LibraryManager` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.nile` is once 92.3-12 constructs it. A thin
 * router with no state and no orchestration, copying `gogRouterLibrary.ts`. It reads the library only from the Rust-fed mirror
 * (`deps.nileRuntime.mirror`), and every Rust call is one shim in `nilerust/`. `init` is a no-op: the shell boot runs the library
 * load (`nile_dispatch::start_boot`, 92.3-12), so a second one here would double the work.
 *
 * `nileShimSchedule.test.ts` schedules it `deletedBy: 98`, with `NileRouterGame` (cross-runner channels keep a Steam leg, H2);
 * `nileRouter.test.ts` holds it to the thin shape, to the member surface the rest of the backend calls and to what the TypeScript
 * manager answered. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import { z } from 'zod'
import type { ExecResult, LaunchOption } from 'common/types'
import type { LibraryManager } from 'common/types/game_manager'
import type { NileGameInfo, NileInstallInfo } from 'common/types/nile'
import type { ManagerDeps } from 'backend/services/types'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import {
  nileChangeInstallPath,
  nileChangeVersionPinnedStatus,
  nileInstallInfo,
  nileInstallState,
  nileListUpdates,
  nileRefresh,
  nileRefreshInstalled
} from 'backend/nilerust/libraryShims'
import { NileRouterGame } from './nileRouterGame'

/** What `nile_refresh` answers: the run's text, once the single-flight library sync ends. */
const refreshAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string()
})

export class NileRouterLibrary implements LibraryManager {
  constructor(private readonly deps: ManagerDeps) {}

  /** A no-op: the shell boot already ran Rust's library load. */
  init(): Promise<void> {
    return Promise.resolve()
  }

  getGame(id: string): NileRouterGame {
    return new NileRouterGame(id, this.deps)
  }

  /** Rust's single-flight library sync; it persists the library and feeds the mirror. */
  async refresh(): Promise<ExecResult> {
    return refreshAnswer.parse(await nileRefresh(this.deps))
  }

  /** Rust's `installed.json` re-read into the installed map; resolves once Rust has it. */
  async refreshInstalled(): Promise<void> {
    await nileRefreshInstalled(this.deps)
  }

  /**
   * The mirror's entry, or `undefined` for a title it does not hold, with the two lines the TS manager wrote for a miss (it re-read
   * the metadata files first; Rust owns that now, so the mirror is the whole answer). `forceReload` is the TS's and is left out.
   */
  getGameInfo(
    appName: string,
    _forceReload?: boolean
  ): NileGameInfo | undefined {
    const info = this.deps.nileRuntime.mirror.game(appName)
    if (info) return info
    logInfo(['Loading', appName, 'from metadata files'], LogPrefix.Nile)
    logError(
      ['Could not find game with id', appName, `in user's library`],
      LogPrefix.Nile
    )
    return undefined
  }

  getListOfGames(): NileGameInfo[] {
    return this.deps.nileRuntime.mirror.games()
  }

  /** nile's install info for the game in Rust (cached there); a failure rejects, as the TS's did. */
  async getInstallInfo(appName: string): Promise<NileInstallInfo> {
    const answer = await nileInstallInfo(this.deps, [appName])
    return z.looseObject({}).parse(answer) as unknown as NileInstallInfo
  }

  /** The app names nile reports updateable. */
  async listUpdateableGames(): Promise<string[]> {
    return z.array(z.string()).parse(await nileListUpdates(this.deps))
  }

  /** Moves the game's install path in memory and in `installed.json` in Rust. */
  async changeGameInstallPath(
    appName: string,
    newAppPath: string
  ): Promise<void> {
    await nileChangeInstallPath(this.deps, [appName, newAppPath])
  }

  /** Amazon has no version pinning; Rust only logs it. A rejection is logged, as the sync TS member could not reject. */
  changeVersionPinnedStatus(appName: string, status: boolean): void {
    void nileChangeVersionPinnedStatus(this.deps, [appName, status]).catch(
      (error: unknown) =>
        logWarning(
          ['Could not change the pinned status of', appName, error],
          LogPrefix.Nile
        )
    )
  }

  /** The game became installed (`true`) or is gone (`false`) in Rust's library; the mirror takes the change from Rust's frame. */
  installState(appName: string, state: boolean): void {
    void nileInstallState(this.deps, [appName, state]).catch((error: unknown) =>
      logWarning(
        ['Could not record the install state of', appName, error],
        LogPrefix.Nile
      )
    )
  }

  getLaunchOptions(): LaunchOption[] {
    return []
  }
}
