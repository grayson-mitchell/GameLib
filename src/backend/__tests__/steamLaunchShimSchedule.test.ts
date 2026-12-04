/**
 * The Phase 90.2 launch schedule (90.2-16, SC3): 90.2 deletes the TS launch files by name (D-08) — `gameLaunch.ts`,
 * `gameLaunchOverlay.ts`, `launchUpdateGate.ts` and `directLaunch/` — and the router replaces `gameLaunch.ts`. The bridge
 * and bottle code inside them does not port in 90.2: it moves, unchanged (H6, the 62-06 precedent), into bridge files the
 * bridge phases delete (96 launch and bottle lifecycle, 97 DRM mode, overlay and known fixes). This test schedules those
 * relocations, and (from 90.2-19, -21, -23 and -24) the router and the launch shims, so a moved piece cannot sit in a
 * bridge file unscheduled and cannot outlive its row.
 *
 * It is `steamServicesShimSchedule.test.ts`'s relocated-row shape (90-19): each row names the export, the file it lives
 * in now, the file it moved out of (`from`), why it survives, the non-test files that name it (`usedBy`, exactly), and
 * the phase that deletes it. `deletedBy` is an integer in 90..99, an inserted decimal phase the roadmap declares
 * (`### Phase N.M:` with N in 90..99), or an integer phase above 99 the roadmap declares (`### Phase N:`), as in that
 * schedule (widened by 90.2-14, ruling 7).
 *
 * The schedule must not be empty (a schedule with no rows checks nothing), and the planted fixtures below keep each
 * detector proven rather than vacuous (82 D-05).
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  findExportedValues,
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
import { join } from 'path'

/** Non-test .ts/.tsx files under src and meta, measured 1,300+ at 90.2-16; the floor sits well under that. Never lower it. */
const SOURCE_FILES_FLOOR = 400
const STEAM_DIR = 'src/backend/storeManagers/steam'
const BRIDGE_DIR = `${STEAM_DIR}/bridge`

interface ScheduleRow {
  shape: 'relocated'
  /** The exported name. */
  name: string
  /** Repo-relative file holding it now. */
  file: string
  /** The repo-relative file 90.2 deletes that it moved out of. */
  from: string
  /** Why it survives 90.2. */
  why: string
  /** The repo-relative non-test files (other than `file`) that name it, exactly. */
  usedBy: readonly string[]
  /** The phase that deletes this row. */
  deletedBy: number
}

const SCHEDULE: readonly ScheduleRow[] = [
  // Ruling 8 (90.2-14): the TS dialog over steaminstallUpdatePromptPlan/Answer. Only the bridge launch branch calls it;
  // the native route never prompts (golden launch--native-update-pending-no-prompt), so it goes with that branch (96).
  {
    shape: 'relocated',
    name: 'gateBridgeLaunchOnUpdate',
    file: `${BRIDGE_DIR}/bridgeLaunchUpdateGate.ts`,
    from: `${STEAM_DIR}/launchUpdateGate.ts`,
    why: "the bridge pre-launch update gate's TS half (the notice, the three-button dialog and the queue add); the bridge launch branch calls it before launchBridgeGame until 96 ports that branch",
    usedBy: [`${STEAM_DIR}/gameLaunch.ts`],
    deletedBy: 96
  }
]

const key = (file: string, name: string): string => `${file}#${name}`

/** Why the schedule as a whole cannot be trusted: an empty schedule checks nothing. */
function scheduleProblems(schedule: readonly ScheduleRow[]): string[] {
  return schedule.length === 0
    ? ['the schedule is empty, so it checks nothing']
    : []
}

/** Why a row's file or export does not exist. */
function existenceProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (relocated)`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const source = readFileSync(filePath, 'utf8')
  return findExportedValues(row.file, source).includes(row.name)
    ? []
    : [`${label}: ${row.file} does not export '${row.name}'`]
}

/** Why a relocated row is not complete: it says why and names the file it moved out of. */
function relocatedProblems(row: ScheduleRow): string[] {
  const label = `${row.name} (relocated)`
  const problems: string[] = []
  if (row.from.length === 0) problems.push(`${label}: no from`)
  if (row.from === row.file)
    problems.push(`${label}: from is the file it lives in`)
  if (row.why.length === 0) problems.push(`${label}: no why`)
  return problems
}

/** The non-test files in `files`, other than `row.file`, that name `row.name` as a word. */
function namedBy(files: readonly StrippedFile[], row: ScheduleRow): string[] {
  const word = new RegExp(`\\b${row.name}\\b`)
  return files
    .filter((f) => f.path !== row.file && word.test(f.code))
    .map((f) => f.path)
    .sort()
}

/** Why a row's `usedBy` is not exactly the files that name it. */
function usedByProblems(
  files: readonly StrippedFile[],
  row: ScheduleRow
): string[] {
  const usedBy = [...row.usedBy].sort()
  const actual = namedBy(files, row)
  if (usedBy.length === 0) return [`${row.name} (relocated): no usedBy`]
  return usedBy.join('\n') === actual.join('\n')
    ? []
    : [
        `${row.name} (relocated): usedBy [${usedBy.join(', ')}] but named by [${actual.join(', ')}]`
      ]
}

const ROADMAP_FILE = '.planning/ROADMAP.md'

/**
 * The legal `deletedBy` values: the integers 90..99, every inserted decimal phase the roadmap declares with a
 * `### Phase N.M:` heading whose N lies in 90..99, and every integer phase above 99 the roadmap declares with a
 * `### Phase N:` heading. A missing roadmap contributes no decimal and no later phase.
 */
