import { parseGogdlProgress } from './resumeProgress'
import { installSaveLocations, planKeptSaves } from './keepSaves'
import type { KeptSavesPlan } from './keepSaves'
import { join } from 'path'
import {
  getFileSize,
  moveOnUnix,
  moveOnWindows,
  shutdownWine,
  sendProgressUpdate,
  sendGameStatusUpdate,
  getPathDiskSize,
  getCometBin,
  axiosClient
} from '../../utils'
import {
  ExtraInfo,
  GameSettings,
  ExecResult,
  InstallArgs,
  InstallProgress,
  LaunchOption
} from 'common/types'
import type {
  GogGameInfo,
  GogInstalledInfo,
  GOGImportData,
  GOGAchievement
} from 'common/types/gog'
import { existsSync, rmSync } from 'graceful-fs'
import {
  checkRemoval,
  firstBlockingItem,
  guardedRemoveTree
} from 'backend/safety/rustSafety'
import {
  collectKnownInstalls,
  knownInstallKey,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { pushRemovalRefusal } from 'backend/safety/refusal'
import type { SafetyRequest } from 'common/types/safety'
import { resolveGameTitle } from 'backend/utils/gameTitle'
import {
  logError,
  logInfo,
  LogPrefix,
  logWarning,
  createGameLogWriter,
  getRunnerLogWriter
} from 'backend/logger'
import { GOGUser } from './user'
import type { GOGManagerDeps } from './library'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil,
  removeNonSteamGame
} from 'backend/humbleshortcuts/shortcuts'
import setup, {
  announceDlcRemovalElevation,
  announceUninstallElevation,
  waitForPermissionNotice
} from './setup'
import {
  gogUninstallerSwitches,
  gogUninstallStep,
  runElevatedSteps
} from './windowsElevation'
import shlex from 'shlex'
import {
  GOGCloudSavesLocation,
  GogInstallPlatform,
  UserData
} from 'common/types/gog'
import { t } from 'i18next'
import { showDialogBoxModalAuto } from '../../dialog/dialog'
import { Game, RemoveArgs } from 'common/types/game_manager'
import {
  getWineFlagsArray,
  isUmuSupported
} from 'backend/utils/compatibility_layers'
import axios, { AxiosError, AxiosResponse } from 'axios'
import { readdir, readFile } from 'fs/promises'
import ini from 'ini'
import { getRequiredRedistList, updateRedist } from './redist'
import { resolveLaunchUmuId } from 'backend/storeManagers/storeManagerCommon/umuGameId'
import { deriveGogPaths } from './constants'
import { isLinux, isMac, isWindows } from 'backend/constants/environment'
import { checkInstalledMacArch } from 'backend/macArch/recovery'
import type { LongLivedHandle } from 'backend/process/types'

import { readKnownFixLaunchOverrides } from 'backend/launchrust/knownFixes'
import { askForceUninstall } from 'backend/launchrust/runner'
import { settleKnownFixLaunchOverrides } from 'backend/knownFixLaunchReply'
import type LogWriter from 'backend/logger/targetWriter'
import { engineKeyFor } from 'backend/enginewine/twin'
import { launchSettingsFor } from 'backend/launchEngineStep'

// comet's output is untrusted and may echo tokens; split/join because tokens
// can contain regex metacharacters.
function redactSecrets(text: string, secrets: readonly string[]): string {
  let out = text
  for (const secret of secrets) {
    if (secret) out = out.split(secret).join('<redacted>')
  }
  return out
}

/**
 * An install whose elevated setup launch failed is not an installed game: the redistributables
 * and the uninstaller never ran. Takes the installed record back out and reports the install as
 * failed. The downloaded files stay on disk, as a failed gogdl download leaves them, so Install
 * again re-runs the setup (quick 261129-21q).
 */
export function withdrawInstallAfterSetupFailure(
  deps: Pick<
    GOGManagerDeps,
    'stores' | 'libraryManagers' | 'sendFrontendMessage'
  >,
  appName: string,
  gameInfo: GogGameInfo,
  failedSteps: number
): { status: 'error'; error: string } {
  const installed = deps.stores.gog.installedGamesStore.get('installed', [])
  deps.stores.gog.installedGamesStore.set(
    'installed',
    installed.filter((entry) => entry.appName !== appName)
  )
  deps.libraryManagers.gog.refreshInstalled()
  gameInfo.is_installed = false
  gameInfo.install = { is_dlc: false }
  deps.sendFrontendMessage('pushGameToLibrary', gameInfo)
  logWarning(
    [
      'GOG setup did not run for',
      gameInfo.title,
      `failedLaunches=${failedSteps}`,
      'so it is not marked installed; its downloaded files were left in place'
    ],
    LogPrefix.Gog
  )
  return {
    status: 'error',
    error:
      'GOG setup did not run (the elevated launch failed or its Windows permission prompt was declined)'
  }
}

export default class GOGGame implements Game {
  private readonly id: string

  constructor(
    id: string,
    private readonly deps: GOGManagerDeps
  ) {
    this.id = id
  }

  private get gogPaths() {
    return deriveGogPaths(this.deps.paths)
  }

  async getExtraInfo(): Promise<ExtraInfo> {
    const gameInfo = this.getGameInfo()
    let targetPlatform: GogInstallPlatform = 'windows'

    if (isMac && gameInfo.is_mac_native) {
      targetPlatform = 'osx'
    } else if (isLinux && gameInfo.is_linux_native) {
      targetPlatform = 'linux'
    } else {
      targetPlatform = 'windows'
    }

    const reqs = await this.deps.libraryManagers.gog.createReqsArray(
      this.id,
      targetPlatform
    )
    const productInfo = await this.deps.libraryManagers.gog.getProductApi(
      this.id,
      ['changelog']
    )

    const gamesData = await this.deps.libraryManagers.gog.getGamesData(this.id)

    let gogStoreUrl = gamesData?._links?.store.href
    const releaseDate =
      gamesData?._embedded.product?.globalReleaseDate?.substring(0, 19)

    if (gogStoreUrl) {
      const storeUrl = new URL(gogStoreUrl)
      storeUrl.hostname = 'af.gog.com'
      storeUrl.searchParams.set('as', '1838482841')
      gogStoreUrl = storeUrl.toString()
    }

    const extra: ExtraInfo = {
      about: gameInfo.extra?.about,
      reqs,
      releaseDate,
      storeUrl: gogStoreUrl,
      changelog: productInfo?.data.changelog
    }
    return extra
  }

