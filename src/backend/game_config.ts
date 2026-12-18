import { GameConfigVersion, GameSettings } from 'common/types'
import type { GlobalConfigSlice } from './config'
import { readSettingsDoc, type SettingsDocRoot } from './stores/settingsDocs'
import { join } from 'path'
import { currentGameConfigVersion } from 'backend/constants/others'
import { isMac, isWindows } from './constants/environment'
import type { AppPaths } from './process/context'

/**
 * The per-game settings, read only: the shell is the one writer of `GamesConfig/<app>.json` (98.1).
 * Nothing here keeps a copy of the document between reads.
 *
 * This can't be constructed directly. Use `createGameConfigs({ config }).get(appName)`.
 * It automatically selects the appropriate config loader based on the config version.
 *
 * It also implements all the config features that won't change across versions.
 */
export type GameConfigPaths = Pick<
  AppPaths,
  'configPath' | 'sharedWinePrefix' | 'gamesConfigPath' | 'userHome'
>

/** Which platform-only defaults a game gets. */
export type GameConfigPlatform = { isMac: boolean; isWindows: boolean }

abstract class GameConfig {
  public abstract version: GameConfigVersion

  readonly appName: string
  readonly path: string

  protected readonly globalConfig: Pick<GlobalConfigSlice, 'getSettings'>

  /** The settings documents of this boot (85-15): every read goes through it. */
  protected readonly docs: SettingsDocRoot
  protected readonly paths: GameConfigPaths
  protected readonly platform: GameConfigPlatform

  protected constructor(
    appName: string,
    globalConfig: Pick<GlobalConfigSlice, 'getSettings'>,
    docs: SettingsDocRoot,
    paths: GameConfigPaths,
    platform: GameConfigPlatform
  ) {
    this.docs = docs
    this.paths = paths
    this.platform = platform
    this.appName = appName
    this.path = join(paths.gamesConfigPath, appName + '.json')
    this.globalConfig = globalConfig
  }

  /**
   * Gets the actual settings from the config file: the global defaults with the game's own values
   * over them. Read on every call, so a value the shell just wrote is the answer. Nothing is
   * written: the shell writes a fresh profile's global document at boot (98.1-04).
   */
  public abstract getSettings(): Promise<GameSettings>
}

class GameConfigV0 extends GameConfig {
  public version: GameConfigVersion = currentGameConfigVersion

  constructor(
    appName: string,
    globalConfig: Pick<GlobalConfigSlice, 'getSettings'>,
    docs: SettingsDocRoot,
    paths: GameConfigPaths,
    platform: GameConfigPlatform
  ) {
    super(appName, globalConfig, docs, paths, platform)
  }

  public async getSettings(): Promise<GameSettings> {
    return this.readSettings()
  }

