import { z } from 'zod'
import { SAFETY_TARGET_KINDS } from '../safety'
import { steamGameInfoSchema } from './gameInfoSchema'
import {
  RUST_APP_EXIT,
  RUST_APP_HIDE,
  RUST_APP_RELAUNCH,
  RUST_CLIPBOARD_READ_TEXT,
  RUST_CLIPBOARD_WRITE_TEXT,
  RUST_DIALOG_MESSAGE,
  RUST_DIALOG_OPEN,
  RUST_DIALOG_SAVE,
  RUST_HUMBLE_ACTION_CLOSE,
  RUST_HUMBLE_ACTION_OPEN,
  RUST_HUMBLE_ACTION_POST,
  RUST_HUMBLE_IS_LOGGED_IN,
  RUST_HUMBLE_RECOMPUTE_OWNERSHIP,
  RUST_HUMBLE_SIGN_IN_PROBE,
  RUST_HUMBLE_LOGIN_CLEAR_COOKIES,
  RUST_HUMBLE_LOGIN_CLEAR_STORAGE,
  RUST_HUMBLE_LOGIN_CLOSE,
  RUST_HUMBLE_LOGIN_COOKIES,
  RUST_HUMBLE_LOGIN_COOKIES_FOR_DOMAIN,
  RUST_HUMBLE_LOGIN_OPEN,
  RUST_HUMBLE_LOGIN_TAKE_EVENTS,
  RUST_KEYRING_AVAILABLE,
  RUST_KEYRING_DELETE,
  RUST_KEYRING_GET,
  RUST_KEYRING_SET,
  RUST_MAIN_WINDOW_RAISE,
  RUST_MAIN_WINDOW_HIDE,
  RUST_STEAM_WINDOW_RAISE,
  RUST_NOTIFICATION_SHOW,
  RUST_STEAMPOLL_ACF_ENUMERATE_COPIES,
  RUST_STEAMPOLL_ACF_FIND_OTHER_MANIFESTS,
  RUST_STEAMPOLL_ACF_READ_STATE,
  RUST_STEAMPOLL_ACF_READ_UPDATE,
  RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR,
  RUST_STEAMPOLL_ACF_REMOVE_COPY,
  RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING,
  RUST_STEAMPOLL_ADOPTION_READ,
  RUST_STEAMPOLL_ADOPTION_UNWATCH,
  RUST_STEAMPOLL_ADOPTION_WATCH,
  RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK,
  RUST_STEAMPOLL_BRIDGE_FINALIZED,
  RUST_STEAMPOLL_HOLD_DISCARD,
  RUST_STEAMPOLL_HOLD_DRAIN,
  RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED,
  RUST_STEAMPOLL_INSTALL_START,
  RUST_STEAMPOLL_INSTALL_STOP,
  RUST_STEAMPOLL_MAC_ARCH_VERDICT,
  RUST_STEAMPOLL_NEXT_NOTICE_SEQ,
  RUST_STEAMPOLL_READ_RUNNING_APP_ID,
  RUST_STEAMPOLL_RUNNING_HOLD,
  RUST_STEAMPOLL_RUNNING_LAST_APP_ID,
  RUST_STEAMPOLL_RUNNING_RELEASE,
  RUST_STEAMPOLL_RUNNING_START,
  RUST_STEAMPOLL_RUNNING_STOP,
  RUST_STEAMPOLL_STATUS,
  RUST_STEAMPOLL_UNINSTALL_START,
  RUST_STEAMPOLL_UNINSTALL_STOP,
  RUST_STEAMLIB_INSTALL_SET,
  RUST_STEAMLIB_APPLY_ENRICHMENT,
  RUST_STEAMLIB_BRIDGE_FAILED,
  RUST_STEAMLIB_BRIDGE_RUNNING,
  RUST_STEAMLIB_INSTALL_CLEAR,
  RUST_STEAMLIB_MAC_ARCH,
  RUST_STEAMLIB_RECONCILE,
  RUST_STEAMLIB_SESSION_NATIVE,
  RUST_STEAMLIB_SNAPSHOT,
  RUST_STEAMLIB_UNINSTALL_OBSERVE,
  RUST_STEAMSVC_NOTE_AUTH_TRIGGER,
  RUST_STEAMSVC_NOTE_REFRESH_TRIGGER,
  RUST_STEAMSVC_PROBE_CREDENTIAL,
  RUST_STEAMSVC_REFRESH,
  RUST_STEAMSVC_SESSION_ACQUIRE,
  RUST_STEAMSVC_SESSION_ACQUIRE_OPEN,
  RUST_STEAMBRIDGE_BOTTLE_DISCARD,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
  RUST_STEAMBRIDGE_BOTTLE_SETTLE,
  RUST_STEAMBRIDGE_BOTTLE_STOP,
  RUST_STEAMBRIDGE_DRM_PREFETCH,
  RUST_STEAMBRIDGE_HELPER_HOSTING,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_INSTALL_FINISH,
  RUST_STEAMBRIDGE_LAUNCH,
  RUST_STEAMBRIDGE_OTHER_SESSION,
  RUST_STEAMBRIDGE_PLACE_SHIM,
  RUST_STEAMBRIDGE_PLAY_HERE,
  RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
  RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
  RUST_STEAMBRIDGE_SESSION_PHASE,
  RUST_STEAMBRIDGE_DIALOG_DISPLAYED,
  RUST_STEAMBRIDGE_SESSION_STOP,
  RUST_STEAMBRIDGE_UNINSTALL,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_STOP,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_DELETE_CANCELLED,
  RUST_STEAMINSTALL_DETECT_UPDATES,
  RUST_STEAMINSTALL_HANDOFF,
  RUST_STEAMINSTALL_HELPER_REQUEST,
  RUST_STEAMINSTALL_LIBRARY_TARGETS,
  RUST_STEAMINSTALL_PRESCREEN,
  RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED,
  RUST_STEAMINSTALL_READ_ACF_INSTALLDIR,
  RUST_STEAMINSTALL_RESUME,
  RUST_STEAMINSTALL_SELECT_FILES,
  RUST_STEAMINSTALL_UNINSTALL_NATIVE,
  RUST_STEAMINSTALL_UPDATE_NATIVE,
  RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER,
  RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
  RUST_STEAMINSTALL_VALIDATE,
  RUST_INFO_ANTICHEAT_DOWNLOAD,
  RUST_INFO_ANTICHEAT_INFO,
  RUST_INFO_ANTICHEAT_STATUS,
  RUST_INFO_CROSSOVER_RATING_MAP,
  RUST_INFO_GOG_DISCOUNTS,
  RUST_INFO_OVERRIDES_ATTACH,
  RUST_INFO_OVERRIDES_GET,
  RUST_INFO_OVERRIDES_GET_ALL,
  RUST_INFO_OVERRIDES_SET,
  RUST_INFO_RECENT_ADD,
  RUST_INFO_RECENT_REMOVE,
  RUST_INFO_UMU_GET,
  RUST_INFO_WIKI_CACHE_CLEAR,
  RUST_INFO_WIKI_GET,
  RUST_SHORTCUTS_ADD,
  RUST_SHORTCUTS_EXIST,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_ADD,
  RUST_SHORTCUTS_STEAM_IS_ADDED,
  RUST_SHORTCUTS_STEAM_REMOVE,
  RUST_STEAMCM_ANON_PRODUCT_INFO,
  RUST_STEAMCM_CONTENT_SERVERS,
  RUST_STEAMCM_DEPOT_KEY,
  RUST_STEAMCM_MANIFEST_REQUEST_CODE,
  RUST_STEAMCM_PRODUCT_INFO,
  RUST_STEAMCM_SESSION_RELEASE,
  RUST_STEAMCM_STORE_APPDETAILS,
  RUST_STEAMCM_STORE_ENRICH,
  RUST_WINE_DISCOVER_ALTERNATIVES,
  RUST_WINE_DISCOVER_CROSSOVER,
  RUST_WINE_DXVK_INSTALL_REMOVE,
  RUST_WINE_WINETRICKS_APPLY,
  RUST_WINE_WINETRICKS_AVAILABLE,
  RUST_WINE_WINETRICKS_INSTALLED,
  RUST_WINE_WINETRICKS_INSTALL,
  RUST_WINE_RUN_COMMAND_FOR_GAME,
  RUST_WINE_TOOL_CALL,
  RUST_ENGINE_SET_ONLINE,
  RUST_ENGINE_BOTTLE_PREPARE,
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE,
  RUST_ENGINE_BOTTLE_REMOVE_PER_GAME,
  RUST_ENGINE_BOTTLE_RECONCILE_MARKER,
  RUST_ENGINE_SELECTION_CLEAR,
  RUST_ENGINE_LAUNCH_SELECT,
  RUST_ENGINE_LAUNCH_END,
  RUST_ENGINE_LAUNCH_SETTINGS_GET,
  RUST_ENGINE_STATE_GET,
  RUST_ENGINE_DIALOG_DISPLAYED,
  RUST_ENGINE_DECIDE_LAUNCH,
  RUST_ENGINE_DECIDE_CREATION,
  RUST_ENGINE_PREFLIGHT_CROSSOVER,
  RUST_ENGINE_IS_CROSSOVER_MISSING,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_ENGINE_STATE_RECORD_DECISION,
  RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE,
  RUST_ENGINE_STATE_PUBLISH_OVERLAY_EXIT_NOTICE,
  RUST_ENGINE_RUN_TOOL,
  RUST_ENGINE_CANCEL,
  RUST_ENGINE_RESOLVE_TOOL_SETTINGS,
  RUST_ENGINE_NON_CROSSOVER_ENGINE,
  RUST_ENGINE_FALLBACK_ENSURE,
  RUST_KNOWNFIX_APPLY_REGISTRY,
  RUST_KNOWNFIX_FETCH_REMOTE,
  RUST_KNOWNFIX_LAUNCH_OVERRIDES,
  RUST_KNOWNFIX_REPORT_DETECTED,
  RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV,
  RUST_LAUNCH_EPIC_SERVICE_OFFLINE,
  RUST_LAUNCH_KNOWN_FIX_ENV,
  RUST_LAUNCH_PREPARE,
  RUST_LAUNCH_PREPARE_WINE_BEGIN,
  RUST_LAUNCH_PREPARE_WINE_FINISH,
  RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH,
  RUST_LAUNCH_RUNNER_CALL,
  RUST_LAUNCH_RUNNER_KILL,
  RUST_LAUNCH_RUNNER_ABORT,
  RUST_LAUNCH_WINE_COMMAND,
  RUST_LAUNCH_WINE_PATH,
  RUST_LAUNCH_SPAWN_ASYNC,
  RUST_LAUNCH_TRACKED_KILL,
  RUST_LAUNCH_TRACKED_KILL_ALL,
  RUST_LAUNCH_GAMES_RUNNING,
  RUST_LAUNCH_GAMES_LIST,
  RUST_LAUNCH_ASK_FORCE_UNINSTALL,
  RUST_LAUNCH_RUN,
  RUST_LAUNCH_FLIGHT_END,
  RUST_LAUNCH_READOPTED_ANNOUNCE,
  RUST_LAUNCH_WINDOW_RAISE,
  RUST_LEGENDARY_LIBRARY_INIT,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REFRESH_INSTALLED,
  RUST_LEGENDARY_GAME_INFO,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_APPLY_MAC_ARCH,
  RUST_LEGENDARY_FORCE_UNINSTALL,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_UNINSTALL,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_DEFAULT_SAVE_PATH,
  RUST_LEGENDARY_CLEAR_CACHE,
  RUST_LEGENDARY_CLEANUP,
  RUST_LEGENDARY_GAMES_LIST,
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_IS_LOGGED_IN,
  RUST_LEGENDARY_LIBRARY_SNAPSHOT,
  RUST_LEGENDARY_LOGIN,
  RUST_LEGENDARY_LOGOUT,
  RUST_LEGENDARY_PROBE,
  RUST_LEGENDARY_UPDATE,
  RUST_GOG_LIBRARY_SNAPSHOT,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_EXTRA_INFO,
  RUST_GOG_LAUNCH_OPTIONS,
  RUST_GOG_REFRESH,
  RUST_GOG_REFRESH_INSTALLED,
  RUST_GOG_APPLY_MAC_ARCH,
  RUST_GOG_CHANGE_PINNED_STATUS,
  RUST_GOG_EXECUTABLE,
  RUST_GOG_PRODUCT_API,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_UNINSTALL,
  RUST_GOG_INSTALL,
  RUST_GOG_UPDATE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_REPAIR,
  RUST_GOG_IMPORT,
  RUST_GOG_FORCE_UNINSTALL,
  RUST_GOG_DEFAULT_SAVE_PATHS,
  RUST_GOG_SYNC_SAVES,
  RUST_GOG_REDIST_QUEUE_ELEMENT,
  RUST_GOG_PROBE_SESSION,
  RUST_GOG_CLEAR_CACHE,
  RUST_GOG_PRESENCE_SETTING_CHANGED,
  RUST_GOG_ACHIEVEMENTS,
  RUST_GOG_ACHIEVEMENTS_CLEAR,
  RUST_GOG_PLAYTIME_GET,
  RUST_LAUNCH_SETUP_ENV_VARS,
  RUST_LAUNCH_SETUP_WINE_ENV_VARS,
  RUST_LAUNCH_SETUP_WRAPPER_ENV_VARS,
  RUST_LAUNCH_SETUP_WRAPPERS,
  RUST_LAUNCH_VERIFY_WINE_PREFIX,
  RUST_WINE_RELEASES_INFO_READY,
  RUST_WINE_RUN_COMMAND,
  RUST_WINE_VALID,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE,
  RUST_STORE_READ_ONLY_NOTICE,
  RUST_SCAN_CONTAINED_REAL,
  RUST_SCAN_PE_IMPORTED_DLLS,
  RUST_SCAN_STEAMSTUB_SECTION,
  RUST_SCAN_STEAM_API_IMPORTS,
  RUST_SCAN_STEAM_DRM,
  RUST_SCAN_WINEMAC_METAL_EXPORTS,
  RUST_STEAMFILES_FIND_ACF,
  RUST_STEAMFILES_PARSE_VALVE_MANIFEST,
  RUST_STEAMFILES_READ_ACF,
  RUST_STEAMFILES_READ_INSTALLSCRIPT,
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMFILES_READ_LOCALCONFIG_BETA_KEY,
  RUST_STEAMFILES_READ_RUNNING_APP_ID,
  RUST_STEAMFILES_SCAN_ACFS,
  RUST_STEAMFILES_SHORTCUTS_APPLY,
  RUST_STEAMFILES_SHORTCUTS_READ,
  RUST_SHELL_OPEN_PATH,
  RUST_SHELL_SHOW_ITEM_IN_FOLDER,
  RUST_STORE_EMBED_BACK,
  RUST_STORE_EMBED_CLOSE,
  RUST_STORE_EMBED_FORWARD,
  RUST_STORE_EMBED_HIDE,
  RUST_STORE_EMBED_NAVIGATE,
  RUST_STORE_EMBED_OPEN,
  RUST_STORE_EMBED_RELOAD,
  RUST_STORE_EMBED_SET_BOUNDS,
  RUST_STORE_EMBED_SHOW,
  RUST_STORE_EMBED_TAKE_NAV_EVENTS,
  RUST_TRAY_SET_ICON,
  RUST_WAKE_LOCK_START,
  RUST_WAKE_LOCK_STOP,
  RUST_WINDOWS_SHELL_FOLDER_READ,
  type RustInvokeChannel
} from '../sidecarTransport'