  async getAchievements(lang = 'en-US'): Promise<GOGAchievement[]> {
    const cached = this.deps.stores.gog.achievementStore.get(this.id)
    if (cached) return cached

    if (!GOGUser.isLoggedIn(this.deps)) return []
    const credentials = await GOGUser.getCredentials(this.deps)
    if (!credentials) return []
    const url = `https://gameplay.gog.com/clients/${this.id}/users/${credentials?.user_id}/achievements`

    const response: AxiosResponse | null = await axiosClient
      .get(url, {
        headers: {
          Authorization: `Bearer ${credentials.access_token}`,
          'X-Gog-Lc': lang
        }
      })
      .catch(() => {
        return null
      })

    if (!response?.data?.items) {
      return []
    }

    const achievements: GOGAchievement[] = response.data.items
    this.deps.stores.gog.achievementStore.set(this.id, achievements)

    return achievements
  }

  getGameInfo(): GogGameInfo {
    const info = this.deps.libraryManagers.gog.getGameInfo(this.id)
    if (!info) {
      logError(
        [
          'Could not get game info for',
          `${this.id},`,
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
    return info
  }

  async getSettings(): Promise<GameSettings> {
    return (
      this.deps.gameConfigs.get(this.id).config ||
      (await this.deps.gameConfigs.get(this.id).getSettings())
    )
  }

  async importGame(folderPath: string): Promise<ExecResult> {
    const res = await this.deps.libraryManagers.gog.runRunnerCommand(
      ['import', folderPath],
      {
        abortId: this.id,
        logMessagePrefix: `Importing ${this.id}`
      }
    )

    if (res.abort) {
      return res
    }

    if (res.error) {
      logError([`Failed to import ${this.id}:`, res.error], LogPrefix.Gog)
      return res
    }

    // 260907-ppy: `gogdl import <folderPath>` takes no app-id argument, so this
    // parse + identity check is the only place a mismatched folder can be caught.
    // Without it, the install record gets written for the FOLDER's product id
    // while the config/shortcuts/notification/log line all use `this.id`.
    let data: GOGImportData
    try {
      data = JSON.parse(res.stdout) as GOGImportData
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error)
      const message = `Failed to import ${this.id}: could not parse gogdl import output: ${reason}`
      logError([message], LogPrefix.Gog)
      return { ...res, error: message }
    }

    if (String(data.appName) !== String(this.id)) {
      const message = `Refusing to import: the chosen folder contains GOG product ${data.appName}, but the selected game is ${this.id}`
      logError([message], LogPrefix.Gog)
      return { ...res, error: message }
    }

    try {
      await this.deps.libraryManagers.gog.importGame(data, folderPath)
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error)
      const message = `Failed to import ${this.id}: ${reason}`
      logError([message], LogPrefix.Gog)
      return { ...res, error: message }
    }

    try {
      await this.addShortcuts()
    } catch (error) {
      // The game imported correctly -- a shortcut failure after that must not be
      // reported as a failed import. macOS shortcut/icon generation is broken for
      // every correct install too (see the split-out todo this quick task files
      // for item 5), so failing the import here would break the primary use case.
      logError(
        [`Imported ${this.id} but failed to add shortcuts:`, error],
        LogPrefix.Gog
      )
    }

    return res
  }

  private defaultTmpProgress = () => ({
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
    /* eslint-disable-next-line @typescript-eslint/no-unused-vars */
    totalDownloadSize = -1
  ) {
    if (!this.tmpProgress) {
      this.tmpProgress = this.defaultTmpProgress()
    }
    const progress = this.tmpProgress

    // parse log for percent
    if (!progress.percent) {
      const percentMatch = data.match(/Progress: (\d+\.\d+) /m)

      progress.percent = !Number.isNaN(Number(percentMatch?.at(1)))
        ? Number(percentMatch?.at(1))
        : undefined

      // gogdl reports a resumed download's percent against the remaining
      // bytes only; fold the bytes finished before the pause back in.
      const parsed = parseGogdlProgress(data)
      if (parsed && progress.percent !== undefined) {
        progress.percent =
          this.deps.gogRuntime.resumeBaselines.resumeAdjustedPercent(
            this.id,
            parsed
          )
      }
    }

    // parse log for eta
    if (progress.eta === '') {
      const etaMatch = data.match(/ETA: (\d\d:\d\d:\d\d)/m)
      progress.eta = etaMatch?.[1] ?? ''
    }

    // parse log for game download progress
    if (progress.bytes === '') {
      const bytesMatch = data.match(/Downloaded: (\S+) MiB/m)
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
        LogPrefix.Gog
      )

      sendProgressUpdate(this.deps, {
        appName: this.id,
        runner: 'gog',
        status: action,
        progress: progress
      })

      // reset
      this.tmpProgress = this.defaultTmpProgress()
    }
  }

  async install({
    path,
    installDlcs,
    platformToInstall,
    installLanguage,
    build,
    branch
  }: InstallArgs): Promise<{
    status: 'done' | 'error' | 'abort'
    error?: string
  }> {
    const { maxWorkers } = this.deps.config.getSettings()
    const workers = maxWorkers ? ['--max-workers', `${maxWorkers}`] : []
    const privateBranchPassword = this.deps.stores.gog.privateBranchesStore.get(
      this.id,
      ''
    )
    const withDlcs = installDlcs?.length
      ? ['--with-dlcs', '--dlcs', installDlcs.join(',')]
      : ['--skip-dlcs']

    const buildArgs = build ? ['--build', build] : []
    const branchArgs = branch ? ['--branch', branch] : []

    const credentials = await GOGUser.getCredentials(this.deps)

    if (!credentials) {
      logError(
        ['Failed to install', `${this.id}:`, 'No credentials'],
        LogPrefix.Gog
      )
      return { status: 'error' }
    }

    const installPlatform =
      platformToInstall === 'Mac'
        ? 'osx'
        : (platformToInstall.toLowerCase() as GogInstallPlatform)

    const commandParts: string[] = [
      'download',
      this.id,
      '--platform',
      installPlatform,
      '--path',
      path,
      '--support',
      join(this.gogPaths.gogSupportPath, this.id),
      ...withDlcs,
      '--lang',
      String(installLanguage),
      ...buildArgs,
      ...branchArgs,
      ...workers
    ]

    if (privateBranchPassword.length) {
      commandParts.push('--password', privateBranchPassword)
    }

    const onOutput = (data: string) => {
      this.onInstallOrUpdateOutput('installing', data)
    }

    const installLogWriter = await createGameLogWriter(
      this.id,
      'gog',
      'install',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.gog.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        logWriters: [installLogWriter],
        onOutput,
        logMessagePrefix: `Installing ${this.id}`
      }
    )

    if (res.abort) {
      return { status: 'abort' }
    }

    if (res.error) {
      logError(
        ['Failed to install GOG game ', `${this.id}:`, res.error],
        LogPrefix.Gog
      )
      this.deps.gogRuntime.resumeBaselines.clearResumeBaseline(this.id)
      return { status: 'error', error: res.error }
    }

    this.deps.gogRuntime.resumeBaselines.clearResumeBaseline(this.id)

    // Installation succeded
    // Save new game info to installed games store
    const installInfo = await this.deps.libraryManagers.gog.getInstallInfo(
      this.id,
      installPlatform,
      {
        branch,
        build
      }
    )
    if (installInfo === undefined) {
      logError('install info is undefined in GOG install', LogPrefix.Gog)
      return { status: 'error' }
    }
    const gameInfo = this.getGameInfo()
    const isLinuxNative = installPlatform === 'linux'
    const additionalInfo = isLinuxNative
      ? await this.deps.libraryManagers.gog.getLinuxInstallerInfo(this.id)
      : null

    if (
      gameInfo.folder_name === undefined ||
      gameInfo.folder_name.length === 0
    ) {
      logError('game info folder is undefined in GOG install', LogPrefix.Gog)
      return { status: 'error' }
    }

    const sizeOnDisk = await getPathDiskSize(join(path, gameInfo.folder_name))
    const install_path = join(path, gameInfo.folder_name)

    const installedData: GogInstalledInfo = {
      platform: installPlatform,
      executable: '',
      install_path,
      install_size: getFileSize(sizeOnDisk),
      is_dlc: false,
      version: additionalInfo
        ? additionalInfo.version
        : installInfo.game.version,
      appName: this.id,
      installedDLCs: installDlcs,
      language: installLanguage,
      versionEtag: isLinuxNative ? '' : installInfo.manifest.versionEtag,
      buildId: isLinuxNative ? '' : installInfo.game.buildId,
      pinnedVersion: !!build
    }
    const array = this.deps.stores.gog.installedGamesStore.get('installed', [])
    array.push(installedData)
    this.deps.stores.gog.installedGamesStore.set('installed', array)
    gameInfo.is_installed = true
    gameInfo.install = installedData
    this.deps.libraryManagers.gog.refreshInstalled()
    let failedElevatedSteps = 0
    if (isWindows) {
      logInfo(
        'Windows os, running setup instructions on install',
        LogPrefix.Gog
      )
      try {
        failedElevatedSteps = (await setup(this.deps, this.id, installedData))
          .failedElevatedSteps
      } catch (e) {
        logWarning(
          [
            `Failed to run setup instructions on install for ${gameInfo.title}`,
            'Error:',
            e
          ],
          LogPrefix.Gog
        )
      }
      if (failedElevatedSteps > 0) {
        return withdrawInstallAfterSetupFailure(
          this.deps,
          this.id,
          gameInfo,
          failedElevatedSteps
        )
      }
    } else if (isLinuxNative) {
      const installer = join(install_path, 'support/postinst.sh')
      if (existsSync(installer)) {
        logInfo(`Running ${installer}`, LogPrefix.Gog)
        await this.deps
          .spawnAsync(installer, [])
          .catch((err) =>
            logError(
              `Failed to run linux installer: ${installer} - ${err}`,
              LogPrefix.Gog
            )
          )
      }
    }
    void this.addShortcuts().catch((error) =>
      logWarning(['Could not add shortcuts for', this.id, error], LogPrefix.Gog)
    )
    if (isMac && installPlatform === 'osx') {
      // Fire-and-forget: never delays the done status (quick 261029-t39).
      // library.ts is imported lazily: it imports this module.
      void import('./library').then(({ applyGogMacArch }) =>
        checkInstalledMacArch({
          deps: this.deps,
          runner: 'gog',
          appName: this.id,
          installPath: install_path,
          title: gameInfo.title,
          apply: (appName, verdict) =>
            applyGogMacArch(this.deps, appName, verdict),
          prompt: true
        })
      )
    }
    return { status: 'done' }
  }

