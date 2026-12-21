/**
 * 98.4-12 (SC1, SC2, RET-01): the Phase 98.4 close-out census, the 98.3-16 shape (`phase983RowCensus.test.ts`). Phase 98.4 moved
 * the sign-in window, the capture and links, quit and boot into the shell, so nothing may still wait on it:
 *
 * - no schedule row of any `*ShimSchedule.test.ts`, `*PortComplete.test.ts` or `storeMirrorSchedule.test.ts` (discovered, not
 *   listed) is dated 98.4: keyed (`deletedBy: 98.4`, directly or as a `??` default), a tuple (`['name', 98.4]`), an own-line
 *   positional argument or a trailing one (`routerShim('x', 'Y', [], 98.4)`). `98.40` and `984` are not 98.4. Comment lines are
 *   skipped, and so are the vocabulary uses that name 98.4 as one phase among its siblings (a type union, the list of allowed
 *   phases, `byPhase(98.4)`, `deletedBy = 98.4` as a planted fixture's default);
 * - no row of the sidecar-served ledger (`src-tauri/src/sidecar_served_ledger.rs`) is owned by 98.4;
 * - the rustInvoke orphan census has no 98.4 owner;
 * - no 98.4 golden recorder outlives the TypeScript it drove (five under `src/backend/testUtils/`);
 * - none of the names 98.4 deleted came back: the product TypeScript and the shell's and crates' Rust name none of the five
 *   (`handleProtocolUrl`, `quit_via_sidecar`, `SIDECAR_HEALTH_CHANNEL`, `QUIT_PROBE_TIMEOUT`, `processShortcut`).
 *
 * What 98.4-12 did with each row it found is in its SUMMARY: a row whose subject had no production caller was deleted with its
 * subject; the rest are re-dated to 98.5 with a why that names the live production TypeScript caller (the sidecar boot,
 * `sidecar/bootstrap.ts`, builds each of them, and 98.5 removes the boot). Tests, fixtures and comments may still name the five
 * names above (the shell source gates assert their absence by naming them), so the name scan reads product code only.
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
const RECORDERS = join(DIR, '..', 'testUtils')

/** A schedule row dated 98.4, in the four forms the schedules use. */
const PHASE_984_KEYED =
  /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?98\.4(?![\d.])/
const PHASE_984_TUPLE = /\[\s*['"][^'"]+['"]\s*,\s*98\.4\s*\]/
const PHASE_984_OWN_LINE = /^\s*98\.4,?\s*$/
const PHASE_984_TRAILING_ARG = /,\s*98\.4\s*\)/

/** The schedule and port-complete files: the same set the 98, 98.1, 98.2 and 98.3 censuses read. */
const CENSUS_FILE =
  /(?:ShimSchedule\.test\.ts|PortComplete\.test\.ts)$|^storeMirrorSchedule\.test\.ts$/

/**
 * The files that held a 98.4 row when the plan started; a census that reads none of them proves nothing. The plan counted ten:
 * `sideloadShimSchedule.test.ts` and `steamLaunchShimSchedule.test.ts` were already deleted at 98.4-08, and
 * `humbleShortcutsShimSchedule.test.ts` held no row by the time this plan ran, so the seven that did are named.
 */
const HELD_98_4_ROWS = [
  'engineWineShimSchedule.test.ts',
  'gogShimSchedule.test.ts',
  'launchPortComplete.test.ts',
  'legendaryShimSchedule.test.ts',
  'nileShimSchedule.test.ts',
  'steamServicesShimSchedule.test.ts',
  'storeMirrorSchedule.test.ts'
]

/** The recorders 98.4 added whose subject it then deleted. */
const DELETED_RECORDERS = [
  'linksOracle',
  'quitOracle',
  'oauthCaptureOracle',
  'appShellOracle',
  'bootJobsOracle'
]