/**
 * Phase 67 D-13: one args-tuple schema per RUST_INVOKE_CHANNELS entry, consumed by
 * `meta/genIpcContract.ts` to emit Rust arg structs, and by `requestRustInvoke` (type-only,
 * via `RustInvokeArgsOf`) so call sites are checked at compile time. The sidecar does not
 * re-check these at runtime. Kept out of `sidecarTransport.ts` because the preload value-imports
 * that file and zod must not reach the renderer.
 *
 * Written against what the Rust arms in `src-tauri/src/store_embed.rs` actually read. Plain
 * `z.object` (not strict): args are sidecar-produced and Electron option objects carry extra keys
 * Rust ignores. An optional trailing positional maps to serde `Option` and the generated `from_args` reads absent
 * AND JSON null as None (JSON turns a positional `undefined` into null), so schemas for those
 * positionals use `.nullish()` to say so.
 */

/** The keyring slot is optional on the wire: Rust defaults an absent or null slot to the Steam token. */
/** One opaque object the engine crate decodes strictly (the 87-42 bottle, ledger and selection ops). */
const engineOpRequest = z.tuple([
  z.unknown().meta({ title: 'request', 'x-rust-value': true })
])
const slot = z.string().nullish().meta({ title: 'slot' })
const label = z.string().meta({ title: 'label' })
const names = z.array(z.string()).meta({ title: 'names' })
const dialogFilters = z.array(
  z.object({
    name: z.string().optional(),
    extensions: z.array(z.string()).optional()
  })
)
const bounds = {
  x: z.number(),
  y: z.number(),
  w: z.number(),
  h: z.number()
}
// Library, metadata snapshot and install-state payloads of the Refresh/enrichment ops: opaque
// here, strictly typed (serde deny_unknown_fields) in `gamelib-steamcm`.
const opaque = (title: string) =>
  z.unknown().meta({ title, 'x-rust-value': true })
// ---- Steam polling (Phase 80). Mirrors the gamelib-steampoll op args; the crate re-validates with
// deny_unknown_fields. appId stays a string here (the crate enforces the numeric constraint).
const pollRoots = z
  .object({
    steamRoot: z.string(),
    bottleSteamappsRoot: z.string().nullish(),
    bridgeSteamappsRoot: z.string().nullish()
  })
  .strict()
const pollSource = z.enum(['native', 'bottle', 'bridge'])
// A Steam appId on a `steamlib_*` channel is one to ten ASCII digits, and its strings are bounded (V5).
// genIpcContract supports neither a pattern nor a length keyword, so these are refinements: zod enforces
// them here, the generator sees plain strings, and the crate's dispatch re-validates all of it.
const steamlibAppId = z
  .string()
  .refine((v) => /^\d{1,10}$/.test(v), 'appId: 1 to 10 digits')
const steamlibText = (max: number) =>
  z.string().refine((v) => v.length <= max, `at most ${max} characters`)
/** The most entries one Refresh, and the most appIds one list, carries. */
const STEAMLIB_MAX_ENTRIES = 20000
const steamlibAppIds = z
  .array(steamlibAppId)
  .refine((v) => v.length <= STEAMLIB_MAX_ENTRIES, 'at most 20000 appIds')
const steamlibAppArg = z.tuple([z.object({ appId: steamlibAppId }).strict()])
// Phase 90 (90-14): the Steam services channels. A reason is one of the eight `AuthSessionReason` words; text is bounded.
const steamsvcReason = z.enum([
  'user-refresh',
  'login',
  'user-install',
  'prescreen',
  'redeem',
  'shared-redist',
  'plan-retry',
  'original-restore'
])
const steamsvcText = (max: number) =>
  z.string().refine((v) => v.length <= max, `at most ${max} characters`)
// Phase 96.1 (96.1-07): a bottle provision's cancel id, the engine's own rule (1 to 64 of `[A-Za-z0-9_-]`). A refine, not a
// `pattern`: the contract generator takes no JSON Schema `pattern`, and the crate checks the same rule again.
const bottleCancelId = steamsvcText(64).refine(
  (v) => /^[A-Za-z0-9_-]{1,64}$/.test(v),
  'a cancel id is 1 to 64 of A-Z, a-z, 0-9, _ and -'
)
// Phase 96.1 (96.1 IN-04): the most a provision's `fallbackSettings` may serialize to, in UTF-16 code units of its compact
// JSON (a game's settings are a few KB). The crate bounds the same text the same way (`FALLBACK_SETTINGS_MAX`).
const BOTTLE_FALLBACK_SETTINGS_MAX = 65536
const fallbackSettingsFit = (value: unknown): boolean => {
  try {
    return (JSON.stringify(value)?.length ?? 0) <= BOTTLE_FALLBACK_SETTINGS_MAX
  } catch {
    return false
  }
}
// Phase 96.1 (96.1-06): the facts of one app's bottle the TS read from its own stores (D-06), the crate's `BottleFacts`: at
// most 8 protected names and 16 hint binaries, every string in UTF-16 code units. Shared by the stop family and (96.2-11) the
// launch, which keeps them with the session record.
const steambridgeBottleFacts = z
  .object({
    protectedNames: z
      .array(steamsvcText(256))
      .refine((v) => v.length <= 8, 'at most 8 names'),
    drmRunnerBinDir: steamsvcText(4096).nullable().meta({ 'x-secret': true }),
    registeredWineserverBin: steamsvcText(4096)
      .nullable()
      .meta({ 'x-secret': true }),
    hintWineBins: z
      .array(steamsvcText(4096))
      .refine((v) => v.length <= 16, 'at most 16 binaries')
      .meta({ 'x-secret': true })
  })
  .strict()
// Phase 96.2 (96.2-11): the most a launch's `redistSettings` may serialize to, in UTF-16 code units of its compact JSON; the
// crate bounds the same text in bytes (`REDIST_SETTINGS_BYTES_MAX`).
const STEAMBRIDGE_LAUNCH_REDIST_SETTINGS_MAX = 65536
const launchRedistSettingsFit = (value: unknown): boolean => {
  try {
    return (
      (JSON.stringify(value)?.length ?? 0) <=
      STEAMBRIDGE_LAUNCH_REDIST_SETTINGS_MAX
    )
  } catch {
    return false
  }
}
// Phase 90.1 (90.1-19): the Steam install ops. The bounds are the crate's (`gamelib_steaminstall::ops`): zod's `.length`
// counts UTF-16 code units and so does the crate, so the two refuse alike (the 90 WR-04 class). An appId is bounded text,
// not a digit pattern, because the crate answers an invalid id with the op's own refusal. A path is `x-secret`: the
// generated Args prints `<redacted>` for it, so no path reaches a log through `Debug` (T-28-04).
const STEAMINSTALL_PATH_MAX = 65536
const steaminstallAppId = steamsvcText(64).meta({ title: 'appId' })
const steaminstallPath = steamsvcText(STEAMINSTALL_PATH_MAX).meta({
  'x-secret': true
})
// The meta goes on the outermost schema: on an inner one, `.nullish()` drops it from the JSON Schema.
const steaminstallOptPath = steamsvcText(STEAMINSTALL_PATH_MAX)
  .nullish()
  .meta({ 'x-secret': true })
// The TS `InstallArgs` the queue sends, passed through whole (the crate reads `path` and `steamOptInDlc`): opaque here and
// in the generated Args, bounded by the crate. It can hold a path, so it is `x-secret` too.
const steaminstallOpaque = (title: string) =>
  z
    .record(z.string(), z.unknown())
    .meta({ title, 'x-rust-value': true, 'x-secret': true })
const steaminstallInstallArgs = steaminstallOpaque('installArgs')
const STEAMINSTALL_LIST_MAX = 20000
// A build, depot, manifest or DLC id: bounded text (the crate checks the digits).
const steaminstallId = steamsvcText(64)
const steaminstallIds = z
  .array(steaminstallId)
  .refine((v) => v.length <= STEAMINSTALL_LIST_MAX, 'too many ids')
// Phase 90.2 (90.2-20): the Steam launch ops. An appId is a u32 in ASCII digits and a flight id the launch funnel's
// 32 lowercase hex digits, refined here and re-decoded by the crate (`gamelib_steamlaunch::ops::decode`, T-90.2-44), so
// a refusal names no value.
const steamlaunchAppId = z
  .string()
  .refine(
    (v) => /^\d{1,10}$/.test(v) && Number(v) <= 4294967295,
    'appId: a u32 in digits'
  )
// Phase 95.3 (95.3-10): the bridge update's opt-in DLC set, the bound the `steamlaunch_update` route puts on it: each id a u32 in
// digits, none repeated, at most 1024 (T-90.2-62). The crate re-checks it (`UpdateArgs::within_bounds`).
const steambridgeOptInDlc = z
  .array(steamlaunchAppId)
  .refine((v) => v.length <= 1024, 'too many opt-in DLC ids')
  .refine((v) => new Set(v).size === v.length, 'opt-in DLC ids repeat')
const steamlaunchFlightId = z
  .string()
  .refine((v) => /^[0-9a-f]{32}$/.test(v), 'flightId: 32 hex digits')
const steamlaunchAppArg = z.tuple([
  z.object({ appId: steamlaunchAppId }).strict()
])
const steaminstallAppArg = z.tuple([
  z.object({ appId: steaminstallAppId }).strict()
])
const steaminstallAcfArg = z.tuple([
  z
    .object({ steamappsDir: steaminstallPath, appId: steaminstallAppId })
    .strict()
])
// The protected roots a removal refuses to touch: every one a path, so the whole list is `x-secret`.
const steaminstallPaths = z
  .array(steamsvcText(STEAMINSTALL_PATH_MAX))
  .refine((v) => v.length <= STEAMINSTALL_LIST_MAX, 'too many paths')
  .optional()
  .meta({ 'x-secret': true })
// Every store's installed games, as `collectKnownInstalls` gives them (`key` is `<runner>:<appName>`, an install's
// identity, not a secret). `null` is "could not be read", which the safety check refuses.
const steaminstallKnownInstalls = z
  .array(
    z
      .object({
        key: steamsvcText(1024),
        path: steaminstallPath,
        title: steamsvcText(1024).nullish()
      })
      .strict()
  )
  .refine((v) => v.length <= STEAMINSTALL_LIST_MAX, 'too many installs')
  .nullish()
// `DownloadSteamDepotsOpts` as the bridge passes it (`BridgeDepotOpts`). `oldGidByDepot` is `[depotId, gid]` pairs in ACF
// order, which the generator cannot type, so it is an opaque value the crate decodes.
const steaminstallDepotOpts = z
  .object({
    os: z.enum(['macos', 'windows', 'linux']),
    language: steamsvcText(1024).nullish(),
    branch: steamsvcText(1024).nullish(),
    targetSteamappsDir: steaminstallPath,
    installdir: steamsvcText(1024),
    defaultSteamPath: steaminstallOptPath,
    sessionReason: steamsvcReason.nullish(),
    oldGidByDepot: z
      .array(z.tuple([steaminstallId, steaminstallId]))
      .refine((v) => v.length <= STEAMINSTALL_LIST_MAX, 'too many depots')
      .nullish()
      .meta({ title: 'oldGidByDepot', 'x-rust-value': true }),
    chosenOptInDlc: steaminstallIds.nullish()
  })
  .strict()
// One Steam entry travels as the strict Steam GameInfo schema (zod enforces it at the sender) and is
// an opaque value in the generated Args: the owner truncates every string and strips what the schema
// does not declare (D-08, the Refresh strip), so the crate does not re-declare a hundred fields here.
const steamlibGame = steamGameInfoSchema.meta({
  title: 'game',
  'x-rust-value': true
})
const pollAppArg = z.tuple([z.object({ appId: z.string() }).strict()])

// One pending adoption (Phase 81 D-07). The generated shell struct has no string-pattern or
// length keywords (genIpcContract supports neither), so the appId and size bounds are refinements:
// zod enforces them here, the generator sees plain strings, and the crate re-validates all of it.
const adoptionWatchArgs = z
  .object({
    appId: z
      .string()
      .refine((v) => /^\d{1,10}$/.test(v), 'appId: 1 to 10 digits'),
    manifestPath: z
      .string()
      .refine(
        (v) => v.length >= 1 && v.length <= 4096,
        'manifestPath: 1 to 4096'
      ),
    baselineContent: z
      .string()
      .refine((v) => v.length <= 1048576, 'baselineContent: at most 1 MiB'),
    recordedAtMs: z.number().finite(),
    steamPid: z.number().int().min(0).max(4294967295),
    installAppFallback: z.boolean().optional()
  })
  .strict()
const pollRootsAppArg = z.tuple([
  z.object({ roots: pollRoots, appId: z.string() }).strict()
])
const pollRootsAppSourceArg = z.tuple([
  z.object({ roots: pollRoots, appId: z.string(), source: pollSource }).strict()
])
const pollDirAppArg = z.tuple([
  z.object({ steamappsDir: z.string(), appId: z.string() }).strict()
])
const pathArg = z.tuple([z.object({ path: z.string() }).strict()])
const pathAppArg = z.tuple([
  z.object({ path: z.string(), appId: z.string() }).strict()
])
const dirsArg = z.tuple([
  z.object({ steamappsDirs: z.array(z.string()) }).strict()
])
const dirsAppArg = z.tuple([
  z.object({ steamappsDirs: z.array(z.string()), appId: z.string() }).strict()
])
// shortcuts_apply: the mutation (op add/update/remove over string/int32 entry fields) is an
// opaque value validated in-crate with deny_unknown_fields (the precedent was the depot job envelope, retired in
// 90.1-27).
const applyArg = z.tuple([
  z
    .object({
      path: z.string(),
      mutation: z.unknown().meta({ title: 'mutation', 'x-rust-value': true })
    })
    .strict()
])
// Phase 82 (D-07): the safety request, mirroring gamelib-safety wire.rs `Request` field for field
// (deny_unknown_fields there, strict here). `knownInstalls: null` means "the list could not be
// read" and yields `unknown` in the crate, so it must survive the boundary as null.
const safetyRequestArg = z.tuple([
  z
    .object({
      targets: z.array(
        z
          .object({
            id: z.string(),
            path: z.string(),
            kind: z.enum(SAFETY_TARGET_KINDS),
            trustRoot: z.string().nullish(),
            executable: z.string().nullish()
          })
          .strict()
      ),
      knownInstalls: z
        .array(z.object({ key: z.string(), path: z.string() }).strict())
        .nullable(),
      selfKey: z.string().nullish(),
      protectedRoots: z.array(z.string())
    })
    .strict()
])
const exePath = z.tuple([z.object({ exePath: z.string() })])
const empty = z.tuple([])
/** One header or one multipart part of a Humble server-action POST: an ordered `{ name, value }`. */
const humbleActionPair = z
  .object({ name: z.string(), value: z.string() })
  .strict()

