/**
 * The GOG `Game` (Phase 92.1, 92.1-07, D-21, D-12): what `libraryManagers.gog.getGame` answers once 92.1-10 constructs it. A thin
 * router with no state and no orchestration, copying `legendaryRouterGame.ts`. Every member is one Rust shim call
 * (`gogrust/libraryShims.ts`, `gogrust/flows.ts`, `gogrust/saveShims.ts`, `gogrust/presenceShims.ts`), one read of the Rust-fed
 * library mirror (`deps.gogRuntime.mirror`), one cross-store util or a fixed no-op; what stays here after a Rust call is what acts
 * on TS-owned state (the desktop shortcuts, the Steam non-Steam entry, the download queue, the macOS arch check).
 *
 * The removal census (`collectKnownInstalls`, `protectedRootsFor`, `titleForKnownKey` per key) is built here and handed to
 * Rust's `gog_uninstall` and `gog_move_install` unchanged until 92.2's Rust census (92-23): a census that could not be read goes
 * as `null`, which Rust refuses on. A refused or failed uninstall answers with its notice already sent, so no second one goes.
 *
 * `gogShimSchedule.test.ts` schedules it `deletedBy: 98` with `GogRouterLibrary` and the legendary router (the cross-runner
 * channels that reach it keep a Steam TypeScript leg until 98, H2); `gogRouter.test.ts` holds it to the thin shape. Exit contract: no timers, no handles, no work at import, no
 * module-level state.
 */
import { join } from 'path'
import { existsSync } from 'graceful-fs'
import { z } from 'zod'
import type {
  DMQueueElement,
  ExecResult,
  ExtraInfo,
  GameSettings,
  InstallArgs,
  InstallPlatform,
  LaunchOption
} from 'common/types'
import type {
  GOGAchievement,
  GOGCloudSavesLocation,
  GogGameInfo
} from 'common/types/gog'
import type { Game, InstallResult, RemoveArgs } from 'common/types/game_manager'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type {
  RUST_GOG_SYNC_SAVES,
  RUST_GOG_UNINSTALL,
  RUST_GOG_UPDATE
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import { logError, logWarning, LogPrefix } from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeNonSteamGame,
  removeShortcuts as removeShortcutsUtil
} from 'backend/humbleshortcuts/shortcuts'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import { shutdownWine } from 'backend/utils'
import {
  collectKnownInstalls,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { checkInstalledMacArch } from 'backend/macArch/recovery'
import { engineKeyFor } from 'backend/enginewine/twin'
import { launchSettingsFor } from 'backend/launchEngineStep'
import { trackedKill } from 'backend/launchrust/runner'
import { bestEffortTrackedKill } from 'backend/storeManagers/storeManagerCommon/bestEffortKill'
import { gogInstall, gogUpdate } from 'backend/gogrust/flows'
import {
  gogApplyMacArch,
  gogExtraInfo,
  gogForceUninstall,
  gogImport,
  gogMoveInstall,
  gogRepair,
  gogUninstall
} from 'backend/gogrust/libraryShims'
import { gogAchievements, gogPlaytimeGet } from 'backend/gogrust/presenceShims'
import { gogSyncSaves } from 'backend/gogrust/saveShims'

/** What the Rust install, update and move answer (`{ status, error? }`). */
const statusAnswer = z.object({
  status: z.enum(['done', 'error', 'abort']),
  error: z.string().optional()
})

/** A download-queue element as Rust builds it: only the app name every reader of the queue keys on is checked here. */
function isQueueElement(value: unknown): value is DMQueueElement {
  if (typeof value !== 'object' || value === null || !('params' in value)) {
    return false
  }
  const { params } = value
  return (
    typeof params === 'object' &&
    params !== null &&
    'appName' in params &&
    typeof params.appName === 'string'
  )
}

/** What a Rust run answers (`ExecResult`): the repair and the import (which may carry the redistributables queue element). */
const execAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  error: z.string().optional(),
  abort: z.boolean().optional(),
  redistQueue: z.custom<DMQueueElement>(isQueueElement).nullish()
})

/** What `gog_uninstall` answers: the run's text, and `refused` or `failed` for a removal whose notice Rust has already sent. */
const uninstallAnswer = z.looseObject({
  stdout: z.string(),
  stderr: z.string(),
  refused: z.boolean().optional(),
  failed: z.boolean().optional()
})

