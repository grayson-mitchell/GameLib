import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'

import { createLauncher } from 'backend/launchrust/launcher'
import type { Launcher } from 'backend/launchrust/launcher'
import type { ManagerDeps, StoreManagers } from 'backend/services/types'

import { logInfo, logWarning, RunnerToLogPrefixMap } from 'backend/logger'
import type { DownloadQueue } from 'backend/downloadmanager/downloadqueue'
import { buildUpdateQueueElement } from 'backend/downloadmanager/updateElement'

import type { DMQueueElement, Runner } from 'common/types'
import type { LibraryManager } from 'common/types/game_manager'
import type LogWriter from 'backend/logger/targetWriter'

// launcher.ts reaches store-specific code only through this module (D-13).

/**
 * Store-specific launch work that launcher.ts used to branch on by runner.
 * Members are optional because most runners have none of them; the Record type
 * below still forces every runner to have an entry. Each body is the exact
 * statement(s) launcher.ts ran for that runner before the hook existed.
 */
export interface StoreLaunchHooks {
  /** Setup that runs after the wine prefix is prepared, before the game starts. */
  prepareLaunch?: (appName: string, logWriter: LogWriter) => Promise<void>
  /** Presence announced just before the game process starts. */
  setPresence?: (appName: string) => Promise<void>
  /** Presence cleared after the game process ends. */
  clearPresence?: () => Promise<void>
  /**
   * Whether the store's session has expired: a fact the prepare step in Rust reads once per launch (the expired-store
   * rule, R8, Phase 49, is Rust's since 88.1-11; it turns offline mode on for a game that can run offline).
   */
  storeExpired?: () => boolean
  /** Whether the store's overlay is enabled for this game. */
  isOverlayEnabled?: (appName: string) => Promise<boolean>
}

/**
 * The per-runner launch hooks, built from the boot's manager deps. Every body reads `deps` at
 * call time only (the managers it reaches are filled in after construction).
 */
export function buildLaunchHooks(
  deps: ManagerDeps
): Record<Runner, StoreLaunchHooks> {
  const hooks = {
    sideload: {},
    // 92.1-12: GOG's launch is Rust's funnel too. Every method the TS arm answered (setup, presence set and clear) is routed to
    // `GogHooks` by `RoutedHooks` (92.1-08, 92.1-10), so `launchManagerCall` never asks the sidecar for them with runner gog.
    gog: {},
    // 91.2-28: Epic's launch is Rust's funnel, which runs the wine prepare, the store setup and the EOS overlay check
    // itself (gamelib-legendary launch/steps.rs); only the expired flag is still read here, for the Rust prepare step.
    legendary: {
      // R8 (Phase 49): the expired flag is read here, once per launch.
      storeExpired: () =>
        Boolean(
          deps.stores.legendary.legendaryConfigStore.get_nodefault('expired')
        )
    },
    // 92.3-12: Amazon's launch is Rust's funnel too. The nile setup (prefix and runtime) runs in Rust through the prefix hook (92.3-10),
    // and every funnel op is routed to `NileHooks` by `RoutedHooks`, so `launchManagerCall` never asks the sidecar for nile.
    nile: {},
    // 96.3-09 (PD-11): every Steam Play is Rust's `steamlaunch_play`, never the funnel, so the steam persist hook was
    // unreachable. The Steam bottle's engine write is the native install-form channel (steamlaunch slice).
    steam: {}
  } satisfies Record<Runner, StoreLaunchHooks>
  // Widened so a call site can write `launchHooks[runner].prepareLaunch?.()`.
  return hooks
}

export interface CreateStoreManagersDeps {
  stores: ManagerDeps['stores']
  commandRunner: ManagerDeps['commandRunner']
  spawnAsync: ManagerDeps['spawnAsync']
  /** The runner commandRunner is built on: stop paths kill through the registry spawns use. */
  runner: ManagerDeps['runner']
  clock: ManagerDeps['clock']
  /** Called only when an update is enqueued (the queue is built after the managers). */
  getDownloadQueue: () => DownloadQueue
  /** Config, paths and host slices (D-66.3-01/03), passed through to every manager's deps. */
  config: ManagerDeps['config']
  gameConfigs: ManagerDeps['gameConfigs']
  paths: ManagerDeps['paths']
  appInfo: ManagerDeps['appInfo']
  dialogs: ManagerDeps['dialogs']
  sendFrontendMessage: ManagerDeps['sendFrontendMessage']
  requestRustInvoke: ManagerDeps['requestRustInvoke']
  openExternal: ManagerDeps['openExternal']
  notifications: ManagerDeps['notifications']
  appState: ManagerDeps['appState']
  imageTools: ManagerDeps['imageTools']
  onlineMonitor: ManagerDeps['onlineMonitor']
  /** The boot's store root: the settings documents are read through it (85-15). */
  storeRoot?: ManagerDeps['storeRoot']
  signIn: ManagerDeps['signIn']
  steamSession: ManagerDeps['steamSession']
  steamBottle: ManagerDeps['steamBottle']
  steamLaunchRuntime: ManagerDeps['steamLaunchRuntime']
  steamInstallRuntime: ManagerDeps['steamInstallRuntime']
  gogRuntime: ManagerDeps['gogRuntime']
  legendaryRuntime: ManagerDeps['legendaryRuntime']
  nileRuntime: ManagerDeps['nileRuntime']
  infoCaches: ManagerDeps['infoCaches']
  aborts: ManagerDeps['aborts']
  appRuntime: ManagerDeps['appRuntime']
  miscRuntime: ManagerDeps['miscRuntime']
  windowRaiser: ManagerDeps['windowRaiser']
  steamUser: ManagerDeps['steamUser']
  loginWindowSeam: ManagerDeps['loginWindowSeam']
}

