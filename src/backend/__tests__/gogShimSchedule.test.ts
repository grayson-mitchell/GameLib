/**
 * The Phase 92.1 GOG survivor schedule (92.1-03; D-12, D-21, D-22).
 *
 * Once the GOG library and game ops run in Rust, the TypeScript that reaches them survives only as a scheduled shape with a deletion
 * phase. This test lists every survivor, so one cannot exist unscheduled and cannot outlive its row. It is the
 * `legendaryShimSchedule.test.ts` shape (reusing the 86 and 87 scans in `infoPortGate`), with the row shapes the later 92.1 plans
 * need:
 *
 * - shim: one returned typed `requestRustInvoke(RUST_GOG_*` call whose arguments are built from the shim's parameters (the 86 shape
 *   rule, `checkShimShape`). `deletedBy` is the phase of the shim's last caller: 93 for the download manager's two (D-12), 92.3 for the
 *   rows whose only callers are the TypeScript sign-in probe pass or the nile and sideload arms (D-22), the 98 sub-phase
 *   (98 to 98.5) that deletes the function reaching the row for the router pair, the mirror and every shim they call (98-03, 2026-12-18:
 *   the largest sub-phase among the callers; 98 itself is left only for the game-details channels 98-11 and 98-12 port).
 * - relocated, view: a TS module scheduled with a deletion phase, checked by file, export and callers.
 * - listener: an exported `register*` helper that installs one frame or event listener; `wiring` lists the repo-relative files that
 *   call it, each of which must import the file and call the helper.
 *
 * Discovery, in both directions against the schedule (by file and name): every exported value binding (a function or a const, never a
 * type) under `src/backend/gogrust/` and under each directory in `SURVIVOR_DIRS`, and every function outside those holding a
 * `requestRustInvoke(RUST_GOG_*` call. The planted fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Callers. A row lists the non-test files that call its export. The check is two-way: every file that imports a row's file must be
 * listed by some row of that file, and every listed caller must import the file and call the export (a class or type row, shape
 * relocated or view, is also satisfied by a caller that names it outside its import, the way `services/types.ts` types
 * `libraryManagers.gog`). There is no allowance: `PENDING_CALLERS`, which let a caller a later 92.1 plan creates be absent or not call
 * the shim yet, was emptied and deleted by 92.1-17, so a row that outlives 92.1 has a caller that really calls it (the 92.1-03
 * carry-forward).
 *
 * Floors: the walk reads the non-test .ts/.tsx files under src/backend (611 measured on 2026-11-22, 86-05; the floor sits well under
 * that so later deletions cannot trip it; never lower it), the `gogrust/` directory and the schedule itself.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  checkShimShape,
  findExportedValues,
  findImporters,
  findRustCalls,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { StrippedFile } from 'backend/testUtils/infoPortGate'
import * as transport from 'common/types/sidecarTransport'
import {
  roadmapText,
  withDeclaredSubphases
} from 'backend/testUtils/roadmapPhases'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'

// 97.3-14: 400 -> 390; the DRM / overlay / bridge-runtime closure left the walk reading 393 files (anti-vacuity only).
// 97.3-16: 390 -> 389 (engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests are deleted; measured 389).
// 92.3-18: 389 -> 384. The plan deleted 11 files this walk counts (nile games, library, user, setup, constants, windowsPostInstall; umuGameId;
// runnerLaunchArgv; nileOracle harness, launchRig, scriptedRunner), so the walk reads 395 - 11 = 384; lowered by 5, under the 11 deleted.
// 92.3-19: 384 -> 375. The plan deleted 9 files this walk counts (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts`), so the walk reads 375.
// 92.3-20 (2026-12-17): 375 -> 367. The plan deleted 8 files this walk counts (launchAdapters, knownFixLaunchReply, launchrust/builders and
// prepare, info/recentGames, the gog, humble and legendary config stores, among them); measured 367.
// 367 -> 358 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 358.
// 358 -> 354 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 354.
// 354 -> 351 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 351.
// 351 -> 350 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted (98-04's onlineMonitorOracle/harness.ts added one first, so the walk read 352); measured 350.
// 350 -> 348 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted (the dead dev cookie-sweep channel and the three page URLs that moved to Rust); measured 348.
// 348 -> 346 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 346.
// 346 -> 345 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted (the `dialogDisplayed` ack table left with the Rust handler); measured 345.
// 345 -> 343 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 343.
// 343 -> 341 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke) and the oracle `testUtils/filesOracle/harness.ts` added; measured 341.
// 341 -> 340 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 340.
// 340 -> 339 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 339.
// 339 -> 338 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels) and the oracle `testUtils/gameDetailsOracle/harness.ts` added; measured 338.
// 338 -> 337 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native; the goldens stay in the gamelib-app crate); measured 337.
// 337 -> 336 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 336.
// 336 -> 332 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 332.
// 332 -> 329 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 329.
// 329 -> 328 at 98.1-14 (2026-12-19): `testUtils/wineFactsOracle/harness.ts` is deleted with the recorder's last cases (`callTool` is native); measured 328.
// 328 -> 324 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 324.
// 324 -> 322 at 98.1-15 (2026-12-19): `testUtils/shortcutInputsOracle/harness.ts` and `sidecar/shortcutsResolvers.ts` deleted (the six shortcut channels are native); measured 322.
// 98.2-01 (2026-12-19): 322 -> 321, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 321.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 318 -> 316; `launchrust/launchUtils.ts` and `humbleshortcuts/shortcuts.ts` are deleted.
// 98.2-16 (2026-12-20): 316 -> 314, `refreshShim.ts` and `humbleOwnership.ts` are deleted with the TS refresh; measured 314.
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 314 -> 310, measured 310.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 310 -> 305, measured 305.
// 305 -> 301 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 301.
// 301 -> 300 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 300.
// 98.3-03 (2026-12-21): 300 -> 297, `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native); measured 297.
// 98.3-07 (2026-12-21): 297 -> 296, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 296.
// 98.3-08 (2026-12-21): 296 -> 295, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 295.
// 98.3-10 (2026-12-21): 295 -> 287, the Stop surface is deleted (the `kill` channel is native): `gamedetails/dispatch.ts`, `gameDetailsFlowRegistration.ts`,
// `bridgeStopProbe.ts`, `launchEngineStep.ts`, `bestEffortKill.ts`, `sideloadrust/libraryShims.ts`, `enginewine/launch.ts`, `library/installPolling.ts` and the kill recorder's harness; measured 287.
// 98.3-12 (2026-12-21): 287 -> 279, the TS 32-bit recovery is deleted with its tests; measured 279.
// 98.3-13 (2026-12-21): 279 -> 266, the TS bridge install route is deleted with its tests; measured 266.
// 98.3-14 (2026-12-21): 266 -> 261, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 261.
// 98.3-16 (2026-12-21): 261 -> 252, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 252.
const BACKEND_FILES_FLOOR = 252
// 6 -> 5 at Phase 93 plan 93-21 (2026-12-17): the plan deleted this directory's `flows.ts`; measured 5.
// 5 -> 4 and 28 -> 26 at Phase 93 plan 93-22 (2026-12-17): `progressFrames.ts` and the two bus listener rows are deleted; measured 4 and 26.
// 26 -> 25 at Phase 98.1 plan 98.1-05 (2026-12-19): the `gogPresenceSettingChanged` shim and its row are deleted (the settings write
// starts the presence change); measured 25.
// 4 -> 3 at 98.1-11 (2026-12-19): `gogrust/presenceShims.ts` deleted (`getAchievements` and `getPlaytimeFromRunner` are native); measured 3.
// 3 -> 2 at 98.2-23 (2026-12-20): `gogrust/cacheShims.ts` deleted (Clear Cache is native); measured 2.
const GOGRUST_FILES_FLOOR = 2
// 25 -> 23 at 98.1-11 (2026-12-19): the `gogAchievements` and `gogPlaytimeGet` rows are deleted with their shims; measured 23.
// 23 -> 22 at 98.1-14 (2026-12-19): the `gogCheckOfflineInstaller` row is deleted with its shim; measured 22.
// 22 -> 21 at 98.2-04 (2026-12-19): the `gogAchievementsClear` row is deleted with its shim; measured 21.
// 21 -> 19 at 98.2-11 (2026-12-19): the two uninstall shim rows are deleted; measured 19.
// 98.2-13 (2026-12-19): 19 -> 16, the `gogImport`, `gogExecutable` and `gogProductApi` rows are deleted with their shims.
// 98.2-16 (2026-12-20): 16 -> 15, the `gogRefresh` row is deleted with its shim.
// 98.2-20 (2026-12-20): 15 -> 14, the move shim row is deleted; measured 14.
// 98.2-22 (2026-12-20): 14 -> 13, the update-list shim row is deleted; measured 13.
// 98.2-23 (2026-12-20): 13 -> 12, the `gogClearCache` row is deleted with its shim; measured 12.
// 98.3-08 (2026-12-21): 12 -> 11, the `gogRepair` row is deleted with its shim; measured 11.
// 98.3-10 (2026-12-21): 11 -> 10, the kill helper row is deleted with its file; measured 10.
// 98.3-12 (2026-12-21): 10 -> 9, the verdict listener row is deleted with its listener; measured 9.
const SCHEDULE_ROWS_FLOOR = 9
const GOGRUST_DIR = 'src/backend/gogrust'
const CHANNEL_PREFIXES = ['RUST_GOG_'] as const
const LIBRARY_SHIM_FILE = `${GOGRUST_DIR}/libraryShims.ts`
const SAVE_FILE = `${GOGRUST_DIR}/saveShims.ts`
// The non-router callers.
const BOOTSTRAP_FILE = 'src/backend/sidecar/bootstrap.ts'

const ROUTER_DIR = 'src/backend/storeManagers/gog/router'
const ROUTER_GAME_FILE = `${ROUTER_DIR}/gogRouterGame.ts`
const ROUTER_LIBRARY_FILE = `${ROUTER_DIR}/gogRouterLibrary.ts`
const MIRROR_DIR = 'src/backend/storeManagers/gog/mirror'
const MIRROR_FILE = `${MIRROR_DIR}/GogLibraryMirror.ts`
const MIRROR_FRAMES_FILE = `${MIRROR_DIR}/oneWayFrames.ts`
const HANDLERS_FILE = 'src/backend/sidecar/handlers.ts'
const GOG_RUNTIME_FILE = 'src/backend/storeManagers/gog/gogRuntime.ts'

/**
 * Directories outside `gogrust/` whose every exported value the schedule must list (the thin router and the mirror, added by the plans
 * that create them: 92.1-06 `storeManagers/gog/mirror/`, 92.1-07 `storeManagers/gog/router/`).
 */
