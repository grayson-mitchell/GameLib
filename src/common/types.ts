import {
  GOGCloudSavesLocation,
  GogInstallInfo,
  GogInstallPlatform
} from './types/gog'
import {
  LegendaryInstallPlatform,
  LegendaryInstallInfo
} from './types/legendary'
import { NileInstallInfo, NileInstallPlatform } from './types/nile'
import type { SteamGameInfo } from './types/steam'
import type { GogGameInfo } from './types/gog'
import type { LegendaryGameInfo } from './types/legendary'
import type { NileGameInfo } from './types/nile'
import type { SideloadGameInfo } from './types/sideload'
import type { TrayIconVariant } from './trayIconVariant'
import type { SignInStore } from './signInState'
import type { TitleBarOverlay, Rectangle } from 'common/types/hostTypes'

export type Runner = 'legendary' | 'gog' | 'sideload' | 'nile' | 'steam'

/** A HowLongToBeat entry, hours per play style, as the wiki game info carries it. */
export interface HeroicHowLongToBeatEntry {
  completionist: number
  mainStory: number
  mainExtra: number
  gameId?: number
  gameName?: string
  gameImageUrl?: string
  gameWebLink?: string
}

// NOTE: Do not put enum's in this module or it will break imports

export type DialogType = 'MESSAGE' | 'ERROR'

export interface ButtonOptions {
  text: string
  onClick?: () => void
  // 37-02 (D-07): a serializable discriminator for a backend-composed
  // button. `onClick` is a function and does NOT survive the
  // `sendFrontendMessage('showDialog', ...)` structured-clone/JSON hop
  // (backend/dialog/dialog.ts) — a button built in the backend with only
  // `onClick` renders its text and does nothing once it reaches the
  // renderer. `action` is the serializable half: the renderer
  // (DialogHandler) maps a recognized literal back to a real handler
  // (e.g. `'steamSignIn'` -> `navigate('/login')`) before the button is
  // ever rendered. Never a URL or arbitrary string — an enum, so no
  // externally-influenced value can become a navigation target.
  // 260919-sch: also carries the VCRuntime download/skip and Snap-warning
  // suppress actions, moved off the native dialog shim onto this path.
  action?:
    | 'steamSignIn'
    | 'vcRuntimeDownload'
    | 'vcRuntimeSkip'
    | 'snapWarningSuppress'
  // Visual emphasis only. Serializable (survives the backend showDialog hop
  // like `action`). Absent = the default secondary-outline look.
  variant?: 'primary' | 'danger'
  // Marks the button that receives focus when the dialog opens (the safe
  // default of a destructive confirmation). Serializable like `variant`.
  autoFocus?: boolean
}

export type LaunchParams = {
  appName: string
  launchArguments?: LaunchOption
  runner: Runner
  skipVersionCheck?: boolean
  args?: string[]
}

export type LaunchOption =
  | BaseLaunchOption
  | AltExeLaunchOption
  | DLCLaunchOption

// Option to append extra parameters to the launch command
interface BaseLaunchOption {
  type?: 'basic'
  name: string
  parameters: string
}

// Option to launch an alternative executable instead
interface AltExeLaunchOption {
  type: 'altExe'
  executable: string
}

// Option to launch a DLC (another game) instead of the base game
interface DLCLaunchOption {
  type: 'dlc'
  dlcAppName: string
  dlcTitle: string
}

interface About {
  description: string
  shortDescription: string
}

export type AppManagementStatus =
  | 'granted'
  | 'denied'
  | 'unknown'
  | 'not-needed'

export type Release = {
  type: 'stable' | 'beta'
  html_url: string
  name: string
  tag_name: string
  published_at: string
  prerelease: boolean
  id: number
  body?: string
}

export type ExperimentalFeatures = {
  cometSupport: boolean
  umuSupport?: boolean
}

export interface AppSettings extends GameSettings {
  notifyHumbleExpirations: boolean
  // Phase 57 D-09: opt-in known-fix report sharing (macOS only); off by default
  shareDetectedFixes: boolean
  addDesktopShortcuts: boolean
  addStartMenuShortcuts: boolean
  addSteamShortcuts: boolean
  altGogdlBin: string
  altCometBin: string
  altLegendaryBin: string
  altNileBin: string
  autoUpdateGames: boolean
  checkForUpdatesOnStartup: boolean
  checkUpdatesInterval: number
  customWinePaths: string[]
  trayIconVariant: TrayIconVariant
  defaultInstallPath: string
  defaultSteamPath: string
  // Absolute path to a user-chosen image used as the Manage Accounts (Login)
  // screen background. Empty string = use the bundled default artwork.
  loginBackgroundPath: string
  sharedWinePrefix: string
  defaultWinePrefix: string // only here for backwards compatibility, don't use in new code
  defaultWinePrefixDir: string
  disableController: boolean
  disablePlaytimeSync: boolean
  disableLogs: boolean
  disableAnimations: boolean
  disableGOGPresence: boolean
  downloadNoHttps: boolean
  downloadProtonToSteam: boolean
  enableSteamNativeInstall: boolean
  // quick 261106-s3n: OPTIONAL and deliberately absent from config.ts defaults;
  // unset means "follow enableSteamNativeInstall" (isSteamNativeDeleteEnabled).
  enableSteamNativeDelete?: boolean
  steamExperimentalInstallApp: boolean
  egsLinkedPath: string
  enableUpdates: boolean
  exitToTray: boolean
  gamepadRepeatDelay: number
  gamepadInitialRepeatDelay: number
  noTrayIcon: boolean
  experimentalFeatures?: ExperimentalFeatures
  framelessWindow: boolean
  focusRow: FocusRowSelection
  // 49-07 (D-10): the stores whose not-connected Library notice the user dismissed.
  // Renderer-owned: written only through `setSetting` by `GlobalState`; the sidecar
  // sign-in pass never reads or writes it. Absent on an existing profile = `[]`.
  dismissedSignInNotices: SignInStore[]
  hideChangelogsOnStartup: boolean
  hideWindowOnProtocolLaunch: boolean
  maxWorkers: number
  minimizeOnLaunch: boolean
  startInConsoleMode: boolean
  startInTray: boolean
  allowInstallationBrokenAnticheat: boolean
  verboseLogs: boolean
  showValveProton: boolean
  steamGridDbApiKey: string
}

