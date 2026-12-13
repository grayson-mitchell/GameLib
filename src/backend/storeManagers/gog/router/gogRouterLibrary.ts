/**
 * The GOG `LibraryManager` (Phase 92.1, 92.1-07, D-21, D-12): what `libraryManagers.gog` is once 92.1-10 constructs it. A thin router
 * with no state and no orchestration, copying `legendaryRouterLibrary.ts`. It reads the library only from the Rust-fed mirror
 * (`deps.gogRuntime.mirror`), and every Rust call is one shim in `gogrust/`.
 *
 * `gogShimSchedule.test.ts` schedules it `deletedBy: 92.2`, with `GogRouterGame`; `gogRouter.test.ts` holds it to the thin shape and
 * to the member surface the rest of the backend calls. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import type { GogGameInfo } from 'common/types/gog'
import type { ManagerDeps } from 'backend/services/types'
import { GogRouterGame } from './gogRouterGame'

export class GogRouterLibrary {
  constructor(private readonly deps: ManagerDeps) {}

  getGame(id: string): GogRouterGame {
    return new GogRouterGame(id, this.deps)
  }

  /** The mirror's entry, or `undefined` for a title it does not hold (the TS manager logged nothing for a miss either). */
  getGameInfo(appName: string): GogGameInfo | undefined {
    return this.deps.gogRuntime.mirror.getGame(appName)
  }

  getListOfGames(): GogGameInfo[] {
    return this.deps.gogRuntime.mirror.games()
  }
}
