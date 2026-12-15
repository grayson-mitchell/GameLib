/**
 * The GOG `LibraryManager` (Phase 92.1, 92.1-07, D-21, D-12): what `libraryManagers.gog` is once 92.1-10 constructs it. A thin router
 * with no state and no orchestration, copying `legendaryRouterLibrary.ts`. It reads the library only from the Rust-fed mirror
 * (`deps.gogRuntime.mirror`), and every Rust call is one shim in `gogrust/`. `init` is a no-op: the shell boot already ran the
 * library init (the refresh, the manifest restore, the redistributables check, the Mac arch sweep), so a second one here would
 * double the work.
 *
 * `gogShimSchedule.test.ts` schedules it `deletedBy: 98`, with `GogRouterGame` and the legendary router (cross-runner channels keep a Steam leg, H2); `gogRouter.test.ts` holds it to the thin shape and
 * to the member surface the rest of the backend calls. Exit contract: no timers, no handles, no work at import, no module-level state.
 */
import { z } from 'zod'
import type { ExecResult, InstallPlatform, LaunchOption } from 'common/types'
import type {
  GogGameInfo,
  GogInstallInfo,
  ProductsEndpointData
} from 'common/types/gog'
import type { LibraryManager } from 'common/types/game_manager'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RUST_GOG_INSTALL_INFO } from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import { logWarning, LogPrefix } from 'backend/logger'
import {
  gogCheckOfflineInstaller,
  gogChangePinnedStatus,
  gogExecutable,
  gogInstallInfo,
  gogLaunchOptions,
  gogListUpdateable,
  gogProductApi,
  gogRefresh,
  gogRefreshInstalled
} from 'backend/gogrust/libraryShims'
import { GogRouterGame } from './gogRouterGame'

/** What `gog_refresh` answers: the run's text, once the single-flight library refresh ends. */
const refreshAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string()
})

/** What `gog_product_api` answers: GOG's `{ status, data }`, or `null` for any failure. */
const productApiAnswer = z
  .looseObject({ status: z.number(), data: z.looseObject({}) })
  .nullable()

type InstallInfoOptions = NonNullable<
  RustInvokeArgsOf<typeof RUST_GOG_INSTALL_INFO>[2]
>

/** GOG's products endpoint as the callers read it (`response?.data.images?.icon`, `productInfo?.data.changelog`). */
export interface GogProductApiResponse {
  status: number
  data: ProductsEndpointData
}

export class GogRouterLibrary implements LibraryManager {
  constructor(private readonly deps: ManagerDeps) {}

  /** A no-op: the shell boot already ran Rust's library init and the Mac arch sweep. */
  init(): Promise<void> {
    return Promise.resolve()
  }

  getGame(id: string): GogRouterGame {
    return new GogRouterGame(id, this.deps)
  }

  /** Rust's single-flight library refresh; it persists the library and feeds the mirror. */
  async refresh(): Promise<ExecResult> {
    return refreshAnswer.parse(await gogRefresh(this.deps, []))
  }

  /** Rust's `installed.json` re-read into the installed map; resolves once the mirror has it. */
  async refreshInstalled(): Promise<void> {
    await gogRefreshInstalled(this.deps)
  }

  /** The mirror's entry, or `undefined` for a title it does not hold (the TS manager logged nothing for a miss either). */
  getGameInfo(
    appName: string,
    _forceReload?: boolean
  ): GogGameInfo | undefined {
    return this.deps.gogRuntime.mirror.getGame(appName)
  }

  getListOfGames(): GogGameInfo[] {
    return this.deps.gogRuntime.mirror.games()
  }

  /**
   * `gogdl info` in Rust (cached there). Rust answers `null` for an install info it cannot have (offline with nothing cached,
   * signed out, an unknown game, a failed run), which is the TS's `undefined`. `lang` and `retries` are Epic's and are left out
   * (the strict decode refuses them).
   */
  async getInstallInfo(
    appName: string,
    installPlatform: InstallPlatform,
    options: {
      branch?: string
      build?: string
      lang?: string
      retries?: number
    } = {}
  ): Promise<GogInstallInfo | undefined> {
    const wire: InstallInfoOptions = {}
    if (options.branch !== undefined) wire.branch = options.branch
    if (options.build !== undefined) wire.build = options.build
    const answer = await gogInstallInfo(this.deps, [
      appName,
      installPlatform,
      Object.keys(wire).length > 0 ? wire : null
    ])
    return answer === null || answer === undefined
      ? undefined
      : (z.looseObject({}).parse(answer) as unknown as GogInstallInfo)
  }

  /**
   * The app names with an update. When Rust cannot get a game's builds it rejects with `gog_list_updateable:builds-unavailable`,
   * and this rejects with it: the TS rejected there too, so the caller's own catch decides what a failed check means.
   */
  async listUpdateableGames(): Promise<string[]> {
    return z.array(z.string()).parse(await gogListUpdateable(this.deps))
  }

  /** Not routed: Rust has no op that records a changed install path (a move records its own). Warns and changes nothing. */
  changeGameInstallPath(_appName: string, _newPath: string): Promise<void> {
    logWarning(
      'changeGameInstallPath is not routed to Rust for GOG',
      LogPrefix.Gog
    )
    return Promise.resolve()
  }

  /** The game's version-pinned flag in Rust; a rejection is logged, as the sync TS member could not reject. */
  changeVersionPinnedStatus(appName: string, status: boolean): void {
    void gogChangePinnedStatus(this.deps, [appName, status]).catch(
      (error: unknown) =>
        logWarning(
          ['Could not change the pinned status of', appName, error],
          LogPrefix.Gog
        )
    )
  }

  /** A no-op: the mirror takes the install state from Rust's frame. */
  installState(_appName: string, _state: boolean): void {
    // Nothing to do here.
  }

  async getLaunchOptions(appName: string): Promise<LaunchOption[]> {
    const answer = await gogLaunchOptions(this.deps, [appName])
    return z.array(z.unknown()).parse(answer) as LaunchOption[]
  }

  /**
   * GOG's products endpoint through Rust, `null` for any failure. `accessToken` is not an argument: Rust holds the credentials.
   */
  async getProductApi(
    appName: string,
    expand?: string[],
    _accessToken?: string
  ): Promise<GogProductApiResponse | null> {
    const answer = productApiAnswer.parse(
      await gogProductApi(this.deps, [appName, expand ?? []])
    )
    return answer as GogProductApiResponse | null
  }

  /**
   * The primary play task's path. A game with none (or with an URL task) rejects with Rust's own text, which is what the TS threw;
   * the shortcut inputs catch it and go on without an executable.
   */
  async getExecutable(appName: string): Promise<string> {
    return z.string().parse(await gogExecutable(this.deps, [appName]))
  }

  /**
   * Rust's check of an install a wine uninstaller or an offline installer changed (DLC list, build id). The caller pushes the
   * game to the library afterwards (`callTool`'s `pushGameToLibrary` stays the caller's).
   */
  async checkForOfflineInstallerChanges(appName: string): Promise<void> {
    await gogCheckOfflineInstaller(this.deps, [appName])
  }
}