/**
 * A `WineInstallation` (or `null`) as `wine_valid` takes it, opaque to the generated Rust decode
 * (`x-rust-value`). The shell keeps only the six declared keys, each of the declared
 * type, before the crate sees it (T-87-70): a persisted wine with a legacy key still answers.
 */
const wineInstallation = z
  .unknown()
  .meta({ title: 'wine', 'x-rust-value': true })

/**
 * One log writer of a runner call, as `LogWriter.handOff()` answers it: the typed target (the `LogFrameTarget` shape, a
 * closed `kind` and never a path; `runner` for a `runner` or `game` target, `appName` and `type` for a `game` one), whether
 * its logs are disabled and whether the writer's first accepted entry must rotate the file. The crate checks the target
 * the way the log writer does and drops one it refuses.
 */
const runnerLogHandOff = z
  .object({
    target: z
      .object({
        kind: z.enum(['general', 'gogRedist', 'runner', 'game']),
        appName: z.string().optional(),
        runner: z.string().optional(),
        type: z
          .enum(['launch', 'install', 'import', 'repair', 'update', 'setup'])
          .optional()
      })
      .strict(),
    disabled: z.boolean().optional(),
    rotate: z.boolean().optional()
  })
  .strict()

/**
 * The game settings a known-fix op acts on, opaque to the generated Rust decode (`x-rust-value`): the crate
 * checks it is a JSON object before it reads a field.
 */
const knownFixGameSettings = z
  .unknown()
  .refine(
    (value) =>
      typeof value === 'object' && value !== null && !Array.isArray(value),
    'gameSettings must be an object'
  )
  .meta({ title: 'gameSettings', 'x-rust-value': true })

/** A string-to-string env map as the known-fix overlay op takes it, opaque to the generated decode. */
const knownFixEnvMap = (title: string) =>
  z.record(z.string(), z.string()).meta({ title, 'x-rust-value': true })

/**
 * Phase 94 (94-22): the game a shortcut op is told about, as `gamelib-shortcuts` `ShortcutGame` reads it. The title
 * names the files; the app name and runner are what a shortcut launches. Optional fields are absent when the
 * library holds no value.
 */
const shortcutGame = z
  .object({
    appName: z.string(),
    runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
    title: z.string(),
    isDlc: z.boolean(),
    artSquare: z.string().optional(),
    artCover: z.string().optional(),
    artLogo: z.string().optional(),
    installPath: z.string().optional(),
    executable: z.string().optional(),
    canAddSteamShortcut: z.boolean(),
    gogExecutable: z.string().optional(),
    gogProductIcon: z.string().optional()
  })
  .strict()

/** Phase 94 (94-22): the slice of the global settings a shortcut op reads (`ShortcutSettings`). */
const shortcutSettings = z
  .object({
    addDesktopShortcuts: z.boolean(),
    addStartMenuShortcuts: z.boolean(),
    addSteamShortcuts: z.boolean(),
    defaultSteamPath: z.string().optional()
  })
  .strict()

/** Phase 94 (94-22): the one argument of the three Steam shortcut ops. */
const shortcutSteamArgs = z
  .object({ game: shortcutGame, settings: shortcutSettings })
  .strict()

/** One save location of the GOG save ops (the crate's `SaveLocation`): its name and the folder. */
const gogSaveLocation = z
  .object({ name: z.string(), location: z.string() })
  .strict()

/** `gog_uninstall`'s second argument (the crate's `RemoveArgs`): whether the game's Wine prefix goes too. */
const removeArgs = z
  .object({ shouldRemovePrefix: z.boolean().optional() })
  .strict()
  .meta({ title: 'remove' })

/**
 * The removal census of the GOG ops that delete or move an install (the crate's `RemovalInputs`, 92-23): every other store's installs
 * (`null` when a store could not be listed, which refuses), the extra protected roots and each census key's title.
 */
const gogRemoval = z
  .object({
    knownInstalls: z
      .array(z.object({ key: z.string(), path: z.string() }).strict())
      .nullable(),
    protectedRoots: z.array(z.string()).optional(),
    knownTitles: z
      .record(z.string(), z.string())
      .meta({ title: 'knownTitles', 'x-rust-value': true })
      .optional()
  })
  .strict()
  .meta({ title: 'removal' })