function allowedDeletedBy(roadmap: string): ReadonlySet<number> {
  const allowed = new Set<number>()
  for (let n = 90; n <= 99; n++) allowed.add(n)
  for (const m of roadmap.matchAll(/^### Phase (\d+)\.(\d+):/gm)) {
    const major = Number(m[1])
    if (major >= 90 && major <= 99) allowed.add(Number(`${m[1]}.${m[2]}`))
  }
  for (const m of roadmap.matchAll(/^### Phase (\d+):/gm)) {
    const phase = Number(m[1])
    if (phase > 99) allowed.add(phase)
  }
  return allowed
}

const ROADMAP_TEXT = existsSync(join(REPO_ROOT, ROADMAP_FILE))
  ? readFileSync(join(REPO_ROOT, ROADMAP_FILE), 'utf8')
  : ''
const ALLOWED_DELETED_BY = allowedDeletedBy(ROADMAP_TEXT)

/** Why a row's `deletedBy` is not a phase in 90..99 or a roadmap-declared phase above 99. */
function deletedByProblems(
  schedule: readonly ScheduleRow[],
  allowed: ReadonlySet<number> = ALLOWED_DELETED_BY
): string[] {
  return schedule
    .filter((r) => !allowed.has(r.deletedBy))
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not a phase in 90..99 or a roadmap-declared phase above 99`
    )
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('steamLaunchShimSchedule', () => {
  it('anti-vacuity: the walk read a real src and meta tree', () => {
    assertAtOrAboveFloor(
      'steamLaunchShimSchedule src+meta files',
      allWalk.count,
      SOURCE_FILES_FLOOR
    )
  })

  it('the schedule is not empty', () => {
    expect(scheduleProblems(SCHEDULE)).toEqual([])
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  // One loop per check rather than `it.each`, so the checks share the walk and name the failing row.
  it('every row exists in its file as an export', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: existenceProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every relocated row says why and names the file it moved out of', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: relocatedProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every row is named by exactly its usedBy files', () => {
    for (const row of SCHEDULE) {
      expect({
        row: row.name,
        problems: usedByProblems(allWalk.files, row)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every row is scheduled for deletion in a roadmap phase in 90..99 or a declared phase above 99', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })
})

describe('steamLaunchShimSchedule detector (planted fixtures)', () => {
  const row = (over: Partial<ScheduleRow> = {}): ScheduleRow => ({
    shape: 'relocated',
    name: 'f',
    file: `${BRIDGE_DIR}/f.ts`,
    from: `${STEAM_DIR}/gameLaunch.ts`,
    why: 'moved',
    usedBy: [`${STEAM_DIR}/user.ts`],
    deletedBy: 96,
    ...over
  })

  it('an empty schedule fails with one problem and a one-row schedule passes', () => {
    expect(scheduleProblems([])).toHaveLength(1)
    expect(scheduleProblems([row()])).toEqual([])
  })

  it('a missing file, a missing export and a present export are told apart', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-launch-shim-schedule-'))
    try {
      expect(existenceProblems(row(), dir)).toHaveLength(1)
      mkdirSync(join(dir, BRIDGE_DIR), { recursive: true })
      writeFileSync(join(dir, BRIDGE_DIR, 'f.ts'), 'export function g() {}\n')
      expect(existenceProblems(row(), dir)).toHaveLength(1)
      writeFileSync(
        join(dir, BRIDGE_DIR, 'f.ts'),
        'export async function f() {}\n'
      )
      expect(existenceProblems(row(), dir)).toEqual([])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('a row with no from, from equal to its file, or no why fails', () => {
    expect(relocatedProblems(row())).toEqual([])
    expect(relocatedProblems(row({ from: '' }))).toHaveLength(1)
    expect(relocatedProblems(row({ from: `${BRIDGE_DIR}/f.ts` }))).toHaveLength(
      1
    )
    expect(relocatedProblems(row({ why: '' }))).toHaveLength(1)
  })

  it('usedBy must equal the files that name the export: a missing, an extra and an empty usedBy each fail', () => {
    const files = [
      planted(`${BRIDGE_DIR}/f.ts`, 'export function f() {}'),
      planted(`${STEAM_DIR}/user.ts`, 'f(deps)'),
      planted(`${STEAM_DIR}/other.ts`, 'const ff = 1')
    ]
    expect(usedByProblems(files, row())).toEqual([])
    expect(
      usedByProblems(
        [...files, planted(`${STEAM_DIR}/second.ts`, 'f()')],
        row()
      )
    ).toHaveLength(1)
    expect(
      usedByProblems(files, row({ usedBy: [`${STEAM_DIR}/other.ts`] }))
    ).toHaveLength(1)
    expect(usedByProblems(files, row({ usedBy: [] }))).toHaveLength(1)
  })

  it('deletedBy accepts 90..99 and declared phases, and refuses the rest', () => {
    const allowed = allowedDeletedBy(
      '### Phase 90.2: Launch\n### Phase 101: Verify\n### Phase 89.1: Old\n'
    )
    expect(
      deletedByProblems(
        [row({ deletedBy: 96 }), row({ deletedBy: 90.2 })],
        allowed
      )
    ).toEqual([])
    expect(deletedByProblems([row({ deletedBy: 101 })], allowed)).toEqual([])
    for (const bad of [89, 89.1, 90.3, 100, 102]) {
      expect(
        deletedByProblems([row({ deletedBy: bad })], allowed)
      ).toHaveLength(1)
    }
  })
})
