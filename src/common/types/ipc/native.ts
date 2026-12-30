/**
 * Typing-only declarations for the channels the Rust native router owns (Phase 83, D-01), the
 * ones listed in `nativeChannels.json`. There is no zod here: the Rust serde args type is the
 * schema authority for a native channel (D-07), and the manifest's valid/invalid vectors pin it.
 *
 * The keys below must equal the manifest's channels by kind (`ipcDomainCensus` test (e)): invoke
 * channels in `NativeAsync`, send channels in `NativeSync`.
 */
import type { RunsForMeState } from '../../runsForMe'
import type {
  AntiCheatInfo,
  AppManagementStatus,
  AppSettings,
  GameSettings,
  ImportGameArgs,
  ConnectivitySnapshot,
  ConnectivityStatus,
  DMQueueElement,
  DiskSpaceData,
  DownloadManagerState,
  ExtraInfo,
  GameInfo,
  GamelibFixStatus,
  InstallInfo,
  InstallInfoFailure,
  InstallParams,
  InstallPlatform,
  KnowFixesInfo,
  LaunchOption,
  LaunchParams,
  InterruptedMove,
  MoveGameArgs,
  Release,
  Runner,
  ExecResult,
  StatusPromise,
  WineCommandArgs,
  RuntimeName,
  SyncDirection,
  UpdateParams,
  UserInfo,
  UploadedLogData,
  VerifyResult,
  WineInstallResult,
  WikiInfo,
  WineInstallation,
  WineVersionInfo,
  WinetricksQueueState,
  WinetricksApplyResult,
  WinetricksComponent
} from '../../types'
import type { OpenDialogOptions } from '../hostTypes'
import type { OAuthCaptureOutcome, OAuthRunner } from '../oauthLogin'
import type {
  StoreEmbedBounds,
  StoreEmbedNavEvent,
  StoreEmbedNavReply,
  StoreEmbedStatusReply
} from './storeEmbed'
import type {
  EngineNoticeDismissal,
  EngineOption,
  EngineState
} from '../engine'
import type {
  ClaimAnnotation,
  HumbleKey,
  HumbleSyncState,
  HumbleUserData,
  RedeemOutcome,
  RevealOutcome
} from '../humble'
import type {
  RedeemKeyResult,
  SteamAdoptionRestartOutcome,
  SteamAdoptionStatus,
  SteamBottleEligibilityVerdict,
  BridgeBottleContents,
  SteamBottleFirstRun,
  SteamBridgeRouteReason,
  SteamBridgeRouteVerdict,
  SteamDirectLaunchView,
  SteamInstallCopy,
  SteamOptInDlcInfo,
  SteamUpdateInfo,
  SteamUserData
} from '../steam'
import type { CatalogLocaleSettings, CatalogProduct } from '../discounts'
import type {
  GameAchievement,
  GOGCloudSavesLocation,
  UserData as GOGUserData
} from '../gog'
import type { GameOverride, SelectiveDownload } from '../legendary'
import type { NileLoginData, NileRegisterData, NileUserData } from '../nile'
import type { SideloadGameInfo } from '../sideload'
import type { StoreSearchDeal, StoreSearchResponse } from '../storeSearch'
import type { GetLogFileArgs } from './logger'
import type { MetadataOverride } from './gameDetails'
import type { SystemInformation } from '../systemInfo'
import type { SignInProbeOutcomeMap } from '../../signInState'

/** The two ids that name one Humble key; the Rust decode is strict (no other key) and each id is 1 to 256 UTF-16 units. */
interface HumbleKeyIdentity {
  gamekey: string
  machineName: string
}

/**
 * `'cancelled'` = the user closed the sign-in window. Distinct from `'error'` (the watch could not continue) so the
 * renderer can return to Manage Accounts silently instead of rendering a failure panel. `'refused'` = Humble answered
 * the sign-in page with a 403.
 */
interface HumbleLoginOutcome {
  status: 'done' | 'waiting' | 'error' | 'cancelled' | 'refused'
  username?: string
}

/** A registered Steam library an install can target (moved from install.ts with its channels, 90.2-22). */
interface SteamLibraryTarget {
  path: string
  steamappsDir: string
  isPrimary: boolean
}

/**
 * The renderer's log text: a string, an array of strings, or an Error-like object. A real `Error`
 * JSON-serialises to `{}` (its fields are non-enumerable), which the object arm accepts. The Rust
 * `RendererMessage` (gamelib-log) is the authority; it is strict: any other key or a non-string
 * value is rejected.
 */
type LogMessage =
  | string
  | string[]
  | { name?: string; message?: string; stack?: string }

/** The renderer's SteamGridDB grids and heroes request; the Rust `GridArgs` decode is the schema. */
interface SteamGridQuery {
  gameId: number
  styles?: string[]
  dimensions?: string[]
}