export const rustInvokeArgs = {
  // ---- Keychain
  [RUST_KEYRING_GET]: z.tuple([slot]).meta({
    'x-error-prefix': 'keyring'
  }),
  [RUST_KEYRING_SET]: z
    .tuple([z.string().meta({ title: 'secret', 'x-secret': true }), slot])
    .meta({ 'x-error-prefix': 'keyring' }),
  [RUST_KEYRING_DELETE]: z.tuple([slot]).meta({
    'x-error-prefix': 'keyring'
  }),
  [RUST_KEYRING_AVAILABLE]: z.tuple([slot]).meta({
    'x-error-prefix': 'keyring'
  }),
  // ---- Dialogs, notification, shell
  [RUST_DIALOG_OPEN]: z.tuple([
    z.object({
      title: z.string().optional(),
      defaultPath: z.string().optional(),
      properties: z.array(z.string()).optional(),
      filters: dialogFilters.optional()
    })
  ]),
  [RUST_DIALOG_MESSAGE]: z.tuple([
    z.object({
      message: z.string().optional(),
      title: z.string().optional(),
      kind: z.string().optional(),
      buttons: z.array(z.string()).optional()
    })
  ]),
  [RUST_DIALOG_SAVE]: z.tuple([
    z.object({
      defaultPath: z.string().optional(),
      filters: dialogFilters.optional()
    })
  ]),
  [RUST_NOTIFICATION_SHOW]: z.tuple([
    z.object({ title: z.string().optional(), body: z.string().optional() })
  ]),
  [RUST_SHELL_SHOW_ITEM_IN_FOLDER]: z.tuple([
    z.string().meta({ title: 'path' })
  ]),
  [RUST_SHELL_OPEN_PATH]: z.tuple([z.string().meta({ title: 'path' })]),
  // ---- App lifecycle
  [RUST_APP_EXIT]: empty,
  [RUST_APP_RELAUNCH]: empty,
  [RUST_APP_HIDE]: empty,
  [RUST_MAIN_WINDOW_RAISE]: empty,
  [RUST_MAIN_WINDOW_HIDE]: empty,
  [RUST_STEAM_WINDOW_RAISE]: empty,
  // ---- Clipboard, tray
  [RUST_CLIPBOARD_WRITE_TEXT]: z.tuple([z.string().meta({ title: 'text' })]),
  [RUST_CLIPBOARD_READ_TEXT]: empty,
  [RUST_TRAY_SET_ICON]: z.tuple([
    z.object({ variant: z.enum(['auto', 'light', 'dark']) })
  ]),
  // ---- Login windows (Humble / Epic / GOG)
  [RUST_HUMBLE_LOGIN_OPEN]: z.tuple([
    z.string().meta({ title: 'url' }),
    z.boolean().meta({ title: 'visible' }),
    z.string().meta({ title: 'user_agent' })
  ]),
  [RUST_HUMBLE_LOGIN_COOKIES]: z.tuple([
    label,
    z.string().meta({ title: 'host' }),
    names
  ]),
  [RUST_HUMBLE_LOGIN_COOKIES_FOR_DOMAIN]: z.tuple([
    label,
    z.string().meta({ title: 'domain' }),
    names
  ]),
  [RUST_HUMBLE_LOGIN_TAKE_EVENTS]: z.tuple([label]),
  [RUST_HUMBLE_LOGIN_CLOSE]: z.tuple([label]),
  [RUST_HUMBLE_LOGIN_CLEAR_COOKIES]: z.tuple([
    label,
    z.string().meta({ title: 'domain' })
  ]),
  [RUST_HUMBLE_LOGIN_CLEAR_STORAGE]: z.tuple([
    z.string().meta({ title: 'origin_url' }),
    z.string().meta({ title: 'user_agent' })
  ]),
  // ---- Humble server-action session (debug humble-library-cloudflare-403): the Rust shell
  // re-validates every field (https + humblebundle host, same-origin path, header allowlist,
  // size bounds); this schema is only the wire shape. The POST arg is a plain object tuple, not
  // `x-field-errors`: that mode takes scalar and array-of-scalar properties only, and `headers`
  // and `parts` are arrays of `{ name, value }`.
  [RUST_HUMBLE_ACTION_OPEN]: z
    .tuple([
      z
        .object({ pageUrl: z.string(), userAgent: z.string().nullish() })
        .strict()
    ])
    .meta({ 'x-field-errors': true }),
  [RUST_HUMBLE_ACTION_POST]: z.tuple([
    z
      .object({
        sessionId: z.string(),
        path: z.string(),
        headers: z.array(humbleActionPair),
        bodyKind: z.enum(['multipart', 'text']),
        text: z.string().nullish(),
        parts: z.array(humbleActionPair).nullish(),
        referrer: z.string().nullish(),
        redirect: z.enum(['follow', 'manual']).nullish()
      })
      .strict()
  ]),
  [RUST_HUMBLE_ACTION_CLOSE]: z
    .tuple([z.object({ sessionId: z.string() }).strict()])
    .meta({ 'x-field-errors': true }),
  // Phase 94 (94-29, D-24): the sidecar's three remaining Humble calls. The probe names why it reads the stored
  // session (the read's trigger label); the other two take nothing.
  [RUST_HUMBLE_SIGN_IN_PROBE]: z.tuple([
    z
      .object({ trigger: z.enum(['boot-probe', 'humble-health-check']) })
      .strict()
  ]),
  [RUST_HUMBLE_IS_LOGGED_IN]: z.tuple([]),
  [RUST_HUMBLE_RECOMPUTE_OWNERSHIP]: z.tuple([]),
  // ---- Store embed
  [RUST_STORE_EMBED_OPEN]: z
    .tuple([
      z.object({
        url: z.string(),
        ...bounds,
        storeKey: z.string(),
        homeUrl: z.string().nullish()
      })
    ])
    .meta({ 'x-field-errors': true }),
  [RUST_STORE_EMBED_SET_BOUNDS]: z
    .tuple([z.object(bounds)])
    .meta({ 'x-field-errors': true }),
  [RUST_STORE_EMBED_HIDE]: empty,
  [RUST_STORE_EMBED_SHOW]: empty,
  [RUST_STORE_EMBED_CLOSE]: empty,
  [RUST_STORE_EMBED_TAKE_NAV_EVENTS]: empty,
  [RUST_STORE_EMBED_BACK]: empty,
  [RUST_STORE_EMBED_FORWARD]: empty,
  [RUST_STORE_EMBED_RELOAD]: empty,
  [RUST_STORE_EMBED_NAVIGATE]: z
    .tuple([z.object({ url: z.string() })])
    .meta({ 'x-field-errors': true }),
  // ---- Wake lock
  [RUST_WAKE_LOCK_START]: z.tuple([z.string().meta({ title: 'kind' })]),
  [RUST_WAKE_LOCK_STOP]: z.tuple([
    z.number().int().min(0).max(4294967295).meta({ title: 'id' })
  ]),
  // ---- Executable scanners (all-string args objects; D-08: paths in, never bytes)
  [RUST_SCAN_STEAM_API_IMPORTS]: z.tuple([
    z.object({ exePath: z.string(), appId: z.string() })
  ]),
  [RUST_SCAN_STEAM_DRM]: exePath,
  [RUST_SCAN_STEAMSTUB_SECTION]: exePath,
  [RUST_SCAN_PE_IMPORTED_DLLS]: exePath,
  [RUST_SCAN_CONTAINED_REAL]: z.tuple([
    z.object({ path: z.string(), rootDir: z.string() })
  ]),
  [RUST_SCAN_WINEMAC_METAL_EXPORTS]: z.tuple([
    z.object({ wineBundlePath: z.string() })
  ]),
  // ---- Destructive-path safety (Phase 82; D-06/D-07)
  [RUST_SAFETY_CHECK_REMOVAL]: safetyRequestArg,
  [RUST_SAFETY_REMOVE_TREE]: safetyRequestArg,
  // ---- The read-only stores notice (Phase 85, 85-16, D-12): TS's entries, merged by Rust. Store
  // keys and closed reason words only, never a value. The generator takes no length keywords, so
  // Rust bounds the key length and the entry count itself (store_native::read_only_notice).
  [RUST_STORE_READ_ONLY_NOTICE]: z.tuple([
    z
      .object({
        tsEntries: z.array(
          z
            .object({
              storeKey: z.string(),
              reason: z.enum(['newer', 'failed'])
            })
            .strict()
        )
      })
      .strict()
  ]),
  // ---- Steam local files (Phase 75; paths in, typed results out)
  [RUST_STEAMFILES_FIND_ACF]: dirsAppArg,
  [RUST_STEAMFILES_PARSE_VALVE_MANIFEST]: pathArg,
  [RUST_STEAMFILES_READ_ACF]: pathArg,
  [RUST_STEAMFILES_READ_INSTALLSCRIPT]: pathArg,
  [RUST_STEAMFILES_READ_LIBRARY_FOLDERS]: pathArg,
  [RUST_STEAMFILES_READ_LOCALCONFIG_BETA_KEY]: pathAppArg,
  [RUST_STEAMFILES_READ_RUNNING_APP_ID]: pathArg,
  [RUST_STEAMFILES_SCAN_ACFS]: dirsArg,
  [RUST_STEAMFILES_SHORTCUTS_APPLY]: applyArg,
  [RUST_STEAMFILES_SHORTCUTS_READ]: pathArg,
  // ---- Steam install/uninstall/running polling (Phase 80)
  [RUST_STEAMPOLL_ACF_ENUMERATE_COPIES]: pollRootsAppArg,
  [RUST_STEAMPOLL_ACF_FIND_OTHER_MANIFESTS]: z.tuple([
    z
      .object({
        steamappsDir: z.string(),
        installdir: z.string(),
        appId: z.string()
      })
      .strict()
  ]),
  [RUST_STEAMPOLL_ACF_READ_STATE]: pollRootsAppSourceArg,
  [RUST_STEAMPOLL_ACF_READ_UPDATE]: pollRootsAppSourceArg,
  [RUST_STEAMPOLL_ACF_READ_UPDATE_FROM_DIR]: pollDirAppArg,
  [RUST_STEAMPOLL_ACF_REMOVE_COPY]: pollRootsAppSourceArg,
  [RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING]: z.tuple([
    z.object({ roots: pollRoots }).strict()
  ]),
  [RUST_STEAMPOLL_ADOPTION_READ]: z.tuple([adoptionWatchArgs]),
  [RUST_STEAMPOLL_ADOPTION_UNWATCH]: pollAppArg,
  [RUST_STEAMPOLL_ADOPTION_WATCH]: z.tuple([adoptionWatchArgs]),
  [RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK]: pollDirAppArg,
  [RUST_STEAMPOLL_BRIDGE_FINALIZED]: z.tuple([
    z.object({ appId: z.string(), finalized: z.boolean() }).strict()
  ]),
  [RUST_STEAMPOLL_HOLD_DISCARD]: empty,
  [RUST_STEAMPOLL_HOLD_DRAIN]: empty,
  [RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED]: pollAppArg,
  // options (PollOptions) is validated in-crate with deny_unknown_fields, so it stays opaque here.
  [RUST_STEAMPOLL_INSTALL_START]: z.tuple([
    z
      .object({
        appId: z.string(),
        title: z.string(),
        roots: pollRoots,
        options: z
          .unknown()
          .meta({ title: 'options', 'x-rust-value': true })
          .optional()
      })
      .strict()
  ]),
  [RUST_STEAMPOLL_INSTALL_STOP]: pollAppArg,
  [RUST_STEAMPOLL_MAC_ARCH_VERDICT]: z.tuple([
    z.object({ installPath: z.string() }).strict()
  ]),
  [RUST_STEAMPOLL_NEXT_NOTICE_SEQ]: empty,
  [RUST_STEAMPOLL_READ_RUNNING_APP_ID]: z.tuple([
    z.object({ strict: z.boolean().optional() }).strict().optional()
  ]),
  [RUST_STEAMPOLL_RUNNING_HOLD]: z.tuple([
    z.object({ appId: z.number().int().min(0).max(4294967295) }).strict()
  ]),
  [RUST_STEAMPOLL_RUNNING_LAST_APP_ID]: empty,
  [RUST_STEAMPOLL_RUNNING_RELEASE]: z.tuple([
    z
      .object({ claimId: z.number().int().min(0), terminalSent: z.boolean() })
      .strict()
  ]),
  [RUST_STEAMPOLL_RUNNING_START]: empty,
  [RUST_STEAMPOLL_RUNNING_STOP]: empty,
  [RUST_STEAMPOLL_STATUS]: empty,
  [RUST_STEAMPOLL_UNINSTALL_START]: z.tuple([
    z
      .object({
        appId: z.string(),
        title: z.string(),
        roots: pollRoots,
        source: pollSource,
        intervalMs: z.number().int().min(0).optional(),
        bridgeAuthoritative: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_STEAMPOLL_UNINSTALL_STOP]: pollAppArg,
  // ---- Steam library owner (Phase 89). Every appId is one to ten digits; strings and lists are bounded.
  [RUST_STEAMLIB_APPLY_ENRICHMENT]: z.tuple([
    z.object({ appId: steamlibAppId, game: steamlibGame }).strict()
  ]),
  [RUST_STEAMLIB_BRIDGE_FAILED]: z.tuple([
    z.object({ appId: steamlibAppId, op: z.enum(['mark', 'clear']) }).strict()
  ]),
  // 90.2-07 (ruling 5): the bridge TS writes the union of its two launch tables to the owner.
  [RUST_STEAMLIB_BRIDGE_RUNNING]: z.tuple([
    z.object({ appId: steamlibAppId, op: z.enum(['set', 'clear']) }).strict()
  ]),
  [RUST_STEAMLIB_INSTALL_CLEAR]: steamlibAppArg,
  [RUST_STEAMLIB_INSTALL_SET]: z.tuple([
    z
      .object({
        appId: steamlibAppId,
        installPath: steamlibText(65536),
        sizeOnDisk: steamlibText(256),
        buildid: steamlibText(256).optional(),
        source: pollSource
      })
      .strict()
  ]),
  [RUST_STEAMLIB_MAC_ARCH]: z.tuple([
    z
      .object({
        appId: steamlibAppId,
        op: z.enum(['check', 'verdict', 'seedKnownFix']),
        source: pollSource.optional(),
        verdict: z.enum(['32', '64']).optional(),
        saysMac32: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_STEAMLIB_RECONCILE]: z.tuple([
    z
      .object({
        roots: pollRoots,
        mode: z.enum(['boot', 'focus', 'afterRefresh', 'restoreLocal']),
        appIds: steamlibAppIds.optional(),
        inFlight: steamlibAppIds,
        bridgeAllowlist: steamlibAppIds.optional()
      })
      .strict()
  ]),
  [RUST_STEAMLIB_SESSION_NATIVE]: z.tuple([
    z
      .object({
        appId: steamlibAppId,
        // A run token is positive: 0 is ignored by the owner, so the wire refuses it.
        token: z.number().int().min(1),
        op: z.enum(['begin', 'end', 'aborted'])
      })
      .strict()
  ]),
  [RUST_STEAMLIB_SNAPSHOT]: z.tuple([z.object({}).strict().optional()]),
  [RUST_STEAMLIB_UNINSTALL_OBSERVE]: z.tuple([
    z
      .object({
        appId: steamlibAppId,
        source: pollSource,
        roots: pollRoots,
        bridgeAuthoritative: z.boolean().optional()
      })
      .strict()
  ]),
  // ---- Steam services (Phase 90). No channel takes or returns a refresh token (T-90-42).
  [RUST_STEAMSVC_PROBE_CREDENTIAL]: empty,
  [RUST_STEAMSVC_SESSION_ACQUIRE]: z.tuple([
    z
      .object({
        reason: steamsvcReason,
        appName: steamsvcText(256).optional()
      })
      .strict()
  ]),
  [RUST_STEAMSVC_SESSION_ACQUIRE_OPEN]: z.tuple([
    z.object({ reason: steamsvcReason }).strict()
  ]),
  // `boot-probe` is not in the enum on purpose: only the probe op notes it (T-49-16, T-90-41).
  [RUST_STEAMSVC_NOTE_AUTH_TRIGGER]: z.tuple([
    z
      .object({
        trigger: z.enum([
          'startup',
          'user-refresh',
          'game-page',
          'user-install',
          'user-play',
          'login'
        ])
      })
      .strict()
  ]),
  [RUST_STEAMSVC_NOTE_REFRESH_TRIGGER]: z.tuple([
    z
      .object({
        runner: steamsvcText(64).nullable(),
        origin: steamsvcText(64).nullable()
      })
      .strict()
  ]),
  // The roots are the shim's (P-04); the crate's `RefreshCall` (deny_unknown_fields) re-validates the shape.
  [RUST_STEAMSVC_REFRESH]: z.tuple([
    z
      .object({
        roots: z
          .object({
            steamRoot: steamlibText(65536),
            bottleSteamappsRoot: steamlibText(65536).nullish(),
            bridgeBottles: z
              .array(
                z
                  .object({
                    name: steamsvcText(256),
                    steamappsDir: steamlibText(65536)
                  })
                  .strict()
              )
              .refine((v) => v.length <= 256, 'at most 256 bridge bottles')
              .optional(),
            bridgeRootByApp: opaque('bridgeRootByApp').optional()
          })
          .strict(),
        inFlight: steamlibAppIds.optional()
      })
      .strict()
  ]),
  // ---- Steam install ops (Phase 90.1, 90.1-19). One strict object each; the crate re-decodes strictly.
  [RUST_STEAMINSTALL_HANDOFF]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        experimentalInstallApp: z.boolean().optional(),
        path: steaminstallOptPath
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_CANCEL]: steaminstallAppArg,
  [RUST_STEAMINSTALL_RESUME]: steaminstallAppArg,
  [RUST_STEAMINSTALL_DELETE_CANCELLED]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        knownInstalls: steaminstallKnownInstalls,
        protectedRoots: steaminstallPaths
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        params: steaminstallOpaque('params').optional()
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_DETECT_UPDATES]: z.tuple([
    z
      .object({
        appIds: steaminstallIds.optional(),
        force: z.boolean().optional(),
        timeoutMs: z.number().int().min(0).optional()
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_UPDATE_NATIVE]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        experimentalInstallApp: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        inFlight: z.boolean(),
        queuedUpdate: z.boolean(),
        queueRunning: z.boolean()
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        targetBuild: steaminstallId,
        answer: z.enum(['play-anyway', 'update-now', 'dont-ask-again'])
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_UNINSTALL_NATIVE]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        mode: z.enum(['gamelib', 'direct', 'delegate']),
        roots: z
          .object({
            steamRoot: steaminstallPath,
            bottleSteamappsRoot: steaminstallOptPath,
            bridgeSteamappsRoot: steaminstallOptPath
          })
          .strict(),
        bridgeAuthoritative: z.boolean().optional(),
        knownInstalls: steaminstallKnownInstalls,
        protectedRoots: steaminstallPaths
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_VALIDATE]: steaminstallAppArg,
  [RUST_STEAMINSTALL_HELPER_REQUEST]: z.tuple([
    z
      .object({
        kind: z.enum(['install', 'move']),
        appId: steaminstallAppId,
        libraryPath: steaminstallOptPath,
        wait: z.boolean().optional(),
        addLibrary: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_LIBRARY_TARGETS]: empty,
  [RUST_STEAMINSTALL_READ_ACF_INSTALLDIR]: steaminstallAcfArg,
  [RUST_STEAMINSTALL_SELECT_FILES]: z.tuple([
    z
      .object({
        appId: steaminstallAppId,
        opts: steaminstallDepotOpts,
        selectPaths: z
          .array(steamsvcText(STEAMINSTALL_PATH_MAX))
          .refine((v) => v.length <= STEAMINSTALL_LIST_MAX, 'too many paths')
          .meta({ 'x-secret': true })
      })
      .strict()
  ]),
  [RUST_STEAMINSTALL_PRESCREEN]: z.tuple([
    z.object({ appId: steaminstallAppId, opts: steaminstallDepotOpts }).strict()
  ]),
  // ---- Steam launch, adoption and route ops (Phase 90.2, 90.2-20). One strict object each; the crate re-decodes strictly.
  [RUST_STEAMLAUNCH_PLAY]: z.tuple([
    z
      .object({
        appId: steamlaunchAppId,
        flightId: steamlaunchFlightId.optional()
      })
      .strict()
  ]),
  [RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE]: steamlaunchAppArg,
  [RUST_STEAMLAUNCH_STOP]: z.tuple([
    z
      .object({
        appId: steamlaunchAppId,
        phase: z.enum(['before-bridge', 'after-bridge'])
      })
      .strict()
  ]),
  // The renderer's `InstallArgs`, whole (the crate reads `path` and `steamForceWindowsViaBottle`): opaque and `x-secret`.
  [RUST_STEAMLAUNCH_INSTALL]: z.tuple([
    z
      .object({ appId: steamlaunchAppId, args: steaminstallOpaque('args') })
      .strict()
  ]),
  // The removal facts the router gathered (`RemovalFacts`: roots, known installs, protected roots), every one a path or
  // holding one: opaque and `x-secret`; the crate decodes them strictly.
  [RUST_STEAMLAUNCH_UNINSTALL]: z.tuple([
    z
      .object({ appId: steamlaunchAppId, facts: steaminstallOpaque('facts') })
      .strict()
  ]),
  [RUST_STEAMLAUNCH_UPDATE]: z.tuple([
    z
      .object({
        appId: steamlaunchAppId,
        unattended: z.boolean(),
        optInDlc: steaminstallIds.optional()
      })
      .strict()
  ]),
  // `windowsBuildChosen` is the bridge-route read's alone; the crate refuses it on any other read.
  [RUST_STEAMLAUNCH_ROUTE]: z.tuple([
    z
      .object({
        appId: steamlaunchAppId,
        op: z.enum([
          'launch',
          'install',
          'uninstall',
          'update',
          'repair',
          'move',
          'bridge-route',
          'bottle-eligible',
          'is-native'
        ]),
        windowsBuildChosen: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT]: steamlaunchAppArg,
  [RUST_STEAMLAUNCH_ENRICH]: steamlaunchAppArg,
  // Phase 96.1 (96.1-07): the provision of one app's own per-game bridge bottle (caller: the install driver, until 96.4
  // deletes it). `bottleName` is bounded text: the crate refuses anything but exactly `GameLibSteamBridge-<digits>` with its
  // own error answer before a path is built, and no path or directory is an argument. `fallbackEngine` and `fallbackPinId`
  // come together or not at all (the crate's rule), and `fallbackEngine` and `fallbackSettings` are opaque objects to the
  // generated decode (`x-rust-value`; the settings `x-secret`), like the redist's `bottleSettings`: the engine op decodes the
  // engine strictly and refuses an untrusted one. `fallbackSettings` belongs to the built-in arm alone: it rides with
  // `fallbackEngine` or not at all, and serializes to at most `BOTTLE_FALLBACK_SETTINGS_MAX` characters (96.1 IN-04).
  // `cancelId` follows the engine's rule (1 to 64 of `[A-Za-z0-9_-]`), `createTimeoutMs` is at most 300000. `.strict()`: an
  // unknown member is refused.
  [RUST_STEAMBRIDGE_BOTTLE_PROVISION]: z.tuple([
    z
      .object({
        bottleName: steamsvcText(256),
        wineVersionType: steamsvcText(64).optional(),
        fallbackEngine: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'fallbackEngine must be an object'
          )
          .meta({ title: 'fallbackEngine', 'x-rust-value': true })
          .optional(),
        fallbackPinId: steamsvcText(128).optional(),
        fallbackSettings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'fallbackSettings must be an object'
          )
          .refine(
            fallbackSettingsFit,
            `fallbackSettings must serialize to at most ${BOTTLE_FALLBACK_SETTINGS_MAX} characters`
          )
          .meta({
            title: 'fallbackSettings',
            'x-rust-value': true,
            'x-secret': true
          })
          .optional(),
        createTimeoutMs: z.number().int().min(0).max(300000).optional(),
        hintWineBins: z.array(steamsvcText(4096)).max(16),
        cancelId: bottleCancelId.optional(),
        aborted: z.boolean().optional()
      })
      .strict()
      .refine(
        (v) =>
          (v.fallbackEngine === undefined) === (v.fallbackPinId === undefined),
        'fallbackEngine and fallbackPinId come together or not at all'
      )
      .refine(
        (v) =>
          (v.fallbackEngine === undefined) ===
          (v.fallbackSettings === undefined),
        'fallbackSettings goes with fallbackEngine (the built-in arm) or not at all'
      )
  ]),
  [RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL]: z.tuple([
    z.object({ cancelId: bottleCancelId }).strict()
  ]),
  [RUST_STEAMBRIDGE_BOTTLE_DISCARD]: z.tuple([
    z.object({ bottleName: steamsvcText(256) }).strict()
  ]),
  // Phase 96.1 (96.1-06): the exit settle of one app's own per-game bridge bottle (callers: 96.2). `schedule` requires
  // `bottleName` (the crate accepts exactly the bottle the numeric `appId` names and answers `{ scheduled: false }` for any
  // other) and takes an optional `delayMs` (at most 600000); `cancel` takes neither. The crate refuses a member the
  // action does not take (`bad-args`). `.strict()`: an unknown member is refused.
  [RUST_STEAMBRIDGE_BOTTLE_SETTLE]: z.tuple([
    z
      .object({
        action: z.enum(['schedule', 'cancel']),
        appId: steamsvcText(64),
        bottleName: steamsvcText(256).optional(),
        delayMs: z.number().int().min(0).max(600000).optional()
      })
      .strict()
  ]),
  // Phase 96.1 (96.1-06): the stop family of one app's own per-game bridge bottle (callers: 96.2 for `stop` and `kill`, 97 for
  // `end` and `end-with`). The bottle is never an argument: the crate derives it from the numeric `appId` and only checks a
  // `bottleName` against it. `timeoutMs` is required for every mode but `stop`, `bottleName` is for `end` and `end-with`,
  // `engineHint` for `end`, `runnerBinDir` for `end-with`; the crate refuses a member the mode does not take (`bad-args`).
  // `facts` is the inputs the TS read from its own stores (D-06): the bounds are the crate's (`protectedNames` at most 8,
  // `hintWineBins` at most 16, every string in UTF-16 code units). `.strict()`: an unknown member is refused.
  [RUST_STEAMBRIDGE_BOTTLE_STOP]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        mode: z.enum(['stop', 'kill', 'end', 'end-with']),
        bottleName: steamsvcText(256).optional(),
        timeoutMs: z.number().int().min(0).max(300000).optional(),
        engineHint: steamsvcText(4096).optional().meta({ 'x-secret': true }),
        runnerBinDir: steamsvcText(4096).optional().meta({ 'x-secret': true }),
        facts: steambridgeBottleFacts
      })
      .strict()
  ]),
  // Phase 96 (96-13): the quit dialog's bridged-session question. No arguments; answers `{ hosting }`.
  [RUST_STEAMBRIDGE_HELPER_HOSTING]: z.tuple([]),
  // Phase 96.2 (96.2-11): a bridged Play, from the inputs the TypeScript head prepared (D-06; the crate's `LaunchInput`, whose
  // strict decode and `within_bounds` run again). Every list is capped with the crate's constants (`SHIM_PATHS_MAX` 8,
  // `FIX_LINES_MAX` 64, `INTERFACE_VERSIONS_MAX` 64, `COMMAND_PARTS_MAX` 256, `OVERLAY_LINES_MAX` 64) and every string is bounded
  // in UTF-16 code units (`TITLE_MAX` 512, `FIX_LINE_MAX` 1024, `INTERFACE_TEXT_MAX` 256, `COMMAND_PART_MAX` 4096, `PATH_MAX`
  // 4096). `appId` is bounded text and the crate checks the digits (one to ten). `helper`, `installRoot` and `wineLog` are
  // `null` for a launch without them. `settings` (the final launch settings, whose environment the crate caps at 256 entries of
  // at most 4096) and `redistSettings` (at most 65536 bytes of JSON, the crate's bound) are opaque objects to the generated
  // decode (`x-rust-value`, `x-secret`: they carry paths); the wine command reads the fields it needs. `facts` is the bottle
  // facts of the stop family. `.strict()`: an unknown member is refused. Answers `{ started, generation?, helper? }` once the
  // wine child is spawned.
  [RUST_STEAMBRIDGE_LAUNCH]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        offline: z.boolean(),
        title: steamsvcText(512),
        exePath: steamsvcText(4096).meta({ 'x-secret': true }),
        installRoot: steamsvcText(4096).nullable().meta({ 'x-secret': true }),
        helper: z
          .object({
            shimPaths: z
              .array(steamsvcText(4096))
              .max(8)
              .meta({ 'x-secret': true }),
            fixLines: z.array(steamsvcText(1024)).max(64),
            interfaceVersions: z
              .array(
                z
                  .object({
                    family: steamsvcText(256),
                    version: steamsvcText(256)
                  })
                  .strict()
              )
              .max(64)
          })
          .strict()
          .nullable(),
        settings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'settings must be an object'
          )
          .meta({
            title: 'settings',
            'x-rust-value': true,
            'x-secret': true
          }),
        redistSettings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'redistSettings must be an object'
          )
          .refine(
            launchRedistSettingsFit,
            `redistSettings must serialize to at most ${STEAMBRIDGE_LAUNCH_REDIST_SETTINGS_MAX} characters`
          )
          .meta({
            title: 'redistSettings',
            'x-rust-value': true,
            'x-secret': true
          }),
        commandParts: z
          .array(steamsvcText(4096))
          .max(256)
          .meta({ 'x-secret': true }),
        startFolder: steamsvcText(4096).meta({ 'x-secret': true }),
        facts: steambridgeBottleFacts,
        arms: z
          .object({
            withoutSteam: z.boolean(),
            drm: z.boolean(),
            overlay: z.boolean()
          })
          .strict(),
        wineLog: z
          .object({ path: steamsvcText(4096).meta({ 'x-secret': true }) })
          .strict()
          .nullable(),
        overlayShimLines: z
          .array(steamsvcText(1024))
          .max(64)
          .meta({ 'x-secret': true })
      })
      .strict()
  ]),
  // Phase 97.1 (97.1-11, D-15): the install-time warm-up of the DRM mode's downloads. `appId` is bounded text (the crate answers
  // a non-numeric one `component-missing`, as the TypeScript did); `drmWrapper` is `'steamstub'` or `'none'` (absent is an exe
  // that did not read, which stays on `tcp`); `cegMarkers` is the launch exe's CEG markers, at most 64 of at most 256 units.
  // The app folder is never an argument: it is the shell's own. `.strict()`: an unknown member is refused. Answers
  // `{ status: 'ok' | 'not-applicable' | 'error', step?, cause? }`.
  [RUST_STEAMBRIDGE_DRM_PREFETCH]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        drmWrapper: z.enum(['steamstub', 'none']).optional(),
        cegMarkers: z.array(steamsvcText(256)).max(64)
      })
      .strict()
  ]),
  // Phase 96 (96-15): one fresh other-session guard reading, the DRM-mode launch's check. Answers
  // `{ kind: 'playing' | 'clear' | 'unknown', ... }`.
  [RUST_STEAMBRIDGE_OTHER_SESSION]: z.tuple([
    z.object({ appId: steamsvcText(64) }).strict()
  ]),
  // Phase 96 (96-15): "Play here", the kick of the other device's Steam session. `appId` is renderer input: one to ten
  // digits (`steamlibAppId`; the generator supports no pattern, so zod refuses a bad one at the sidecar boundary and the
  // crate answers `{ ok: false, reason: 'bad-app-id' }` for it before any run).
  [RUST_STEAMBRIDGE_PLAY_HERE]: z.tuple([
    z.object({ appId: steamlibAppId }).strict()
  ]),
  // Phase 95.2 (95.2-06): the whole bridge install of one game, and its owed finish. `appId` is bounded text (the crate
  // answers a non-numeric one `bad-args`); `installArgs` is the same opaque record `steaminstall_install` takes, passed
  // through to the depot port unchanged. Exactly one of `bottleSettings` and `redistSkipped` is sent (the crate's rule:
  // a union would be the only one in this file, so the object is flat): `bottleSettings` is opaque to the generated
  // decode (`x-rust-value`, `x-secret`) and the crate checks its `wineCrossoverBottle` is exactly the bottle
  // `bridge_bottle_name_for(appId)` names, so the shared bottle can never be addressed and the bottle is never an
  // argument. `wineserverBinDir` is a path the crate checks absolute and NUL-free, and only valid with settings.
  // `removal` is the bridge removal's facts (`knownInstalls`, `selfKey`, `protectedRoots`, `protectedNames`), opaque to
  // the generated decode and strict in the crate. `.strict()`: an unknown member is refused.
  [RUST_STEAMBRIDGE_INSTALL]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        installArgs: steaminstallInstallArgs,
        bottleSettings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'bottleSettings must be an object'
          )
          .meta({
            title: 'bottleSettings',
            'x-rust-value': true,
            'x-secret': true
          })
          .optional(),
        wineserverBinDir: steamsvcText(4096)
          .optional()
          .meta({ 'x-secret': true }),
        redistSkipped: steamsvcText(512).optional(),
        removal: steaminstallOpaque('removal')
      })
      .strict()
  ]),
  [RUST_STEAMBRIDGE_INSTALL_FINISH]: z.tuple([
    z.object({ appId: steamsvcText(64) }).strict()
  ]),
  // Phase 95 (95-01): the bridge install ops. `appId` is the u32-in-digits string the steamlaunch ops take; the crate
  // re-decodes it strictly (`gamelib_steambridge::ops`) and answers `{ exe: null }` for anything it will not resolve.
  // `offline` is the caller's no-network-at-launch flag, always sent.
  // Phase 95 (95-10): shim placement. `appId` is a plain bounded string, not the u32 refine of the steamlaunch ops: a
  // non-numeric id is a typed `error` result of the placement (T-24-06), not a refused call. The exe path, the bottle
  // name, the install root and the persisted maps are re-validated by the crate (`gamelib_steambridge::place`); the built
  // shim paths are never an argument (T-95-28), so `.strict()` refuses one. The two maps are opaque to the generated
  // decode and strict in the crate.
  [RUST_STEAMBRIDGE_PLACE_SHIM]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        gameExePath: steamsvcText(4096).meta({ 'x-secret': true }),
        bottleName: steamsvcText(256).optional(),
        persistedInterfaceVersions: z
          .record(z.string().max(1024), z.string().max(1024))
          .refine((m) => Object.keys(m).length <= 256, 'at most 256 entries')
          .meta({ title: 'persistedInterfaceVersions', 'x-rust-value': true })
          .optional(),
        persistedOriginalFingerprints: z
          .record(
            z.string().max(1024),
            z
              .object({
                size: z.number().int().min(0),
                sha1: z.string().max(64)
              })
              .strict()
          )
          .refine((m) => Object.keys(m).length <= 256, 'at most 256 entries')
          .meta({
            title: 'persistedOriginalFingerprints',
            'x-rust-value': true
          })
          .optional(),
        gameInstallRoot: steamsvcText(4096)
          .optional()
          .meta({ 'x-secret': true })
      })
      .strict()
  ]),
  // Phase 96.3 (96.3-12): the remove-all-copies sweep. `appName` is bounded text, not a digit pattern: a non-numeric one
  // answers `{ removed: 0, refused: 0, error: 'invalid appId' }` from the crate and calls nothing. The bottle is never an
  // argument (the engine derives `GameLibSteamBridge-<appId>`), so `.strict()` refuses one. `removal` is the bridge
  // uninstall's own opaque guard facts (strict in the crate); `observe` holds the poll roots every copy's ops use (a
  // `bottle` or `bridge` root of `null` refuses that copy) and `bridgeAuthoritative` for the closing observe. Both can hold
  // paths, so both are `x-secret`.
  [RUST_STEAMBRIDGE_REMOVE_ALL_COPIES]: z.tuple([
    z
      .object({
        appName: steamsvcText(64),
        removal: steaminstallOpaque('removal'),
        observe: z
          .object({ roots: pollRoots, bridgeAuthoritative: z.boolean() })
          .strict()
          .meta({ 'x-secret': true })
      })
      .strict()
  ]),
  [RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE]: z.tuple([
    z.object({ appId: steamlaunchAppId, offline: z.boolean() }).strict()
  ]),
  // Phase 96.2 (96.2-11): the phase of one app's live bridged launch session, what the TS sync readers of the monitor phase
  // await once the bridge monitor is Rust's (Pitfall 8). `appId` is bounded text; the crate re-decodes it strictly and refuses
  // anything but one to ten digits (`bad-args`). Answers `{ phase: 'starting' | 'running' | null }`. `.strict()`: an unknown
  // member is refused.
  [RUST_STEAMBRIDGE_SESSION_PHASE]: z.tuple([
    z.object({ appId: steamsvcText(64) }).strict()
  ]),
  // Phase 96.2 (96.2-11): the user's Stop of one app's bridged session. `appId` is bounded text; the crate re-decodes it
  // strictly and refuses anything but one to ten digits (`bad-args`). Answers `{ stopped }`, `false` when nothing of the
  // bridge's was running. `.strict()`: an unknown member is refused.
  [RUST_STEAMBRIDGE_SESSION_STOP]: z.tuple([
    z.object({ appId: steamsvcText(64) }).strict()
  ]),
  // Phase 97.3 (97.3-05): the renderer's echo of a `head:` ack id the Rust head's in-app dialog was shown under. `ackId` is
  // bounded text; the head settles only an id it issued, once, so a forged, repeated or unknown id answers `confirmed: false`.
  // `.strict()`: an unknown member is refused.
  [RUST_STEAMBRIDGE_DIALOG_DISPLAYED]: z.tuple([
    z.object({ ackId: steamsvcText(64) }).strict()
  ]),
  // Phase 95.3 (95.3-07): the bridge uninstall. `appId` is bounded text, not a digit pattern: a non-numeric id reaches the
  // engine's name guard and answers `error`, as the TS did. The bottle is never an argument (the engine derives
  // `GameLibSteamBridge-<appId>`), so `.strict()` refuses one. `removal` is the install's own opaque guard facts (strict in
  // the crate); `observe` is the owner's observation facts, the roots the TS gathered (the `steamlib_uninstall_observe`
  // roots schema) and whether the bridge is authoritative. Both can hold paths, so both are `x-secret`.
  [RUST_STEAMBRIDGE_UNINSTALL]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        removal: steaminstallOpaque('removal'),
        observe: z
          .object({ roots: pollRoots, bridgeAuthoritative: z.boolean() })
          .strict()
          .meta({ 'x-secret': true })
      })
      .strict()
  ]),
  // Phase 95.3 (95.3-10): the bridge update and verify. One flat strict object each, mirroring the crate's `UpdateArgs` and
  // `VerifyArgs` (`maintenance/update.rs`, `maintenance/verify.rs`), whose strict decode and `within_bounds` run again. The
  // bottle is never an argument (the op derives `GameLibSteamBridge-<appId>` and checks `bottleSettings.wineCrossoverBottle`
  // against it). `running` and `busy` are what the TS driver read from the monitors. Exactly one of `bottleSettings` and
  // `redistSkipped` is sent (the crate's rule); `bottleSettings` is opaque and `wineserverBinDir` a path (only valid with
  // settings), so both are `x-secret`. `optInDlc` is the complete opt-in DLC set, the `steamlaunch_update` route's bound: u32
  // digit strings, each once, at most 1024 (T-90.2-62).
  [RUST_STEAMBRIDGE_UPDATE]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        running: z.boolean(),
        unattended: z.boolean(),
        optInDlc: steambridgeOptInDlc.nullable(),
        bottleSettings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'bottleSettings must be an object'
          )
          .meta({
            title: 'bottleSettings',
            'x-rust-value': true,
            'x-secret': true
          })
          .optional(),
        wineserverBinDir: steamsvcText(4096)
          .optional()
          .meta({ 'x-secret': true }),
        redistSkipped: steamsvcText(512).optional()
      })
      .strict()
  ]),
  [RUST_STEAMBRIDGE_VERIFY]: z.tuple([
    z
      .object({
        appId: steamsvcText(64),
        running: z.boolean(),
        busy: z.boolean(),
        bottleSettings: z
          .unknown()
          .refine(
            (value) =>
              typeof value === 'object' &&
              value !== null &&
              !Array.isArray(value),
            'bottleSettings must be an object'
          )
          .meta({
            title: 'bottleSettings',
            'x-rust-value': true,
            'x-secret': true
          })
          .optional(),
        wineserverBinDir: steamsvcText(4096)
          .optional()
          .meta({ 'x-secret': true }),
        redistSkipped: steamsvcText(512).optional()
      })
      .strict()
  ]),
  // ---- Rust CM client (Phase 79). Mirrors the gamelib-steamcm arg structs field for field.
  [RUST_STEAMCM_ANON_PRODUCT_INFO]: z.tuple([
    z
      .object({
        apps: z.array(z.number()),
        packages: z.array(z.number()),
        inclTokens: z.boolean()
      })
      .strict()
  ]),
  [RUST_STEAMCM_CONTENT_SERVERS]: z.tuple([
    z.object({ leaseId: z.number(), appId: z.number().nullish() }).strict()
  ]),
  [RUST_STEAMCM_DEPOT_KEY]: z.tuple([
    z
      .object({ leaseId: z.number(), appId: z.number(), depotId: z.number() })
      .strict()
  ]),
  [RUST_STEAMCM_MANIFEST_REQUEST_CODE]: z.tuple([
    z
      .object({
        leaseId: z.number(),
        appId: z.number(),
        depotId: z.number(),
        manifestId: z.string(),
        branch: z.string()
      })
      .strict()
  ]),
  [RUST_STEAMCM_PRODUCT_INFO]: z.tuple([
    z
      .object({
        leaseId: z.number(),
        apps: z.array(z.number()),
        packages: z.array(z.number()),
        inclTokens: z.boolean()
      })
      .strict()
  ]),
  [RUST_STEAMCM_SESSION_RELEASE]: z.tuple([
    z.object({ leaseId: z.number() }).strict()
  ]),
  [RUST_STEAMCM_STORE_APPDETAILS]: z.tuple([
    z.object({ appId: z.string() }).strict()
  ]),
  [RUST_STEAMCM_STORE_ENRICH]: z.tuple([
    z
      .object({
        appId: z.string(),
        cached: opaque('cached'),
        current: opaque('current'),
        knownFixMac32: z.boolean()
      })
      .strict()
  ]),
  // ---- Phase 86 (SVC-01): recent games, served by the `gamelib-info` crate. The generator takes no
  // length keywords, so the crate itself bounds appName (1 to 1024 UTF-16 units) in `recent::add`
  // and `recent::remove`; that holds for the CLI and the native `removeRecent` as well.
  [RUST_INFO_RECENT_ADD]: z.tuple([
    z
      .object({
        appName: z.string(),
        title: z.string(),
        runner: z.string()
      })
      .strict()
  ]),
  [RUST_INFO_RECENT_REMOVE]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  // Phase 86 (SVC-01): per-game overrides. The crate re-validates every arg (deny_unknown_fields,
  // appName 1 to 1024 UTF-16 units). `gameInfo` is an opaque value: the crate only reads its
  // `app_name` and hands the object back with `overrides` added.
  [RUST_INFO_OVERRIDES_GET]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  [RUST_INFO_OVERRIDES_GET_ALL]: empty,
  [RUST_INFO_OVERRIDES_SET]: z.tuple([
    z
      .object({
        appName: z.string(),
        overrideData: z
          .object({
            title: z.string().optional(),
            art_cover: z.string().optional(),
            art_square: z.string().optional()
          })
          .strict()
      })
      .strict()
  ]),
  [RUST_INFO_OVERRIDES_ATTACH]: z.tuple([
    z
      .object({
        gameInfo: z.unknown().meta({ title: 'gameInfo', 'x-rust-value': true })
      })
      .strict()
  ]),
  // Phase 86 (SVC-01): anti-cheat. The crate re-validates every arg (deny_unknown_fields; the
  // namespace is at most 1024 UTF-16 units). `appNamespace` is optional: TS's `gameAnticheatInfo`
  // took `string | undefined`.
  [RUST_INFO_ANTICHEAT_INFO]: z.tuple([
    z.object({ appNamespace: z.string().optional() }).strict()
  ]),
  [RUST_INFO_ANTICHEAT_STATUS]: z.tuple([
    z.object({ latestFileHash: z.string().optional() }).strict()
  ]),
  [RUST_INFO_ANTICHEAT_DOWNLOAD]: z.tuple([z.object({}).strict()]),
  // Phase 86 (SVC-01): GOG discounts. The crate re-validates every arg (deny_unknown_fields; each
  // locale part is at most 32 UTF-16 units). `token` is the GOG access token or null; it is never
  // logged.
  [RUST_INFO_GOG_DISCOUNTS]: z.tuple([
    z
      .object({
        locale: z
          .object({
            countryCode: z.string(),
            locale: z.string(),
            currencyCode: z.string()
          })
          .strict(),
        hideOwned: z.boolean(),
        wishlistOnly: z.boolean(),
        token: z.string().nullable()
      })
      .strict()
  ]),
  // Phase 86 (SVC-01): the CrossOver rating map. The crate re-validates every arg (deny_unknown_fields,
  // at most 20000 games, a runner that is not one of the five rejects the call).
  [RUST_INFO_CROSSOVER_RATING_MAP]: z.tuple([
    z
      .object({
        games: z
          .array(
            z
              .object({
                appName: z.string(),
                title: z.string(),
                runner: z.string()
              })
              .strict()
          )
          .max(20000)
      })
      .strict()
  ]),
  // Phase 86 (SVC-01, 86-20, D-04): the umu id lookup. `runner` is one of the five runner names; the
  // crate re-validates (deny_unknown_fields, the runner table).
  [RUST_INFO_UMU_GET]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam'])
      })
      .strict()
  ]),
  // Phase 86 (SVC-01, 86-22, D-23): the wiki game info lookup. The crate re-validates (deny_unknown_fields,
  // the runner table; the title is at most 1024 and the app name 1 to 256 UTF-16 units). `forceRefresh`
  // is optional (TS's `forceRefresh = false`).
  [RUST_INFO_WIKI_GET]: z.tuple([
    z
      .object({
        title: z.string(),
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        forceRefresh: z.boolean().optional()
      })
      .strict()
  ]),
  [RUST_INFO_WIKI_CACHE_CLEAR]: z.tuple([z.object({}).strict()]),
  // Phase 94 (SVC-05, 94-11): the shortcut exists check. The crate re-validates (deny_unknown_fields, the runner
  // table, a non-empty app name). `title` is absent or `null` for a game the library holds no title for, which
  // resolves false without a lookup.
  [RUST_SHORTCUTS_EXIST]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        title: z.string().optional()
      })
      .strict()
  ]),
  // Phase 94 (SVC-05, 94-22): the shortcut write ops. `game` and `settings` are the inputs a TS resolver gathers
  // (`humbleshortcuts/shortcuts.ts`); the crate re-validates them (deny_unknown_fields, the runner table, a
  // non-empty app name and, but for the is-added check, a non-empty title). Optional strings are absent when the
  // library has no value. `notify` is required: it says who shows the result, never a default.
  [RUST_SHORTCUTS_ADD]: z.tuple([
    z
      .object({
        game: shortcutGame,
        settings: shortcutSettings,
        fromMenu: z.boolean().optional(),
        notify: z.boolean()
      })
      .strict()
  ]),
  [RUST_SHORTCUTS_REMOVE]: z.tuple([
    z.object({ game: shortcutGame, notify: z.boolean() }).strict()
  ]),
  [RUST_SHORTCUTS_STEAM_ADD]: z.tuple([shortcutSteamArgs]),
  [RUST_SHORTCUTS_STEAM_REMOVE]: z.tuple([shortcutSteamArgs]),
  [RUST_SHORTCUTS_STEAM_IS_ADDED]: z.tuple([shortcutSteamArgs]),
  // Quick 261128-7wv: the raw Windows shell-folder read. The enum is the whole readable set, so the sidecar
  // cannot ask for any other registry value.
  [RUST_WINDOWS_SHELL_FOLDER_READ]: z.tuple([
    z.object({ name: z.enum(['Desktop', 'Personal']) }).strict()
  ]),
  // Phase 87 (SVC-02, 87-20): the wine-manager op. The releases-info check takes the ReleasesInfo object, of
  // which the crate reads the five feed stamps (an unknown key is ignored there, as in the TS).
  [RUST_WINE_RELEASES_INFO_READY]: z.tuple([
    z.unknown().meta({ title: 'releasesInfo', 'x-rust-value': true })
  ]),
  // Phase 87 (SVC-02, 87-24): the wine core ops. `wine_valid` takes one WineInstallation (or null);
  // `wine_run_command` one WineCommandArgs object, both opaque here and decoded by the shell and the crate
  // (the shell adds its own process environment and Darwin release as the host facts).
  [RUST_WINE_VALID]: z.tuple([wineInstallation]),
  [RUST_WINE_RUN_COMMAND]: z.tuple([
    z.unknown().meta({ title: 'command', 'x-rust-value': true })
  ]),
  // Phase 87 (SVC-02, 87-26): wine discovery. `wine_discover_alternatives` takes one boolean (`scanCustom`);
  // the shell builds the rest of the crate's DiscoveryHost itself (T-87-71), so no path travels from the
  // sidecar. `wine_discover_crossover` takes nothing.
  [RUST_WINE_DISCOVER_ALTERNATIVES]: z.tuple([
    z.boolean().meta({ title: 'scanCustom' })
  ]),
  [RUST_WINE_DISCOVER_CROSSOVER]: empty,
  // Phase 87 (SVC-02, 87-34): one DXVK-family install or remove. One object `{ settings, tool, action,
  // source? }`, opaque here and decoded strictly by the crate; the host facts (environment, Darwin release,
  // public directory, online) are the shell's, never the sidecar's.
  [RUST_WINE_DXVK_INSTALL_REMOVE]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true })
  ]),
  // Phase 87 (SVC-02, 87-35): the Winetricks family. Each takes the game's target `{ runner, appName,
  // settings | unavailable }` as one object, opaque here and decoded strictly by the crate (`TargetArg`,
  // deny_unknown_fields); the wine host facts are the shell's, never the sidecar's. `apply` also takes the
  // renderer's verbs payload as it sent it (the crate's apply guard judges it); `install` takes a string list.
  [RUST_WINE_WINETRICKS_APPLY]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true }),
    z.unknown().meta({ title: 'verbs', 'x-rust-value': true })
  ]),
  [RUST_WINE_WINETRICKS_AVAILABLE]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true })
  ]),
  [RUST_WINE_WINETRICKS_INSTALLED]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true })
  ]),
  [RUST_WINE_WINETRICKS_INSTALL]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true }),
    z.array(z.string().meta({ title: 'verb' })).meta({ title: 'verbs' })
  ]),
  // Phase 87 (SVC-02, 87-36): a wine command on a game. One object, the game facts and the command, opaque here and
  // decoded strictly by the crate (`ForGameArgs`, deny_unknown_fields); the command's shape (`commandParts`) is
  // the crate's guard to judge, so it travels as the renderer sent it. The wine host facts are the shell's.
  [RUST_WINE_RUN_COMMAND_FOR_GAME]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true })
  ]),
  // Phase 87 (SVC-02, 87-36): `callTool`'s winecfg and runExe. One object, the tool, the exe and the same game facts,
  // opaque here and decoded strictly by the crate (`CallToolArgs`, deny_unknown_fields).
  [RUST_WINE_TOOL_CALL]: z.tuple([
    z.unknown().meta({ title: 'request', 'x-rust-value': true })
  ]),
  // Phase 87 (SVC-02, 87-31): the sidecar online monitor's status, written through to the engine context.
  // One strict object with one three-state word (97.3-04); the crate decodes it again (deny_unknown_fields).
  [RUST_ENGINE_SET_ONLINE]: z.tuple([
    z.object({ status: z.enum(['online', 'offline', 'unknown']) }).strict()
  ]),
  // Phase 87 (SVC-02, 87-42): the bottle, ledger and selection ops. Each takes one object, opaque here and decoded
  // strictly by the crate (every request struct denies unknown fields; the paths, names and keys it is handed are
  // checked there, T-87-82).
  [RUST_ENGINE_BOTTLE_PREPARE]: engineOpRequest,
  [RUST_ENGINE_BOTTLE_KILL_WINESERVER]: engineOpRequest,
  [RUST_ENGINE_BOTTLE_REMOVE_BRIDGE]: engineOpRequest,
  [RUST_ENGINE_BOTTLE_REMOVE_PER_GAME]: engineOpRequest,
  [RUST_ENGINE_BOTTLE_RECONCILE_MARKER]: engineOpRequest,
  [RUST_ENGINE_SELECTION_CLEAR]: engineOpRequest,
  // Phase 87 (SVC-02, 87-52): the launch-time engine step of a non-Steam launch. One object each, decoded strictly by
  // the crate (every request struct denies unknown fields; the runner, app name and title are length-bounded there and
  // the engine key is derived, never taken from the caller, T-87-53).
  [RUST_ENGINE_LAUNCH_SELECT]: engineOpRequest,
  [RUST_ENGINE_LAUNCH_END]: engineOpRequest,
  [RUST_ENGINE_LAUNCH_SETTINGS_GET]: engineOpRequest,
  // Phase 87 (87-52, D-23): `getEngineState`. `{identity, facts?}`, decoded strictly by the crate; the identity is
  // validated there (an unknown runner or a path-shaped app name answers null) and the facts are values only.
  [RUST_ENGINE_STATE_GET]: engineOpRequest,
  // Phase 87 (87-53): the renderer's engine dialog ack, one `{ackId}` object the crate decodes strictly.
  [RUST_ENGINE_DIALOG_DISPLAYED]: engineOpRequest,
  // Phase 87 (87-54, D-03): the Steam bridge's engine decisions. One object each, decoded strictly by the crate; the
  // stored override, the monitor's phase and the wine-binary hints are values TypeScript gathered, never callbacks.
  [RUST_ENGINE_DECIDE_LAUNCH]: engineOpRequest,
  [RUST_ENGINE_DECIDE_CREATION]: engineOpRequest,
  [RUST_ENGINE_PREFLIGHT_CROSSOVER]: engineOpRequest,
  [RUST_ENGINE_IS_CROSSOVER_MISSING]: engineOpRequest,
  [RUST_ENGINE_CX_RESOLVE_BIN_DIR]: engineOpRequest,
  // Phase 87 (87-54, D-03): the bridge's engine-state writes, one object each (the facts are values; the override id and
  // the bottle name are checked by the crate).
  [RUST_ENGINE_STATE_RECORD_DECISION]: engineOpRequest,
  [RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE]: engineOpRequest,
  [RUST_ENGINE_STATE_PUBLISH_OVERLAY_EXIT_NOTICE]: engineOpRequest,
  // Phase 87 (87-55, D-03, Pitfall 10): the bridge's tool runs. One object each, decoded strictly by the crate; the
  // program must be one of its five allowlisted absolute paths and the cancel id is `[A-Za-z0-9_-]{1,64}`.
  [RUST_ENGINE_RUN_TOOL]: engineOpRequest,
  [RUST_ENGINE_CANCEL]: engineOpRequest,
  // Phase 87 (87-56a, D-23): the settings a Wine tool acts on for a game. One object, decoded strictly by the crate
  // (`deny_unknown_fields`); the crate derives the engine key and the bottle name itself and creates a bottle only
  // through the per-game flight.
  [RUST_ENGINE_RESOLVE_TOOL_SETTINGS]: engineOpRequest,
  // Phase 87 (87-56a): the engine an id runs on, one `{engineId}` object the crate decodes strictly; a read.
  [RUST_ENGINE_NON_CROSSOVER_ENGINE]: engineOpRequest,
  // Phase 87 (87-56a, T-87-90): the pinned-engine download. One object naming a pin id (never a URL or a path) and the
  // cancel id `[A-Za-z0-9_-]{1,64}`, decoded strictly by the crate.
  [RUST_ENGINE_FALLBACK_ENSURE]: engineOpRequest,
  // Phase 88 (SVC-03, 88-12, D-19): the known-fix launch overrides of a non-Steam game. One strict object, the
  // fields the Rust serde decode takes with `deny_unknown_fields`; `installPath` is `null` (or absent) when the
  // install folder is unknown. The shell decodes the same set again and the crate a third time.
  [RUST_KNOWNFIX_LAUNCH_OVERRIDES]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        installPath: z.string().nullable().optional()
      })
      .strict()
  ]),
  // Phase 88 (SVC-03, 88-12, D-19): the install-time remote fixes fetch. One strict object, `{appName, runner}`;
  // the crate bounds the app name again (1 to 256 UTF-16 units) and the shell decodes the runner a second time.
  [RUST_KNOWNFIX_FETCH_REMOTE]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam'])
      })
      .strict()
  ]),
  // Phase 88 (SVC-03, 88-14, D-03, D-19): the Steam bridge's registry fixes. One strict object; the crate reads the
  // Steam tier-2 profile itself, so only the app id, the log label, the bridge settings (opaque to the generated
  // decode, checked as a JSON object by the crate) and the bottle folder the caller computes cross. `bottleDir` is
  // null when the bottle's folder is unknown.
  [RUST_KNOWNFIX_APPLY_REGISTRY]: z.tuple([
    z
      .object({
        appId: z.string(),
        label: z.string(),
        gameSettings: knownFixGameSettings,
        bottleDir: z.string().nullable()
      })
      .strict()
  ]),
  // Phase 88 (SVC-03, 88-14, D-03, D-19): the Steam bridge's overlay env. `baseValues` is a string map holding only
  // `KNOWN_FIX_OVERLAY_BASE_ENV_KEYS` that have a value (never the whole process env, T-88-33); `wineType` is null
  // when the bridge settings carry none.
  [RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV]: z.tuple([
    z
      .object({
        appId: z.string(),
        label: z.string(),
        wineType: z.string().nullable(),
        baseValues: knownFixEnvMap('baseValues')
      })
      .strict()
  ]),
  // Phase 88 (SVC-03, 88-15, D-03, D-19): the opt-in report of a detected fix. One strict object; `key`, `op` and
  // `detector` are the closed sets the crate parses again, `appId` is a free string (the report's own schema decides
  // whether it is a Steam app id) and `enabled` is the caller's `shareDetectedFixes === true` fact.
  [RUST_KNOWNFIX_REPORT_DETECTED]: z.tuple([
    z
      .object({
        appId: z.string(),
        key: z.enum(['macArch', 'drm']),
        op: z.enum(['add', 'remove']),
        detector: z.enum(['macho', 'ceg']),
        enabled: z.boolean()
      })
      .strict()
  ]),
  // Phase 88.1 (SVC-03, 88.1-07, D-19): the wrapper env of a launch. One strict object, `{appName, appRunner}`; the
  // runner is one of the five names and the shell decodes the same set again before the crate does a third time.
  [RUST_LAUNCH_SETUP_WRAPPER_ENV_VARS]: z.tuple([
    z
      .object({
        appName: z.string(),
        appRunner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam'])
      })
      .strict()
  ]),
  // Phase 88.1 (SVC-03, 88.1-07, D-19): the game environment. `[gameSettings, installPath]`, the settings opaque to the
  // generated decode (`x-rust-value`, checked as a JSON object; the crate reads the fields it knows and ignores the
  // rest) and `installPath` null when the game has none. The shell appends the process environment itself (T-88.1-14).
  [RUST_LAUNCH_SETUP_ENV_VARS]: z.tuple([
    knownFixGameSettings,
    z.string().nullable().optional().meta({ title: 'installPath' })
  ]),
  // Phase 88.1 (SVC-03, 88.1-07, D-19): the wine environment. `[gameSettings, gameId]`, `gameId` null when unset; the
  // shell appends the process environment and the Darwin release itself (T-88.1-14).
  [RUST_LAUNCH_SETUP_WINE_ENV_VARS]: z.tuple([
    knownFixGameSettings,
    z.string().nullable().optional().meta({ title: 'gameId' })
  ]),
  // Phase 88.1 (SVC-03, 88.1-07, D-19): the wrapper list. `[gameSettings, mangoHudCommand, gameModeBin,
  // gameScopeCommand]`, each of the three null when absent; the settings are read for their `wrapperOptions` only.
  [RUST_LAUNCH_SETUP_WRAPPERS]: z.tuple([
    knownFixGameSettings,
    z
      .array(z.string().meta({ title: 'word' }))
      .nullable()
      .optional()
      .meta({ title: 'mangoHudCommand' }),
    z.string().nullable().optional().meta({ title: 'gameModeBin' }),
    z
      .array(z.string().meta({ title: 'word' }))
      .nullable()
      .optional()
      .meta({ title: 'gameScopeCommand' })
  ]),
  // Phase 88.1 (SVC-03, 88.1-07, D-19): the tier-1 known-fix env of a game. `[appName, runner]`; the crate bounds the app
  // name (1 to 256 UTF-16 units) and decodes the runner against the closed set of five.
  [RUST_LAUNCH_KNOWN_FIX_ENV]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z
      .enum(['gog', 'legendary', 'nile', 'sideload', 'steam'])
      .meta({ title: 'runner' })
  ]),
  // Phase 88.1 (SVC-03, 88.1-08, D-19): the prefix check. `[gameSettings]`; the shell appends the process environment and
  // the Darwin release itself (T-88.1-14).
  [RUST_LAUNCH_VERIFY_WINE_PREFIX]: z.tuple([knownFixGameSettings]),
  // Phase 88.1 (SVC-03, 88.1-11, D-19): the Epic status check. `[service?]`; absent is the Epic Games Store. The crate
  // answers a boolean.
  [RUST_LAUNCH_EPIC_SERVICE_OFFLINE]: z.tuple([
    z
      .enum(['Epic Games Store', 'Fortnite', 'Rocket League'])
      .optional()
      .meta({ title: 'service' })
  ]),
  // Phase 88.1 (SVC-03, 88.1-11, D-19, D-30): the prepare step of a launch. One strict object with the facts only the TS has;
  // `settings` is the merged game settings, opaque to the generated decode (`x-rust-value`) and checked as a JSON object by
  // the crate. The shell appends the process facts itself (T-88.1-14). The crate answers the TS reply plus `log`.
  [RUST_LAUNCH_PREPARE]: z.tuple([
    z
      .object({
        settings: knownFixGameSettings,
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        appName: z.string(),
        title: z.string(),
        canRunOffline: z.boolean(),
        thirdPartyManagedApp: z.string().optional(),
        installPath: z.string().optional(),
        isNative: z.boolean(),
        storeExpired: z.boolean(),
        namespace: z.string().optional()
      })
      .strict()
  ]),
  // Phase 88.1 (SVC-03, 88.1-12, D-19, D-26, D-30): the first half of `prepareWineLaunch`. One strict object with the facts
  // only the TS has; `storedSettings` is the game's stored settings, opaque to the generated decode (`x-rust-value`) and
  // checked as a JSON object by the crate. The shell appends the wine host facts itself (T-88.1-14).
  [RUST_LAUNCH_PREPARE_WINE_BEGIN]: z.tuple([
    z
      .object({
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        appName: z.string(),
        title: z.string(),
        canRunOffline: z.boolean(),
        folderName: z.string().optional(),
        storedSettings: knownFixGameSettings
      })
      .strict()
  ]),
  // Phase 88.1 (SVC-03, 88.1-13, D-19, D-26, D-30): the second half of `prepareWineLaunch`. One strict object with the facts
  // only the TS has; `settings` (the launch settings the begin step answered) and `storedSettings` (the game's own) are
  // opaque to the generated decode (`x-rust-value`) and checked as JSON objects by the crate. The shell appends the tool
  // facts itself (the wine host, the bundled `public` directory, the online answer; T-88.1-14).
  [RUST_LAUNCH_PREPARE_WINE_FINISH]: z.tuple([
    z
      .object({
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        appName: z.string(),
        title: z.string(),
        installPath: z.string().optional(),
        folderName: z.string().optional(),
        settings: knownFixGameSettings,
        storedSettings: knownFixGameSettings,
        prefixUpdated: z.boolean(),
        mergesTier1Env: z.boolean(),
        isGog: z.boolean(),
        cometSupport: z.boolean().optional()
      })
      .strict()
  ]),
  // Phase 88.1 (SVC-03, 88.1-14, D-28, D-19, D-30): `checkWineBeforeLaunch`. One strict object with the facts only the TS has;
  // `wineVersion` (the game's own wine) is opaque to the generated decode (`x-rust-value`, the shell-style six-key decode is
  // the crate's). The shell appends the wine host facts itself (T-88.1-14). The crate answers the check and the writes as
  // data; it writes no config (Pitfall 7).
  [RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        wineVersion: wineInstallation,
        verboseLogs: z.boolean().optional(),
        disableLogs: z.boolean().optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-15, D-02, D-19): a runner command, helper class, as one streaming call. One strict object. `env` is
  // the caller's variables as `[key, value]` pairs (a JSON object would lose their order, which the logged command line lists
  // them in); `logTargets` are the caller's log writers as typed targets (never a path), the runner's own last, each with
  // whether its logs are disabled and whether its rotation is still owed; `streamId` names the `runnerOutput` frames of a
  // call with `observe`. The shell appends the process environment and `PATH` itself (T-88.1-14), and the crate decodes
  // the object strictly again.
  [RUST_LAUNCH_RUNNER_CALL]: z.tuple([
    z
      .object({
        streamId: z.string().optional(),
        commandParts: z.array(z.string().meta({ title: 'part' })),
        runner: z
          .object({
            name: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
            bin: z.string(),
            dir: z.string().optional(),
            logPrefix: z.string()
          })
          .strict(),
        env: z
          .array(
            z
              .array(z.string().meta({ title: 'item' }))
              .length(2)
              .meta({ title: 'pair' })
          )
          .optional(),
        wrappers: z.array(z.string().meta({ title: 'word' })).optional(),
        logMessagePrefix: z.string().optional(),
        logTargets: z.array(runnerLogHandOff).optional(),
        logSanitizer: z.enum(['gogAuth', 'nileAuth']).optional(),
        abortId: z.string().optional(),
        trackKey: z.string().optional(),
        cwd: z.string().optional(),
        skipErrorHandler: z.boolean().optional(),
        observe: z.boolean().optional(),
        spawnClass: z.enum(['helper', 'game']).optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-15, D-02, D-19): ends the run that answers to a stream id. `[streamId]`; the crate bounds the id (a
  // name with no separator or control character) and the shell answers whether a run answered to it.
  [RUST_LAUNCH_RUNNER_KILL]: z.tuple([z.string().meta({ title: 'streamId' })]),
  // Phase 88.2 (SVC-03, 88.2-15, D-02, D-19): aborts the run that was given an abort id. `[abortId]`; answers whether a run
  // answered to it.
  [RUST_LAUNCH_RUNNER_ABORT]: z.tuple([z.string().meta({ title: 'abortId' })]),
  // Phase 88.2 (SVC-03, 88.2-17, D-02, D-19): one wine command, launch variant. One strict object: the `WineCommandArgs` fields,
  // `options` reduced to the three the crate reads (`env`, `wrappers`, `trackKey`), `logTargets` the caller's log writers as typed
  // targets, `streamId` and `observe` for the output frames, `spawnClass` `game` for the sideload wine launch. `gameSettings` is
  // the game's settings object as the TS holds it, opaque to the generated decode (the crate reads the fields it needs). The
  // shell appends the wine host facts itself (T-88.1-14), and the crate decodes the object strictly again.
  [RUST_LAUNCH_WINE_COMMAND]: z.tuple([
    z
      .object({
        streamId: z.string().optional(),
        gameSettings: knownFixGameSettings.optional(),
        commandParts: z.array(z.string().meta({ title: 'part' })),
        wait: z.boolean().optional(),
        protonVerb: z.string().optional(),
        installFolderName: z.string().optional(),
        gameInstallPath: z.string().optional(),
        options: z
          .object({
            env: knownFixEnvMap('env').optional(),
            wrappers: z.array(z.string().meta({ title: 'word' })).optional(),
            trackKey: z.string().optional()
          })
          .strict()
          .optional(),
        startFolder: z.string().optional(),
        skipPrefixCheckIKnowWhatImDoing: z.boolean().optional(),
        ignoreLogging: z.boolean().optional(),
        resolveOnExit: z.boolean().optional(),
        logTargets: z.array(runnerLogHandOff).optional(),
        logMessagePrefix: z.string().optional(),
        observe: z.boolean().optional(),
        spawnClass: z.enum(['helper', 'game']).optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-17, D-02, D-19): `getWinePath`. One strict object `{ path, gameSettings, variant? }`; the shell
  // appends the wine host facts.
  [RUST_LAUNCH_WINE_PATH]: z.tuple([
    z
      .object({
        path: z.string(),
        gameSettings: knownFixGameSettings,
        variant: z.enum(['win', 'unix']).optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-17, D-02, D-19): `spawnAsync`. `[args]` only, one strict object. `env` is the whole environment the
  // child gets when the caller passes one (opaque to the generated decode, the crate checks it is a string map); `timeoutMs` is
  // `null` for a timeout the TS held as `NaN` or `Infinity`, which JSON cannot carry (an absent one is no timeout too).
  [RUST_LAUNCH_SPAWN_ASYNC]: z.tuple([
    z
      .object({
        streamId: z.string().optional(),
        command: z.string(),
        args: z.array(z.string().meta({ title: 'arg' })).optional(),
        cwd: z.string().optional(),
        env: knownFixEnvMap('env').optional(),
        timeoutMs: z.number().nullable().optional(),
        windowsHide: z.boolean().optional(),
        observe: z.boolean().optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-17, D-07, D-19): the TS `killTracked` filter. No field ends every registered run, `runner` alone every
  // run of it, both one run; the crate bounds each name and answers how many runs it ended.
  [RUST_LAUNCH_TRACKED_KILL]: z.tuple([
    z
      .object({
        runner: z.string().optional(),
        key: z.string().optional()
      })
      .strict()
  ]),
  // Phase 88.2 (SVC-03, 88.2-17, D-07, D-19): `killAllTracked` and the running-game query, and (quick 261204-l6w) the
  // running-game list the quit dialog names. None takes an argument.
  [RUST_LAUNCH_TRACKED_KILL_ALL]: empty,
  [RUST_LAUNCH_GAMES_RUNNING]: empty,
  [RUST_LAUNCH_GAMES_LIST]: empty,
  // Phase 88.2 (SVC-03, 88.2-20, D-26, D-19): `askForceUninstall`. `[{ runner, appName }]`, one strict object; the runner is one of
  // the five names, as the wrapper env's is, and the crate bounds the app name and decodes the object again.
  [RUST_LAUNCH_ASK_FORCE_UNINSTALL]: z.tuple([
    z
      .object({
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        appName: z.string()
      })
      .strict()
  ]),
  // Phase 88.3 (SVC-03, 88.3-06, D-19): one Play through the Rust launch funnel. `[params]`, one strict object: the renderer's
  // `LaunchParams`. `launchArguments` is the chosen `LaunchOption`, passed through as an object the crate never reads by key
  // (`x-rust-value`); the shell appends the process environment and the wine host facts itself (T-88.1-14), and the crate decodes the
  // object strictly again.
  [RUST_LAUNCH_RUN]: z.tuple([
    z
      .object({
        appName: z.string(),
        runner: z.enum(['gog', 'legendary', 'nile', 'sideload', 'steam']),
        launchArguments: z
          .record(z.string(), z.unknown())
          .meta({ title: 'launchArguments', 'x-rust-value': true })
          .optional(),
        skipVersionCheck: z.boolean().optional(),
        args: z.array(z.string().meta({ title: 'arg' })).optional()
      })
      .strict()
  ]),
  // Phase 88.3 (SVC-03, 88.3-11, D-04, D-19): a leader outside the funnel ends a flight in the one Rust single-flight table.
  // `launch_flight_end` takes `[{ flightId, result }]`, the opaque id Rust minted and the value every joiner receives (opaque to
  // the generated decode, `x-rust-value`). The begin and wait channels retired in 96.4-06 (the funnel runs them in process).
  [RUST_LAUNCH_FLIGHT_END]: z.tuple([
    z
      .object({
        flightId: z.string(),
        result: z.unknown().meta({ title: 'result', 'x-rust-value': true })
      })
      .strict()
  ]),
  // Phase 88.3 (SVC-03, 88.3-12, D-19): the announcement of the games the boot scan re-adopted. No argument; answers how many it announced.
  [RUST_LAUNCH_READOPTED_ANNOUNCE]: empty,
  // Phase 88.3 (SVC-03, 88.3-13, D-19, D-21): the Wine window raiser. The pids are the process table's text (Rust keeps the all-digit ones) and the
  // names are argv elements of a constant AppleScript; neither is ever part of the script. Answers null when the raise is over.
  [RUST_LAUNCH_WINDOW_RAISE]: z.tuple([
    z
      .object({
        context: z.string(),
        pids: z.array(z.string()).optional(),
        processNames: z.array(z.string()).optional()
      })
      .strict()
  ]),
  // Phase 91 (STO-01, 91-19, D-12): the Rust Epic install, one strict object (the TS `InstallArgs` and the app name). The crate is the
  // authority on the values and re-validates them (`deny_unknown_fields`, the platform one of `Win32`, `Windows` or `Mac`, a rooted
  // path, an app name and SDL tags that cannot be read as an option), answering the fixed `legendary_install:bad-args`. The shell appends
  // the runner host (the environment and `PATH`) itself (T-88.1-14). `sdlList` is capped at 256 tags.
  [RUST_LEGENDARY_INSTALL]: z.tuple([
    z
      .object({
        appName: z.string(),
        path: z.string(),
        sdlList: z.array(z.string()).max(256).optional(),
        platformToInstall: z.string()
      })
      .strict()
  ]),
  // Phase 91 (STO-01, 91-19, D-12): the Rust Epic update, `[{ appName }]`; the crate re-validates the app name.
  [RUST_LEGENDARY_UPDATE]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  // Phase 91.1 (STO-01, 91.1-12, D-10): the Rust Epic sign-out takes no argument; the shell appends the runner host.
  [RUST_LEGENDARY_LOGOUT]: empty,
  // Phase 91.1 (STO-01, 91.1-12, D-11): the Rust Epic sign-in takes the authorization code alone, one string. The contract generator carries
  // no string bounds (`minLength` and `maxLength` fail it), so the bounds are not here: the handler refuses an empty or non-string code
  // before it sends, the shell arm refuses one over 512 bytes (far above any code Epic issues, 32 hex characters) as `legendary_login:bad-args`,
  // and the crate answers `failed` for an empty one. The shell appends the OS user name and the runner host.
  [RUST_LEGENDARY_LOGIN]: z.tuple([z.string().meta({ title: 'code' })]),
  // Phase 91.1 (STO-01, 91.1-12): the session probe and the signed-in check take no argument; the shell appends the runner host to the
  // probe only.
  [RUST_LEGENDARY_PROBE]: empty,
  [RUST_LEGENDARY_IS_LOGGED_IN]: empty,
  // Phase 91.1 (STO-01, 91.1-17): the Epic library mirror's boot pull takes no argument.
  [RUST_LEGENDARY_LIBRARY_SNAPSHOT]: empty,
  // Phase 91.1 (STO-01, 91.1-23): the Rust Epic library list takes no argument.
  [RUST_LEGENDARY_GAMES_LIST]: empty,
  // Phase 91.1 (STO-01, 91.1-23, read ops): the crate re-validates every value (deny_unknown_fields, the app name, platform and path rules)
  // and answers the fixed `<op>:bad-args`; the shell appends the runner host to the ops that take one.
  [RUST_LEGENDARY_LIBRARY_INIT]: empty,
  [RUST_LEGENDARY_REFRESH]: empty,
  [RUST_LEGENDARY_REFRESH_INSTALLED]: empty,
  [RUST_LEGENDARY_GAME_INFO]: z.tuple([
    z
      .object({ appName: z.string(), forceReload: z.boolean().optional() })
      .strict()
  ]),
  [RUST_LEGENDARY_GET_INSTALL_INFO]: z.tuple([
    z
      .object({
        appName: z.string(),
        installPlatform: z.enum(['Win32', 'Windows', 'Mac'])
      })
      .strict()
  ]),
  [RUST_LEGENDARY_LIST_UPDATEABLE]: empty,
  [RUST_LEGENDARY_LAUNCH_OPTIONS]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  [RUST_LEGENDARY_EXTRA_INFO]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  // Phase 91.1 (STO-01, 91.1-23, write ops): the crate re-validates every value (deny_unknown_fields, the app name, platform and path rules)
  // and answers the fixed `<op>:bad-args`; the shell appends the runner host to the ops that take one.
  [RUST_LEGENDARY_APPLY_MAC_ARCH]: z.tuple([
    z.object({ appName: z.string(), verdict: z.enum(['32', '64']) }).strict()
  ]),
  [RUST_LEGENDARY_FORCE_UNINSTALL]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  // Phase 91.1 (STO-01, 91.1-23, long ops): the crate re-validates every value (deny_unknown_fields, the app name, platform and path rules)
  // and answers the fixed `<op>:bad-args`; the shell appends the runner host to the ops that take one.
  [RUST_LEGENDARY_REPAIR]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  [RUST_LEGENDARY_UNINSTALL]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  [RUST_LEGENDARY_MOVE_INSTALL]: z.tuple([
    z
      .object({
        appName: z.string(),
        newInstallPath: z.string(),
        // Every store's installs but this title's own (D-48 D); `null` means a store could not be listed and the
        // old folder is then not deleted (D-30).
        knownInstalls: z
          .array(z.object({ key: z.string(), path: z.string() }).strict())
          .nullable()
      })
      .strict()
  ]),
  [RUST_LEGENDARY_IMPORT]: z.tuple([
    z
      .object({
        appName: z.string(),
        folderPath: z.string(),
        platform: z.enum(['Win32', 'Windows', 'Mac'])
      })
      .strict()
  ]),
  [RUST_LEGENDARY_SYNC_SAVES]: z.tuple([
    z
      .object({
        appName: z.string(),
        arg: z.enum([
          '--skip-upload',
          '--skip-download',
          '--force-upload',
          '--force-download',
          '--accept-path'
        ]),
        path: z.string()
      })
      .strict()
  ]),
  [RUST_LEGENDARY_CHANGE_INSTALL_PATH]: z.tuple([
    z.object({ appName: z.string(), newPath: z.string() }).strict()
  ]),
  // Phase 91.2 (STO-01, 91.2-09): the crate re-validates the app name and answers the fixed `<op>:bad-args`; the shell appends the runner host.
  [RUST_LEGENDARY_DEFAULT_SAVE_PATH]: z.tuple([
    z.object({ appName: z.string() }).strict()
  ]),
  // Phase 91.2 (STO-01, 91.2-10): the scope is a closed enum here and in the crate, which answers the fixed `<op>:bad-args` for anything else.
  [RUST_LEGENDARY_CLEAR_CACHE]: z.tuple([
    z.enum(['all', 'gameinfo']).meta({ title: 'scope' })
  ]),
  // Phase 91.2 (STO-01, 91.2-10): no arguments; the shell appends the runner host.
  [RUST_LEGENDARY_CLEANUP]: z.tuple([]),
  // Phase 92.1 (STO-02, 92.1-01, D-20, D-21): the Rust GOG library ops. The crate decodes every value strictly again (deny_unknown_fields,
  // the plain-app-name rule) and answers the fixed `<op>:bad-args`; the shell appends the runner host to the ops that take one, and a
  // left-out middle argument of `gog_install_info` is `null` on the wire.
  [RUST_GOG_LIBRARY_SNAPSHOT]: empty,
  [RUST_GOG_INSTALL_INFO]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.string().nullish().meta({ title: 'platform' }),
    z
      .object({
        branch: z.string().nullish(),
        build: z.string().nullish()
      })
      .strict()
      .nullish()
      .meta({ title: 'options' })
  ]),
  [RUST_GOG_LIST_UPDATEABLE]: empty,
  [RUST_GOG_EXTRA_INFO]: z.tuple([z.string().meta({ title: 'appName' })]),
  [RUST_GOG_LAUNCH_OPTIONS]: z.tuple([z.string().meta({ title: 'appName' })]),
  // `disableLogs` is the global setting: the shell replaces whatever the sidecar sends with the stored value.
  [RUST_GOG_REFRESH]: z.tuple([
    z.object({ disableLogs: z.boolean().optional() }).strict().optional()
  ]),
  [RUST_GOG_REFRESH_INSTALLED]: empty,
  [RUST_GOG_APPLY_MAC_ARCH]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.enum(['32', '64']).meta({ title: 'verdict' })
  ]),
  [RUST_GOG_CHANGE_PINNED_STATUS]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.boolean().meta({ title: 'status' })
  ]),
  [RUST_GOG_EXECUTABLE]: z.tuple([z.string().meta({ title: 'appName' })]),
  [RUST_GOG_PRODUCT_API]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.array(z.string()).meta({ title: 'expand' })
  ]),
  [RUST_GOG_CHECK_OFFLINE_INSTALLER]: z.tuple([
    z.string().meta({ title: 'appName' })
  ]),
  // Phase 92.1 (STO-02, 92.1-02, D-12, D-20): the Rust GOG write ops. The crate decodes every value strictly again (deny_unknown_fields, the
  // plain-app-name rule) and answers the fixed `<op>:bad-args`; the shell appends the runner host. `removal` is the census the TS facade passes
  // until 92.2's Rust one: `knownInstalls: null` is a census that could not be read, which the crate's `gamelib-safety` guard refuses on
  // (never a delete). `knownTitles` is a key-to-title map, opaque to the generated decode (`x-rust-value`); the crate decodes it as one.
  [RUST_GOG_UNINSTALL]: z.tuple([
    z.string().meta({ title: 'appName' }),
    removeArgs,
    gogRemoval
  ]),
  // Phase 92.1 (STO-02, 92.1-02, D-12): the Rust GOG install and update, the typed download-manager shims' channels (`deletedBy: 93`). The
  // crate decodes both strictly again and answers the fixed `<op>:bad-args`. Neither object has Epic's SDL tag list or an `unattended` flag, and the install's
  // has no `dependencies` either (only the update's does, for the `gog-redist` entry): a caller that passed one must leave it out, and the
  // strict objects refuse it. The branch password is not an argument either: it is the stored one (`branches::set_branch_password`), so no
  // tuple here has a password field. The shell appends the runner host.
  [RUST_GOG_INSTALL]: z.tuple([
    z
      .object({
        appName: z.string(),
        path: z.string(),
        platformToInstall: z.string(),
        installDlcs: z.array(z.string()).optional(),
        installLanguage: z.string().optional(),
        build: z.string().optional(),
        branch: z.string().optional()
      })
      .strict()
  ]),
  // `overwrites` may be `null` or left out (a plain update).
  [RUST_GOG_UPDATE]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z
      .object({
        build: z.string().optional(),
        branch: z.string().optional(),
        language: z.string().optional(),
        dlcs: z.array(z.string()).optional(),
        // The `gog-redist` entry's update reads the requested redistributables here; no other update sends it.
        dependencies: z.array(z.string()).optional()
      })
      .strict()
      .nullish()
      .meta({ title: 'overwrites' })
  ]),
  [RUST_GOG_MOVE_INSTALL]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.string().meta({ title: 'newInstallPath' }),
    gogRemoval
  ]),
  [RUST_GOG_REPAIR]: z.tuple([z.string().meta({ title: 'appName' })]),
  [RUST_GOG_IMPORT]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.string().meta({ title: 'folderPath' })
  ]),
  [RUST_GOG_FORCE_UNINSTALL]: z.tuple([z.string().meta({ title: 'appName' })]),
  // The save ops (92-22): `documents` is the Documents folder the TS read (`null` when it could not); `locations: null` is the TS `undefined`.
  // The crate bounds every text (4096 UTF-16 units, no NUL) and the lists (1024), and checks the direction word again.
  [RUST_GOG_DEFAULT_SAVE_PATHS]: z.tuple([
    z
      .object({
        appName: z.string(),
        alreadyDefined: z.array(gogSaveLocation).optional(),
        documents: z.string().nullish()
      })
      .strict()
  ]),
  [RUST_GOG_SYNC_SAVES]: z.tuple([
    z
      .object({
        appName: z.string(),
        arg: z.enum([
          '--skip-upload',
          '--skip-download',
          '--force-download',
          '--force-upload'
        ]),
        locations: z.array(gogSaveLocation).nullish()
      })
      .strict()
  ]),
  // `gameInfo` is the library's `gog-redist` entry, opaque to the generated decode (`x-rust-value`); the crate reads it.
  [RUST_GOG_REDIST_QUEUE_ELEMENT]: z.tuple([
    z
      .object({
        gameInfo: z.unknown().meta({ title: 'gameInfo', 'x-rust-value': true }),
        queuedAppNames: z.array(z.string()).optional()
      })
      .strict()
  ]),
  // No argument; the shell appends the runner host.
  [RUST_GOG_PROBE_SESSION]: empty,
  // Phase 92.1 (STO-02, 92.1-02, D-12): the cache clear and the presence, achievements and playtime ops. The crate decodes every value
  // strictly again and answers the fixed `<op>:bad-args`; the shell appends the runner host to the ops that take one. `keepInstalled`
  // is the sign-outs' flag; a left-out `lang` or `appName` is `null` on the wire.
  [RUST_GOG_CLEAR_CACHE]: z.tuple([
    z.object({ keepInstalled: z.boolean().optional() }).strict()
  ]),
  [RUST_GOG_PRESENCE_SETTING_CHANGED]: z.tuple([
    z.boolean().meta({ title: 'disabled' })
  ]),
  [RUST_GOG_ACHIEVEMENTS]: z.tuple([
    z.string().meta({ title: 'appName' }),
    z.string().nullish().meta({ title: 'lang' })
  ]),
  [RUST_GOG_ACHIEVEMENTS_CLEAR]: z.tuple([
    z.string().nullish().meta({ title: 'appName' })
  ]),
  [RUST_GOG_PLAYTIME_GET]: z.tuple([z.string().meta({ title: 'appName' })])
} satisfies Record<RustInvokeChannel, z.ZodTuple>

/** The positional args a `rustInvoke` call for channel `C` sends (input side of the schema). */
export type RustInvokeArgsOf<C extends RustInvokeChannel> = z.input<
  (typeof rustInvokeArgs)[C]
>
