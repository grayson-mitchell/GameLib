import { copyFileSync, existsSync } from 'graceful-fs'
import axios from 'axios'
import { z } from 'zod'

import {
  ExecResult,
  ExtraInfo,
  InstallArgs,
  InstallPlatform,
  InstallProgress,
  LaunchOption
} from 'common/types'
import type { LegendaryGameInfo } from 'common/types/legendary'
import type { LegendaryManagerDeps } from './library'
import { checkInstalledMacArch } from 'backend/macArch/recovery'
import {
  moveOnUnix,
  moveOnWindows,
  sendGameStatusUpdate,
  sendProgressUpdate,
  shutdownWine
} from '../../utils'
import {
  logError,
  logInfo,
  logWarning,
  LogPrefix,
  createGameLogWriter
} from 'backend/logger'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil,
  removeNonSteamGame
} from 'backend/humbleshortcuts/shortcuts'
import shlex from 'shlex'
import { legendaryLaunchArgumentFields } from '../runnerLaunchArgv'
import { readKnownFixLaunchOverrides } from 'backend/launchrust/knownFixes'
import { trackedKill } from 'backend/launchrust/runner'
import { bestEffortTrackedKill } from 'backend/storeManagers/storeManagerCommon/bestEffortKill'
import { settleKnownFixLaunchOverrides } from 'backend/knownFixLaunchReply'
import { t } from 'i18next'
import { showDialogBoxModalAuto } from '../../dialog/dialog'
import { createBoundedOutputCapture } from 'backend/utils/boundedOutputCapture'
import {
  LEGENDARY_LAUNCH_OUTPUT_CAP,
  classifyLegendaryLaunchFailure,
  legendaryLaunchFailureDialog
} from './launchFailure'
import { Catalog, Product } from 'common/types/epic-graphql'
import { Game } from 'common/types/game_manager'
import {
  AllowedWineFlags,
  getWineFlags,
  isUmuSupported
} from 'backend/utils/compatibility_layers'
import {
  LegendaryAppName,
  LegendaryPlatform,
  NonEmptyString,
  PositiveInteger
} from './commands/base'
import { LegendaryCommand } from './commands'
import { resolveLaunchUmuId } from 'backend/storeManagers/storeManagerCommon/umuGameId'
import thirdParty from './thirdParty'
import { Path } from 'backend/schemas'
import { deriveLegendaryPaths } from './constants'
import { isCLINoGui, isMac, isWindows } from 'backend/constants/environment'

import type LogWriter from 'backend/logger/targetWriter'
import { engineKeyFor } from 'backend/enginewine/twin'
import { launchSettingsFor } from 'backend/launchEngineStep'
import { legendaryInstall, legendaryUpdate } from 'backend/legendaryrust/flows'

/**
 * What the Rust install and update answer (`{ status, error? }`, `gamelib-legendary`'s `Status`). The shims answer
 * `unknown` (the transport is untyped), so the answer is read here.
 */
const legendaryFlowAnswer = z.object({
  status: z.enum(['done', 'error', 'abort']),
  error: z.string().optional()
})

export default class LegendaryGame implements Game {
  private readonly appName: LegendaryAppName

  constructor(
    appName: LegendaryAppName,
    private readonly deps: LegendaryManagerDeps
  ) {
    this.appName = appName
  }

  /**
   * Alias for `LegendaryLibrary.getGameInfo(appName)`
   *
   * @returns LegendaryGameInfo
   */
  getGameInfo(): LegendaryGameInfo {
    const info = this.deps.libraryManagers.legendary.getGameInfo(this.appName)
    if (!info) {
      logError(
        [
          'Could not get game info for',
          `${this.appName},`,
          'returning empty object. Something is probably gonna go wrong soon'
        ],
        LogPrefix.Legendary
      )
      return {
        app_name: '',
        runner: 'legendary',
        art_cover: '',
        art_square: '',
        install: {},
        is_installed: false,
        title: '',
        canRunOffline: false
      }
    }
    return info
  }