// 48-02: the persisted focus-row pick. `kind` scopes which facet the `value`
// belongs to; `value` is validated at the selector boundary
// (`isValidFocusRowSelection`, defined in `common/focusRowMigration.ts` and
// re-exported by FocusRowStrip/focusRowSelectors.ts), not
// here -- this type alone cannot express "a non-empty string" or "one of
// the four kind literals" over an untrusted persisted value.
export type FocusRowKind = 'view' | 'collection' | 'store' | 'runnability'
export type FocusRowSelection = { kind: FocusRowKind; value: string } | null

export type ExecResult = {
  stderr: string
  stdout: string
  fullCommand?: string
  error?: string
  abort?: boolean
  /**
   * Set by a repair/verify that was handed to the Steam client (a steam:// link, or a validate
   * Steam did not finish while GameLib watched). The work is not known to be done, so the
   * dispatcher skips its "Finished Repairing" notification (quick 261120-p2j).
   */
  handedOffToSteam?: boolean
  /**
   * Set only by the bridge verify: true when it re-fetched damaged files, false for a clean tree.
   * The dispatcher's finished copy reads it (`All files verified` / `Repaired damaged files`);
   * absent, it keeps the generic "Finished Repairing" (95.3-16).
   */
  repaired?: boolean
  /**
   * Set by an uninstall that declined and changed nothing. The Rust
   * uninstall (`gamelib-app`) then skips all post-uninstall cleanup
   * (quick 261107-td5).
   */
  refused?: boolean
  /**
   * Set by an uninstall whose delete errored and may be partial. The Rust
   * uninstall keeps settings/prefix/fix file and clears the status so the
   * user can retry (quick 261108-anw). Distinct from `refused` (nothing
   * changed).
   */
  failed?: boolean
}

/**
 * How one Verify ended, as the `repair` channel answers it (quick 261227-hqh). For Epic and GOG,
 * `clean`, `repaired` and `finished` mean that the store helper's output says its check ran to the
 * end; for Amazon, `clean` and `repaired` come from GameLib's own check of the files. A run that
 * says nothing of the sort is `unconfirmed`. `partlyChecked` is a Steam
 * bridge Verify that skipped a depot: what it could check is fine now, the rest was not looked at.
 * `needsSteamRestart` and `needsSteamSignIn` are a game GameLib installed that the running Steam has not
 * loaded yet: nothing was checked.
 */
export type VerifyResult = {
  outcome:
    | 'clean'
    | 'repaired'
    | 'finished'
    | 'unconfirmed'
    | 'partlyChecked'
    | 'failed'
    | 'notEnoughSpace'
    | 'busy'
    | 'handedOffToSteam'
    | 'needsSteamRestart'
    | 'needsSteamSignIn'
    | 'stopped'
    | 'offline'
  /** The damaged files put right: only with `repaired`, where the store counts them. */
  files?: number
  /** The free disk space the store asks for: only with `notEnoughSpace`, where it is known. */
  neededBytes?: number
}

/** How one Wine or Proton install ended, as `installWineVersion` answers it (quick 261227-hqh). */
export type WineInstallResult = {
  outcome: 'success' | 'abort' | 'error'
  /** The step that failed: only with `error`. */
  step?: 'download' | 'noLink' | 'checksum' | 'unpack' | 'files' | 'other'
}

export interface ExtraInfo {
  about?: About
  reqs: Reqs[]
  releaseDate?: string
  storeUrl?: string
  changelog?: string
  genres?: string[]
}

/**
 * Phase 70 (D-01, D-06): the fields every store's game shares. Per-store
 * members (`SteamGameInfo` etc., in `common/types/<store>.ts`) extend this
 * with a literal `runner` and their store-only fields.
 */
