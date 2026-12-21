/**
 * 98.3-16 (SC1, SC2, RET-01): the Phase 98.3 close-out census, the 98.2-25 shape (`phase982RowCensus.test.ts`). Phase 98.3 made
 * the bridge install, Verify, Stop, the 32-bit offer and the download queue's hand-off native, so nothing may still wait on it:
 *
 * - no schedule row of any `*ShimSchedule.test.ts`, `*PortComplete.test.ts` or `storeMirrorSchedule.test.ts` (discovered, not
 *   listed) is dated 98.3: keyed (`deletedBy: 98.3`, directly or as a `??` default), a tuple (`['name', 98.3]`), an own-line
 *   positional argument or a trailing one (`routerShim('x', 'Y', [], 98.3)`). `98.30` and `983` are not 98.3. Comment lines are
 *   skipped, and so are the vocabulary uses that name 98.3 as one phase among its siblings (a type union, the list of allowed
 *   phases, `byPhase(98.3)`, `deletedBy = 98.3` as a planted fixture's default);
 * - no row of the sidecar-served ledger (`src-tauri/src/sidecar_served_ledger.rs`) is owned by 98.3;
 * - the rustInvoke orphan census has no 98.3 owner;
 * - no 98.3 golden recorder outlives the TypeScript it drove (six under `src/backend/testUtils/`);
 * - none of the frames, files and the hand-off op 98.3 deleted came back: the product TypeScript names none of the seven
 *   deleted sidecar frames, the shell's Rust names none of the four deleted names, and the two hand-off files are gone.
 *
 * What stays is named, not skipped: the Rust sign-in owner still observes `steamSignInChanged` with `Forward::No` (no TypeScript
 * listener holds it), and the crates keep the `*MacArchVerdict` frame names the shell takes in process, so the Rust scan reads
 * only the four names no Rust code may keep, and the frame scan reads TypeScript.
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

/** A schedule row dated 98.3, in the four forms the schedules use. */
const PHASE_983_KEYED =
  /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?98\.3(?![\d.])/
const PHASE_983_TUPLE = /\[\s*['"][^'"]+['"]\s*,\s*98\.3\s*\]/
const PHASE_983_OWN_LINE = /^\s*98\.3,?\s*$/
const PHASE_983_TRAILING_ARG = /,\s*98\.3\s*\)/

/** The schedule and port-complete files: the same set the 98, 98.1 and 98.2 censuses read. */
const CENSUS_FILE =
  /(?:ShimSchedule\.test\.ts|PortComplete\.test\.ts)$|^storeMirrorSchedule\.test\.ts$/

/**
 * The files that held a 98.3 row when the plan started (the eight the plan counted, plus the Legendary and Nile schedules whose
 * install-info rows were dated by a positional argument); a census that reads none of them proves nothing.
 */
const HELD_98_3_ROWS = [
  'engineWineShimSchedule.test.ts',
  'gogShimSchedule.test.ts',
  'launchPortComplete.test.ts',
  'legendaryShimSchedule.test.ts',
  'nileShimSchedule.test.ts',
  'steamLibPortComplete.test.ts',
  'steamLibShimSchedule.test.ts',
  'steamServicesShimSchedule.test.ts',
  'storeMirrorSchedule.test.ts'
]

/** The recorders 98.3 added whose subject it then deleted. */
const DELETED_RECORDERS = [
  'bridgeDriverOracle',
  'steamSmallChannelsOracle',
  'repairOracle',
  'killOracle',
  'mac32OfferOracle',
  'steamCredentialsFlagOracle'
]

/** The sidecar frames 98.3 deleted (the bridge hand-off pair, the three mac-arch verdicts, the two Steam sign-in frames). */
const DELETED_FRAMES = [
  'downloadsBridgeRun',
  'downloadsBridgeCancel',
  'steamMacArchVerdict',
  'gogMacArchVerdict',
  'legendaryMacArchVerdict',
  'steamCredentialsMissingChanged',
  'steamSignInChanged'
]

