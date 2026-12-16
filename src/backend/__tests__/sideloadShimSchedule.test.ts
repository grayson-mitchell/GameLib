/**
 * The Phase 92.3 sideload survivor schedule (92.3-06; D-12, D-21).
 *
 * Once the sideload stop and uninstall run in Rust, the TypeScript that reaches them survives only as a scheduled shape with a deletion
 * phase. This test lists every survivor, so one cannot exist unscheduled and cannot outlive its row. It is the `gogShimSchedule.test.ts`
 * shape (reusing the 86 and 87 scans in `infoPortGate`), cut to the one row shape sideload has so far:
 *
 * - shim: one returned typed `requestRustInvoke(RUST_SIDELOAD_*` call whose arguments are built from the shim's parameters (the 86 shape
 *   rule, `checkShimShape`). `deletedBy` is 98, the phase of the router pair (the cross-runner channels keep a Steam TypeScript leg until
 *   98; operator decision 2026-12-15, H2): the shims' only callers are the thin sideload router (92.3-09), which goes with it.
 *
 * Discovery, in both directions against the schedule (by file and name): every exported value binding (a function or a const, never a
 * type) under `src/backend/sideloadrust/`, and every function outside it holding a `requestRustInvoke(RUST_SIDELOAD_*` call. The planted
 * fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Callers. A row lists the non-test files that call its export. The check is two-way: every file that imports a row's file must be
 * listed by some row of that file, and every listed caller must import the file and call the export. There is no allowance
 * (`PENDING_CALLERS`): the shims have no caller in 92.3-06, so each row lists none, and the router that calls them (92.3-09) adds itself
 * to the `callers` of the rows it calls in the commit that creates it.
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
import { readFileSync } from 'fs'
import { join } from 'path'

const BACKEND_FILES_FLOOR = 389
const SIDELOADRUST_FILES_FLOOR = 1
const SCHEDULE_ROWS_FLOOR = 2
const SIDELOADRUST_DIR = 'src/backend/sideloadrust'
const CHANNEL_PREFIXES = ['RUST_SIDELOAD_'] as const
const LIBRARY_SHIM_FILE = `${SIDELOADRUST_DIR}/libraryShims.ts`

/** The phases a row may be deleted by: 98 and 99, plus every `92.N` the ROADMAP declares. */
export const ALLOWED_DELETED_BY: ReadonlySet<number> = withDeclaredSubphases(
  [92, 93, 98, 99],
  roadmapText()
)

/** The phase that creates these rows: a row cannot be deleted by it or by an earlier one. */
const LAST_CREATING_PHASE = 92.3

type Shape = 'shim'
const SHAPES: readonly Shape[] = ['shim']

interface ScheduleRow {
  /** The exported name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  shape: Shape
  /** The `RUST_SIDELOAD_*` constant its one typed call sends. */
  channel: string
  /** Repo-relative non-test files that call this export. */
  callers: readonly string[]
  /** The phase that deletes this row, one of `ALLOWED_DELETED_BY`. */
  deletedBy: number
}

/**
 * One router-called shim row. Its caller is the thin sideload router (92.3-09), which goes with the legendary router in 98, so the row
 * goes in 98.
 */
const routerShim = (
  name: string,
  channel: string,
  callers: readonly string[] = []
): ScheduleRow => ({
  name,
  file: LIBRARY_SHIM_FILE,
  shape: 'shim',
  channel,
  callers,
  deletedBy: 98
})

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file, name, shape, channel and callers.
 * The router (92.3-09) adds its own file to the `callers` of the rows it calls.
 */
export const SCHEDULE: readonly ScheduleRow[] = [
  routerShim('sideloadStop', 'RUST_SIDELOAD_STOP'),
  routerShim('sideloadUninstall', 'RUST_SIDELOAD_UNINSTALL')
]

const key = (file: string, name: string): string => `${file}#${name}`

const inShimDir = (path: string): boolean =>
  path.startsWith(`${SIDELOADRUST_DIR}/`)

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (inShimDir(f.path) && /\.tsx?$/.test(f.path)) {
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

/**
 * Why the rows' `callers` are not the callers of their export, in either direction:
 * - a non-test file that imports a row's file but is listed by no row of that file;
 * - a listed caller that does not import the file, or imports it without calling the export.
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
        } else if (!callsName(source?.code ?? '', row.name)) {
          problems.push(
            `${key(file, row.name)}: listed caller ${caller} imports the file but never calls ${row.name}`
          )
        }
      }
    }
  }
  return problems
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
  it('anti-vacuity: the walk read a real src/backend tree, the sideloadrust directory and the schedule', () => {
    assertAtOrAboveFloor(
      'sideloadShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'sideloadShimSchedule sideloadrust files',
      allWalk.files.filter((f) => inShimDir(f.path)).length,
      SIDELOADRUST_FILES_FLOOR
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

  it('every RUST_SIDELOAD_ channel has exactly one shim row, and every row names a real channel', () => {
    const channels = Object.keys(transport).filter((k) =>
      k.startsWith('RUST_SIDELOAD_')
    )
    expect(channels).toHaveLength(2)
    const rowChannels = SCHEDULE.map((r) => r.channel)
    expect([...rowChannels].sort()).toEqual([...channels].sort())
  })

  it('the shims are scheduled for 98 with the router pair (deletedBy: 98)', () => {
    expect(
      SCHEDULE.filter((r) => r.deletedBy === 98)
        .map((r) => r.name)
        .sort()
    ).toEqual(['sideloadStop', 'sideloadUninstall'])
    expect(SCHEDULE.every((r) => r.deletedBy === 98)).toBe(true)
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
    expect(diff(found, scheduledKeys(SCHEDULE))).toEqual({
      unscheduled: [key(`${SIDELOADRUST_DIR}/extra.ts`, 'other')],
      orphaned: [key(LIBRARY_SHIM_FILE, 'sideloadUninstall')]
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
    expect(callerProblems(SCHEDULE, files)).toEqual([
      `${LIBRARY_SHIM_FILE}: ${importer.path} imports the file but no row lists it as a caller`
    ])
    const listed: ScheduleRow[] = [
      routerShim('sideloadStop', 'RUST_SIDELOAD_STOP', [importer.path]),
      routerShim('sideloadUninstall', 'RUST_SIDELOAD_UNINSTALL', [
        importer.path
      ])
    ]
    expect(callerProblems(listed, files)).toEqual([
      `${key(LIBRARY_SHIM_FILE, 'sideloadUninstall')}: listed caller ${importer.path} imports the file but never calls sideloadUninstall`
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

  it('self-test: an empty walk fails the schedule floors', () => {
    expect(() =>
      assertAtOrAboveFloor('empty', 0, BACKEND_FILES_FLOOR)
    ).toThrow()
  })
})
