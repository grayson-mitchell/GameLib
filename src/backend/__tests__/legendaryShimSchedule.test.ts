/**
 * The Phase 91 survivor schedule (91-20; D-12, D-13).
 *
 * Once the Epic install and update run in Rust, the TypeScript that reaches them survives only as a scheduled shape
 * with a deletion phase. This test lists every survivor, so one cannot exist unscheduled and cannot outlive its row. It
 * is the `humbleShortcutsShimSchedule.test.ts` shape (reusing the 86 and 87 scans in `infoPortGate`) with its own row type,
 * so the shared gate file is not touched.
 *
 * - shim: one returned typed `requestRustInvoke(RUST_LEGENDARY_*` call whose arguments are built from the shim's
 *   parameters (the 86 shape rule, `checkShimShape`). Phase 93 deletes the shims with the TypeScript download manager.
 * - relocated: a TS module scheduled with a deletion phase, checked by file, export and callers.
 *
 * `wiring` lists `register*` helpers that only install `ipc.on` or `ipc.handle` listeners for a row, as `file#name`
 * (the listener lives beside the shims but in its own file). A helper is covered by being named in a row's wiring, and
 * the file must be imported by something that is not a test, so a listener nobody wires is a violation.
 *
 * Discovery, in both directions against the schedule (by file and name): every exported value binding (a function or a
 * const, never a type) under `src/backend/legendaryrust/`, and every function outside that directory holding a
 * `requestRustInvoke(RUST_LEGENDARY_*` call. The planted fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Still to come, recorded here so the schedule has room for them (91.1, D-20, D-22 to D-26): the thin legendary stub and
 * the read-only mirror (D-22, D-23), the settings merge (D-24), the sign-in handlers (D-25) and the `legendaryConfigStore`
 * mirror move (D-26). 91.1 adds a row to `SCHEDULE` for each survivor it leaves, in the same commit, and 91.1 is an allowed
 * `deletedBy`.
 *
 * Floor: the walk reads the non-test .ts/.tsx files under src/backend; the humble schedule measured 611 on 2026-11-22
 * (86-05). The floor sits well under that so later deletions cannot trip it; never lower it.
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
// 97.3-19: 389 -> 386 (three files deleted after 97.3-16; measured 386, anti-vacuity only).
const BACKEND_FILES_FLOOR = 386
const LEGENDARYRUST_DIR = 'src/backend/legendaryrust'
const CHANNEL_PREFIXES = ['RUST_LEGENDARY_'] as const
const FLOWS_FILE = `${LEGENDARYRUST_DIR}/flows.ts`
const PROGRESS_FILE = `${LEGENDARYRUST_DIR}/progressFrames.ts`
const AUTH_FILE = `${LEGENDARYRUST_DIR}/auth.ts`
const SAVE_FILE = `${LEGENDARYRUST_DIR}/saveShims.ts`
const CACHE_FILE = `${LEGENDARYRUST_DIR}/cacheShims.ts`
const MIRROR_FILE =
  'src/backend/storeManagers/legendary/mirror/LegendaryLibraryMirror.ts'
const LIBRARY_SHIM_FILE = `${LEGENDARYRUST_DIR}/libraryShims.ts`
const ROUTER_DIR = 'src/backend/storeManagers/legendary/router'
const ROUTER_GAME_FILE = `${ROUTER_DIR}/legendaryRouterGame.ts`
const ROUTER_LIBRARY_FILE = `${ROUTER_DIR}/legendaryRouterLibrary.ts`
/** The two router files, which import `libraryShims.ts` (the check is per file, so every row of it lists both). */
const LIBRARY_SHIM_CALLERS = [ROUTER_GAME_FILE, ROUTER_LIBRARY_FILE] as const
/** The files that import `auth.ts` (the check is per file, so every row of it lists all three): each calls its own shim. */
const AUTH_CALLERS = [
  'src/backend/signInProbe/pass.ts',
  'src/backend/signInProbe/runnerProbes.ts',
  'src/backend/sidecar/bootstrap.ts',
  'src/backend/sidecar/runnerAuthFlowRegistration.ts'
] as const