  isNative(): boolean {
    const gameInfo = this.getGameInfo()
    if (isWindows) {
      return true
    }

    if (isMac && gameInfo.install.platform === 'osx') {
      return true
    }

    if (isLinux && gameInfo.install.platform === 'linux') {
      return true
    }

    return false
  }

  async addShortcuts(fromMenu?: boolean) {
    await addShortcutsUtil(this.deps, this, fromMenu)
  }

  async removeShortcuts() {
    await removeShortcutsUtil(this.deps, this)
  }

  async launch(
    logWriter: LogWriter,
    launchArguments?: LaunchOption,
    args: string[] = []
  ): Promise<boolean> {
    const gameSettings = await launchSettingsFor(
      this.deps,
      engineKeyFor(this.getGameInfo().runner, this.id),
      await this.getSettings()
    )
    const gameInfo = this.getGameInfo()

    if (
      !gameInfo.install ||
      !gameInfo.install.install_path ||
      !gameInfo.install.platform
    ) {
      return false
    }

    if (!existsSync(gameInfo.install.install_path)) {
      // 88.2-22 (82 amendment): the folder-missing prompt is asked in Rust. Not awaited, as `errorHandler` was not.
      void askForceUninstall(
        { requestRustInvoke: this.deps.requestRustInvoke },
        { runner: 'gog', appName: this.id }
      )
      return false
    }

    const {
      success: launchPrepSuccess,
      failureReason: launchPrepFailReason,
      mangoHudCommand,
      gameScopeCommand,
      gameModeBin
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

    let exeOverrideFlag: string[] = []
    if (launchArguments?.type === 'altExe') {
      exeOverrideFlag = ['--override-exe', launchArguments.executable]
    } else if (gameSettings.targetExe) {
      exeOverrideFlag = ['--override-exe', gameSettings.targetExe]
    }

    // Known-fix launchArgs / exeOverride (quick 261029-mbl). Precedence:
    // altExe > user targetExe > known-fix exeOverride > default.
    const knownFix = await settleKnownFixLaunchOverrides(
      this.id,
      readKnownFixLaunchOverrides(
        this.deps,
        this.id,
        'gog',
        gameInfo.install.install_path
      )
    )
    if (knownFix.exeOverride) {
      if (exeOverrideFlag.length) {
        logInfo(
          `Known-fix exeOverride for ${this.id} not used, the user's executable setting wins`,
          LogPrefix.Gog
        )
      } else {
        exeOverrideFlag = ['--override-exe', knownFix.exeOverride]
      }
    }
    // gogdl forwards a literal `--` to the game, so the end-of-options marker
    // is unavailable; its launch options are all `--` long options (with
    // abbreviations allowed), so drop `--`-prefixed known-fix entries.
    const knownFixArgs = knownFix.launchArgs.filter((arg) => {
      if (arg.startsWith('--')) {
        logWarning(
          `Known-fix launchArgs entry '${arg}' for ${this.id} dropped, gogdl could read it as its own option`,
          LogPrefix.Gog
        )
        return false
      }
      return true
    })

    let commandEnv = {
      ...process.env,
      ...(await this.deps.launcher.setupWrapperEnvVars({
        appName: this.id,
        appRunner: 'gog'
      })),
      ...(isWindows
        ? {}
        : await this.deps.launcher.setupEnvVars(
            gameSettings,
            gameInfo.install.install_path
          )),
      ...(await this.deps.launcher.getKnownFixesEnvVariables(this.id, 'gog'))
    }

    const wrappers = await this.deps.launcher.setupWrappers(
      gameSettings,
      mangoHudCommand,
      gameModeBin,
      gameScopeCommand
    )

    let wineFlag: string[] = wrappers.length
      ? ['--wrapper', shlex.join(wrappers)]
      : []

    if (!this.isNative()) {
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

      wineFlag = await getWineFlagsArray(
        this.deps,
        gameSettings,
        shlex.join(wrappers)
      )
    }

    const launchArgumentsArgs =
      launchArguments &&
      (launchArguments.type === undefined || launchArguments.type === 'basic')
        ? launchArguments.parameters
        : ''

    const commandParts = [
      'launch',
      gameInfo.install.install_path,
      ...exeOverrideFlag,
      gameInfo.app_name === '1423049311' &&
      gameInfo.install.cyberpunk?.modsEnabled
        ? '1597316373'
        : gameInfo.app_name,
      ...wineFlag,
      '--platform',
      gameInfo.install.platform.toLowerCase(),
      ...shlex.split(launchArgumentsArgs),
      ...knownFixArgs,
      ...shlex.split(gameSettings.launcherArgs ?? ''),
      ...args
    ]

    if (gameInfo.install.cyberpunk?.modsEnabled) {
      const startFolder = join(
        gameInfo.install.install_path,
        'tools',
        'redmod',
        'bin'
      )

      if (existsSync(startFolder)) {
        const installDirectory = isWindows
          ? gameInfo.install.install_path
          : await this.deps.commandRunner.getWinePath({
              path: gameInfo.install.install_path,
              variant: 'win',
              gameSettings
            })

        const availableMods =
          await this.deps.libraryManagers.gog.getCyberpunkMods()
        const modsEnabledToLoad = gameInfo.install.cyberpunk.modsToLoad
        const modsAbleToLoad: string[] = []

        for (const mod of modsEnabledToLoad) {
          if (availableMods.includes(mod)) {
            modsAbleToLoad.push(mod)
          }
        }

        if (!modsEnabledToLoad.length && !!availableMods.length) {
          logWarning(
            'No mods selected to load, loading all in alphabetic order'
          )
          modsAbleToLoad.push(...availableMods)
        }

        const redModCommand = [
          'redMod.exe',
          'deploy',
          '-reportProgress',
          '-root',
          installDirectory,
          ...modsAbleToLoad.map((mod) => ['-mod', mod]).flat()
        ]

        let result: { stdout: string; stderr: string; code?: number | null } = {
          stdout: '',
          stderr: ''
        }
        if (isWindows) {
          const [bin, ...args] = redModCommand
          if (bin === undefined) {
            throw Error('redMod command is empty')
          }
          result = await this.deps.spawnAsync(bin, args, { cwd: startFolder })
        } else {
          result = await this.deps.commandRunner.runWineCommand({
            commandParts: redModCommand,
            wait: true,
            gameSettings,
            gameInstallPath: gameInfo.install.install_path,
            startFolder
          })
        }
        // log-secret-gate-exempt: stdout of the REDmod deploy command, not an auth command
        logInfo(result.stdout, { prefix: LogPrefix.Gog })
        logWriter.writeString(
          `\nMods deploy log:\n${result.stdout}\n\n${result.stderr}\n\n\n`
        )
        if (result.stderr.includes('deploy has succeeded')) {
          showDialogBoxModalAuto(this.deps, {
            title: 'Mod deploy failed',
            message: `Following logs are also available in game log\n\nredMod log:\n ${result.stdout}\n\n\n${result.stderr}`,
            type: 'ERROR'
          })
          return true
        }
        commandParts.push('--prefer-task', '0')
      } else {
        logError(['Unable to start modded game'], { prefix: LogPrefix.Gog })
      }
    }

    const userData: UserData | undefined =
      this.deps.stores.gog.configStore.get_nodefault('userData')

    sendGameStatusUpdate(this.deps, {
      appName: this.id,
      runner: 'gog',
      status: 'playing'
    })

    let comet: LongLivedHandle | undefined

    const cometLogWriter = getRunnerLogWriter('comet', {
      disableLogs: this.deps.config.getSettings().disableLogs
    })

    if (
      userData &&
      userData.username &&
      this.deps.config.getSettings().experimentalFeatures?.cometSupport !==
        false
    ) {
      // quick 261110-vdk: `--from-heroic` hard-codes Heroic's config dir, so
      // comet runs in token mode from the credentials GameLib already holds.
      const cometCredentials = await GOGUser.getCredentials(this.deps)
      if (
        !cometCredentials ||
        !cometCredentials.access_token ||
        !cometCredentials.refresh_token ||
        !cometCredentials.user_id
      ) {
        logWarning(
          'Comet not started: GOG credentials unavailable (offline or signed out); Galaxy features disabled for this session',
          LogPrefix.Gog
        )
      } else {
        const path = getCometBin(this.deps)
        const secrets = [
          cometCredentials.access_token,
          cometCredentials.refresh_token
        ]
        // Runner-tracked long-lived child: teardownAll() at quit and PID-kills
        // reach comet even while runRunnerCommand() below is still in flight.
        comet = this.deps.runner.spawnLongLived(
          join(path.dir, path.bin),
          [
            '--access-token',
            cometCredentials.access_token,
            '--refresh-token',
            cometCredentials.refresh_token,
            '--user-id',
            cometCredentials.user_id,
            '--username',
            userData.username,
            '--quit'
          ],
          {
            id: 'gog-comet',
            onStdout: (data: string) =>
              cometLogWriter.writeString(redactSecrets(data, secrets)),
            onStderr: (data: string) =>
              cometLogWriter.writeString(redactSecrets(data, secrets))
          }
        )
        logInfo(`Launching Comet!`, LogPrefix.Gog)
      }
    }

    const { error, abort } =
      await this.deps.libraryManagers.gog.runRunnerCommand(commandParts, {
        abortId: this.id,
        env: commandEnv,
        wrappers,
        logMessagePrefix: `Launching ${gameInfo.title}`,
        logWriters: [logWriter],
        // D-05: the game outlives GameLib's helpers, so Rust spawns it as a Game-class process.
        spawnClass: 'game'
      })

    if (comet) {
      logInfo(`Killing Comet!`, LogPrefix.Gog)
      comet.unregister()
      comet.kill()
    }

    if (abort) {
      return true
    }

    if (error) {
      logError(['Error launching game:', error], LogPrefix.Gog)
    }

    return !error
  }

  async moveInstall(
    newInstallPath: string
  ): Promise<{ status: 'done' } | { status: 'error'; error: string }> {
    const gameInfo = this.getGameInfo()
    // overlay census: install/metadata read (prefix location for the move), stored settings
    const gameConfig = await this.getSettings()
    logInfo(`Moving ${gameInfo.title} to ${newInstallPath}`, LogPrefix.Gog)

    const moveImpl = isWindows ? moveOnWindows : moveOnUnix
    const moveResult = await moveImpl(this.deps, newInstallPath, gameInfo)

    if (moveResult.status === 'error') {
      const { error } = moveResult
      logError(
        ['Error moving', gameInfo.title, 'to', newInstallPath, error],
        LogPrefix.Gog
      )

      return { status: 'error', error }
    }

    await this.deps.libraryManagers.gog.changeGameInstallPath(
      this.id,
      moveResult.installPath
    )
    if (
      gameInfo.install.platform === 'windows' &&
      (isWindows || existsSync(gameConfig.winePrefix))
    ) {
      await setup(this.deps, this.id, undefined, false)
    }
    return { status: 'done' }
  }

  /*
   * This proces verifies and repairs game files
   * verification step doesn't have progress, but download does
   */
  async repair(): Promise<ExecResult> {
    const { installPlatform, gameData, credentials, withDlcs, workers } =
      await this.getCommandParameters()

    if (!credentials) {
      return { stderr: 'Unable to repair game, no credentials', stdout: '' }
    }
    const privateBranchPassword = this.deps.stores.gog.privateBranchesStore.get(
      this.id,
      ''
    )

    // Most of the data provided here is discarded and read from manifest instead
    const commandParts = [
      'repair',
      this.id,
      '--platform',
      installPlatform!,
      '--path',
      gameData.install.install_path!,
      '--support',
      join(this.gogPaths.gogSupportPath, this.id),
      withDlcs,
      '--lang',
      gameData.install.language || 'en-US',
      '-b=' + gameData.install.buildId,
      ...workers
    ]

    if (privateBranchPassword.length) {
      commandParts.push('--password', privateBranchPassword)
    }

    const repairLogWriter = await createGameLogWriter(
      this.id,
      'gog',
      'repair',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.gog.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        logWriters: [repairLogWriter],
        logMessagePrefix: `Repairing ${this.id}`
      }
    )

    if (res.error) {
      logError(['Failed to repair', `${this.id}:`, res.error], LogPrefix.Gog)
    }

    return res
  }

