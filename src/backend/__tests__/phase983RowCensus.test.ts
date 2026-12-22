/**
 * The Phase 98.3 deleted names (98.3-16, SC1, SC2, RET-01): none of the frames, files and the hand-off op 98.3 deleted comes
 * back. The product TypeScript names none of the seven deleted sidecar frames, the shell's and the crates' Rust name none of
 * the four deleted names, and the two hand-off files are gone.
 *
 * What stays is named, not skipped: the Rust sign-in owner still observes `steamSignInChanged` with `Forward::No` (no TypeScript
 * listener holds it), and the crates keep the `*MacArchVerdict` frame names the shell takes in process, so the Rust scan reads
 * only the four names no Rust code may keep, and the frame scan reads TypeScript.
 *
 * 98.5-11 (2026-12-22): this file was also a row census over the schedule files (no row dated 98.3, no ledger row, no golden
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

describe('phase 98.3 deleted names (98.3-16, SC1, SC2)', () => {
  it('none of the deleted sidecar frames is named by product TypeScript', () => {
    const src = join(ROOT, 'src')
    const product = productTypeScript(ROOT, 'src')
    // A walk that read a handful of files would pass vacuously.
    // 787 -> 500 at 98.5-11 (2026-12-22): 98.5-09 and 98.5-10 deleted the sidecar backend and the rustInvoke contract.
    expect(product.length).toBeGreaterThan(500)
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
