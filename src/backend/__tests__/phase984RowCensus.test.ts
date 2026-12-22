/**
 * The Phase 98.4 deleted names (98.4-12, SC1, SC2, RET-01): none of the five names 98.4 deleted (`handleProtocolUrl`,
 * `quit_via_sidecar`, `SIDECAR_HEALTH_CHANNEL`, `QUIT_PROBE_TIMEOUT`, `processShortcut`) comes back in the product TypeScript
 * or in the shell's and the crates' Rust. Tests, fixtures and comments may still name them (the shell source gates assert their
 * absence by naming them), so the name scan reads product code only.
 *
 * 98.5-11 (2026-12-22): this file was also a row census over the schedule files (no row dated 98.4, no ledger row, no golden
 * recorder). The TS shim schedules are deleted with the backend, and `meta/__tests__/sidecarBackendAbsent.test.ts` holds the
 * ledger and recorder absence, so only the name checks stay.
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

const ROOT = join(__dirname, '..', '..', '..')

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

describe('phase 98.4 deleted names (98.4-12, SC1, SC2)', () => {
  it('none of the deleted names is named by product TypeScript', () => {
    const product = productTypeScript(ROOT, 'src')
    // A walk that read a handful of files would pass vacuously.
    // 787 -> 500 at 98.5-11 (2026-12-22): 98.5-09 and 98.5-10 deleted the sidecar backend and the rustInvoke contract.
    expect(product.length).toBeGreaterThan(500)
    expect(filesNaming(ROOT, product, DELETED_NAMES)).toEqual([])
  })

  it("none of the deleted names is named by the shell's or the crates' Rust", () => {
    const rust = rustSources(ROOT)
    expect(rust.length).toBeGreaterThan(300)
    expect(filesNaming(ROOT, rust, DELETED_NAMES)).toEqual([])
  })

  describe('self-tests', () => {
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
