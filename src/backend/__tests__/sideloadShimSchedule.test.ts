/**
 * The Phase 92.3 sideload survivor schedule (92.3-06; D-12, D-21).
 *
 * Once the sideload stop and uninstall run in Rust, the TypeScript that reaches them survives only as a scheduled shape with a deletion
 * phase. This test lists every survivor, so one cannot exist unscheduled and cannot outlive its row. It is the `gogShimSchedule.test.ts`
 * shape (reusing the 86 and 87 scans in `infoPortGate`), with the row shapes sideload needs:
 *
 * - shim: one returned typed `requestRustInvoke(RUST_SIDELOAD_*` call whose arguments are built from the shim's parameters (the 86 shape
 *   rule, `checkShimShape`). `deletedBy` is the 98 sub-phase that deletes the router member calling it (98-03, 2026-12-18: `uninstall` is
 *   98.2, `stop` is 98.3 because the kill channel reaches it, D-13): the shims' only callers are the thin sideload router (92.3-09).
 * - relocated: the thin router pair (92.3-09), checked by file, export and callers; 98.4 deletes it (its last callers are `protocol.ts` and the quit handler's `gameTitle`, both 98.4).
 * - view: the read-only `sideloadedStore` view the router reads the library through (Decision F), checked as a relocated row is; the
 *   `sideloadedStore` cell moves with it (92.3-20; the mirror itself is 98.5, 98-02).
 *
 * Discovery, in both directions against the schedule (by file and name): every exported value binding (a function or a const, never a
 * type) under `src/backend/sideloadrust/` and under the router directory, and every function outside it holding a
 * `requestRustInvoke(RUST_SIDELOAD_*` call. The planted fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Callers. A row lists the non-test files that call its export. The check is two-way: every file that imports a row's file must be
 * listed by some row of that file, and every listed caller must import the file and call the export (a class or view row is also
 * satisfied by a caller that names it outside its import). There is no allowance (`PENDING_CALLERS`): the router pair (92.3-09) is the
 * caller of every shim and lists itself on the rows it calls; `SideloadRouterLibrary` lists `storeManagers/index.ts`, which constructs it (92.3-12).
 *
 * Floors: the walk reads the non-test .ts/.tsx files under src/backend (389 measured on 2026-12-15, 97.3-16, as `gogShimSchedule` has
 * it; the floor sits at that number so later deletions cannot trip it; never lower it), the `sideloadrust/` directory and the schedule.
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
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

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
// 5 -> 4 at 98.2-11 (2026-12-19): the uninstall shim row is deleted; measured 4.
// 98.3-10 (2026-12-21): 4 -> 3, the stop shim row is deleted; measured 3.
const SCHEDULE_ROWS_FLOOR = 3
const SIDELOADRUST_DIR = 'src/backend/sideloadrust'
const CHANNEL_PREFIXES = ['RUST_SIDELOAD_'] as const
const LIBRARY_SHIM_FILE = `${SIDELOADRUST_DIR}/libraryShims.ts`
const ROUTER_DIR = 'src/backend/storeManagers/sideload/router'
const ROUTER_GAME_FILE = `${ROUTER_DIR}/sideloadRouterGame.ts`
const ROUTER_LIBRARY_FILE = `${ROUTER_DIR}/sideloadRouterLibrary.ts`
const STORE_MANAGERS_INDEX_FILE = 'src/backend/storeManagers/index.ts'
// 92.3-16: `library.sideload` in the services types is now `SideloadRouterLibrary`.
const SERVICES_TYPES_FILE = 'src/backend/services/types.ts'
const VIEW_FILE = `${ROUTER_DIR}/sideloadedStoreView.ts`

/** Directories outside `sideloadrust/` whose every exported value the schedule must list (the router pair and the view, 92.3-09). */
const SURVIVOR_DIRS: readonly string[] = [ROUTER_DIR]

