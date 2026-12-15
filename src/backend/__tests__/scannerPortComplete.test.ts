/**
 * Phase 63 D-13 deletion gate: the executable scanners exist only in Rust
 * (crates/gamelib-scan). Fails if a deleted TS parser, the fallback flag, or an
 * app-side objdump use comes back.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')

const DELETED = [
  'src/backend/scanners/scannerImpl.ts',
  'src/backend/scanners/legacyTsScanners.ts',
  'src/backend/scanners/legacyMachoParse.ts',
  'src/backend/scanners/scanNormalize.ts',
  'src/backend/storeManagers/steam/bridge/peSections.ts',
  'src/backend/storeManagers/steam/bridge/peSteamDrm.ts',
  'meta/genScanFixtures.ts',
  'meta/scannerParitySweep.ts'
]

const FORBIDDEN = [
  'GAMELIB_SCANNER_',
  'OBJDUMP_BIN',
  "'/usr/bin/objdump'",
  'parsePeSectionNames',
  'readPeSteamApiDelayImports(',
  'parseMachODefinedExternals',
  'runScanner('
]

/** Floor on files scanned (D-05): the original `>= 500`. Never lower. */
const SCANNED_FILES_FLOOR = 500

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx)$/.test(e.name)) out.push(full)
  }
}

const stripComments = (src: string): string =>
  src
    .split('\n')
    .filter((l) => !/^\s*(\/\/|\/?\*)/.test(l))
    .join('\n')

/** An objdump binary named in code (a path, a constant or a bare spawn); a comment does not count. */
const hasObjdump = (src: string): boolean => /objdump/i.test(stripComments(src))

describe('scanner port complete (D-13)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  for (const f of readdirSync(join(ROOT, 'meta'))) {
    if (f.endsWith('.ts')) {
      files.push(join(ROOT, 'meta', f))
    }
  }

  it.each(DELETED)('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it('no deleted parser, flag or app-side objdump use remains', () => {
    const hits: string[] = []
    for (const f of files) {
      const src = stripComments(readFileSync(f, 'utf8'))
      for (const needle of FORBIDDEN) {
        if (src.includes(needle)) hits.push(`${relative(ROOT, f)}: ${needle}`)
      }
    }
    expect(hits).toEqual([])
  })

  it('the census is held to the same rule: its source holds no objdump binary path', () => {
    const census = files.filter((f) => /bridgeCensus\.ts$/.test(f))
    expect(census).toHaveLength(1)
    const [path] = census
    if (path === undefined) throw new Error('bridgeCensus is not in the walk')
    expect(hasObjdump(readFileSync(path, 'utf8'))).toBe(false)
  })

  it('the objdump needle catches a planted spawn and ignores a comment', () => {
    expect(
      hasObjdump(
        "const BIN = '/usr/bin/objdump'\nspawnSync(BIN, ['--private-headers', exe])"
      )
    ).toBe(true)
    expect(hasObjdump("spawnSync('objdump', ['-p', exe])")).toBe(true)
    expect(hasObjdump('// the census spawns no objdump\nconst x = 1')).toBe(
      false
    )
    expect(hasObjdump('/**\n * objdump was retired\n */\nconst x = 1')).toBe(
      false
    )
  })

  it('keeps the permanent Rust regression fixtures', () => {
    expect(
      existsSync(
        join(ROOT, 'src-tauri/crates/gamelib-scan/tests/fixtures/expected.json')
      )
    ).toBe(true)
  })

  it('anti-vacuity: the walk scanned a real tree', () => {
    assertAtOrAboveFloor(
      'scannerPortComplete files',
      files.length,
      SCANNED_FILES_FLOOR
    )
    expect(files.length).toBeGreaterThanOrEqual(500)
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'scannerPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/scannerPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
