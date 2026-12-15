/**
 * SC2 gate (92-04, D-08): Discord rich presence is absent from GameLib by a recorded operator decision, not by
 * accident.
 *
 * Why it is absent: the operator decision of 2026-11-17 (REQUIREMENTS-v0.11.md, Out of Scope) dropped Discord rich
 * presence as niche, and its timer once broke the sidecar exit contract. The history: the client was not ported in
 * 88.1 (the `discord-rpc-dropped` delta), quick 261128-tpe removed the toggle, and quick 261206-ta1 removed the
 * `discordRPC` settings key from the four schema files.
 *
 * Five arms keep it absent, and each fails on its own:
 *   1. a Discord dependency in package.json or any src-tauri Cargo.toml,
 *   2. the retired toggle (`DiscordRPC`, `discordRPC`, `discordPresence`) in src/frontend code,
 *   3. Discord text in the en `gamelib.json` catalogue,
 *   4. the `discordRPC` settings key under src/ or src-tauri/ outside four measured allow entries (recorded
 *      goldens and corpus configs that hold the operator's old settings verbatim),
 *   5. an import or `use` of a Discord client (`discord…`, `@xhayper/…`).
 *
 * What this gate leaves alone: GOG's own presence (`presence.ts`) is a separate feature that D-08 ports, and the
 * upstream `translation.json` strings are churn-guarded, with nothing reading them.
 *
 * The gate spawns nothing; planted trees live under `mkdtempSync(os.tmpdir())` and are removed afterwards. Each
 * arm has a planted-violation self-test and a clean twin, each walk asserts a floor, and an ALLOW entry that no
 * longer matches anything fails as stale.
 *
 * Never widen an allow-list or lower a floor to turn a red run green.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { REPO_ROOT, walkStripped } from 'backend/testUtils/infoPortGate'
import type { StrippedFile } from 'backend/testUtils/infoPortGate'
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

interface CargoFile {
  path: string
  text: string
}

interface AllowEntry {
  /** A repo-relative file, or a directory prefix ending in `/`. */
  path: string
  reason: string
}

interface SettingKeyResult {
  /** `path:line` of every hit outside the allow list. */
  hits: string[]
  /** Allow entries that matched no file holding the key. */
  stale: string[]
  /** Every repo-relative path the walk visited and read. */
  scanned: string[]
}

const DISCORD = /discord/i

/** The four allow entries: the settings key survives only where a recorded input holds it verbatim. */
const ALLOW: AllowEntry[] = [
  {
    path: 'src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/',
    reason: 'recorded 88.1 goldens of the operator settings'
  },
  {
    path: 'src-tauri/crates/gamelib-store/tests/fixtures/corpus/',
    reason: 'recorded operator configs'
  },
  {
    path: 'src-tauri/crates/gamelib-launch/tests/golden_launch.rs',
    reason: 'asserts the recorded input is false'
  },
  {
    path: 'src-tauri/crates/gamelib-store/tests/corpus.rs',
    reason: 'documents the hand edit of quick 261206-ta1'
  }
]

/** The four settings-schema files that lost the key in 261206-ta1; the key walk must visit every one. */
const SETTING_SCHEMA_FILES = [
  'src/common/types.ts',
  'src/common/types/ipc/settingsSchema.ts',
  'src/common/types/ipc/ipcSchemaSnapshot.json',
  'src-tauri/crates/gamelib-store/src/schemas.json'
]

const CARGO_FLOOR = 37
const FRONTEND_FLOOR = 500
const SETTING_KEY_FLOOR = 20000
const IMPORT_FLOOR = 2000

const KEY_SKIPPED_DIRS = new Set([
  'node_modules',
  'target',
  '.git',
  '__tests__',
  'binaries'
])
const KEY_EXT = /\.(ts|tsx|js|cjs|mjs|rs|json|toml)$/
const KEY_TEST_FILE = /\.test\.[cm]?[jt]sx?$/

function lineOf(text: string, index: number): number {
  return text.slice(0, index).split('\n').length
}

/** Discord keys under the four dependency tables and `pnpm.overrides`; `description` and the like pass. */
function findDiscordDependencies(
  pkgText: string,
  cargoFiles: readonly CargoFile[]
): string[] {
  const found: string[] = []
  const pkg = JSON.parse(pkgText) as Record<string, unknown>
  const tables: [string, unknown][] = [
    ['dependencies', pkg.dependencies],
    ['devDependencies', pkg.devDependencies],
    ['optionalDependencies', pkg.optionalDependencies],
    ['peerDependencies', pkg.peerDependencies],
    [
      'pnpm.overrides',
      (pkg.pnpm as { overrides?: unknown } | undefined)?.overrides
    ]
  ]
  for (const [table, value] of tables) {
    if (value === null || typeof value !== 'object') continue
    for (const name of Object.keys(value)) {
      if (DISCORD.test(name)) found.push(`package.json:${table}:${name}`)
    }
  }
  for (const file of cargoFiles) {
    file.text.split('\n').forEach((line, i) => {
      if (DISCORD.test(line.split('#')[0] ?? ''))
        found.push(`${file.path}:${i + 1}`)
    })
  }
  return found
}

