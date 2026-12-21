/**
 * 98.1-16 (SC3, RET-01): the Phase 98.1 close-out census, the 98-13 shape (`phase98RowCensus.test.ts`). Phase 98.1 made the
 * settings, engine-fact, wine and shortcut channels native, so nothing may still wait on it:
 *
 * - no schedule row of any `*ShimSchedule.test.ts`, `*PortComplete.test.ts` or `storeMirrorSchedule.test.ts` (discovered, not
 *   listed) is dated 98.1, own-line or inline, directly or as a `??` default. `98.10`, `98.12` and `981` are not 98.1. Comment
 *   lines are skipped;
 * - no row of the sidecar-served ledger (`src-tauri/src/sidecar_served_ledger.rs`) is owned by 98.1;
 * - the rustInvoke orphan census has no 98.1 owner.
 *
 * What stays is named: a file's own planted detector fixtures (`PHASE_981_FIXTURES`) and the store-mirror cell of a mirror
 * 98.1 itself deleted (`DELETED_MIRROR_CELL`).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'

const DIR = __dirname
const ROOT = join(DIR, '..', '..', '..')
const LEDGER = 'src-tauri/src/sidecar_served_ledger.rs'
const ORPHAN_CENSUS = 'rustInvokeOrphanCensus.test.ts'
const MIRROR_SCHEDULE = 'storeMirrorSchedule.test.ts'

const PHASE_981_ROW =
  /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?98\.1(?![\d.])/

/** The schedule and port-complete files: the same set the 98 census reads. */
const CENSUS_FILE =
  /(?:ShimSchedule\.test\.ts|PortComplete\.test\.ts)$|^storeMirrorSchedule\.test\.ts$/

/** The four files that held a 98.1 row when the phase started; a census that reads none of them proves nothing. */
const HELD_98_1_ROWS = [
  'engineWineShimSchedule.test.ts',
  'gogShimSchedule.test.ts',
  'humbleShortcutsShimSchedule.test.ts',
  MIRROR_SCHEDULE
]

/**
 * Each census file's planted `98.1` rows; a file not named here allows none. The date in a planted row is input data for a
 * detector that runs over a temp-dir file, so it dates no deletion.
 */
const PHASE_981_FIXTURES: Readonly<Record<string, number>> = {
  // The `registerX` wiring self-tests (one row, then `elsewhere` and `row`) and the row-with-no-survivor self-test (two).
  'engineWineShimSchedule.test.ts': 5,
  // The same five shapes, plus the planted resolver row of the shim-shape self-test.
  'humbleShortcutsShimSchedule.test.ts': 6
}

/**
 * The one store-mirror cell dated 98.1. It records a deletion that happened (98.1-10), and the schedule must equal the "TS
 * mirror deleted" column of 82-STATE-OWNERSHIP.md, so it can be neither deleted nor re-dated. It is allowed only while the
 * schedule names that store in `DELETED_IN_PHASE_98_1`, which its own test holds to "the mirror is gone".
 */
const DELETED_MIRROR_CELL = /^\s*runsForMeStore: 98\.1,?\s*$/
const DELETED_MIRROR_SET =
  /const DELETED_IN_PHASE_98_1: ReadonlySet<string> = new Set\(\['runsForMeStore'\]\)/

/** Text lines that are not whole-line comments. */
function codeLines(text: string): string[] {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
  })
}

/** The 98.1 rows in a schedule's text, own-line or inline, comment lines excluded. */
function phase981Rows(text: string): number {
  return codeLines(text).filter((line) => PHASE_981_ROW.test(line)).length
}

/** The 98.1 rows that are pending deletions: the deleted mirror's cell is not one. */
function pendingRows(file: string, text: string): number {
  const rows = codeLines(text).filter((line) => PHASE_981_ROW.test(line))
  if (file !== MIRROR_SCHEDULE || !DELETED_MIRROR_SET.test(text)) {
    return rows.length
  }
  return rows.filter((line) => !DELETED_MIRROR_CELL.test(line)).length
}

/** The `(channel, owner)` rows of the ledger's `SIDECAR_SERVED` const; `null` when the const is not found. */
function ledgerRows(rust: string): [string, string][] | null {
  const block = /const SIDECAR_SERVED:[^=]*=\s*&\[([\s\S]*?)\n\];/.exec(rust)
  if (block === null) return null
  return [
    ...codeLines(block[1] ?? '')
      .join('\n')
      .matchAll(/\(\s*"([^"]+)",\s*"([^"]+)",?\s*\)/g)
  ].map((m) => [m[1] as string, m[2] as string])
}

