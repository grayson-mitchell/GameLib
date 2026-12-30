import {
  InstallPlatform,
  AppSettings,
  GameInfo,
  InstallProgress,
  Runner,
  UpdateParams,
  LaunchOption,
  ButtonOptions,
  VerifyResult
} from 'common/types'

import { TFunction } from 'i18next'
import { getGameInfo } from './index'
import { DialogModalOptions } from 'frontend/types'
import { isStore } from 'common/storeCapabilities'

const storage: Storage = window.localStorage

/**
 * What the user is told when the backend refuses an install call. Nothing was queued, so nothing was downloaded.
 */
export function installNotStartedMessage(title: string, t: TFunction): string {
  return t(
    'gamelib:installFlows.installNotStartedMessage',
    "GameLib couldn't start the install of {{title}}, so nothing was downloaded. Try again. If it keeps failing, the log has the details.",
    { title }
  )
}

type InstallArgs = {
  gameInfo: GameInfo
  installPath: string
  isInstalling: boolean
  previousProgress: InstallProgress | null
  progress: InstallProgress
  installDlcs?: Array<string>
  t: TFunction<'gamepage'>
  showDialogModal: (options: DialogModalOptions) => void
  setInstallPath?: (path: string) => void
  platformToInstall?: InstallPlatform
  sdlList?: Array<string>
  installLanguage?: string
  build?: string
  branch?: string
}

async function install({
  gameInfo,
  installPath,
  t,
  progress,
  isInstalling,
  previousProgress,
  setInstallPath,
  sdlList = [],
  installDlcs = [],
  installLanguage = 'en-US',
  platformToInstall = 'Windows',
  build,
  branch,
  showDialogModal
}: InstallArgs) {
  if (!installPath) {
    return
  }

  const { folder_name, is_installed, app_name: appName, runner } = gameInfo
  if (isInstalling) {
    // NOTE: This can't really happen, since `folder_name` can only be undefined if we got a
    //       SideloadGame from getGameInfo, but we can't "install" sideloaded games
    if (!folder_name) return
    return handleStopInstallation(
      appName,
      installPath,
      t,
      progress,
      runner,
      showDialogModal,
      gameInfo.title
    )
  }

  if (is_installed) {
    return
  }

  if (installPath !== 'default') {
    if (setInstallPath) setInstallPath(installPath)
  }

  if (installPath === 'default') {
    const { defaultInstallPath }: AppSettings =
      await window.api.requestAppSettings()
    installPath = defaultInstallPath
  }

  // If the user changed the previous folder, the percentage should start from zero again.
  if (previousProgress && previousProgress.folder !== installPath) {
    storage.removeItem(appName)
  }

  try {
    await window.api.install({
      appName,
      path: installPath,
      installDlcs,
      sdlList,
      installLanguage,
      runner,
      platformToInstall,
      gameInfo,
      build,
      branch
    })
  } catch {
    // The refusal can quote the call, so it is neither logged nor shown.
    window.api.logError(`Install of ${appName} (${runner}) was refused`)
    showDialogModal({
      showDialog: true,
      type: 'ERROR',
      title: t('translation:notify.install.failed', 'Installation Failed'),
      message: installNotStartedMessage(gameInfo.title, t)
    })
    const refused: LaunchResult = { status: 'error' }
    return refused
  }
}

