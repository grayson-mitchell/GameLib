import { existsSync, mkdirSync } from 'graceful-fs'

import {
  AppSettings,
  GlobalConfigVersion,
  WineInstallation
} from 'common/types'
import { currentGlobalConfigVersion } from 'backend/constants/others'
import { migrateFocusRowSelection } from 'common/focusRowMigration'
import { migrateTrayIconVariant } from 'common/trayIconVariant'

import { readSettingsDoc, type SettingsDocRoot } from './stores/settingsDocs'
import { getDefaultWineBinary } from './utils/compatibility_layers'
import { isFlatpak, isLinux, isMac, isWindows } from './constants/environment'
import { join } from 'path'
import type { AppPaths } from './process/context'

/**
 * Factory default for defaultSteamPath. The root is already discovered by
 * the shell (plan 12 sets GAMELIB_STEAM_ROOT_DEFAULT on every sidecar spawn), so there is no
 * boot-time rustInvoke here: 'config' runs before 'rpc-server' and construction stays synchronous.
 * With no env (Jest, headless smoke) it is the plain per-OS fallback, mirroring Rust's no-candidate
 * fallback with no probing.
 */
export function steamRootDefault(
  userHome: string,
  env: NodeJS.ProcessEnv = process.env,
  platform: NodeJS.Platform = process.platform
): string {
  const fromShell = env.GAMELIB_STEAM_ROOT_DEFAULT?.trim()
  if (fromShell) return fromShell
  if (platform === 'win32') return join(env['PROGRAMFILES(X86)'] ?? '', 'Steam')
  if (platform === 'darwin') {
    return join(userHome, 'Library/Application Support/Steam')
  }
  return join(userHome, '.steam/steam')
}

type GlobalConfigPaths = Pick<
  AppPaths,
  | 'configPath'
  | 'gamesConfigPath'
  | 'userHome'
  | 'heroicInstallPath'
  | 'defaultWinePrefixDir'
  | 'sharedWinePrefix'
>

export interface GlobalConfigDeps {
  /** The boot's path roots: the config file, the games-config folder and the install/prefix defaults. */
  paths: GlobalConfigPaths
  /**
   * The boot's store root (85-15): config.json is read through its mirror, which the shell's
   * writes reach. Absent (a test), the file is read as it stands.
   */
  root?: SettingsDocRoot
}

/**
 * The global settings, read only: the shell is the one writer of config.json (98.1). Nothing here keeps
 * a copy of the document between reads.
 *
 * This can't be constructed directly. The boot's 'config' step builds the one instance with
 * `createGlobalConfig()`.
 * It automatically selects the appropriate config loader based on the config version.
 *
 * It also implements all the config features that won't change across versions.
 */
abstract class GlobalConfig {
  public abstract version: GlobalConfigVersion

  /** The settings documents of this boot (85-15): config.json is read through it. */
  protected readonly docs: SettingsDocRoot

  constructor(protected readonly deps: GlobalConfigDeps) {
    this.docs = deps.root ?? {}
  }

  /**
   * Gets the actual settings from the config file.
   * Read on every call, so a value the shell just wrote is the answer. With no document to read (a
   * unit test, or a boot write that failed), the factory defaults.
   *
   * @returns Settings present in config file.
   */
  public abstract getSettings(): AppSettings

  /**
   * Get default settings as if the user's config file doesn't exist.
   * Doesn't modify the parent object.
   * Doesn't access config files.
   *
   * @returns AppSettings
   */
  public abstract getFactoryDefaults(): AppSettings
}

class GlobalConfigV0 extends GlobalConfig {
  public version: GlobalConfigVersion = currentGlobalConfigVersion

