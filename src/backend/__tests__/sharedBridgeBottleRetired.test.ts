/**
 * Gap G-95-3 gate: no production code path, TypeScript or Rust, looks up the bare shared bridge bottle.
 *
 * The user decided to drop the legacy bottle. GameLib has no users yet, so there is no back-compat: the shared
 * `GameLibSteamBridge` bottle is retired, and a title lives only in its own `GameLibSteamBridge-<appId>` bottle. The
 * UAT `missing` list asks for "a gate test that no code path looks up the bare shared bottle". 95-17 to 95-22 removed
 * the lookups; this keeps them from coming back, in either language.
 *
 * Scanned (non-test production source): every .ts, .tsx, .cjs and .js file under `src` and `meta` (`__tests__`,
 * `*.test.*` and `src/backend/testUtils/` excluded), and every .rs file under `src-tauri/src` and each
 * `src-tauri/crates/<crate>/src`. Each `#[cfg(test)]`-decorated item of a Rust file is cut out (the item, not the
 * rest of the file after the first one), and comments are stripped
 * (block comments, then whole-line `//`, `///` and `//!`), as `steamBridgeInstallPortComplete.test.ts` does.
 *
 * Rules (the only allowed forms are the ones named here; a hit is fixed in the source, never by widening a form):
 * - R1 `DEFAULT_BRIDGE_BOTTLE_NAME` is used only as a per-game prefix or to spell the Bottles directory. After the
 *   allowed forms are removed, any remaining `\bDEFAULT_BRIDGE_BOTTLE_NAME\b` is a hit. Allowed: its two definitions
 *   (`bottle.ts`, `bridge_facts.rs`, in those files only); an import or `use` specifier; the prefix forms
 *   `${DEFAULT_BRIDGE_BOTTLE_NAME}-` and `{DEFAULT_BRIDGE_BOTTLE_NAME}-` (the per-game name, the per-game RegExp, the
 *   Rust `format!`); and `dirname(getBottleDir(<arg>, DEFAULT_BRIDGE_BOTTLE_NAME))`, only in `bridgeBottle.ts`
 *   (`crossoverBottlesRoot`, which takes the parent of a name and looks no bottle up).
 * - R2 a string literal that is exactly `GameLibSteamBridge`, or a path segment of one (the name between quotes or
 *   path separators), is a hit, except the two definition lines. `GameLibSteamBridge-` (the per-game prefix) and
 *   `GameLibSteamBridgeShim` (the shim marker) are different names and do not fire.
 * - R3 any mention of `resolveBridgeBottleName` (the deleted resolver that fell back to the shared bottle) is a hit.
 *
 * What it cannot see, honestly: a bottle name assembled at runtime from parts (`'GameLib' + 'SteamBridge'`), and test
 * code (excluded on purpose: tests seed the retired bottle to prove it is ignored). The planted cases below prove each
 * rule can fail, and the scan floor proves the walk read a real tree. This file names the bare literal by design, so it
 * is excluded from its own scan (it sits in `__tests__`, which the walk skips, and `SELF` says so a second time).
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const SELF = join(__dirname, 'sharedBridgeBottleRetired.test.ts')
const TESTUTILS = join(ROOT, 'src/backend/testUtils')

const BOTTLE_TS = 'src/backend/storeManagers/steam/bottle.ts'
const BRIDGE_BOTTLE_TS = 'src/backend/storeManagers/steam/bridgeBottle.ts'
const BRIDGE_FACTS_RS =
  'src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs'

/**
 * Floor on files scanned: the walk read 1,811 files when measured at plan time (2026-12-08): 1,174 non-test TS, TSX,
 * CJS and JS files under src and meta, and 637 .rs files under src-tauri/src and src-tauri/crates/*\/src. Rounded down
 * to a hundred. Never lower.
 */
const SCANNED_FILES_FLOOR = 1800

/**
 * Floor on Rust lines scanned (comments stripped, `#[cfg(test)]` items cut): 187,549 across 637 files when measured
 * (2026-12-08). The first-`#[cfg(test)]` cut it replaced left about 23,000 fewer, so this floor fails that cut. Never
 * lower.
 */
const RUST_LINES_FLOOR = 180000

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that
    // lists the file and then reads it after the unlink died with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    if (/\.test\.(ts|tsx)$/.test(e.name)) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) {
      if (full === TESTUTILS) continue
      walk(full, out)
    } else if (/\.(ts|tsx|cjs|js|rs)$/.test(e.name)) out.push(full)
  }
}

