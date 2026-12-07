import type { ManagerDeps } from 'backend/services/types'
import {
  ExecResult,
  ExtraInfo,
  GameInfo,
  GameSettings,
  InstallArgs,
  InstallProgress,
  LaunchOption
} from 'common/types'
import { Game, InstallResult } from 'common/types/game_manager'
import {
  LogPrefix,
  logDebug,
  logError,
  logInfo,
  logWarning,
  createGameLogWriter
} from 'backend/logger'
import { existsSync } from 'graceful-fs'
import { showDialogBoxModalAuto } from 'backend/dialog/dialog'
import { t } from 'i18next'
import {
  getWineFlagsArray,
  isUmuSupported
} from 'backend/utils/compatibility_layers'
import shlex from 'shlex'
import { nileLaunchCommandParts } from '../runnerLaunchArgv'
import {
  moveOnUnix,
  moveOnWindows,
  sendGameStatusUpdate,
  sendProgressUpdate,
  shutdownWine
} from 'backend/utils'
import {
  addShortcuts as addShortcutsUtil,
  removeShortcuts as removeShortcutsUtil,
  removeNonSteamGame,
  type ShortcutResolverDeps
} from 'backend/humbleshortcuts/shortcuts'
import setup from './setup'
import { resolveLaunchUmuId } from 'backend/storeManagers/storeManagerCommon/umuGameId'
import { isWindows } from 'backend/constants/environment'

import { readKnownFixLaunchOverrides } from 'backend/launchrust/knownFixes'
import { trackedKill } from 'backend/launchrust/runner'
import { bestEffortTrackedKill } from 'backend/storeManagers/storeManagerCommon/bestEffortKill'
import { settleKnownFixLaunchOverrides } from 'backend/knownFixLaunchReply'
import type LogWriter from 'backend/logger/targetWriter'
import { engineKeyFor } from 'backend/enginewine/twin'
import { launchSettingsFor } from 'backend/launchEngineStep'

/**
 * An install whose Windows setup did not finish (a post-install program did not start or reported
 * an error, and the user chose Cancel) is not an installed game. Takes its entry back out of nile's
 * installed.json, reads the other installed games back (the removal clears the whole in-memory
 * map), drops the cached install info and refreshes the library. The downloaded files stay on
 * disk, so Install again runs the setup again (quick 261203-nwx, modelled on GOG's
 * withdrawInstallAfterSetupFailure).
 */
export function withdrawNileInstallAfterSetupFailure(
  deps: Pick<ManagerDeps, 'libraryManagers' | 'sendFrontendMessage'>,
  appName: string,
  title: string,
  blockingFailures: number
): { status: 'error'; error: string } {
  const library = deps.libraryManagers.nile
  library.removeFromInstalledConfig(appName)
  library.refreshInstalled()
  library.installState(appName, false)
  deps.sendFrontendMessage('refreshLibrary', 'nile')
  logWarning(
    [
      'Amazon setup did not finish for',
      title,
      `failedPrograms=${blockingFailures}`,
      'so it is not marked installed; its downloaded files were left in place'
    ],
    LogPrefix.Nile
  )
  return {
    status: 'error',
    error:
      'Amazon setup did not finish (a setup program did not start or reported an error)'
  }
}

export default class NileGameManager implements Game {
  private readonly id: string

  constructor(
    id: string,
    private readonly deps: ShortcutResolverDeps &
      Pick<
        ManagerDeps,
        | 'libraryManagers'
        | 'infoCaches'
        | 'onlineMonitor'
        | 'paths'
        | 'steamBottle'
        | 'steamLaunchRuntime'
        | 'launcher'
        | 'commandRunner'
        | 'spawnAsync'
        | 'aborts'
        | 'runner'
        | 'config'
        | 'dialogs'
        | 'appState'
        | 'notifications'
        | 'sendFrontendMessage'
        | 'gameConfigs'
        | 'appInfo'
        | 'appRuntime'
        | 'requestRustInvoke'
      > & {
        stores: Pick<ManagerDeps['stores'], 'kvs'>
      }
  ) {
    this.id = id
  }