/**
 * Builds the five library managers and the launcher for one boot (D-02). The manager table is
 * allocated first and handed to every constructor by reference (RESEARCH Pattern B); no
 * constructor reads a sibling, so filling it afterwards is safe.
 */
export function createStoreManagers(
  deps: CreateStoreManagersDeps
): StoreManagers & { launcher: Launcher } {
  const library = {} as StoreManagers['library']
  const managerDeps: ManagerDeps = {
    libraryManagers: library,
    stores: deps.stores,
    storeRoot: deps.storeRoot,
    commandRunner: deps.commandRunner,
    // The launcher is built below from the same map; managers reach it at call time.
    get launcher() {
      return launcher
    },
    spawnAsync: deps.spawnAsync,
    runner: deps.runner,
    clock: deps.clock,
    getDownloadQueue: deps.getDownloadQueue,
    config: deps.config,
    gameConfigs: deps.gameConfigs,
    paths: deps.paths,
    appInfo: deps.appInfo,
    dialogs: deps.dialogs,
    sendFrontendMessage: deps.sendFrontendMessage,
    requestRustInvoke: deps.requestRustInvoke,
    openExternal: deps.openExternal,
    notifications: deps.notifications,
    appState: deps.appState,
    imageTools: deps.imageTools,
    onlineMonitor: deps.onlineMonitor,
    signIn: deps.signIn,
    steamSession: deps.steamSession,
    steamBottle: deps.steamBottle,
    steamLaunchRuntime: deps.steamLaunchRuntime,
    steamInstallRuntime: deps.steamInstallRuntime,
    gogRuntime: deps.gogRuntime,
    legendaryRuntime: deps.legendaryRuntime,
    nileRuntime: deps.nileRuntime,
    infoCaches: deps.infoCaches,
    aborts: deps.aborts,
    appRuntime: deps.appRuntime,
    miscRuntime: deps.miscRuntime,
    windowRaiser: deps.windowRaiser,
    steamUser: deps.steamUser,
    loginWindowSeam: deps.loginWindowSeam
  }
  const launchHooks = buildLaunchHooks(managerDeps)
  const launcher = createLauncher({
    libraryManagers: library,
    launchHooks,
    config: deps.config,
    requestRustInvoke: deps.requestRustInvoke
  })
  Object.assign(library, {
    // 92.3-12: the thin router over the Rust-written `sideloadedStore` view serves every live reader (sideloadRouter.test.ts member-surface
    // guard); the TS manager is constructed by nothing (deleted in 92.3-18).
    sideload: new SideloadRouterLibrary(managerDeps),
    // The router serves every live reader (gogRouter.test.ts member-surface guard); the TS manager is deleted (92.1-16).
    gog: new GogRouterLibrary(managerDeps),
    // The router serves every live reader (legendaryRouter.test.ts member-surface guard); the TS manager is deleted (91.2-14).
    legendary: new LegendaryRouterLibrary(managerDeps),
    // 92.3-12: the thin router over the Rust-fed mirror serves every live reader (nileRouter.test.ts member-surface guard); Rust's
    // boot (`nile_dispatch::start_boot`) is the one library owner, and the TS manager is constructed by nothing (deleted in 92.3-16).
    nile: new NileRouterLibrary(managerDeps),
    steam: new SteamLibraryManager(managerDeps)
  } satisfies Record<Runner, LibraryManager>)

  function autoUpdate(runner: Runner, gamesToUpdate: string[]) {
    const logPrefix = RunnerToLogPrefixMap[runner]
    // Read lazily so construction never touches the queue.
    let queue: ReturnType<typeof deps.getDownloadQueue> | undefined
    const getQueue = () => (queue ??= deps.getDownloadQueue())
    gamesToUpdate.forEach(async (appName) => {
      const game = library[runner].getGame(appName)
      const { ignoreGameUpdates } = await game.getSettings()
      const gameInfo = game.getGameInfo()
      const gameIsAvailable = await game.isGameAvailable()
      // addToQueue replaces an element in place, so re-queueing here would turn a user's attended
      // update into an unattended one (74-REVIEW WR-03).
      if (
        !ignoreGameUpdates &&
        gameIsAvailable &&
        getQueue()
          .getQueueInformation()
          .elements.some(
            (el) => el.params.appName === appName && el.params.runner === runner
          )
      ) {
        logInfo(
          `Skipping auto-update for ${gameInfo.title}: already in the download queue`,
          logPrefix
        )
      } else if (!ignoreGameUpdates && gameIsAvailable) {
        logInfo(`Auto-Updating ${gameInfo.title}`, logPrefix)
        const dmQueueElement: DMQueueElement = buildUpdateQueueElement(
          gameInfo,
          appName,
          { unattended: true }
        )
        getQueue()
          .addToQueue(dmQueueElement)
          .catch((error: unknown) => {
            logWarning(
              `Auto-update could not queue ${gameInfo.title}: ${String(error)}`,
              logPrefix
            )
          })
        // remove from the array to avoid downloading the same game twice
        gamesToUpdate = gamesToUpdate.filter((game) => game !== appName)
      } else {
        logInfo(`Skipping auto-update for ${gameInfo.title}`, logPrefix)
      }
    })
    return gamesToUpdate
  }

  return {
    library,
    launchHooks,
    autoUpdate,
    initAll: () =>
      Promise.all(
        Object.values(library as Record<Runner, LibraryManager>).map(
          (manager) => manager.init()
        )
      ),
    launcher
  }
}