export interface NativeAsync {
  // Phase 98.1 (98.1-10): the "Runs for me" marks, read by the Rust router from the `store/runs-for-me` record; a stored value that
  // is not one of the three states is left out.
  getRunsForMeMap: () => Record<string, RunsForMeState>
  // Phase 98.1 (98.1-10): the "Runs for me" toggle. A toggle writes the record, pushes `runsForMeChanged` once and answers the new
  // map; a malformed payload answers the current map and writes nothing.
  setRunsForMe: (payload: {
    appName: string
    runner: Runner
    on: boolean
  }) => Record<string, RunsForMeState>
  // Phase 98.1 (98.1-10): the CrossOver rating badges over every store's games, `{}` off macOS. A number is a rating, `null` was
  // looked up and not found, an absent app name was never looked up.
  getCrossoverIndex: () => Record<string, number | null>
  // Phase 98.1 (98.1-11): the total played on the store's servers, answered by the Rust `app-shell` slice. Only GOG has one;
  // every other runner, and every runner while `disablePlaytimeSync` is set, answers no value.
  getPlaytimeFromRunner: (runner: Runner, appName: string) => number | undefined
  // Phase 98.1 (98.1-11): `legendary --version` as `<version> <codename>`, or `invalid`, bounded at 5 s, answered by the Rust
  // `app-shell` slice.
  getLegendaryVersion: () => string
  // Phase 98.1 (98.1-11): one save sync, answering the runner's output, or why none was made (Epic or the app offline). Legendary
  // and GOG sync; every other runner answers `''`.
  syncSaves: (request: {
    arg?:
      | '--skip-upload'
      | '--skip-download'
      | '--force-download'
      | '--force-upload'
      | null
    path: string
    appName: string
    runner: Runner
  }) => string
  // Phase 98.1 (98.1-11): a title's achievements (`en-US` unless a language is named). Only GOG has them; others answer `[]`.
  getAchievements: (
    appName: string,
    runner: Runner,
    lang?: string | null
  ) => GameAchievement[]
  // Phase 98.1 (98.1-07): the global settings, answered by the Rust `settings` slice after every `setSetting` sent before the call.
  requestAppSettings: () => Promise<AppSettings>
  requestGameSettings: (appName: string) => Promise<GameSettings>
  getGameSettings: (
    appName: string,
    runner: Runner
  ) => Promise<GameSettings | null>
  // Phase 98.1 (98.1-17): the install dialogs' save of several of one game's settings (only the sent keys are merged),
  // answered once it is written. A refused or failed write only rejects: the caller shows its own message.
  writeConfig: (write: {
    appName: string
    config: Partial<AppSettings>
  }) => Promise<void>
  // Phase 98.1 (98.1-17): false only under Flatpak, where the store does the updating.
  showUpdateSetting: () => Promise<boolean>
  // Phase 98.1 (98.1-17): whether an executable of this name (or this absolute path) is found; the path is never answered.
  hasExecutable: (executable: string) => Promise<boolean>
  // Phase 98.1 (98.1-15): the shortcut buttons, answered by the Rust `shortcuts` slice, which builds the game and the shortcut
  // settings itself. `addShortcut` resolves whether a shortcut GameLib wrote is on disk once the add has settled, never before;
  // Rust raises the result notification.
  // `removeFromSteam` resolves false when Steam may still list the game: an entry titled like it was left, or a file could not be read or written.
  addShortcut: (
    appName: string,
    runner: Runner,
    fromMenu?: boolean
  ) => Promise<boolean>
  // `shortcutsExists` and `isAddedToSteam` are reads; `removeShortcut` resolves the same disk re-check as `addShortcut`.
  shortcutsExists: (appName: string, runner: Runner) => boolean
  removeShortcut: (appName: string, runner: Runner) => Promise<boolean>
  addToSteam: (appName: string, runner: Runner) => Promise<boolean>
  removeFromSteam: (appName: string, runner: Runner) => Promise<boolean>
  isAddedToSteam: (appName: string, runner: Runner) => Promise<boolean>
  getHeroicVersion: () => string
  // Phase 98 (98-01): the OS clipboard's text, read by the Rust `app-shell` slice through the app host on the blocking pool. It answers
  // `''` when the clipboard cannot be read and never rejects for a read failure (the sign-in dialog consumes the value directly).
  clipboardReadText: () => string
  // Phase 98 (98-01): the CPU count Settings offers as the ceiling for the Wine CPU limit (a positive integer), answered by the Rust
  // `app-shell` slice from the parallelism the OS reports (1 when it cannot say).
  getMaxCpus: () => number
  // Phase 98 (98-01): the macOS App Management permission probe (quick 261026-b9r), run by the Rust `app-shell` slice only when asked:
  // `not-needed` off macOS or with no CrossOver, `denied` for an EPERM probe write, `unknown` for any other write error, else `granted`.
  getAppManagementStatus: () => Promise<AppManagementStatus>
  // Phase 98.4 (98.4-09, D-08): the Manage Accounts background as a `data:` URL, or '' to mean "use the bundled default artwork" (the
  // Rust `app-shell` slice reads the stored setting; the channel takes no path).
  getLoginBackground: () => Promise<string>
  // Phase 98.4 (98.4-09): the bundled `changelog.json` entry, or null when it cannot be read.
  getCurrentChangelog: () => Promise<Release | null>
  // Phase 98.4 (98.4-09): always an empty list: the update notice stays off until GameLib has its own release pipeline.
  getLatestReleases: () => Promise<Release[]>
  // Phase 98.4 (98.4-10, D-08): the Epic, GOG and Amazon sign-in capture, run by the Rust `app-shell` slice over `gamelib_app::oauth_capture`.
  // It opens a visible login window on the https `url` and resolves a typed outcome (a captured redirect code, a closed window or an app
  // shutdown as `cancelled`, a 300 s `timeout`, or an `error`); it never rejects for a failure of the sign-in itself. It captures a
  // redirect, it does not authenticate. A native invoke has no transport bound, so the person's wait is the capture's own deadline.
  oauthCaptureLogin: (params: {
    runner: OAuthRunner
    url: string
  }) => Promise<OAuthCaptureOutcome>
  // Phase 98 (98-06): the OS open dialog (a file or a folder by `properties`), shown by the Rust `app-shell` slice on the blocking pool and
  // answering the first chosen path, or `false` when cancelled, empty or failed. A native invoke has no transport bound, so a picker left
  // open for minutes is not dropped.
  openDialog: (options: OpenDialogOptions) => Promise<string | false>
  // Phase 98 (98-07): hides the in-app store embed without destroying it (its history survives). Answered by the Rust `app-shell` slice
  // over the embed's own entry point: `{ status: 'ok' }`, or `{ status: 'error', error }` carrying the embed's own error string.
  storeEmbedHide: () => Promise<StoreEmbedStatusReply>
  // Phase 98 (98-07): the rest of the in-app store embed's invokes, the same slice. `storeEmbedOpen` opens (or re-points) the embed at a rect
  // for a store key (`homeUrl` seeds the history beneath a first open); show and close take no argument; the four navigation calls answer the
  // resulting nav state beside the status (the page-caused ones arrive through `storeEmbedTakeNavEvents`, which answers `[]` on any failure).
  storeEmbedOpen: (
    url: string,
    bounds: StoreEmbedBounds,
    storeKey: string,
    homeUrl?: string | null
  ) => Promise<StoreEmbedStatusReply>
  storeEmbedShow: () => Promise<StoreEmbedStatusReply>
  storeEmbedClose: () => Promise<StoreEmbedStatusReply>
  storeEmbedTakeNavEvents: () => Promise<StoreEmbedNavEvent[]>
  storeEmbedBack: () => Promise<StoreEmbedNavReply>
  storeEmbedForward: () => Promise<StoreEmbedNavReply>
  storeEmbedReload: () => Promise<StoreEmbedNavReply>
  storeEmbedNavigate: (url: string) => Promise<StoreEmbedNavReply>
  // Phase 98 (98-08): whether a path exists, answered by the Rust `app-shell` slice. The empty string and a path no filesystem can name
  // answer `false`; a non-string or an over-long path is refused.
  pathExists: (path: string) => Promise<boolean>
  // Phase 98 (98-09): the renderer's connectivity pull: the last push the Rust connectivity owner made, `{ status, retryIn, epoch, seq }`.
  // `seq` counts every publish and `epoch` names the shell process, so the renderer can tell a stale snapshot from a newer one.
  'get-connectivity-status': () => ConnectivitySnapshot
  // Phase 98 (98-08): the disk a path is on (free and total bytes, the dialog's message), whether the path can be written and whether a
  // Flatpak sandbox can reach it, answered by the Rust `app-shell` slice. A path the platform cannot root is refused.
  checkDiskSpace: (path: string) => Promise<DiskSpaceData>
  // Phase 98 (98-10): a game's info for any runner with its metadata overrides attached, or `null` for a title the library does not hold,
  // answered by the Rust `app-shell` slice over each runner's library (Steam: the library owner, which also starts the background metadata
  // enrichment when the cover art or the platforms were never captured).
  getGameInfo: (appName: string, runner: Runner) => Promise<GameInfo | null>
  // Phase 98 (98-11): a game's description, requirements and store link for any runner (`null` for an Epic title the account does not
  // hold; Steam answers its library entry's extra info and notes the game-page sign-in trigger), answered by the Rust `app-shell` slice.
  getExtraInfo: (appName: string, runner: Runner) => Promise<ExtraInfo | null>
  // Phase 98 (98-11): a runner's install size and manifest for a platform (`null` when the runner has none, as Steam and a sideloaded title,
  // or the read failed; `{ failure: 'certificate' }` when it failed because the store's server certificate was refused), answered by the
  // Rust `app-shell` slice. Build comes before branch; only GOG takes them.
  getInstallInfo: (
    appName: string,
    runner: Runner,
    installPlatform: InstallPlatform,
    build?: string,
    branch?: string
  ) => Promise<InstallInfo | InstallInfoFailure | null>
  // Phase 98 (98-11): the launch options the game page offers, answered by the Rust `app-shell` slice: Epic and GOG read them in their crate,
  // the other runners have none; a basic Default option, named in the user's language, comes first when the list is non-empty and has none.
  getLaunchOptions: (appName: string, runner: Runner) => Promise<LaunchOption[]>
  // Phase 98 (98-12): whether a game runs as it is on this host, answered by the Rust `app-shell` slice: Steam from its platform metadata
  // (a title with no metadata is native), every other runner from its install platform (Epic: Windows, or a Mac build on a Mac; Amazon:
  // Windows; sideload: a browser game anywhere, anything on Windows, a Mac or Linux build on its own host, nothing with no platform; GOG:
  // Windows, `osx` on a Mac, `linux` on Linux).
  isNative: (game: { appName: string; runner: Runner }) => Promise<boolean>
  // Phase 98 (98-12): whether a game is installed with its files on disk, answered by the Rust `app-shell` slice: GOG, Epic, Amazon and Steam
  // need an install path that exists; a sideloaded game is available when it is a browser game, otherwise when its executable exists.
  isGameAvailable: (game: {
    appName: string
    runner: Runner
  }) => Promise<boolean>
  // Phase 98 (98-12): records a game's new install path, answered by the Rust `app-shell` slice. Epic and Amazon record it through their crate;
  // GOG, sideload and Steam change nothing and log that. A rejection is the crate's own fixed text.
  changeInstallPath: (move: MoveGameArgs) => Promise<void>
  // Phase 98.2 (98.2-16): refreshes one store's library, or every store's, answered by the Rust `app-shell` slice. An
  // unknown store name rejects by naming it. `origin` is the label of what asked: observability and the Steam keyring
  // deferral trigger only (quick-260817-d61), never user data.
  refreshLibrary: (
    library?: Runner | 'all' | null,
    origin?: string | null
  ) => Promise<void>
  // Phase 98.2 (98.2-11): uninstalls a game, answered by the Rust `app-shell` slice. It resolves once the whole body
  // has run; a refused or failed removal sends its own notice and resolves too. `confirmed` says that the user
  // accepted GameLib's own uninstall box: on Windows and Linux GameLib deletes a Steam game only with it (without
  // it Steam uninstalls), and macOS and the other stores ignore it. `bridgeBottle` is what that box showed about a
  // Steam bridge game's bottle (quick 261231-cdj): a bottle that holds more than that is not deleted, and with
  // `keep` only the game goes and the bottle stays.
  uninstall: (
    appName: string,
    runner: Runner,
    shouldRemovePrefix: boolean,
    shouldRemoveSetting: boolean,
    confirmed?: boolean,
    bridgeBottle?: { contents: BridgeBottleContents; keep: boolean }
  ) => Promise<void>
  // Phase 98.3 (98.3-10): stops a game, or the run that answers to its app name, answered by the Rust `app-shell` slice.
  kill: (appName: string, runner: Runner) => Promise<void>
  // Phase 98.3 (98.3-08): verifies a game's files, answered by the Rust `app-shell` slice. It resolves once the whole
  // verify has run and answers how it ended; a failed one resolves too. The renderer shows every result, and the shell
  // also sends a notification while GameLib is not in front.
  repair: (appName: string, runner: Runner) => Promise<VerifyResult>
  // Phase 98.2 (98.2-22): checks every store for updates, answered by the Rust `app-shell` slice; it queues the
  // unattended updates when `autoUpdateGames` is on and resolves with the app names that have one.
  checkGameUpdates: () => Promise<string[]>
  // Phase 98.2 (98.2-20): moves an installed game into another folder, answered by the Rust `app-shell` slice. It
  // resolves once the whole move has run; a failed move shows its dialog and resolves, a rejected path rejects.
  moveInstall: (args: MoveGameArgs) => Promise<void>
  // Quick 261230-l01: the folders an interrupted move of this game left behind, answered by the Rust `app-shell` slice.
  getInterruptedMoves: (
    appName: string,
    runner: Runner
  ) => Promise<InterruptedMove[]>
  // Quick 261230-l01: deletes the leftover `id` names, after putting back into the install folder what only it holds.
  // Resolves true when the leftover is no longer there.
  deleteMoveLeftover: (
    appName: string,
    runner: Runner,
    id: string
  ) => Promise<boolean>
  // Phase 98.2 (98.2-13): imports a game that is already on disk, answered by the Rust `app-shell` slice. A path that is
  // not a full folder path, or an Epic status check that could not be made, rejects.
  importGame: (args: ImportGameArgs) => StatusPromise
  getLogContent: (args: GetLogFileArgs) => string
  uploadLogFile: (
    name: string,
    args: GetLogFileArgs
  ) => Promise<false | [string, UploadedLogData]>
  getUploadedLogFiles: () => Promise<Record<string, UploadedLogData>>
  deleteUploadedLogFile: (url: string) => Promise<boolean>
  // Phase 85 (85-16): the renderer's lazy store fetch, answered from the Rust StoreHost. `rev` is
  // the store's change count when Rust read it, absent when the sidecar answered.
  'sidecar:store-fetch': (
    storeName: string
  ) => Promise<{ values: Record<string, unknown>; rev?: number }>
  // Phase 85 (85-17): the renderer's confirmed store write, applied by Rust; `true` only once on
  // disk, `false` for any refusal.
  'sidecar:store-set-checked': (
    storeName: string,
    keyPath: string,
    value: unknown
  ) => Promise<boolean>
  // Phase 86 (86-08, D-17): the renderer's Remove-from-recent, run by the Rust `info` slice
  // (`gamelib-info`'s `info_recent_remove`). The appName is 1 to 1024 UTF-16 units.
  removeRecent: (appName: string) => Promise<void>
  // Phase 86 (86-10, D-17): every stored per-game metadata override, read by the Rust `info` slice
  // from the StoreHost (`gamelib-info`'s `info_overrides_get_all`).
  getAllGameOverrides: () => Promise<Record<string, MetadataOverride>>
  // Phase 86 (86-10, D-17): one game's stored override or `null`, read by the Rust `info` slice
  // (`info_overrides_get`). The appName is 1 to 256 UTF-16 units.
  getGameMetadataOverride: (appName: string) => Promise<MetadataOverride | null>
  // Phase 86 (86-12, D-17): the game page's anti-cheat badge, looked up by the Rust `info` slice in
  // `<appFolder>/areweanticheatyet.json` (`info_anticheat_info`). `null` for no match (where the TS
  // returned `undefined`, D-03), on Windows, and when the data file is missing or unreadable. The
  // namespace is 0 to 1024 UTF-16 units.
  getAnticheatInfo: (appNamespace: string) => Promise<AntiCheatInfo | null>
  // Phase 86 (86-15, D-17): the SteamGridDB title search, run by the Rust `info` slice
  // (`info_steamgrid_search`) with the key from the Keychain owner. `[]` when no key is stored. The
  // query is 0 to 256 UTF-16 units; a non-2xx answer rejects with `Request failed with status code
  // <n>`, as the TS rethrow did.
  'steamgriddb.searchGame': (
    query: string
  ) => Promise<Array<{ id: number; name: string }>>
  // Phase 86 (86-15, D-17): the other four SteamGridDB channels, run by the same `info` slice.
  // `hasApiKey` is whether the `steamgrid-api-key` Keychain slot holds a key; `setApiKey` stores the
  // trimmed key (0 to 256 UTF-16 units) or clears it for an empty one. `getGrids` and `getHeroes`
  // take a strict `{ gameId, styles?, dimensions? }` (a positive integer id; each list at most 64
  // strings of at most 64 UTF-16 units) and answer `[]` when no key is stored.
  'steamgriddb.hasApiKey': () => Promise<boolean>
  'steamgriddb.setApiKey': (key: string) => Promise<void>
  'steamgriddb.getGrids': (
    query: SteamGridQuery
  ) => Promise<Array<{ id: number; url: string; thumb: string }>>
  'steamgriddb.getHeroes': (
    query: SteamGridQuery
  ) => Promise<Array<{ id: number; url: string; thumb: string }>>
  // Phase 86 (86-22, D-17, D-23): the game page's wiki block, computed by the Rust `info` slice
  // (`info_wiki_get`): the 30 day `wikigameinfo` cache, the stale rules and the sources (PCGamingWiki,
  // GamesDB, AppleGamingWiki, umu, the CrossOver index, HowLongToBeat, ProtonDB, the Steam Deck report).
  // The title is the renderer's own (0 to 1024 UTF-16 units; the TS read it off the resolved game), the
  // app name 1 to 256 units, the runner one of the five names, `forceRefresh` absent, null or a boolean.
  // `null` when the lookup failed (a failure is logged, never thrown).
  getWikiGameInfo: (
    title: string,
    appName: string,
    runner: Runner,
    forceRefresh?: boolean | null
  ) => Promise<WikiInfo | null>
  // Phase 86 (86-16, D-17): the IsThereAnyDeal store search, run by the Rust `info` slice
  // (`info_itad_search`) over the `itad_prices` cache. The term is 0 to 256 UTF-16 units and the
  // country absent, null or 0 to 16 units (anything but two upper-case letters prices as US). A
  // failure rejects with the fixed `[storeSearch:<code>] <endpoint> <status>` string the renderer
  // turns into its provider-failed state; a 429 or a network error serves a stale row with
  // `cachedAt` when one is cached.
  searchStores: (
    query: string,
    country?: string | null
  ) => Promise<StoreSearchResponse>
  // Phase 86 (86-16, D-17): the deal list for one ITAD game id (`info_itad_deals`) and the keyless
  // Steam app id to ITAD game id lookup (`info_itad_gids`), served by the same slice. The game id is
  // 1 to 64 characters of `[0-9a-fA-F-]`; `getItadSteamGids` takes at most 5000 ids of 1 to 10 digits
  // and never rejects for a network failure (it answers what the cache holds).
  getStoreSearchDeals: (
    gameId: string,
    country?: string | null
  ) => Promise<StoreSearchDeal[]>
  getItadSteamGids: (appIds: string[]) => Promise<Record<string, string>>
  // Phase 86 (86-16, D-17): the optional ITAD user key, over the Rust Keychain owner (the `itad-api-key`
  // slot). `itad.getKeyStatus` is two booleans and never the key: `hasKey` is the user slot only (not
  // the built-in key) and `rejected` is the session memory of ITAD refusing it. `itad.setApiKey` takes
  // 0 to 256 UTF-16 units, trims, clears the slot for an empty value and forgets any rejection; a
  // Keychain that cannot be written rejects with a fixed category, never the key.
  'itad.getKeyStatus': () => Promise<{ hasKey: boolean; rejected: boolean }>
  'itad.setApiKey': (key: string) => Promise<void>
  // Phase 87 (87-17, D-14): whether a Wine runtime (EAC, BattlEye or umu) is installed and current,
  // answered by the Rust `wine` slice (`gamelib-wine`'s `wine_runtime_is_installed`) from the lutris
  // list and `<tools>/runtimes/<name>/current_version`. The name is exactly one of the three; any
  // other value rejects with the invalid-args marker.
  isRuntimeInstalled: (name: RuntimeName) => Promise<boolean>
  // Phase 87 (87-18, D-14): download and extract one Wine runtime (EAC, BattlEye or umu), answered by the
  // Rust `wine` slice (`wine_runtime_download`): `true` when it is installed after the call, `false` on a
  // failed download or extraction (the TypeScript reported a failed `tar` as installed; Rust does not).
  // The same one-of-three decode as `isRuntimeInstalled`. It runs with no wall-clock bound, so it is not
  // among the sidecar's long-running invoke channels any more.
  downloadRuntime: (name: RuntimeName) => Promise<boolean>
  // Phase 87 (87-20, D-14): refresh the wine-downloader info store from the seven release feeds,
  // answered by the Rust `wine` slice (`wine_manager_refresh`). `fetch` is the one optional boolean; it
  // answers `undefined` on success and on every failure (the TypeScript swallowed an error the same
  // way), so only a rejected argument ever rejects.
  refreshWineVersionInfo: (fetch?: boolean) => Promise<void>
  // Phase 87 (87-20, D-14): install and remove one wine-manager version, answered by the Rust `wine`
  // slice (`gamelib-wine`'s install and `wine_manager_remove`). Both take one `WineVersionInfo` as the
  // renderer holds it; the Rust decode is strict (an unknown key rejects with the invalid-args marker).
  // An install is cancelled by `abort(version)`. Remove acts on the version only: the directory removed
  // is the one the store holds, never the `installDir` the renderer sent (T-34.5-16). Install answers how
  // it ended, a failed one included; remove answers `undefined`. Progress, notifications and
  // `wineVersionsUpdated` are pushed as before.
  installWineVersion: (release: WineVersionInfo) => Promise<WineInstallResult>
  removeWineVersion: (release: WineVersionInfo) => Promise<void>
  // Phase 87 (87-24, D-14): whether the wine the renderer holds can run, answered by the Rust `wine`
  // slice (`gamelib-wine`'s `wine_valid`): the binaries its type needs exist (a `wine` also needs its
  // `wineserver`), and a macOS toolkit needs Darwin 14 or later. Existence checks only, nothing is
  // spawned. The decode is strict (an unknown key rejects with the invalid-args marker); `lib`, `lib32`
  // and `wineserver` may be absent or null.
  'wine.isValidVersion': (wine: WineInstallation) => Promise<boolean>
  // Phase 87 (87-26, D-14): the wines installed on this machine, discovered by the Rust `wine` slice
  // (`gamelib-wine`'s `wine_discover_alternatives`): CrossOver, Wineskin, the Game Porting Toolkit and Whisky
  // on a Mac; the tools and Lutris wines, Proton and the custom paths on Linux. It takes no argument (the
  // roots, the `PATH` and the settings are the shell's own), and with no release list stored it refreshes
  // it first and pushes `wineVersionsUpdated`, so it has no wall-clock bound of its own.
  getAlternativeWine: () => Promise<WineInstallation[]>
  // Phase 87 (87-35, D-14): the Winetricks apply queue's state and its cancel, answered by the Rust `wine` slice
  // (`gamelib-wine`'s `wine_winetricks_queue_state` and `wine_winetricks_cancel_remaining`). Both take
  // `[runner, appName]` (one of the five runners, a non-empty appName of at most 4096 characters); anything
  // else rejects with the invalid-args marker. Each answers the queue's snapshot with one new revision.
  // `cancelRemaining` cancels the verbs not yet started and lets the one running finish. The queue is the
  // Rust one that `winetricksApply` (a scheduled resolver) feeds, so the renderer reads what it applied.
  // 98.1-13: a wine command, in the prefix the caller's `gameSettings` name (the global settings filling the rest),
  // or on a game, in the game's own bottle. Rust gathers the game's facts and judges every guard.
  runWineCommand: (
    args: Omit<WineCommandArgs, 'options' | 'onSpawn' | 'gameSettings'> & {
      gameSettings?: Partial<GameSettings>
    }
  ) => Promise<{ stdout: string; stderr: string }>
  runWineCommandForGame: (args: {
    appName: string
    runner: Runner
    commandParts: string[]
    wait?: boolean
    pendingInstall?: boolean
  }) => Promise<ExecResult>
  // 98.1-14: a Wine tool button (winecfg, Run EXE) on a game. Rust gathers the game's facts, runs the tool, then
  // for a GOG title checks the install and pushes the refreshed entry, then sends the `done` status.
  callTool: (args: {
    tool: 'winecfg' | 'runExe'
    exe?: string | null
    appName: string
    runner: Runner
  }) => Promise<void>
  // 98.1-12: the DXVK toggle. Rust reads the game's merged settings and runs the install or removal.
  toggleDXVK: (args: {
    appName: string
    action: 'backup' | 'restore'
  }) => Promise<boolean>
  toggleDXVKNVAPI: (args: {
    appName: string
    action: 'backup' | 'restore'
  }) => Promise<boolean>
  toggleVKD3D: (args: {
    appName: string
    action: 'backup' | 'restore'
  }) => Promise<boolean>
  // 98.1-12: the Winetricks calls. Rust gathers the game's tool environment, then applies or reads.
  winetricksApply: (
    runner: Runner,
    appName: string,
    verbs: string[]
  ) => Promise<WinetricksApplyResult>
  winetricksAvailable: (
    runner: Runner,
    appName: string
  ) => Promise<WinetricksComponent[]>
  winetricksInstalled: (runner: Runner, appName: string) => Promise<string[]>
  winetricksQueueState: (
    runner: Runner,
    appName: string
  ) => Promise<WinetricksQueueState>
  winetricksCancelRemaining: (
    runner: Runner,
    appName: string
  ) => Promise<WinetricksQueueState>
  // Phase 87 (87-28, D-14): the per-game bottle name the install dialogs show (`GameLib-<runner>-<appName>`
  // for a game that has one, `null` for a Steam game or a game the engine layer refuses), answered by the
  // Rust `engine` slice (`gamelib-engine`'s `engine_per_game_bottle_name`). It takes exactly one strict
  // `{ runner, appName }` (runner 1 to 64 units, appName 1 to 4096); anything else rejects with the
  // invalid-args marker. The name is computed from the identity, never taken from the renderer.
  getPerGameBottleName: (game: {
    runner: string
    appName: string
  }) => Promise<string | null>
  // Phase 87 (87-28, D-14): the engine picker's rows, answered by the Rust `engine` slice
  // (`engine_list_options`): Automatic, CrossOver, the pinned build and the installed Wine Manager builds,
  // plus a Legacy row for a game whose stored Wine is none of those. It takes exactly one strict
  // `{ runner, appName }` or `{ appName: 'default' }` (the global picker); anything else rejects with the
  // invalid-args marker.
  listEngineOptions: (
    target: { runner: string; appName: string } | { appName: 'default' }
  ) => Promise<EngineOption[]>
  // Phase 87 (87-28, D-14): the global default engine, derived or stored, answered by `engine_default_engine`.
  // The Wine it derives from for a profile that never picked one is the shell's PATH default (D-25 (b)),
  // the first executable `wine` on `PATH`. It takes no argument.
  getDefaultEngine: () => Promise<{
    effectiveEngineId: string
    engineSource: 'stored' | 'derived'
    legacyLabel: string | null
  }>
  // 98.1-13: the per-title engine state, `null` for a game with none. Rust builds the request and reads only.
  getEngineState: (args: {
    runner: string
    appName: string
  }) => Promise<EngineState | null>
  // Phase 87 (87-49, D-14): records that the user dismissed an engine notice (the "no CrossOver" note, the
  // untested-CrossOver-build notice for one build, or the CrossOver trial notice for one trial, keyed by the
  // trial's estimated end day), answered by `engine_notice_dismiss`. The notices store is
  // read and written only through the StoreHost, and a notices file that is not valid JSON is kept as it is, so
  // such a dismissal answers `{ ok: false }`. It takes exactly one strict dismissal.
  dismissEngineNotice: (
    dismissal: EngineNoticeDismissal
  ) => Promise<{ ok: boolean }>
  // Phase 88 (88-08, D-19, D-23): the tier-1 known fix for one game, answered by the Rust `knownfix` slice
  // (`gamelib-knownfix`'s `knownfix_read`): `<appName>-<store>.json` from the local layer, then the bundled
  // one, then the downloaded one, the first file that parses to an object winning whole-file, filtered to
  // the 12 tier-1 keys. `null` when no layer has a usable file, and for an `appName` that resolves outside
  // a layer directory (WR-06, a fixed warning and no read). The app name is 1 to 256 UTF-16 units and the
  // runner one of the five names; anything else rejects with the invalid-args marker.
  getKnownFixes: (
    appName: string,
    runner: Runner
  ) => Promise<KnowFixesInfo | null>
  // Phase 88 (88-08, D-19, D-23): what the game page's GameLib row shows, answered by the Rust `knownfix` slice
  // (`knownfix_status`): `{ origin }` plus the winning tier-1 file's trimmed `launchNotice`, or `null`. Local and
  // bundled layers only, tier 1 then tier 2; the remote layer never counts, and a tier-1 file carrying only
  // routing keys (`macArch`, `drm`) does not count. Same argument decode as `getKnownFixes`.
  getGamelibFixStatus: (
    appName: string,
    runner: Runner
  ) => Promise<GamelibFixStatus | null>
  // Phase 88.1 (88.1-10, D-19, D-23, D-24): the Settings screen's system information, answered by the Rust
  // `info` slice (`gamelib-info`'s `sysinfo`): the CPU, memory, GPUs (named from the `pci.ids` mirror and its
  // two 7-day caches), operating system, Steam Deck, container flags and the four runners' versions. `cache`
  // absent, null or true shares one read per boot (concurrent callers wait for the same one); `false` always
  // reads again and refreshes it. Anything else rejects with the invalid-args marker.
  getSystemInfo: (cache?: boolean | null) => Promise<SystemInformation>
  // Phase 94 (94-13, D-16): the Humble Spares view's gifted-at map (machine name -> the time the user
  // confirmed the gift action, ms) and the ownership-override map (machine name -> the time of the "not the
  // same game" correction, ms), answered by `humble_get_gifted_at` and `humble_get_ownership_overrides` from
  // the Humble stores through the StoreHost. Each takes no argument.
  humbleGetGiftedAt: () => Promise<Record<string, number>>
  humbleGetOwnershipOverrides: () => Promise<Record<string, number>>
  // Phase 94 (94-29, D-16, D-24): every other Humble renderer channel, answered by the same Rust `humble` slice over
  // `gamelib-humble`. The Rust decode is the schema (the manifest's vectors pin it): a machine name or a key identity
  // (`gamekey` and `machineName`, each 1 to 256 UTF-16 units, no other key) and nothing else; any other shape rejects with
  // the invalid-args marker. No channel receives a key value (D-10); the reveal value only travels back in
  // `humbleRevealKey` and `humbleGetRevealedKeyValue`'s return. `humbleGetUserInfo` answers `undefined` signed out,
  // `humbleSync` never throws (failures surface through `humbleGetSyncState`), and the override and gift-link channels
  // are re-validated in Rust (a non-fuzzy override and an ineligible gift link are refused and do nothing). The dev-only
  // the dev-only validation trigger has no native entry (D-28).
  humbleGetUserInfo: () => Promise<HumbleUserData | undefined>
  humbleCheckHealth: () => Promise<void>
  humbleSync: () => Promise<{ status: 'ok' | 'partial' | 'failed' }>
  humbleGetKeys: () => Promise<HumbleKey[]>
  humbleGetSyncState: () => Promise<HumbleSyncState>
  humbleGetClaimAnnotations: () => Promise<Record<string, ClaimAnnotation>>
  humbleSetOwnershipOverride: (machineName: string) => Promise<void>
  humbleClearOwnershipOverride: (machineName: string) => Promise<void>
  humbleRecordGiftLinkOpened: (machineName: string) => Promise<void>
  humbleMarkRedeemed: (identity: HumbleKeyIdentity) => Promise<RedeemOutcome>
  humbleUndoRedeemed: (identity: HumbleKeyIdentity) => Promise<void>
  humbleGetRevealedKeyValue: (
    identity: HumbleKeyIdentity
  ) => Promise<string | null>
  humbleStartLogin: () => Promise<HumbleLoginOutcome>
  humbleReconnect: () => Promise<HumbleLoginOutcome>
  humbleRevealKey: (identity: HumbleKeyIdentity) => Promise<RevealOutcome>
  // Phase 91.1 (91.1-20, D-22): Epic's signed-in account, answered by the Rust `legendary` slice over the installed
  // `LegendaryCtx`: `{ account_id, displayName, user }` (the stored `userInfo` kept in step with `user.json`), or `null` signed
  // out (the TypeScript's `undefined`, as `humbleGetUserInfo`). Takes no argument. The renderer never asked for `isLoggedIn` or
  // `getEpicGamesStatus` (no caller, debug/epic-at-boot), so neither channel exists; the shell's boot reads the signed-in state
  // through `rpc_legendary_is_logged_in`.
  getUserInfo: () => Promise<UserInfo | null>
  // Phase 91.1 (91.1-21, D-22): Legendary's game-overrides document, from the seven-day cache else `heroic.legendary.gl`, or `null`
  // (the TypeScript's `undefined`) when the answer carried no `game_overrides`. A failed fetch is a rejection. Takes no argument.
  getGameOverride: () => Promise<GameOverride | null>
  // Phase 91.1 (91.1-21, D-22): a title's selective-download list from `heroic.legendary.gl`, empty for a title with no document or a
  // failed fetch; an app name that would change the request URL is rejected without a fetch. `egsSync` turns the Epic Games Launcher
  // sync on or off: `unlink`, or off Windows the wine prefix to sync with (on Windows any other word turns it on). It answers `Error`
  // or `<stdout> - <stderr>`.
  getGameSdl: (appName: string) => Promise<SelectiveDownload[]>
  egsSync: (pathOrAction: string) => Promise<string>
  // Phase 91.1 (91.1-22, D-22): whether the EOS overlay is installed and, when it is, the version and install path legendary recorded
  // (`overlay_install.json`). Takes no argument; a state file that cannot be read is a rejection.
  getEosOverlayStatus: () => Promise<{
    isInstalled: boolean
    version?: string
    install_path?: string
  }>
  // Phase 91.1 (91.1-22, D-22): the other seven EOS overlay channels. `getLatestEosOverlayVersion` is the overlay's latest build version (empty when
  // it is not installed); `updateEosOverlayInfo` refreshes that record; `installEosOverlay` installs or updates the overlay (progress arrives as
  // `gameStatusUpdate` and `progressUpdate` messages) and answers the install run's error text, or `null`; `removeEosOverlay` runs the removal only for
  // the literal `true` and answers whether it ran; `enableEosOverlay` answers `{ wasEnabled, installNow? }` (`installNow` when the overlay is not
  // installed yet); `disableEosOverlay` and `isEosOverlayEnabled` act on a game's prefix on Linux (the app name is optional for the read).
  getLatestEosOverlayVersion: () => Promise<string>
  updateEosOverlayInfo: () => Promise<void>
  installEosOverlay: () => Promise<string | null>
  removeEosOverlay: (confirmed: boolean) => Promise<boolean>
  enableEosOverlay: (
    appName: string
  ) => Promise<{ wasEnabled: boolean; installNow?: boolean }>
  disableEosOverlay: (appName: string) => Promise<void>
  isEosOverlayEnabled: (appName?: string | null) => Promise<boolean>
  // Phase 91.2 (91.2-06, gap 3): the renderer's library and user read, answered by the Rust `legendary` slice. `library` refreshes Epic's
  // library (idle-bounded, D-51) and answers its game list; `user` answers the signed-in account's display name, or an empty text signed
  // out. Any other argument is rejected with the invalid-args marker.
  readConfig: (configClass: 'library' | 'user') => Promise<GameInfo[] | string>
  // Phase 92.1 (92.1-04, D-21): the GOG-only channels that need no GOG library state, answered by the Rust `gog` slice over the installed
  // `GogCtx`. `getGogdlVersion` is `gogdl --version`'s output as printed, or `invalid` when the run failed or could not start. Takes no argument.
  getGogdlVersion: () => Promise<string>
  // Phase 93 (93-17, D-10): the download manager's invokes, of the Rust `downloads` slice. `install` and `updateGame`
  // resolve once their element is queued, not once the game is installed; an update takes `path` and
  // `platformToInstall` from `gameInfo.install`.
  install: (params: InstallParams) => Promise<void>
  updateGame: (params: UpdateParams) => Promise<void>
  getDMQueueInformation: () => Promise<{
    elements: DMQueueElement[]
    finished: DMQueueElement[]
    state: DownloadManagerState
  }>
  // `getGOGLinuxInstallersLangs` is the language of each Linux installer GOG lists for a title (`['en-US']` when GOG did not answer); an
  // app name that is not plain (ASCII letters, digits, `-` and `_`) is rejected without a request. `getPrivateBranchPassword` is the
  // password stored for a title (`''` for none) and `setPrivateBranchPassword` stores one (at most 1024 UTF-16 units; never logged).
  getGOGLinuxInstallersLangs: (appName: string) => Promise<string[]>
  getPrivateBranchPassword: (appName: string) => Promise<string>
  setPrivateBranchPassword: (appName: string, password: string) => Promise<void>
  // `getGogDiscounts` is the GOG catalog's discounted products for a locale. `hideOwned` and `wishlistOnly` ask for the account's
  // filters: only then does Rust read the GOG access token, hands it to the catalog call in memory and never logs it. Signed out, both
  // filters are ignored.
  getGogDiscounts: (
    locale: CatalogLocaleSettings,
    hideOwned?: boolean | null,
    wishlistOnly?: boolean | null
  ) => Promise<CatalogProduct[]>
  // Phase 92.1 (92.1-09, D-21): `syncGOGSaves` runs one `gogdl save-sync` per save location, in the direction asked, and answers the text
  // gogdl printed (or the op's fixed text when there is no signed-in account or the game is not installed). The direction is one of the
  // four words the sync select sends; any other word is rejected with the invalid-args marker before anything runs.
  syncGOGSaves: (
    locations: GOGCloudSavesLocation[],
    appName: string,
    arg: SyncDirection
  ) => Promise<string>
  // `getAvailableCyberpunkMods` is the folders of the installed Cyberpunk 2077's `mods` folder that hold an `info.json`, in name order (`[]`
  // when the game is not installed). `setCyberpunkModConfig` records whether the REDmod mods are on and which to load in the installed
  // game's record; the object is strict, so a member other than these two is rejected with the invalid-args marker.
  getAvailableCyberpunkMods: () => Promise<string[]>
  setCyberpunkModConfig: (config: {
    enabled: boolean
    modsToLoad: string[]
  }) => Promise<void>
  // Phase 92.1 (92.1-13, D-21): the GOG sign-in, run by the Rust `gog` slice over the crate's `gog_login`. `code` is the OAuth authorization
  // code the login window returned (1 to 4096 UTF-16 units; any other argument is rejected with the invalid-args marker). `done` carries
  // the account when it could be read; `error` is a failed sign-in (a code gogdl refused, an exchange without a token, a run that could not
  // start). The code never reaches a log line or an answer.
  authGOG: (
    code: string
  ) => Promise<{ status: 'done' | 'error'; data?: GOGUserData }>
  // Phase 92.3 (92.3-15, D-21): the Amazon sign-in window's PKCE login data, answered by the Rust `nile` slice over the crate's
  // `nile_login_data` (takes no argument; any other argument is rejected with the invalid-args marker). A stored session that is in the way
  // (including a token nile can no longer decrypt) is removed and nile is asked again, so the window opens. A failure rejects with a fixed
  // `nile_login_data:<word>`. Nothing the data holds reaches a log line.
  getAmazonLoginData: () => Promise<NileLoginData>
  // Phase 92.3 (92.3-15, D-21): the rest of the Amazon sign-in, answered by the Rust `nile` slice. `authAmazon` takes the register data the login
  // window captured (four non-empty texts of at most 4096 UTF-16 units each, no other member; any other argument is rejected with the
  // invalid-args marker) and runs the crate's `nile_login`: `done` carries the signed-in account, `failed` is a refusal or a run that could
  // not start. The data is a credential and reaches no log line or answer. `logoutAmazon` runs `nile_logout` (credentials and cookies; it
  // rejects with the crate's fixed text if something may remain). `getAmazonUserInfo` is the stored account (`undefined` for none) and
  // `getNileVersion` is `nile --version`, `invalid` when it could not be read.
  authAmazon: (
    data: NileRegisterData
  ) => Promise<{ status: 'done' | 'failed'; user?: NileUserData }>
  logoutAmazon: () => Promise<void>
  getAmazonUserInfo: () => Promise<NileUserData | undefined>
  getNileVersion: () => Promise<string>
  // Phase 92.3 (92.3-15, D-21): Epic's last two sidecar auth channels, answered by the Rust `legendary` slice over the crate's `legendary_login`
  // and `legendary_logout`. `login` takes the Epic authorization code (1 to 4096 UTF-16 units; anything else is rejected with the invalid-args
  // marker): `done` carries the account when it could be read, `failed` is a refused code or a run that could not start. The code reaches no log
  // line or answer. `logoutLegendary` rejects with the crate's fixed text while credentials or session cookies may remain (T-91.1-26).
  login: (
    sid: string
  ) => Promise<{ status: 'done' | 'failed'; data?: UserInfo }>
  logoutLegendary: () => Promise<void>
  // Phase 90 (90-15, SC1, D-06): the Steam QR sign-in the login window drives, answered by the Rust `steamsvc`
  // slice over the installed `gamelib-steamsvc` services (`SignIn::start_qr` and `poll_qr`). Neither takes an
  // argument. A start is `done` with the challenge to draw, or `error`; a poll is `waiting` (with `challengeUrl`
  // only when Steam rotated the challenge), `done` (always with the username, once the sign-in is committed and
  // its finalise has settled) or `error`. While the finalise runs a poll is `waiting` with `approved` (below).
  steamStartQR: () => Promise<{
    status: 'done' | 'error'
    challengeUrl?: string
  }>
  steamPollQR: () => Promise<{
    status: 'done' | 'waiting' | 'error'
    username?: string
    /** Set only when Steam rotated the QR challenge: the window redraws the code from it. */
    challengeUrl?: string
    /**
     * Set only with `waiting`: the user approved and GameLib is finishing the sign-in. Keep polling; `done`
     * follows with the username, or `error`. The 110 s QR refresh must not restart the flow meanwhile.
     */
    approved?: true
  }>
  // Phase 90 (90-15, SC1, D-06): the rest of the Steam sign-in, redeem, identity and client-setup channels,
  // answered by the same Rust `steamsvc` slice over `gamelib-steamsvc`. Each payload is the one its golden
  // recorded from the TypeScript, so the renderer is unchanged. The Rust decode is the schema: `username` is 1
  // to 64 UTF-16 units and `password` 1 to 1024 (both secrets, never logged), a guard code 1 to 16, a product
  // key 1 to 64, an appId 1 to 64; an unknown key or any other shape rejects with the invalid-args marker.
  steamPollCredential: () => Promise<{
    status: 'done' | 'waiting' | 'error'
    username?: string
    /**
     * Set only with `waiting`: the user approved and GameLib is finishing the sign-in. Keep polling; `done`
     * follows with the username, or `error`.
     */
    approved?: true
  }>
  steamStartCredentials: (credentials: {
    username: string
    password: string
  }) => Promise<{
    status: 'done' | 'guard_required' | 'error'
    /** Steam lets the user approve this sign-in in the Steam Mobile app (or by email) instead of typing a code. */
    canApprove?: boolean
    /** Which kind of typed code Steam accepts, when it accepts one. */
    codeType?: 'email' | 'device'
  }>
  /**
   * `reason` on an error (C2/WR-02): `wrongCode` and `failed` leave the flow waiting for another
   * code; `expired` means it is gone and the sign-in has to start again.
   */
  steamSubmitGuard: (
    code: string
  ) => Promise<
    | { status: 'done'; username?: string }
    | { status: 'error'; reason: 'wrongCode' | 'failed' | 'expired' }
  >
  // The product-key redeem: `{ store: 'steam', key }`, strict. The key goes to the redeem and nowhere else.
  redeemSteamKey: (payload: {
    store: 'steam'
    key: string
  }) => Promise<RedeemKeyResult>
  // The stored Steam `userData`, or `null` for a signed-out profile (the TypeScript's `undefined`, D-03).
  getSteamUserInfo: () => Promise<SteamUserData | null>
  checkSteamInstalled: () => Promise<boolean>
  // The library owner's last Refresh stamp (ms), or `null` when there is none.
  getSteamSyncedAt: () => Promise<number | null>
  steamClientSetupStart: () => Promise<{
    status: 'started' | 'link-opened' | 'error'
    error?: string
  }>
  // `invalid-app-id` is a non-numeric appId (quick 261204-vzf): it names no setup prompt; `error` carries the text.
  steamClientSetupRecheck: (appId: string) => Promise<{
    status: 'ready' | 'needs-install' | 'needs-launch' | 'invalid-app-id'
    ready: boolean
    error?: string
  }>
  // Phase 90.1 (90.1-20, D-06, D-15): one Steam game's update state and size, answered by the Rust `steaminstall` slice
  // over `gamelib-steaminstall`; the reply is byte-equal to the TypeScript's, so the renderer is unchanged. `appId` is 1
  // to 4096 UTF-16 units and an id that is not all digits answers `null`; `opts` is absent, `null` or strictly
  // `{ computeSize?: boolean }`. Only `computeSize` (an explicit click) may take a signed-in lease.
  getSteamUpdateInfo: (
    appId: string,
    opts?: { computeSize?: boolean } | null
  ) => Promise<SteamUpdateInfo | null>
  // The owned opt-in DLC of one Steam game for the install dialog and the Install tab, the same slice (D-15: the reply
  // is byte-equal to the TypeScript's). It never logs on. `opts` is absent, `null` or strictly
  // `{ windowsBuild?: boolean }`; a non-digit `appId` answers `null`.
  getSteamOptInDlc: (
    appId: string,
    opts?: { windowsBuild?: boolean } | null
  ) => Promise<SteamOptInDlcInfo | null>
  // Phase 98.2 (98.2-06): the renderer's Play, answered when the launch is over by the Rust launch body (the settings
  // barrier, then the funnel or the Steam client's Play). The params are one strict object: `appName` 1 to 256 UTF-16
  // units, `args` at most 1024 strings of at most 8192, `launchArguments` one of the three launch options.
  launch: (params: LaunchParams) => StatusPromise
  // Phase 90.2 (90.2-22, D-06): the game page's pending-adoption read, answered by the Rust `steamlaunch` slice over
  // `gamelib-steamlaunch`; the reply is byte-equal to the TypeScript's, so the renderer is unchanged. `appId` is 1 to 10
  // digits (anything else is refused as invalid args, as the zod tuple did); any failure answers "not pending".
  steamAdoptionStatus: (appId: string) => Promise<SteamAdoptionStatus>
  // The note's two actions, the same slice and the same `appId` rule (D-02, D-03). The crate's adoption gate decides
  // the restart; any failure answers `'error'`, and Open Steam never rejects once decoded.
  steamAdoptionRestartNow: (
    appId: string
  ) => Promise<SteamAdoptionRestartOutcome>
  steamAdoptionOpenSteam: (appId: string) => Promise<void>
  // The install form's bottle-eligibility verdict and the bridge-vs-bottle route verdict, the same slice (replies
  // byte-equal to the TypeScript's). `appName` is 1 to 64 UTF-16 units and a non-numeric one answers the closed
  // verdict; `windowsBuildChosen` is absent, `null` or a boolean, and only an absent one lets a forced-Windows copy
  // route by its location.
  isSteamBottleEligible: (
    appName: string
  ) => Promise<SteamBottleEligibilityVerdict>
  getSteamBridgeRoute: (
    appId: string,
    windowsBuildChosen?: boolean | null
  ) => Promise<SteamBridgeRouteVerdict>
  // Phase 98.3 (98.3-03): the three small Steam bridge channels, answered by the Rust shell (`steam_bridge_native`). A
  // refusal is in the answer, never a rejection: an install size of `?? MB`, a route write's `error` word, or a
  // removal's `invalid appId`, `sweep failed`, `busy`, `game running` or `running check failed`.
  getSteamInstallSize: (appId: string) => Promise<string>
  setSteamBridgeUserRoute: (args: {
    appId: string
    userRoute: 'bottle' | 'bridge' | null
    acknowledgeReason?: SteamBridgeRouteReason
  }) => Promise<{ ok: boolean; error?: string }>
  // Removes the Steam installs the confirmation listed (quick 261230-l5r). `refused` above zero means that something
  // listed is still there; `handedToSteam` that Steam was asked to remove the Mac Steam install; `bottleLeft` that
  // one of the refused is a bridge bottle that could not be deleted, which a notice has named. With `keepBottle` the
  // bridge bottle stays and only the game in it goes (quick 261231-cdj).
  steamRemoveAllCopies: (
    appName: string,
    copies: SteamInstallCopy[],
    keepBottle: boolean
  ) => Promise<{
    removed: number
    refused: number
    handedToSteam?: true
    bottleLeft?: true
    error?: string
  }>
  // Phase 98.2 (98.2-04): the game page's Steam actions, the same slice over `gamelib_app::steam_actions`. `appId` is
  // one string; anything but 1 to 10 digits makes no call and answers the closed value, as does any failure.
  steamDirectLaunchVerdict: (appId: string) => Promise<SteamDirectLaunchView>
  // The refused-restart notice's one-shot "Launch without Steam": the launch's boolean.
  steamLaunchWithoutSteamOnce: (appId: string) => Promise<boolean>
  // "Play here" on the Playing-on-another-device dialog: true when the other device's play claim is gone and the
  // renderer may press Play again.
  steamPlayHere: (appId: string) => Promise<boolean>
  // Phase 96.3 (96.3-09, STM-04): the bottled-Steam setup, answered by the Rust `steamlaunch` slice over the bottled
  // context (the setup runs on the session runtime and can outlast a minute). `options` is absent, `null` or strictly
  // `{ bottleName?, wineVersion? }` (the zod tuple it replaced); a failure is a `status: 'error'` answer, never a
  // rejection. `errorCode` names the coded failures: `crossover-missing` (CrossOver was not found; the setup screen
  // offers it), `crossover-create-timeout` (the capped bottle create ran out of time) and `provision-aborted` (the
  // quit ended the create), and is absent for any other failure (96.3 review IN-02).
  steamBottleProvision: (
    options?: {
      bottleName?: string
      wineVersion?: WineInstallation
    } | null
  ) => Promise<{
    status: 'done' | 'error'
    error?: string
    errorCode?:
      | 'crossover-missing'
      | 'crossover-create-timeout'
      | 'provision-aborted'
  }>
  // The setup screen's progress poll, the same slice: `provisioned` is the Steam bottle's readiness on disk
  // (`cxbottle.conf` and the bottled `steam.exe`), and `bottleName` is the row's or `GameLibSteam`. No `loggedIn`
  // (17-17/WR-02). It takes no argument.
  // `firstRun` is where a setup of this run stands, absent when none ran: `provisioned` turns true while Steam still
  // updates itself (quick 261230-bsh).
  steamBottleStatus: () => Promise<{
    provisioned: boolean
    bottleName: string
    firstRun?: SteamBottleFirstRun
  }>
  // The install form's chosen Wine engine (D-14), the same slice: the TypeScript seam's shape checks and words
  // (`invalid-payload`, `invalid-bin`, `invalid-name`, `invalid-type`, `invalid-lib`, `invalid-lib32`,
  // `invalid-wineserver`), the provenance check against the engines GameLib detected (`unknown-bin`, nothing written),
  // then the detected engine's own record (its known members) stored as the Steam bottle's `wineVersion`, never the
  // renderer's copy. A non-CrossOver engine is accepted, as the seam stayed permissive.
  persistBottleWineVersion: (wineVersion: WineInstallation) => Promise<{
    status: 'done' | 'error'
    error?: string
  }>
  // The install form's Steam targets and the delete route, the same slice (replies byte-equal to the TypeScript's).
  // `appName` is absent, `null` or at most 64 UTF-16 units; one that is not all digits answers the closed reply
  // (`[]`, `{ installAppRoute: false, libraries: [] }`, `{ gamelibDelete: false, delegated: false }`), and so does
  // every failure. `listSteamLibraryTargets` answers the registered libraries to any caller while native install is
  // on, and otherwise only for a bottle-eligible title (quick 261030-o77); `getSteamInstallAppTargets` is the
  // InstallApp route (feature on, native off, a non-bottle title on macOS); `delegated` is true only for Steam's own
  // `steam://uninstall` dialog (D-05).
  listSteamLibraryTargets: (
    appName?: string | null
  ) => Promise<SteamLibraryTarget[]>
  getSteamInstallAppTargets: (appName?: string | null) => Promise<{
    installAppRoute: boolean
    libraries: SteamLibraryTarget[]
  }>
  // `bridgeBottle` is set for a bridge install, with what its bottle holds beyond the game (quick 261231-cdj).
  getSteamDeleteRoute: (appName?: string | null) => Promise<{
    gamelibDelete: boolean
    delegated: boolean
    bridgeBottle: { name: string; contents: BridgeBottleContents } | null
  }>
  // The Steam installs of a title (native, GameLibSteam bottle, own bridge bottle), for "Remove all Steam
  // installs" (macOS only). Anything that cannot be read answers `{ copies: [] }`.
  getSteamInstallCopies: (
    appName: string
  ) => Promise<{ copies: SteamInstallCopy[] }>
  // Phase 92.3 (92.3-11): the save-sync dialog's default save location for a title, answered by the Rust `app-shell` slice. Legendary
  // answers the path legendary computes (an empty text when it stored none), GOG answers the title's `{ name, location }` list (the
  // Documents folder is read by the shell, never sent), and every other runner answers `''`. `alreadyDefinedGogSaves` is read only for GOG.
  getDefaultSavePath: (
    appName: string,
    runner: Runner,
    alreadyDefinedGogSaves: GOGCloudSavesLocation[]
  ) => Promise<string | GOGCloudSavesLocation[]>
  // Phase 92.3 (92.3-14): this launch's sign-in probe outcomes, read by a renderer that mounted after the `signInProbeOutcomes` push.
  // A pure getter over the shell's sign-in owner: it can never start a probe (P3, T-49-11), and the map holds labels only.
  getSignInProbeOutcomes: () => Promise<SignInProbeOutcomeMap>
  // Quick 261220-gt0: the bytes under `<installPath>/<folderName>`, the folder the cancel dialog's "Delete Files" removes. 0 when it
  // is empty; null when it is missing, refused or cannot be walked. Answered by the Rust `app-shell` slice.
  getInstallFolderSize: (
    installPath: string,
    folderName: string
  ) => Promise<number | null>
}