export interface GameInfoCore {
  runner: Runner
  store_url?: string
  app_name: string
  art_cover: string
  art_logo?: string
  art_background?: string
  art_icon?: string
  art_square: string
  cloud_save_enabled?: boolean
  developer?: string
  extra?: ExtraInfo
  folder_name?: string
  install: Partial<InstalledInfo>
  is_installed: boolean
  // NOTE: This is the save folder without any variables filled in...
  save_folder?: string
  title: string
  canRunOffline: boolean
  thirdPartyManagedApp?: string
  is_mac_native?: boolean
  /** MAC32-01: resolved macOS build architecture. Absent key / 'unknown' means
   * "not resolved" — a missing or blank Steam `osarch` tag is NEVER coerced to
   * '32' (the documented false-32-bit-flag trap). '32' routes the game to the
   * CrossOver/Wine bottle (32-bit dropped in Catalina/2019); '64' and 'unknown'
   * both stay on native macOS handling. */
  mac_arch?: '32' | '64' | 'unknown'
  is_linux_native?: boolean
  /** D-17: Windows-depot availability signal, mirroring
   * `SteamMetadataCacheEntry.is_windows_native`. Sourced from
   * `data.platforms.windows` on the SAME `appdetails` response that already
   * yields `data.platforms.mac` / `data.platforms.linux` — persisted by
   * 34.13-02, hydrated onto `GameInfo` in `library.ts`. Load-bearing
   * contract: only `=== true` permits offering a Windows install. `undefined`
   * means "never captured" (pre-34.13 cache entries) and MUST NOT be coerced
   * to available — forcing a Windows install of a game with no Windows depot
   * is an explicitly Deferred Idea. Per the UI-SPEC, the Windows `MenuItem`
   * is ABSENT (never present-but-disabled) when this is not `=== true`. */
  is_windows_native?: boolean
  /** Quick 261029-sbi: Metacritic score (1..100). Set only for Steam, from
   * steamMetadataStore (PICS / appdetails). `undefined` means unknown, never
   * 0. Non-Steam scores come from the wiki cache in the renderer (see
   * librarySort.ts). */
  metacritic_score?: number
  description?: string
  //used for store release versions. if remote !== local, then update
  version?: string
  overrides?: {
    title?: string
    art_cover?: string
    art_square?: string
  }
}

/** Phase 70 (D-02): runner literal to its per-store member. */
export interface GameInfoByRunner {
  steam: SteamGameInfo
  gog: GogGameInfo
  legendary: LegendaryGameInfo
  nile: NileGameInfo
  sideload: SideloadGameInfo
}

/**
 * Phase 70 (D-01): the flat discriminated union over `runner`. Narrow with
 * `isStoreGame` / `asStoreGame` (or a `runner` check) before reading a
 * store-only field.
 */
export type GameInfo =
  | SteamGameInfo
  | GogGameInfo
  | LegendaryGameInfo
  | NileGameInfo
  | SideloadGameInfo

export interface GameSettings {
  autoInstallDxvk: boolean
  autoInstallVkd3d: boolean
  autoInstallDxvkNvapi: boolean
  autoSyncSaves: boolean
  battlEyeRuntime: boolean
  DXVKFpsCap: string //Entered as string but used as number
  eacRuntime: boolean
  enableDXVKFpsLimit: boolean
  enableEsync: boolean
  enableFSR: boolean
  enableMsync: boolean
  enableFsync: boolean
  enableWineWayland: boolean
  enableHDR: boolean
  enableWoW64: boolean
  gamescope: GameScopeSettings
  enviromentOptions: EnviromentVariable[]
  ignoreGameUpdates: boolean
  language: string
  launcherArgs: string
  lastUsedLaunchOption?: LaunchOption
  maxSharpness?: number
  nvidiaPrime: boolean
  offlineMode: boolean
  otherOptions?: string //deprecated
  preferSystemLibs: boolean
  showFps: boolean
  showMangohud: boolean
  targetExe: string
  useGameMode: boolean
  wineCrossoverBottle: string
  // Phase 59 (D-14): per-game Steam bridge engine override id; parsed by the Rust `gamelib-engine` `ids` module (twin: `parseEngineOverride`), never a path.
  steamEngineOverride?: string
  // Phase 61 (D-08): per-game engine override id for every store; parsed by the Rust `gamelib-engine` `ids` module (twin: `parseEngineOverride`), never a path. Absent means derived from wineVersion at read time.
  engineOverride?: string
  /**
   * Phase 60 D-02: per-game Steam overlay toggle. Undefined means automatic.
   * The user's on/off beats a known fix in both directions (D-03).
   */
  steamOverlayOverride?: 'automatic' | 'on' | 'off'
  /**
   * quick 261117-q1t: a Steam game launches without the Steam app on Play, on every system
   * where the backend verdict applies (quick 261229-vij). Distinct from offlineMode, which
   * launcher.ts also forces on when the network is down. Undefined means off.
   */
  launchWithoutSteam?: boolean
  winePrefix: string
  wineVersion: WineInstallation
  wrapperOptions: WrapperVariable[]
  savesPath: string
  gogSaves?: GOGCloudSavesLocation[]
  beforeLaunchScriptPath: string
  afterLaunchScriptPath: string
  verboseLogs: boolean
  advertiseAvxForRosetta: boolean
  enableQuickSavesMenu: boolean
}

export type Status =
  | 'installing'
  | 'importing'
  | 'updating'
  | 'launching'
  | 'playing'
  | 'uninstalling'
  | 'repairing'
  | 'done'
  | 'canceled'
  | 'moving'
  | 'queued'
  | 'error'
  | 'syncing-saves'
  | 'notAvailable'
  | 'notSupportedGame'
  | 'notInstalled'
  | 'installed'
  | 'redist'
  | 'drm-setup'
  // Phase 59 (D-05): the built-in Steam engine is downloading; context carries the percent
  | 'engine-download'
  | 'steam-starting'
  | 'extracting'
  | 'winetricks'

export interface GameStatus {
  appName: string
  progress?: InstallProgress
  folder?: string
  context?: string // Additional context e.g current step
  runner?: Runner
  status: Status
  /** True while the Steam client owns the download (steam://install hand-off):
   *  no queue element exists, and pause/cancel are not available from GameLib. */
  managedBySteam?: boolean
  /** Set by the renderer on a `redist` entry that an update went into (the game's setup): its end is the update's end. */
  endsUpdate?: boolean
}

