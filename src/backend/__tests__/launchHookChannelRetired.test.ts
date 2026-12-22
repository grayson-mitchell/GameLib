/**
 * 98.2-01 (SC1): the source census for the retired launch hook channel. The Rust launch funnel once asked the TS library
 * managers for its hooks over a sidecar channel; every hook is now Rust's, and the channel, the TS handler and the empty
 * per-runner hook table are deleted. This fails if one of their names comes back in code.
 *
 * It reads the non-test TypeScript under `src/` and the Rust under `src-tauri/src/`. Comment lines are skipped, so history
 * may still be told there.
 */
import {
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')

/** Each retired name is built from two parts, so this file's own text is never a hit. */
const RETIRED_NAMES: readonly string[] = [
  ['launch', 'ManagerCall'],
  ['presence', 'HookRunner'],
  ['answer', 'FunnelHook'],
  ['build', 'LaunchHooks'],
  ['Store', 'LaunchHooks']
].map((parts) => parts.join(''))

interface Walked {
  /** How many source files were read. */
  read: number
  /** `path:line: name` of every code line that names something retired. */
  hits: string[]
}

/** Whether `line` is a whole comment line. */
function isComment(line: string): boolean {
  const t = line.trimStart()
  return t.startsWith('//') || t.startsWith('*') || t.startsWith('/*')
}

/** Reads every file under `dir` that `wanted` accepts, adding its retired-name hits to `into`. */
function walk(
  dir: string,
  wanted: (path: string) => boolean,
  base: string,
  into: Walked
): Walked {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      if (entry.name !== 'node_modules' && entry.name !== '__tests__') {
        walk(path, wanted, base, into)
      }
      continue
    }
    if (!wanted(path)) continue
    into.read += 1
    readFileSync(path, 'utf8')
      .split('\n')
      .forEach((line, index) => {
        if (isComment(line)) return
        for (const name of RETIRED_NAMES) {
          if (line.includes(name)) {
            into.hits.push(`${relative(base, path)}:${index + 1}: ${name}`)
          }
        }
      })
  }
  return into
}

const isTypeScript = (path: string): boolean =>
  /\.tsx?$/.test(path) && !/\.test\.tsx?$/.test(path)
const isRust = (path: string): boolean => path.endsWith('.rs')

describe('the retired launch hook channel stays retired (98.2-01)', () => {
  it('no code line under src/ or src-tauri/src/ names it', () => {
    const found: Walked = { read: 0, hits: [] }
    walk(join(ROOT, 'src'), isTypeScript, ROOT, found)
    const typeScriptFiles = found.read
    walk(join(ROOT, 'src-tauri', 'src'), isRust, ROOT, found)

    expect(found.hits).toEqual([])
    // Anti-vacuity: a walk that read nothing would pass the line above.
    expect(found.read).toBeGreaterThan(500)
    expect(typeScriptFiles).toBeGreaterThan(0)
    expect(found.read).toBeGreaterThan(typeScriptFiles)
  })

  describe('the walk itself', () => {
    let dir: string

    beforeEach(() => {
      dir = mkdtempSync(join(tmpdir(), 'hook-census-'))
    })

    afterEach(() => {
      rmSync(dir, { recursive: true, force: true })
    })

    it.each(RETIRED_NAMES)('catches %s on a code line', (name) => {
      mkdirSync(join(dir, 'nested'))
      writeFileSync(
        join(dir, 'nested', 'planted.ts'),
        `\nipc.handle('${name}')`
      )

      const found = walk(dir, isTypeScript, dir, { read: 0, hits: [] })

      expect(found.read).toBe(1)
      expect(found.hits).toEqual([`${join('nested', 'planted.ts')}:2: ${name}`])
    })

    it.each(RETIRED_NAMES)('leaves %s in a comment alone', (name) => {
      writeFileSync(
        join(dir, 'planted.rs'),
        [`// ${name}`, `    /// ${name}`, `/* ${name}`, ` * ${name}`].join('\n')
      )

      const found = walk(dir, isRust, dir, { read: 0, hits: [] })

      expect(found).toEqual({ read: 1, hits: [] })
    })
  })
})
