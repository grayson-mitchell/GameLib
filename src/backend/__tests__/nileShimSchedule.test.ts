/**
 * The Phase 92.3 Amazon survivor schedule (92.3-07; D-12, D-14, D-20, D-21).
 *
 * Once the Amazon library and game ops run in Rust, the TypeScript that reaches them survives only as a scheduled shape with a deletion
 * phase. This test lists every survivor, so one cannot exist unscheduled and cannot outlive its row. It is the `gogShimSchedule.test.ts`
 * shape (reusing the 86 and 87 scans in `infoPortGate`), with the row shapes the nile files need:
 *
 * - shim: one returned typed `requestRustInvoke(RUST_NILE_*` call whose arguments are built from the shim's parameters (the 86 shape
 *   rule, `checkShimShape`). `deletedBy` is the phase of the shim's last caller: 93 for the download manager's two (D-12). 98-03
 *   (2026-12-18): the router pair's shims and the mirror's pull carry the 98 sub-phase that deletes the function reaching them, the
 *   largest among their callers (98.2 uninstall, import, move, refresh and update checks; 98.3 stop, repair and the macArch install-info
 *   read; 98.4 the router pair; 98.5 the mirror; 98 for the game-details channels, 98-11 and 98-12).
 * - relocated: a TS module scheduled with a deletion phase, checked by file, export and callers.
 * - listener: an exported `register*` helper that installs one frame listener; `wiring` lists the repo-relative files that call it,
 *   each of which must import the file and call the helper.
 *
 * Discovery, in both directions against the schedule (by file and name): every exported value binding (a function or a const, never a
 * type) under `src/backend/nilerust/` and under each directory in `SURVIVOR_DIRS`, and every function outside those holding a
 * `requestRustInvoke(RUST_NILE_*` call. The planted fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Callers. A row lists the non-test files that call its export. The check is two-way: every file that imports a row's file must be
 * listed by some row of that file, and every listed caller must import the file and call the export (a class row is also satisfied by a
 * caller that names it outside its import). The router pair (92.3-09) is the caller of every shim except the mirror's pull;
 * `NileRouterLibrary` lists `storeManagers/index.ts`, which constructs it (92.3-12). There is no `PENDING_CALLERS` allowance, the one 92.1-17 deleted.
 *
 * Floors: the walk reads the non-test .ts/.tsx files under src/backend (389 at the 97.3-16 floor; never lower it), the `nilerust/`
 * directory and the schedule itself.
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
import {
  roadmapText,
  withDeclaredSubphases
} from 'backend/testUtils/roadmapPhases'
import * as transport from 'common/types/sidecarTransport'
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
// 3 -> 2 at Phase 93 plan 93-21 (2026-12-17): the plan deleted this directory's `flows.ts`; measured 2.
// 2 -> 1 at Phase 93 plan 93-22 (2026-12-17): `progressFrames.ts` is deleted; measured 1.
const NILERUST_FILES_FLOOR = 1
// 24 -> 22 at Phase 93 plan 93-21 (2026-12-17): the install and update shim rows went with the TS download queue.
// 22 -> 20 at Phase 93 plan 93-22 (2026-12-17): the two bus listener rows are deleted with their frames.
// 20 -> 18 at Phase 98 plan 98-12 (2026-12-18): `nileChangeInstallPath` and `nileChangeVersionPinnedStatus` are deleted with their router members; measured 18.
// 18 -> 16 at 98.2-11 (2026-12-19): the two uninstall shim rows are deleted; measured 16.
// 98.2-13 (2026-12-19): 16 -> 15, the `nileImport` row is deleted with its shim.
// 98.2-16 (2026-12-20): 15 -> 14, the `nileRefresh` row is deleted with its shim.
// 98.2-20 (2026-12-20): 14 -> 13, the move shim row is deleted; measured 13.
// 98.2-22 (2026-12-20): 13 -> 12, the update-list shim row is deleted; measured 12.
// 98.3-08 (2026-12-21): 12 -> 11, the `nileRepair` row is deleted with its shim; measured 11.
// 98.3-10 (2026-12-21): 11 -> 9, the two stop shim rows are deleted with their shims; measured 9.
const SCHEDULE_ROWS_FLOOR = 9
const NILERUST_DIR = 'src/backend/nilerust'
const CHANNEL_PREFIXES = ['RUST_NILE_'] as const
const LIBRARY_SHIM_FILE = `${NILERUST_DIR}/libraryShims.ts`
const BOOTSTRAP_FILE = 'src/backend/sidecar/bootstrap.ts'
const HANDLERS_FILE = 'src/backend/sidecar/handlers.ts'
const STORE_MANAGERS_INDEX_FILE = 'src/backend/storeManagers/index.ts'
const SERVICES_TYPES_FILE = 'src/backend/services/types.ts'
const NILE_RUNTIME_FILE = 'src/backend/storeManagers/nile/nileRuntime.ts'
const MIRROR_DIR = 'src/backend/storeManagers/nile/mirror'
const MIRROR_FILE = `${MIRROR_DIR}/NileLibraryMirror.ts`
const MIRROR_FRAMES_FILE = `${MIRROR_DIR}/oneWayFrames.ts`
const ROUTER_DIR = 'src/backend/storeManagers/nile/router'
const ROUTER_GAME_FILE = `${ROUTER_DIR}/nileRouterGame.ts`
const ROUTER_LIBRARY_FILE = `${ROUTER_DIR}/nileRouterLibrary.ts`

/** Directories outside `nilerust/` whose every exported value the schedule must list (the mirror and its listeners, 92.3-07; the router pair, 92.3-09). */
const SURVIVOR_DIRS: readonly string[] = [MIRROR_DIR, ROUTER_DIR]