/** The phases a row may be deleted by: 88 to 99, with the inserted 90.x and 91.1 phases. */
export const ALLOWED_DELETED_BY: readonly number[] = [
  88, 89, 90, 90.1, 90.2, 91, 91.1, 92, 93, 94, 95, 96, 97, 98, 99
]

type Shape = 'shim' | 'relocated'
const SHAPES: readonly Shape[] = ['shim', 'relocated']

/** One `libraryShims.ts` row: 91.2-11, D-42 wave G; the router that calls it goes with `getGame` (98). */
function libraryShim(name: string, channel: string): ScheduleRow {
  return {
    name,
    file: LIBRARY_SHIM_FILE,
    shape: 'shim',
    channel,
    callers: LIBRARY_SHIM_CALLERS,
    deletedBy: 98
  }
}

interface ScheduleRow {
  /** The exported name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  shape: Shape
  /** Shims: the `RUST_LEGENDARY_*` constant its one typed call sends. */
  channel?: string
  /** `file#name` of the `register*` helpers that only install this row's listeners. */
  wiring?: readonly string[]
  /** Repo-relative non-test files that import `file`. */
  callers: readonly string[]
  /** The phase that deletes this row, one of `ALLOWED_DELETED_BY`. */
  deletedBy: number
}

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file, name, shape and
 * callers; a shim needs a channel.
 */