  async syncSaves(
    arg: string,
    path: string,
    gogSaves?: GOGCloudSavesLocation[]
  ): Promise<string> {
    if (!gogSaves) {
      return 'Unable to sync saves, gogSaves is undefined'
    }

    const credentials = await GOGUser.getCredentials(this.deps)
    if (!credentials) {
      return 'Unable to sync saves, no credentials'
    }

    const gameInfo = this.getGameInfo()
    if (!gameInfo || !gameInfo.install.platform) {
      return 'Unable to sync saves, game info not found'
    }

    let fullOutput = ''

    for (const location of gogSaves) {
      const commandParts = [
        'save-sync',
        location.location,
        this.id,
        '--os',
        gameInfo.install.platform,
        '--ts',
        this.deps.stores.gog.syncStore.get(`${this.id}.${location.name}`, '0'),
        '--name',
        location.name,
        arg
      ]

      logInfo([`Syncing saves for ${gameInfo.title}`], LogPrefix.Gog)

      const res = await this.deps.libraryManagers.gog.runRunnerCommand(
        commandParts,
        {
          abortId: this.id,
          logMessagePrefix: `Syncing saves for ${gameInfo.title}`,
          onOutput: (output) => (fullOutput += output)
        }
      )

      if (res.error) {
        logError(
          ['Failed to sync saves for', `${this.id}`, `${res.error}`],
          LogPrefix.Gog
        )
      }
      if (res.stdout) {
        this.deps.stores.gog.syncStore.set(
          `${this.id}.${location.name}`,
          res.stdout.trim()
        )
      }
    }

    return fullOutput
  }