  private async getProductSlug(namespace: string, title: string) {
    // If you want to change this graphql query, make sure it works for these games:
    // Rocket League
    // Alba - A Wildlife Adventure
    const graphql = {
      query: `{
          Catalog {
            catalogNs(namespace: "${namespace}") {
              mappings (pageType: "productHome") {
                pageSlug
                pageType
              }
            }
          }
      }`
    }

    try {
      const result = await axios(
        'https://launcher.store.epicgames.com/graphql',
        {
          data: graphql,
          headers: {
            'Content-Type': 'application/json',
            'User-Agent':
              'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) EpicGamesLauncher'
          },
          method: 'POST'
        }
      )

      const res = result.data.data.Catalog as Catalog
      const slugMapping = res.catalogNs.mappings.find(
        (mapping) => mapping.pageType === 'productHome'
      )

      if (slugMapping) {
        return slugMapping.pageSlug
      } else {
        return this.slugFromTitle(title)
      }
    } catch (error) {
      logError(error, LogPrefix.Legendary)
      return this.slugFromTitle(title)
    }
  }

  private async getExtraFromAPI(slug: string): Promise<ExtraInfo | null> {
    let lang = this.deps.stores.kvs.configStore.get('language', '')
    if (lang === 'pt') {
      lang = 'pt-BR'
    }
    if (lang === 'zh_Hans') {
      lang = 'zh-CN'
    }
    if (lang === 'es') {
      lang = 'es-ES'
    }

    const epicUrl = `https://store-content.ak.epicgames.com/api/${lang}/content/products/${slug}`

    try {
      const { data } = await axios({ method: 'GET', url: epicUrl })
      logInfo('Getting Info from Epic API', LogPrefix.Legendary)

      const about = data?.pages?.find(
        (e: { type: string }) => e.type === 'productHome'
      )

      if (about) {
        return {
          about: about.data.about,
          reqs: about.data.requirements.systems[0].details,
          releaseDate: about.data.meta.releaseDate?.substring(0, 19),
          storeUrl: `https://www.epicgames.com/store/product/${slug}`
        }
      } else {
        return null
      }
    } catch (error) {
      logError(
        ['Failed to get info from Epic API:', error],
        LogPrefix.Legendary
      )
      return null
    }
  }

  private async getExtraFromGraphql(
    namespace: string,
    slug: string
  ): Promise<ExtraInfo | null> {
    const graphql = {
      query: `{
        Product {
          sandbox(sandboxId: "${namespace}") {
            configuration {
              ... on StoreConfiguration {
                configs {
                  shortDescription
                  technicalRequirements {
                    macos {
                      minimum
                      recommended
                      title
                    }
                    windows {
                      minimum
                      recommended
                      title
                    }
                  }
                }
              }
            }
          }
        }
      }`
    }

    try {
      const result = await axios(
        'https://launcher.store.epicgames.com/graphql',
        {
          data: graphql,
          headers: {
            'Content-Type': 'application/json',
            'User-Agent':
              'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) EpicGamesLauncher'
          },
          method: 'POST'
        }
      )

      const res = result.data.data.Product as Product

      const configuration = res.sandbox.configuration[0]

      if (!configuration) {
        return null
      }

      const requirements = configuration.configs.technicalRequirements.windows

      if (requirements) {
        return {
          about: {
            description: configuration.configs.shortDescription,
            shortDescription: ''
          },
          reqs: requirements,
          storeUrl: `https://www.epicgames.com/store/product/${slug}`
        }
      } else {
        return null
      }
    } catch (error) {
      logError(error, LogPrefix.Legendary)
      return null
    }
  }

  private slugFromTitle(title: string): string {
    return title
      .toLowerCase()
      .replace(/[^a-z ]/g, '')
      .replaceAll(' ', '-')
  }

  private emptyExtraInfo = {
    about: {
      description: '',
      shortDescription: ''
    },
    reqs: [],
    storeUrl: ''
  }
  /**
   * Get extra info from Epic's API.
   *
   */
  async getExtraInfo(): Promise<ExtraInfo> {
    const { namespace, title } = this.getGameInfo()
    if (namespace === undefined) return this.emptyExtraInfo

    const cachedExtraInfo =
      this.deps.stores.legendary.gameInfoStore.get(namespace)
    if (cachedExtraInfo) {
      return cachedExtraInfo
    }
    if (!this.deps.onlineMonitor.isOnline()) {
      return this.emptyExtraInfo
    }

    const slug = await this.getProductSlug(namespace, title)

    // try the API first, it works for most games
    let extraData = await this.getExtraFromAPI(slug)

    // if the API doesn't work, try graphql
    if (!extraData) {
      extraData = await this.getExtraFromGraphql(namespace, slug)
    }

    // if we have data, store it and return
    if (extraData) {
      this.deps.stores.legendary.gameInfoStore.set(namespace, extraData)
      return extraData
    } else {
      logError('Error Getting Info from Epic API', LogPrefix.Legendary)
      return {
        about: {
          description: '',
          shortDescription: ''
        },
        reqs: [],
        storeUrl: ''
      }
    }
  }