/** Whether the orphan census's code names 98.1: an owner entry or a member of its `Owner` type. */
function namesOwner981(text: string): boolean {
  return codeLines(text).some((line) => /['"]98\.1['"]/.test(line))
}

describe('phase 98.1 row census (98.1-16, SC3)', () => {
  const files = readdirSync(DIR)
    .filter((f) => CENSUS_FILE.test(f))
    .sort()
  const texts = files.map((f) => ({
    f,
    text: readFileSync(join(DIR, f), 'utf8')
  }))

  it('anti-vacuity: the census reads the schedule files, and every allowance names one', () => {
    // 98.4-08 (2026-12-21): 35 -> 33, `sideloadShimSchedule.test.ts` and `steamLaunchShimSchedule.test.ts` are deleted (their schedules held no row once
    // the router pair, the Steam router and the launch shims went).
    // 35 files at 98-13 and at 98.1-16.
    expect(files.length).toBeGreaterThanOrEqual(33)
    expect(files).toEqual(expect.arrayContaining(HELD_98_1_ROWS))
    expect(files).toEqual(
      expect.arrayContaining(Object.keys(PHASE_981_FIXTURES))
    )
  })

  it('no schedule row is dated 98.1: each file holds its planted fixtures and nothing more', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: pendingRows(f, text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: PHASE_981_FIXTURES[f] ?? 0 })))
  })

  it('no sidecar-served ledger row is owned by 98.1', () => {
    const rows = ledgerRows(readFileSync(join(ROOT, LEDGER), 'utf8'))
    expect(rows).not.toBeNull()
    expect((rows ?? []).filter(([, owner]) => owner === '98.1')).toEqual([])
  })

  it('the rustInvoke orphan census has no 98.1 owner', () => {
    const text = readFileSync(join(DIR, ORPHAN_CENSUS), 'utf8')
    expect(text).toContain('type Owner =')
    expect(namesOwner981(text)).toBe(false)
  })

  describe('self-tests', () => {
    it('every row form of 98.1 is counted', () => {
      expect(phase981Rows('    deletedBy: 98.1,\n')).toBe(1)
      expect(phase981Rows('    deletedBy: 98.1\n')).toBe(1)
      expect(phase981Rows("  { name: 'x', usedBy: 98.1 },\n")).toBe(1)
      expect(phase981Rows('    name: 98.1,\n')).toBe(1)
      expect(
        phase981Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 98.1\n')
      ).toBe(1)
      expect(phase981Rows('[row({ deletedBy: 98.1 })]')).toBe(1)
      expect(phase981Rows('    deletedBy: 98.1,\n    name: 98.1,\n')).toBe(2)
    })

    it('98, 98.10, 98.12, 981, later sub-phases, comments and why-strings are not counted', () => {
      expect(
        phase981Rows(
          '    deletedBy: 98,\n    deletedBy: 98.10\n    deletedBy: 98.12,\n    deletedBy: 981,\n'
        )
      ).toBe(0)
      expect(phase981Rows('    deletedBy: 98.2,\n    deletedBy: 98.5\n')).toBe(
        0
      )
      expect(phase981Rows('    // re-dated 98 -> 98.1\n')).toBe(0)
      expect(phase981Rows(' * moved to: 98.1\n')).toBe(0)
      expect(phase981Rows("    why: 'reads it until 98.1',\n")).toBe(0)
    })

    it('a planted 98.1 row in a real schedule is caught, in both forms', () => {
      const real = texts.find(
        (t) => t.f === 'steamServicesShimSchedule.test.ts'
      )
      expect(real).toBeDefined()
      const text = real?.text ?? ''
      const ownLine = `${text}\n  {\n    name: 'late',\n    deletedBy: 98.1\n  },\n`
      const inline = `${text}\nconst late = [row({ deletedBy: 98.1 })]\n`
      expect(phase981Rows(ownLine)).toBe(phase981Rows(text) + 1)
      expect(phase981Rows(inline)).toBe(phase981Rows(text) + 1)
    })

    it('the deleted mirror cell is excused only with its deleted set, and only in the mirror schedule', () => {
      const set =
        "const DELETED_IN_PHASE_98_1: ReadonlySet<string> = new Set(['runsForMeStore'])\n"
      const cell = '  runsForMeStore: 98.1,\n'
      expect(pendingRows(MIRROR_SCHEDULE, set + cell)).toBe(0)
      expect(pendingRows(MIRROR_SCHEDULE, cell)).toBe(1)
      expect(pendingRows('gogShimSchedule.test.ts', set + cell)).toBe(1)
      expect(
        pendingRows(MIRROR_SCHEDULE, `${set}${cell}  otherStore: 98.1,\n`)
      ).toBe(1)
    })

    it('a planted 98.1 ledger row is read, on one line or four; a row outside the const is not', () => {
      const rust = [
        'pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[',
        '    ("one", "98.1"),',
        '    (',
        '        "aVeryLongChannelName",',
        '        "98.2",',
        '    ),',
        '];',
        'planted.push(("outside", "98.1"));'
      ].join('\n')
      expect(ledgerRows(rust)).toEqual([
        ['one', '98.1'],
        ['aVeryLongChannelName', '98.2']
      ])
      expect(ledgerRows('const OTHER: u8 = 0;')).toBeNull()
    })

    it('a planted 98.1 owner is seen; a comment and another sub-phase are not', () => {
      expect(namesOwner981("type Owner = '98.1' | '98.2'\n")).toBe(true)
      expect(namesOwner981("  ...owned(\n    '98.1',\n")).toBe(true)
      expect(namesOwner981("// '98.1' is done\nconst a = '98.2'\n")).toBe(false)
    })
  })
})