  /**
   * Phase 82 (D-10, D-16): the install folder and the support folder are checked together by the
   * Rust guard. Another store's known install inside either folder refuses naming that game.
   *
   * 261127-v8b: with a `around` plan (save folders kept inside the install folder) the install
   * target becomes one target per entry to delete, each under the canonical install folder as its
   * trust root. The pre-check passes no plan: the whole folder is checked before unins000.exe runs
   * (Phase 82 D-10).
   */
  private removalRequest(
    installPath: string,
    plan?: KeptSavesPlan
  ): SafetyRequest {
    const { gogSupportPath } = this.gogPaths
    const installTargets: SafetyRequest['targets'] =
      plan?.kind === 'around'
        ? plan.remove.map((path, index) => ({
            id: `install-${index}`,
            path,
            kind: 'game-install' as const,
            trustRoot: plan.root
          }))
        : [{ id: 'install', path: installPath, kind: 'game-install' }]
    return {
      targets: [
        ...installTargets,
        {
          id: 'support',
          path: join(gogSupportPath, this.id),
          kind: 'game-support',
          trustRoot: gogSupportPath
        }
      ],
      knownInstalls: collectKnownInstalls(this.deps, {
        runner: 'gog',
        appName: this.id
      }),
      selfKey: knownInstallKey('gog', this.id),
      protectedRoots: protectedRootsFor(this.deps)
    }
  }

  private pushRefusal(
    outcome: 'refused' | 'failed',
    reason: Parameters<typeof pushRemovalRefusal>[1]['reason'],
    otherKey?: string
  ) {
    const otherTitle = otherKey
      ? titleForKnownKey(this.deps, otherKey)
      : undefined
    pushRemovalRefusal(this.deps, {
      kind: 'uninstall',
      outcome,
      reason,
      title: resolveGameTitle(this.deps.libraryManagers, 'gog', this.id),
      appName: this.id,
      runner: 'gog',
      ...(otherTitle ? { otherTitle } : {})
    })
  }

