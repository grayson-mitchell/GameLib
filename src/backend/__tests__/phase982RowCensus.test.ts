/**
 * 98.2-25 (SC3, RET-01): the Phase 98.2 close-out census, the 98.1-16 shape (`phase981RowCensus.test.ts`). Phase 98.2 made the
 * Play, refresh and game-management channels native, so nothing may still wait on it:
 *
 * - no schedule row of any `*ShimSchedule.test.ts`, `*PortComplete.test.ts` or `storeMirrorSchedule.test.ts` (discovered, not
 *   listed) is dated 98.2, own-line or inline, directly or as a `??` default. `98.20` and `982` are not 98.2. Comment lines are
 *   skipped;
 * - no row of the sidecar-served ledger (`src-tauri/src/sidecar_served_ledger.rs`) is owned by 98.2;
 * - the rustInvoke orphan census has no 98.2 owner;
 * - no 98.2 golden recorder outlives the TypeScript it drove. 98.2 added twelve under `src/backend/testUtils/`; only
 *   `protectedRootsOracle` may stay, while product code still calls `protectedRootsFor`. The goldens stay.
 *
 * What stays is named: the store-mirror cells of the two mirrors 98.2 itself deleted (`DELETED_MIRROR_CELLS`) and the Phase 88
 * launch helpers that share a folder with the 98.2 launch recorder (`LAUNCH_ORACLE_HELPERS`).
 */
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join, relative } from 'path'

const DIR = __dirname
const ROOT = join(DIR, '..', '..', '..')
const LEDGER = 'src-tauri/src/sidecar_served_ledger.rs'
const ORPHAN_CENSUS = 'rustInvokeOrphanCensus.test.ts'
const MIRROR_SCHEDULE = 'storeMirrorSchedule.test.ts'
const RECORDERS = join(DIR, '..', 'testUtils')
const PRODUCT = join(DIR, '..')

const PHASE_982_ROW =
  /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?98\.2(?![\d.])/

/** The schedule and port-complete files: the same set the 98 and 98.1 censuses read. */
const CENSUS_FILE =
  /(?:ShimSchedule\.test\.ts|PortComplete\.test\.ts)$|^storeMirrorSchedule\.test\.ts$/

/** The nine files that held a 98.2 row when the phase started; a census that reads none of them proves nothing. */
const HELD_98_2_ROWS = [
  'engineWineShimSchedule.test.ts',
  'gogShimSchedule.test.ts',
  'humbleShortcutsShimSchedule.test.ts',
  'infoShimSchedule.test.ts',
  'launchPortComplete.test.ts',
  'legendaryShimSchedule.test.ts',
  'steamLaunchShimSchedule.test.ts',
  'steamServicesShimSchedule.test.ts',
  MIRROR_SCHEDULE
]

/**
 * The store-mirror cells dated 98.2. They record deletions that happened (98.2-23), and the schedule must equal the "TS
 * mirror deleted" column of 82-STATE-OWNERSHIP.md, so they can be neither deleted nor re-dated. They are allowed only while
 * the schedule names exactly those stores in `DELETED_IN_PHASE_98_2`, which its own test holds to "the mirror is gone".
 */
const DELETED_MIRROR_CELLS =
  /^\s*(?:nile_library|nile_install_info): 98\.2,?\s*$/
const DELETED_MIRROR_SET =
  /const DELETED_IN_PHASE_98_2: ReadonlySet<string> = new Set\(\[\s*'nile_library',\s*'nile_install_info'\s*\]\)/

/** The recorders 98.2 added whose subject it then deleted. */
const DELETED_RECORDERS = [
  'steamActionsOracle',
  'launchOracle',
  'uninstallOracle',
  'importOracle',
  'refreshRootsOracle',
  'refreshOracle',
  'installReconcileOracle',
  'moveOracle',
  'updatesOracle',
  'clearCacheOracle',
  'resetOracle'
]

/** Phase 88's launch-oracle helpers. The 98.2 launch recorder shared their folder, and other oracles still import them. */
const LAUNCH_ORACLE_HELPERS: ReadonlySet<string> = new Set(
  ['baseEnv', 'census', 'pairwise', 'probes'].flatMap((name) => [
    `launchOracle/${name}.ts`,
    `launchOracle/__tests__/${name}.test.ts`
  ])
)

/** Text lines that are not whole-line comments. */
function codeLines(text: string): string[] {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
  })
}