export const SCHEDULE: readonly ScheduleRow[] = [
  // 91-20, D-12: `LegendaryGame.install` reaches the Rust install through this shim; the download manager is unchanged.
  // The progress listener is the install's wiring: it puts the shell's `legendaryProgress` frames on the backend bus so the
  // install stall watchdog keeps re-arming. Phase 93 deletes the shims, the listener and the watchdog with the TS
  // download manager.
  {
    name: 'legendaryInstall',
    file: FLOWS_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_INSTALL',
    wiring: [`${PROGRESS_FILE}#registerLegendaryProgressListener`],
    // 91.2-11: the router; 91.2-14 deleted the games.ts that was the other caller.
    callers: [ROUTER_GAME_FILE],
    deletedBy: 93
  },
  // 91-20, D-12: `LegendaryGame.update`'s one call.
  {
    name: 'legendaryUpdate',
    file: FLOWS_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_UPDATE',
    callers: [ROUTER_GAME_FILE],
    deletedBy: 93
  },
  // 91.1-12, D-10, D-25: the `logoutLegendary` handler's one call (the Rust `auth::logout`); the handler notes the sign-out.
  // Phase 99 deletes it with the sidecar (the native sign-out channel of 91.1 replaces the handler).
  {
    name: 'legendaryLogout',
    file: AUTH_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_LOGOUT',
    callers: AUTH_CALLERS,
    deletedBy: 99
  },
  // 91.1-12, D-11, D-25: the `login` handler's one call (the Rust `auth::login`); the handler notes the sign-in. Phase 99 deletes it
  // with the sidecar.
  {
    name: 'legendaryLogin',
    file: AUTH_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_LOGIN',
    callers: AUTH_CALLERS,
    deletedBy: 99
  },
  // 91.1-12: the boot session probe's run (the Rust `auth::probe`); the TS keeps the outcome bookkeeping and the bound-abort. Phase 99
  // deletes it with the sidecar.
  {
    name: 'legendaryProbe',
    file: AUTH_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_PROBE',
    callers: AUTH_CALLERS,
    deletedBy: 99
  },
  // 91.1-12, RESEARCH wave C: the boot user reconcile's Epic half asks Rust whether `user.json` exists instead of reading it. Phase 99
  // deletes it with the sidecar.
  {
    name: 'legendaryIsLoggedIn',
    file: AUTH_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_IS_LOGGED_IN',
    callers: AUTH_CALLERS,
    deletedBy: 99
  },
  // 91.2-09, research gap 1: the save-sync dialog's Epic default save path (the Rust `game::save_path::default_save_path`), the one call
  // legendary arm of the `getDefaultSavePath` dispatch makes (`sidecar/runnerMiscFlowRegistration.ts` since 92.1-14, when `save_sync.ts`
  // lost its last caller). Phase 98 deletes it with the TS save sync.
  {
    name: 'legendaryDefaultSavePath',
    file: SAVE_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_DEFAULT_SAVE_PATH',
    // `save_sync.ts` still imports the file until 92.1-16 deletes it; that plan drops it from this list.
    callers: ['src/backend/sidecar/runnerMiscFlowRegistration.ts'],
    deletedBy: 98
  },
  // 91.2-10, gap 2: the Epic half of `clearCache` (the version change and the Settings "clear cache" button, `utils.ts`) and the
  // language change's game-info clear (`appshell/language.ts`). Phase 98 deletes it with the TS stores.
  {
    name: 'legendaryClearCache',
    file: CACHE_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_CLEAR_CACHE',
    callers: ['src/backend/utils.ts', 'src/backend/appshell/language.ts'],
    deletedBy: 98
  },
  // 91.2-10, gap 2: `startLegendaryCleanup`'s `legendary cleanup`, the one call `utils.ts` makes. The caller check is per file, so
  // the row lists both importers of `cacheShims.ts` (the language change imports the other shim). Phase 98 deletes it with the TS
  // runner.
  {
    name: 'legendaryCleanup',
    file: CACHE_FILE,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_CLEANUP',
    callers: ['src/backend/utils.ts', 'src/backend/appshell/language.ts'],
    deletedBy: 98
  },
  // 91.1-17, D-23: the sidecar mirror's boot pull of Rust's Epic library (the Rust `mirror::snapshot`), raced against a 5 s bound
  // and never awaited at boot. Not a shim shape (the call sits in a `.then` of the race, not a returned typed call), so the row is
  // `relocated`: scheduled by file, export and callers. 91.2 points the readers at the mirror; Phase 99 deletes it with the sidecar.
  {
    name: 'hydrateLegendaryLibraryMirror',
    file: MIRROR_FILE,
    shape: 'relocated',
    channel: 'RUST_LEGENDARY_LIBRARY_SNAPSHOT',
    callers: [
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/sidecar/handlers.ts',
      'src/backend/storeManagers/legendary/legendaryRuntime.ts'
    ],
    deletedBy: 99
  },
  // 91.2-11, D-42 wave G: the Epic library ops the thin router calls, one shim per Rust channel. The router goes with `getGame`
  // (98), so its shims do.
  libraryShim('legendaryUninstall', 'RUST_LEGENDARY_UNINSTALL'),
  libraryShim('legendaryForceUninstall', 'RUST_LEGENDARY_FORCE_UNINSTALL'),
  libraryShim('legendaryRepair', 'RUST_LEGENDARY_REPAIR'),
  libraryShim('legendaryImport', 'RUST_LEGENDARY_IMPORT'),
  libraryShim('legendaryMoveInstall', 'RUST_LEGENDARY_MOVE_INSTALL'),
  libraryShim('legendarySyncSaves', 'RUST_LEGENDARY_SYNC_SAVES'),
  libraryShim(
    'legendaryChangeInstallPath',
    'RUST_LEGENDARY_CHANGE_INSTALL_PATH'
  ),
  libraryShim('legendaryGetInstallInfo', 'RUST_LEGENDARY_GET_INSTALL_INFO'),
  libraryShim('legendaryListUpdateable', 'RUST_LEGENDARY_LIST_UPDATEABLE'),
  libraryShim('legendaryLaunchOptions', 'RUST_LEGENDARY_LAUNCH_OPTIONS'),
  libraryShim('legendaryExtraInfo', 'RUST_LEGENDARY_EXTRA_INFO'),
  libraryShim('legendaryGameInfo', 'RUST_LEGENDARY_GAME_INFO'),
  libraryShim('legendaryRefresh', 'RUST_LEGENDARY_REFRESH'),
  libraryShim('legendaryRefreshInstalled', 'RUST_LEGENDARY_REFRESH_INSTALLED'),
  // 91.2-11, D-42 wave G: the Epic `Game` and `LibraryManager` routers (thin, stateless, over the shims and the mirror). The Game is
  // built by the library router's `getGame`; the library router is constructed by `createStoreManagers`. They go with `getGame` (98).
  {
    name: 'LegendaryRouterGame',
    file: ROUTER_GAME_FILE,
    shape: 'relocated',
    callers: [ROUTER_LIBRARY_FILE],
    deletedBy: 98
  },
  {
    name: 'LegendaryRouterLibrary',
    file: ROUTER_LIBRARY_FILE,
    shape: 'relocated',
    // 91.2-14: `library.legendary` is typed `LegendaryRouterLibrary` in the service types.
    callers: [
      'src/backend/services/types.ts',
      'src/backend/storeManagers/index.ts'
    ],
    deletedBy: 98
  }
]