/** The names no Rust code may keep: the hand-off pair, the hand-off's answer op and the flag frame. */
const DELETED_RUST_NAMES = [
  'downloadsBridgeRun',
  'downloadsBridgeCancel',
  'downloads_run_settled',
  'steamCredentialsMissingChanged'
]

/** The hand-off's two files, deleted in 98.3-07. */
const DELETED_FILES = [
  'src-tauri/src/downloads_handoff.rs',
  'src/backend/storeManagers/steam/downloadHandOff.ts'
]

/** Text lines that are not whole-line comments. */
function codeLines(text: string): string[] {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    return !(t.startsWith('//') || t.startsWith('*') || t.startsWith('/*'))
  })
}

function isPhase983Row(line: string): boolean {
  return (
    PHASE_983_KEYED.test(line) ||
    PHASE_983_TUPLE.test(line) ||
    PHASE_983_OWN_LINE.test(line) ||
    PHASE_983_TRAILING_ARG.test(line)
  )
}

/** The 98.3 rows in a schedule's text, comment lines excluded. */
function phase983Rows(text: string): number {
  return codeLines(text).filter(isPhase983Row).length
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

/** Whether the orphan census's code names 98.3: an owner entry or a member of its `Owner` type. */
function namesOwner983(text: string): boolean {
  return codeLines(text).some((line) => /['"]98\.3['"]/.test(line))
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

describe('phase 98.3 row census (98.3-16, SC1, SC2)', () => {
  const files = readdirSync(DIR)
    .filter((f) => CENSUS_FILE.test(f))
    .sort()
  const texts = files.map((f) => ({
    f,
    text: readFileSync(join(DIR, f), 'utf8')
  }))

  it('anti-vacuity: the census reads the schedule files that held a 98.3 row', () => {
    // 98.4-08 (2026-12-21): 35 -> 33, `sideloadShimSchedule.test.ts` and `steamLaunchShimSchedule.test.ts` are deleted (their schedules held no row once
    // the router pair, the Steam router and the launch shims went).
    // 35 files at 98-13, at 98.1-16, at 98.2-25 and at the start of 98.3.
    expect(files.length).toBeGreaterThanOrEqual(33)
    expect(files).toEqual(expect.arrayContaining(HELD_98_3_ROWS))
  })

  it('no schedule row is dated 98.3', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase983Rows(text) }))
    ).toEqual(texts.map(({ f }) => ({ f, rows: 0 })))
  })

  it('no sidecar-served ledger row is owned by 98.3', () => {
    const rows = ledgerRows(readFileSync(join(ROOT, LEDGER), 'utf8'))
    expect(rows).not.toBeNull()
    expect((rows ?? []).filter(([, owner]) => owner === '98.3')).toEqual([])
  })

  it('the rustInvoke orphan census has no 98.3 owner', () => {
    const text = readFileSync(join(DIR, ORPHAN_CENSUS), 'utf8')
    expect(text).toContain('type Owner =')
    expect(namesOwner983(text)).toBe(false)
  })

  it('no 98.3 recorder outlives the TypeScript it drove', () => {
    expect(survivingRecorders(RECORDERS)).toEqual([])
  })

  it('none of the deleted sidecar frames is named by product TypeScript', () => {
    const src = join(ROOT, 'src')
    const product = productTypeScript(ROOT, 'src')
    // A walk that read a handful of files would pass vacuously.
    // 800 -> 798 at 98.4-09 (2026-12-21): the app-shell flow module and its helpers are deleted; measured 799.
    // 799 -> 793 at 98.4-10 (2026-12-21): the OAuth capture and login seam family are deleted; measured 793.
    // 793 -> 788 at 98.4-11 (2026-12-21): the releases fetch, the wine releases listener, the app-folder step, the wine manager and Epic sign-in shims are deleted; measured 788.
    expect(product.length).toBeGreaterThan(787)
    expect(filesNaming(ROOT, product, DELETED_FRAMES)).toEqual([])
    expect(existsSync(src)).toBe(true)
  })

  it("none of the hand-off's deleted names is named by the shell's or the crates' Rust", () => {
    const rust = rustSources(ROOT)
    expect(rust.length).toBeGreaterThan(300)
    expect(filesNaming(ROOT, rust, DELETED_RUST_NAMES)).toEqual([])
  })

  it('the two hand-off files are gone', () => {
    expect(
      DELETED_FILES.filter((file) => existsSync(join(ROOT, file)))
    ).toEqual([])
  })

  describe('self-tests', () => {
    it('every row form of 98.3 is counted', () => {
      expect(phase983Rows('    deletedBy: 98.3,\n')).toBe(1)
      expect(phase983Rows('    deletedBy: 98.3\n')).toBe(1)
      expect(phase983Rows("  { name: 'x', usedBy: 98.3 },\n")).toBe(1)
      expect(phase983Rows('    name: 98.3,\n')).toBe(1)
      expect(
        phase983Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 98.3\n')
      ).toBe(1)
      expect(phase983Rows('[row({ deletedBy: 98.3 })]')).toBe(1)
      expect(phase983Rows("      ['legendaryGetInstallInfo', 98.3],\n")).toBe(1)
      expect(phase983Rows('    98.3\n')).toBe(1)
      expect(phase983Rows('    98.3,\n')).toBe(1)
      expect(phase983Rows("  routerShim('a', 'B', [], 98.3),\n")).toBe(1)
      expect(phase983Rows('    deletedBy: 98.3,\n    name: 98.3,\n')).toBe(2)
    })

    it('98, 98.30, 983, other sub-phases, comments, why-strings and vocabulary uses are not counted', () => {
      expect(
        phase983Rows(
          '    deletedBy: 98,\n    deletedBy: 98.30\n    deletedBy: 98.31,\n    deletedBy: 983,\n'
        )
      ).toBe(0)
      expect(phase983Rows('    deletedBy: 98.2,\n    deletedBy: 98.4\n')).toBe(
        0
      )
      expect(phase983Rows('    // re-dated 98 -> 98.3\n')).toBe(0)
      expect(phase983Rows(' * moved to: 98.3\n')).toBe(0)
      expect(phase983Rows("    why: 'reads it until 98.3',\n")).toBe(0)
      // The vocabulary a schedule keeps: a type union, the allowed phases, a phase lookup and a fixture default.
      expect(phase983Rows('    | 98.3\n')).toBe(0)
      expect(
        phase983Rows('[98, 98.1, 98.2, 98.3, 98.4, 98.5].flatMap(byPhase)')
      ).toBe(0)
      expect(phase983Rows('expect(byPhase(98.3)).toEqual([])')).toBe(0)
      expect(phase983Rows('  deletedBy = 98.3\n')).toBe(0)
    })

    it('a planted 98.3 row in a temp file fails the detector, in each form', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census983-'))
      try {
        const file = join(dir, 'plantedShimSchedule.test.ts')
        const real = texts.find(
          (t) => t.f === 'steamServicesShimSchedule.test.ts'
        )
        expect(real).toBeDefined()
        const text = real?.text ?? ''
        writeFileSync(
          file,
          `${text}\n  {\n    name: 'late',\n    deletedBy: 98.3\n  },\nconst late = [row({ deletedBy: 98.3 })]\n  libraryShim('x', 'Y',\n    98.3\n  ),\n`
        )
        expect(phase983Rows(readFileSync(file, 'utf8'))).toBe(3)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a planted 98.3 ledger row is read, on one line or four; a row outside the const is not', () => {
      const rust = [
        'pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[',
        '    ("one", "98.3"),',
        '    (',
        '        "aVeryLongChannelName",',
        '        "98.4",',
        '    ),',
        '];',
        'planted.push(("outside", "98.3"));'
      ].join('\n')
      expect(ledgerRows(rust)).toEqual([
        ['one', '98.3'],
        ['aVeryLongChannelName', '98.4']
      ])
      expect(ledgerRows('const OTHER: u8 = 0;')).toBeNull()
    })

    it('a planted 98.3 owner is seen; a comment and another sub-phase are not', () => {
      expect(namesOwner983("type Owner = '98.3' | '98.4'\n")).toBe(true)
      expect(namesOwner983("  ...owned(\n    '98.3',\n")).toBe(true)
      expect(namesOwner983("// '98.3' is done\nconst a = '98.4'\n")).toBe(false)
    })

    it('a planted recorder file is seen; an empty folder is not', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census983-'))
      const plant = (file: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), '')
      }
      try {
        mkdirSync(join(dir, 'killOracle', '__tests__'), { recursive: true })
        plant('launchOracle/baseEnv.ts')
        expect(survivingRecorders(dir)).toEqual([])
        plant('repairOracle/harness.ts')
        plant('mac32OfferOracle/__tests__/offer.test.ts')
        expect(survivingRecorders(dir)).toEqual([
          'mac32OfferOracle/__tests__/offer.test.ts',
          'repairOracle/harness.ts'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a deleted frame named in code is seen; a comment, a longer name and a test are not', () => {
      expect(
        namesWord("ipc.on('steamSignInChanged', l)", 'steamSignInChanged')
      ).toBe(true)
      expect(
        namesWord('// steamSignInChanged was deleted', 'steamSignInChanged')
      ).toBe(false)
      expect(namesWord(' * steamSignInChanged', 'steamSignInChanged')).toBe(
        false
      )
      expect(
        namesWord('const steamSignInChangedX = 1', 'steamSignInChanged')
      ).toBe(false)
      expect(
        namesWord('"downloads_run_settled"', 'downloads_run_settled')
      ).toBe(true)
      const dir = mkdtempSync(join(tmpdir(), 'census983-'))
      const plant = (file: string, text: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), text)
      }
      try {
        plant('src/a/use.ts', "send('gogMacArchVerdict')\n")
        plant('src/a/note.ts', '// gogMacArchVerdict\n')
        plant('src/a/__tests__/t.ts', "send('gogMacArchVerdict')\n")
        plant('src/a/t.test.ts', "send('gogMacArchVerdict')\n")
        plant('src/testUtils/h.ts', "send('gogMacArchVerdict')\n")
        plant('src/a/view.tsx', "send('gogMacArchVerdict')\n")
        const product = productTypeScript(dir, 'src')
        expect(product).toEqual([
          'src/a/note.ts',
          'src/a/use.ts',
          'src/a/view.tsx'
        ])
        expect(filesNaming(dir, product, DELETED_FRAMES)).toEqual([
          'src/a/use.ts: gogMacArchVerdict',
          'src/a/view.tsx: gogMacArchVerdict'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a planted Rust name is seen in the shell and in a crate, and nowhere else', () => {
      const dir = mkdtempSync(join(tmpdir(), 'census983-'))
      const plant = (file: string, text: string) => {
        mkdirSync(dirname(join(dir, file)), { recursive: true })
        writeFileSync(join(dir, file), text)
      }
      try {
        plant(
          'src-tauri/src/a.rs',
          'const OP: &str = "downloads_run_settled";\n'
        )
        plant('src-tauri/src/b.rs', '//! downloads_run_settled\n')
        plant(
          'src-tauri/crates/gamelib-x/src/c.rs',
          'const F: &str = "downloadsBridgeRun";\n'
        )
        plant(
          'src-tauri/crates/gamelib-x/tests/d.rs',
          'const F: &str = "downloadsBridgeRun";\n'
        )
        const rust = rustSources(dir)
        expect(rust).toEqual([
          'src-tauri/crates/gamelib-x/src/c.rs',
          'src-tauri/src/a.rs',
          'src-tauri/src/b.rs'
        ])
        expect(filesNaming(dir, rust, DELETED_RUST_NAMES)).toEqual([
          'src-tauri/crates/gamelib-x/src/c.rs: downloadsBridgeRun',
          'src-tauri/src/a.rs: downloads_run_settled'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