/** The game page's extra info: the shape is Rust's, only the array every reader indexes is checked here. */
const extraInfoAnswer = z.looseObject({ reqs: z.array(z.unknown()) })

type UninstallRemoval = RustInvokeArgsOf<typeof RUST_GOG_UNINSTALL>[2]
type UpdateOverwrites = NonNullable<RustInvokeArgsOf<typeof RUST_GOG_UPDATE>[1]>
type SyncSavesRequest = RustInvokeArgsOf<typeof RUST_GOG_SYNC_SAVES>[0]

/** The `update()` overwrites Rust's strict decode takes: `unattended` and `steamOptInDlc` are other stores' and are left out. */
function updateOverwritesOf(
  overwrites: Parameters<Game['update']>[0]
): UpdateOverwrites | null {
  if (!overwrites) return null
  const out: UpdateOverwrites = {}
  if (overwrites.build !== undefined) out.build = overwrites.build
  if (overwrites.branch !== undefined) out.branch = overwrites.branch
  if (overwrites.language !== undefined) out.language = overwrites.language
  if (overwrites.dlcs !== undefined) out.dlcs = overwrites.dlcs
  if (overwrites.dependencies !== undefined) {
    out.dependencies = overwrites.dependencies
  }
  return out
}

export class GogRouterGame implements Game {
  readonly appName: string
  readonly deps: ManagerDeps

  constructor(appName: string, deps: ManagerDeps) {
    this.appName = appName
    this.deps = deps
  }