function handleStopInstallation(
  appName: string,
  path: string,
  t: TFunction<'gamepage'>,
  progress: InstallProgress,
  runner: Runner,
  showDialogModal: (options: DialogModalOptions) => void,
  gameTitle: string,
  isUpdate = false
) {
  const keepDownloading: ButtonOptions = {
    text: t(
      'gamelib:downloadManager.cancelDialog.keepDownloading',
      'Keep Downloading'
    )
  }
  const stopKeepFiles: ButtonOptions = {
    text: t(
      'gamelib:downloadManager.cancelDialog.stopKeepFiles',
      'Stop & Keep Files'
    ),
    variant: 'primary',
    onClick: () => {
      storage.setItem(appName, JSON.stringify({ ...progress, folder: path }))
      window.api.cancelDownload(false, appName, runner)
    }
  }
  const deleteFiles: ButtonOptions = {
    text: t('gamelib:downloadManager.cancelDialog.deleteFiles', 'Delete Files'),
    variant: 'danger',
    onClick: () => {
      window.api.cancelDownload(true, appName, runner)
      storage.removeItem(appName)
    }
  }

  // An update downloads into the installed game, so there is nothing of its
  // own to delete and no Delete Files to offer.
  if (isUpdate) {
    return showDialogModal({
      title: t('translation:console.cancelUpdate.title', 'Cancel update?'),
      message: t(
        'translation:console.cancelUpdate.message',
        'This game is currently downloading. Cancel the ongoing update?'
      ),
      buttons: [
        keepDownloading,
        {
          ...stopKeepFiles,
          text: t(
            'gamelib:downloadManager.cancelDialog.stopDownload',
            'Stop Download'
          )
        }
      ]
    })
  }

  showDialogModal({
    title: t('gamelib:downloadManager.cancelDialog.title', 'Cancel download?'),
    message: t(
      'gamelib:downloadManager.cancelDialog.message',
      '{{title}} is partly downloaded. Keep the downloaded files to resume later, or delete them to free up disk space.',
      { title: gameTitle }
    ),
    buttons: [deleteFiles, keepDownloading, stopKeepFiles]
  })
}

const repair = async (appName: string, runner: Runner): Promise<VerifyResult> =>
  window.api.repair(appName, runner)

type LaunchOptions = {
  appName: string
  t: TFunction<'gamepage'>
  launchArguments?: LaunchOption
  runner: Runner
  hasUpdate: boolean
  showDialogModal: (options: DialogModalOptions) => void
  args?: string[]
  notPlayableOffline?: boolean
}

type LaunchResult = { status: 'done' | 'error' | 'abort' }

// One id per launch dialog, so a close names only its own dialog (WR-01).
let launchDialogCounter = 0

/**
 * What `launch()`'s two dialogs share so their promise settles on every way they close (87-73, RF2). The caller's
 * Play-click latch is held until that promise settles, so a dialog dismissed without a button (the header X, Escape)
 * must settle it. A dialog with its own `onClose` is closed by that `onClose` alone, so this closes it by id.
 * MessageBoxModal runs `onClose` before a button's `onClick` in the same click: `choose()` is called first thing in
 * every button handler and the abort is decided in a microtask, after the whole click handler has run.
 */
function launchDialogLifecycle(
  showDialogModal: (options: DialogModalOptions) => void,
  settle: (result: LaunchResult) => void,
  name: string,
  appName: string
) {
  const dialogId = ['launch', name, appName, ++launchDialogCounter].join(':')
  let chosen = false
  return {
    dialogId,
    choose: () => {
      chosen = true
    },
    onClose: () => {
      showDialogModal({ showDialog: false, dialogId })
      queueMicrotask(() => {
        if (!chosen) settle({ status: 'abort' })
      })
    }
  }
}

/**
 * 87-76 (RF5): whether the engine state says an offline launch of this game would be refused by the launch step
 * (`offlineLaunchRefused`, a read-time verdict). Any other answer, a null state and a failed read are "no": the
 * generic warning then shows as before, so a wrong "yes" is the only way the warning is hidden.
 */
async function engineRefusesOfflineLaunch(
  appName: string,
  runner: Runner
): Promise<boolean> {
  try {
    const state = await window.api.getEngineState({ runner, appName })
    return state?.offlineLaunchRefused === true
  } catch {
    return false
  }
}