  async getSettings(): Promise<GameSettings> {
    const gameConfig = this.deps.gameConfigs.get(this.id)
    return gameConfig.config || (await gameConfig.getSettings())
  }

  getGameInfo(): GameInfo {
    const info = this.deps.libraryManagers.nile.getGameInfo(this.id)
    if (!info) {
      logError(
        [
          'Could not get game info for',
          `${this.id},`,
          'returning empty object. Something is probably gonna go wrong soon'
        ],
        LogPrefix.Nile
      )
      return {
        app_name: '',
        runner: 'nile',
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

  async getExtraInfo(): Promise<ExtraInfo> {
    const info = this.getGameInfo()
    return {
      reqs: [],
      about: info?.description
        ? {
            description: info.description,
            shortDescription: info.description
          }
        : undefined,
      releaseDate: info?.extra?.releaseDate
    }
  }

  async importGame(folderPath: string): Promise<ExecResult> {
    const importLogWriter = await createGameLogWriter(
      this.id,
      'nile',
      'import',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.nile.runRunnerCommand(
      ['import', '--path', folderPath, this.id],
      {
        abortId: this.id,
        logWriters: [importLogWriter],
        logMessagePrefix: `Importing ${this.id}`
      }
    )

    if (res.abort) {
      return res
    }

    if (res.error) {
      logError(['Failed to import', `${this.id}:`, res.error], LogPrefix.Nile)
      return res
    }

    const errorMatch = res.stderr.match(/ERROR \[IMPORT]:\t(.*)/)
    if (errorMatch) {
      logError(
        ['Failed to import', `${this.id}:`, errorMatch[1]],
        LogPrefix.Nile
      )
      return {
        ...res,
        error: errorMatch[1]
      }
    }

    try {
      void this.addShortcuts().catch((error) =>
        logWarning(
          ['Could not add shortcuts for', this.id, error],
          LogPrefix.Nile
        )
      )
      this.deps.libraryManagers.nile.installState(this.id, true)
    } catch (error) {
      logError(['Failed to import', `${this.id}:`, error], LogPrefix.Nile)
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
  private tmpProgress: InstallProgress | undefined = undefined

  onInstallOrUpdateOutput(action: 'installing' | 'updating', data: string) {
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
        LogPrefix.Nile
      )

      sendProgressUpdate(this.deps, {
        appName: this.id,
        runner: 'nile',
        status: action,
        progress
      })

      // reset
      this.tmpProgress = this.defaultTmpProgress()
    }
  }

  async install({ path }: InstallArgs): Promise<InstallResult> {
    const { maxWorkers } = this.deps.config.getSettings()
    const workers = maxWorkers ? ['--max-workers', `${maxWorkers}`] : []

    const commandParts = ['install', '--base-path', path, ...workers, this.id]

    const onOutput = (data: string) => {
      this.onInstallOrUpdateOutput('installing', data)
    }

    const installLogWriter = await createGameLogWriter(
      this.id,
      'nile',
      'install',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.nile.runRunnerCommand(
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
      if (!res.error.includes('signal')) {
        logError(['Failed to install', this.id, res.error], LogPrefix.Nile)
      }
      return { status: 'error', error: res.error }
    }
    const metadata = this.deps.libraryManagers.nile.getInstallMetadata(this.id)

    if (isWindows) {
      const { blockingFailures } = await setup(
        this.deps,
        this.id,
        metadata?.path
      )
      if (blockingFailures > 0) {
        return withdrawNileInstallAfterSetupFailure(
          this.deps,
          this.id,
          this.getGameInfo().title ?? this.id,
          blockingFailures
        )
      }
    }

    // After the setup check, so a withdrawn install is never recorded as installed (90.3-11) and
    // creates no shortcut. installState also brings the library entry and the stored entry in step.
    this.deps.libraryManagers.nile.installState(this.id, true)
    void this.addShortcuts().catch((error) =>
      logWarning(
        ['Could not add shortcuts for', this.id, error],
        LogPrefix.Nile
      )
    )

    // Diagnostic for 90.3-10 (todo 23): where the installed state goes stale after an install.
    // The appName and one boolean only, no path or account detail.
    logInfo(
      [
        `install end for ${this.id}: library says installed=${
          this.deps.libraryManagers.nile.getGameInfo(this.id)?.is_installed ===
          true
        }`
      ],
      LogPrefix.Nile
    )

    return { status: 'done' }
  }

  isNative(): boolean {
    return isWindows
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

    const {
      success: launchPrepSuccess,
      failureReason: launchPrepFailReason,
      mangoHudCommand,
      gameModeBin,
      gameScopeCommand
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

    // nile 1.2.0's launch takes no executable option (quick 261128-r52, r52-D1): its own fuel.json
    // Main.Command runs. Every source of an override is ignored and logged once.
    const knownFix = await settleKnownFixLaunchOverrides(
      this.id,
      readKnownFixLaunchOverrides(
        this.deps,
        this.id,
        'nile',
        gameInfo.install.install_path
      )
    )
    const ignoredExeSources: string[] = []
    if (launchArguments?.type === 'altExe') {
      ignoredExeSources.push(
        `the link's alternative executable (${launchArguments.executable})`
      )
    }
    if (gameSettings.targetExe) {
      ignoredExeSources.push(
        `the Alternative executable setting (${gameSettings.targetExe})`
      )
    }
    if (knownFix.exeOverride) {
      ignoredExeSources.push(
        `the known fix's exeOverride (${knownFix.exeOverride})`
      )
    }
    if (ignoredExeSources.length) {
      void logWriter.logWarning(
        `Ignoring ${ignoredExeSources.join(' and ')}: nile cannot launch a different executable, so the game's own executable runs`
      )
    }

    let commandEnv = {
      ...process.env,
      ...(await this.deps.launcher.setupWrapperEnvVars({
        appName: this.id,
        appRunner: 'nile'
      })),
      ...(isWindows
        ? {}
        : await this.deps.launcher.setupEnvVars(
            gameSettings,
            gameInfo.install.install_path
          )),
      ...(await this.deps.launcher.getKnownFixesEnvVariables(this.id, 'nile'))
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

      wineFlag = [
        ...(await getWineFlagsArray(
          this.deps,
          gameSettings,
          shlex.join(wrappers)
        )),
        '--wine-prefix',
        gameSettings.winePrefix
      ]
    }

    const launchArgumentsArgs =
      launchArguments &&
      (launchArguments.type === undefined || launchArguments.type === 'basic')
        ? launchArguments.parameters
        : ''

    const commandParts = nileLaunchCommandParts({
      wineFlag,
      launchArgumentArgs: launchArgumentsArgs,
      launcherArgs: gameSettings.launcherArgs,
      knownFixLaunchArgs: knownFix.launchArgs,
      id: this.id,
      args
    })

    sendGameStatusUpdate(this.deps, {
      appName: this.id,
      runner: 'nile',
      status: 'playing'
    })

    const { error } = await this.deps.libraryManagers.nile.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        env: commandEnv,
        wrappers,
        logMessagePrefix: `Launching ${gameInfo.title}`,
        logWriters: [logWriter],
        // D-05: the game outlives GameLib's helpers, so Rust spawns it as a Game-class process.
        spawnClass: 'game'
      }
    )

    if (error) {
      logError(['Error launching game:', error], LogPrefix.Nile)
    }

    return !error
  }

  async moveInstall(newInstallPath: string): Promise<InstallResult> {
    const gameInfo = this.getGameInfo()
    logInfo(`Moving ${gameInfo.title} to ${newInstallPath}`, LogPrefix.Nile)

    const moveImpl = isWindows ? moveOnWindows : moveOnUnix
    const moveResult = await moveImpl(this.deps, newInstallPath, gameInfo)

    if (moveResult.status === 'error') {
      const { error } = moveResult
      logError(
        ['Error moving', gameInfo.title, 'to', newInstallPath, error],
        LogPrefix.Nile
      )
      return { status: 'error', error }
    }

    await this.deps.libraryManagers.nile.changeGameInstallPath(
      this.id,
      moveResult.installPath
    )
    return { status: 'done' }
  }

  async repair(): Promise<ExecResult> {
    const installInfo = this.getGameInfo()
    const { install_path } = installInfo.install ?? {}

    if (!install_path) {
      const error = `Could not find install path for ${this.id}`
      logError(error, LogPrefix.Nile)
      return {
        stderr: '',
        stdout: '',
        error
      }
    }

    logDebug([this.id, 'is installed at', install_path], LogPrefix.Nile)
    const repairLogWriter = await createGameLogWriter(
      this.id,
      'nile',
      'repair',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.nile.runRunnerCommand(
      ['verify', '--path', install_path, this.id],
      {
        abortId: this.id,
        logWriters: [repairLogWriter],
        logMessagePrefix: `Repairing ${this.id}`
      }
    )

    if (res.error) {
      logError(['Failed to repair', `${this.id}:`, res.error], LogPrefix.Nile)
    }

    return res
  }

  async syncSaves(): Promise<string> {
    // Amazon Games doesn't support cloud saves
    return ''
  }

  // FIXME: This doesn't respect the `RemoveArgs` passed to it
  async uninstall(): Promise<ExecResult> {
    const commandParts = ['uninstall', this.id]

    const res = await this.deps.libraryManagers.nile.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        logMessagePrefix: `Uninstalling ${this.id}`
      }
    )

    if (res.error) {
      logError(
        ['Failed to uninstall', `${this.id}:`, res.error],
        LogPrefix.Nile
      )
    } else if (!res.abort) {
      await removeShortcutsUtil(this.deps, this)
      await removeNonSteamGame(this.deps, this)
      this.deps.libraryManagers.nile.installState(this.id, false)
    }
    this.deps.sendFrontendMessage('refreshLibrary', 'nile')
    return res
  }

  async update(): Promise<InstallResult> {
    const { maxWorkers } = this.deps.config.getSettings()
    const workers = maxWorkers ? ['--max-workers', `${maxWorkers}`] : []

    const commandParts = ['update', ...workers, this.id]

    const onOutput = (data: string) => {
      this.onInstallOrUpdateOutput('updating', data)
    }

    const updateLogWriter = await createGameLogWriter(
      this.id,
      'nile',
      'update',
      {
        disableLogs: this.deps.config.getSettings().disableLogs,
        verboseLogs: false
      }
    )
    const res = await this.deps.libraryManagers.nile.runRunnerCommand(
      commandParts,
      {
        abortId: this.id,
        logWriters: [updateLogWriter],
        onOutput,
        logMessagePrefix: `Updating ${this.id}`
      }
    )

    if (res.abort) {
      return { status: 'abort' }
    }

    if (res.error) {
      if (!res.error.includes('signal')) {
        logError(['Failed to update', this.id, res.error], LogPrefix.Nile)
      }
      return { status: 'error', error: res.error }
    }

    sendGameStatusUpdate(this.deps, {
      appName: this.id,
      runner: 'nile',
      status: 'done'
    })

    return { status: 'done' }
  }

  async forceUninstall() {
    this.deps.libraryManagers.nile.removeFromInstalledConfig(this.id)
  }

  async stop(stopWine = true) {
    await bestEffortTrackedKill(
      trackedKill(
        { requestRustInvoke: this.deps.requestRustInvoke },
        { runner: 'nile', key: this.id }
      ),
      LogPrefix.Nile
    )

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
      resolve(
        Boolean(
          info?.is_installed &&
          info.install.install_path &&
          existsSync(info.install.install_path)
        )
      )
    })
  }
}