export interface InstallProgress {
  bytes: string
  eta: string
  folder?: string
  percent?: number
  downSpeed?: number
  diskSpeed?: number
  file?: string
}
export interface InstalledInfo {
  manifest?: {
    disk_size: number
    download_size: number
    app_name: string
    languages: string[]
    versionEtag: string
    dependencies: string[]
    perLangSize: {
      [key: string]: {
        download_size: number
        disk_size: number
      }
    }
  }
  executable: string
  install_path: string
  install_size: string
  is_dlc: boolean
  version: string
  platform: InstallPlatform
  appName?: string
  language?: string // For GOG games
  branch?: string // GOG beta channels
}

export interface Reqs {
  minimum: string
  recommended: string
  title: string
}

/**
 * The four directions `syncSaves` and `syncGOGSaves` accept: the closed list the `syncSaves` IPC schema decodes (`syncDirection` in
 * `common/types/ipc/runnerMisc.ts`) and the native `syncGOGSaves` handler checks (the crate's `SYNC_FLAGS`).
 */
export type SyncDirection =
  | '--skip-upload'
  | '--skip-download'
  | '--force-download'
  | '--force-upload'

export type UserInfo = {
  account_id: string
  displayName: string
  user: string
}
export interface WineInstallation {
  bin: string
  name: string
  type: 'wine' | 'proton' | 'crossover' | 'toolkit'
  lib?: string
  lib32?: string
  wineserver?: string
}

export interface InstallArgs {
  path: string
  platformToInstall: InstallPlatform
  installDlcs?: Array<string>
  sdlList?: string[]
  installLanguage?: string
  branch?: string
  build?: string
  dependencies?: string[]
  /** D-17: install-time override that routes a Steam install into the
   * `GameLibSteam` Wine bottle instead of native macOS handling, EVEN THOUGH
   * `platformToInstall` is hardcoded `'Windows'` for every Steam install
   * already (`installSteamGame()`). This is a SEPARATE field, deliberately —
   * `platformToInstall === 'Windows'` cannot distinguish a user's deliberate
   * bottle choice from that legacy default, and the Steam backend reads
   * `platformToInstall` nowhere, so reinterpreting it would route every
   * mac-native install into the bottle. Value contract: only `=== true`
   * overrides; `undefined` and `false` are both "legacy routing,
   * byte-identical to today" (the invariant 34.13-06's regression guard
   * pins). 34.13-08 is the sole writer; 34.13-06 is the sole reader. Plain
   * `boolean` by design — it carries no path, name or command, so it can
   * only SELECT among `SteamGame.install()`'s four existing branches, never
   * widen the install surface. */
  steamForceWindowsViaBottle?: boolean
  /** The complete set of opt-in Steam DLC appIds the user wants enabled (quick 261122-rgi).
   * Absent means no choice was made: a fresh install enables none, an update keeps what is
   * installed. Steam only; other runners ignore it. */
  steamOptInDlc?: string[]
}

export interface InstallParams extends InstallArgs {
  appName: string
  gameInfo: GameInfo
  runner: Runner
  size?: string
  /**
   * Set only by the update check's auto-update (Rust). Tells the store manager no user is present, so it
   * must not prompt, sign in interactively or unlock the Keychain gate.
   */
  unattended?: boolean
}

export interface UpdateParams {
  appName: string
  runner: Runner
  gameInfo: GameInfo
  installDlcs?: Array<string>
  installLanguage?: string
  build?: string
  branch?: string
  /** The complete set of opt-in Steam DLC appIds the user wants enabled (quick 261122-rgi).
   * Absent means no choice was made: a fresh install enables none, an update keeps what is
   * installed. Steam only; other runners ignore it. */
  steamOptInDlc?: string[]
}

/** The handle shape a spawned child is reported through (structurally the runner's ChildHandle). */
interface SpawnedChildHandle {
  readonly pid: number | undefined
  readonly exitCode: number | null
  readonly signalCode: NodeJS.Signals | null
  kill(signal?: NodeJS.Signals): boolean
}

interface CallRunnerOptions {
  logMessagePrefix?: string
  /**
   * Phase 88.2 D-02 (88.2-08, 88.2-22): the name of the Rust sanitizer that rewrites the runner's output before any log write.
   * `'gogAuth'` and `'nileAuth'` redact the token keys of the GOG and Amazon auth output; Rust applies the sanitizer, so a
   * caller can no longer hand a function. The observer (`onOutput`) still gets the raw chunk.
   */
  logSanitizer?: 'gogAuth' | 'nileAuth'
  env?: Record<string, string> | NodeJS.ProcessEnv
  wrappers?: string[]
  onOutput?: (output: string, child: SpawnedChildHandle) => void
  abortId?: string
  /**
   * Phase 72 D-13: key the spawned child is recorded under in the runner's tracked registry
   * (what `killTracked({ runner, key })` matches). Defaults to the abort id for
   * `callRunner`; callers whose command carries no app name (sideload) pass it.
   */
  trackKey?: string
  cwd?: string
  /**
   * For background probes that classify a runner's output themselves (via
   * `onOutput`) and must never raise a modal (49-SPEC P2). When true,
   * `callRunner` calls `errorHandler` at neither its `close` site nor its
   * `.catch` site. It does not change logging, abort handling, the in-flight
   * join, or the `ExecResult` shape.
   */
  skipErrorHandler?: boolean
  /**
   * Phase 88.2 D-05: `'game'` runs the child as a Game-class process (one that outlives GameLib and is not reaped at exit).
   * Only a manager's own game launch sets it (the five launch spawns); installs, auth, lists and the Steam bridge leave it
   * unset and stay Helper class.
   */
  spawnClass?: 'game'
}