  public getSettings(): AppSettings {
    if (!existsSync(this.deps.paths.gamesConfigPath)) {
      mkdirSync(this.deps.paths.gamesConfigPath, { recursive: true })
    }

    // Through the settings-document seam: the cell's view when the shell owns config.json, the file
    // itself otherwise (85-15).
    const stored = readSettingsDoc(this.docs, this.deps.paths.configPath)
    if (stored === undefined) {
      return this.getFactoryDefaults()
    }

    // A document with no defaultSettings (one the shell found unreadable reads as `{}`) is the
    // factory defaults, not a crash.
    const defaultSettings = (stored.defaultSettings ?? {}) as AppSettings

    // keep old setting value for backwards compatibility, always use defaultWinePrefixDir in new code
    if (!defaultSettings.defaultWinePrefixDir)
      defaultSettings.defaultWinePrefixDir = defaultSettings.defaultWinePrefix

    // fix relative paths
    const winePrefix = !isWindows
      ? defaultSettings?.winePrefix?.replace('~', this.deps.paths.userHome)
      : ''

    const settings = {
      ...this.getFactoryDefaults(),
      ...defaultSettings,
      winePrefix,
      // Read-side normalisers (D-11). The persisted `settings/global` v0->v1 migration already
      // wrote both properties; these calls remain for an unmigrated file that stayed read-only
      // (failed migration or a newer file), so the tray and focus row still resolve. Two derived
      // properties, one rule: each is derived from the RAW on-disk `defaultSettings`, must come
      // AFTER the merge spreads, and must never read the merge itself.
      // - `trayIconVariant`: legacy `darkTrayIcon` true -> 'dark', false -> 'light', neither ->
      //   'auto'. The factory default is 'auto', so migrating the merged object would always
      //   return that and discard a legacy `darkTrayIcon: true`.
      // - `focusRow`: seeded once (now in the v0->v1 migration) from legacy `libraryTopSection`, guarded by the PRESENCE of the
      //   `focusRow` key (a present `null` is a deliberate clear). The factory default is
      //   `focusRow: null`, which is indistinguishable from a deliberate clear, so migrating the
      //   merged object would always short-circuit on the presence guard and silently discard
      //   every legacy `libraryTopSection`. It is the LAST property.
      trayIconVariant: migrateTrayIconVariant(defaultSettings),
      focusRow: migrateFocusRowSelection(defaultSettings)
    } as AppSettings

    return settings
  }

  public getFactoryDefaults(): AppSettings {
    // @ts-expect-error FIXME: Settings values don't work like this in other parts of the codebase
    const defaultWine: WineInstallation = isWindows
      ? {}
      : getDefaultWineBinary()

    const settings: Partial<AppSettings> = {
      notifyHumbleExpirations: true,
      shareDetectedFixes: false,
      checkUpdatesInterval: 10,
      enableUpdates: false,
      addDesktopShortcuts: false,
      addStartMenuShortcuts: false,
      autoInstallDxvk: isLinux || isMac,
      autoInstallVkd3d: isLinux,
      autoInstallDxvkNvapi: isLinux,
      addSteamShortcuts: false,
      preferSystemLibs: false,
      checkForUpdatesOnStartup: !isFlatpak,
      autoUpdateGames: true,
      customWinePaths: [],
      defaultInstallPath: this.deps.paths.heroicInstallPath,
      focusRow: null,
      dismissedSignInNotices: [],
      trayIconVariant: 'auto',
      defaultSteamPath: steamRootDefault(this.deps.paths.userHome),
      loginBackgroundPath: '',
      defaultWinePrefix: this.deps.paths.defaultWinePrefixDir,
      defaultWinePrefixDir: this.deps.paths.defaultWinePrefixDir,
      hideChangelogsOnStartup: false,
      language: 'en',
      maxWorkers: 0,
      minimizeOnLaunch: false,
      nvidiaPrime: false,
      enviromentOptions: [],
      wrapperOptions: [],
      showFps: false,
      useGameMode: isFlatpak,
      wineCrossoverBottle: 'GameLib',
      winePrefix: isWindows ? '' : this.deps.paths.sharedWinePrefix,
      wineVersion: defaultWine,
      enableEsync: true,
      enableFsync: isLinux,
      enableMsync: isMac,
      enableWineWayland: false,
      enableHDR: false,
      enableWoW64: false,
      eacRuntime: isLinux,
      gamepadRepeatDelay: 50,
      gamepadInitialRepeatDelay: 300,
      battlEyeRuntime: isLinux,
      framelessWindow: false,
      hideWindowOnProtocolLaunch: true,
      beforeLaunchScriptPath: '',
      afterLaunchScriptPath: '',
      disableUMU: false,
      verboseLogs: true,
      downloadProtonToSteam: false,
      enableSteamNativeInstall: true,
      steamExperimentalInstallApp: false,
      advertiseAvxForRosetta: isMac && defaultWine.type === 'toolkit',
      noTrayIcon: false,
      showValveProton: false,
      steamGridDbApiKey: '',
      disableGOGPresence: false
    }
    // @ts-expect-error TODO: We need to settle on *one* place to define settings defaults
    return settings
  }
}

/**
 * The instance methods non-test backend code calls on the global config. Consumers declare
 * their dependency as this slice (or a narrower Pick of it), never the whole class.
 */
export type GlobalConfigSlice = Pick<
  GlobalConfig,
  'getSettings' | 'getFactoryDefaults'
>

/**
 * Builds the global config handler. Called once by the boot's 'config' step; the instance is then
 * handed to every consumer as `GlobalConfigSlice`. Nothing is migrated or guarded here: the shell
 * migrated config.json at boot (store_boot, 85-15) and refuses a write to a newer one (85-16). A
 * single loader serves every version: a newer file loads what this build understands (D-03)
 * instead of crashing on an unknown version.
 */
export function createGlobalConfig(deps: GlobalConfigDeps): GlobalConfig {
  return new GlobalConfigV0(deps)
}

export { GlobalConfig }
