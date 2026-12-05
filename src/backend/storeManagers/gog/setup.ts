import type { StatusUpdateDeps } from 'backend/appRuntime'
import { existsSync } from 'graceful-fs'
import path from 'node:path'
import { GameSettings } from 'common/types'
import type { GogGameInfo, GogInstalledInfo } from 'common/types/gog'
import { sendGameStatusUpdate } from '../../utils'
import { checkWineBeforeLaunch } from 'backend/launchAdapters'
import {
  getRunnerLogWriter,
  logError,
  logInfo,
  LogPrefix,
  logWarning
} from 'backend/logger'
import type { WineCommandArgs } from 'common/types'
import type { GOGManagerDeps } from './library'
import { readFile } from 'node:fs/promises'
import shlex from 'shlex'
import i18next from 'i18next'
import {
  GOGRedistManifest,
  GOGv1Manifest,
  GOGv2Manifest
} from 'common/types/gog'
import { deriveGogPaths } from './constants'
import { isWindows } from 'backend/constants/environment'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  runElevatedStepsWithRetry,
  type ElevatedStep
} from './windowsElevation'
import { endEngineLaunch } from 'backend/enginewine/launch'
import { notify } from 'backend/dialog/dialog'
import { whileAwaitingUser } from 'backend/downloadmanager/installStallWatchdog'
import {
  launchSettingsFor,
  runLaunchEngineStep
} from 'backend/launchEngineStep'

/** What a setup run resolves: how many elevated launches failed (a declined UAC prompt counts). */
interface GogSetupResult {
  failedElevatedSteps: number
}

const NO_FAILED_STEPS: GogSetupResult = Object.freeze({
  failedElevatedSteps: 0
})

/** What GOG setup reads: the manager map, the wine launcher helpers and the runners. */
export type SetupDeps = StatusUpdateDeps &
  RustInvokeDeps &
  Pick<
    GOGManagerDeps,
    | 'libraryManagers'
    | 'onlineMonitor'
    | 'paths'
    | 'steamBottle'
    | 'steamLaunchRuntime'
    | 'launcher'
    | 'commandRunner'
    | 'spawnAsync'
    | 'aborts'
    | 'stores'
    | 'runner'
    | 'config'
    | 'gameConfigs'
    | 'dialogs'
    | 'appInfo'
    | 'appState'
    | 'notifications'
    | 'clock'
  >

/*
 * Automatially executes command properly according to operating system.
 * On Windows the step is queued, and runGogSetup flushes the whole queue through
 * runElevatedSteps so every elevated step shares one UAC prompt (quick 261120-uzn).
 */
async function runSetupCommand(
  deps: SetupDeps,
  wineArgs: WineCommandArgs,
  elevated: ElevatedStep[]
) {
  if (isWindows) {
    const [exe, ...args] = wineArgs.commandParts
    if (exe === undefined) {
      throw Error('Setup command is empty')
    }
    elevated.push({
      filePath: exe,
      args,
      workingDirectory: wineArgs.startFolder
    })
    return
  }
  return deps.commandRunner.runWineCommand(wineArgs)
}

/**
 * Handles setup instructions like create folders, move files, run exe, create registry entry etc...
 * For Galaxy games only (Windows)
 * As long as wine menu builder is disabled we shouldn't have trash application
 * menu entries
 * @param appName
 * @param installInfo Allows passing install instructions directly
 */