/** Block comments, then whole-line `//` comments (Rust `///` and `//!` docs included). */
const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

/**
 * The end (exclusive) of the Rust item or statement that starts at `from`, which is just past a `#[cfg(test)]`
 * attribute. Other attributes in front of it are part of the item. The item ends at the first `;` or the first
 * closing `}` that leaves every bracket balanced. Comments, string and raw-string literals, char literals and
 * lifetimes are skipped so a brace inside one does not count. An item that never closes throws: a gate that cut
 * to the end of a file on a parse failure would be blind exactly where it failed.
 */
function endOfRustItem(src: string, from: number): number {
  let depth = 0
  let i = from
  const n = src.length
  while (i < n) {
    const c = src[i]
    const next = src[i + 1]
    if (c === '/' && next === '/') {
      const eol = src.indexOf('\n', i)
      i = eol === -1 ? n : eol
    } else if (c === '/' && next === '*') {
      let nest = 1
      i += 2
      while (i < n && nest > 0) {
        if (src[i] === '/' && src[i + 1] === '*') {
          nest += 1
          i += 2
        } else if (src[i] === '*' && src[i + 1] === '/') {
          nest -= 1
          i += 2
        } else i += 1
      }
    } else if (
      (c === 'r' || (c === 'b' && next === 'r')) &&
      !/[A-Za-z0-9_]/.test(src[i - 1] ?? ' ') &&
      /^b?r#*"/.test(src.slice(i, i + 40))
    ) {
      const open = /^b?r(#*)"/.exec(src.slice(i, i + 40))
      const close = `"${open?.[1] ?? ''}`
      const at = src.indexOf(close, i + (open?.[0].length ?? 1))
      i = at === -1 ? n : at + close.length
    } else if (c === '"') {
      i += 1
      while (i < n && src[i] !== '"') i += src[i] === '\\' ? 2 : 1
      i += 1
    } else if (c === "'") {
      if (next === '\\') {
        const end = src.indexOf("'", i + 3)
        i = end === -1 ? n : end + 1
      } else if (src[i + 2] === "'") i += 3
      else if (/[\uD800-\uDBFF]/.test(next ?? '') && src[i + 3] === "'") i += 4
      else i += 1 // a lifetime
    } else if (c === '(' || c === '[' || c === '{') {
      depth += 1
      i += 1
    } else if (c === ')' || c === ']') {
      depth -= 1
      i += 1
    } else if (c === '}') {
      depth -= 1
      i += 1
      if (depth === 0) return i
    } else if (c === ';' && depth === 0) {
      return i + 1
    } else i += 1
  }
  throw new Error(
    `a #[cfg(test)] item at offset ${from} never closes: the gate cannot tell where the test-only code ends`
  )
}

/**
 * A Rust file's production half: the file with every `#[cfg(test)]`-decorated item cut out, and nothing else.
 * It used to cut at the first `#[cfg(test)]` line to the end of the file, which left everything after a
 * test-only helper, `use`, `impl` or `const` unscanned (WR-08). A `#[cfg(test)]` inside an item already cut is
 * part of that cut.
 */
const cutRustTests = (src: string): string => {
  const attribute = /^[ \t]*#\[cfg\(test\)\]/gm
  let out = ''
  let at = 0
  for (let m = attribute.exec(src); m; m = attribute.exec(src)) {
    if (m.index < at) continue
    out += src.slice(at, m.index)
    at = endOfRustItem(src, m.index + m[0].length)
    attribute.lastIndex = at
  }
  return out + src.slice(at)
}

const NAME = 'DEFAULT_BRIDGE_BOTTLE_NAME'

/** The two definition lines, each allowed only in its own file. */
const TS_DEFINITION = new RegExp(
  `\\bexport\\s+const\\s+${NAME}\\s*=\\s*(['"])GameLibSteamBridge\\1`,
  'g'
)
const RS_DEFINITION = new RegExp(
  `\\bpub\\s+const\\s+${NAME}\\s*:\\s*&str\\s*=\\s*"GameLibSteamBridge"\\s*;`,
  'g'
)
/** `import { A, DEFAULT_BRIDGE_BOTTLE_NAME } from '...'` (and `export { ... } from`), spanning lines. */
const TS_IMPORT =
  /\b(?:import|export)\s+(?:type\s+)?\{[^}]*\}\s*from\s*['"][^'"]+['"]/g
