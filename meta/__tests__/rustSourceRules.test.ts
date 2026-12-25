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
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

import {
  stripSourceComments,
  stripTrailingLineCommentTs
} from '../../src/common/testUtils/stripSourceComments'
import { assertAtOrAboveFloor } from '../testUtils/censusFloor'
import { findRollbackFlag } from '../testUtils/infoPortGate'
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
    // Stripped on first use: the flag scans read only the raw text of some 2,000 files.
    let code: string | undefined
    return {
      path,
      raw,
      get code() {
        return (code ??= strip(path, raw))
      }
    }
  })
}

const read = (path: string): string => readFileSync(join(ROOT, path), 'utf8')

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
      const walked = files.map((f) => f.path)
      expect(walked).toEqual(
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

const INSTALL = 'src-tauri/crates/gamelib-steaminstall/src'

/**
 * T-90.1-32 and T-90.1-05 in the Steam install crate: every removal goes through `SafetyOps`, and a CM
 * future goes through `asyncapi::call_blocking`, never `asyncapi::block_on` or the steamcm sync
 * facade. A tokio runtime's own `block_on` on a thread the crate spawned is neither.
 */
describeRule({
  name: 'gamelib-steaminstall has no remove_dir_all, asyncapi::block_on or steamcm sync facade',
  roots: [INSTALL],
  ext: RUST,
  floor: 30,
  mustRead: ['delete.rs', 'uninstall.rs', 'prod.rs', 'host.rs'].map(
    (m) => `${INSTALL}/${m}`
  ),
  needles: [
    ['remove_dir_all', /\bremove_dir_all\b/, 'std::fs::remove_dir_all(&dir)?;'],
    [
      'asyncapi::block_on',
      /\basyncapi::block_on\b/,
      'let r = asyncapi::block_on(asyncapi::licenses(lease));'
    ],
    [
      'asyncapi block_on import',
      /\basyncapi::\{[^}]*\bblock_on\b/,
      'use gamelib_steamcm::asyncapi::{block_on, licenses};'
    ],
    [
      'steamcm sync facade',
      /\bfacade::/,
      'let v = gamelib_steamcm::facade::licenses(lease_id);'
    ],
    [
      'steamcm sync facade import',
      /\bgamelib_steamcm::(?:facade\b|\{[^}]*\bfacade\b)/,
      'use gamelib_steamcm::{asyncapi, facade};'
    ]
  ]
})

const POLL = 'src-tauri/crates/gamelib-steampoll'
const POLL_DIRS = [
  `${POLL}/src`,
  'src-tauri/crates/gamelib-steampoll-cli/src',
  'src-tauri/src'
]
const POLL_MUST_READ = [
  `${POLL}/src/lib.rs`,
  'src-tauri/crates/gamelib-steampoll-cli/src/main.rs',
  'src-tauri/src/native_router.rs'
]

/** Phase 81 D-11: restart-on-Play replaced the Steam restart hold, so no hold or re-arm path returns. */
describeRule({
  name: 'no restart-hold or re-arm symbol in the poll crate, its CLI or the shell',
  roots: POLL_DIRS,
  ext: RUST,
  floor: 30,
  mustRead: POLL_MUST_READ,
  needles: [
    'HoldSink',
    'HoldStore',
    'HoldPoll',
    'should_hold',
    'release_hold',
    'WriteHoldRecord',
    'ClearHoldRecord',
    'rearm_persisted_holds',
    'RearmSettled',
    'STEAM_HOLD_PROBE_MIN_INTERVAL_MS'
  ].map((name): Needle => [name, new RegExp(name), `let x = ${name};`])
})

/**
 * Phase 81 D-13: the D-12 migration is the only reader of the old hold store and `profile.rs` only
 * names its path, so nothing else can write it.
 */
describeRule({
  name: 'only the D-12 migration and the profile path name steam_restart_hold',
  roots: POLL_DIRS,
  ext: RUST,
  floor: 30,
  mustRead: POLL_MUST_READ,
  allowed: [`${POLL}/src/hold_migration.rs`, `${POLL}/src/profile.rs`],
  needles: [
    [
      'steam_restart_hold',
      /steam_restart_hold/,
      'let p = dir.join("steam_restart_hold.json");'
    ]
  ]
})

/** Phase 84 D-01: every shell diagnostic goes through `shell_log` into the one log writer. */
describeRule({
  name: 'the shell names no retired shell log file or forwarder',
  roots: ['src-tauri/src'],
  ext: RUST,
  floor: 40,
  mustRead: ['src-tauri/src/native_router.rs'],
  needles: [
    ['shell_diag', /shell_diag/, 'shell_diag("boot");'],
    [
      'gamelib-shell.log',
      /gamelib-shell\.log/,
      'let p = dir.join("gamelib-shell.log");'
    ]
  ]
})

/**
 * Phase 84: a private tracing subscriber in the CM crate would claim the process-global one that the
 * app-wide log layer needs.
 */
describeRule({
  name: 'gamelib-steamcm installs no private tracing subscriber',
  roots: ['src-tauri/crates/gamelib-steamcm/src'],
  ext: RUST,
  floor: 10,
  mustRead: ['src-tauri/crates/gamelib-steamcm/src/lib.rs'],
  needles: [
    ['VentLogForwarder', /VentLogForwarder/, 'struct VentLogForwarder;'],
    [
      'install_vent_log_forwarder',
      /install_vent_log_forwarder/,
      'install_vent_log_forwarder();'
    ]
  ]
})

const TS = /\.(ts|tsx)$/

/**
 * T-90-49: the Steam refresh token never crosses to TypeScript, so no object key `refreshToken:`
 * appears in the wire contract.
 */
describeRule({
  name: 'the TypeScript wire contract has no refreshToken key',
  roots: ['src/common/types/ipc', 'src/common/types/sidecarTransport.ts'],
  ext: TS,
  floor: 10,
  mustRead: ['src/common/types/ipc/native.ts'],
  needles: [
    ['refreshToken:', /\brefreshToken\s*:/, 'send({ refreshToken: t })']
  ]
})

/** Phase 89 D-03: the Rust library owner is the only writer of the Steam library files. */
describeRule({
  name: 'no TypeScript writes the Steam library or sync store',
  roots: ['src'],
  ext: TS,
  floor: 500,
  mustRead: ['src/frontend/helpers/stores.ts'],
  needles: [
    [
      'a Steam store write',
      /\bsteam(?:Library|Sync)Store\s*\.\s*(?:set|delete|clear)\b/,
      "steamLibraryStore.set('games', [])"
    ]
  ]
})

/**
 * Phase 86 D-25: the ITAD key is baked into the shell build only, and the Rust crates own the catalog
 * request and the anti-cheat data file.
 */
describeRule({
  name: 'no TypeScript defines the ITAD key or reaches what a crate owns',
  roots: ['src', 'meta'],
  ext: TS,
  floor: 500,
  mustRead: ['meta/genStoreTable.ts', 'src/common/types/ipc/native.ts'],
  needles: [
    [
      '__ITAD_API_KEY__',
      /\b__ITAD_API_KEY__\b/,
      'define: { __ITAD_API_KEY__: key }'
    ],
    [
      'catalog.gog.com',
      /catalog\.gog\.com/,
      "const u = 'https://catalog.gog.com/v1/catalog'"
    ],
    [
      'areweanticheatyet.json',
      /areweanticheatyet\.json/,
      "const f = 'areweanticheatyet.json'"
    ]
  ]
})

/** Phase 63 D-13: the PE and Mach-O scanners are Rust's; neither the app nor a build script runs objdump. */
describeRule({
  name: 'no TypeScript runs an objdump binary',
  roots: ['src', 'meta'],
  ext: TS,
  floor: 500,
  mustRead: ['meta/bridgeCensus.ts'],
  needles: [
    ['OBJDUMP_BIN', /OBJDUMP_BIN/, 'spawnSync(OBJDUMP_BIN, [exe])'],
    [
      '/usr/bin/objdump',
      /\/usr\/bin\/objdump/,
      "const BIN = '/usr/bin/objdump'"
    ]
  ]
})

/** The census is the one tool that still reads PE files by way of a CLI, so it may not name objdump at all. */
describeRule({
  name: 'the bridge census does not name objdump',
  roots: ['meta/bridgeCensus.ts'],
  ext: TS,
  floor: 1,
  mustRead: ['meta/bridgeCensus.ts'],
  needles: [['objdump', /objdump/i, "spawnSync('objdump', ['-p', exe])"]]
})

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

/** T-90-58: the refresh token is absent from the contract and from the hand-kept argument decoders. */
describe('no refresh token in the generated contract or the argument decoders', () => {
  const namesToken = (text: string): boolean =>
    /refresh_token|refreshToken/.test(text)

  it.each([
    ['src-tauri/src/ipc_contract.rs', /pub\(crate\) const RENDERER_CHANNELS\b/],
    [
      'src-tauri/src/inprocess_args.rs',
      /pub\(crate\) struct SteamsvcRefreshArgs\b/
    ]
  ] as const)('%s names none (comments included)', (path, anchor) => {
    const text = read(path)
    expect(namesToken(text)).toBe(false)
    // Anti-vacuity: the file is the one meant, not an empty or renamed read.
    expect(text).toMatch(anchor)
  })

  it('can fail: either spelling is caught', () => {
    expect(namesToken('pub refresh_token: String,')).toBe(true)
    expect(namesToken('"refreshToken": token')).toBe(true)
    expect(namesToken('pub(crate) struct SteamsvcRefreshArgs;')).toBe(false)
  })
})

/** Positive wirings that nothing else would miss: each is a call or a shared file the shell must keep using. */
describe('wiring the shell must keep', () => {
  const WIRINGS = [
    [
      'the one-time SteamGridDB plaintext key migration runs at boot',
      'src-tauri/src/info_dispatch.rs',
      /\bspawn_sgdb_migration\s*\(/,
      'let started = gamelib_info::spawn_sgdb_migration(token);'
    ],
    [
      'the ITAD priced-country list is the file the renderer reads',
      'src-tauri/crates/gamelib-info/src/itad/coverage.rs',
      /itadCoverage\.json/,
      'include_str!("../../../../../src/common/itadCoverage.json")'
    ]
  ] as const

  it.each(WIRINGS)('%s', (_why, path, re) => {
    expect(stripRustComments(read(path))).toMatch(re)
  })

  it('can fail: the call or file name in a comment does not count', () => {
    for (const [, , re, line] of WIRINGS) {
      expect(stripRustComments(line)).toMatch(re)
      expect(stripRustComments(`// ${line}\n/* ${line} */`)).not.toMatch(re)
    }
  })
})

/** Phase 63: the scanner regression fixtures are the only record left of what the TS parsers read. */
describe('the permanent scanner regression fixtures', () => {
  const missing = (paths: readonly string[]): string[] =>
    paths.filter((p) => !existsSync(join(ROOT, p)))
  const FIXTURES = [
    'src-tauri/crates/gamelib-scan/tests/fixtures/expected.json'
  ]

  it('exist', () => {
    expect(missing(FIXTURES)).toEqual([])
  })

  it('can fail: an absent file is reported', () => {
    expect(missing(['src-tauri/planted/expected.json'])).toEqual([
      'src-tauri/planted/expected.json'
    ])
  })
})

/**
 * D-14: a golden family's `MANIFEST.json` holds the floor its Rust replay reads, so a family recorded
 * without one could shrink unseen.
 */
describe('every golden family carries a MANIFEST.json', () => {
  const families = (dir: string): string[] =>
    readdirSync(dir, { withFileTypes: true })
      .filter((e) => e.isDirectory())
      .map((e) => e.name)
      .sort()
  const unmanifested = (dir: string): string[] =>
    families(dir).filter((f) => !existsSync(join(dir, f, 'MANIFEST.json')))

  it.each([
    ['gamelib-steambridge', 44],
    ['gamelib-steaminstall', 17],
    ['gamelib-steamsvc', 10]
  ] as const)('%s, at least %i families', (crate, floor) => {
    const dir = join(ROOT, 'src-tauri/crates', crate, 'tests/fixtures/golden')
    assertAtOrAboveFloor(
      `${crate} golden families`,
      families(dir).length,
      floor
    )
    expect(unmanifested(dir)).toEqual([])
  })

  it('can fail: a family without a manifest is named', () => {
    const dir = mkdtempSync(join(tmpdir(), 'golden-families-'))
    try {
      mkdirSync(join(dir, 'kept'))
      writeFileSync(join(dir, 'kept', 'MANIFEST.json'), '{}')
      mkdirSync(join(dir, 'planted'))
      expect(unmanifested(dir)).toEqual(['planted'])
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

/**
 * The shell opens a store only by its `storeTable.json` row, and these rows outlived the TypeScript
 * store that generated them: `genStoreTable.ts` could drop one and regenerate a table that still
 * equals its own output.
 */
describe('storeTable.json keeps the rows the shell opens', () => {
  interface Row {
    key: string
    kind: string
    tsNames: readonly string[]
  }
  const ROWS: Readonly<Record<string, Partial<Row>>> = {
    'store/game-overrides': {
      kind: 'user-state',
      tsNames: ['gameOverridesStore']
    },
    'store_cache/itad_prices': { kind: 'cache', tsNames: ['itad_prices'] },
    'store_cache/itad_steam_gids': {
      kind: 'cache',
      tsNames: ['itad_steam_gids']
    },
    'store_cache/wikigameinfo': { kind: 'cache', tsNames: ['wikigameinfo'] },
    'store_cache/umu': { kind: 'cache', tsNames: ['umu'] },
    'store_cache/crossover_index': {
      kind: 'cache',
      tsNames: ['crossover_index']
    },
    'store_cache/pci_ids_device': {},
    'store_cache/pci_ids_vendor': {},
    'store/wine-downloader-info': {},
    'store_cache/steam_engine_notices': {},
    'gog_store/config': {},
    'gog_store/installed': {},
    'gog_store/privateBranches': {},
    'gog_store/saveTimestamps': {},
    'store_cache/gog_achievements': {},
    'store_cache/gog_api_info': {},
    'store_cache/gog_install_info': {},
    'store_cache/gog_library': {},
    'store_cache/gog_playtime_sync_queue': {},
    'store_cache/humble_audit': {},
    'store_cache/humble_gifted_at': {},
    'store_cache/humble_library': {},
    'store_cache/humble_local_redeemed': {},
    'store_cache/humble_notified_expiration': {},
    'store_cache/humble_ownership_override': {},
    'store_cache/humble_revealed': {},
    'store_cache/humble_settle_declined': {},
    'store_cache/humble_steam_appid': {},
    'store_cache/humble_sync': {},
    'store_cache/legendary_library': {},
    'store_cache/legendary_install_info': {},
    'store_cache/legendary_games_override': {},
    'store_cache/legendary_gameinfo': {}
  }

  /** The wanted keys that `rows` lacks or holds with another kind or renderer name. */
  const rowProblems = (rows: readonly Row[]): string[] =>
    Object.entries(ROWS)
      .filter(([key, want]) => {
        const row = rows.find((r) => r.key === key)
        return (
          !row ||
          Object.entries(want).some(
            ([field, value]) =>
              JSON.stringify(row[field as keyof Row]) !== JSON.stringify(value)
          )
        )
      })
      .map(([key]) => key)

  const rows = (
    JSON.parse(read('src/common/types/ipc/storeTable.json')) as { rows: Row[] }
  ).rows

  it(`lists all ${Object.keys(ROWS).length} of them`, () => {
    expect(rowProblems(rows)).toEqual([])
  })

  it('can fail: a dropped row and a changed kind are reported', () => {
    const planted = rows
      .filter((r) => r.key !== 'gog_store/config')
      .map((r) =>
        r.key === 'store_cache/umu' ? { ...r, kind: 'user-state' } : r
      )
    expect(rowProblems(planted)).toEqual([
      'store_cache/umu',
      'gog_store/config'
    ])
  })
})

interface Flag {
  name: string
  /** `substring` also catches a longer name; `word` is for a name that starts live ones. */
  match: 'substring' | 'word'
  /** Trees scanned on top of `src`, `meta` and `src-tauri/src`. */
  also?: 'crates' | 'tests'
}

const sub = (name: string): Flag => ({ name, match: 'substring' })
const word = (name: string): Flag => ({ name, match: 'word' })

/** The TypeScript fallback switches of the ported slices: every one is retired, so none may be read again. */
const RETIRED_FLAGS: readonly Flag[] = [
  sub('GAMELIB_DOWNLOADS_TS'),
  sub('GAMELIB_ENGINE'),
  sub('GAMELIB_WINE'),
  sub('GAMELIB_GOG_TS'),
  sub('GAMELIB_HUMBLE'),
  { ...sub('GAMELIB_LAUNCH'), also: 'crates' },
  { ...sub('GAMELIB_KNOWNFIX'), also: 'crates' },
  sub('GAMELIB_LEGENDARY_TS'),
  sub('GAMELIB_LOGGER'),
  sub('GAMELIB_NILE_TS'),
  sub('GAMELIB_SHORTCUTS'),
  sub('GAMELIB_SIDELOAD_TS'),
  sub('GAMELIB_SIGNIN_TS'),
  // `GAMELIB_STORE_BOOT` and `GAMELIB_STORE_LAZY_MISS` are live.
  { ...word('GAMELIB_STORE'), also: 'tests' }
]

const nativeSlices = [
  ...new Set(
    Object.values(
      (
        JSON.parse(read('src/common/types/ipc/nativeChannels.json')) as {
          channels: Record<string, { slice: string }>
        }
      ).channels
    ).map((c) => c.slice)
  )
]

/** Switch names the other gates forbade: the info slices, the Steam stack, the scanners. */
const OTHER_RETIRED_FLAGS: readonly Flag[] = [
  ...[
    'IMAGES_CACHE',
    'RECENT_GAMES',
    'GAME_OVERRIDES',
    'ANTICHEAT',
    'STEAMGRID',
    'STORE_SEARCH',
    'DISCOUNTS',
    'WIKI',
    'CROSSOVER',
    'STEAMCM_CM',
    'STEAMCM_SIGNIN',
    'STEAMFILES_TEXT',
    'STEAMFILES_SHORTCUTS',
    'STEAM_POLLS',
    'DEPOT_PIPELINE',
    'DECOMPRESS_POOL_SIZE',
    'SCANNER_'
  ].map((n) => sub(`GAMELIB_${n}`)),
  // Phase 83 D-05: no native channel slice gets a switch named after it. A slice already listed
  // above keeps its stricter `substring` rule there.
  ...nativeSlices
    .map((s) => `GAMELIB_${s.toUpperCase().replace(/-/g, '_')}`)
    .filter((name) => !RETIRED_FLAGS.some((f) => f.name === name))
    .map(word)
]

/** Comments count: a flag named anywhere in shipped source reads as one that still exists. */
function flagHits(files: StrippedFile[], flag: Flag): string[] {
  if (flag.match === 'substring') return findRollbackFlag(files, flag.name)
  const re = new RegExp(`\\b${flag.name}\\b`)
  return files.filter((f) => re.test(f.raw)).map((f) => f.path)
}

describe('retired rollback flags', () => {
  const SELF = 'meta/__tests__/rustSourceRules.test.ts'
  const CODE = /\.(ts|tsx|js|cjs|mjs|rs)$/
  const ROOTS = ['src', 'meta', 'src-tauri/src']
  const shipped = sources(ROOTS, { ext: CODE })
  const crates = sources(['src-tauri/crates'], { ext: RUST })
  const withTests = sources(ROOTS, { ext: CODE, withTests: true }).filter(
    (f) => f.path !== SELF
  )

  const scope = (flag: Flag): StrippedFile[] => {
    if (flag.also === 'tests') return withTests
    return flag.also === 'crates' ? [...shipped, ...crates] : shipped
  }

  it('reads the app, the build scripts, the shell, the crates and the tests', () => {
    assertAtOrAboveFloor('flag scan files', shipped.length, 600)
    assertAtOrAboveFloor('flag scan crate files', crates.length, 300)
    assertAtOrAboveFloor('flag scan files and tests', withTests.length, 700)
    expect(shipped.map((f) => f.path)).toEqual(
      expect.arrayContaining([
        'src-tauri/src/native_router.rs',
        'meta/genStoreTable.ts'
      ])
    )
    expect(withTests.some((f) => f.path.includes('/__tests__/'))).toBe(true)
    assertAtOrAboveFloor('native channel slices', nativeSlices.length, 15)
  })

  it('lists the 14 flags of the port gates', () => {
    expect(new Set(RETIRED_FLAGS.map((f) => f.name)).size).toBe(14)
  })

  it.each([...RETIRED_FLAGS, ...OTHER_RETIRED_FLAGS])(
    '$name is named nowhere',
    (flag) => {
      expect(flagHits(scope(flag), flag)).toEqual([])
    }
  )

  it('can fail: each flag is caught, and a word flag leaves a longer name alone', () => {
    const file = (raw: string): StrippedFile[] => [
      { path: 'planted.ts', raw, code: raw }
    ]
    for (const flag of [...RETIRED_FLAGS, ...OTHER_RETIRED_FLAGS]) {
      expect(flagHits(file(`// process.env.${flag.name}`), flag)).toEqual([
        'planted.ts'
      ])
      expect(flagHits(file('process.env.GAMELIB_PLANTED'), flag)).toEqual([])
      expect(flagHits(file(`env.${flag.name}_BOOT`), flag)).toEqual(
        flag.match === 'word' ? [] : ['planted.ts']
      )
    }
  })
})

/**
 * Quick 261225-lu0: a child of GameLib must not see the variables an AppImage's launch scripts put in
 * GameLib's own environment (PYTHONHOME, GTK_PATH, a PATH that starts in the mount folder, ...).
 * `gamelib_core::child_env` is the one implementation of the cleaning; the `gamelib-proc` spawn
 * functions call it themselves, so a spawn through them is covered. Three things can still reach a child
 * with the image's environment, and each is counted here per file, in shipped code only (test modules,
 * `src/bin`, the `*-cli` crates and gamelib-testutil are left out):
 *
 * - a bare `Command::new(`: a spawn that does not go through `gamelib-proc` has to call
 *   `gamelib_core::child_env::scrub` itself, or be a platform that has no AppImage;
 * - `.opener()`: the opener plugin starts `xdg-open` with GameLib's environment, so a URL or a path goes
 *   through `shell_open::open_with_system` and only a D-Bus call (reveal) stays on the plugin;
 * - `env::vars(` and `env::vars_os(`: a copy of the process environment that ends up in a child must
 *   come from `gamelib_core::child_env::vars` or `vars_os`.
 *
 * What it cannot see: a spawn inside a dependency (the opener plugin, the deep-link plugin, wry), a
 * spawn written through a name this scan does not know (`Command::from`, a renamed import), and what a
 * row's reason claims; the reason is a reviewer's claim, not a proof. A new, removed or stale row fails,
 * so a change to this table is always a decision.
 */
const SPAWN_GATE_NOTE =
  "A child of GameLib must not inherit an AppImage's environment: spawn through gamelib-proc (which calls gamelib_core::child_env::scrub), call gamelib_core::child_env::scrub(&mut cmd, EnvBase::Inherited) yourself, take a snapshot from gamelib_core::child_env::vars or vars_os, or open through shell_open::open_with_system. Then add or update the row of this file in SITES with the reason it is right."

interface SiteCounts {
  commands: number
  openers: number
  env: number
}

interface SiteRow extends Partial<SiteCounts> {
  reason: string
}

const NO_SITES: SiteCounts = { commands: 0, openers: 0, env: 0 }

const SITE_SCAN: Record<keyof SiteCounts, RegExp> = {
  commands: /\bCommand::new\s*\(/g,
  openers: /\.opener\s*\(\s*\)/g,
  env: /\benv::vars(?:_os)?\s*\(/g
}

/** `{` of the block that starts at `open`, to the index after its matching `}`; string and char literals are copied through. */
function endOfBlock(code: string, open: number): number {
  let depth = 0
  let i = open
  while (i < code.length) {
    const c = code.charAt(i)
    if (c === '"') {
      i++
      while (i < code.length && code.charAt(i) !== '"')
        i += code.charAt(i) === '\\' ? 2 : 1
      i++
      continue
    }
    const raw = /^b?r(#*)"/.exec(code.slice(i, i + 40))
    if (raw && !/[A-Za-z0-9_]/.test(code.charAt(i - 1))) {
      const close = `"${raw[1] ?? ''}`
      const end = code.indexOf(close, i + raw[0].length)
      i = end === -1 ? code.length : end + close.length
      continue
    }
    if (c === "'") {
      const lit = /^'(?:\\[^']*|[^\\'])'/.exec(code.slice(i, i + 12))
      if (lit) {
        i += lit[0].length
        continue
      }
    }
    if (c === '{') depth++
    if (c === '}' && --depth === 0) return i + 1
    i++
  }
  return code.length
}

/** Comment-stripped Rust with every `#[cfg(test)] mod name { .. }` block (and `mod name;`) removed. */
function withoutTestModules(code: string): string {
  // `#[cfg(test)]`, `#[cfg(all(test, unix))]` and so on, but not `cfg(not(test))`.
  const head =
    /#\[cfg\((?![^\]]*\bnot\()[^\]]*\btest\b[^\]]*\)\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*([{;])/g
  let out = ''
  let from = 0
  for (let m = head.exec(code); m; m = head.exec(code)) {
    if (m.index < from) continue
    out += code.slice(from, m.index)
    from =
      m[1] === '{'
        ? endOfBlock(code, m.index + m[0].length - 1)
        : m.index + m[0].length
    head.lastIndex = from
  }
  return out + code.slice(from)
}

function siteCounts(code: string): SiteCounts {
  const shipped = withoutTestModules(code)
  const count = (re: RegExp): number => shipped.match(re)?.length ?? 0
  return {
    commands: count(SITE_SCAN.commands),
    openers: count(SITE_SCAN.openers),
    env: count(SITE_SCAN.env)
  }
}

const isShippedRust = (path: string): boolean => {
  if (path.startsWith('src-tauri/src/'))
    return !/\/(?:bin|tests)\/|\/tests\.rs$/.test(path)
  const crate = /^src-tauri\/crates\/([^/]+)\/src\/(.*)$/.exec(path)
  if (!crate) return false
  const [, name = '', rest = ''] = crate
  return (
    !name.endsWith('-cli') &&
    name !== 'gamelib-testutil' &&
    !/^bin\/|(?:^|\/)tests(?:\/|\.rs$)/.test(rest)
  )
}

/** Every difference between what the files hold and what the table says, one line each. */
function siteProblems(
  actual: ReadonlyMap<string, SiteCounts>,
  table: Readonly<Record<string, SiteRow>>
): string[] {
  const problems: string[] = []
  const keys: (keyof SiteCounts)[] = ['commands', 'openers', 'env']
  const label = {
    commands: 'Command::new',
    openers: '.opener()',
    env: 'env::vars'
  }
  for (const path of [...new Set([...actual.keys(), ...Object.keys(table)])]) {
    const row = table[path]
    const have = actual.get(path) ?? NO_SITES
    const want = { ...NO_SITES, ...row }
    if (!row) {
      problems.push(`${path}: unlisted sites ${JSON.stringify(have)}`)
      continue
    }
    if (!row.reason.trim()) problems.push(`${path}: the row has no reason`)
    if (!actual.has(path)) {
      problems.push(`${path}: stale row, the file has no site (or is gone)`)
      continue
    }
    for (const key of keys) {
      if (have[key] > want[key])
        problems.push(
          `${path}: ${have[key] - want[key]} new ${label[key]} site(s) (table ${want[key]}, file ${have[key]})`
        )
      if (have[key] < want[key])
        problems.push(
          `${path}: ${want[key] - have[key]} ${label[key]} site(s) gone (table ${want[key]}, file ${have[key]}); update the row`
        )
    }
  }
  return problems
}

/** Where a spawn, an opener call or an environment snapshot is allowed, and why it is right there. */
const SITES: Readonly<Record<string, SiteRow>> = {
  'src-tauri/src/keyring_dispatch.rs': {
    commands: 1,
    reason: 'macOS only: osascript asks Finder to select a path'
  },
  'src-tauri/src/native_handlers.rs': {
    env: 1,
    reason:
      'Windows only: expands a registry %VAR% value, never reaches a child'
  },
  'src-tauri/src/shell_open.rs': {
    openers: 3,
    reason:
      'reveal stays on the plugin (a D-Bus call to the file manager, not a child of GameLib); the other two are the non-Linux arms of open_with_system and shell_open_path'
  },
  'src-tauri/src/shortcuts_dispatch.rs': {
    env: 1,
    reason:
      'Windows only: expands a registry %VAR% value, never reaches a child'
  },
  'src-tauri/src/steambridge_dispatch.rs': {
    commands: 2,
    reason:
      'macOS only: osascript for the Steam window, and the per-bottle wineserver -k, which run_exit_helpers scrubs'
  },
  'src-tauri/src/steamcm_dispatch.rs': {
    commands: 1,
    reason: 'macOS only: pgrep for the Steam client'
  },
  'src-tauri/src/wake_lock/linux.rs': {
    commands: 1,
    reason: 'scrubbed here: systemd-inhibit'
  },
  'src-tauri/crates/gamelib-core/src/child_env.rs': {
    env: 2,
    reason: 'the cleaning itself: the one place the process environment is read'
  },
  'src-tauri/crates/gamelib-depot/src/steam_api_pin.rs': {
    commands: 2,
    reason: 'macOS only: codesign'
  },
  'src-tauri/crates/gamelib-info/src/sysinfo/host.rs': {
    commands: 1,
    reason: 'macOS only: sysctl'
  },
  'src-tauri/crates/gamelib-launch/src/game/spawn.rs': {
    commands: 1,
    reason:
      'ProcGameSpawner hands the command to spawn_game_tracked_based, which scrubs it (EnvBase::Cleared)'
  },
  'src-tauri/crates/gamelib-proc/src/probe.rs': {
    commands: 1,
    reason: 'scrubbed here: ps'
  },
  'src-tauri/crates/gamelib-proc/src/reaper.rs': {
    commands: 1,
    reason: "GameLib's own binary, which needs the image's libraries"
  },
  'src-tauri/crates/gamelib-proc/src/runner.rs': {
    commands: 2,
    reason: 'started through spawn_helper_tokio, which scrubs'
  },
  'src-tauri/crates/gamelib-proc/src/spec.rs': {
    commands: 1,
    reason: 'started through spawn_helper_tokio_based, which scrubs'
  },
  'src-tauri/crates/gamelib-steamcm/src/macowned.rs': {
    commands: 1,
    reason: 'macOS only; started through spawn_helper_tokio, which scrubs'
  },
  'src-tauri/crates/gamelib-steampoll/src/runtime.rs': {
    commands: 2,
    reason: 'scrubbed here (the testing runner)'
  }
}

describe('child processes get no AppImage environment', () => {
  const files = sources(['src-tauri/src', 'src-tauri/crates'], {
    ext: RUST
  }).filter((f) => isShippedRust(f.path))
  const actual = new Map<string, SiteCounts>()
  for (const f of files) {
    const counts = siteCounts(f.code)
    if (counts.commands + counts.openers + counts.env > 0)
      actual.set(f.path, counts)
  }

  it('lists every spawn, opener call and environment snapshot, and nothing stale', () => {
    const problems = siteProblems(actual, SITES)
    expect(problems.length ? [...problems, SPAWN_GATE_NOTE] : problems).toEqual(
      []
    )
  })

  it('reads the shell and the crates, the named files among them', () => {
    assertAtOrAboveFloor('child env scan files', files.length, 300)
    expect(files.map((f) => f.path)).toEqual(
      expect.arrayContaining([
        'src-tauri/src/shell_open.rs',
        'src-tauri/src/launch_dispatch.rs',
        'src-tauri/crates/gamelib-proc/src/spawn.rs',
        'src-tauri/crates/gamelib-core/src/child_env.rs'
      ])
    )
  })

  it('can fail: a planted spawn, opener call and snapshot are each reported, the same text in a comment or a test module is not', () => {
    const plants: [keyof SiteCounts, string][] = [
      ['commands', 'let c = std::process::Command::new("xdg-open");'],
      ['openers', 'app.opener().open_url(url, None::<&str>)?;'],
      ['env', 'let v: Vec<_> = std::env::vars_os().collect();']
    ]
    for (const [key, text] of plants) {
      const planted = siteCounts(strip('planted.rs', `fn f() {\n${text}\n}\n`))
      expect(planted).toEqual({ ...NO_SITES, [key]: 1 })
      const bare = new Map([['planted.rs', planted]])
      expect(siteProblems(bare, {})).toHaveLength(1)
      expect(siteProblems(bare, { 'planted.rs': { reason: 'x' } })).toEqual([
        expect.stringContaining('new')
      ])
      for (const hidden of [
        `// ${text}`,
        `/* ${text} */`,
        `#[cfg(test)]\nmod tests {\n    fn t() {\n        ${text}\n        let s = "}";\n    }\n}\nfn after() {}\n`
      ])
        expect(siteCounts(strip('planted.rs', hidden))).toEqual(NO_SITES)
    }
    // Code after a test module is still scanned.
    expect(
      siteCounts(
        strip(
          'planted.rs',
          `#[cfg(test)]\nmod tests { fn t() {} }\nfn f() { Command::new("x"); }\n`
        )
      ).commands
    ).toBe(1)
    // A removed site and a stale row are reported too.
    const have = new Map([['a.rs', { ...NO_SITES, commands: 1 }]])
    expect(
      siteProblems(have, { 'a.rs': { commands: 2, reason: 'x' } })
    ).toEqual([expect.stringContaining('gone')])
    expect(siteProblems(new Map(), { 'b.rs': { reason: 'x' } })).toEqual([
      expect.stringContaining('stale row')
    ])
  })
})