/** The retired settings toggle in frontend code; the walk strips comments, so prose naming it passes. */
function findFrontendToggle(files: readonly StrippedFile[]): string[] {
  const found: string[] = []
  const toggle = /\b[Dd]iscordRPC\b|[Dd]iscordPresence/
  for (const file of files) {
    file.code.split('\n').forEach((line, i) => {
      if (toggle.test(line)) found.push(`${file.path}:${i + 1}`)
    })
  }
  return found
}

/** Dotted path of every key or string value in the catalogue that mentions Discord. */
function findCatalogueDiscord(json: string): string[] {
  const found: string[] = []
  const walk = (node: unknown, path: string): void => {
    if (typeof node === 'string') {
      if (DISCORD.test(node)) found.push(path)
    } else if (Array.isArray(node)) {
      node.forEach((item, i) => walk(item, `${path}[${i}]`))
    } else if (node !== null && typeof node === 'object') {
      for (const [key, value] of Object.entries(node)) {
        const child = path === '' ? key : `${path}.${key}`
        if (DISCORD.test(key)) found.push(child)
        walk(value, child)
      }
    }
  }
  walk(JSON.parse(json), '')
  return found
}

function walkKeyFiles(dir: string, base: string, out: string[]): void {
  if (!existsSync(dir)) return
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (KEY_SKIPPED_DIRS.has(entry.name)) continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) walkKeyFiles(full, base, out)
    else if (KEY_EXT.test(entry.name) && !KEY_TEST_FILE.test(entry.name))
      out.push(relative(base, full).split('\\').join('/'))
  }
}

function allowed(allow: readonly AllowEntry[], path: string): number {
  return allow.findIndex((e) =>
    e.path.endsWith('/') ? path.startsWith(e.path) : path === e.path
  )
}

/**
 * Raw scan of every non-test source, JSON and TOML file under `src/` and `src-tauri/` for the `discordRPC` key.
 * Returns the hits outside `allow`, the allow entries that matched nothing, and the paths it walked.
 */
function findSettingKey(
  base: string,
  allow: readonly AllowEntry[]
): SettingKeyResult {
  const paths: string[] = []
  for (const root of ['src', 'src-tauri']) {
    walkKeyFiles(join(base, root), base, paths)
  }
  const used = new Set<number>()
  const hits: string[] = []
  for (const path of paths) {
    const text = readFileSync(join(base, path), 'utf8')
    const at = text.indexOf('discordRPC')
    if (at === -1) continue
    const entry = allowed(allow, path)
    if (entry !== -1) used.add(entry)
    else hits.push(`${path}:${lineOf(text, at)}`)
  }
  const stale = allow.filter((_, i) => !used.has(i)).map((e) => e.path)
  return { hits, stale, scanned: paths }
}