  /**
   * Alias for the per-game config `.config`
   * If it doesn't exist, uses getSettings() instead.
   *
   * @returns GameConfig
   */
  async getSettings() {
    return (
      this.deps.gameConfigs.get(this.appName).config ||
      (await this.deps.gameConfigs.get(this.appName).getSettings())
    )
  }

  /**
   * Parent folder to move app to.
   * Amends install path by adding the appropriate folder name.
   */
  async moveInstall(
    newInstallPath: string
  ): Promise<{ status: 'done' } | { status: 'error'; error: string }> {
    const gameInfo = this.getGameInfo()
    logInfo(`Moving ${gameInfo.title} to ${newInstallPath}`, LogPrefix.Gog)

    const moveImpl = isWindows ? moveOnWindows : moveOnUnix
    const moveResult = await moveImpl(this.deps, newInstallPath, gameInfo)

    if (moveResult.status === 'error') {
      const { error } = moveResult
      logError(
        ['Error moving', gameInfo.title, 'to', newInstallPath, error],
        LogPrefix.Legendary
      )

      return { status: 'error', error }
    }

    await this.deps.libraryManagers.legendary.changeGameInstallPath(
      this.appName,
      moveResult.installPath
    )
    return { status: 'done' }
  }

  // used when downloading games, store the download size read from Legendary's output
  private currentDownloadSize: number | undefined

  getCurrentDownloadSize() {
    return this.currentDownloadSize
  }

  setCurrentDownloadSize(size: number) {
    this.currentDownloadSize = size
  }

  private defaultTmpProgres = () => ({
    bytes: '',
    eta: '',
    percent: undefined,
    diskSpeed: undefined,
    downSpeed: undefined
  })
  private tmpProgress: InstallProgress | undefined

  onInstallOrUpdateOutput(
    action: 'installing' | 'updating',
    data: string,
    totalDownloadSize: number
  ) {
    const downloadSizeMatch = data.match(/Download size: ([\d.]+) MiB/)

    // store the download size, needed for correct calculation
    // when cancel/resume downloads
    const downloadSizeStr = downloadSizeMatch?.[1]
    if (downloadSizeStr) {
      this.currentDownloadSize = parseFloat(downloadSizeStr)
    }

    if (!this.tmpProgress) {
      this.tmpProgress = this.defaultTmpProgres()
    }

    const progress = this.tmpProgress

    // parse log for eta
    if (progress.eta === '') {
      const etaMatch = data.match(/ETA: (\d\d:\d\d:\d\d)/m)
      progress.eta = etaMatch?.[1] ?? ''
    }

    // parse log for game download progress
    if (progress.bytes === '') {
      const bytesMatch = data.match(/Downloaded: (\S+.) MiB/m)
      progress.bytes =
        bytesMatch && bytesMatch?.length >= 2 ? `${bytesMatch[1]}MB` : ''
    }

    // parse log for download speed
    if (!progress.downSpeed) {
      const downSpeedMBytes = data.match(/Download\t- (\S+.) MiB/m)
      progress.downSpeed = !Number.isNaN(Number(downSpeedMBytes?.at(1)))
        ? Number(downSpeedMBytes?.at(1))
        : undefined
    }

    // parse disk write speed
    if (!progress.diskSpeed) {
      const diskSpeedMBytes = data.match(/Disk\t- (\S+.) MiB/m)
      progress.diskSpeed = !Number.isNaN(Number(diskSpeedMBytes?.at(1)))
        ? Number(diskSpeedMBytes?.at(1))
        : undefined
    }

    // original is in bytes, convert to MiB with 2 decimals
    totalDownloadSize =
      Math.round((totalDownloadSize / 1024 / 1024) * 100) / 100

    // calculate percentage
    if (progress.bytes !== '') {
      const downloaded = parseFloat(progress.bytes)
      const downloadCache = totalDownloadSize - (this.currentDownloadSize ?? 0)
      const totalDownloaded = downloaded + downloadCache
      const newPercent =
        Math.round((totalDownloaded / totalDownloadSize) * 10000) / 100
      progress.percent = newPercent >= 0 ? newPercent : undefined
    }

    // only send to frontend if all values are updated
    if (
      Object.values(progress).every(
        (value) => !(value === undefined || value === '')
      )
    ) {
      logInfo(
        [
          `Progress for ${this.getGameInfo().title}:`,
          `${progress.percent}%/${progress.bytes}/${progress.eta}`.trim(),
          `Down: ${progress.downSpeed}MB/s / Disk: ${progress.diskSpeed}MB/s`
        ],
        LogPrefix.Legendary
      )

      sendProgressUpdate(this.deps, {
        appName: this.appName,
        runner: 'legendary',
        status: action,
        progress: progress
      })

      // reset
      this.tmpProgress = this.defaultTmpProgres()
    }
  }