async function setup(
  deps: SetupDeps,
  appName: string,
  installInfo?: GogInstalledInfo,
  installRedist = true
): Promise<GogSetupResult> {
  const gameInfo = deps.libraryManagers.gog.getGameInfo(appName)
  if (installInfo && gameInfo) {
    gameInfo.install = installInfo
  }
  if (!gameInfo || gameInfo.install.platform !== 'windows') {
    return NO_FAILED_STEPS
  }

  const stored = deps.gameConfigs.get(appName).config
  if (isWindows) {
    return runGogSetup(deps, appName, gameInfo, stored, installRedist)
  }

  // Phase 61 (D-01, D-03, D-08): on macOS the setup runs on the engine the step selects, in the
  // game's own bottle. An engine-controlled setup skips checkWineBeforeLaunch: its self-heal would
  // persist a derived or fallback engine into wineVersion.
  const game = deps.libraryManagers.gog.getGame(appName)
  // The engine step is Rust's (87-52, D-01): the game's slice and stored settings go over as values.
  const info = game.getGameInfo()
  const step = await runLaunchEngineStep(deps, {
    runner: 'gog',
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
      ['Setup: no usable engine for', gameInfo.title, 'skipping setup'],
      LogPrefix.Gog
    )
    return NO_FAILED_STEPS
  }
  if (step.kind === 'use') {
    try {
      return await runGogSetup(
        deps,
        appName,
        gameInfo,
        await launchSettingsFor(deps, step.key, stored),
        installRedist
      )
    } finally {
      await endEngineLaunch(deps, step.key)
    }
  }

  const logWriter = getRunnerLogWriter('gog', {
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
      LogPrefix.Gog
    )
    return NO_FAILED_STEPS
  }
  return runGogSetup(deps, appName, gameInfo, stored, installRedist)
}

/**
 * Asks whether to run the failed elevated setup again. Cancel is the safe answer, so a dismissed
 * or failed dialog never raises another UAC prompt (quick 261129-21q). A transport failure reads
 * as Cancel.
 */
export async function askSetupElevationRetry(
  deps: Pick<SetupDeps, 'dialogs'>,
  title: string
): Promise<boolean> {
  try {
    const { response } = await deps.dialogs.showMessageBox({
      type: 'warning',
      title: i18next.t(
        'gamelib:box.gog.setupElevationDeclined.title',
        "Setup didn't finish"
      ),
      message: i18next.t(
        'gamelib:box.gog.setupElevationDeclined.message',
        "GameLib couldn't finish setting up {{title}} because the Windows permission prompt was declined, so its redistributables and uninstaller weren't installed. Choose Try again, then Yes when Windows PowerShell asks for permission.",
        // The native dialog shows plain text: the title must not be HTML-escaped.
        { title, interpolation: { escapeValue: false } }
      ),
      buttons: [
        i18next.t('gamelib:box.gog.setupElevationDeclined.retry', 'Try again'),
        i18next.t('gamelib:box.cancel', 'Cancel')
      ],
      // Cancel is the safe decline: Esc, closing the window and a failed dialog all resolve it.
      cancelId: 1
    })
    return response === 0
  } catch {
    return false
  }
}

/**
 * How long the permission notice gets on screen before the first UAC prompt (quick 261205-arm,
 * D-03). Long enough for the banner to slide in and its title to be read, and under Windows'
 * default 5 s notification display, so the banner is still up when the prompt dims the desktop.
 * One bounded wait during an install's setup, not boot work. The GOG uninstall and DLC removal
 * wait the same lead after their own notices (quick 261205-bgm, D-02).
 */
export const SETUP_PERMISSION_NOTICE_LEAD_MS = 3_000

/**
 * Waits the notice's lead on the injected clock (quick 261205-arm, D-02). The boot clock unrefs a
 * timer given no options, so this wait never holds the sidecar's event loop: a quit during it lets
 * the sidecar drain and exit, and no prompt is raised after GameLib has gone (sidecar exit contract).
 */
export function waitForPermissionNotice(
  deps: Pick<SetupDeps, 'clock'>
): Promise<void> {
  return new Promise((resolve) => {
    deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)
  })
}

/**
 * Sends an OS notification just before setup's Windows permission prompt. The batched prompt names
 * Windows PowerShell, not the game, so this says what it is for (quick 261204-bjw, D-A). An OS
 * notification is plain text, so the title is not HTML-escaped (D-D). Best effort: it never throws,
 * because it sits in the finally that flushes the elevated steps (D-C). Returns whether the notice
 * went out, because the caller waits only for a notice that went out (quick 261205-arm, D-04).
 */