  async uninstall({ shouldRemovePrefix }: RemoveArgs): Promise<ExecResult> {
    const installed = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )
    const index = installed.findIndex((game) => game.appName === this.id)
    const entry = installed[index]
    if (index === -1 || !entry) {
      throw Error("Game isn't installed")
    }

    // D-10: check BEFORE the installed list is touched and before unins000.exe runs. A refusal
    // leaves the store, the files and the support folder exactly as they were, so clicking
    // Uninstall again re-runs the same checks.
    const request = this.removalRequest(entry.install_path)
    const check = await checkRemoval(this.deps, request)
    if (check.overall !== 'yes') {
      const blocking = firstBlockingItem(check)
      this.pushRefusal(
        'refused',
        blocking?.reason ?? 'bad-reply',
        blocking?.otherKey
      )
      return {
        stdout: '',
        stderr: blocking?.reason ?? 'bad-reply',
        refused: true
      }
    }

    // A copy: the store's array is only replaced once the delete has succeeded.
    const array = [...installed]
    const [object] = array.splice(index, 1)
    if (!object) {
      throw Error("Game isn't installed")
    }
    logInfo(['Removing', object.install_path], LogPrefix.Gog)
    // Run unins000.exe /verysilent /dir=Z:/path/to/game
    const uninstallerPath = join(object.install_path, 'unins000.exe')

