import type { StatusUpdateDeps } from 'backend/appRuntime'
import {
  LogPrefix,
  logDebug,
  logError,
  logInfo,
  logWarning,
  getRunnerLogWriter
} from 'backend/logger'
import { sendGameStatusUpdate } from 'backend/utils'
import { checkWineBeforeLaunch } from 'backend/launchAdapters'
import { isWindows } from 'backend/constants/environment'
import type { GameSettings } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { FuelSchema } from 'common/types/nile'
import { endEngineLaunch } from 'backend/enginewine/launch'
import {
  launchSettingsFor,
  runLaunchEngineStep
} from 'backend/launchEngineStep'
import { t } from 'i18next'
import { runPostInstallActionsWithRetry } from './windowsPostInstall'
import { whileAwaitingUser } from 'backend/downloadmanager/installStallWatchdog'

type NileSetupDeps = StatusUpdateDeps &
  RustInvokeDeps &
  Pick<
    ManagerDeps,
    | 'libraryManagers'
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
    | 'gameConfigs'
    | 'dialogs'
    | 'appInfo'
    | 'appState'
    | 'notifications'
  > & { stores: Pick<ManagerDeps['stores'], 'kvs'> }

/**
 * What a setup run left unfinished (quick 261203-nwx). `blockingFailures` counts the Windows
 * post-install programs that did not start or reported an error; install() withdraws the game when
 * it is above 0. Every path that runs no Windows program resolves 0.
 */
export interface NileSetupResult {
  blockingFailures: number
}

const NO_FAILURES: NileSetupResult = Object.freeze({ blockingFailures: 0 })

/**
 * Asks what to do after a post-install program did not start or reported an error (quick
 * 261203-nwx): Try again, Install anyway or Cancel. Cancel is the safe answer, so Esc, closing the
 * dialog and a failed transport all land on it (`cancelId`), and so does any throw.
 */
export async function askNileSetupRetry(
  deps: Pick<NileSetupDeps, 'dialogs'>,
  title: string
): Promise<'retry' | 'keep' | 'cancel'> {
  try {
    const { response } = await deps.dialogs.showMessageBox({
      type: 'warning',
      title: t('gamelib:box.nile.setupFailed.title', "Setup didn't finish"),
      message: t(
        'gamelib:box.nile.setupFailed.message',
        "GameLib couldn't finish setting up {{title}}: one or more of its setup programs didn't start or reported an error, so the game may not run. If Windows asked for permission, choose Try again and then Yes. Install anyway finishes the install without them. Cancel stops the install and keeps the downloaded files, so installing it again runs the setup again.",
        // The native dialog shows plain text: the title must not be HTML-escaped.
        { title, interpolation: { escapeValue: false } }
      ),
      buttons: [
        t('gamelib:box.nile.setupFailed.retry', 'Try again'),
        t('gamelib:box.nile.setupFailed.keep', 'Install anyway'),
        t('gamelib:box.cancel', 'Cancel')
      ],
      defaultId: 0,
      // Cancel is the safe decline: Esc, closing the window and a failed dialog all resolve it.
      cancelId: 2
    })
    if (response === 0) return 'retry'
    if (response === 1) return 'keep'
    return 'cancel'
  } catch {
    return 'cancel'
  }
}

/**
 * Handles installing dependencies for games that include PostInstall scripts
 */