export function announceSetupElevation(
  deps: Pick<SetupDeps, 'notifications'>,
  title: string
): boolean {
  return sendPermissionNotice(deps, 'Setup', () => ({
    title: i18next.t(
      'gamelib:notify.gog.setupElevation.title',
      'Windows will ask for permission',
      { interpolation: { escapeValue: false } }
    ),
    body: i18next.t(
      'gamelib:notify.gog.setupElevation.body',
      'GameLib needs it to finish setting up {{title}}. The prompt may name Windows PowerShell, which runs the setup.',
      { title, interpolation: { escapeValue: false } }
    )
  }))
}

/**
 * Sends an OS notification just before the GOG uninstall's Windows permission prompt. The
 * 2026-12-04 live check saw that prompt name Windows PowerShell with nothing saying it was for the
 * game (quick 261205-bgm, D-01). Same rules as the setup notice: plain text, so the title is not
 * HTML-escaped (quick 261204-bjw, D-D); best effort, so it never throws (bjw D-C); and it returns
 * whether the notice went out, because the caller waits only then (quick 261205-arm, D-04).
 */
export function announceUninstallElevation(
  deps: Pick<SetupDeps, 'notifications'>,
  title: string
): boolean {
  return sendPermissionNotice(deps, 'Uninstall', () => ({
    title: i18next.t(
      'gamelib:notify.gog.uninstallElevation.title',
      'Windows will ask for permission',
      { interpolation: { escapeValue: false } }
    ),
    body: i18next.t(
      'gamelib:notify.gog.uninstallElevation.body',
      'GameLib needs it to uninstall {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.',
      { title, interpolation: { escapeValue: false } }
    )
  }))
}

/**
 * Sends an OS notification just before a DLC uninstaller's Windows permission prompt. An update
 * that drops a DLC runs that DLC's uninstaller with the same single-step elevation as the
 * uninstall, but the user chose Apply in Modify Install, not a removal, so nothing on screen says
 * what the prompt is for (quick 261205-bgm, D-04). Same rules as the uninstall notice.
 */
export function announceDlcRemovalElevation(
  deps: Pick<SetupDeps, 'notifications'>,
  title: string
): boolean {
  return sendPermissionNotice(deps, 'DLC removal', () => ({
    title: i18next.t(
      'gamelib:notify.gog.dlcRemovalElevation.title',
      'Windows will ask for permission',
      { interpolation: { escapeValue: false } }
    ),
    body: i18next.t(
      'gamelib:notify.gog.dlcRemovalElevation.body',
      'GameLib needs it to remove DLC from {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.',
      { title, interpolation: { escapeValue: false } }
    )
  }))
}

/**
 * The try / notify / catch every GOG permission notice shares (quick 261205-bgm, D-03). The text
 * thunk runs inside the try, so nothing a notice does can throw out of it (quick 261204-bjw, D-C).
 * Returns whether the notice went out.
 */
function sendPermissionNotice(
  deps: Pick<SetupDeps, 'notifications'>,
  what: string,
  text: () => { title: string; body: string }
): boolean {
  try {
    notify(deps, text())
    return true
  } catch (error) {
    logWarning(
      [
        `${what} permission notice was not shown:`,
        error instanceof Error ? error.message : String(error)
      ],
      LogPrefix.Gog
    )
    return false
  }
}

/**
 * Runs GOG's setup. On Windows every elevated step is queued while the setup is walked, then
 * flushed once, so the steps share one UAC prompt. The flush is in a finally, so steps queued
 * before an early return or a throw still run, as they did when each step ran at once. A
 * notification naming the game goes out just before the flush (quick 261204-bjw), and its banner
 * gets a few seconds on screen before the first prompt, once, not again on Try again (261205-arm).
 * The flush pauses the install stall watchdog, since it waits on the user (261205-cdu).
 * Resolves how many elevated launches failed; 0 when nothing was elevated or every launch exited 0.
 */