    const res: ExecResult = { stdout: '', stderr: '' }
    // Also supplies the stored save folders that uninstall keeps (261127-v8b).
    // overlay census: install/metadata read (uninstall path translation), stored settings
    const gameSettings = await this.getSettings()
    if (existsSync(uninstallerPath)) {
      const installDirectory = isWindows
        ? object.install_path
        : await this.deps.commandRunner.getWinePath({
            path: object.install_path,
            gameSettings
          })

      const switches = gogUninstallerSwitches(this.id)
      const command = [uninstallerPath, ...switches]

      logInfo(
        [
          'Executing uninstall command',
          isWindows
            ? [uninstallerPath, ...switches, `/dir=${installDirectory}`].join(
                ' '
              )
            : command.join(' ')
        ],
        LogPrefix.Gog
      )

      if (!isWindows) {
        if (existsSync(gameSettings.winePrefix) && !shouldRemovePrefix) {
          await this.deps.commandRunner.runWineCommand({
            gameSettings,
            commandParts: command,
            wait: true
          })
        }
      } else {
        // Elevation stays (quick 261120-uzn). No GOG unins000.exe was available to read its
        // manifest, and either outcome of dropping it is no gain: launched without elevation the
        // uninstaller would self-elevate (the same single prompt) or run unelevated and leave
        // the machine-wide registry entries that the elevated setup step wrote orphaned while
        // the files are deleted anyway.
        // 261205-bgm: the 2026-12-04 live check saw this prompt name Windows PowerShell (the
        // condition 261204-bjw D-E set), so a notice naming the game goes out first and gets the
        // setup notice's lead.
        const noticeTitle = resolveGameTitle(
          this.deps.libraryManagers,
          'gog',
          this.id
        )
        if (announceUninstallElevation(this.deps, noticeTitle)) {
          await waitForPermissionNotice(this.deps)
        }
        await runElevatedSteps(this.deps, [
          gogUninstallStep(uninstallerPath, this.id, installDirectory)
        ])
      }
    }
    // 261127-v8b: unins000.exe /KEEPSAVES keeps saves, and the delete below must not undo that for
    // a save folder inside the install folder.
    const plan = planKeptSaves(object.install_path, [
      ...(gameSettings.gogSaves ?? []),
      ...installSaveLocations(
        object.install_path,
        this.getGameInfo().gog_save_location ?? []
      )
    ])
    if (plan.kind === 'unreadable') {
      logWarning(
        [
          'Could not list a folder on the way to a save folder, so nothing more was deleted from',
          object.install_path
        ],
        LogPrefix.Gog
      )
      this.pushRefusal('failed', 'canonicalize-failed')
      return { stdout: '', stderr: 'canonicalize-failed', failed: true }
    }
    if (plan.kind === 'whole-tree' && plan.rootSave) {
      logWarning(
        [
          'A save location is the install folder itself and cannot be kept apart from the game files:',
          object.install_path
        ],
        LogPrefix.Gog
      )
    }
    // One guarded delete over both folders. unins000.exe may already have removed files, so a
    // non-removed outcome is reported as failed, never as "nothing was deleted".
    const removed = await guardedRemoveTree(
      this.deps,
      this.removalRequest(object.install_path, plan)
    )
    if (removed.outcome !== 'removed') {
      this.pushRefusal(
        'failed',
        removed.reason ?? 'bad-reply',
        removed.otherKey
      )
      return {
        stdout: '',
        stderr: removed.reason ?? 'bad-reply',
        failed: true
      }
    }
    if (plan.kind === 'around') {
      logInfo(
        [
          `Kept ${plan.kept.length} save folder(s) inside the install folder:`,
          plan.kept.join(', ')
        ],
        LogPrefix.Gog
      )
    }
    const manifestPath = join(
      this.gogPaths.gogdlConfigPath,
      'manifests',
      this.id
    )
    if (existsSync(manifestPath)) {
      rmSync(manifestPath) // Delete manifest so gogdl won't try to patch the not installed game
    }
    this.deps.stores.gog.installedGamesStore.set('installed', array)
    this.deps.libraryManagers.gog.refreshInstalled()
    const gameInfo = this.getGameInfo()
    gameInfo.is_installed = false
    gameInfo.install = { is_dlc: false }
    await removeShortcutsUtil(this.deps, this)
    this.deps.stores.gog.syncStore.delete(this.id)
    await removeNonSteamGame(this.deps, this)
    this.deps.sendFrontendMessage('pushGameToLibrary', gameInfo)
    return res
  }

  async update(updateOverwrites?: {
    build?: string
    branch?: string
    language?: string
    dlcs?: string[]
    dependencies?: string[]
    /** Auto-update flag; GOG never prompts here, so it is ignored. */
    unattended?: boolean
  }): Promise<{ status: 'done' | 'error' }> {
    // TODO: Implement GOG redist as a subclass of GOGGame & move this logic to it
    if (this.id === 'gog-redist') {
      const redist = await getRequiredRedistList(this.deps)
      if (updateOverwrites?.dependencies?.length) {
        for (const dep of updateOverwrites.dependencies) {
          if (!redist.includes(dep)) {
            redist.push(dep)
          }
        }
      }
      return updateRedist(this.deps, redist)
    }
    const {
      installPlatform,
      gameData,
      credentials,
      withDlcs,
      workers,
      dlcs,
      branch
    } = await this.getCommandParameters()
    if (!installPlatform || !credentials) {
      return { status: 'error' }
    }

    // overlay census: install/metadata read (update prefix check), stored settings
    const gameConfig = await this.getSettings()
    const installedDlcs = gameData.install.installedDLCs || []

    if (updateOverwrites?.dlcs) {
      const removedDlcs = installedDlcs.filter(
        (dlc) => !updateOverwrites.dlcs?.includes(dlc)
      )
      if (
        removedDlcs.length &&
        gameData.install.platform === 'windows' &&
        (isWindows || existsSync(gameConfig.winePrefix))
      ) {
        // Run uninstaller per DLC
        // Find uninstallers of dlcs we are looking for first
        const listOfFiles = await readdir(gameData.install.install_path!)
        const uninstallerIniList = listOfFiles.filter((file) =>
          file.match(/unins\d{3}\.ini/)
        )

        for (const uninstallerFile of uninstallerIniList) {
          // Parse ini and find all uninstallers we need
          const rawData = await readFile(
            join(gameData.install.install_path!, uninstallerFile),
            { encoding: 'utf8' }
          )
          const parsedData = ini.parse(rawData)
          const productId = parsedData['InstallSettings']['productID']
          if (removedDlcs.includes(productId)) {
            // Run uninstall on DLC
            const uninstallExeFile = uninstallerFile.replace('ini', 'exe')
            if (isWindows) {
              // 261205-bgm (D-04): each DLC uninstaller is its own prompt, so each gets the notice
              // and its lead.
              const noticeTitle = resolveGameTitle(
                this.deps.libraryManagers,
                'gog',
                this.id
              )
              if (announceDlcRemovalElevation(this.deps, noticeTitle)) {
                await waitForPermissionNotice(this.deps)
              }
              await runElevatedSteps(this.deps, [
                {
                  filePath: uninstallExeFile,
                  args: gogUninstallerSwitches(productId),
                  workingDirectory: gameData.install.install_path!
                }
              ])
            } else {
              await this.deps.commandRunner.runWineCommand({
                gameSettings: gameConfig,
                protonVerb: 'run',
                commandParts: [
                  uninstallExeFile,
                  ...gogUninstallerSwitches(productId)
                ],
                startFolder: gameData.install.install_path!
              })
            }
          }
        }
      }
    }

    const privateBranchPassword = this.deps.stores.gog.privateBranchesStore.get(
      this.id,
      ''
    )

    const overwrittenBuild: string[] = updateOverwrites?.build
      ? ['--build', updateOverwrites.build]
      : []

    const overwrittenBranch: string[] = updateOverwrites?.branch
      ? ['--branch', updateOverwrites.branch]
      : branch

    const overwrittenLanguage: string =
      updateOverwrites?.language || gameData.install.language || 'en-US'

    const overwrittenDlcs: string[] = updateOverwrites?.dlcs?.length
      ? ['--dlcs', updateOverwrites.dlcs.join(',')]
      : dlcs

    const overwrittenWithDlcs: string = updateOverwrites?.dlcs
      ? updateOverwrites.dlcs.length
        ? '--with-dlcs'
        : '--skip-dlcs'
      : withDlcs

    const commandParts = [
      'update',
      this.id,
      '--platform',
      installPlatform,
      '--path',
      gameData.install.install_path!,
      '--support',
      join(this.gogPaths.gogSupportPath, this.id),
      overwrittenWithDlcs,
      '--lang',
      overwrittenLanguage,
      ...overwrittenDlcs,
      ...workers,
      ...overwrittenBuild,
      ...overwrittenBranch
    ]
    if (privateBranchPassword.length) {
      commandParts.push('--password', privateBranchPassword)
    }

    const onOutput = (data: string) => {
      this.onInstallOrUpdateOutput('updating', data)
    }

    const updateLogWriter = await createGameLogWriter(
      this.id,
      'gog',
      'update',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.gog.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        logWriters: [updateLogWriter],
        onOutput,
        logMessagePrefix: `Updating ${this.id}`
      }
    )

    if (res.abort) {
      return { status: 'done' }
    }

    if (res.error) {
      logError(['Failed to update', `${this.id}:`, res.error], LogPrefix.Gog)
      sendGameStatusUpdate(this.deps, {
        appName: this.id,
        runner: 'gog',
        status: 'done'
      })
      return { status: 'error' }
    }

    const installedArray = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )
    const gameIndex = installedArray.findIndex(
      (value) => this.id === value.appName
    )
    const gameObject = installedArray[gameIndex]
    if (!gameObject) {
      logError(
        ['Failed to update', `${this.id}:`, 'not found in installed store'],
        LogPrefix.Gog
      )
      sendGameStatusUpdate(this.deps, {
        appName: this.id,
        runner: 'gog',
        status: 'done'
      })
      return { status: 'error' }
    }

    if (gameData.install.platform !== 'linux') {
      const installInfo = await this.deps.libraryManagers.gog.getInstallInfo(
        this.id,
        gameData.install.platform ?? 'windows',
        {
          branch: updateOverwrites?.branch,
          build: updateOverwrites?.build
        }
      )
      // TODO: use installInfo.game.builds
      const { etag } = await this.deps.libraryManagers.gog.getMetaResponse(
        this.id,
        gameData.install.platform ?? 'windows',
        installInfo?.manifest.versionEtag
      )
      if (installInfo === undefined) return { status: 'error' }
      gameObject.buildId = installInfo.game.buildId
      gameObject.version = installInfo.game.version
      gameObject.branch = updateOverwrites?.branch
      gameObject.language = overwrittenLanguage
      gameObject.versionEtag = etag
    } else {
      const installerInfo =
        await this.deps.libraryManagers.gog.getLinuxInstallerInfo(this.id)
      if (!installerInfo) {
        return { status: 'error' }
      }
      gameObject.version = installerInfo.version
    }
    if (updateOverwrites?.dlcs) {
      gameObject.installedDLCs = updateOverwrites?.dlcs
    }
    const sizeOnDisk = await getPathDiskSize(join(gameObject.install_path))
    gameObject.install_size = getFileSize(sizeOnDisk)
    this.deps.stores.gog.installedGamesStore.set('installed', installedArray)
    this.deps.libraryManagers.gog.refreshInstalled()
    // overlay census: install/metadata read (prefix exists check), stored settings
    const gameSettings = await this.getSettings()
    // Simple check if wine prefix exists and setup can be performed because of an
    // update
    if (
      gameObject.platform === 'windows' &&
      (isWindows || existsSync(gameSettings.winePrefix))
    ) {
      await setup(this.deps, this.id, gameObject, false)
    } else if (gameObject.platform === 'linux') {
      const installer = join(gameObject.install_path, 'support/postinst.sh')
      if (existsSync(installer)) {
        logInfo(`Running ${installer}`, LogPrefix.Gog)
        await this.deps
          .spawnAsync(installer, [])
          .catch((err) =>
            logError(
              `Failed to run linux installer: ${installer} - ${err}`,
              LogPrefix.Gog
            )
          )
      }
    }
    sendGameStatusUpdate(this.deps, {
      appName: this.id,
      runner: 'gog',
      status: 'done'
    })
    gameData.install = gameObject
    this.deps.sendFrontendMessage('pushGameToLibrary', gameData)
    return { status: 'done' }
  }

  /**
   * Reads game installed data and returns proper parameters
   * Useful for Update and Repair
   */
  private async getCommandParameters() {
    const { maxWorkers } = this.deps.config.getSettings()
    const workers = maxWorkers ? ['--max-workers', `${maxWorkers}`] : []
    const gameData = this.getGameInfo()
    const credentials = await GOGUser.getCredentials(this.deps)

    const numberOfDLCs = gameData.install?.installedDLCs?.length || 0

    const withDlcs =
      gameData.install.installedWithDLCs || numberOfDLCs > 0
        ? '--with-dlcs'
        : '--skip-dlcs'

    const dlcs =
      gameData.install.installedDLCs && numberOfDLCs > 0
        ? ['--dlcs', gameData.install.installedDLCs.join(',')]
        : []

    const branch = gameData.install.branch
      ? ['--branch', gameData.install.branch]
      : []

    const installPlatform = gameData.install.platform

    return {
      withDlcs,
      workers,
      installPlatform,
      credentials,
      gameData,
      dlcs,
      branch
    }
  }

  async forceUninstall(): Promise<void> {
    const installed = this.deps.stores.gog.installedGamesStore.get(
      'installed',
      []
    )
    const newInstalled = installed.filter((g) => g.appName !== this.id)
    this.deps.stores.gog.installedGamesStore.set('installed', newInstalled)
    this.deps.libraryManagers.gog.refreshInstalled()
    this.deps.sendFrontendMessage('pushGameToLibrary', this.getGameInfo())
  }

  // GOGDL now handles the signal, this is no longer needed
  async stop(stopWine = true): Promise<void> {
    if (stopWine && !this.isNative()) {
      const gameSettings = await launchSettingsFor(
        this.deps,
        engineKeyFor(this.getGameInfo().runner, this.id),
        await this.getSettings()
      )
      await shutdownWine(this.deps, gameSettings)
    }
  }

  async isGameAvailable(): Promise<boolean> {
    return new Promise((resolve) => {
      const info = this.getGameInfo()
      if (info && info.is_installed) {
        if (
          info.install.install_path &&
          existsSync(info.install.install_path)
        ) {
          resolve(true)
        } else {
          resolve(false)
        }
      }
      resolve(false)
    })
  }

  async updateGOGPlaytime(startPlayingDate: Date, finishedPlayingDate: Date) {
    // Let server know about new session
    const sessionDate = Math.floor(startPlayingDate.getTime() / 1000) // In seconds
    const time = Math.floor(
      (finishedPlayingDate.getTime() - startPlayingDate.getTime()) / 1000 / 60
    ) // In minutes

    // It makes no sense to post 0 minutes of playtime
    if (time < 1) {
      return
    }

    const data = {
      session_date: sessionDate,
      time
    }
    const userData: UserData | undefined =
      this.deps.stores.gog.configStore.get_nodefault('userData')

    if (!userData) {
      logWarning(['Unable to post session, userData not present'], {
        prefix: LogPrefix.Gog
      })
      return
    }

    if (!this.deps.onlineMonitor.isOnline()) {
      logWarning(['App offline, unable to post new session at this time'], {
        prefix: LogPrefix.Gog
      })
      const alreadySetData = this.deps.stores.gog.playtimeSyncQueue.get(
        userData.galaxyUserId,
        []
      )
      alreadySetData.push({ ...data, appName: this.id })
      this.deps.stores.gog.playtimeSyncQueue.set(
        userData.galaxyUserId,
        alreadySetData
      )
      this.deps.onlineMonitor.runOnceWhenOnline(() =>
        this.deps.libraryManagers.gog.syncQueuedPlaytime()
      )
      return
    }

    const response = await this.deps.libraryManagers.gog
      .postPlaytimeSession({
        ...data,
        appName: this.id
      })
      .catch(() => null)

    if (!response || response.status !== 201) {
      logError('Failed to post session', { prefix: LogPrefix.Gog })
      const alreadySetData = this.deps.stores.gog.playtimeSyncQueue.get(
        userData.galaxyUserId,
        []
      )
      alreadySetData.push({ ...data, appName: this.id })
      this.deps.stores.gog.playtimeSyncQueue.set(
        userData.galaxyUserId,
        alreadySetData
      )
      return
    }

    logInfo('Posted session to gameplay.gog.com', { prefix: LogPrefix.Gog })
  }

  async getGOGPlaytime(): Promise<number | undefined> {
    if (!this.deps.onlineMonitor.isOnline()) {
      return
    }
    const credentials = await GOGUser.getCredentials(this.deps)
    const userData: UserData | undefined =
      this.deps.stores.gog.configStore.get_nodefault('userData')

    if (!credentials || !userData) {
      return
    }
    const response = await axios
      .get(
        `https://gameplay.gog.com/games/${this.id}/users/${userData?.galaxyUserId}/sessions`,
        {
          headers: {
            Authorization: `Bearer ${credentials.access_token}`
          }
        }
      )
      .catch((e: AxiosError) => {
        // T-92-55: the status (the axios `code` when there was no response) only. The AxiosError snapshot
        // (`toJSON()`) carries the request config, whose Authorization header is the access token.
        logWarning(
          [
            'Failed attempt to get playtime of',
            this.id,
            e.response?.status ?? e.code
          ],
          { prefix: LogPrefix.Gog }
        )
        return null
      })

    return response?.data?.time_sum
  }

  getBranchPassword(): string {
    return this.deps.stores.gog.privateBranchesStore.get(this.id, '')
  }

  setBranchPassword(password: string): void {
    this.deps.stores.gog.privateBranchesStore.set(this.id, password)
  }
}