  private readSettings(): GameSettings {
    // Take defaults, then overwrite if explicitly set values exist.
    // The settings defined work as overrides.

    const {
      autoInstallDxvk,
      autoInstallDxvkNvapi,
      autoInstallVkd3d,
      DXVKFpsCap,
      preferSystemLibs,
      autoSyncSaves,
      enableEsync,
      enableFSR,
      enableMsync,
      enableFsync,
      enableWineWayland,
      enableHDR,
      enableDXVKFpsLimit,
      enableWoW64,
      maxSharpness,
      launcherArgs,
      nvidiaPrime,
      offlineMode,
      enviromentOptions,
      wrapperOptions,
      savesPath,
      showFps,
      showMangohud,
      targetExe,
      useGameMode,
      winePrefix,
      wineCrossoverBottle,
      wineVersion,
      eacRuntime,
      battlEyeRuntime,
      beforeLaunchScriptPath,
      afterLaunchScriptPath,
      gamescope,
      verboseLogs,
      advertiseAvxForRosetta
    } = this.globalConfig.getSettings()

    // initialize generic defaults
    // TODO: I know more values can be moved that are not used in windows
    const defaultSettings = {
      autoInstallDxvk,
      autoInstallDxvkNvapi,
      autoInstallVkd3d,
      DXVKFpsCap,
      preferSystemLibs,
      autoSyncSaves,
      enableEsync,
      enableMsync,
      enableFSR,
      enableFsync,
      enableWineWayland,
      enableHDR,
      enableWoW64,
      enableDXVKFpsLimit,
      maxSharpness,
      launcherArgs,
      nvidiaPrime,
      offlineMode,
      enviromentOptions: [...enviromentOptions],
      wrapperOptions,
      savesPath,
      showFps,
      showMangohud,
      targetExe,
      useGameMode,
      battlEyeRuntime,
      eacRuntime,
      language: '', // we want to fallback to '' always here, fallback lang for games should be ''
      beforeLaunchScriptPath,
      afterLaunchScriptPath,
      gamescope,
      verboseLogs,
      advertiseAvxForRosetta,
      enableQuickSavesMenu: false
    } as GameSettings

    let gameSettings = {} as GameSettings

    // Through the settings-document seam: the cell's view when the shell owns the file, the file
    // itself otherwise (85-15).
    const settings = readSettingsDoc(this.docs, this.path)
    if (settings !== undefined) {
      // read game's settings
      gameSettings = (settings[this.appName] || {}) as GameSettings
    } else {
      // only set the `disableUMU` default value when getting settings for a new game
      // we want it to be `undefined` for games that were installed already
      defaultSettings.disableUMU = false
      // CR-05: the engine key is never a game default. readEngineForGame derives a
      // config-less game's engine and the install dialogs write it explicitly for
      // new installs.
    }

    if (!this.platform.isWindows) {
      defaultSettings.wineVersion = wineVersion

      // set specific keys depending on the platform
      if (this.platform.isMac) {
        defaultSettings.wineCrossoverBottle = wineCrossoverBottle
      }

      defaultSettings.winePrefix = winePrefix || this.paths.sharedWinePrefix

      // fix winePrefix if needed
      if (gameSettings.winePrefix?.includes('~')) {
        gameSettings.winePrefix = gameSettings.winePrefix.replace(
          '~',
          this.paths.userHome
        )
      }
    }

    // return an object with the game's settings, with fallbacks to the defaults
    return {
      ...defaultSettings,
      ...gameSettings
    }
  }
}

/** The per-game config members consumers call; test fakes implement exactly this. */
export type GameConfigSlice = Pick<
  GameConfig,
  'appName' | 'path' | 'version' | 'getSettings'
>

export interface GameConfigs {
  get(appName: string): GameConfigSlice
  /**
   * Drops the instance of `appName`: a game's settings were removed (an uninstall's "remove
   * settings"). The instance holds no settings, so this only frees it.
   */
  forget(appName: string): void
}

/**
 * Builds the per-game config registry. Called once by the boot's 'config' step; the instances
 * live in this closure, so two registries never share one.
 *
 * Who migrates a game's file (85-15, research A4): the shell, which owns the settings family (no
 * flag since 85-21, D-03). Its boot sweep migrates every `GamesConfig/*.json` before this process is
 * spawned, inside the store boot bound, so a synchronous read here never sees an unmigrated
 * document and nothing is migrated from TS. Only a caller with no root (a test) reads the file
 * directly, as it stands; TS never sweeps GamesConfig/ at boot (the sidecar exit contract).
 */
export function createGameConfigs(deps: {
  config: Pick<GlobalConfigSlice, 'getSettings'>
  /**
   * The boot's store root (85-15): the settings documents are read through its mirror, which the
   * shell's writes reach. Absent (a test), a file is read as it stands.
   */
  root?: SettingsDocRoot
  /** The boot's path roots: the games-config folder, the config file and the prefix defaults. */
  paths: GameConfigPaths
  /** Defaults to the platform this process runs on; a test names one. */
  platform?: GameConfigPlatform
}): GameConfigs {
  const instances = new Map<string, GameConfigSlice>()
  const docs: SettingsDocRoot = deps.root ?? {}
  const platform = deps.platform ?? { isMac, isWindows }
  return {
    get: (appName) => {
      let instance = instances.get(appName)
      if (!instance) {
        instance = new GameConfigV0(
          appName,
          deps.config,
          docs,
          deps.paths,
          platform
        )
        instances.set(appName, instance)
      }
      return instance
    },
    forget: (appName) => {
      instances.delete(appName)
    }
  }
}