async function runGogSetup(
  deps: SetupDeps,
  appName: string,
  gameInfo: GogGameInfo,
  gameSettings: GameSettings,
  installRedist: boolean
): Promise<GogSetupResult> {
  const elevated: ElevatedStep[] = []
  let failed = 0
  try {
    await collectGogSetupSteps(
      deps,
      appName,
      gameInfo,
      gameSettings,
      installRedist,
      elevated
    )
  } finally {
    if (elevated.length > 0) {
      // The per-redist labels were sent while collecting; show one label for the single prompt.
      // Then flush, with the install stall watchdog paused while it waits on the user (261205-cdu).
      sendGameStatusUpdate(deps, {
        appName,
        runner: 'gog',
        status: 'redist',
        context: 'GOG'
      })
      failed = await flushElevatedSetupSteps(
        deps,
        appName,
        gameInfo.title,
        elevated
      )
    }
  }
  if (failed > 0) {
    logWarning(
      [
        'GOG setup elevation failed for',
        gameInfo.title,
        `failedLaunches=${failed}`
      ],
      LogPrefix.Gog
    )
  }
  return { failedElevatedSteps: failed }
}

/**
 * Flushes setup's queued elevated steps (quick 261205-cdu). The whole span waits on the user: the
 * permission notice and its lead, every UAC prompt with the elevated launch it starts (one
 * `Start-Process -Wait` spawn, so the two cannot be told apart), and every `Setup didn't finish`
 * question. It runs inside the stall-watchdog-wrapped `install()`, so it pauses the watchdog for
 * its span: a question left open past the no-progress window no longer fails the install. The
 * notice goes out once, not again on Try again, which runs inside the runner (261205-arm).
 * Resolves how many elevated launches failed.
 */
export async function flushElevatedSetupSteps(
  deps: Pick<
    SetupDeps,
    'appRuntime' | 'notifications' | 'clock' | 'spawnAsync' | 'dialogs'
  >,
  appName: string,
  title: string,
  elevated: readonly ElevatedStep[]
): Promise<number> {
  return whileAwaitingUser(deps, appName, async () => {
    if (announceSetupElevation(deps, title)) {
      await waitForPermissionNotice(deps)
    }
    return (
      await runElevatedStepsWithRetry(deps, elevated, () =>
        askSetupElevationRetry(deps, title)
      )
    ).failed
  })
}