/** The 98.2 rows in a schedule's text, own-line or inline, comment lines excluded. */
function phase982Rows(text: string): number {
  return codeLines(text).filter((line) => PHASE_982_ROW.test(line)).length
}

/** The 98.2 rows that are pending deletions: a deleted mirror's cell is not one. */
function pendingRows(file: string, text: string): number {
  const rows = codeLines(text).filter((line) => PHASE_982_ROW.test(line))
  if (file !== MIRROR_SCHEDULE || !DELETED_MIRROR_SET.test(text)) {
    return rows.length
  }
  return rows.filter((line) => !DELETED_MIRROR_CELLS.test(line)).length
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

/** Whether the orphan census's code names 98.2: an owner entry or a member of its `Owner` type. */
function namesOwner982(text: string): boolean {
  return codeLines(text).some((line) => /['"]98\.2['"]/.test(line))
}

/** Every file under `dir`, relative to `base`; a folder git left empty holds none. */
function filesUnder(base: string, dir: string): string[] {
  const at = join(base, dir)
  if (!existsSync(at)) return []
  return readdirSync(at, { withFileTypes: true }).flatMap((entry) => {
    const path = join(at, entry.name)
    return entry.isDirectory()
      ? filesUnder(base, relative(base, path))
      : [relative(base, path).split('\\').join('/')]
  })
}

/** The recorder files still on disk that no longer have a subject. */
function survivingRecorders(base: string): string[] {
  return DELETED_RECORDERS.flatMap((name) => filesUnder(base, name))
    .filter((file) => !LAUNCH_ORACLE_HELPERS.has(file))
    .sort()
}

/** The product files (no test, no test harness) that call `protectedRootsFor`. */
function protectedRootsCallers(base: string): string[] {
  return filesUnder(base, '.')
    .filter((file) => file.endsWith('.ts'))
    .filter((file) => !/(^|\/)(__tests__|testUtils)\//.test(file))
    .filter((file) =>
      codeLines(readFileSync(join(base, file), 'utf8')).some(
        (line) =>
          /\bprotectedRootsFor\(/.test(line) &&
          !/function protectedRootsFor\(/.test(line)
      )
    )
}

describe('phase 98.2 row census (98.2-25, SC3)', () => {
  const files = readdirSync(DIR)
    .filter((f) => CENSUS_FILE.test(f))
    .sort()
  const texts = files.map((f) => ({
    f,
    text: readFileSync(join(DIR, f), 'utf8')
  }))

  it('anti-vacuity: the census reads the schedule files that held a 98.2 row', () => {
    // 35 files at 98-13, at 98.1-16 and at the start of 98.2.
    expect(files.length).toBeGreaterThanOrEqual(35)
    expect(files).toEqual(expect.arrayContaining(HELD_98_2_ROWS))
  })

  it('no schedule row is dated 98.2', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: pendingRows(f, text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('no sidecar-served ledger row is owned by 98.2', () => {
    const rows = ledgerRows(readFileSync(join(ROOT, LEDGER), 'utf8'))
    expect(rows).not.toBeNull()
    expect((rows ?? []).filter(([, owner]) => owner === '98.2')).toEqual([])
  })

  it('the rustInvoke orphan census has no 98.2 owner', () => {
    const text = readFileSync(join(DIR, ORPHAN_CENSUS), 'utf8')
    expect(text).toContain('type Owner =')
    expect(namesOwner982(text)).toBe(false)
  })

  it('no 98.2 recorder outlives the TypeScript it drove', () => {
    expect(survivingRecorders(RECORDERS)).toEqual([])
  })

  it('the protected-roots recorder stays only while product code calls protectedRootsFor', () => {
    const recorder = filesUnder(RECORDERS, 'protectedRootsOracle')
    if (recorder.length > 0) {
      expect(protectedRootsCallers(PRODUCT)).not.toEqual([])
    }
  })

  describe('self-tests', () => {
    it('every row form of 98.2 is counted', () => {
      expect(phase982Rows('    deletedBy: 98.2,\n')).toBe(1)
      expect(phase982Rows('    deletedBy: 98.2\n')).toBe(1)
      expect(phase982Rows("  { name: 'x', usedBy: 98.2 },\n")).toBe(1)
      expect(phase982Rows('    name: 98.2,\n')).toBe(1)
      expect(
        phase982Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 98.2\n')
      ).toBe(1)
      expect(phase982Rows('[row({ deletedBy: 98.2 })]')).toBe(1)
      expect(phase982Rows('    deletedBy: 98.2,\n    name: 98.2,\n')).toBe(2)
    })

    it('98, 98.20, 982, other sub-phases, comments and why-strings are not counted', () => {
      expect(
        phase982Rows(
          '    deletedBy: 98,\n    deletedBy: 98.20\n    deletedBy: 98.21,\n    deletedBy: 982,\n'
        )
      ).toBe(0)
      expect(phase982Rows('    deletedBy: 98.3,\n    deletedBy: 98.4\n')).toBe(
        0
      )
      expect(phase982Rows('    // re-dated 98 -> 98.2\n')).toBe(0)
      expect(phase982Rows(' * moved to: 98.2\n')).toBe(0)
      expect(phase982Rows("    why: 'reads it until 98.2',\n")).toBe(0)
    })

    it('a planted 98.2 row in a temp file fails the detector, in both forms', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census982-'))
      try {
        const file = join(dir, 'plantedShimSchedule.test.ts')
        const real = texts.find(
          (t) => t.f === 'steamServicesShimSchedule.test.ts'
        )
        expect(real).toBeDefined()
        const text = real?.text ?? ''
        writeFileSync(
          file,
          `${text}\n  {\n    name: 'late',\n    deletedBy: 98.2\n  },\nconst late = [row({ deletedBy: 98.2 })]\n`
        )
        expect(pendingRows('x.ts', readFileSync(file, 'utf8'))).toBe(2)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a deleted mirror cell is excused only with its deleted set, and only in the mirror schedule', () => {
      const set =
        "const DELETED_IN_PHASE_98_2: ReadonlySet<string> = new Set([\n  'nile_library',\n  'nile_install_info'\n])\n"
      const cells = '  nile_library: 98.2,\n  nile_install_info: 98.2\n'
      expect(pendingRows(MIRROR_SCHEDULE, set + cells)).toBe(0)
      expect(pendingRows(MIRROR_SCHEDULE, cells)).toBe(2)
      expect(pendingRows('gogShimSchedule.test.ts', set + cells)).toBe(2)
      expect(
        pendingRows(MIRROR_SCHEDULE, `${set}${cells}  otherStore: 98.2,\n`)
      ).toBe(1)
    })

    it('a planted 98.2 ledger row is read, on one line or four; a row outside the const is not', () => {
      const rust = [
        'pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[',
        '    ("one", "98.2"),',
        '    (',
        '        "aVeryLongChannelName",',
        '        "98.3",',
        '    ),',
        '];',
        'planted.push(("outside", "98.2"));'
      ].join('\n')
      expect(ledgerRows(rust)).toEqual([
        ['one', '98.2'],
        ['aVeryLongChannelName', '98.3']
      ])
      expect(ledgerRows('const OTHER: u8 = 0;')).toBeNull()
    })

    it('a planted 98.2 owner is seen; a comment and another sub-phase are not', () => {
      expect(namesOwner982("type Owner = '98.2' | '98.3'\n")).toBe(true)
      expect(namesOwner982("  ...owned(\n    '98.2',\n")).toBe(true)
      expect(namesOwner982("// '98.2' is done\nconst a = '98.3'\n")).toBe(false)
    })

    it('a planted recorder file is seen; an empty folder and a Phase 88 helper are not', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census982-'))
      const plant = (file: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), '')
      }
      try {
        mkdirSync(join(dir, 'resetOracle', '__tests__'), { recursive: true })
        plant('launchOracle/baseEnv.ts')
        expect(survivingRecorders(dir)).toEqual([])
        plant('launchOracle/harness.ts')
        plant('moveOracle/__tests__/moveOracle.test.ts')
        expect(survivingRecorders(dir)).toEqual([
          'launchOracle/harness.ts',
          'moveOracle/__tests__/moveOracle.test.ts'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a product call of protectedRootsFor is seen; its definition, a comment and a test are not', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census982-'))
      const plant = (file: string, text: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), text)
      }
      try {
        plant('a/def.ts', 'export function protectedRootsFor(d: D) {}\n')
        plant('a/note.ts', '// protectedRootsFor(deps)\n')
        plant('a/__tests__/t.ts', 'protectedRootsFor(deps)\n')
        plant('testUtils/h.ts', 'protectedRootsFor(deps)\n')
        expect(protectedRootsCallers(dir)).toEqual([])
        plant('a/use.ts', 'const r = protectedRootsFor(deps)\n')
        expect(protectedRootsCallers(dir)).toEqual(['a/use.ts'])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
