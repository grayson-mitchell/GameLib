/**
 * The sideload `LibraryManager` (Phase 92.3, 92.3-09, D-21, D-12): what `libraryManagers.sideload` is once 92.3-12 constructs it. A
 * thin router with no state and no orchestration. The library list is read from the Rust-written `sideloadedStore` through the
 * read-only view (`sideloadedStoreView.ts`, Decision F); every other member is the fixed answer the TypeScript manager gave (a
 * not-implemented warning, an empty list or `undefined`), because sideloaded games have no store to refresh, update or install from.
 *
 * `addNewApp` is not a member: it goes native over `sideload_add_new_app` in 92.3-11. `runRunnerCommand` is not a member either: no
 * sideload runner exists and nothing calls it.
 *
 * `sideloadShimSchedule.test.ts` schedules it `deletedBy: 98`, with `SideloadRouterGame` and the view (cross-runner channels keep a
 * Steam leg, H2); `sideloadRouter.test.ts` holds it to the thin shape and to what the TypeScript manager answered. Exit contract: no
 * timers, no handles, no work at import, no module-level state.
 */
import type { LaunchOption } from 'common/types'
import type { LibraryManager } from 'common/types/game_manager'
import type { SideloadGameInfo } from 'common/types/sideload'
import type { ManagerDeps } from 'backend/services/types'
import { logWarning } from 'backend/logger'
import { sideloadedStoreView } from './sideloadedStoreView'
import { SideloadRouterGame } from './sideloadRouterGame'

export class SideloadRouterLibrary implements LibraryManager {
  constructor(private readonly deps: ManagerDeps) {}

  init(): Promise<void> {
    return Promise.resolve()
  }

  getGame(id: string): SideloadRouterGame {
    return new SideloadRouterGame(id, this.deps)
  }

  installState(): void {
    logWarning(`installState not implemented on Sideload Library Manager`)
  }

  refresh(): Promise<null> {
    logWarning(`refresh not implemented on Sideload Library Manager`)
    return Promise.resolve(null)
  }

  /** The TS manager ignored its argument, warned and answered the empty sentinel; a game's own `getGameInfo` is the real read. */
  getGameInfo(): SideloadGameInfo {
    logWarning(`getGameInfo not implemented on Sideload Library Manager`)
    return {
      app_name: '',
      runner: 'sideload',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    }
  }

  getListOfGames(): SideloadGameInfo[] {
    return sideloadedStoreView(this.deps).games()
  }

  listUpdateableGames(): Promise<string[]> {
    logWarning(
      `listUpdateableGames not implemented on Sideload Library Manager`
    )
    return Promise.resolve([])
  }

  changeGameInstallPath(): Promise<void> {
    logWarning(
      `changeGameInstallPath not implemented on Sideload Library Manager`
    )
    return Promise.resolve()
  }

  getInstallInfo(): Promise<undefined> {
    logWarning(`getInstallInfo not implemented on Sideload Library Manager`)
    return Promise.resolve(undefined)
  }

  getLaunchOptions(): LaunchOption[] {
    return []
  }

  changeVersionPinnedStatus(): void {
    logWarning(
      'changeVersionPinnedStatus not implemented on Sideload Library Manager'
    )
  }
}
