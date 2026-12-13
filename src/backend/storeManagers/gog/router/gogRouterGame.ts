/**
 * The GOG `Game` (Phase 92.1, 92.1-07, D-21, D-12): what `libraryManagers.gog.getGame` answers once 92.1-10 constructs it. A thin
 * router with no state and no orchestration, copying `legendaryRouterGame.ts`. Every member is one Rust shim call
 * (`gogrust/libraryShims.ts`, `gogrust/flows.ts`, `gogrust/saveShims.ts`, `gogrust/presenceShims.ts`), one read of the Rust-fed
 * library mirror (`deps.gogRuntime.mirror`), one cross-store util or a fixed no-op; what stays here after a Rust call is what acts
 * on TS-owned state (the desktop shortcuts, the Steam non-Steam entry, the macOS arch check).
 *
 * `gogShimSchedule.test.ts` schedules it `deletedBy: 92.2` with `GogRouterLibrary` (the cross-runner channels that reach it go native
 * there, D-21); `gogRouter.test.ts` holds it to the thin shape. Exit contract: no timers, no handles, no work at import, no
 * module-level state.
 */
import type { GogGameInfo } from 'common/types/gog'
import { logError, LogPrefix } from 'backend/logger'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'

export class GogRouterGame {
  readonly appName: string
  readonly deps: ManagerDeps

  constructor(appName: string, deps: ManagerDeps) {
    this.appName = appName
    this.deps = deps
  }

  /** The library mirror's entry, or the TS miss sentinel (and its one error line) for a title the mirror does not hold. */
  getGameInfo(): GogGameInfo {
    const info = this.deps.gogRuntime.mirror.getGame(this.appName)
    if (info) return info
    logError(
      [
        'Could not get game info for',
        `${this.appName},`,
        'returning empty object. Something is probably gonna go wrong soon'
      ],
      LogPrefix.Gog
    )
    return {
      app_name: '',
      runner: 'gog',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    }
  }

  isNative(): boolean {
    // Read first, as the TS did: a miss logs its one line on every host.
    const platform = this.getGameInfo().install.platform
    if (isWindows) return true
    if (isMac && platform === 'osx') return true
    return isLinux && platform === 'linux'
  }
}
