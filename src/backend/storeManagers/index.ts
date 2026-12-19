import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'

import { createLauncher } from 'backend/launchrust/launcher'
import type { Launcher } from 'backend/launchrust/launcher'
import type { ManagerDeps, StoreManagers } from 'backend/services/types'

import { logInfo, logWarning, RunnerToLogPrefixMap } from 'backend/logger'
import { buildUpdateQueueElement } from 'backend/downloads/updateElement'

import type { DMQueueElement, Runner } from 'common/types'
import type { LibraryManager } from 'common/types/game_manager'

// launcher.ts reaches store-specific code only through this module (D-13).

export interface CreateStoreManagersDeps {
  stores: ManagerDeps['stores']
  commandRunner: ManagerDeps['commandRunner']
  spawnAsync: ManagerDeps['spawnAsync']
  /** The runner commandRunner is built on: stop paths kill through the registry spawns use. */
  runner: ManagerDeps['runner']
  clock: ManagerDeps['clock']
  /** Called only when an update is enqueued (the queue is built after the managers). */
  getQueueClient: ManagerDeps['getQueueClient']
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
    getQueueClient: deps.getQueueClient,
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
  const launcher = createLauncher({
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
    let queue: ReturnType<typeof deps.getQueueClient> | undefined
    const getQueue = () => (queue ??= deps.getQueueClient())
    gamesToUpdate.forEach(async (appName) => {
      const game = library[runner].getGame(appName)
      const { ignoreGameUpdates } = await game.getSettings()
      const gameInfo = game.getGameInfo()
      const gameIsAvailable = await game.isGameAvailable()
      let alreadyQueued = false
      if (!ignoreGameUpdates && gameIsAvailable) {
        try {
          const { elements } = await getQueue().info()
          alreadyQueued = elements.some(
            (el) => el.params.appName === appName && el.params.runner === runner
          )
        } catch (error) {
          logWarning(
            `Auto-update could not queue ${gameInfo.title}: ${String(error)}`,
            logPrefix
          )
          return
        }
      }
      // An enqueue replaces an element in place, so re-queueing here would turn a user's attended
      // update into an unattended one (74-REVIEW WR-03).
      if (alreadyQueued) {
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
          .enqueue(dmQueueElement)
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