/** `use a::b::{C, DEFAULT_BRIDGE_BOTTLE_NAME};` and `use a::DEFAULT_BRIDGE_BOTTLE_NAME;`, spanning lines. */
const RS_USE = /\buse\s+[\w:{},\s*]+;/g
/** The per-game prefix: `${NAME}-` in a template and `{NAME}-` in a Rust format string. */
const PREFIX_FORM = new RegExp(`\\$?\\{${NAME}\\}-`, 'g')
const DIRNAME_IDIOM = new RegExp(
  `dirname\\(getBottleDir\\(\\s*[\\w.]+\\s*,\\s*${NAME}\\s*\\)\\)`,
  'g'
)

const R1 = new RegExp(`\\b${NAME}\\b`)
/** The bare name as a whole literal, or as a path segment between separators. */
const R2 = /['"\x60/\\]GameLibSteamBridge['"\x60/\\]/
const R3 = /\bresolveBridgeBottleName\b/

/** What the rules read: the production half of a file, comments stripped. */
const scanText = (src: string, rel: string): string => {
  const prod = rel.endsWith('.rs') ? cutRustTests(src) : src
  return stripComments(prod)
}

/** The rules that fire on one file's source, `rel` being its repo-relative path. */
function findHits(src: string, rel: string): string[] {
  let code = scanText(src, rel)
  if (rel === BOTTLE_TS) code = code.replace(TS_DEFINITION, '')
  if (rel === BRIDGE_FACTS_RS) code = code.replace(RS_DEFINITION, '')
  code = rel.endsWith('.rs')
    ? code.replace(RS_USE, '')
    : code.replace(TS_IMPORT, '')
  code = code.replace(PREFIX_FORM, '')
  if (rel === BRIDGE_BOTTLE_TS) code = code.replace(DIRNAME_IDIOM, '')
  const hits: string[] = []
  if (R1.test(code)) hits.push('R1 DEFAULT_BRIDGE_BOTTLE_NAME used as a lookup')
  if (R2.test(code)) hits.push('R2 bare GameLibSteamBridge literal')
  if (R3.test(code)) hits.push('R3 resolveBridgeBottleName')
  return hits
}

/** `src` and `meta` for TS and JS, plus the shell's `src` and every crate's `src` for Rust. */
function liveFiles(): string[] {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  walk(join(ROOT, 'src-tauri/src'), files)
  const crates = join(ROOT, 'src-tauri/crates')
  for (const e of readdirSync(crates, { withFileTypes: true })) {
    if (!e.isDirectory()) continue
    let src: string | null = join(crates, e.name, 'src')
    try {
      readdirSync(src)
    } catch {
      src = null
    }
    if (src) walk(src, files)
  }
  return files.filter((f) => f !== SELF)
}

describe('the shared bridge bottle stays retired (G-95-3)', () => {
  const files = liveFiles()
  const texts = new Map<string, string>()
  const hits: string[] = []
  for (const f of files) {
    const rel = relative(ROOT, f)
    const src = readFileSync(f, 'utf8')
    texts.set(rel, scanText(src, rel))
    for (const h of findHits(src, rel)) hits.push(`${rel}: ${h}`)
  }

  it('no non-test source, TS or Rust, looks up the bare shared bottle (comments stripped, Rust test modules cut)', () => {
    expect(hits).toEqual([])
  })

  it('anti-vacuity: the walk scanned a real tree, meta and both resolvers included', () => {
    assertAtOrAboveFloor(
      'sharedBridgeBottleRetired files',
      files.length,
      SCANNED_FILES_FLOOR
    )
    // meta/bridgeCensus.ts is where the old bare-name census clause lived (95-22).
    expect(texts.has('meta/bridgeCensus.ts')).toBe(true)
    expect(texts.get(BRIDGE_FACTS_RS)).toContain(
      'fn find_bridge_install_bottle'
    )
    expect(texts.get(BRIDGE_BOTTLE_TS)).toContain(
      'export function findBridgeInstallBottle'
    )
  })

  it('anti-vacuity: production code after an early test-only item is scanned (WR-08)', () => {
    // Each of these files opens with a `#[cfg(test)]` helper, `use` or `impl`, then holds production items.
    // The old cut at the first `#[cfg(test)]` dropped everything below it.
    const after: Array<[string, string]> = [
      ['src-tauri/src/native_router.rs', 'fn run_send_job'],
      ['src-tauri/src/steaminstall_dispatch.rs', 'fn log_run_failed']
    ]
    for (const [rel, needle] of after) {
      expect(texts.get(rel)).toContain(needle)
    }
    // And in the large: the cut removes only the test-only items (the old cut at the first `#[cfg(test)]` read
    // about 23,000 fewer lines).
    const rs = [...texts.entries()].filter(([rel]) => rel.endsWith('.rs'))
    const lines = rs.reduce((n, [, text]) => n + text.split('\n').length, 0)
    assertAtOrAboveFloor(
      'sharedBridgeBottleRetired scanned Rust lines',
      lines,
      RUST_LINES_FLOOR
    )
  })

  it('empty-input: an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'shared-bridge-bottle-retired-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'sharedBridgeBottleRetired files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/sharedBridgeBottleRetired files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('R1 can fail: a lookup of the bare name fires in TS and in Rust', () => {
    const ts = 'src/backend/storeManagers/steam/a.ts'
    expect(findHits(`isBridgeBottleReady(paths, ${NAME})`, ts)).toEqual([
      expect.stringContaining('R1')
    ])
    expect(
      findHits(`holds_manifest(home, ${NAME}, app_id)`, 'src-tauri/src/a.rs')
    ).toEqual([expect.stringContaining('R1')])
    // The dirname idiom is allowed in bridgeBottle.ts only.
    const idiom = `return dirname(getBottleDir(paths, ${NAME}))`
    expect(findHits(idiom, BRIDGE_BOTTLE_TS)).toEqual([])
    expect(findHits(idiom, ts)).toEqual([expect.stringContaining('R1')])
    // The definition is allowed in its own file only.
    expect(
      findHits(`export const ${NAME} = 'GameLibSteamBridge'`, BOTTLE_TS)
    ).toEqual([])
    expect(findHits(`export const ${NAME} = 'GameLibSteamBridge'`, ts)).toEqual(
      [expect.stringContaining('R1'), expect.stringContaining('R2')]
    )
    expect(
      findHits(
        `pub const ${NAME}: &str = "GameLibSteamBridge";`,
        BRIDGE_FACTS_RS
      )
    ).toEqual([])
  })

  it('R1 allows only the import specifier and the per-game prefix forms', () => {
    const ts = 'src/backend/storeManagers/steam/a.ts'
    expect(
      findHits(
        `import {\n  getBottleDir,\n  ${NAME},\n  other\n} from './bottle'\nconst n = \`\${${NAME}}-\${appId}\`\nnew RegExp(\`^\${${NAME}}-(\\\\d+)$\`)`,
        ts
      )
    ).toEqual([])
    expect(
      findHits(
        `use crate::bridge_facts::{bottle_dir, ${NAME}};\nformat!("{${NAME}}-{app_id}")`,
        'src-tauri/crates/x/src/a.rs'
      )
    ).toEqual([])
    // A prefix that is not followed by the dash is a bare lookup.
    expect(findHits('`${' + NAME + '}`', ts)).toEqual([
      expect.stringContaining('R1')
    ])
  })

  it('R2 can fail: a bare literal or a path segment fires, the per-game prefix and the shim marker do not', () => {
    const ts = 'src/backend/storeManagers/steam/a.ts'
    expect(findHits("name === 'GameLibSteamBridge'", ts)).toEqual([
      expect.stringContaining('R2')
    ])
    expect(findHits('"Bottles/GameLibSteamBridge/drive_c"', 'a.rs')).toEqual([
      expect.stringContaining('R2')
    ])
    expect(findHits('join(root, `GameLibSteamBridge`)', ts)).toEqual([
      expect.stringContaining('R2')
    ])
    // The census shape 95-22 removed: the bare literal fires, the prefix alone does not.
    expect(
      findHits(
        "name === 'GameLibSteamBridge' || name.startsWith('GameLibSteamBridge-')",
        'meta/bridgeCensus.ts'
      )
    ).toEqual([expect.stringContaining('R2')])
    expect(
      findHits(
        "name === 'GameLibSteam' || name.startsWith('GameLibSteamBridge-')",
        'meta/bridgeCensus.ts'
      )
    ).toEqual([])
    expect(findHits('const p = "GameLibSteamBridge-";', 'a.rs')).toEqual([])
    expect(findHits("const m = 'GameLibSteamBridgeShim'", ts)).toEqual([])
    expect(findHits('`GameLibSteamBridge-${appId}`', ts)).toEqual([])
  })

  it('R3 can fail: any mention of the deleted resolver fires', () => {
    expect(
      findHits(
        'resolveBridgeBottleName(paths, id)',
        'src/backend/storeManagers/steam/a.ts'
      )
    ).toEqual([expect.stringContaining('R3')])
    expect(findHits('let n = resolveBridgeBottleName(p);', 'a.rs')).toEqual([
      expect.stringContaining('R3')
    ])
  })

  it('the same text in a comment does not fire, and a Rust #[cfg(test)] tail is not scanned', () => {
    const ts = 'src/backend/storeManagers/steam/a.ts'
    const commented = [
      `// isBridgeBottleReady(paths, ${NAME}) 'GameLibSteamBridge' resolveBridgeBottleName`,
      `/* ${NAME} "Bottles/GameLibSteamBridge/x" */`,
      '/**\n * resolveBridgeBottleName\n */'
    ].join('\n')
    expect(findHits(commented, ts)).toEqual([])
    expect(
      findHits(
        `/// holds_manifest(home, ${NAME}) "GameLibSteamBridge"\n//! resolveBridgeBottleName\nfn a() {}`,
        'a.rs'
      )
    ).toEqual([])
    const withTests = `fn prod() {}\n#[cfg(test)]\nmod tests {\n    fn t() { holds(${NAME}); seed("GameLibSteamBridge"); resolveBridgeBottleName(); }\n}`
    expect(findHits(withTests, 'a.rs')).toEqual([])
    // Production code above the cut still fires.
    expect(
      findHits(`fn prod() { holds(${NAME}); }\n#[cfg(test)]\nmod t {}`, 'a.rs')
    ).toEqual([expect.stringContaining('R1')])
    // WR-08: only the decorated item is cut. Production code AFTER a test-only helper, `use`, `impl`, `const`
    // or `mod tests` is still scanned, so a bare-name hit there fails the gate.
    const hit = `fn later() { holds(${NAME}); }`
    for (const testOnly of [
      '#[cfg(test)]\nfn helper() {}',
      '#[cfg(test)]\nuse std::fmt::{self, Debug};',
      '#[cfg(test)]\nimpl Ctx {\n    fn t(&self) { let s = "}"; let c = \'{\'; }\n}',
      '#[cfg(test)]\nconst LIMIT: usize = 4;',
      '#[cfg(test)]\n#[allow(dead_code)]\nstruct Probe { a: u8 }',
      '#[cfg(test)]\nmod tests {\n    mod inner {\n        #[cfg(test)]\n        fn nested() {}\n    }\n}',
      '#[cfg(test)]\nfn raw() { let r = r#"} {"#; let l: &\'static str = "x"; /* } */ }'
    ]) {
      expect(findHits(`fn early() {}\n${testOnly}\n${hit}`, 'a.rs')).toEqual([
        expect.stringContaining('R1')
      ])
      // What the item itself holds stays cut.
      expect(
        findHits(
          `${testOnly.replace('fn helper() {}', `fn helper() { holds(${NAME}); }`)}\nfn ok() {}`,
          'a.rs'
        )
      ).toEqual([])
    }
    // Several test-only items in one file: each is cut, the production between them is scanned.
    expect(
      findHits(
        `#[cfg(test)]\nfn a() { holds(${NAME}); }\nfn prod() { holds(${NAME}); }\n#[cfg(test)]\nfn b() {}`,
        'a.rs'
      )
    ).toEqual([expect.stringContaining('R1')])
    // An item that never closes is an error, never a silent cut to the end of the file.
    expect(() =>
      findHits(`#[cfg(test)]\nfn broken() {\n${hit}`, 'a.rs')
    ).toThrow(/never closes/)
    // The cut is Rust-only: a TS file has no test tail.
    expect(findHits(`#[cfg(test)]\nholds(${NAME})`, ts)).toEqual([
      expect.stringContaining('R1')
    ])
  })
})