export interface EnviromentVariable {
  key: string
  value: string
}

export interface WrapperVariable {
  exe: string
  args: string
}

type AntiCheat =
  | 'Arbiter'
  | 'BattlEye'
  | 'Denuvo Anti-Cheat'
  | 'Easy Anti-Cheat'
  | 'EQU8'
  | 'FACEIT'
  | 'FairFight'
  | 'Mail.ru Anti-Cheat'
  | 'miHoYo Protect'
  | 'miHoYo Protect 2'
  | 'NEAC Protect'
  | 'Nexon Game Security'
  | 'nProtect GameGuard'
  | 'PunkBuster'
  | 'RICOCHET'
  | 'Sabreclaw'
  | 'Treyarch Anti-Cheat'
  | 'UNCHEATER'
  | 'Unknown (Custom)'
  | 'VAC'
  | 'Vanguard'
  | 'Warden'
  | 'XIGNCODE3'
  | 'Zakynthos'

export interface AntiCheatInfo {
  status: 'Broken' | 'Denied' | 'Working' | 'Running' | 'Supported'
  anticheats: AntiCheat[]
  notes: string[]
  native: boolean
  storeIds: {
    epic?: {
      namespace: string
      slug: string
    }
    steam?: string
  }
  reference: string
  updates: AntiCheatReference[]
}

interface AntiCheatReference {
  name: string
  date: string
  reference: string
}

export type RuntimeName = 'eac_runtime' | 'battleye_runtime' | 'umu'

export type RecentGame = {
  appName: string
  title: string
  /**
   * The runner that owns this game. OPTIONAL because a stored entry may lack
   * it. A consumer that needs a runner must therefore handle its absence; the
   * shell's tray does not read such an entry at all (D-982-02).
   *
   * `recent::add` in the Rust `gamelib-info` crate (reached through the
   * `addRecentGame` shim, `backend/info/recentGames.ts`) is the ONLY writer that populates this. It always had the value: its argument is a `GameInfo`,
   * which carries `runner` as a required field, and the write used to discard it.
   *
   * DELIBERATELY inherited by `HiddenGame`/`FavouriteGame` below, and
   * deliberately never populated by either. Their only writers
   * (`libraryState`'s `hideGame`/`addGameToFavourites`) build a literal from
   * two scalar string arguments with no `GameInfo` in scope, so there is no
   * value they could put here even by accident. Verified by census before this
   * field was added, rather than assumed: the aliases were kept intact instead
   * of being split into three separate types.
   */
  runner?: Runner
}

export type HiddenGame = RecentGame

export type FavouriteGame = HiddenGame

export type RefreshOptions = {
  checkForUpdates?: boolean
  fullRefresh?: boolean
  library?: Runner | 'all'
  runInBackground?: boolean
}

export interface WineVersionInfo extends VersionInfo {
  isInstalled: boolean
  hasUpdate: boolean
  installDir: string
}

export type GamepadActionStatus = Record<
  ValidGamepadAction,
  {
    // handles basic repeat delay
    triggeredAt: { [key: number]: number }
    repeatDelay: false | number
    // for initial post activation delay
    activationDelay?: false | number
    hasRepeated?: boolean
  }
>

export type ValidGamepadAction = GamepadActionArgs['action']

export type GamepadActionArgs =
  | GamepadActionArgsWithMetadata
  | GamepadActionArgsWithoutMetadata

interface GamepadActionArgsWithMetadata {
  action: 'leftClick' | 'rightClick'
  metadata: {
    elementTag: string
    x: number
    y: number
  }
}

interface GamepadActionArgsWithoutMetadata {
  action:
    | 'padUp'
    | 'padDown'
    | 'padLeft'
    | 'padRight'
    | 'leftStickUp'
    | 'leftStickDown'
    | 'leftStickLeft'
    | 'leftStickRight'
    | 'rightStickUp'
    | 'rightStickDown'
    | 'rightStickLeft'
    | 'rightStickRight'
    | 'mainAction'
    | 'back'
    | 'altAction'
    | 'esc'
    | 'tab'
    | 'shiftTab'
    | 'keyboardClick'
    | 'guide'
  metadata?: undefined
}

export type InstallPlatform =
  | LegendaryInstallPlatform
  | GogInstallPlatform
  | NileInstallPlatform
  | 'Browser'

export type ConnectivityStatus = 'offline' | 'check-online' | 'online'

/**
 * What the shell's connectivity owner (Rust, `connectivity_native.rs`) tells the renderer about connectivity, both pushed ('connectivity-changed')
 * and pulled ('get-connectivity-status'). A push and a pull reply reach the webview by
 * different routes, so arrival order says nothing about which is newer: `seq` (one per publish,
 * within one `epoch` = one shell process) does.
 */
export interface ConnectivitySnapshot {
  status: ConnectivityStatus
  retryIn: number
  epoch: string
  seq: number
}