const key = (file: string, name: string): string => `${file}#${name}`

const inScopeFile = (path: string): boolean =>
  path.startsWith(`${LEGENDARYRUST_DIR}/`)

/** The router classes (91.2-11): scheduled by file and export, found by walking the router directory. */
const inRouterDir = (path: string): boolean => path.startsWith(`${ROUTER_DIR}/`)

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (inScopeFile(f.path) && /\.tsx?$/.test(f.path)) {
      for (const name of findExportedValues(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const f of files) {
    if (inRouterDir(f.path) && /\.tsx?$/.test(f.path)) {
      for (const name of findExportedValues(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const call of findRustCalls(
    files.filter((f) => !inScopeFile(f.path)),
    CHANNEL_PREFIXES
  )) {
    found.add(key(call.path, call.fn))
  }
  return [...found].sort()
}

/** `file#name` the rows cover: a row's own name and every helper it lists in `wiring`. */
function scheduledKeys(schedule: readonly ScheduleRow[]): string[] {
  const keys = new Set<string>()
  for (const row of schedule) {
    keys.add(key(row.file, row.name))
    for (const w of row.wiring ?? []) keys.add(w)
  }
  return [...keys].sort()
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
 * Why a row's `wiring` is not valid: each entry is `file#name`, a `register*` name the file exports, and the file is
 * imported by something that is not a test (a listener nobody wires is dead).
 */
function wiringProblems(
  row: ScheduleRow,
  files: readonly StrippedFile[]
): string[] {
  const problems: string[] = []
  for (const w of row.wiring ?? []) {
    const [file, name] = w.split('#')
    if (!file || !name) {
      problems.push(`${row.name}: wiring '${w}' is not file#name`)
      continue
    }
    if (!/^register[A-Z0-9]/.test(name)) {
      problems.push(`${row.name}: wiring '${w}' is not a register* helper`)
      continue
    }
    const source = files.find((f) => f.path === file)
    if (!source || !findExportedValues(file, source.code).includes(name)) {
      problems.push(`${row.name}: wiring '${w}' is not exported by ${file}`)
      continue
    }
    if (findImporters(files, file).length === 0) {
      problems.push(`${row.name}: wiring '${w}' is imported by nothing`)
    }
  }
  return problems
}

/** Why a relocated row is unsound: its file must exist and export its name. The callers check is separate. */
function relocatedProblems(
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

/** Why a row's `callers` are not the file's importers outside tests, in either direction. */
function callerProblems(
  row: ScheduleRow,
  files: readonly StrippedFile[]
): string[] {
  const importers = findImporters(files, row.file).sort()
  const listed = [...row.callers].sort()
  const label = key(row.file, row.name)
  return [
    ...importers
      .filter((p) => !listed.includes(p))
      .map((p) => `${label}: ${p} imports the file but is not a listed caller`),
    ...listed
      .filter((p) => !importers.includes(p))
      .map((p) => `${label}: listed caller ${p} does not import the file`)
  ]
}

function shapeProblems(schedule: readonly ScheduleRow[]): string[] {
  return schedule
    .filter((r) => !SHAPES.includes(r.shape))
    .map((r) => `${key(r.file, r.name)}: shape '${String(r.shape)}' is unknown`)
}

function deletedByProblems(schedule: readonly ScheduleRow[]): string[] {
  return schedule
    .filter((r) => !ALLOWED_DELETED_BY.includes(r.deletedBy))
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not one of ${ALLOWED_DELETED_BY.join(', ')}`
    )
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('legendaryShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree and the legendaryrust directory', () => {
    assertAtOrAboveFloor(
      'legendaryShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
    expect(
      allWalk.files.filter((f) => inScopeFile(f.path)).length
    ).toBeGreaterThan(0)
  })

  it('the discovered survivors equal the schedule rows, by file and name', () => {
    expect(diff(discover(allWalk.files), scheduledKeys(SCHEDULE))).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  it('the install and update shims and the progress listener are scheduled for 93, the sign-in shims for 99, the default save path, cache and library shims for 98', () => {
    expect(
      SCHEDULE.filter((r) => r.shape === 'shim').map((r) => [
        r.name,
        r.deletedBy
      ])
    ).toEqual([
      ['legendaryInstall', 93],
      ['legendaryUpdate', 93],
      ['legendaryLogout', 99],
      ['legendaryLogin', 99],
      ['legendaryProbe', 99],
      ['legendaryIsLoggedIn', 99],
      ['legendaryDefaultSavePath', 98],
      ['legendaryClearCache', 98],
      ['legendaryCleanup', 98],
      ['legendaryUninstall', 98],
      ['legendaryForceUninstall', 98],
      ['legendaryRepair', 98],
      ['legendaryImport', 98],
      ['legendaryMoveInstall', 98],
      ['legendarySyncSaves', 98],
      ['legendaryChangeInstallPath', 98],
      ['legendaryGetInstallInfo', 98],
      ['legendaryListUpdateable', 98],
      ['legendaryLaunchOptions', 98],
      ['legendaryExtraInfo', 98],
      ['legendaryGameInfo', 98],
      ['legendaryRefresh', 98],
      ['legendaryRefreshInstalled', 98]
    ])
    expect(scheduledKeys(SCHEDULE)).toContain(
      key(PROGRESS_FILE, 'registerLegendaryProgressListener')
    )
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
      expect({ row: row.name, problems: relocatedProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every wiring entry is an exported register* helper that something imports', () => {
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

  it('every row is imported by exactly its listed callers', () => {
    for (const row of SCHEDULE) {
      expect({
        row: row.name,
        problems: callerProblems(row, allWalk.files)
      }).toEqual({ row: row.name, problems: [] })
    }
  })
})

describe('legendaryShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_LEGENDARY_X, [{ a }]) }'

  it('finds an unscheduled class exported from the router directory, and not one outside it', () => {
    const router = planted(
      `${ROUTER_DIR}/extra.ts`,
      'export class Extra {}\nexport const x = 1'
    )
    const elsewhere = planted(
      'src/backend/storeManagers/legendary/other.ts',
      'export class Other {}'
    )
    expect(discover([router, elsewhere])).toEqual([
      key(router.path, 'Extra'),
      key(router.path, 'x')
    ])
  })

  const makeTree = (
    files: Record<string, string>
  ): { dir: string; cleanup: () => void } => {
    const dir = mkdtempSync(join(tmpdir(), 'legendary-shim-schedule-'))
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
    file: `${LEGENDARYRUST_DIR}/things.ts`,
    shape: 'shim',
    channel: 'RUST_LEGENDARY_X',
    callers: [],
    deletedBy: 93,
    ...over
  })

  describe('discovery set-equality', () => {
    it('with no rows and no legendaryrust directory the discovered set is empty and equals the schedule', () => {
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

    it('a planted unscheduled exported function in a temp legendaryrust directory fails set equality', () => {
      const { dir, cleanup } = makeTree({
        [`${LEGENDARYRUST_DIR}/things.ts`]: `${SHIM}\nexport const g = 1\nfunction hidden() {}\n`
      })
      try {
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [
            `${LEGENDARYRUST_DIR}/things.ts#f`,
            `${LEGENDARYRUST_DIR}/things.ts#g`
          ],
          orphaned: []
        })
      } finally {
        cleanup()
      }
    })

    it('discovers exported values (functions, consts, classes) and never a type', () => {
      const file = planted(
        `${LEGENDARYRUST_DIR}/mixed.ts`,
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
        `${LEGENDARYRUST_DIR}/mixed.ts#Holder`,
        `${LEGENDARYRUST_DIR}/mixed.ts#arrow`,
        `${LEGENDARYRUST_DIR}/mixed.ts#fn`,
        `${LEGENDARYRUST_DIR}/mixed.ts#renamed`,
        `${LEGENDARYRUST_DIR}/mixed.ts#value`
      ])
    })

    it('a planted registerX export that no row lists in wiring fails set equality, and passes once a row lists it', () => {
      const file = planted(
        `${LEGENDARYRUST_DIR}/wire.ts`,
        `${SHIM}\nexport function registerX(ipc) { ipc.on('x', () => 1) }`
      )
      const row = shimRow({ file: `${LEGENDARYRUST_DIR}/wire.ts` })
      expect(diff(discover([file]), scheduledKeys([row]))).toEqual({
        unscheduled: [`${LEGENDARYRUST_DIR}/wire.ts#registerX`],
        orphaned: []
      })
      expect(
        diff(
          discover([file]),
          scheduledKeys([
            { ...row, wiring: [`${LEGENDARYRUST_DIR}/wire.ts#registerX`] }
          ])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
    })

    it('removing the listener from the install row wiring leaves it unscheduled (the real schedule, a scratch copy)', () => {
      const [install, ...rest] = SCHEDULE
      expect(install?.wiring?.length).toBeGreaterThan(0)
      const stripped = [{ ...install!, wiring: [] }, ...rest]
      expect(
        diff(discover(allWalk.files), scheduledKeys(stripped)).unscheduled
      ).toEqual([key(PROGRESS_FILE, 'registerLegendaryProgressListener')])
    })

    it('a wiring entry that is not file#name, not a register* helper, not exported or imported by nothing is refused', () => {
      const file = planted(
        `${LEGENDARYRUST_DIR}/wire.ts`,
        'export function registerX(ipc) { ipc.on("x", () => 1) }\nexport function other() {}'
      )
      const importer = planted(
        'src/backend/sidecar/h.ts',
        "import { registerX } from 'backend/legendaryrust/wire'"
      )
      const row = (w: string): ScheduleRow => shimRow({ wiring: [w] })
      const w = `${LEGENDARYRUST_DIR}/wire.ts`
      expect(wiringProblems(row('registerX'), [file, importer])).toEqual([
        "f: wiring 'registerX' is not file#name"
      ])
      expect(wiringProblems(row(`${w}#other`), [file, importer])).toEqual([
        `f: wiring '${w}#other' is not a register* helper`
      ])
      expect(
        wiringProblems(row(`${w}#registerGone`), [file, importer])
      ).toEqual([`f: wiring '${w}#registerGone' is not exported by ${w}`])
      expect(wiringProblems(row(`${w}#registerX`), [file])).toEqual([
        `f: wiring '${w}#registerX' is imported by nothing`
      ])
      expect(wiringProblems(row(`${w}#registerX`), [file, importer])).toEqual(
        []
      )
    })

    it('a row with no discovered survivor fails the check', () => {
      const file = planted(`${LEGENDARYRUST_DIR}/things.ts`, SHIM)
      const rows = [
        shimRow(),
        shimRow({ name: 'gone', channel: 'RUST_LEGENDARY_Y' })
      ]
      expect(diff(discover([file]), scheduledKeys(rows))).toEqual({
        unscheduled: [],
        orphaned: [`${LEGENDARYRUST_DIR}/things.ts#gone`]
      })
    })

    it('an outside call is discovered by the function holding it, for RUST_LEGENDARY_ but no other prefix', () => {
      const legendary = planted(
        'src/backend/other/legendary.ts',
        'export function useLegendary(deps) { return deps.requestRustInvoke(RUST_LEGENDARY_Z, []) }'
      )
      const arrow = planted(
        'src/backend/other/arrow.ts',
        'export const useArrow = (deps) => { deps.list.forEach(() => deps.requestRustInvoke(RUST_LEGENDARY_Z, [])) }'
      )
      const humble = planted(
        'src/backend/other/humble.ts',
        'export function useHumble(deps) { return deps.requestRustInvoke(RUST_HUMBLE_Z, []) }'
      )
      expect(discover([legendary, arrow, humble])).toEqual([
        'src/backend/other/arrow.ts#useArrow',
        'src/backend/other/legendary.ts#useLegendary'
      ])
      expect(diff(discover([legendary]), [])).toEqual({
        unscheduled: ['src/backend/other/legendary.ts#useLegendary'],
        orphaned: []
      })
    })
  })

  describe('shim shape with the legendary channel prefix', () => {
    it('a planted shim passes as shape shim', () => {
      expect(
        checkShimShape(SHIM, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([])
    })

    it('a planted shim body with two requestRustInvoke calls fails checkShimShape', () => {
      const twice =
        'export async function f(deps, a) { await deps.requestRustInvoke(RUST_LEGENDARY_X, [a]); return deps.requestRustInvoke(RUST_LEGENDARY_Y, [a]) }'
      expect(
        checkShimShape(twice, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([expect.stringContaining('holds 2 requestRustInvoke calls')])
    })

    it('a planted call to a channel of another family fails', () => {
      const other =
        'export async function f(deps, a) { return deps.requestRustInvoke(RUST_HUMBLE_X, [a]) }'
      expect(
        checkShimShape(other, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([
        expect.stringContaining(
          'the first argument must be a RUST_LEGENDARY_* constant'
        )
      ])
    })

    it('a planted shim that wraps its call in a fallback (a catch to TypeScript) fails', () => {
      const fallback =
        'export async function f(deps, a) { try { return await deps.requestRustInvoke(RUST_LEGENDARY_X, [a]) } catch { return runTs(a) } }'
      expect(
        checkShimShape(fallback, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).not.toEqual([])
    })
  })

  describe('relocated rows', () => {
    const RELOCATED: ScheduleRow = {
      name: 'keep',
      file: 'src/backend/legendaryrust/keep.ts',
      shape: 'relocated',
      callers: ['src/backend/a.ts'],
      deletedBy: 91.1
    }

    it('a relocated row whose file exists and exports its name passes; a missing file or export fails', () => {
      const { dir, cleanup } = makeTree({
        [RELOCATED.file]: 'export function keep() { return 1 }'
      })
      try {
        expect(relocatedProblems(RELOCATED, dir)).toEqual([])
        expect(relocatedProblems({ ...RELOCATED, name: 'nope' }, dir)).toEqual([
          expect.stringContaining("does not export 'nope'")
        ])
        expect(
          relocatedProblems({ ...RELOCATED, file: 'src/backend/gone.ts' }, dir)
        ).toEqual([expect.stringContaining('does not exist')])
      } finally {
        cleanup()
      }
    })

    it('a planted row whose callers differ from the file importers fails, in either direction', () => {
      const files = [
        planted(
          'src/backend/a.ts',
          "import { keep } from 'backend/legendaryrust/keep'"
        ),
        planted(
          'src/backend/b.ts',
          "import { keep } from './legendaryrust/keep'"
        ),
        planted('src/backend/c.ts', 'export const c = 1')
      ]
      expect(callerProblems(RELOCATED, files)).toEqual([
        expect.stringContaining('src/backend/b.ts imports the file')
      ])
      expect(
        callerProblems({ ...RELOCATED, callers: ['src/backend/c.ts'] }, files)
      ).toEqual([
        expect.stringContaining('src/backend/a.ts imports the file'),
        expect.stringContaining('src/backend/b.ts imports the file'),
        expect.stringContaining('listed caller src/backend/c.ts')
      ])
      expect(
        callerProblems(
          { ...RELOCATED, callers: ['src/backend/a.ts', 'src/backend/b.ts'] },
          files
        )
      ).toEqual([])
    })
  })

  describe('shape and deletedBy', () => {
    it('a shape outside the two fails', () => {
      expect(shapeProblems(SHAPES.map((s) => shimRow({ shape: s })))).toEqual(
        []
      )
      expect(shapeProblems([shimRow({ shape: 'adapter' as Shape })])).toEqual([
        expect.stringContaining("shape 'adapter' is unknown")
      ])
    })

    it('a deletedBy outside the allowed set fails, and 91.1 and 93 are inside it', () => {
      expect(
        deletedByProblems([
          shimRow({ deletedBy: 91.1 }),
          shimRow({ deletedBy: 93 }),
          shimRow({ deletedBy: 99 })
        ])
      ).toEqual([])
      for (const bad of [87, 100, 0, 93.5, 91.2, Number.NaN]) {
        expect(deletedByProblems([shimRow({ deletedBy: bad })])).toHaveLength(1)
      }
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floor', () => {
    const { dir, cleanup } = makeTree({})
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'legendaryShimSchedule src/backend files',
          walk.count,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/legendaryShimSchedule src\/backend files/)
    } finally {
      cleanup()
    }
  })
})