/** A Discord client imported from TypeScript (`from`, bare `import`, `import()`, `require()`) or used from Rust. */
function findDiscordImports(files: readonly StrippedFile[]): string[] {
  const found: string[] = []
  const specifier = /discord|@xhayper/i
  const tsForms = [
    /\bfrom\s*['"]([^'"]*)['"]/g,
    /\bimport\s*['"]([^'"]*)['"]/g,
    /\bimport\s*\(\s*['"]([^'"]*)['"]/g,
    /\brequire\s*\(\s*['"]([^'"]*)['"]/g
  ]
  const rustForms = [
    /^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+(?:::)?discord\w*/im,
    /\bextern\s+crate\s+discord\w*/i,
    /\bdiscord\w*::/i
  ]
  for (const file of files) {
    if (file.path.endsWith('.rs')) {
      if (rustForms.some((form) => form.test(file.code))) found.push(file.path)
      continue
    }
    const hit = tsForms.some((form) =>
      [...file.code.matchAll(form)].some((m) => specifier.test(m[1] ?? ''))
    )
    if (hit) found.push(file.path)
  }
  return found
}

/** Real walks, built once at module scope. */
const cargoFiles: CargoFile[] = (() => {
  const files: CargoFile[] = []
  const root = 'src-tauri/Cargo.toml'
  files.push({ path: root, text: readFileSync(join(REPO_ROOT, root), 'utf8') })
  const crates = join(REPO_ROOT, 'src-tauri', 'crates')
  for (const entry of readdirSync(crates, { withFileTypes: true })) {
    const path = `src-tauri/crates/${entry.name}/Cargo.toml`
    if (entry.isDirectory() && existsSync(join(REPO_ROOT, path))) {
      files.push({ path, text: readFileSync(join(REPO_ROOT, path), 'utf8') })
    }
  }
  return files
})()
const frontendWalk = walkStripped(['src/frontend'])
const settingKey = findSettingKey(REPO_ROOT, ALLOW)
const importWalk = walkStripped(['src', 'src-tauri/src', 'src-tauri/crates'], {
  ext: /\.(ts|tsx|js|cjs|mjs|rs)$/
})

/** Writes `files` (repo-relative path to text) under a fresh temp directory, runs `fn`, and removes it. */
function withTree<T>(files: Record<string, string>, fn: (dir: string) => T): T {
  const dir = mkdtempSync(join(tmpdir(), 'discord-absent-'))
  try {
    for (const [path, text] of Object.entries(files)) {
      mkdirSync(dirname(join(dir, path)), { recursive: true })
      writeFileSync(join(dir, path), text)
    }
    return fn(dir)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

describe('discordPresenceAbsent', () => {
  it('no Discord dependency in package.json or any src-tauri Cargo.toml', () => {
    const pkgText = readFileSync(join(REPO_ROOT, 'package.json'), 'utf8')
    expect(findDiscordDependencies(pkgText, cargoFiles)).toEqual([])
  })

  it('no Discord toggle in src/frontend code', () => {
    expect(findFrontendToggle(frontendWalk.files)).toEqual([])
  })

  it('no Discord text in the en gamelib.json catalogue', () => {
    const json = readFileSync(
      join(REPO_ROOT, 'public/locales/en/gamelib.json'),
      'utf8'
    )
    expect(findCatalogueDiscord(json)).toEqual([])
  })

  it('the discordRPC settings key appears only in the four allow entries', () => {
    expect(settingKey.hits).toEqual([])
  })

  it('no Discord client is imported or used in src or src-tauri', () => {
    expect(findDiscordImports(importWalk.files)).toEqual([])
  })

  it('anti-vacuity: every walk reads a real tree and the schema files are walked', () => {
    assertAtOrAboveFloor(
      'discordPresenceAbsent Cargo.toml files',
      cargoFiles.length,
      CARGO_FLOOR
    )
    assertAtOrAboveFloor(
      'discordPresenceAbsent frontend files',
      frontendWalk.count,
      FRONTEND_FLOOR
    )
    assertAtOrAboveFloor(
      'discordPresenceAbsent settings-key files',
      settingKey.scanned.length,
      SETTING_KEY_FLOOR
    )
    assertAtOrAboveFloor(
      'discordPresenceAbsent import-scope files',
      importWalk.count,
      IMPORT_FLOOR
    )
    const walked = new Set(settingKey.scanned)
    expect(SETTING_SCHEMA_FILES.filter((p) => !walked.has(p))).toEqual([])
  })

  it('no ALLOW entry is stale', () => {
    expect(ALLOW).toHaveLength(4)
    expect(settingKey.stale).toEqual([])
  })

  describe('planted violations', () => {
    it('self-test: a Discord dependency is caught in package.json and Cargo.toml, a description and a comment pass', () => {
      const planted = JSON.stringify({
        dependencies: { '@xhayper/discord-rpc': '^1.0.0' },
        pnpm: { overrides: { 'discord-rpc': '1.0.0' } }
      })
      expect(findDiscordDependencies(planted, [])).toEqual([
        'package.json:dependencies:@xhayper/discord-rpc',
        'package.json:pnpm.overrides:discord-rpc'
      ])
      const cleanPkg = JSON.stringify({
        description: 'a launcher that has no discord support',
        dependencies: { react: '^18.0.0' }
      })
      expect(findDiscordDependencies(cleanPkg, [])).toEqual([])
      expect(
        findDiscordDependencies('{}', [
          {
            path: 'a/Cargo.toml',
            text: '[dependencies]\ndiscord-rich-presence = "0.2"\n'
          }
        ])
      ).toEqual(['a/Cargo.toml:2'])
      expect(
        findDiscordDependencies('{}', [
          {
            path: 'b/Cargo.toml',
            text: '[dependencies]\n# discord dropped\nserde = "1" # not discord\n'
          }
        ])
      ).toEqual([])
    })

    it('self-test: a planted frontend toggle is caught, a comment-only mention passes', () => {
      withTree(
        {
          'src/frontend/Bad.tsx':
            "export const Bad = () => <DiscordRPC />\nconst l = t('setting.discordRPC')\n",
          'src/frontend/Clean.tsx':
            '// the DiscordRPC toggle was removed in 261128-tpe\nexport const Clean = () => null\n'
        },
        (dir) => {
          const walk = walkStripped(['src/frontend'], { base: dir })
          expect(walk.count).toBe(2)
          expect(findFrontendToggle(walk.files)).toEqual([
            'src/frontend/Bad.tsx:1',
            'src/frontend/Bad.tsx:2'
          ])
        }
      )
    })

    it('self-test: a Discord catalogue entry is caught by key and by value, a clean catalogue passes', () => {
      expect(
        findCatalogueDiscord('{"setting":{"discordPresence":"x"}}')
      ).toEqual(['setting.discordPresence'])
      expect(
        findCatalogueDiscord('{"setting":{"rich":"Show on Discord"}}')
      ).toEqual(['setting.rich'])
      expect(
        findCatalogueDiscord('{"setting":{"theme":"Theme"},"list":["a"]}')
      ).toEqual([])
    })

    it('self-test: only a settings file holding the key is reported, allowed and test files are not, an unused entry is stale', () => {
      withTree(
        {
          'src/common/types.ts': 'export const k = { discordRPC: false }\n',
          'src/common/clean.ts': 'export const k = 1\n',
          'src-tauri/crates/a/tests/fixtures/golden/x.json':
            '{"discordRPC":false}\n',
          'src/__tests__/gate.ts': 'discordRPC\n',
          'src/common/gate.test.ts': 'discordRPC\n',
          'src/node_modules/m/index.js': 'discordRPC\n',
          'src-tauri/target/debug/out.rs': 'discordRPC\n',
          'src-tauri/binaries/tool.json': '{"discordRPC":1}\n'
        },
        (dir) => {
          const result = findSettingKey(dir, [
            { path: 'src-tauri/crates/a/tests/fixtures/golden/', reason: 'a' },
            { path: 'src-tauri/unused.rs', reason: 'b' }
          ])
          expect(result.hits).toEqual(['src/common/types.ts:1'])
          expect(result.stale).toEqual(['src-tauri/unused.rs'])
          expect(result.scanned.sort()).toEqual([
            'src-tauri/crates/a/tests/fixtures/golden/x.json',
            'src/common/clean.ts',
            'src/common/types.ts'
          ])
        }
      )
    })

    it('self-test: a Discord client import is caught in TypeScript and Rust, a comment and a string pass', () => {
      withTree(
        {
          'src/a.ts': "import { Client } from '@xhayper/discord-rpc'\n",
          'src/b.js': "const rpc = require('discord-rpc')\n",
          'src/c.ts': "const m = await import('discord-rich-presence')\n",
          'src-tauri/crates/x/src/lib.rs':
            'use discord_rich_presence::DiscordIpc;\n',
          'src-tauri/crates/y/src/lib.rs':
            'extern crate discord_ipc;\npub fn f() {}\n',
          'src/clean.ts':
            "// discord-rpc dropped\nexport const note = 'discord-rpc-dropped'\n",
          'src-tauri/crates/z/src/lib.rs':
            '// discord_rich_presence was dropped\npub fn g() {}\n'
        },
        (dir) => {
          const walk = walkStripped(
            ['src', 'src-tauri/src', 'src-tauri/crates'],
            { base: dir, ext: /\.(ts|tsx|js|cjs|mjs|rs)$/ }
          )
          expect(walk.count).toBe(7)
          expect(findDiscordImports(walk.files).sort()).toEqual([
            'src-tauri/crates/x/src/lib.rs',
            'src-tauri/crates/y/src/lib.rs',
            'src/a.ts',
            'src/b.js',
            'src/c.ts'
          ])
        }
      )
    })

    it('self-test: an empty tree walks no files and fails every floor', () => {
      withTree({}, (dir) => {
        const frontend = walkStripped(['src/frontend'], { base: dir })
        const imports = walkStripped(['src', 'src-tauri/src'], {
          base: dir,
          ext: /\.(ts|tsx|js|cjs|mjs|rs)$/
        })
        const key = findSettingKey(dir, ALLOW)
        expect(frontend.count).toBe(0)
        expect(imports.count).toBe(0)
        expect(key.scanned).toEqual([])
        expect(() =>
          assertAtOrAboveFloor('empty frontend', frontend.count, FRONTEND_FLOOR)
        ).toThrow(/empty frontend/)
        expect(() =>
          assertAtOrAboveFloor('empty imports', imports.count, IMPORT_FLOOR)
        ).toThrow(/empty imports/)
        expect(() =>
          assertAtOrAboveFloor(
            'empty settings key',
            key.scanned.length,
            SETTING_KEY_FLOOR
          )
        ).toThrow(/empty settings key/)
        expect(key.stale).toHaveLength(ALLOW.length)
      })
    })
  })
})