async function collectGogSetupSteps(
  deps: SetupDeps,
  appName: string,
  gameInfo: GogGameInfo,
  gameSettings: GameSettings,
  installRedist: boolean,
  elevated: ElevatedStep[]
): Promise<void> {
  // Make sure prefix is initalized correctly
  if (!isWindows) await deps.launcher.verifyWinePrefix(gameSettings)

  // Read game manifest
  const { gogdlConfigPath, gogRedistPath, gogSupportPath } = deriveGogPaths(
    deps.paths
  )
  const manifestPath = path.join(gogdlConfigPath, 'manifests', appName)

  if (!existsSync(manifestPath)) {
    logWarning(
      [
        'SETUP: no manifest for',
        gameInfo.title,
        "unable to continue setup, this shouldn't cause much issues with modern games, but some older titles may need special registry keys"
      ],
      { prefix: LogPrefix.Gog }
    )
    return
  }

  const manifestDataRaw = await readFile(manifestPath, { encoding: 'utf8' })

  let manifestData: GOGv1Manifest | GOGv2Manifest
  try {
    manifestData = JSON.parse(manifestDataRaw)
  } catch (e) {
    logError(['SETUP: Failed to parse game manifest', e], {
      prefix: LogPrefix.Gog
    })
    return
  }

  let gameSupportDir = path.join(gogSupportPath, appName) // This doesn't need to exist, scriptinterpreter.exe will handle it gracefully

  const installLanguage = gameInfo.install.language?.split('-')[0]
  const languages = new Intl.DisplayNames(['en'], { type: 'language' })
  const lang: string | undefined = languages.of(installLanguage!)

  const dependencies: string[] = []
  let gameDirectoryPath = gameInfo.install.install_path!

  // Do a pass on dependencies
  if (manifestData.version === 1) {
    // Find redist depots and push to dependency installer
    for (const depot of manifestData.product.depots) {
      if ('redist' in depot && !dependencies.includes(depot.redist)) {
        dependencies.push(depot.redist)
      }
    }
  } else {
    for (const dep of manifestData.dependencies || []) {
      if (!dependencies.includes(dep)) {
        dependencies.push(dep)
      }
    }
  }

  // When there is no scummvm in dependencies, proceed with windows paths
  if (!isWindows) {
    if (!dependencies.find((dep) => dep.toLowerCase() === 'scummvm')) {
      gameSupportDir = await deps.commandRunner.getWinePath({
        path: gameSupportDir,
        gameSettings,
        variant: 'win'
      })
      gameDirectoryPath = await deps.commandRunner.getWinePath({
        path: gameDirectoryPath,
        gameSettings,
        variant: 'win'
      })
    }
  }

  sendGameStatusUpdate(deps, {
    appName,
    runner: 'gog',
    status: 'redist',
    context: 'GOG'
  })
  if (manifestData.version === 1) {
    if (existsSync(path.join(gogSupportPath, appName))) {
      for (const supportCommand of manifestData.product?.support_commands ||
        []) {
        if (
          supportCommand.languages.includes(
            gameInfo.install.language ?? 'English'
          ) ||
          supportCommand.languages.includes('Neutral')
        ) {
          const absPath = path.join(
            gogSupportPath,
            appName,
            supportCommand.gameID,
            supportCommand.executable
          )
          const language = (lang || installLanguage || 'English').toLowerCase()

          const exeArgs = [
            '/VERYSILENT',
            `/DIR=${gameDirectoryPath}`,
            `/Language=${language}`,
            `/LANG=${language}`,
            `/ProductId=${language}`,
            `/galaxyclient`,
            `/buildId=${manifestData.product.timestamp}`,
            `/versionName=${gameInfo.install.version}`,
            '/nodesktopshorctut', // YES THEY MADE A TYPO
            '/nodesktopshortcut'
          ]
          await runSetupCommand(
            deps,
            {
              commandParts: [absPath, ...exeArgs],
              gameSettings,
              wait: false,
              protonVerb: 'run',
              gameInstallPath: gameInfo.install.install_path,
              skipPrefixCheckIKnowWhatImDoing: true,
              startFolder: gameInfo.install.install_path
            },
            elevated
          )
        }
      }
    }
  } else {
    // check if scriptinterpreter is required based on manifest
    if (manifestData.scriptInterpreter) {
      const isiPath = path.join(
        gogRedistPath,
        '__redist/ISI/scriptinterpreter.exe'
      )
      if (!existsSync(isiPath)) {
        logError(
          [
            "Script interpreter couldn't be found",
            isiPath,
            'to try again restart GameLib and',
            isWindows ? 'reinstall the game' : 'delete wine prefix of the game'
          ],
          {
            prefix: LogPrefix.Gog
          }
        )
      } else {
        // Run scriptinterpreter for every installed product
        for (const manifestProduct of manifestData.products) {
          if (
            manifestProduct.productId !== appName &&
            !(gameInfo.install.installedDLCs || []).includes(
              manifestProduct.productId
            )
          ) {
            continue
          }
          const language = lang || 'English'

          const exeArgs = [
            '/VERYSILENT',
            `/DIR=${gameDirectoryPath}`,
            `/Language=${language}`,
            `/LANG=${language}`,
            `/ProductId=${manifestProduct.productId}`,
            `/galaxyclient`,
            `/buildId=${gameInfo.install.buildId}`,
            `/versionName=${gameInfo.install.version}`,
            `/lang-code=${gameInfo.install.language || 'en-US'}`,
            `/supportDir=${gameSupportDir}`,
            '/nodesktopshorctut',
            '/nodesktopshortcut'
          ]

          await runSetupCommand(
            deps,
            {
              commandParts: [isiPath, ...exeArgs],
              gameSettings,
              wait: false,
              protonVerb: 'run',
              gameInstallPath: gameInfo.install.install_path,
              skipPrefixCheckIKnowWhatImDoing: true,
              startFolder: gameInfo.install.install_path
            },
            elevated
          )
        }
      }
    } else {
      // Check for temp executables
      for (const manifestProduct of manifestData.products) {
        if (
          manifestProduct.productId !== appName &&
          !(gameInfo.install.installedDLCs || []).includes(
            manifestProduct.productId
          )
        ) {
          continue
        }
        if (!manifestProduct.temp_executable?.length) {
          continue
        }
        const absPath = path.join(
          gogSupportPath,
          appName,
          manifestProduct.productId,
          manifestProduct.temp_executable
        )
        const language = (lang || 'English').toLowerCase()

        const exeArgs = [
          '/VERYSILENT',
          `/DIR=${gameDirectoryPath}`,
          `/Language=${language}`,
          `/LANG=${language}`,
          `/lang-code=${gameInfo.install.language || 'en-US'}`,
          `/ProductId=${manifestProduct.productId}`,
          `/galaxyclient`,
          `/buildId=${gameInfo.install.buildId}`,
          `/versionName=${gameInfo.install.version}`,
          '/nodesktopshorctut',
          '/nodesktopshortcut'
        ]
        await runSetupCommand(
          deps,
          {
            commandParts: [absPath, ...exeArgs],
            gameSettings,
            wait: false,
            protonVerb: 'run',
            gameInstallPath: gameInfo.install.install_path,
            skipPrefixCheckIKnowWhatImDoing: true,
            startFolder: gameInfo.install.install_path
          },
          elevated
        )
      }
    }
  }

  // Install redistributables according to redist manifest
  const gogRedistManifestPath = path.join(
    gogRedistPath,
    '.gogdl-redist-manifest'
  )

  if (existsSync(gogRedistManifestPath) && installRedist) {
    const gogRedistManifestDataRaw = await readFile(gogRedistManifestPath, {
      encoding: 'utf-8'
    })
    let gogRedistManifestData: GOGRedistManifest
    try {
      gogRedistManifestData = JSON.parse(gogRedistManifestDataRaw)
    } catch (e) {
      logError(['SETUP: Failed to parse redist manifest:', e], LogPrefix.Gog)
      return
    }

    for (const dep of dependencies) {
      const foundDep = gogRedistManifestData.depots.find(
        (depot) => depot.dependencyId === dep
      )
      if (!foundDep) {
        logWarning(['SETUP: Was not able to find redist data for', dep], {
          prefix: LogPrefix.Gog
        })
        continue
      }

      if (!foundDep.executable.path.length) {
        logInfo(['SETUP: skipping redist', dep], { prefix: LogPrefix.Gog })
        continue
      }

      const exePath = path.join(gogRedistPath, foundDep.executable.path)
      const exeArguments = foundDep.executable.arguments.length
        ? shlex.split(foundDep.executable.arguments)
        : []

      const commandParts = [exePath, ...exeArguments]

      // HACKS zone

      // Force hands-free setup for PHYSXLEGACY
      if (dep === 'PHYSXLEGACY') {
        commandParts.unshift('msiexec', '/i')
        commandParts.push('/qb')
      }

      logInfo(['SETUP: Installing redist', foundDep.readableName], {
        prefix: LogPrefix.Gog
      })

      sendGameStatusUpdate(deps, {
        appName,
        runner: 'gog',
        status: 'redist',
        context: foundDep.readableName
      })

      await runSetupCommand(
        deps,
        {
          commandParts,
          gameSettings,
          startFolder: gogRedistPath,
          wait: false,
          protonVerb: 'run',
          skipPrefixCheckIKnowWhatImDoing: true, // We are running those commands after we check if prefix is valid, this shouldn't cause issues
          gameInstallPath: gameInfo.install.install_path!
        },
        elevated
      )
    }
  }

  logInfo('Setup: Finished', LogPrefix.Gog)
}

export default setup