/**
 * The phases a row may be deleted by. 92.3 creates every row, so none can be deleted by it or by an earlier phase: 93 (the download
 * manager), 98 (the router pair and the cross-runner fan-out) with every `98.N` the ROADMAP declares (98-03), and 99. Only the 98
 * sub-phases come from the ROADMAP, so `93.N` and the 92.x phases stay refused.
 */
export const ALLOWED_DELETED_BY: ReadonlySet<number> = new Set([
  93,
  ...withDeclaredSubphases([98], roadmapText()),
  99
])

/** The phase that creates the rows: a row cannot be deleted by it or by an earlier one. */
const LAST_CREATING_PHASE = 92.3

type Shape = 'shim' | 'relocated' | 'listener'
const SHAPES: readonly Shape[] = ['shim', 'relocated', 'listener']

interface ScheduleRow {
  /** The exported name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  shape: Shape
  /** Shims: the `RUST_NILE_*` constant its one typed call sends. */
  channel?: string
  /** Listeners: the repo-relative files that call `name` (each imports `file` and calls the helper). */
  wiring?: readonly string[]
  /** Repo-relative non-test files that call this export. */
  callers: readonly string[]
  /** The phase that deletes this row, one of `ALLOWED_DELETED_BY`. */
  deletedBy: number
}

/**
 * One router-called library or game shim row. Its only callers are the thin nile router pair (92.3-09: `NileRouterGame` for the game
 * ops, `NileRouterLibrary` for the library ops). 98-03 (2026-12-18): the row goes with the sub-phase that deletes the function reaching the
 * router member (`deletedBy`); 98 is a game-details channel Phase 98 ports (98-12: changeInstallPath and changeVersionPinnedStatus).
 */