export type DMStatus = 'done' | 'error' | 'abort' | 'paused'
export interface DMQueueElement {
  type: 'update' | 'install'
  params: InstallParams
  addToQueueTime: number
  startTime: number
  endTime: number
  status?: DMStatus
  /**
   * Set when the user pressed pause on this download, so it stays paused after a relaunch, and by the
   * queue on a Steam download from an earlier session that it moved past. Any entry can carry it.
   */
  userPaused?: boolean
  /** Set by the queue on a GOG game that needs none of the redistributables it has queued. */
  needsNoRedist?: boolean
  /** Set by the queue on a finished entry whose store never said that every file arrived. */
  unconfirmed?: boolean
}

type ProtonVerb =
  | 'run'
  | 'waitforexitandrun'
  | 'runinprefix'
  | 'destroyprefix'
  | 'getcompatpath'
  | 'getnativepath'

export type WineCommandArgs = {
  commandParts: string[]
  wait?: boolean
  protonVerb?: ProtonVerb
  gameSettings?: GameSettings
  gameInstallPath?: string
  installFolderName?: string
  options?: CallRunnerOptions
  startFolder?: string
  skipPrefixCheckIKnowWhatImDoing?: boolean
  ignoreLogging?: boolean
  /**
   * Opt-in: called once with the spawned wine child, synchronously after `spawn`. Lets a caller
   * that races the child against its own deadline `unref()` the child and its stdio so a hung
   * child cannot hold the sidecar's event loop open past stdin EOF (quick 261025-rkj WR-01).
   * Omitted by every other caller, whose behaviour is unchanged.
   */
  onSpawn?: (child: SpawnedChildHandle) => void
  /**
   * Opt-in: settle on the wine child's `exit` (plus a short drain grace) instead of `close`.
   * `close` waits for every holder of the stdout/stderr pipes to exit, and the wineserver that
   * the call itself starts inherits them and lingers ~3 s after the last client leaves (longer
   * while wineboot/winedevice are alive), so every call costs seconds beyond the command's own
   * runtime. Omitted by every other caller, whose behaviour is unchanged.
   */
  resolveOnExit?: boolean
}

export interface ImportGameArgs {
  appName: string
  path: string
  runner: Runner
  platform: InstallPlatform
  winePrefix?: string
  wineVersion?: WineInstallation
  wineCrossoverBottle?: string
  /** Phase 61 D-17: engine id chosen at import; the backend computes the bottle. */
  engineOverride?: string
}

export interface MoveGameArgs {
  appName: string
  path: string
  runner: Runner
}

/** A folder an interrupted move left behind, from GameLib's own record of the move. */
export interface InterruptedMove {
  /** Names the record; the renderer never sends a folder to delete. */
  id: string
  folder: string
  /** The `moveInstall` path that resumes the move, or null when it cannot go on. */
  resumeInto: string | null
}

export interface DiskSpaceData {
  free: number
  diskSize: number
  message: string
  validPath: boolean
  validFlatpakPath: boolean
}

export type StatusPromise = Promise<{ status: 'done' | 'error' | 'abort' }>

// `publisher`/`year` are deliberately NOT split out into their own fields --
// they stay embedded in `title` exactly as winetricks printed them (e.g.
// "Adobe AIR (Adobe, 2019)"). With no publisher/year extraction there is no
// leading `(` to anchor a regex on, which is what makes it structurally
// impossible to truncate a title that carries its own parentheses (e.g.
// "All codecs (dirac, ffdshow, ...) except wmp (various, 1995-2009)" --
// quick-260915-ajd F-12). If a later plan adds `publisher`/`year`, it MUST
// anchor on the LAST parenthesised group preceding the optional trailing
// `[flags]`, never the first.
export interface WinetricksComponent {
  verb: string
  title: string
  category: string
  cached: boolean
  // The four fields below are added by Phase 45 Plan 01 (D-01/D-02) but are left
  // unpopulated by this plan -- a later plan in this phase sources and fills them.
  publisher?: string
  year?: string
  media?: string
  conflicts?: string[]
  homepage?: string
  needsGui?: boolean
}

/** One in-flight (or finished) verb's lifecycle state inside a `WinetricksQueueRun`. */
export type WinetricksVerbOutcome =
  | 'pending'
  | 'installing'
  | 'installed'
  | 'failed'
  | 'cancelled'

/** Classifies a single line of raw winetricks stdout/stderr for display (Phase 45 D-16). */
type WinetricksLogLineKind =
  | 'progress'
  | 'noise'
  | 'info'
  | 'environment'
  | 'error'

export interface WinetricksLogLine {
  kind: WinetricksLogLineKind
  text: string
  percent?: number
}

/** One sequential-install run across a batch of verbs for a single game (D-11). */
export interface WinetricksQueueRun {
  runId: number
  runner: Runner
  appName: string
  verbs: string[]
  outcomes: Record<string, WinetricksVerbOutcome>
  currentVerb: string
  status: 'running' | 'done'
  cancelRequested: boolean
  log: WinetricksLogLine[]
}

/** Environment-level warnings surfaced alongside a queue run (D-16, populated by a later plan). */
export interface WinetricksEnvironmentReport {
  unsupportedWineVersion: string | null
  missingDependencies: string[]
}

/** The full winetricks-queue state for one game, as pushed via `winetricksQueueChanged`. */
export interface WinetricksQueueState {
  runner: Runner
  appName: string
  run: WinetricksQueueRun | null
  busy: boolean
  environment: WinetricksEnvironmentReport
  // 261011-nqe: a process-wide snapshot sequence number, strictly increasing
  // with every `getState()` call. The reply (invoke path) and the pushes
  // (event path) for the same run arrive by two independent channels with no
  // ordering between them -- a renderer holding two states for one game can
  // use this to tell which is newer, whichever order they arrived in.
  revision: number
}

