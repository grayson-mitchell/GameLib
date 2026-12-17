/**
 * Builds the `ManagerDeps` shape from the per-boot services (66.1, D-01). The Steam flow
 * registrations call steam functions that take the whole manager-deps bundle; they hold a
 * narrow slice of `BootServices` and assemble the bundle here at call time.
 */
import { createTsQueueClient } from 'backend/downloads/queueClient'
import type { BootServices, ManagerDeps } from './types'

export type ManagerDepsSource = Pick<
  BootServices,
  | 'managers'
  | 'stores'
  | 'storeRoot'
  | 'launcher'
  | 'commandRunner'
  | 'runner'
  | 'clock'
  | 'spawnAsync'
  | 'downloadQueue'
  | 'host'
  | 'config'
  | 'gameConfigs'
  | 'paths'
  | 'appInfo'
  | 'onlineMonitor'
  | 'steamLaunchRuntime'
  | 'steamInstallRuntime'
  | 'gogRuntime'
  | 'legendaryRuntime'
  | 'nileRuntime'
  | 'infoCaches'
  | 'aborts'
  | 'appRuntime'
  | 'miscRuntime'
  | 'windowRaiser'
  | 'steamSession'
  | 'steamBottle'
  | 'steamUser'
  | 'loginWindowSeam'
>

export function managerDepsFromServices(
  source: ManagerDepsSource
): ManagerDeps {
  return {
    libraryManagers: source.managers.library,
    stores: source.stores,
    storeRoot: source.storeRoot,
    commandRunner: source.commandRunner,
    launcher: source.launcher,
    spawnAsync: source.spawnAsync,
    runner: source.runner,
    clock: source.clock,
    getDownloadQueue: () => source.downloadQueue,
    getQueueClient: () => createTsQueueClient(source.downloadQueue),
    config: source.config,
    gameConfigs: source.gameConfigs,
    paths: source.paths,
    appInfo: source.appInfo,
    dialogs: source.host.dialogs,
    openExternal: source.host.openExternal,
    notifications: source.host.notifications,
    appState: source.host.appState,
    imageTools: source.host.imageTools,
    sendFrontendMessage: source.host.sendFrontendMessage,
    requestRustInvoke: source.host.requestRustInvoke,
    onlineMonitor: source.onlineMonitor,
    steamLaunchRuntime: source.steamLaunchRuntime,
    steamInstallRuntime: source.steamInstallRuntime,
    gogRuntime: source.gogRuntime,
    legendaryRuntime: source.legendaryRuntime,
    nileRuntime: source.nileRuntime,
    infoCaches: source.infoCaches,
    aborts: source.aborts,
    appRuntime: source.appRuntime,
    miscRuntime: source.miscRuntime,
    windowRaiser: source.windowRaiser,
    steamSession: source.steamSession,
    steamBottle: source.steamBottle,
    steamUser: source.steamUser,
    loginWindowSeam: source.loginWindowSeam
  }
}