  /**
   * Holds the app name's controller in the abort registry for as long as a Rust install or update runs. The run's own abort
   * table is Rust's (`callAbortController` forwards the id to it), but the stall watchdog and the queue's terminal-error branch
   * ask the registry `has(appName)` before they abort, and a Rust run registers nothing there: without this entry a stalled
   * install would only be warned about, never ended.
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
   * Update game.
   * Does NOT check for online connectivity.
   *
   * Runs in Rust (91-20, D-12): the status messages, the install info, the argv, the progress parse and the log writer
   * are `gamelib-legendary`'s `update`. A rejected call rejects the update (no TypeScript fallback, D-13).
   */
  async update(): Promise<{ status: 'done' | 'error' }> {
    const answer = legendaryFlowAnswer.parse(
      await this.withAbortRegistered(() =>
        legendaryUpdate(this.deps, { appName: this.appName })
      )
    )
    return { status: answer.status === 'error' ? 'error' : 'done' }
  }

  /**
   * Adds a desktop shortcut to $HOME/Desktop and to /usr/share/applications
   * so that the game can be opened from the start menu and the desktop folder.
   * Both can be disabled with addDesktopShortcuts and addStartMenuShortcuts
   * @async
   * @public
   */
  async addShortcuts(fromMenu?: boolean) {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  /**
   * Removes a desktop shortcut from $HOME/Desktop and to $HOME/.local/share/applications
   * @async
   * @public
   */
  async removeShortcuts() {
    await removeShortcutsUtil(this.deps, this)
  }

  /**
   * Install game.
   * Does NOT check for online connectivity.
   *
   * Runs in Rust (91-20, D-12): the install info, the argv, the progress parse, the out-of-memory retry and the EA and
   * Ubisoft launcher installs are `gamelib-legendary`'s `install`. What stays here is what acts on TS-owned state after a
   * `done` (`install-post-steps-run-in-ts`, until 91.1): the shortcuts and, on macOS for a Mac install, the installed
   * list refresh and the arch check. A rejected call rejects the install (no TypeScript fallback, D-13).
   */
  async install({ path, sdlList, platformToInstall }: InstallArgs): Promise<{
    status: 'done' | 'error' | 'abort'
    error?: string
  }> {
    const gameInfo = this.getGameInfo()
    const answer = legendaryFlowAnswer.parse(
      await this.withAbortRegistered(() =>
        legendaryInstall(this.deps, {
          appName: this.appName,
          path,
          sdlList,
          platformToInstall
        })
      )
    )
    if (answer.status === 'abort') return { status: 'abort' }
    if (answer.status === 'error') {
      return answer.error === undefined
        ? { status: 'error' }
        : { status: 'error', error: answer.error }
    }
    // A third-party launcher title (EA App, Ubisoft Connect) is recorded by Rust and has no shortcut or arch check.
    if (gameInfo.thirdPartyManagedApp) return { status: 'done' }

    void this.addShortcuts().catch((error) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Legendary
      )
    )

    if (isMac && LegendaryPlatform.parse(platformToInstall) === 'Mac') {
      this.deps.libraryManagers.legendary.refreshInstalled()
      const installed = this.deps.libraryManagers.legendary.getGameInfo(
        this.appName,
        true
      )?.install
      const installPath = installed?.install_path
      if (installPath) {
        // Fire-and-forget: never delays the done status (quick 261029-t39).
        // library.ts is imported lazily: it imports this module.
        void import('./library').then(({ applyLegendaryMacArch }) =>
          checkInstalledMacArch({
            deps: this.deps,
            runner: 'legendary',
            appName: this.appName,
            installPath,
            executable: installed?.executable,
            title: gameInfo.title,
            apply: (appName, verdict) =>
              applyLegendaryMacArch(this.deps, appName, verdict),
            prompt: true
          })
        )
      }
    }

    return { status: 'done' }
  }