const routerShim = (
  name: string,
  channel: string,
  callers: readonly string[],
  deletedBy: number
): ScheduleRow => ({
  name,
  file: LIBRARY_SHIM_FILE,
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
  // D-12: the typed download-manager hand-off. 92.3-09's router game reaches them from `install` and `update`; 93 deletes them with the
  // TypeScript download manager.
  // 92.3-07 (D-14): the mirror's boot pull, deleted with the mirror. 98-03: the pull is boot wiring for a mirror, so 98.5.
  routerShim(
    'nileLibrarySnapshot',
    'RUST_NILE_LIBRARY_SNAPSHOT',
    [BOOTSTRAP_FILE],
    98.5
  ),
  // 98.2-13 (2026-12-19): the `nileImport` row is deleted with its shim (the import is Rust).
  routerShim(
    'nileInstallInfo',
    'RUST_NILE_INSTALL_INFO',
    [ROUTER_LIBRARY_FILE],
    // 98.3-16 (2026-12-21): 98.3 -> 98.5. `NileRouterLibrary.getInstallInfo` still calls it, reached from the sidecar's
    // install-info handler; the router library goes with the sidecar (98.5).
    98.5
  ),
  routerShim(
    'nileInstallState',
    'RUST_NILE_INSTALL_STATE',
    [ROUTER_LIBRARY_FILE],
    98.4
  ),
  // 92.3-19: the three sign-in read shims 92.3-15 added ahead of a caller (`nileIsLoggedIn`, `nileProbeSession`, `nileUserData`) are
  // deleted with their channels: the sign-in owner calls the crate in process and nothing in TypeScript ever called them.
  // 98.2-22 (2026-12-20): the `nileListUpdates` row is deleted with its shim (the update check is Rust).
  // 98.2-16 (2026-12-20): the `nileRefresh` row is deleted with its shim (the refresh is Rust).
  routerShim(
    'nileRefreshInstalled',
    'RUST_NILE_REFRESH_INSTALLED',
    [ROUTER_LIBRARY_FILE],
    98.4
  ),
  // 98.3-08 (2026-12-21): the `nileRepair` row is deleted with its shim (Verify is the native `repair` channel).
  // 98.3-10 (2026-12-21): the `nileStop` and `nileStopGame` rows are deleted with their shims (the native `kill` channel runs
  // both ops in process); the wires are on the orphan ledger until 98.3-15.
  // 92.3-09 (D-21): the thin router pair over the shims and the mirror. 92.3-12 constructs `NileRouterLibrary` in `createStoreManagers`
  // (`storeManagers/index.ts`) and `NileRouterGame` is built by its `getGame`. 98-03: both go in 98.4, the largest sub-phase among the
  // functions that reach them (`protocol.ts` deep-link lookups, the quit handler's `gameTitle`); the mirror they read goes after them (98.5).
  {
    name: 'NileRouterGame',
    file: ROUTER_GAME_FILE,
    shape: 'relocated',
    callers: [ROUTER_LIBRARY_FILE],
    deletedBy: 98.4
  },
  {
    name: 'NileRouterLibrary',
    file: ROUTER_LIBRARY_FILE,
    shape: 'relocated',
    // 92.3-18: `StoreManagers.library.nile` is typed as the router (the TypeScript `NileLibraryManager` it replaced is deleted).
    callers: [STORE_MANAGERS_INDEX_FILE, SERVICES_TYPES_FILE],
    deletedBy: 98.4
  },
  // 92.3-07 (D-14): the read-only library mirror and its bounded boot pull. Their last readers are the router pair's members, which go
  // in 98.4 (98-03); the mirror and its pull are 98.5 (a mirror and the boot wiring that feeds it, as 98-02 dated the other mirrors).
  // `nileRuntime.ts` builds the mirror; `bootstrap.ts` runs the pull.
  {
    name: 'NileLibraryMirror',
    file: MIRROR_FILE,
    shape: 'relocated',
    callers: [NILE_RUNTIME_FILE],
    deletedBy: 98.5
  },
  {
    name: 'hydrateNileLibraryMirror',
    file: MIRROR_FILE,
    shape: 'relocated',
    callers: [BOOTSTRAP_FILE],
    deletedBy: 98.5
  },
  // 92.3-07: the frame listener that is left. It goes with the mirror (98.5, 98-03); the progress and awaiting-user ones were deleted in
  // 93-22 with their frames (the stall watchdog is Rust, D-12, D-16). There is no sign-in listener (Decision B): the shell's sign-in
  // owner consumes `nileSignInChanged`.
  {
    name: 'registerNileLibraryChangedListener',
    file: MIRROR_FRAMES_FILE,
    shape: 'listener',
    wiring: [HANDLERS_FILE],
    callers: [HANDLERS_FILE],
    deletedBy: 98.5
  }
]

const key = (file: string, name: string): string => `${file}#${name}`

const inShimDir = (path: string): boolean => path.startsWith(`${NILERUST_DIR}/`)

const inSurvivorDir = (path: string): boolean =>
  SURVIVOR_DIRS.some((dir) => path.startsWith(`${dir}/`))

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

/** True when `code` holds a call of `name` (an import of it is not one). */
const callsName = (code: string, name: string): boolean =>
  new RegExp(`\\b${name}\\s*\\(`).test(code)

/** True when `code` names `name` outside its import statements (a type annotation or a `new` counts). */
const namesName = (code: string, name: string): boolean =>
  new RegExp(`\\b${name}\\b`).test(
    code.replace(/import\s[^;]*?from\s*['"][^'"]*['"]/g, '')
  )

/** Whether a caller reaches the row's export: a shim or listener must be called; a class row may be only named. */
const reachesName = (code: string, row: ScheduleRow): boolean =>
  callsName(code, row.name) ||
  (row.shape === 'relocated' && namesName(code, row.name))

/**
 * Why the rows' `callers` are not the callers of their export, in either direction:
 * - a non-test file that imports a row's file but is listed by no row of that file;
 * - a listed caller that does not import the file, or imports it without calling the export (a relocated row: without naming it).
 */
function callerProblems(
  schedule: readonly ScheduleRow[],
  files: readonly StrippedFile[]
): string[] {
  const problems: string[] = []
  for (const file of new Set(schedule.map((r) => r.file))) {
    const rows = schedule.filter((r) => r.file === file)
    const listed = new Set(rows.flatMap((r) => r.callers))
    const importers = findImporters(files, file)
    for (const importer of [...importers].sort()) {
      if (!listed.has(importer)) {
        problems.push(
          `${file}: ${importer} imports the file but no row lists it as a caller`
        )
      }
    }
    for (const row of rows) {
      for (const caller of row.callers) {
        const source = files.find((f) => f.path === caller)
        if (!importers.includes(caller)) {
          problems.push(
            `${key(file, row.name)}: listed caller ${caller} does not import the file`
          )
        } else if (!reachesName(source?.code ?? '', row)) {
          problems.push(
            `${key(file, row.name)}: listed caller ${caller} imports the file but never ${row.shape === 'relocated' ? 'names' : 'calls'} ${row.name}`
          )
        }
      }
    }
  }
  return problems
}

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

/** Why a relocated row is unsound: its file must exist and export its name. */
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

describe('nileShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree, the nilerust directory and the schedule', () => {
    assertAtOrAboveFloor(
      'nileShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'nileShimSchedule nilerust files',
      allWalk.files.filter((f) => inShimDir(f.path)).length,
      NILERUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'nileShimSchedule rows',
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
  // Phase 98 plan 98-13 (2026-12-18): `RUST_NILE_CHANGE_INSTALL_PATH` and `RUST_NILE_CHANGE_VERSION_PINNED_STATUS`, listed here by 98-12, are retired
  // (the channels are native; `game_native` calls the ops in process with hand-owned argument decodes in `inprocess_args.rs`).
  const SHIMLESS_CHANNELS: readonly string[] = [
    // 98.3-08: no shim left; the wire is on the orphan ledger until 98.3-15.
    // 98.3-10: no shim left; both wires are on the orphan ledger until 98.3-15.
  ]

  it('every RUST_NILE_ channel has exactly one shim row or is listed as shimless, and every row names a real channel', () => {
    const channels = Object.keys(transport).filter((k) =>
      k.startsWith('RUST_NILE_')
    )
    // 20 less the three sign-in reads (92.3-19: no TypeScript caller, the sign-in owner calls the ops in process) and the two native
    // game channels (98-13).
    // 98.2-11: 15 -> 13, `nile_uninstall` and `nile_force_uninstall` are retired.
    // 98.2-13: 13 -> 12, `nile_import` is retired (the import is native).
    // 98.2-16: 12 -> 11, `nile_refresh` is retired (the refresh is native).
    // 98.2-20: 11 -> 10, `nile_move_install` is retired (the move is native).
    // 98.2-22 (2026-12-20): 10 -> 9, `nile_list_updates` is retired (the update check is native).
    // 98.3-15 (2026-12-21): 9 -> 7, `nile_install` and `nile_update` are retired (the queue runs them in process).
    // 98.3-15 (2026-12-21): 7 -> 4, `nile_repair`, `nile_stop` and `nile_stop_game` are retired (the native repair and kill channels run them).
    expect(channels).toHaveLength(4)
    const rowChannels = SCHEDULE.filter((r) => r.shape === 'shim').map(
      (r) => r.channel
    )
    expect([...rowChannels, ...SHIMLESS_CHANNELS].sort()).toEqual(
      [...channels].sort()
    )
  })

  it('every row is scheduled by last caller (98 to 98.5): the router pair, the mirror, the router-called shims and the library listener; none is left for 93', () => {
    const byPhase = (phase: number): string[] =>
      SCHEDULE.filter((r) => r.deletedBy === phase)
        .map((r) => r.name)
        .sort()
    // 93-22 (D-16): the last two 93 rows, the progress and awaiting-user listeners, are deleted with their frames.
    expect(byPhase(93)).toEqual([])
    // 98-03 (2026-12-18): re-dated by last caller. 98 was left for the two game-details channels 98-12 ports.
    // Phase 98 plan 98-12 (2026-12-18): `nileChangeInstallPath` and `nileChangeVersionPinnedStatus` are deleted with the router members that called
    // them (their channels are native), so no row is dated 98 now.
    expect(byPhase(98)).toEqual([])
    // 98.2-20 (2026-12-20): `nileMoveInstall` left with its shim (the move is Rust).
    // 98.2-22 (2026-12-20): `nileListUpdates` left with its shim, so no row is dated 98.2.
    expect(byPhase(98.2)).toEqual([])
    // 98.3-16: `nileInstallInfo` re-dated 98.5 (its caller is the router library); no row is dated 98.3.
    expect(byPhase(98.3)).toEqual([])
    expect(byPhase(98.4)).toEqual([
      'NileRouterGame',
      'NileRouterLibrary',
      'nileInstallState',
      'nileRefreshInstalled'
    ])
    expect(byPhase(98.5)).toEqual([
      'NileLibraryMirror',
      'hydrateNileLibraryMirror',
      'nileInstallInfo',
      'nileLibrarySnapshot',
      'registerNileLibraryChangedListener'
    ])
    expect([98, 98.2, 98.3, 98.4, 98.5].flatMap(byPhase)).toHaveLength(
      SCHEDULE.length
    )
    // 98.2-11: 13 -> 11, the uninstall and force-uninstall shims are deleted.
    // 98.2-13: 11 -> 10, the import shim is deleted.
    // 98.2-16 (2026-12-20): 10 -> 9, the refresh shim is deleted.
    // 98.2-20 (2026-12-20): 9 -> 8, the move shim is deleted.
    // 98.2-22 (2026-12-20): 8 -> 7, the update-list shim is deleted.
    // 98.3-08 (2026-12-21): 7 -> 6, the repair shim is deleted.
    // 98.3-10 (2026-12-21): 6 -> 4, the two stop shims are deleted.
    expect(SCHEDULE.filter((r) => r.shape === 'shim')).toHaveLength(4)
    expect(
      SCHEDULE.filter((r) => r.shape !== 'shim')
        .map((r) => r.name)
        .sort()
    ).toEqual([
      'NileLibraryMirror',
      'NileRouterGame',
      'NileRouterLibrary',
      'hydrateNileLibraryMirror',
      'registerNileLibraryChangedListener'
    ])
  })

  it('there is no sign-in listener or sign-in verdict code among the survivors (Decision B)', () => {
    expect(SCHEDULE.filter((r) => /SignIn/.test(r.name))).toEqual([])
    for (const f of allWalk.files) {
      if (f.path.startsWith(`${MIRROR_DIR}/`) || inShimDir(f.path)) {
        expect(f.code).not.toMatch(/nileSignInChanged|applySignInVerdict/)
      }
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

  it('every relocated row exists and exports its name', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'relocated') continue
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

  it('the rows are called by exactly their listed callers (every router shim lists the router file that calls it)', () => {
    expect(callerProblems(SCHEDULE, allWalk.files)).toEqual([])
  })
})

describe('nileShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_NILE_X, a) }'

  const makeTree = (
    files: Record<string, string>
  ): { dir: string; cleanup: () => void } => {
    const dir = mkdtempSync(join(tmpdir(), 'nile-shim-schedule-'))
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
    file: `${NILERUST_DIR}/things.ts`,
    shape: 'shim',
    channel: 'RUST_NILE_X',
    callers: [],
    deletedBy: 98.4,
    ...over
  })

  describe('discovery set-equality', () => {
    it('with no rows and no nilerust directory the discovered set is empty and equals the schedule', () => {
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

    it('a planted unscheduled exported function in a temp nilerust directory fails set equality', () => {
      const { dir, cleanup } = makeTree({
        [`${NILERUST_DIR}/things.ts`]: `${SHIM}\nexport const g = 1\nfunction hidden() {}\n`
      })
      try {
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [
            `${NILERUST_DIR}/things.ts#f`,
            `${NILERUST_DIR}/things.ts#g`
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

    it('a planted extra export in the mirror directory has no row', () => {
      const extra = planted(`${MIRROR_DIR}/extra.ts`, 'export const stray = 1')
      expect(
        diff(discover([extra]), scheduledKeys(SCHEDULE)).unscheduled
      ).toEqual([key(`${MIRROR_DIR}/extra.ts`, 'stray')])
    })

    it('a row naming a missing export is orphaned', () => {
      const file = planted(`${NILERUST_DIR}/things.ts`, SHIM)
      const rows = [
        shimRow(),
        shimRow({ name: 'gone', channel: 'RUST_NILE_Y' })
      ]
      expect(diff(discover([file]), scheduledKeys(rows))).toEqual({
        unscheduled: [],
        orphaned: [`${NILERUST_DIR}/things.ts#gone`]
      })
    })

    it('an outside call is discovered by the function holding it, for RUST_NILE_ but no other prefix', () => {
      const nile = planted(
        'src/backend/other/nile.ts',
        'export function useNile(deps) { return deps.requestRustInvoke(RUST_NILE_Z, []) }'
      )
      const gog = planted(
        'src/backend/other/gog.ts',
        'export function useGog(deps) { return deps.requestRustInvoke(RUST_GOG_Z, []) }'
      )
      expect(discover([nile, gog])).toEqual([
        'src/backend/other/nile.ts#useNile'
      ])
    })
  })

  describe('shim shape with the nile channel prefix', () => {
    it('a planted shim passes as shape shim', () => {
      expect(
        checkShimShape(SHIM, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([])
    })

    it('a planted shim body with two statements (two requestRustInvoke calls) fails checkShimShape', () => {
      const twice =
        'export async function f(deps, a) { await deps.requestRustInvoke(RUST_NILE_X, a); return deps.requestRustInvoke(RUST_NILE_Y, a) }'
      expect(
        checkShimShape(twice, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([expect.stringContaining('holds 2 requestRustInvoke calls')])
    })

    it('a planted shim that grows a statement before its call fails', () => {
      const logic =
        'export async function f(deps, a) { const b = a.map(String); return deps.requestRustInvoke(RUST_NILE_X, b) }'
      expect(
        checkShimShape(logic, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).not.toEqual([])
    })

    it('a planted call to a channel of another family fails', () => {
      const other =
        'export async function f(deps, a) { return deps.requestRustInvoke(RUST_GOG_X, a) }'
      expect(
        checkShimShape(other, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([
        expect.stringContaining(
          'the first argument must be a RUST_NILE_* constant'
        )
      ])
    })

    it('a planted shim that wraps its call in a fallback (a catch to TypeScript) fails', () => {
      const fallback =
        'export async function f(deps, a) { try { return await deps.requestRustInvoke(RUST_NILE_X, a) } catch { return runTs(a) } }'
      expect(
        checkShimShape(fallback, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).not.toEqual([])
    })
  })

  describe('callers', () => {
    const FILE = `${NILERUST_DIR}/things.ts`
    const row = (over: Partial<ScheduleRow> = {}): ScheduleRow =>
      shimRow({ callers: ['src/backend/a.ts'], ...over })
    const files = [
      planted(FILE, SHIM),
      planted(
        'src/backend/a.ts',
        "import { f } from 'backend/nilerust/things'\nf()"
      ),
      planted('src/backend/b.ts', "import { f } from './nilerust/things'\nf()"),
      planted(
        'src/backend/c.ts',
        "import { f } from 'backend/nilerust/things'\nexport const x = 1"
      )
    ]

    it('an unlisted importer fails, and a listed one passes', () => {
      expect(callerProblems([row()], files.slice(0, 2))).toEqual([])
      expect(callerProblems([row()], files.slice(0, 3))).toEqual([
        expect.stringContaining('src/backend/b.ts imports the file')
      ])
    })

    it('a row with no callers passes while nothing imports its file, and fails the moment something does', () => {
      expect(callerProblems([shimRow()], files.slice(0, 1))).toEqual([])
      expect(callerProblems([shimRow()], files.slice(0, 2))).toEqual([
        expect.stringContaining('src/backend/a.ts imports the file')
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

    it('a relocated row is reached by a caller that only names it, a shim row only by a call', () => {
      const klass = planted(
        'src/backend/k.ts',
        "import type { Thing } from 'backend/nilerust/things'\nexport const t: Thing = null as never"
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
    const FILE = `${NILERUST_DIR}/wire.ts`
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
      "import { registerX } from 'backend/nilerust/wire'\nregisterX(ipc)"
    )
    const idle = planted(
      'src/backend/i.ts',
      "import { registerX } from 'backend/nilerust/wire'"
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

  describe('relocated rows', () => {
    const RELOCATED: ScheduleRow = {
      name: 'keep',
      file: `${NILERUST_DIR}/keep.ts`,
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
    it('a shape outside the three fails', () => {
      expect(shapeProblems(SHAPES.map((s) => shimRow({ shape: s })))).toEqual(
        []
      )
      expect(shapeProblems([shimRow({ shape: 'adapter' as Shape })])).toEqual([
        expect.stringContaining("shape 'adapter' is unknown")
      ])
    })

    it('only 93, 98, the declared 98.N and 99 are allowed: never the creating phase or an earlier one', () => {
      for (const bad of [87, 92, 92.1, 92.3, 100, 0, 93.5, Number.NaN]) {
        expect(deletedByProblems([shimRow({ deletedBy: bad })])).toHaveLength(1)
      }
      for (const good of [93, 98, 98.1, 98.2, 98.3, 98.4, 98.5, 99]) {
        expect(deletedByProblems([shimRow({ deletedBy: good })])).toEqual([])
      }
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floors', () => {
    const { dir, cleanup } = makeTree({})
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      for (const [label, floor] of [
        ['nileShimSchedule src/backend files', BACKEND_FILES_FLOOR],
        ['nileShimSchedule nilerust files', NILERUST_FILES_FLOOR]
      ] as const) {
        expect(() => assertAtOrAboveFloor(label, walk.count, floor)).toThrow(
          new RegExp(label.replace(/\//g, '\\/'))
        )
      }
      expect(() =>
        assertAtOrAboveFloor('nileShimSchedule rows', 0, SCHEDULE_ROWS_FLOOR)
      ).toThrow(/nileShimSchedule rows/)
    } finally {
      cleanup()
    }
  })
})