export type WinetricksApplyResult =
  | { accepted: true; state: WinetricksQueueState }
  | { accepted: false; reason: 'busy' | 'invalid'; detail: string }

// Not exported (86-24): the TS wiki module that imported these wiki source shapes is deleted, so they
// are used only by `WikiInfo` below (`pnpm find-deadcode`).
interface GameScoreInfo {
  score: string
  urlid: string
}
export interface PCGamingWikiInfo {
  steamID: string
  howLongToBeatID: string
  metacritic: GameScoreInfo
  opencritic: GameScoreInfo
  igdb: GameScoreInfo
  direct3DVersions: string[]
  genres: string[]
  releaseDate: string[]
}

interface AppleGamingWikiInfo {
  crossoverRating: string
  wineRating: string
  crossoverLink: string
}

interface CodeweaversInfo {
  macRating: number | null
  linuxRating: number | null
  slug: string
}

interface GamesDBInfo {
  steamID: string
}

interface SteamInfo {
  compatibilityLevel: string | null
  steamDeckCatagory: number | null
}

/**
 * Outcome of a single wiki sub-lookup.
 *
 * Exists because `null` used to mean three different things — the request FAILED, the
 * game genuinely is not on that wiki, or it was found but carried nothing. Collapsing
 * them made a PCGamingWiki outage indistinguishable from "this game has no extra info",
 * and the game page's answer to both was to hide the Extra info tab entirely. A real
 * 403 (see `backend/utils.ts`'s User-Agent note) therefore presented as a silent,
 * unfalsifiable absence for every game in the library.
 *
 * `skipped` is distinct from `notfound` on purpose: HowLongToBeat takes its ID FROM the
 * PCGamingWiki result, so when that lookup errors HLTB never issues a request at all.
 * Reporting that as `notfound` would blame HLTB for PCGamingWiki's failure.
 */
type WikiSourceOutcome = 'ok' | 'notfound' | 'error'
type HowLongToBeatOutcome = 'ok' | 'notfound' | 'skipped'

// Not exported: used only within this module (ts-prune / `pnpm find-deadcode`
// flagged the previously-exported form as a used-in-module finding -- there
// is no external consumer, so the export served no purpose). Shared-contract
// caution (common/types.ts) applied: checked for a "reserved for" intent
// signal before un-exporting -- none found, this is an ordinary internal
// field type of `WikiInfo` below, not deliberate API surface.
interface WikiFetchStatus {
  pcgamingwiki: WikiSourceOutcome
  howlongtobeat: HowLongToBeatOutcome
}

export interface WikiInfo {
  pcgamingwiki: PCGamingWikiInfo | null
  applegamingwiki: AppleGamingWikiInfo | null
  codeweavers: CodeweaversInfo | null
  howlongtobeat: HeroicHowLongToBeatEntry | null
  gamesdb: GamesDBInfo | null
  steamInfo: SteamInfo | null
  umuId: string | null
  /**
   * OPTIONAL deliberately: `wikiGameInfoStore` is a 30-day cache, so entries written
   * before this field existed are still live and must keep type-checking. Treat absent
   * as "unknown outcome" rather than assuming success.
   */
  fetchStatus?: WikiFetchStatus
}

/**
 * Defines from where the version comes
 */
export type Type =
  | 'Wine-GE'
  | 'GE-Proton'
  | 'Proton'
  | 'Wine-Lutris'
  | 'Wine-Kron4ek'
  | 'Wine-Crossover'
  | 'Wine-Staging-macOS'
  | 'Game-Porting-Toolkit'
  | 'Proton-CachyOS'

/**
 * Interface contains information about a version
 * - version
 * - type (wine, proton, lutris, ge ...)
 * - date
 * - download link
 * - checksum link
 * - size (download and disk)
 */
interface VersionInfo {
  version: string
  type: Type
  date: string
  download: string
  downsize: number
  disksize: number
  checksum: string
  release_notes_link: string
}

export type WineManagerStatus =
  | { status: 'idle' | 'unzipping' }
  | { status: 'downloading'; percentage: number; avgSpeed: number; eta: string }

export interface WineManagerUISettings {
  value: string
  type: Type
}

export type DownloadManagerState = 'idle' | 'running' | 'paused' | 'stopped'

export interface WindowProps extends Rectangle {
  maximized: boolean
  frame?: boolean
  titleBarStyle?: 'default' | 'hidden' | 'hiddenInset'
  titleBarOverlay?: TitleBarOverlay | boolean
}

interface GameScopeSettings {
  enableUpscaling: boolean
  enableLimiter: boolean
  enableForceGrabCursor: boolean
  windowType: string
  gameWidth: string
  gameHeight: string
  upscaleWidth: string
  upscaleHeight: string
  upscaleMethod: string
  fpsLimiter: string
  fpsLimiterNoFocus: string
  additionalOptions: string
}

export type InstallInfo =
  | LegendaryInstallInfo
  | GogInstallInfo
  | NileInstallInfo

/**
 * What `getInstallInfo` answers instead of `null` when GameLib knows why the read failed: the store's server
 * certificate was refused.
 */
export interface InstallInfoFailure {
  failure: 'certificate'
}

type KnownFixRegistryView = 32 | 64

interface KnownFixRegistryEntry {
  key: string
  name: string
  type: 'REG_DWORD' | 'REG_SZ'
  value: number | string
  views?: KnownFixRegistryView[]
}