  async getSettings(): Promise<GameSettings> {
    const gameConfig = this.deps.gameConfigs.get(this.appName)
    return gameConfig.config || (await gameConfig.getSettings())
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

  /** The game page's description, requirements, store link and changelog, fetched in Rust. */
  async getExtraInfo(): Promise<ExtraInfo> {
    const answer = extraInfoAnswer.parse(
      await gogExtraInfo(this.deps, [this.appName])
    )
    return answer as ExtraInfo
  }

  /** GOG's achievements for the game, `[]` when there are none; the cache and the sign-in check are Rust's. */
  async getAchievements(lang = 'en-US'): Promise<GOGAchievement[]> {
    const answer = await gogAchievements(this.deps, [this.appName, lang])
    return z.array(z.unknown()).parse(answer) as GOGAchievement[]
  }

  /** The total played on GOG's servers (`time_sum`), or `undefined` when Rust has none (offline, signed out). */
  async getGOGPlaytime(): Promise<number | undefined> {
    const answer = await gogPlaytimeGet(this.deps, [this.appName])
    return typeof answer === 'number' ? answer : undefined
  }

  /**
   * `gogdl import` in Rust. After an answer with no error (and no abort): the redistributables update Rust found is handed to the
   * download queue once, and the desktop shortcuts are added; a shortcut failure is logged and never fails an import that worked.
   */
  async importGame(
    folderPath: string,
    _platform: InstallPlatform
  ): Promise<ExecResult> {
    const { redistQueue, ...answer } = execAnswer.parse(
      await gogImport(this.deps, [this.appName, folderPath])
    )
    if (answer.abort) return answer
    if (answer.error) {
      logError(
        ['Failed to import', `${this.appName}:`, answer.error],
        LogPrefix.Gog
      )
      return answer
    }
    if (redistQueue) await this.queueRedist(redistQueue)
    try {
      await this.addShortcuts()
    } catch (error) {
      // The game imported correctly: a shortcut failure after that must not be reported as a failed import.
      logError(
        [`Imported ${this.appName} but failed to add shortcuts:`, error],
        LogPrefix.Gog
      )
    }
    return answer
  }

  /** Hands the redistributables update to the download queue, unless one is already queued (the TS `pushRedistUpdateToQueue`). */
  private async queueRedist(element: DMQueueElement): Promise<void> {
    const queue = this.deps.getDownloadQueue()
    const queued = queue
      .getQueueInformation()
      .elements.some((e) => e.params.appName === element.params.appName)
    if (queued) return
    try {
      await queue.addToQueue(element)
    } catch (error) {
      logWarning(
        ['Could not queue the redistributables update:', error],
        LogPrefix.Gog
      )
    }
  }

  onInstallOrUpdateOutput(
    _action: 'installing' | 'updating',
    _data: string,
    _totalDownloadSize: number
  ): void {
    logWarning(
      `GogRouterGame.onInstallOrUpdateOutput is Rust's (appName: ${this.appName})`,
      LogPrefix.Gog
    )
  }

  /**
   * Holds the app name's controller in the abort registry for as long as a Rust install or update runs: the stall watchdog and the
   * queue's terminal-error branch ask the registry `has(appName)` before they abort, and a Rust run registers nothing there.
   */
  private async withAbortRegistered<T>(run: () => Promise<T>): Promise<T> {
    this.deps.aborts.create(this.appName)
    try {
      return await run()
    } finally {
      this.deps.aborts.delete(this.appName)
    }
  }

  /**
   * The install in Rust (`gog_install`, D-12). After a `done`: the desktop shortcuts, and on macOS the arch check of a native
   * build, which Rust's own op does not run (`gogApplyMacArch` records the verdict in Rust's entry). An `abort` is returned as
   * the TS install returned it; a rejected call rejects the install (D-13).
   */
  async install({
    path,
    installDlcs,
    platformToInstall,
    installLanguage,
    build,
    branch
  }: InstallArgs): Promise<InstallResult> {
    const gameInfo = this.getGameInfo()
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        gogInstall(this.deps, [
          {
            appName: this.appName,
            path,
            platformToInstall,
            // The strict decode takes no `sdlList` or `dependencies`; an unset field is left out, not sent as `undefined`.
            ...(installDlcs !== undefined && { installDlcs }),
            ...(installLanguage !== undefined && { installLanguage }),
            ...(build !== undefined && { build }),
            ...(branch !== undefined && { branch })
          }
        ])
      )
    )
    if (answer.status === 'abort') return { status: 'abort' }
    if (answer.status === 'error') {
      return answer.error === undefined
        ? { status: 'error' }
        : { status: 'error', error: answer.error }
    }
    void this.addShortcuts().catch((error: unknown) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Gog
      )
    )
    this.checkMacArch(platformToInstall, path, gameInfo)
    return { status: 'done' }
  }

  /** Fire-and-forget, never delays the `done` (quick 261029-t39): the arch verdict of a native Mac build, applied through Rust. */
  private checkMacArch(
    platformToInstall: InstallPlatform,
    path: string,
    gameInfo: GogGameInfo
  ): void {
    const platform = String(platformToInstall).toLowerCase()
    if (!isMac || (platform !== 'mac' && platform !== 'osx')) return
    const installPath =
      this.deps.gogRuntime.mirror.getInstalled(this.appName)?.install_path ??
      join(path, gameInfo.folder_name ?? '')
    void checkInstalledMacArch({
      deps: this.deps,
      runner: 'gog',
      appName: this.appName,
      installPath,
      title: gameInfo.title,
      apply: (appName, verdict) => {
        void gogApplyMacArch(this.deps, [appName, verdict]).catch(
          (error: unknown) =>
            logWarning(
              ['Could not record the arch verdict of', appName, error],
              LogPrefix.Gog
            )
        )
      },
      prompt: true
    })
  }

  /**
   * The update in Rust (`gog_update`, D-12); a rejected call rejects the update (D-13). Rust answers `abort` for a paused or
   * cancelled update (92-21), and the router forwards it, so the download queue can tell a pause or a cancel from a finished one.
   */
  async update(
    overwrites?: Parameters<Game['update']>[0]
  ): Promise<InstallResult> {
    const answer = statusAnswer.parse(
      await this.withAbortRegistered(() =>
        gogUpdate(this.deps, [this.appName, updateOverwritesOf(overwrites)])
      )
    )
    if (answer.status === 'abort') return { status: 'abort' }
    if (answer.status === 'error') {
      return answer.error === undefined
        ? { status: 'error' }
        : { status: 'error', error: answer.error }
    }
    return { status: 'done' }
  }

  isNative(): boolean {
    // Read first, as the TS did: a miss logs its one line on every host.
    const platform = this.getGameInfo().install.platform
    if (isWindows) return true
    if (isMac && platform === 'osx') return true
    return isLinux && platform === 'linux'
  }

  async addShortcuts(fromMenu?: boolean): Promise<void> {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts(): Promise<void> {
    await removeShortcutsUtil(this.deps, this)
  }

  /** GOG's launch is Rust's Play funnel (the `GogHooks` arm of `RoutedHooks`, 92.1-08); nothing in TS asks a GOG game to launch. */
  launch(
    _logWriter: LogWriter,
    _launchArguments?: LaunchOption,
    _args?: string[],
    _skipVersionCheck?: boolean
  ): Promise<boolean> {
    logWarning(
      `GogRouterGame.launch is Rust's Play funnel, not this router's (appName: ${this.appName})`,
      LogPrefix.Gog
    )
    return Promise.resolve(false)
  }

  /**
   * The removal census Rust's guard reads (92-23): every other store's install, the protected roots and each census key's title.
   * Built when the call starts. `knownInstalls: null` is a census that could not be read, which Rust refuses on.
   */
  private removal(): UninstallRemoval {
    const knownInstalls = collectKnownInstalls(this.deps, {
      runner: 'gog',
      appName: this.appName
    })
    const protectedRoots = protectedRootsFor(this.deps)
    if (knownInstalls === null) return { knownInstalls, protectedRoots }
    const knownTitles: Record<string, string> = {}
    for (const { key } of knownInstalls) {
      const title = titleForKnownKey(this.deps, key)
      if (title) knownTitles[key] = title
    }
    return { knownInstalls, protectedRoots, knownTitles }
  }

  /** The move in Rust (`gog_move_install`) under the removal census; Rust records the new path and re-runs the setup. */
  async moveInstall(newInstallPath: string): Promise<InstallResult> {
    const answer = statusAnswer.parse(
      await gogMoveInstall(this.deps, [
        this.appName,
        newInstallPath,
        this.removal()
      ])
    )
    return answer.status === 'error'
      ? { status: 'error', error: answer.error }
      : { status: 'done' }
  }

  async repair(): Promise<ExecResult> {
    const answer = execAnswer.parse(await gogRepair(this.deps, [this.appName]))
    if (answer.error) {
      logError(
        ['Failed to repair', `${this.appName}:`, answer.error],
        LogPrefix.Gog
      )
    }
    return answer
  }

  /** `gogdl save-sync` per location in Rust; `gogSaves` left out is the TS's refusal text, which Rust answers for `null`. */
  async syncSaves(
    arg: string,
    _path: string,
    gogSaves?: GOGCloudSavesLocation[]
  ): Promise<string> {
    const answer = await gogSyncSaves(this.deps, [
      {
        appName: this.appName,
        // The transport's zod tuple refuses any other option before a frame is written.
        arg: arg as SyncSavesRequest['arg'],
        locations: gogSaves ?? null
      }
    ])
    return z.string().parse(answer)
  }

  /**
   * The uninstall in Rust (`gog_uninstall`: the removal under the census, the install record, the renderer refresh), then the TS
   * post-steps that act on TS-owned state: the desktop shortcuts and the Steam non-Steam entry. A `refused` or `failed` answer runs
   * neither, and sends no notice: Rust has already sent it.
   */
  async uninstall({ shouldRemovePrefix }: RemoveArgs): Promise<ExecResult> {
    const answer = uninstallAnswer.parse(
      await gogUninstall(this.deps, [
        this.appName,
        shouldRemovePrefix === undefined ? {} : { shouldRemovePrefix },
        this.removal()
      ])
    )
    if (answer.refused || answer.failed) return answer
    await removeShortcutsUtil(this.deps, this)
    await removeNonSteamGame(this.deps, this)
    return answer
  }

  /** Takes the entry out of `installed.json` in Rust and deletes no file. */
  async forceUninstall(): Promise<void> {
    try {
      await gogForceUninstall(this.deps, [this.appName])
    } catch (error) {
      logError(
        [`Could not force-uninstall ${this.appName}:`, error],
        LogPrefix.Gog
      )
    }
  }

  /** End the tracked GOG run for this app through the Rust registry, then the Wine session of a non-native title. */
  async stop(stopWine = true): Promise<void> {
    await bestEffortTrackedKill(
      trackedKill(
        { requestRustInvoke: this.deps.requestRustInvoke },
        { runner: 'gog', key: this.appName }
      ),
      LogPrefix.Gog
    )
    if (stopWine && !this.isNative()) {
      const gameSettings = await launchSettingsFor(
        this.deps,
        engineKeyFor(this.getGameInfo().runner, this.appName),
        await this.getSettings()
      )
      await shutdownWine(this.deps, gameSettings)
    }
  }

  isGameAvailable(): Promise<boolean> {
    const info = this.deps.gogRuntime.mirror.getGame(this.appName)
    return Promise.resolve(
      Boolean(
        info?.is_installed &&
        info.install.install_path &&
        existsSync(info.install.install_path)
      )
    )
  }
}