/** The phases a row may be deleted by: 98 and 99, plus every `92.N` and `98.N` the ROADMAP declares. */
export const ALLOWED_DELETED_BY: ReadonlySet<number> = withDeclaredSubphases(
  [92, 93, 98, 99],
  roadmapText()
)

/** The phase that creates these rows: a row cannot be deleted by it or by an earlier one. */
const LAST_CREATING_PHASE = 92.3

type Shape = 'shim' | 'relocated' | 'view'
const SHAPES: readonly Shape[] = ['shim', 'relocated', 'view']

interface ScheduleRow {
  /** The exported name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  shape: Shape
  /** Shims: the `RUST_SIDELOAD_*` constant its one typed call sends. */
  channel?: string
  /** Repo-relative non-test files that call this export. */
  callers: readonly string[]
  /** The phase that deletes this row, one of `ALLOWED_DELETED_BY`. */
  deletedBy: number
}

/**
 * One router-called shim row, kept for the planted fixtures: the schedule's own last shim row went with `stop` (98.3-10).
 */
const routerShim = (
  name: string,
  channel: string,
  callers: readonly string[] = [],
  deletedBy = 98.3
): ScheduleRow => ({
  name,
  file: LIBRARY_SHIM_FILE,
  shape: 'shim',
  channel,
  callers,
  deletedBy
})

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file, name, shape, callers and (a shim) channel.
 * The router (92.3-09) adds its own file to the `callers` of the rows it calls.
 */
export const SCHEDULE: readonly ScheduleRow[] = [
  // 98.3-10 (2026-12-21): the `sideloadStop` row is deleted with `sideloadrust/` (the native `kill` channel runs the op in
  // process); the wire is on the orphan ledger until 98.3-15.
  // 92.3-09 (D-21, Decision F): the thin router pair and the read-only `sideloadedStore` view. 92.3-12 constructs `SideloadRouterLibrary` in
  // `createStoreManagers` (`storeManagers/index.ts`) and `SideloadRouterGame` is built by its `getGame`. 98-03: the pair and the view go in 98.4,
  // the largest sub-phase among the functions that reach them (`protocol.ts` deep-link lookups and the quit handler's `gameTitle` read
  // `getGame(...).getGameInfo()`; the earlier members go before: uninstall 98.2, stop 98.3); the view reads the `sideloadedStore` mirror, which
  // goes after it (98.5).
  {
    name: 'SideloadRouterGame',
    file: ROUTER_GAME_FILE,
    shape: 'relocated',
    callers: [ROUTER_LIBRARY_FILE],
    deletedBy: 98.4
  },
  {
    name: 'SideloadRouterLibrary',
    file: ROUTER_LIBRARY_FILE,
    shape: 'relocated',
    callers: [STORE_MANAGERS_INDEX_FILE, SERVICES_TYPES_FILE],
    deletedBy: 98.4
  },
  {
    name: 'sideloadedStoreView',
    file: VIEW_FILE,
    shape: 'view',
    callers: [ROUTER_GAME_FILE, ROUTER_LIBRARY_FILE],
    deletedBy: 98.4
  }
]

/** The shim rows alone: the rows the planted shim fixtures are compared against. */
const SHIM_ROWS: readonly ScheduleRow[] = SCHEDULE.filter(
  (r) => r.shape === 'shim'
)

const key = (file: string, name: string): string => `${file}#${name}`

const inShimDir = (path: string): boolean =>
  path.startsWith(`${SIDELOADRUST_DIR}/`)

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

/** Whether a caller reaches the row's export: a shim or a view must be called; a class row may be only named. */
const reachesName = (code: string, row: ScheduleRow): boolean =>
  callsName(code, row.name) ||
  (row.shape === 'relocated' && namesName(code, row.name))