const SURVIVOR_DIRS: readonly string[] = [MIRROR_DIR, ROUTER_DIR]
/** Single files outside those directories whose every exported value the schedule must list. None since 98.3-10 deleted the kill helper. */
const SURVIVOR_FILES: readonly string[] = []

/** The thin router pair's callers: the one file each shim row below is called from (92.1-07). */
const GAME_CALLERS = [ROUTER_GAME_FILE] as const
const LIBRARY_CALLERS = [ROUTER_LIBRARY_FILE] as const
const STORE_MANAGERS_FILE = 'src/backend/storeManagers/index.ts'
const SERVICE_TYPES_FILE = 'src/backend/services/types.ts'

/**
 * Golden directories the TypeScript they were recorded from does not outlive (92-06: 92.1-16 deletes `gogOracle/` and the oracles with the TS
 * and keeps every golden). The facade golden is the one 92.1-07 recorded from the TS manager before that deletion; the router replays it.
 */
export const KEPT_FIXTURES: readonly string[] = [
  'src-tauri/crates/gamelib-gog/tests/fixtures/golden/facade'
]

/**
 * The phases a row may be deleted by: 92, 93, 98 and 99, plus every `92.N` the ROADMAP declares (so 92.3 is accepted only while the
 * ROADMAP declares it).
 */
export const ALLOWED_DELETED_BY: ReadonlySet<number> = withDeclaredSubphases(
  [92, 93, 98, 99],
  roadmapText()
)