export interface NativeSync {
  // Phase 98.1 (98.1-07): one setting's write (`appName` `default` is the global settings; an absent `value` removes the key), a send
  // of the durable Rust `settings` slice. A refused or failed write is pushed back as `settingWriteFailed`.
  setSetting: (setting: {
    appName: string
    key: keyof AppSettings
    value?: unknown
  }) => void
  // Phase 98.1 (98.1-09): apply the stored tray variant, a send of the same slice so it follows the `setSetting` before it.
  changeTrayColor: () => void
  // Phase 98.2 (98.2-23): empty the store caches and refresh the library, a send of the Rust `app-shell` slice.
  // `showDialog` ends with the "Cache Cleared" dialog; `fromVersionChange` defers the clears until the app is online.
  clearCache: (showDialog?: boolean, fromVersionChange?: boolean) => void
  // Phase 98.1 (98.1-09): store the language and empty the Epic game info cache, a send of the same slice. A failed
  // store is pushed back as `settingWriteFailed`.
  changeLanguage: (language: string) => void
  logError: (message: LogMessage) => void
  logInfo: (message: LogMessage) => void
  showLogFileInFolder: (args: GetLogFileArgs) => void
  openExternalUrl: (url: string) => void
  // Phase 98 (98-01): the clipboard write and the macOS App Management settings link, sends of the Rust `app-shell` slice. Neither
  // awaits anything or rejects; a non-string write is dropped, and the settings link opens one fixed URL on macOS and nothing elsewhere.
  clipboardWriteText: (text: string) => void
  openAppManagementSettings: () => void
  // Phase 98 (98-05): the Ko-fi page link, a send of the Rust `app-shell` slice. It takes no argument (no URL comes from the renderer) and
  // opens one fixed page.
  openKofiPage: () => void
  // Phase 98 (98-05): the other fixed-page link, a send of the Rust `app-shell` slice; it takes no argument and opens one fixed page
  // (the Wine prefix FAQ).
  openWinePrefixFAQ: () => void
  // Phase 98 (98-05): opens a release-notes style link; the Rust `openExternalUrl` validator is its only URL policy (scheme allow-list,
  // 8192 UTF-16 cap), so it opens what `openExternalUrl` opens and drops what it drops.
  openWebviewPage: (url: string) => void
  // Phase 98 (98-05): an OS notification, shown by the Rust `app-shell` slice (skipped in Steam Deck game mode). Both fields are
  // required strings (title at most 512, body at most 8192 UTF-16 units); an unknown key is refused.
  notify: (options: { title: string; body: string }) => void
  // Phase 98 (98-05): the power-save locks the Rust shell holds for the renderer: `lock(false)` holds one prevent-app-suspension lock
  // (a download), `lock(true)` one prevent-display-sleep lock (a running game), each only if none of its kind is held; `unlock`
  // releases both.
  lock: (playing: boolean) => void
  unlock: () => void
  // Phase 98.2 (98.2-04): cancels the Rust work that answers to `id` (a Wine-manager install version, or a runner run's abort
  // id such as the EOS overlay's app name). An id nothing answers to is logged and ignored.
  abort: (id: string) => void
  // Phase 98 (98-05): restarts the app (the Rust `rpc_app_relaunch`); an exit requested while the relaunch is in flight is dropped.
  relaunchApp: () => void
  // Phase 98.4 (98.4-06): the in-app Quit button, console mode and Ctrl+Q; the Rust quit path (`quit_native`) asks about what is
  // running and exits, the same one the tray, the window close and Cmd+Q run.
  quit: () => void
  // Phase 98.4 (98.4-09): the renderer's listeners are up. The Rust shell marks it ready (releasing held pushes and starting the
  // download queue's resume timing), announces re-adopted games, shows the Snap warning, and once per process runs the Windows VC
  // runtime check and raises the read-only stores notice.
  frontendReady: () => void
  // Phase 98.2 (98.2-24): Reset GameLib, a send of the Rust `app-shell` slice. It removes the per-game settings folder and
  // config.json through the guard, then restarts the app; a refused removal sends `removalRefusedNotice` instead.
  resetHeroic: () => void
  // Phase 98 (98-09): the renderer's two connectivity sends, handed to the Rust connectivity owner. `connectivity-changed` reports one of the
  // three status words (anything else is refused by the manifest) and `set-connectivity-online` says a request just worked. A claim is a
  // hint the owner's next probe or offline watch corrects.
  'connectivity-changed': (status: ConnectivityStatus) => void
  'set-connectivity-online': () => void
  // Phase 98 (98-08): opens an existing directory that is not a launchable bundle, and reveals any other existing path (a file, an
  // executable, a bundle) without running it, a send of the Rust `app-shell` slice. A malformed, URL-shaped, UNC or missing path is
  // refused with a fixed log line; the send never rejects.
  openFolder: (path: string) => void
  // Phase 98 (98-08): reveals an existing path in the OS file manager; a path that does not exist does nothing.
  showItemInFolder: (path: string) => void
  // Phase 98 (98-10): writes a game's metadata override (`title`, `art_cover`, `art_square`; an empty string clears a field and no field
  // clears the entry) and pushes `metadataChanged` with the whole override map, a send of the Rust `app-shell` slice. A failed write logs one
  // fixed line and pushes nothing.
  // Phase 98 (98-12): a game's version-pinned flag, a send of the Rust `app-shell` slice: GOG and Amazon set it through their crate, Epic and
  // sideload log that they have no pinning, Steam does nothing. A failure is one logged warning; the send never rejects.
  changeGameVersionPinnedStatus: (
    appName: string,
    runner: Runner,
    status: boolean
  ) => void
  setGameMetadataOverride: (override: {
    appName: string
    title?: string
    art_cover?: string
    art_square?: string
  }) => void
  // Phase 98 (98-08): reveals a game's config file in the OS file manager (`'default'` for the app's own config.json), a send of the Rust
  // `app-shell` slice. It never opens the file; a name that resolves outside the GamesConfig folder reveals nothing.
  showConfigFileInFolder: (appName: string) => void
  // Phase 98 (98-07): the store embed's rect, fired on every ResizeObserver tick (a send: an invoke would pile up a pending promise per
  // tick). The Rust `app-shell` slice carries it unchanged to the embed; a rect that is not four finite numbers is refused.
  storeEmbedSetBounds: (bounds: StoreEmbedBounds) => void
  // Phase 98 (98-06): the renderer's "this in-app dialog is on screen" echo of the ack id a Rust `showDialog` frame carried, routed in
  // process by the Rust `app-shell` slice: an `engine:` id to the engine's handler, a `head:` id to the Steam bridge's, any other id dropped.
  dialogDisplayed: (ackId: string) => void
  // Phase 85 (85-17): the renderer's store write, checked and applied by Rust through the StoreHost.
  storeSet: (storeName: string, keyPath: string, value: unknown) => void
  storeDelete: (storeName: string, keyPath: string) => void
  // The options are never used (T-27-03): a recognised cache store opens from the store table's row.
  storeNew: (storeName: string, options?: Record<string, unknown>) => void
  // Phase 88.1 (88.1-10, D-19): Settings' "copy system information", run by the Rust `info` slice: it reads
  // the same cached information as `getSystemInfo`, formats it as text and writes it to the clipboard. It
  // takes no argument; a failure is logged as fixed text and the send never rejects.
  copySystemInfoToClipboard: () => void
  // Phase 90 (90-15, G-30-01): "Sign out of Steam", a send of the Rust `steamsvc` slice: no argument, queued behind
  // an earlier sign-out, started on the async runtime. It awaits nothing and never rejects.
  logoutSteam: () => void
  // Phase 92.1 (92.1-13, D-21, G-30-01): "Sign out of GOG", a send of the Rust `gog` slice: no argument, queued on the slice's FIFO
  // worker (a second sign-out waits for the first), run over the crate's `gog_logout`. It awaits nothing and never rejects; a sign-out
  // that left cookies or credentials behind is one fixed log line.
  logoutGOG: () => void
  // Phase 98.2 (98.2-04): forgets one game's cached GOG achievements; the outcome is logged, not answered.
  clearAchievementCache: (appName: string) => void
  // Phase 94 (94-29, G-30-01): Humble's sign-out and silent sign-in cancel, sends of the Rust `humble` slice: no
  // argument, queued on the slice's FIFO worker (a stop-login sent after a disconnect runs after the wipe). Neither
  // awaits anything or rejects. `humbleStopLogin` is fired when the sign-in route unmounts before a cookie is accepted.
  humbleDisconnect: () => void
  humbleStopLogin: () => void
  // Phase 92.3 (92.3-11, G-30-01): the Add Game dialog's "Add", a send of the Rust `sideload` slice: the strict sideload game info, queued on
  // the slice's FIFO worker, which stores it, tells the renderer to refresh and adds the shortcuts. It awaits nothing and never rejects; an
  // invalid payload runs nothing.
  addNewApp: (gameInfo: SideloadGameInfo) => void
  // Phase 93 (93-17, D-10, G-30-01): the download queue's controls, sends of the Rust `downloads` slice, delivered to the
  // queue actor in the order they were sent. None awaits anything or rejects.
  removeFromDMQueue: (appName: string) => void
  pauseCurrentDownload: () => void
  resumeCurrentDownload: (appName?: string, runner?: Runner) => void
  cancelDownload: (
    removeDownloaded: boolean,
    appName: string,
    runner: Runner
  ) => void
}