export default async function setup(
  deps: NileSetupDeps,
  appName: string,
  installedPath?: string
): Promise<NileSetupResult> {
  const gameInfo = deps.libraryManagers.nile.getGameInfo(appName)
  if (!gameInfo) {
    logError([`Could not find game info for ${appName}. Skipping setup`])
    return NO_FAILURES
  }

  const basePath = installedPath ?? gameInfo?.install.install_path
  if (!basePath) {
    logError([
      `Could not find install path for ${
        gameInfo?.title ?? appName
      }. Skipping setup`
    ])
    return NO_FAILURES
  }

  const fuel = deps.libraryManagers.nile.fetchFuelJSON(appName, basePath)
  if (!fuel) {
    logError(
      [
        'Cannot install dependencies for',
        gameInfo?.title ?? appName,
        'without a fuel.json'
      ],
      LogPrefix.Nile
    )
    return NO_FAILURES
  }

  if (!fuel.PostInstall.length) {
    logInfo(
      ['No PostInstall instructions for', gameInfo?.title ?? appName],
      LogPrefix.Nile
    )
    return NO_FAILURES
  }

  logWarning(
    'Running setup instructions, if you notice issues with launching a game, please report it on our Discord server',
    LogPrefix.Nile
  )

  const stored = deps.gameConfigs.get(appName).config
  if (isWindows) {
    return runNileSetup(
      deps,
      appName,
      gameInfo.title ?? appName,
      basePath,
      fuel.PostInstall,
      stored
    )
  }

  // Phase 61 (D-01, D-03, D-08): on macOS the setup runs on the engine the step selects, in the
  // game's own bottle. An engine-controlled setup skips checkWineBeforeLaunch: its self-heal would
  // persist a derived or fallback engine into wineVersion.
  const game = deps.libraryManagers.nile.getGame(appName)
  // The engine step is Rust's (87-52, D-01): the game's slice and stored settings go over as values.
  const info = game.getGameInfo()
  const step = await runLaunchEngineStep(deps, {
    runner: 'nile',
    appName,
    title: info.title,
    installPath: info.install?.install_path,
    platform: info.install?.platform,
    isNative: game.isNative(),
    settings: await game.getSettings(),
    offline: !deps.onlineMonitor.isOnline(),
    purpose: 'setup'
  })
  if (step.kind === 'refused') {
    logWarning(
      [
        'Setup: no usable engine for',
        gameInfo?.title ?? appName,
        'skipping setup'
      ],
      LogPrefix.Nile
    )
    return NO_FAILURES
  }
  if (step.kind === 'use') {
    try {
      return await runNileSetup(
        deps,
        appName,
        gameInfo.title ?? appName,
        basePath,
        fuel.PostInstall,
        await launchSettingsFor(deps, step.key, stored)
      )
    } finally {
      await endEngineLaunch(deps, step.key)
    }
  }

  const logWriter = getRunnerLogWriter('nile', {
    disableLogs: deps.config.getSettings().disableLogs
  })
  const isWineOkToLaunch = await checkWineBeforeLaunch(
    deps,
    gameInfo,
    stored,
    logWriter
  )
  if (!isWineOkToLaunch) {
    logError(
      ['Was not possible to run setup using', stored.wineVersion.name],
      LogPrefix.Nile
    )
    return NO_FAILURES
  }
  return runNileSetup(
    deps,
    appName,
    gameInfo.title ?? appName,
    basePath,
    fuel.PostInstall,
    stored
  )
}

/**
 * Runs the Windows post-install programs with their Try again / Install anyway / Cancel question
 * (quick 261205-cdu). Each program can raise its own UAC prompt, and the question waits on the user,
 * all inside the stall-watchdog-wrapped `install()`, so the whole run pauses the install stall
 * watchdog: a question left open past the no-progress window no longer fails the install.
 */
export async function runNileWindowsPostInstall(
  deps: Pick<NileSetupDeps, 'appRuntime' | 'spawnAsync' | 'dialogs'>,
  appName: string,
  title: string,
  basePath: string,
  postInstall: FuelSchema['PostInstall']
): Promise<NileSetupResult> {
  return whileAwaitingUser(deps, appName, async () => {
    const { blockingFailures } = await runPostInstallActionsWithRetry(
      deps,
      postInstall,
      basePath,
      () => askNileSetupRetry(deps, title)
    )
    return { blockingFailures }
  })
}

async function runNileSetup(
  deps: NileSetupDeps,
  appName: string,
  title: string,
  basePath: string,
  postInstall: FuelSchema['PostInstall'],
  gameSettings: GameSettings
): Promise<NileSetupResult> {
  // Make sure prefix is initialized correctly
  if (!isWindows) await deps.launcher.verifyWinePrefix(gameSettings)

  logDebug(['PostInstall:', postInstall], LogPrefix.Nile)

  sendGameStatusUpdate(deps, {
    appName,
    runner: 'nile',
    status: 'redist',
    context: 'AMAZON'
  })

  // Windows: each program is waited for and judged by its exit code, and a failure asks
  // Try again / Install anyway / Cancel (quick 261203-nwx).
  if (isWindows) {
    return runNileWindowsPostInstall(
      deps,
      appName,
      title,
      basePath,
      postInstall
    )
  }

  // Actual setup logic
  for (const action of postInstall) {
    const exeArguments = action.Args ?? []

    logInfo(
      ['Setup: Executing', [action.Command, ...exeArguments].join(' ')],
      LogPrefix.Nile
    )

    await deps.commandRunner.runWineCommand({
      gameSettings,
      gameInstallPath: basePath,
      commandParts: [action.Command, ...exeArguments],
      wait: true,
      protonVerb: 'run',
      startFolder: basePath
    })
  }
  return NO_FAILURES
}