const launch = async ({
  appName,
  t,
  launchArguments,
  runner,
  hasUpdate,
  showDialogModal,
  args,
  notPlayableOffline
}: LaunchOptions): Promise<{ status: 'done' | 'error' | 'abort' }> => {
  const proceedToLaunch = async () => {
    // First handle update dialog if needed
    if (hasUpdate) {
      // Steam bridge games get the single backend gate (updateLaunchPrompt.ts, D-04/D-06) and
      // Steam-registered games get no GameLib prompt (D-07), so the inherited prompt would only
      // stack a second box (74 UAT item 7).
      const ignoreGameUpdates = isStore(runner, 'steam')
        ? true
        : (await window.api.requestGameSettings(appName)).ignoreGameUpdates

      if (ignoreGameUpdates) {
        // If updates are ignored, proceed to check launch options
        return checkLaunchOptionsAndLaunch({
          appName,
          t,
          launchArguments,
          runner,
          showDialogModal,
          args,
          skipVersionCheck: true,
          hasUpdate
        })
      }

      // promisifies the showDialogModal button click callbacks
      const launchFinished = new Promise<LaunchResult>((res) => {
        const dialog = launchDialogLifecycle(
          showDialogModal,
          res,
          'update',
          appName
        )
        showDialogModal({
          message: t('gamepage:box.update.message'),
          title: t('gamepage:box.update.title'),
          dialogId: dialog.dialogId,
          onClose: dialog.onClose,
          buttons: [
            {
              text: t('gamepage:box.yes'),
              onClick: async () => {
                dialog.choose()
                const gameInfo = await getGameInfo(appName, runner)
                if (gameInfo && !isStore(gameInfo, 'sideload')) {
                  void updateGame({ appName, runner, gameInfo })
                  res({ status: 'done' })
                }
                res({ status: 'error' })
              }
            },
            {
              text: t('box.no'),
              onClick: () => {
                dialog.choose()
                // User chose to skip the update, now check launch options
                res(
                  checkLaunchOptionsAndLaunch({
                    appName,
                    t,
                    launchArguments,
                    runner,
                    showDialogModal,
                    args,
                    skipVersionCheck: true,
                    hasUpdate
                  })
                )
              }
            }
          ]
        })
      })

      return launchFinished
    }

    // No update needed, proceed to check launch options
    return checkLaunchOptionsAndLaunch({
      appName,
      t,
      launchArguments,
      runner,
      showDialogModal,
      args,
      hasUpdate
    })
  }

  if (
    notPlayableOffline &&
    (await engineRefusesOfflineLaunch(appName, runner))
  ) {
    // 87-76 (RF5): the engine step will refuse this launch with its own dialog, so the generic warning would only
    // precede a refusal that is certain. Launch, and let the engine say why it cannot.
    window.api.logInfo(
      'Offline warning skipped: the engine refuses this launch offline'
    )
    return proceedToLaunch()
  }

  if (notPlayableOffline) {
    return new Promise((res) => {
      const dialog = launchDialogLifecycle(
        showDialogModal,
        res,
        'offline-warning',
        appName
      )
      showDialogModal({
        dialogId: dialog.dialogId,
        onClose: dialog.onClose,
        title: t('gamepage:box.offline_warning.title', 'Offline Warning'),
        message: t(
          'gamepage:box.offline_warning.message',
          'This game might not work properly offline. Do you want to play anyway?'
        ),
        type: 'MESSAGE',
        buttons: [
          {
            text: t('box.ok', 'OK'),
            onClick: () => {
              dialog.choose()
              // MessageBoxModal closes the dialog before onClick runs; a second close dropped the next queued dialog (WR-01).
              res({ status: 'abort' })
            }
          },
          {
            text: t('gamepage:box.offline_warning.playAnyway', 'Play Anyway'),
            onClick: async () => {
              dialog.choose()
              // MessageBoxModal closes the dialog before onClick runs; a second close dropped the next queued dialog (WR-01).
              res(await proceedToLaunch())
            }
          }
        ]
      })
    })
  }

  return proceedToLaunch()
}

// One id per picker invocation so two pickers never share an identity (CR-01).
let pickerCounter = 0