/** The last 92.1 phase: a row cannot be deleted by the phase that creates it or by an earlier one. */
const LAST_CREATING_PHASE = 92.1

type Shape = 'shim' | 'relocated' | 'listener' | 'view'
const SHAPES: readonly Shape[] = ['shim', 'relocated', 'listener', 'view']

interface ScheduleRow {
  /** The exported name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  shape: Shape
  /** Shims: the `RUST_GOG_*` constant its one typed call sends. */
  channel?: string
  /** Listeners: the repo-relative files that call `name` (each imports `file` and calls the helper). */
  wiring?: readonly string[]
  /** Repo-relative non-test files that call this export. */
  callers: readonly string[]
  /** The phase that deletes this row, one of `ALLOWED_DELETED_BY`. */
  deletedBy: number
}

/**
 * One router-called library or game shim row. Its callers are `GogRouterGame` and `GogRouterLibrary`; 98-03 (2026-12-18): the row goes with
 * the sub-phase (`deletedBy`) that deletes the function reaching the router member, the largest among them. 98 is left only for the
 * game-details channels (98-11 and 98-12).
 */
const routerShim = (
  name: string,
  file: string,
  channel: string,
  callers: readonly string[],
  deletedBy: number
): ScheduleRow => ({
  name,
  file,
  shape: 'shim',
  channel,
  callers,
  deletedBy
})

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file, name, shape and callers; a shim
 * needs a channel. `deletedBy` follows the last caller's phase.
 */
export const SCHEDULE: readonly ScheduleRow[] = [
  routerShim(
    'gogInstallInfo',
    LIBRARY_SHIM_FILE,
    'RUST_GOG_INSTALL_INFO',
    LIBRARY_CALLERS,
    // 98.3-16 (2026-12-21): 98.3 -> 98.5. `GogRouterLibrary.getInstallInfo` still calls it, reached from the sidecar's install-info
    // handler; the router library goes with the sidecar (98.5).
    98.5
  ),
  // 98.2-22 (2026-12-20): the `gogListUpdateable` row is deleted with its shim (the update check is Rust).
  // 98.2-16 (2026-12-20): the `gogRefresh` row is deleted with its shim (the refresh is Rust).
  routerShim(
    'gogRefreshInstalled',
    LIBRARY_SHIM_FILE,
    'RUST_GOG_REFRESH_INSTALLED',
    LIBRARY_CALLERS,
    98.4
  ),
  // 98.2-13 (2026-12-19): the `gogExecutable` and `gogProductApi` rows are deleted with their shims: their last caller was
  // the TS shortcuts add the import used (`humbleshortcuts/shortcuts.ts`, deleted); the native import and the native
  // shortcut channels run the two ops in process.
  // 98.3-08 (2026-12-21): the `gogRepair` row is deleted with its shim (Verify is the native `repair` channel).
  // 92.1-06: the mirror's boot pull, deleted with the mirror (98.5, 98-03: boot wiring that feeds a mirror).
  {
    name: 'gogLibrarySnapshot',
    file: LIBRARY_SHIM_FILE,
    shape: 'shim',
    channel: 'RUST_GOG_LIBRARY_SNAPSHOT',
    callers: [BOOTSTRAP_FILE],
    deletedBy: 98.5
  },
  // 92-22: the router's cloud-save sync (98.2, 98-03: `launchrust/funnelHooks.ts`). The save-sync dialog's default locations went native in 92.3-11, with the
  // cross-runner `getDefaultSavePath` channel, and their row is gone with the shim.
  routerShim(
    'gogSyncSaves',
    SAVE_FILE,
    'RUST_GOG_SYNC_SAVES',
    GAME_CALLERS,
    98.2
  ),
  // 92-20's `gogClearCache` row went with the TS Clear Cache (98.2-23). 98.2-04: the achievement cache clear is a native send and its
  // shim is deleted.
  // D-22: the sign-in probe pass's GOG arm (`gogProbeSession`) is deleted with the TypeScript probe pass (92.3-19); the row and
  // `gogrust/auth.ts` went with it.
  // 92.1-07 (D-21): the thin GOG router pair over the shims and the mirror. `GogRouterLibrary` is constructed by `createStoreManagers`
  // from 92.1-10 and `GogRouterGame` by its `getGame`; 98-03: `GogRouterGame` goes in 98.4 (`protocol.ts` and the quit handler's `gameTitle` read `getGame(...).getGameInfo()`), `GogRouterLibrary` in 98.5
  // (the mirror's `oneWayFrames.ts` reads `getGameInfo` through it).
  {
    name: 'GogRouterGame',
    file: ROUTER_GAME_FILE,
    shape: 'relocated',
    callers: LIBRARY_CALLERS,
    deletedBy: 98.4
  },
  {
    name: 'GogRouterLibrary',
    file: ROUTER_LIBRARY_FILE,
    shape: 'relocated',
    // 92.1-16: `library.gog` is typed `GogRouterLibrary` in the service types, the Epic router's shape.
    callers: [SERVICE_TYPES_FILE, STORE_MANAGERS_FILE],
    deletedBy: 98.5
  },
  // 92.1-06 (D-14): the read-only library mirror and its bounded boot pull. Their last readers are the cross-runner router members,
  // which go in 98.4; 98-03: the mirror and its pull go after them (98.5).
  {
    name: 'GogLibraryMirror',
    file: MIRROR_FILE,
    shape: 'relocated',
    callers: [GOG_RUNTIME_FILE],
    deletedBy: 98.5
  },
  {
    name: 'hydrateGogLibraryMirror',
    file: MIRROR_FILE,
    shape: 'relocated',
    callers: [BOOTSTRAP_FILE],
    deletedBy: 98.5
  },
  // 92.1-06: the frame listener that is left. It goes with the mirror (98.5, 98-03); the sign-in one was deleted in 92.3 (D-22) and the
  // progress and awaiting-user ones in 93-22 with their frames (the stall watchdog is Rust, D-12, D-16).
  {
    name: 'registerGogLibraryChangedListener',
    file: MIRROR_FRAMES_FILE,
    shape: 'listener',
    wiring: [HANDLERS_FILE],
    callers: [HANDLERS_FILE],
    deletedBy: 98.5
  }
  // 92.3-14: `registerGogSignInChangedListener` is deleted: the shell's sign-in owner consumes the frame.
  // 98.3-12 (2026-12-21): the `registerGogMacArchVerdictListener` row (92.1-11) is deleted with its listener and frame:
  // the 32-bit offer is the shell's (98.3-11).
]