/**
 * Why the rows' `callers` are not the callers of their export, in either direction:
 * - a non-test file that imports a row's file but is listed by no row of that file;
 * - a listed caller that does not import the file, or imports it without reaching the export (a relocated row: without naming it).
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

describe('sideloadShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree and the schedule', () => {
    assertAtOrAboveFloor(
      'sideloadShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'sideloadShimSchedule rows',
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

  // 98.3-10: no shim left; 98.3-15 retired the wire.
  const SHIMLESS_CHANNELS: readonly string[] = []

  it('every RUST_SIDELOAD_ channel has exactly one shim row or is listed as shimless, and every row names a real channel', () => {
    const channels = Object.keys(transport).filter((k) =>
      k.startsWith('RUST_SIDELOAD_')
    )
    // 98.2-11: 2 -> 1, `sideload_uninstall` is retired (`uninstall_native` calls the op in process).
    // 98.3-15 (2026-12-21): 1 -> 0, `sideload_stop` is retired (the native kill channel runs it); no sideload wire is left.
    expect(channels).toHaveLength(0)
    const rowChannels = SHIM_ROWS.map((r) => r.channel)
    expect([...rowChannels, ...SHIMLESS_CHANNELS].sort()).toEqual(
      [...channels].sort()
    )
  })

  it('the router pair and the view are scheduled by last caller (98.4), and no shim is left', () => {
    expect(
      SCHEDULE.filter((r) => r.deletedBy === 98.4)
        .map((r) => r.name)
        .sort()
    ).toEqual([
      'SideloadRouterGame',
      'SideloadRouterLibrary',
      'sideloadedStoreView'
    ])
    expect(
      SCHEDULE.filter((r) => r.deletedBy === 98.3).map((r) => r.name)
    ).toEqual([])
    expect(
      SCHEDULE.filter((r) => r.deletedBy === 98.2).map((r) => r.name)
    ).toEqual([])
    expect(SCHEDULE.some((r) => r.deletedBy === 98)).toBe(false)
    expect(
      SCHEDULE.filter((r) => r.shape !== 'shim')
        .map((r) => `${r.shape}:${r.name}`)
        .sort()
    ).toEqual([
      'relocated:SideloadRouterGame',
      'relocated:SideloadRouterLibrary',
      'view:sideloadedStoreView'
    ])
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
    for (const row of SHIM_ROWS) {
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
      if (row.shape === 'shim') continue
      expect({ row: row.name, problems: structuralProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every row is scheduled for deletion in an allowed phase', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  it('the rows are called by exactly their listed callers (no allowance)', () => {
    expect(callerProblems(SCHEDULE, allWalk.files)).toEqual([])
  })
})

describe('sideloadShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function sideloadStop(deps, a) { return deps.requestRustInvoke(RUST_SIDELOAD_STOP, [a]) }'
  const PLANTED_ROWS: readonly ScheduleRow[] = [
    routerShim('sideloadStop', 'RUST_SIDELOAD_STOP', [ROUTER_GAME_FILE])
  ]

  it('a shim that is not scheduled is found, and a row whose export is missing is orphaned', () => {
    const files = [
      planted(LIBRARY_SHIM_FILE, SHIM),
      planted(
        `${SIDELOADRUST_DIR}/extra.ts`,
        'export function other() { return 1 }'
      )
    ]
    const found = discover(files)
    expect(found).toEqual([
      key(`${SIDELOADRUST_DIR}/extra.ts`, 'other'),
      key(LIBRARY_SHIM_FILE, 'sideloadStop')
    ])
    const rows = [
      ...PLANTED_ROWS,
      routerShim('sideloadGone', 'RUST_SIDELOAD_STOP', [ROUTER_GAME_FILE])
    ]
    expect(diff(found, scheduledKeys(rows))).toEqual({
      unscheduled: [key(`${SIDELOADRUST_DIR}/extra.ts`, 'other')],
      orphaned: [key(LIBRARY_SHIM_FILE, 'sideloadGone')]
    })
  })

  it('a function outside the directory that sends a sideload channel is a survivor', () => {
    const files = [
      planted(
        'src/backend/x/stray.ts',
        'export async function strayStop(deps) { return deps.requestRustInvoke(RUST_SIDELOAD_STOP, ["a"]) }'
      )
    ]
    expect(discover(files)).toEqual([
      key('src/backend/x/stray.ts', 'strayStop')
    ])
  })

  it('a caller that imports the shim file but is listed by no row is found, and a listed caller that never calls it is too', () => {
    const importer = planted(
      'src/backend/storeManagers/sideload/router.ts',
      "import { sideloadStop } from 'backend/sideloadrust/libraryShims'\nexport const x = () => sideloadStop(d, 'a')"
    )
    const files = [planted(LIBRARY_SHIM_FILE, SHIM), importer]
    expect(
      callerProblems(
        PLANTED_ROWS.map((r) => ({ ...r, callers: [] })),
        files
      )
    ).toEqual([
      `${LIBRARY_SHIM_FILE}: ${importer.path} imports the file but no row lists it as a caller`
    ])
    const listed: ScheduleRow[] = [
      routerShim('sideloadStop', 'RUST_SIDELOAD_STOP', [importer.path]),
      routerShim('sideloadGone', 'RUST_SIDELOAD_STOP', [importer.path])
    ]
    expect(callerProblems(listed, files)).toEqual([
      `${key(LIBRARY_SHIM_FILE, 'sideloadGone')}: listed caller ${importer.path} imports the file but never calls sideloadGone`
    ])
    expect(callerProblems(listed, [planted(LIBRARY_SHIM_FILE, SHIM)])).toEqual(
      listed.map(
        (row) =>
          `${key(LIBRARY_SHIM_FILE, row.name)}: listed caller ${importer.path} does not import the file`
      )
    )
  })

  it('a shim with a second statement, and one that sends another store channel, fail the shape rule', () => {
    const two =
      'export async function sideloadStop(deps, a) { log(a); return deps.requestRustInvoke(RUST_SIDELOAD_STOP, [a]) }'
    expect(
      checkShimShape(two, 'sideloadStop', { shape: 'shim' }, CHANNEL_PREFIXES)
        .length
    ).toBeGreaterThan(0)
    const other =
      'export async function sideloadStop(deps, a) { return deps.requestRustInvoke(RUST_GOG_STOP, [a]) }'
    expect(
      checkShimShape(other, 'sideloadStop', { shape: 'shim' }, CHANNEL_PREFIXES)
        .length
    ).toBeGreaterThan(0)
  })

  it('a deletion phase at or before the creating phase, or one no ROADMAP declares, is refused', () => {
    expect(
      deletedByProblems([{ ...routerShim('a', 'X'), deletedBy: 92.3 }]).length
    ).toBe(1)
    expect(
      deletedByProblems([{ ...routerShim('a', 'X'), deletedBy: 12 }]).length
    ).toBe(1)
    expect(deletedByProblems([routerShim('a', 'X')])).toEqual([])
  })

  it('a relocated or view row whose file or export is missing is refused, and a reaching caller of a view must call it', () => {
    const dir = mkdtempSync(join(tmpdir(), 'sideload-shim-schedule-'))
    try {
      writeFileSync(join(dir, 'a.ts'), 'export const real = 1\n')
      const row = (name: string, file: string): ScheduleRow => ({
        name,
        file,
        shape: 'view',
        callers: [],
        deletedBy: 98.4
      })
      expect(structuralProblems(row('real', 'a.ts'), dir)).toEqual([])
      expect(structuralProblems(row('gone', 'a.ts'), dir)).toEqual([
        "gone (view): a.ts does not export 'gone'"
      ])
      expect(structuralProblems(row('real', 'b.ts'), dir)).toEqual([
        'real (view): file b.ts does not exist'
      ])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
    const view = SCHEDULE.find((r) => r.shape === 'view')
    expect(
      view && reachesName('const v = x as sideloadedStoreView', view)
    ).toBe(false)
    expect(view && reachesName('const v = sideloadedStoreView(d)', view)).toBe(
      true
    )
  })

  it('self-test: an empty walk fails the schedule floors', () => {
    expect(() =>
      assertAtOrAboveFloor('empty', 0, BACKEND_FILES_FLOOR)
    ).toThrow()
  })
})