/**
 * Tier 1 known fix: `<appName>-<store>.json`. Heroic-format keys plus
 * `launchNotice`. May come from the local, bundled or remote layer, and is
 * filtered through an allow-list at every layer (quick 261025-vnf).
 */
export interface KnowFixesInfo {
  title: string
  notes?: Record<string, string>
  winetricks?: string[]
  runInPrefix?: string[]
  envVariables?: Record<string, string>
  wikiLink?: string
  /** UI text. Appended to the game page GameLib row's tooltip when the file
   * comes from the local or bundled layer (quick 261027-ch9), never remote. */
  launchNotice?: string
  /** Tier 1, only "32" is accepted. The macOS build is 32-bit (i386); honoured
   * only on Apple silicon (quick 261027-bqe). */
  macArch?: '32'
  /**
   * Tier 1, only "ceg" is accepted. The title's Windows exe carries Steam CEG,
   * so the bridge router treats it as a 'drm-wrapped' known-bad and routes it
   * to bottled Steam before any download, the same as a bundled allowlist
   * entry or a detected CEG verdict (quick 261027-gtd).
   */
  drm?: 'ceg'
  /**
   * Tier 1, only "off" is accepted: disables overlay injection for a title
   * known to break (Phase 60 D-03). Unrelated to tier-2 `overlays` /
   * `KnownFixOverlayEntry` (payload archives).
   */
  steamGameOverlay?: 'off'
  /** Tier 1 (quick 261029-mbl). Appended to the game's launch arguments;
   * mirrors protonfixes `append_argument`. */
  launchArgs?: string[]
  /** Tier 1 (quick 261029-mbl). Install-dir-relative exe launched instead of
   * the default; mirrors protonfixes `replace_command`. Shape-checked in the
   * validator, realpath-contained and existence-checked at launch. */
  exeOverride?: string
}

/**
 * Quick 261027-ch9: drives the game page GameLib row. Reports a local or
 * bundled known fix (tier 1 or tier 2); the remote layer never counts.
 */
export interface GamelibFixStatus {
  origin: 'local' | 'bundled'
  launchNotice?: string
}

/**
 * Tier 2 known fix profile: `<appName>-<store>.profile.json`. Read only from
 * the local and bundled layers, never the remote download directory
 * (decisions 1 and 6, quick 261025-vnf).
 */
/** Tier-2 `overlays` entry: names a GameLib catalogue id, never a URL. */
interface KnownFixOverlayEntry {
  id: string
  // Keep in sync with KnownFixOverlayTarget in common/knownFixOverlayCatalogue.
  target: 'gstreamer-plugin-path'
}

type KnownFixDllOverrideMode =
  | 'native'
  | 'builtin'
  | 'native,builtin'
  | 'builtin,native'
  | 'disabled'

interface KnownFixDllOverrideEntry {
  exe: string
  dlls: Record<string, KnownFixDllOverrideMode>
}

export interface KnownFixProfile {
  title?: string
  /** Link to the evidence for the fix (decision 3). */
  evidence?: string
  notes?: Record<string, string>
  /**
   * Registry values to set in the game's Wine prefix (the bridge bottle for
   * Steam) on every launch, for every store. Read only from
   * `<appName>-<store>.profile.json` (local/bundled). `views` defaults to both
   * 32 and 64. Applied on every launch.
   */
  registry?: KnownFixRegistryEntry[]
  /**
   * Per-exe DLL overrides (quick 261029-gow). Tier 2 only (local/bundled).
   * Compiles to `HKCU\Software\Wine\AppDefaults\<exe>\DllOverrides` REG_SZ
   * values because CrossOver's wine wrapper drops WINEDLLOVERRIDES (spike 031).
   * `exe` is a basename; there is no bottle-wide fallback. `disabled` writes
   * ''. Applied every launch, for every store. No reversal: turning the
   * profile off leaves written values, as for `registry`.
   */
  dllOverrides?: KnownFixDllOverrideEntry[]
  /**
   * Overlays to install on demand and put on a plugin path (quick
   * 261027-n77). Tier 2 only (local/bundled); each entry names an id in
   * GameLib's catalogue, which alone owns the download URL and the sums.
   */
  overlays?: KnownFixOverlayEntry[]
  /**
   * 228980 depot ids this title opts into beyond the automatic VC++/DirectX
   * set. Read only from `<appName>-<store>.profile.json` (local/bundled) and
   * only for depots the game itself declares (quick 261025-rkj).
   */
  steamSharedRedists?: string[]
  /**
   * Generic capabilities of GameLib's steam_api shim, keyed by feature name,
   * handed to the shim as `fix.<name>=` lines in `gamelib_bridge.cfg` (spike
   * 034). Steam bridge launches only.
   */
  shimFeatures?: KnownFixShimFeatures
}

interface KnownFixShimFeatures {
  /**
   * WGL extension tokens to hide from `wglGetExtensionsString{ARB,EXT}`. Each
   * entry is an exact token or a prefix ending in `*`.
   */
  'wgl.hideExtensions'?: string[]
}

export interface UploadedLogData {
  // Descriptive name of the log file (e.g. "Game log of ...")
  name: string
  // Token to modify the file (used to delete the log file on the server)
  token: string
  // Time the log file was uploaded (used to know whether it expired)
  uploadedAt: number
}

export interface SGDBGrid {
  id: number
  url: string
  thumb: string
}

export interface SGDBGame {
  id: number
  name: string
}