  async uninstall(): Promise<ExecResult> {
    const gameInfo = this.getGameInfo()
    if (gameInfo.thirdPartyManagedApp) {
      await thirdParty.removeInstalledGame(this.deps.paths, this.appName)
      return { stdout: '', stderr: '' }
    }

    const command: LegendaryCommand = {
      subcommand: 'uninstall',
      appName: this.appName,
      '-y': true
    }

    const res = await this.deps.libraryManagers.legendary.runRunnerCommand(
      command,
      {
        abortId: this.appName,
        logMessagePrefix: `Uninstalling ${this.appName}`
      }
    )

    if (res.error) {
      logError(
        ['Failed to uninstall', `${this.appName}:`, res.error],
        LogPrefix.Legendary
      )
    } else if (!res.abort) {
      this.deps.libraryManagers.legendary.installState(this.appName, false)
      await removeShortcutsUtil(this.deps, this)
      await removeNonSteamGame(this.deps, this)
    }
    this.deps.sendFrontendMessage('refreshLibrary', 'legendary')
    return res
  }

  /**
   * Repair game.
   * Does NOT check for online connectivity.
   */
  async repair(): Promise<ExecResult> {
    const { maxWorkers, downloadNoHttps } = this.deps.config.getSettings()

    const command: LegendaryCommand = {
      subcommand: 'repair',
      appName: this.appName,
      '-y': true,
      '--skip-sdl': true
    }
    if (maxWorkers) command['--max-workers'] = PositiveInteger.parse(maxWorkers)
    if (downloadNoHttps) command['--no-https'] = true

    const repairLogWriter = await createGameLogWriter(
      this.appName,
      'legendary',
      'repair',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.legendary.runRunnerCommand(
      command,
      {
        abortId: this.appName,
        logWriters: [repairLogWriter],
        logMessagePrefix: `Repairing ${this.appName}`
      }
    )

    if (res.error) {
      logError(
        ['Failed to repair', `${this.appName}:`, res.error],
        LogPrefix.Legendary
      )
    }
    return res
  }

  async importGame(
    folderPath: string,
    platform: InstallPlatform
  ): Promise<ExecResult> {
    const command: LegendaryCommand = {
      subcommand: 'import',
      appName: this.appName,
      installationDirectory: Path.parse(folderPath),
      '--with-dlcs': true,
      '--platform': LegendaryPlatform.parse(platform)
    }

    logInfo(`Importing ${this.appName}.`, LogPrefix.Legendary)

    const logWriter = await createGameLogWriter(
      this.appName,
      'legendary',
      'import',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.legendary.runRunnerCommand(
      command,
      {
        abortId: this.appName,
        logWriters: [logWriter]
      }
    )
    void this.addShortcuts().catch((error) =>
      logWarning(
        ['Could not add shortcuts for', this.appName, error],
        LogPrefix.Legendary
      )
    )
    const errorMatch = res.stderr.match(/^.*ERROR:.*$/gm)?.join('') ?? ''
    res.error = (res.error ?? '') + errorMatch
    if (res.error) {
      logError(
        ['Failed to import', `${this.appName}:`, res.error],
        LogPrefix.Legendary
      )
    }
    return res
  }

  /**
   * Sync saves.
   * Does NOT check for online connectivity.
   */
  async syncSaves(arg: string, path: string): Promise<string> {
    if (!path) {
      logError(
        'No path provided for SavesSync, check your settings!',
        LogPrefix.Legendary
      )
      return 'No path provided.'
    }

    const command: LegendaryCommand = {
      subcommand: 'sync-saves',
      appName: this.appName,
      [arg]: true,
      '--save-path': Path.parse(path),
      '-y': true
    }

    let fullOutput = ''
    const res = await this.deps.libraryManagers.legendary.runRunnerCommand(
      command,
      {
        abortId: this.appName,
        logMessagePrefix: `Syncing saves for ${this.getGameInfo().title}`,
        onOutput: (output) => (fullOutput += output)
      }
    )

    if (res.error) {
      logError(
        ['Failed to sync saves for', `${this.appName}:`, res.error],
        LogPrefix.Legendary
      )
    }
    return fullOutput
  }

  async launch(
    logWriter: LogWriter,
    launchArguments?: LaunchOption,
    args: string[] = [],
    skipVersionCheck = false
  ): Promise<boolean> {
    const gameSettings = await launchSettingsFor(
      this.deps,
      engineKeyFor(this.getGameInfo().runner, this.appName),
      await this.getSettings()
    )
    const gameInfo = this.getGameInfo()

    const {
      success: launchPrepSuccess,
      failureReason: launchPrepFailReason,
      mangoHudCommand,
      gameModeBin,
      gameScopeCommand,
      offlineMode
    } = await this.deps.launcher.prepareLaunch(
      gameSettings,
      logWriter,
      gameInfo
    )
    if (!launchPrepSuccess) {
      logWriter.logError(['Launch aborted:', launchPrepFailReason])
      showDialogBoxModalAuto(this.deps, {
        title: t('box.error.launchAborted', 'Launch aborted'),
        message: launchPrepFailReason!,
        type: 'ERROR'
      })
      return false
    }

    const languageCode =
      gameSettings.language ||
      this.deps.stores.kvs.configStore.get('language', '')

    let commandEnv = {
      ...process.env,
      ...(await this.deps.launcher.setupWrapperEnvVars({
        appName: this.appName,
        appRunner: 'legendary'
      })),
      ...(await this.deps.launcher.setupEnvVars(
        gameSettings,
        gameInfo.install.install_path
      )),
      ...(await this.deps.launcher.getKnownFixesEnvVariables(
        this.appName,
        'legendary'
      ))
    }

    // Use the wrapper EXE to launch games.
    if (
      ![undefined, '0', 'false'].includes(commandEnv['USE_FAKE_EPIC_EXE']) &&
      existsSync(this.deps.paths.fakeEpicExePath)
    ) {
      if (isWindows) {
        commandEnv['LEGENDARY_WRAPPER_EXE'] = this.deps.paths.fakeEpicExePath
      } else {
        // on linux and mac, we copy the fake exe
        const fakeExeWinPath = 'C:\\windows\\command\\EpicGamesLauncher.exe'
        const fakeEpicExePathInPrefix =
          await this.deps.commandRunner.getWinePath({
            path: fakeExeWinPath,
            gameSettings,
            variant: 'unix'
          })

        // we copy the file inside the prefix to avoid permission issues
        if (!existsSync(fakeEpicExePathInPrefix))
          copyFileSync(this.deps.paths.fakeEpicExePath, fakeEpicExePathInPrefix)
        commandEnv['LEGENDARY_WRAPPER_EXE'] = fakeExeWinPath
      }
    }

    const wrappers = await this.deps.launcher.setupWrappers(
      gameSettings,
      mangoHudCommand,
      gameModeBin,
      gameScopeCommand
    )

    let wineFlags: AllowedWineFlags = wrappers.length
      ? { '--wrapper': NonEmptyString.parse(shlex.join(wrappers)) }
      : {}

    if (!this.isNative()) {
      // -> We're using Wine/Proton on Linux or CX on Mac
      const {
        success: wineLaunchPrepSuccess,
        failureReason: wineLaunchPrepFailReason,
        envVars: wineEnvVars
      } = await this.deps.launcher.prepareWineLaunch(this, logWriter)
      if (!wineLaunchPrepSuccess) {
        logWriter.logError(['Launch aborted:', wineLaunchPrepFailReason])
        if (wineLaunchPrepFailReason) {
          showDialogBoxModalAuto(this.deps, {
            title: t('box.error.launchAborted', 'Launch aborted'),
            message: wineLaunchPrepFailReason,
            type: 'ERROR'
          })
        }
        return false
      }

      commandEnv = {
        ...commandEnv,
        ...wineEnvVars
      }

      if (await isUmuSupported(this.deps, gameSettings)) {
        const umuId = await resolveLaunchUmuId(
          this.deps,
          gameInfo.app_name,
          gameInfo.runner
        )
        if (umuId) {
          commandEnv['GAMEID'] = umuId
        }
      }

      wineFlags = await getWineFlags(
        this.deps,
        gameSettings,
        shlex.join(wrappers)
      )
    }

    const appNameToLaunch =
      launchArguments?.type === 'dlc'
        ? launchArguments.dlcAppName
        : this.appName

    const launchArgumentArgs =
      launchArguments &&
      (launchArguments.type === undefined || launchArguments.type === 'basic')
        ? launchArguments.parameters
        : undefined

    // Known-fix launchArgs / exeOverride (quick 261029-mbl).
    const knownFix = await settleKnownFixLaunchOverrides(
      this.appName,
      readKnownFixLaunchOverrides(
        this.deps,
        this.appName,
        'legendary',
        gameInfo.install.install_path
      )
    )
    const command: LegendaryCommand = {
      subcommand: 'launch',
      appName: LegendaryAppName.parse(appNameToLaunch),
      ...legendaryLaunchArgumentFields({
        args,
        launchArgumentArgs,
        launcherArgs: gameSettings.launcherArgs,
        knownFixLaunchArgs: knownFix.launchArgs
      }),
      ...wineFlags
    }
    if (skipVersionCheck) command['--skip-version-check'] = true
    if (languageCode) command['--language'] = NonEmptyString.parse(languageCode)
    if (launchArguments?.type === 'altExe')
      command['--override-exe'] = launchArguments.executable
    else if (gameSettings.targetExe)
      command['--override-exe'] = Path.parse(gameSettings.targetExe)
    else if (knownFix.exeOverride)
      command['--override-exe'] = Path.parse(knownFix.exeOverride)
    if (offlineMode) command['--offline'] = true
    if (isCLINoGui) command['--skip-version-check'] = true
    if (gameInfo.isEAManaged) command['--origin'] = true
    if (gameInfo.isUbisoftManaged) command['--ubisoft'] = true

    sendGameStatusUpdate(this.deps, {
      appName: this.appName,
      runner: 'legendary',
      status: 'playing'
    })

    // Quick 261111-8b5: onOutput makes this run non-joinable in callRunner
    // (WR-01), which is safe because launcher.ts single-flights launches
    // (WR-03). The capture is bounded and its text is never logged.
    const launchOutput = createBoundedOutputCapture(LEGENDARY_LAUNCH_OUTPUT_CAP)
    const { error, abort } =
      await this.deps.libraryManagers.legendary.runRunnerCommand(command, {
        abortId: this.appName,
        env: commandEnv,
        wrappers: wrappers,
        logMessagePrefix: `Launching ${gameInfo.title}`,
        logWriters: gameSettings.verboseLogs ? [logWriter] : [],
        onOutput: (chunk) => launchOutput.onOutput(chunk),
        // D-05: the game outlives GameLib's helpers, so Rust spawns it as a Game-class process.
        spawnClass: 'game'
      })

    const loginFailure = classifyLegendaryLaunchFailure({
      output: launchOutput.text(),
      errored: Boolean(error),
      aborted: Boolean(abort)
    })
    if (loginFailure) {
      logWriter.logError([
        'Launch failed: Epic sign-in failed (',
        loginFailure,
        ')'
      ])
      showDialogBoxModalAuto(
        this.deps,
        legendaryLaunchFailureDialog(loginFailure, gameInfo.title)
      )
    }

    return !error
  }

  isNative(): boolean {
    const gameInfo = this.getGameInfo()

    if (isWindows) {
      return true
    }

    if (isMac && gameInfo?.install?.platform === 'Mac') {
      return true
    }

    return false
  }

  async forceUninstall() {
    // Modify Legendary installed.json file:
    try {
      await this.deps.libraryManagers.legendary.runRunnerCommand(
        {
          subcommand: 'uninstall',
          appName: this.appName,
          '-y': true,
          '--keep-files': true
        },
        {
          abortId: this.appName
        }
      )

      this.deps.sendFrontendMessage('refreshLibrary', 'legendary')
    } catch (error) {
      logError(
        [
          `Error reading ${deriveLegendaryPaths(this.deps.paths).legendaryInstalled}, could not complete operation:`,
          error
        ],
        LogPrefix.Legendary
      )
    }
  }

  // Could be removed if legendary handles SIGKILL and SIGTERM for us
  // which is send via AbortController
  async stop(stopWine = true) {
    // Phase 72 D-13, 88.2-22 (D-07): end the tracked legendary run for this app, not a name pattern, through the Rust registry
    // the launch spawn registered it in.
    await bestEffortTrackedKill(
      trackedKill(
        { requestRustInvoke: this.deps.requestRustInvoke },
        { runner: 'legendary', key: this.appName }
      ),
      LogPrefix.Legendary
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

  async isGameAvailable(): Promise<boolean> {
    const info = this.getGameInfo()
    if (!info.is_installed) return false
    if (info.install.install_path && existsSync(info.install.install_path))
      return true
    return false
  }
}
