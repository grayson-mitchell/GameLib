/**
 * The source rules that outlived the port (Phase 99, D-06).
 *
 * The `*PortComplete` gates mostly proved that a deleted TypeScript file stayed deleted, which one
 * rule over the whole tree now covers. The rules here guard code that still ships, and this file, not
 * a port gate, owns them. Each says why it exists where it is declared, reads at least a floor of
 * files, and has a case that shows it can fail. Never lower a floor to make a red run green.
 *
 * It spawns nothing and only reads the tree.
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'fs'
import { join, relative } from 'path'

import {
  stripSourceComments,
  stripTrailingLineCommentTs
} from '../../src/common/testUtils/stripSourceComments'
import { assertAtOrAboveFloor } from '../testUtils/censusFloor'
import type { StrippedFile } from '../testUtils/infoPortGate'

const ROOT = join(__dirname, '..', '..')
const SKIPPED_DIRS = new Set(['node_modules', 'target', '.git'])
const TEST_FILE = /\.test\.tsx?$/
const RUST = /\.rs$/

/**
 * Drops `//` line comments (`///`, `//!` included) and nested block comments from Rust source. String
 * and raw-string literals are copied through intact, so a URL in a string does not start a comment and
 * a quoted symbol still counts.
 */
function stripRustComments(src: string): string {
  const out: string[] = []
  const n = src.length
  let i = 0
  while (i < n) {
    const c = src.charAt(i)
    const next = src.charAt(i + 1)
    if (c === '/' && next === '/') {
      while (i < n && src.charAt(i) !== '\n') i++
      continue
    }
    if (c === '/' && next === '*') {
      let depth = 1
      i += 2
      while (i < n && depth > 0) {
        if (src.startsWith('/*', i)) {
          depth++
          i += 2
        } else if (src.startsWith('*/', i)) {
          depth--
          i += 2
        } else i++
      }
      continue
    }
    const raw = /^b?r(#*)"/.exec(src.slice(i, i + 40))
    if (raw && (i === 0 || !/[A-Za-z0-9_]/.test(src.charAt(i - 1)))) {
      const close = `"${raw[1] ?? ''}`
      const end = src.indexOf(close, i + raw[0].length)
      const stop = end === -1 ? n : end + close.length
      out.push(src.slice(i, stop))
      i = stop
      continue
    }
    if (c === '"') {
      let j = i + 1
      while (j < n && src.charAt(j) !== '"') j += src.charAt(j) === '\\' ? 2 : 1
      out.push(src.slice(i, j + 1))
      i = j + 1
      continue
    }
    // A char literal such as '"' must not open a string; a lifetime ('a) is not one.
    if (c === "'") {
      const lit = /^'(?:\\[^']*|[^\\'])'/.exec(src.slice(i, i + 12))
      if (lit) {
        out.push(lit[0])
        i += lit[0].length
        continue
      }
    }
    out.push(c)
    i++
  }
  return out.join('')
}

const strip = (path: string, raw: string): string =>
  RUST.test(path)
    ? stripRustComments(raw)
    : stripSourceComments(raw)
        .split('\n')
        .map(stripTrailingLineCommentTs)
        .join('\n')

interface WalkOptions {
  ext: RegExp
  /** Include `__tests__` directories and `*.test.ts(x)` files. */
  withTests?: boolean
}

/** A missing path reads nothing, which the floor of whoever asked then reports. */
function walk(path: string, opts: WalkOptions, out: string[]): void {
  if (!existsSync(path)) return
  if (statSync(path).isFile()) {
    out.push(path)
    return
  }
  for (const e of readdirSync(path, { withFileTypes: true })) {
    if (SKIPPED_DIRS.has(e.name)) continue
    // runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment.
    if (e.name.includes('.__probe__.')) continue
    if (!opts.withTests && e.name === '__tests__') continue
    const full = join(path, e.name)
    if (e.isDirectory()) walk(full, opts, out)
    else if (
      opts.ext.test(e.name) &&
      (opts.withTests || !TEST_FILE.test(e.name))
    )
      out.push(full)
  }
}

/** Every source file under the repo-relative `roots`, with its comment-stripped text. */
function sources(roots: readonly string[], opts: WalkOptions): StrippedFile[] {
  const found: string[] = []
  for (const root of roots) walk(join(ROOT, root), opts, found)
  return found.map((full) => {
    const raw = readFileSync(full, 'utf8')
    const path = relative(ROOT, full).split('\\').join('/')
    return { path, raw, code: strip(path, raw) }
  })
}

/** A pattern, the name it reports, and a line that must trip it. */
type Needle = readonly [label: string, re: RegExp, plant: string]

interface Rule {
  name: string
  roots: readonly string[]
  ext: RegExp
  /** The fewest files the walk may read. */
  floor: number
  /** Files the walk must have read, so a moved directory cannot pass on other files. */
  mustRead: readonly string[]
  needles: readonly Needle[]
  /** Files where the needles are allowed. */
  allowed?: readonly string[]
}

const ruleHits = (rule: Rule, path: string, code: string): string[] =>
  rule.allowed?.includes(path)
    ? []
    : rule.needles.filter(([, re]) => re.test(code)).map(([label]) => label)

/** The three cases every pattern rule gets. */
function describeRule(rule: Rule): void {
  describe(rule.name, () => {
    const files = sources(rule.roots, { ext: rule.ext })

    it('holds in the tree (comments stripped)', () => {
      const hits = files.flatMap((f) =>
        ruleHits(rule, f.path, f.code).map((label) => `${f.path}: ${label}`)
      )
      expect(hits).toEqual([])
    })

    it(`reads at least ${rule.floor} files, the named ones among them`, () => {
      assertAtOrAboveFloor(rule.name, files.length, rule.floor)
      const read = files.map((f) => f.path)
      expect(read).toEqual(
        expect.arrayContaining([...rule.mustRead, ...(rule.allowed ?? [])])
      )
    })

    it('can fail: each planted line fires, the same text in a comment does not', () => {
      const at = `${rule.roots[0]}/planted${rule.ext === RUST ? '.rs' : '.ts'}`
      for (const [label, , plant] of rule.needles) {
        expect(ruleHits(rule, at, strip(at, plant))).toContain(label)
        for (const comment of [`// ${plant}`, `/* ${plant} */`])
          expect(ruleHits(rule, at, strip(at, comment))).toEqual([])
      }
    })
  })
}

const BRIDGE = 'src-tauri/crates/gamelib-steambridge/src'

/**
 * The Rust shutdown contract and D-19 in the Steam bridge crate: a child starts and dies only through
 * `gamelib-proc`, and a tree is removed only through `gamelib-safety` (`check_removal`, `remove_tree`).
 */
const BRIDGE_RULE: Rule = {
  name: 'gamelib-steambridge starts no process, kills nothing and removes no tree by hand',
  roots: [BRIDGE],
  ext: RUST,
  floor: 47,
  mustRead: [
    `${BRIDGE}/lib.rs`,
    `${BRIDGE}/ops.rs`,
    `${BRIDGE}/launch_exe.rs`,
    `${BRIDGE}/install/flow.rs`
  ],
  needles: [
    [
      'std::process::Command',
      /\bstd::process::Command\b/,
      'use std::process::Command;'
    ],
    [
      'std::process import of Command',
      /\bstd::process::\{[^}]*\bCommand\b/,
      'use std::process::{Child, Command};'
    ],
    [
      'Command::new(',
      /\bCommand::new\s*\(/,
      'let c = tokio::process::Command::new("wine");'
    ],
    ['libc::kill', /\blibc::kill\b/, 'unsafe { libc::kill(pid, sig) };'],
    [
      'PR_SET_PDEATHSIG',
      /\bPR_SET_PDEATHSIG\b/,
      'libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);'
    ],
    ['remove_dir_all', /\bremove_dir_all\b/, 'std::fs::remove_dir_all(&dir)?;']
  ]
}

/**
 * OD-1: the bottle module reaches the engine's kill, reap, create and delete as ops, so a spawn seam or
 * a file removal written under it would be a second implementation of what the engine already does.
 */
const BOTTLE_RULE: Rule = {
  name: 'gamelib-steambridge/src/bottle names no spawn seam and no file removal',
  roots: [`${BRIDGE}/bottle`],
  ext: RUST,
  floor: 3,
  mustRead: ['mod.rs', 'guard.rs', 'session_end.rs'].map(
    (m) => `${BRIDGE}/bottle/${m}`
  ),
  needles: [
    ['ProcSpec', /\bProcSpec\b/, 'let s = ProcSpec::new("wineserver", bin);'],
    ['gamelib_proc', /\bgamelib_proc\b/, 'use gamelib_proc::SpawnClass;'],
    ['spawn_helper', /\bspawn_helper\b/, 'let child = spawn_helper(spec)?;'],
    ['ProcRunner', /\bProcRunner\b/, 'fn run(r: &dyn ProcRunner) {}'],
    ['remove_tree', /\bremove_tree\b/, 'remove_tree(&dir)?;'],
    ['std::fs::remove_', /\bstd::fs::remove_/, 'std::fs::remove_dir(&dir)?;'],
    [
      'fs::remove_ (after use std::fs)',
      /\bfs::remove_/,
      'fs::remove_file(&marker)?;'
    ],
    [
      'std::fs import of remove_',
      /\bstd::fs::\{[^}]*\bremove_/,
      'use std::fs::{read, remove_file};'
    ]
  ]
}

describeRule(BRIDGE_RULE)
describeRule(BOTTLE_RULE)

/**
 * T-95.2-30: the one call that may ask for a logon-permitted shared-redist pass is the install flow;
 * a second `allow_logon: Some(true)` would be a second path that can log on to Steam. The test fakes
 * that read the field back spell it `.allow_logon, Some(true)`, which does not match.
 */
describe('one logon-permitted path in gamelib-steambridge', () => {
  const grants = (code: string): number =>
    code.match(/\ballow_logon:\s*Some\(true\)/g)?.length ?? 0

  it('allow_logon: Some(true) appears exactly once, in install/flow.rs', () => {
    const where = sources([BRIDGE], { ext: RUST }).flatMap((f) =>
      Array<string>(grants(f.code)).fill(f.path)
    )
    expect(where).toEqual([
      'src-tauri/crates/gamelib-steambridge/src/install/flow.rs'
    ])
  })

  it('can fail: two grants count two; a commented one and a field read back count none', () => {
    const grant = 'let a = RedistArgs { allow_logon: Some(true), ..d };'
    const count = (src: string): number => grants(stripRustComments(src))
    expect(count(`${grant}\n${grant}`)).toBe(2)
    expect(count('X { allow_logon:Some(true) }')).toBe(1)
    expect(count(`// ${grant}\n/// ${grant}\n/* ${grant} */`)).toBe(0)
    expect(count('assert_eq!(calls[0].allow_logon, Some(true));')).toBe(0)
    expect(count('X { allow_logon: Some(false) }')).toBe(0)
  })
})

describe('the Rust comment stripper', () => {
  it('drops comments and keeps code and strings', () => {
    expect(stripRustComments('pub struct HoldStore;')).toContain('HoldStore')
    expect(stripRustComments('// HoldStore\n/// HoldSink')).not.toMatch(/Hold/)
    expect(stripRustComments('//! rearm_persisted_holds')).not.toMatch(/rearm/)
    expect(stripRustComments('/* a /* HoldPoll */ should_hold */ x')).toBe(' x')
    expect(stripRustComments('let u = "http://x"; HoldSink')).toContain(
      'HoldSink'
    )
    expect(stripRustComments("let q = '\"'; HoldSink")).toContain('HoldSink')
    expect(stripRustComments('let s = r#"a//b"#; // c')).toBe(
      'let s = r#"a//b"#; '
    )
  })
})