async function checkLaunchOptionsAndLaunch({
  appName,
  t,
  launchArguments,
  runner,
  showDialogModal,
  args,
  skipVersionCheck = false
}: LaunchOptions & { skipVersionCheck?: boolean }): Promise<{
  status: 'done' | 'error' | 'abort'
}> {
  // If launch arguments already provided, launch directly
  if (launchArguments) {
    return window.api.launch({
      appName,
      runner,
      launchArguments,
      args,
      skipVersionCheck
    })
  }

  // Get available launch options
  const availableLaunchOptions = await window.api.getLaunchOptions(
    appName,
    runner
  )

  // If no launch options or only one option, launch directly
  if (!availableLaunchOptions.length || availableLaunchOptions.length === 1) {
    // If there's exactly one option, use it
    const singleOption =
      availableLaunchOptions.length === 1
        ? availableLaunchOptions[0]
        : undefined

    return window.api.launch({
      appName,
      runner,
      launchArguments: singleOption,
      args,
      skipVersionCheck
    })
  }

  // If we have multiple launch options and none selected, show dialog
  // First check if there's a saved launch option
  const gameSettings = await window.api.requestGameSettings(appName)
  if (gameSettings.lastUsedLaunchOption) {
    return window.api.launch({
      appName,
      runner,
      launchArguments: gameSettings.lastUsedLaunchOption,
      args,
      skipVersionCheck
    })
  }

  // Show dialog to select launch option
  const dialogId = ['launch-option-picker', appName, ++pickerCounter].join(':')
  return new Promise((res) => {
    let timeoutId: NodeJS.Timeout | null = null
    let countdownInterval: NodeJS.Timeout | null = null
    let hasSelected = false
    let secondsRemaining = 10
    let launchCanceled = false

    // Set up auto-select timeout (10 seconds)
    const autoSelectFirstOption = () => {
      if (hasSelected || launchCanceled) return

      const firstOption = availableLaunchOptions[0]

      // Clean up intervals
      if (countdownInterval) {
        clearInterval(countdownInterval)
      }

      // Close the dialog (targeted: only this picker)
      showDialogModal({ showDialog: false, dialogId })

      // Save this choice for future launches
      window.api.setSetting({
        appName,
        key: 'lastUsedLaunchOption',
        value: firstOption
      })

      // Launch with the first option
      res(
        window.api.launch({
          appName,
          runner,
          launchArguments: firstOption,
          args,
          skipVersionCheck
        })
      )
    }

    // Update the dialog title with countdown
    const updateCountdown = () => {
      if (launchCanceled) {
        return res({ status: 'done' })
      }
      showDialogModal({
        dialogId,
        message: t(
          'gamepage:box.selectLaunchOption.body',
          'Please select a launch option for this game (it can be changed later on the game settings):'
        ),
        title: t(
          'gamepage:box.selectLaunchOption.title',
          'Select Launch Option ({{seconds}}s)',
          { seconds: secondsRemaining }
        ),
        buttons: optionButtons,
        className: 'launchOptionsDialog',
        onClose: () => {
          if (timeoutId) {
            clearTimeout(timeoutId)
          }
          if (countdownInterval) {
            clearInterval(countdownInterval)
          }
          showDialogModal({ showDialog: false, dialogId })
          launchCanceled = true
          return res({ status: 'done' })
        }
      })
    }

    // Create button for each launch option
    const optionButtons = availableLaunchOptions.map((option) => {
      let label = ''
      switch (option.type) {
        case undefined:
        case 'basic':
          label = option.name
          break
        case 'dlc':
          label = option.dlcTitle
          break
        case 'altExe':
          label = option.executable
          break
      }

      return {
        text: label,
        onClick: () => {
          hasSelected = true
          if (timeoutId) {
            clearTimeout(timeoutId)
          }
          if (countdownInterval) {
            clearInterval(countdownInterval)
          }

          // MessageBoxModal runs the picker's onClose (which closes it) before
          // this onClick; a second close dropped the next queued dialog (WR-01).

          // Save this choice for future launches
          window.api.setSetting({
            appName,
            key: 'lastUsedLaunchOption',
            value: option
          })

          res(
            window.api.launch({
              appName,
              runner,
              launchArguments: option,
              args,
              skipVersionCheck
            })
          )
        }
      }
    })

    // Set timeout for 10 seconds
    timeoutId = setTimeout(autoSelectFirstOption, 10000)

    // Update countdown every second
    countdownInterval = setInterval(() => {
      secondsRemaining--
      if (secondsRemaining > 0 && !launchCanceled) {
        updateCountdown()
      }
    }, 1000)

    // Show initial dialog
    updateCountdown()
  })
}

const updateGame = (args: UpdateParams) => {
  return window.api.updateGame(args)
}

export const normalizeTitle = (title: string) => {
  return title.replace(/[^\w\s]/g, '').toLowerCase()
}

export const epicCategories = ['all', 'legendary', 'epic']
export const gogCategories = ['all', 'gog']
export const sideloadedCategories = ['all', 'sideload']
export const amazonCategories = ['all', 'nile', 'amazon']
export const steamCategories = ['all', 'steam']

export { handleStopInstallation, install, launch, repair, updateGame }