/** The names 98.4 deleted from the sidecar and the shell: the link handler, the quit's sidecar probe and its constants, the shortcut processor. */
const DELETED_NAMES = [
  'handleProtocolUrl',
  'quit_via_sidecar',
  'SIDECAR_HEALTH_CHANNEL',
  'QUIT_PROBE_TIMEOUT',
  'processShortcut'
]

/** Text lines that are not whole-line comments. */
function codeLines(text: string): string[] {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
  })
}

function isPhase984Row(line: string): boolean {
  return (
    PHASE_984_KEYED.test(line) ||
    PHASE_984_TUPLE.test(line) ||
    PHASE_984_OWN_LINE.test(line) ||
    PHASE_984_TRAILING_ARG.test(line)
  )
}

/** The 98.4 rows in a schedule's text, comment lines excluded. */
function phase984Rows(text: string): number {
  return codeLines(text).filter(isPhase984Row).length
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

/** Whether the orphan census's code names 98.4: an owner entry or a member of its `Owner` type. */
function namesOwner984(text: string): boolean {
  return codeLines(text).some((line) => /['"]98\.4['"]/.test(line))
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
  return DELETED_RECORDERS.flatMap((name) => filesUnder(base, name)).sort()
}

/** Whether a non-comment line names `name` as a whole word. */
function namesWord(text: string, name: string): boolean {
  const word = new RegExp(`(?<![\\w$])${name}(?![\\w$])`)
  return codeLines(text).some((line) => word.test(line))
}

/** The repo-relative files under `base` (a source tree) whose non-comment lines name one of `names`, as `file: name`. */
function filesNaming(
  base: string,
  files: readonly string[],
  names: readonly string[]
): string[] {
  return files
    .flatMap((file) => {
      const text = readFileSync(join(base, file), 'utf8')
      return names
        .filter((name) => namesWord(text, name))
        .map((name) => `${file}: ${name}`)
    })
    .sort()
}

/** Product TypeScript: no test, no test harness, no fixture. */
function productTypeScript(base: string, dir: string): string[] {
  return filesUnder(base, dir)
    .filter((file) => /\.(ts|tsx)$/.test(file))
    .filter((file) => !/\.test\.tsx?$/.test(file))
    .filter((file) => !/(^|\/)(__tests__|testUtils|node_modules)\//.test(file))
}

/** The shell's and the crates' Rust sources. */
function rustSources(base: string): string[] {
  return [
    ...filesUnder(base, 'src-tauri/src'),
    ...filesUnder(base, 'src-tauri/crates').filter((f) => f.includes('/src/'))
  ]
    .filter((file) => file.endsWith('.rs'))
    .sort()
}

describe('phase 98.4 row census (98.4-12, SC1, SC2)', () => {
  const files = readdirSync(DIR)
    .filter((f) => CENSUS_FILE.test(f))
    .sort()
  const texts = files.map((f) => ({
    f,
    text: readFileSync(join(DIR, f), 'utf8')
  }))

  it('anti-vacuity: the census reads the schedule files that held a 98.4 row', () => {
    // 33 files at the start of 98.4-12 (98.4-08 took it from 35 to 33).
    expect(files.length).toBeGreaterThanOrEqual(33)
    expect(files).toEqual(expect.arrayContaining(HELD_98_4_ROWS))
  })

  it('no schedule row is dated 98.4', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase984Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('no sidecar-served ledger row is owned by 98.4', () => {
    const rows = ledgerRows(readFileSync(join(ROOT, LEDGER), 'utf8'))
    expect(rows).not.toBeNull()
    expect((rows ?? []).filter(([, owner]) => owner === '98.4')).toEqual([])
  })

  it('the rustInvoke orphan census has no 98.4 owner', () => {
    const text = readFileSync(join(DIR, ORPHAN_CENSUS), 'utf8')
    expect(text).toContain('type Owner =')
    expect(namesOwner984(text)).toBe(false)
  })

  it('no 98.4 recorder outlives the TypeScript it drove', () => {
    expect(survivingRecorders(RECORDERS)).toEqual([])
  })

  it('none of the deleted names is named by product TypeScript', () => {
    const product = productTypeScript(ROOT, 'src')
    // A walk that read a handful of files would pass vacuously.
    // 98.4-12 (2026-12-21): the floor is the count measured at the end of the plan; the walk read 788 at 98.4-11 and still reads 788.
    expect(product.length).toBeGreaterThan(787)
    expect(filesNaming(ROOT, product, DELETED_NAMES)).toEqual([])
  })

  it("none of the deleted names is named by the shell's or the crates' Rust", () => {
    const rust = rustSources(ROOT)
    expect(rust.length).toBeGreaterThan(300)
    expect(filesNaming(ROOT, rust, DELETED_NAMES)).toEqual([])
  })

  describe('self-tests', () => {
    it('every row form of 98.4 is counted', () => {
      expect(phase984Rows('    deletedBy: 98.4,\n')).toBe(1)
      expect(phase984Rows('    deletedBy: 98.4\n')).toBe(1)
      expect(phase984Rows("  { name: 'x', usedBy: 98.4 },\n")).toBe(1)
      expect(phase984Rows('    name: 98.4,\n')).toBe(1)
      expect(
        phase984Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 98.4\n')
      ).toBe(1)
      expect(phase984Rows('[row({ deletedBy: 98.4 })]')).toBe(1)
      expect(phase984Rows("      ['legendaryGetInstallInfo', 98.4],\n")).toBe(1)
      expect(phase984Rows('    98.4\n')).toBe(1)
      expect(phase984Rows('    98.4,\n')).toBe(1)
      expect(phase984Rows("  routerShim('a', 'B', [], 98.4),\n")).toBe(1)
      expect(phase984Rows('    deletedBy: 98.4,\n    name: 98.4,\n')).toBe(2)
    })

    it('98, 98.40, 984, other sub-phases, comments, why-strings and vocabulary uses are not counted', () => {
      expect(
        phase984Rows(
          '    deletedBy: 98,\n    deletedBy: 98.40\n    deletedBy: 98.41,\n    deletedBy: 984,\n'
        )
      ).toBe(0)
      expect(phase984Rows('    deletedBy: 98.3,\n    deletedBy: 98.5\n')).toBe(
        0
      )
      expect(phase984Rows('    // re-dated 98 -> 98.4\n')).toBe(0)
      expect(phase984Rows(' * moved to: 98.4\n')).toBe(0)
      expect(phase984Rows("    why: 'reads it until 98.4',\n")).toBe(0)
      // The vocabulary a schedule keeps: a type union, the allowed phases, a phase lookup and a fixture default.
      expect(phase984Rows('    | 98.4\n')).toBe(0)
      expect(
        phase984Rows('[98, 98.1, 98.2, 98.3, 98.4, 98.5].flatMap(byPhase)')
      ).toBe(0)
      expect(phase984Rows('expect(byPhase(98.4)).toEqual([])')).toBe(0)
      expect(phase984Rows('  deletedBy = 98.4\n')).toBe(0)
    })

    it('a planted 98.4 row in a temp file fails the detector, in each form', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census984-'))
      try {
        const file = join(dir, 'plantedShimSchedule.test.ts')
        const real = texts.find(
          (t) => t.f === 'steamServicesShimSchedule.test.ts'
        )
        expect(real).toBeDefined()
        const text = real?.text ?? ''
        writeFileSync(
          file,
          `${text}\n  {\n    name: 'late',\n    deletedBy: 98.4\n  },\nconst late = [row({ deletedBy: 98.4 })]\n  libraryShim('x', 'Y',\n    98.4\n  ),\n`
        )
        expect(phase984Rows(readFileSync(file, 'utf8'))).toBe(3)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a planted 98.4 ledger row is read, on one line or four; a row outside the const is not', () => {
      const rust = [
        'pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[',
        '    ("one", "98.4"),',
        '    (',
        '        "aVeryLongChannelName",',
        '        "98.5",',
        '    ),',
        '];',
        'planted.push(("outside", "98.4"));'
      ].join('\n')
      expect(ledgerRows(rust)).toEqual([
        ['one', '98.4'],
        ['aVeryLongChannelName', '98.5']
      ])
      expect(ledgerRows('const OTHER: u8 = 0;')).toBeNull()
    })

    it('a planted 98.4 owner is seen; a comment and another sub-phase are not', () => {
      expect(namesOwner984("type Owner = '98.4' | '98.5'\n")).toBe(true)
      expect(namesOwner984("  ...owned(\n    '98.4',\n")).toBe(true)
      expect(namesOwner984("// '98.4' is done\nconst a = '98.5'\n")).toBe(false)
    })

    it('a planted recorder file is seen; an empty folder is not', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census984-'))
      const plant = (file: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), '')
      }
      try {
        mkdirSync(join(dir, 'quitOracle', '__tests__'), { recursive: true })
        plant('launchOracle/baseEnv.ts')
        expect(survivingRecorders(dir)).toEqual([])
        plant('linksOracle/harness.ts')
        plant('bootJobsOracle/__tests__/jobs.test.ts')
        expect(survivingRecorders(dir)).toEqual([
          'bootJobsOracle/__tests__/jobs.test.ts',
          'linksOracle/harness.ts'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a deleted name named in code is seen; a comment, a longer name and a test are not', () => {
      expect(
        namesWord("ipc.on('handleProtocolUrl', l)", 'handleProtocolUrl')
      ).toBe(true)
      expect(
        namesWord('// handleProtocolUrl was deleted', 'handleProtocolUrl')
      ).toBe(false)
      expect(namesWord(' * handleProtocolUrl', 'handleProtocolUrl')).toBe(false)
      expect(
        namesWord('const handleProtocolUrlX = 1', 'handleProtocolUrl')
      ).toBe(false)
      expect(namesWord('fn quit_via_sidecar() {}', 'quit_via_sidecar')).toBe(
        true
      )
      const dir = mkdtempSync(join(tmpdir(), 'census984-'))
      const plant = (file: string, text: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), text)
      }
      try {
        plant('src/a/use.ts', 'processShortcut(x)\n')
        plant('src/a/note.ts', '// processShortcut\n')
        plant('src/a/__tests__/t.ts', 'processShortcut(x)\n')
        plant('src/a/t.test.ts', 'processShortcut(x)\n')
        plant('src/testUtils/h.ts', 'processShortcut(x)\n')
        plant('src/a/view.tsx', 'processShortcut(x)\n')
        const product = productTypeScript(dir, 'src')
        expect(product).toEqual([
          'src/a/note.ts',
          'src/a/use.ts',
          'src/a/view.tsx'
        ])
        expect(filesNaming(dir, product, DELETED_NAMES)).toEqual([
          'src/a/use.ts: processShortcut',
          'src/a/view.tsx: processShortcut'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a planted Rust name is seen in the shell and in a crate, and nowhere else', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census984-'))
      const plant = (file: string, text: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), text)
      }
      try {
        plant('src-tauri/src/a.rs', 'const C: u64 = QUIT_PROBE_TIMEOUT;\n')
        plant('src-tauri/src/b.rs', '//! QUIT_PROBE_TIMEOUT\n')
        plant(
          'src-tauri/crates/gamelib-x/src/c.rs',
          'const F: &str = SIDECAR_HEALTH_CHANNEL;\n'
        )
        plant(
          'src-tauri/crates/gamelib-x/tests/d.rs',
          'const F: &str = SIDECAR_HEALTH_CHANNEL;\n'
        )
        const rust = rustSources(dir)
        expect(rust).toEqual([
          'src-tauri/crates/gamelib-x/src/c.rs',
          'src-tauri/src/a.rs',
          'src-tauri/src/b.rs'
        ])
        expect(filesNaming(dir, rust, DELETED_NAMES)).toEqual([
          'src-tauri/crates/gamelib-x/src/c.rs: SIDECAR_HEALTH_CHANNEL',
          'src-tauri/src/a.rs: QUIT_PROBE_TIMEOUT'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