const key = (file: string, name: string): string => `${file}#${name}`

const inShimDir = (path: string): boolean => path.startsWith(`${GOGRUST_DIR}/`)

const inSurvivorDir = (path: string): boolean =>
  SURVIVOR_DIRS.some((dir) => path.startsWith(`${dir}/`)) ||
  SURVIVOR_FILES.includes(path)

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (
      (inShimDir(f.path) || inSurvivorDir(f.path)) &&
      /\.tsx?$/.test(f.path)
    ) {
      for (const name of findExportedValues(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const call of findRustCalls(
    files.filter((f) => !inShimDir(f.path)),
    CHANNEL_PREFIXES
  )) {
    found.add(key(call.path, call.fn))
  }
  return [...found].sort()
}

/** `file#name` the rows cover. */
function scheduledKeys(schedule: readonly ScheduleRow[]): string[] {
  return schedule.map((r) => key(r.file, r.name)).sort()
}

/** Both directions of the set-equality check. */
function diff(
  discovered: readonly string[],
  scheduled: readonly string[]
): { unscheduled: string[]; orphaned: string[] } {
  return {
    unscheduled: discovered.filter((k) => !scheduled.includes(k)),
    orphaned: scheduled.filter((k) => !discovered.includes(k))
  }
}

/**
 * Why the rows' `callers` are not the callers of their export, in either direction:
 * - a non-test file that imports a row's file but is listed by no row of that file;
 * - a listed caller that does not import the file, or imports it without calling the export (a relocated or view row: without naming it).
 */
function callerProblems(
  schedule: readonly ScheduleRow[],
  files: readonly StrippedFile[]
): string[] {
  const problems: string[] = []
  for (const file of new Set(schedule.map((r) => r.file))) {
    const rows = schedule.filter((r) => r.file === file)
    const listed = new Set(rows.flatMap((r) => r.callers))
    for (const importer of findImporters(files, file).sort()) {
      if (!listed.has(importer)) {
        problems.push(
          `${file}: ${importer} imports the file but no row lists it as a caller`
        )
      }
    }
    const importers = findImporters(files, file)
    for (const row of rows) {
      for (const caller of row.callers) {
        const source = files.find((f) => f.path === caller)
        if (!importers.includes(caller)) {
          problems.push(
            `${key(file, row.name)}: listed caller ${caller} does not import the file`
          )
        } else if (!reachesName(source?.code ?? '', row)) {
          problems.push(
            `${key(file, row.name)}: listed caller ${caller} imports the file but never ${row.shape === 'relocated' || row.shape === 'view' ? 'names' : 'calls'} ${row.name}`
          )
        }
      }
    }
  }
  return problems
}

/** True when `code` holds a call of `name` (an import of it is not one). */
const callsName = (code: string, name: string): boolean =>
  new RegExp(`\\b${name}\\s*\\(`).test(code)

/** True when `code` names `name` outside its import statements (a type annotation counts). */
const namesName = (code: string, name: string): boolean =>
  new RegExp(`\\b${name}\\b`).test(
    code.replace(/import\s[^;]*?from\s*['"][^'"]*['"]/g, '')
  )

/** Whether a caller reaches the row's export: a shim or listener must be called; a class or type row may be only named. */
const reachesName = (code: string, row: ScheduleRow): boolean =>
  callsName(code, row.name) ||
  ((row.shape === 'relocated' || row.shape === 'view') &&
    namesName(code, row.name))

/** Why a listener row's `wiring` is unsound: no file, a file that does not import the row's file, or one that never calls the helper. */
function wiringProblems(
  row: ScheduleRow,
  files: readonly StrippedFile[]
): string[] {
  if (row.shape !== 'listener') {
    return row.wiring?.length
      ? [`${row.name}: only a listener row has wiring`]
      : []
  }
  if (!/^register[A-Z0-9]/.test(row.name)) {
    return [`${row.name}: a listener is not a register* helper`]
  }
  if (!row.wiring?.length) return [`${row.name}: a listener lists no wiring`]
  const problems: string[] = []
  const importers = findImporters(files, row.file)
  for (const w of row.wiring) {
    const source = files.find((f) => f.path === w)
    if (!source) problems.push(`${row.name}: wiring ${w} is not a walked file`)
    else if (!importers.includes(w)) {
      problems.push(`${row.name}: wiring ${w} does not import ${row.file}`)
    } else if (!callsName(source.code, row.name)) {
      problems.push(`${row.name}: wiring ${w} never calls the helper`)
    }
  }
  return problems
}

/** Why a relocated or view row is unsound: its file must exist and export its name. */
function structuralProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (${row.shape})`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const source = readFileSync(filePath, 'utf8')
  return findExportedValues(row.file, source).includes(row.name)
    ? []
    : [`${label}: ${row.file} does not export '${row.name}'`]
}

function shapeProblems(schedule: readonly ScheduleRow[]): string[] {
  return schedule
    .filter((r) => !SHAPES.includes(r.shape))
    .map((r) => `${key(r.file, r.name)}: shape '${String(r.shape)}' is unknown`)
}

function deletedByProblems(
  schedule: readonly ScheduleRow[],
  allowed: ReadonlySet<number> = ALLOWED_DELETED_BY
): string[] {
  return schedule
    .filter(
      (r) => !allowed.has(r.deletedBy) || r.deletedBy <= LAST_CREATING_PHASE
    )
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not one of ${[...allowed].filter((p) => p > LAST_CREATING_PHASE).join(', ')}`
    )
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('gogShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree, the gogrust directory and the schedule', () => {
    assertAtOrAboveFloor(
      'gogShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'gogShimSchedule gogrust files',
      allWalk.files.filter((f) => inShimDir(f.path)).length,
      GOGRUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'gogShimSchedule rows',
      SCHEDULE.length,
      SCHEDULE_ROWS_FLOOR
    )
  })

  it('the discovered survivors equal the schedule rows, by file and name', () => {
    expect(diff(discover(allWalk.files), scheduledKeys(SCHEDULE))).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  // 93-21 (D-12, D-16): channels whose TS shim went with the TS download queue. The Rust queue calls each op in process, and the
  // op's argument decode is generated from the channel's zod tuple, so the constant stays until the channel is retired on both
  // sides. A channel listed here must have no shim row.
  // Phase 98 plan 98-13 (2026-12-18): `RUST_GOG_CHANGE_PINNED_STATUS`, `RUST_GOG_EXTRA_INFO` and `RUST_GOG_LAUNCH_OPTIONS`, listed here by 98-12, are
  // retired (the channels are native; `game_native` calls the ops in process with hand-owned argument decodes in `inprocess_args.rs`).
  const SHIMLESS_CHANNELS: readonly string[] = [
    // 98.3-08: no shim left; the wire is on the orphan ledger until 98.3-15.
  ]

  it('every RUST_GOG_ channel has exactly one shim row or is listed as shimless, and every row names a real channel', () => {
    const channels = Object.keys(transport).filter((k) =>
      k.startsWith('RUST_GOG_')
    )
    // 28 less `RUST_GOG_DEFAULT_SAVE_PATHS` (92.3-11: the channel went native with `getDefaultSavePath`), `RUST_GOG_PROBE_SESSION` (92.3-19) and the
    // three native game channels (98-13), less `RUST_GOG_PRESENCE_SETTING_CHANGED` (98.1-05: the settings write calls the op in process).
    // 98.1-11 (2026-12-19): 22 -> 20, `RUST_GOG_ACHIEVEMENTS` and `RUST_GOG_PLAYTIME_GET` are retired (`runner_misc_native` calls the ops).
    // 98.1-14 (2026-12-19): 20 -> 19, `RUST_GOG_CHECK_OFFLINE_INSTALLER` is retired (`callTool` runs the op in process).
    // 98.2-04: 19 -> 18, `RUST_GOG_ACHIEVEMENTS_CLEAR` is retired (the native send calls the op in process).
    // 98.2-11: 18 -> 16, `gog_uninstall` and `gog_force_uninstall` are retired (`uninstall_native` and the launch hook call
    // them in process).
    // 98.2-13: 16 -> 13, `gog_executable`, `gog_product_api` and `gog_import` are retired (the import is native).
    // 98.2-16: 13 -> 12, `gog_refresh` is retired (the refresh is native).
    // 98.2-20: 12 -> 11, `gog_move_install` is retired (the move is native).
    // 98.2-22: 11 -> 10, `gog_list_updateable` is retired (the update check is native).
    // 98.2-23: 10 -> 9, `gog_clear_cache` is retired (Clear Cache is native).
    // 98.3-15 (2026-12-21): 9 -> 5, `gog_install`, `gog_update`, `gog_apply_mac_arch` and `gog_redist_queue_element` are retired.
    // 98.3-15 (2026-12-21): 5 -> 4, `gog_repair` is retired (the native repair channel runs it).
    expect(channels).toHaveLength(4)
    const rowChannels = SCHEDULE.filter((r) => r.shape === 'shim').map(
      (r) => r.channel
    )
    expect([...rowChannels, ...SHIMLESS_CHANNELS].sort()).toEqual(
      [...channels].sort()
    )
  })

  it('every row is scheduled by last caller (98 to 98.5): the router pair, the mirror, the router-called shims, the settings, cache and refresh fan-out; none is left for 92.3 or 93', () => {
    const byPhase = (phase: number): string[] =>
      SCHEDULE.filter((r) => r.deletedBy === phase)
        .map((r) => r.name)
        .sort()
    // 93-22 (D-16): the last two 93 rows, the progress and awaiting-user listeners, are deleted with their frames.
    expect(byPhase(93)).toEqual([])
    // 92.3-19: the last 92.3 row, `gogProbeSession`, is deleted with the TypeScript probe pass.
    expect(byPhase(92.3)).toEqual([])
    // 98-03 (2026-12-18): re-dated by last caller. 98 was left for the game-details channels 98-11 and 98-12 port.
    // Phase 98 plan 98-12 (2026-12-18): `gogExtraInfo`, `gogLaunchOptions` and `gogChangePinnedStatus` are deleted with the router members that
    // called them (their channels are native), so no row is dated 98 now.
    expect(byPhase(98)).toEqual([])
    expect(byPhase(98.1)).toEqual([])
    expect(byPhase(98.2)).toEqual([
      // 98.2-13: `gogImport`, `gogExecutable` and `gogProductApi` left with the TS import and its shortcuts add.
      // 98.2-23: `gogClearCache` left with the TS Clear Cache.
      // 98.2-22: `gogListUpdateable` left with the TS update check.
      'gogSyncSaves'
    ])
    // 98.3-10: `bestEffortTrackedKill` left with the router's stop().
    // 98.3-12: `registerGogMacArchVerdictListener` left with its frame.
    // 98.3-16: `gogInstallInfo` re-dated 98.5 (its caller is the router library); no row is dated 98.3.
    expect(byPhase(98.3)).toEqual([])
    expect(byPhase(98.4)).toEqual(['GogRouterGame', 'gogRefreshInstalled'])
    expect(byPhase(98.5)).toEqual([
      'GogLibraryMirror',
      'GogRouterLibrary',
      'gogInstallInfo',
      'gogLibrarySnapshot',
      'hydrateGogLibraryMirror',
      'registerGogLibraryChangedListener'
    ])
    expect([98, 98.1, 98.2, 98.3, 98.4, 98.5].flatMap(byPhase)).toHaveLength(
      SCHEDULE.length
    )
    // The 18 channel shims (22 less the three Phase 98 plan 98-12 deleted and the presence setting one 98.1-05 deleted), then the mirror, its pull and the frame listeners (92.1-06, the sign-in one deleted in 92.3-14), then the router pair (92.1-07), then the verdict hand-off listener (92.1-11).
    // 98.1-11 (2026-12-19): 18 -> 16, the achievements and playtime shims are deleted.
    // 98.1-14 (2026-12-19): 16 -> 15, the offline-installer check shim is deleted.
    // 98.2-04: 15 -> 14, the achievement cache clear shim is deleted.
    // 98.2-11: 14 -> 12, the uninstall and force-uninstall shims are deleted.
    // 98.2-13: 12 -> 9, the import, executable and product API shims are deleted.
    // 98.2-16 (2026-12-20): 9 -> 8, the refresh shim is deleted.
    // 98.2-20 (2026-12-20): 8 -> 7, the move shim is deleted.
    // 98.2-22 (2026-12-20): 7 -> 6, the update-list shim is deleted.
    // 98.2-23 (2026-12-20): 6 -> 5, the cache clear shim is deleted.
    // 98.3-08 (2026-12-21): 5 -> 4, the repair shim is deleted.
    // 98.3-12 (2026-12-21): the verdict hand-off listener is deleted, so the non-shim list is one shorter.
    expect(SCHEDULE.filter((r) => r.shape === 'shim')).toHaveLength(4)
    expect(
      SCHEDULE.filter((r) => r.shape !== 'shim')
        .map((r) => r.name)
        .sort()
    ).toEqual([
      'GogLibraryMirror',
      'GogRouterGame',
      'GogRouterLibrary',
      'hydrateGogLibraryMirror',
      'registerGogLibraryChangedListener'
    ])
  })

  it('the router pair is scheduled by last caller (98.4 game, 98.5 library) and the facade golden is kept past the TS it was recorded from', () => {
    for (const [name, deletedBy] of [
      ['GogRouterGame', 98.4],
      ['GogRouterLibrary', 98.5]
    ] as const) {
      const row = SCHEDULE.find((r) => r.name === name)
      expect({ name, shape: row?.shape, deletedBy: row?.deletedBy }).toEqual({
        name,
        shape: 'relocated',
        deletedBy
      })
    }
    expect(KEPT_FIXTURES).toEqual([
      'src-tauri/crates/gamelib-gog/tests/fixtures/golden/facade'
    ])
    for (const dir of KEPT_FIXTURES) {
      expect(existsSync(join(REPO_ROOT, dir, 'MANIFEST.json'))).toBe(true)
      // A kept golden is data: no schedule row lives in it, so no row's deletion takes it away.
      expect(SCHEDULE.filter((r) => r.file.startsWith(`${dir}/`))).toEqual([])
    }
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  it('every row has a known shape', () => {
    expect(shapeProblems(SCHEDULE)).toEqual([])
  })

  it('every shim row has the shape it claims and sends its row channel', () => {
    const calls = findRustCalls(allWalk.files, CHANNEL_PREFIXES)
    for (const row of SCHEDULE) {
      if (row.shape !== 'shim') continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: checkShimShape(
          source,
          row.name,
          { shape: 'shim' },
          CHANNEL_PREFIXES
        )
      }).toEqual({ row: row.name, problems: [] })
      const sent = calls.find((c) => c.path === row.file && c.fn === row.name)
      expect({ row: row.name, channel: sent?.constant }).toEqual({
        row: row.name,
        channel: row.channel
      })
    }
  })

  it('every relocated and view row exists and exports its name', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'relocated' && row.shape !== 'view') continue
      expect({ row: row.name, problems: structuralProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every listener row is a register* helper called by its wiring files', () => {
    for (const row of SCHEDULE) {
      expect({
        row: row.name,
        problems: wiringProblems(row, allWalk.files)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every row is scheduled for deletion in an allowed phase', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  it('the rows are called by exactly their listed callers (92.1-17: no allowance is left)', () => {
    expect(callerProblems(SCHEDULE, allWalk.files)).toEqual([])
  })
})

describe('gogShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_GOG_X, a) }'

  const makeTree = (
    files: Record<string, string>
  ): { dir: string; cleanup: () => void } => {
    const dir = mkdtempSync(join(tmpdir(), 'gog-shim-schedule-'))
    for (const [path, content] of Object.entries(files)) {
      mkdirSync(dirname(join(dir, path)), { recursive: true })
      writeFileSync(join(dir, path), content)
    }
    return {
      dir,
      cleanup: () => rmSync(dir, { recursive: true, force: true })
    }
  }

  const shimRow = (over: Partial<ScheduleRow> = {}): ScheduleRow => ({
    name: 'f',
    file: `${GOGRUST_DIR}/things.ts`,
    shape: 'shim',
    channel: 'RUST_GOG_X',
    callers: [],
    deletedBy: 98.4,
    ...over
  })

  describe('discovery set-equality', () => {
    it('with no rows and no gogrust directory the discovered set is empty and equals the schedule', () => {
      expect(diff(discover([]), scheduledKeys([]))).toEqual({
        unscheduled: [],
        orphaned: []
      })
      expect(
        diff(
          discover([planted('src/backend/a.ts', 'export const a = 1')]),
          scheduledKeys([])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
    })

    it('a planted unscheduled exported function in a temp gogrust directory fails set equality', () => {
      const { dir, cleanup } = makeTree({
        [`${GOGRUST_DIR}/things.ts`]: `${SHIM}\nexport const g = 1\nfunction hidden() {}\n`
      })
      try {
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [
            `${GOGRUST_DIR}/things.ts#f`,
            `${GOGRUST_DIR}/things.ts#g`
          ],
          orphaned: []
        })
      } finally {
        cleanup()
      }
    })

    it('a planted extra export beside the real shim has no row, and the real schedule reports it', () => {
      const extra = planted(
        LIBRARY_SHIM_FILE,
        `${SHIM}\nexport const stray = 1`
      )
      expect(
        diff(discover([extra]), scheduledKeys(SCHEDULE)).unscheduled
      ).toEqual([key(LIBRARY_SHIM_FILE, 'f'), key(LIBRARY_SHIM_FILE, 'stray')])
    })

    it('discovers exported values (functions, consts, classes) and never a type', () => {
      const file = planted(
        `${GOGRUST_DIR}/mixed.ts`,
        [
          'export function fn() {}',
          'export const value = 1',
          'export const arrow = () => 1',
          'export class Holder {}',
          'export type Alias = string',
          'export interface Shape { a: string }',
          'export { fn as renamed }',
          'export type { Alias as Other }',
          'const local = 1'
        ].join('\n')
      )
      expect(discover([file])).toEqual([
        `${GOGRUST_DIR}/mixed.ts#Holder`,
        `${GOGRUST_DIR}/mixed.ts#arrow`,
        `${GOGRUST_DIR}/mixed.ts#fn`,
        `${GOGRUST_DIR}/mixed.ts#renamed`,
        `${GOGRUST_DIR}/mixed.ts#value`
      ])
    })

    it('a row naming a missing export is orphaned', () => {
      const file = planted(`${GOGRUST_DIR}/things.ts`, SHIM)
      const rows = [shimRow(), shimRow({ name: 'gone', channel: 'RUST_GOG_Y' })]
      expect(diff(discover([file]), scheduledKeys(rows))).toEqual({
        unscheduled: [],
        orphaned: [`${GOGRUST_DIR}/things.ts#gone`]
      })
    })

    it('an outside call is discovered by the function holding it, for RUST_GOG_ but no other prefix', () => {
      const gog = planted(
        'src/backend/other/gog.ts',
        'export function useGog(deps) { return deps.requestRustInvoke(RUST_GOG_Z, []) }'
      )
      const arrow = planted(
        'src/backend/other/arrow.ts',
        'export const useArrow = (deps) => { deps.list.forEach(() => deps.requestRustInvoke(RUST_GOG_Z, [])) }'
      )
      const legendary = planted(
        'src/backend/other/legendary.ts',
        'export function useLegendary(deps) { return deps.requestRustInvoke(RUST_LEGENDARY_Z, []) }'
      )
      expect(discover([gog, arrow, legendary])).toEqual([
        'src/backend/other/arrow.ts#useArrow',
        'src/backend/other/gog.ts#useGog'
      ])
      expect(diff(discover([gog]), [])).toEqual({
        unscheduled: ['src/backend/other/gog.ts#useGog'],
        orphaned: []
      })
    })
  })

  describe('shim shape with the GOG channel prefix', () => {
    it('a planted shim passes as shape shim', () => {
      expect(
        checkShimShape(SHIM, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([])
    })

    it('a planted shim body with two requestRustInvoke calls fails checkShimShape', () => {
      const twice =
        'export async function f(deps, a) { await deps.requestRustInvoke(RUST_GOG_X, a); return deps.requestRustInvoke(RUST_GOG_Y, a) }'
      expect(
        checkShimShape(twice, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([expect.stringContaining('holds 2 requestRustInvoke calls')])
    })

    it('a planted call to a channel of another family fails', () => {
      const other =
        'export async function f(deps, a) { return deps.requestRustInvoke(RUST_LEGENDARY_X, a) }'
      expect(
        checkShimShape(other, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([
        expect.stringContaining(
          'the first argument must be a RUST_GOG_* constant'
        )
      ])
    })

    it('a planted shim that wraps its call in a fallback (a catch to TypeScript) fails', () => {
      const fallback =
        'export async function f(deps, a) { try { return await deps.requestRustInvoke(RUST_GOG_X, a) } catch { return runTs(a) } }'
      expect(
        checkShimShape(fallback, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).not.toEqual([])
    })

    it('a planted shim that grows logic before the call fails', () => {
      const logic =
        'export async function f(deps, a) { const b = a.map(String); return deps.requestRustInvoke(RUST_GOG_X, b) }'
      expect(
        checkShimShape(logic, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).not.toEqual([])
    })
  })

  describe('callers', () => {
    const FILE = `${GOGRUST_DIR}/things.ts`
    const row = (over: Partial<ScheduleRow> = {}): ScheduleRow =>
      shimRow({ callers: ['src/backend/a.ts'], ...over })
    const files = [
      planted(FILE, SHIM),
      planted(
        'src/backend/a.ts',
        "import { f } from 'backend/gogrust/things'\nf()"
      ),
      planted('src/backend/b.ts', "import { f } from './gogrust/things'\nf()"),
      planted(
        'src/backend/c.ts',
        "import { f } from 'backend/gogrust/things'\nexport const x = 1"
      )
    ]

    it('an importer no row lists fails, and a listed one passes', () => {
      expect(callerProblems([row()], files.slice(0, 2))).toEqual([])
      expect(callerProblems([row()], files.slice(0, 3))).toEqual([
        expect.stringContaining('src/backend/b.ts imports the file')
      ])
    })

    it('a listed caller that does not import the file, or imports it without calling the export, fails', () => {
      expect(
        callerProblems(
          [row({ callers: ['src/backend/d.ts'] })],
          files.slice(0, 1)
        )
      ).toEqual([
        expect.stringContaining(
          'listed caller src/backend/d.ts does not import'
        )
      ])
      expect(
        callerProblems(
          [row({ callers: ['src/backend/c.ts'] })],
          [files[0]!, files[3]!]
        )
      ).toEqual([expect.stringContaining('imports the file but never calls f')])
    })

    it('a caller a plan has not made real fails: there is no pending allowance (92.1-17)', () => {
      // A caller absent from the walk, and a caller that imports the shim but never calls it, both fail with no way to excuse them.
      expect(
        callerProblems(
          [row({ callers: ['src/backend/d.ts'] })],
          files.slice(0, 1)
        )
      ).toHaveLength(1)
      expect(
        callerProblems(
          [row({ callers: ['src/backend/c.ts'] })],
          [files[0]!, files[3]!]
        )
      ).toHaveLength(1)
    })

    it('a relocated row is reached by a caller that only names it (a type annotation), a shim row only by a call', () => {
      const klass = planted(
        'src/backend/k.ts',
        "import type { Thing } from 'backend/gogrust/things'\nexport const t: Thing = null as never"
      )
      const relocated = row({
        shape: 'relocated',
        name: 'Thing',
        callers: [klass.path]
      })
      expect(callerProblems([relocated], [files[0]!, klass])).toEqual([])
      expect(
        callerProblems([{ ...relocated, shape: 'shim' }], [files[0]!, klass])
      ).toEqual([expect.stringContaining('never calls Thing')])
    })
  })

  describe('listener rows', () => {
    const FILE = `${GOGRUST_DIR}/wire.ts`
    const listener = (over: Partial<ScheduleRow> = {}): ScheduleRow => ({
      name: 'registerX',
      file: FILE,
      shape: 'listener',
      callers: ['src/backend/h.ts'],
      wiring: ['src/backend/h.ts'],
      deletedBy: 98.4,
      ...over
    })
    const file = planted(FILE, 'export function registerX(ipc) { ipc.on("x") }')
    const caller = planted(
      'src/backend/h.ts',
      "import { registerX } from 'backend/gogrust/wire'\nregisterX(ipc)"
    )
    const idle = planted(
      'src/backend/i.ts',
      "import { registerX } from 'backend/gogrust/wire'"
    )

    it('a listener called by its wiring file passes', () => {
      expect(wiringProblems(listener(), [file, caller])).toEqual([])
    })

    it('a wiring file that is missing, does not import the file or never calls the helper fails', () => {
      expect(wiringProblems(listener(), [file])).toEqual([
        expect.stringContaining('is not a walked file')
      ])
      expect(
        wiringProblems(listener({ wiring: ['src/backend/z.ts'] }), [
          file,
          planted('src/backend/z.ts', 'export const z = 1')
        ])
      ).toEqual([expect.stringContaining('does not import')])
      expect(
        wiringProblems(listener({ wiring: ['src/backend/i.ts'] }), [file, idle])
      ).toEqual([expect.stringContaining('never calls the helper')])
      expect(
        wiringProblems(listener({ wiring: ['src/backend/i.ts'] }), [
          file,
          planted(
            'src/backend/i.ts',
            "import { registerX as r } from 'backend/gogrust/wire'\nr(ipc)"
          )
        ])
      ).toEqual([expect.stringContaining('never calls the helper')])
    })

    it('a listener that is not a register* helper or has no wiring, and wiring on another shape, fail', () => {
      expect(
        wiringProblems(listener({ name: 'other' }), [file, caller])
      ).toEqual([expect.stringContaining('is not a register* helper')])
      expect(wiringProblems(listener({ wiring: [] }), [file, caller])).toEqual([
        expect.stringContaining('lists no wiring')
      ])
      expect(
        wiringProblems(shimRow({ wiring: ['src/backend/h.ts'] }), [
          file,
          caller
        ])
      ).toEqual([expect.stringContaining('only a listener row has wiring')])
    })
  })

  describe('relocated and view rows', () => {
    const RELOCATED: ScheduleRow = {
      name: 'keep',
      file: `${GOGRUST_DIR}/keep.ts`,
      shape: 'relocated',
      callers: ['src/backend/a.ts'],
      deletedBy: 98.4
    }

    it('a row whose file exists and exports its name passes; a missing file or export fails', () => {
      const { dir, cleanup } = makeTree({
        [RELOCATED.file]: 'export function keep() { return 1 }'
      })
      try {
        expect(structuralProblems(RELOCATED, dir)).toEqual([])
        expect(structuralProblems({ ...RELOCATED, name: 'nope' }, dir)).toEqual(
          [expect.stringContaining("does not export 'nope'")]
        )
        expect(
          structuralProblems({ ...RELOCATED, file: 'src/backend/gone.ts' }, dir)
        ).toEqual([expect.stringContaining('does not exist')])
      } finally {
        cleanup()
      }
    })
  })

  describe('shape and deletedBy', () => {
    it('a shape outside the four fails', () => {
      expect(shapeProblems(SHAPES.map((s) => shimRow({ shape: s })))).toEqual(
        []
      )
      expect(shapeProblems([shimRow({ shape: 'adapter' as Shape })])).toEqual([
        expect.stringContaining("shape 'adapter' is unknown")
      ])
    })

    it('92.3 is allowed only while the ROADMAP declares it, and 92.1 and 87 never are', () => {
      const declared = withDeclaredSubphases(
        [92, 93, 98, 99],
        '### Phase 92.3: Amazon cut-over\n### Phase 92.1: GOG\n### Phase 91.3: not ours\n'
      )
      expect(declared.has(92.3)).toBe(true)
      expect(declared.has(91.3)).toBe(false)
      const undeclared = withDeclaredSubphases([92, 93, 98, 99], '')
      expect(
        deletedByProblems([shimRow({ deletedBy: 92.3 })], declared)
      ).toEqual([])
      expect(
        deletedByProblems([shimRow({ deletedBy: 92.3 })], undeclared)
      ).toHaveLength(1)
      for (const bad of [87, 92, 92.1, 100, 0, 93.5, Number.NaN]) {
        expect(
          deletedByProblems([shimRow({ deletedBy: bad })], declared)
        ).toHaveLength(1)
      }
      for (const good of [92.3, 93, 98, 99]) {
        expect(
          deletedByProblems([shimRow({ deletedBy: good })], declared)
        ).toEqual([])
      }
    })

    it('the real ROADMAP declares 92.3, the phase the probe-pass rows are scheduled for', () => {
      expect(ALLOWED_DELETED_BY.has(92.3)).toBe(true)
    })

    it('the real ROADMAP declares the five 98 sub-phases (98-03), so rows may be dated 98.1 to 98.5', () => {
      for (const sub of [98.1, 98.2, 98.3, 98.4, 98.5]) {
        expect(ALLOWED_DELETED_BY.has(sub)).toBe(true)
      }
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floors', () => {
    const { dir, cleanup } = makeTree({})
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      for (const [label, floor] of [
        ['gogShimSchedule src/backend files', BACKEND_FILES_FLOOR],
        ['gogShimSchedule gogrust files', GOGRUST_FILES_FLOOR]
      ] as const) {
        expect(() => assertAtOrAboveFloor(label, walk.count, floor)).toThrow(
          new RegExp(label.replace(/\//g, '\\/'))
        )
      }
      expect(() =>
        assertAtOrAboveFloor('gogShimSchedule rows', 0, SCHEDULE_ROWS_FLOOR)
      ).toThrow(/gogShimSchedule rows/)
    } finally {
      cleanup()
    }
  })
})
