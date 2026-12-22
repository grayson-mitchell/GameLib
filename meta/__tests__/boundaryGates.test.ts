/**
 * Phase 62 plan 01 (D-13, D-14). Proves the `.dependency-cruiser.cjs` rules fire on seeded
 * violations, that the known-violations baseline cannot grow, and that it cannot go stale.
 *
 * Seeded fixtures are generated in a temp dir at test time, never committed as `.ts` under
 * `meta/` (tsconfig.meta.json would typecheck them). Each depcruise child gets its env from
 * `createFakeHomeProfile()` -- never a hand-rolled env literal.
 *
 * Flags confirmed against `depcruise --help` for 18.7.2: `--baseline [file]`,
 * `--baseline-mode <full|shrink-only|format>`, `--ignore-known [file]`, `--output-type json`.
 */
import { spawnSync } from 'node:child_process'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  writeFileSync
} from 'node:fs'
import { dirname, join } from 'node:path'

import { createFakeHomeProfile } from '../../src/backend/testUtils/fakeHomeProfile'

const REPO_ROOT = join(__dirname, '..', '..')
const CONFIG = join(REPO_ROOT, '.dependency-cruiser.cjs')
const BASELINE = join(REPO_ROOT, '.dependency-cruiser-known-violations.json')
const DEPCRUISE = join(
  REPO_ROOT,
  'node_modules',
  'dependency-cruiser',
  'bin',
  'dependency-cruiser.mjs'
)

interface Violation {
  type?: string
  from: string
  to: string
  rule: { name: string; severity?: string }
}

interface CruiseResult {
  status: number | null
  stderr: string
  /** Violations that are NOT suppressed by --ignore-known. */
  active: Violation[]
  /** Every violation incl. ignored (severity 'ignore'). */
  all: Violation[]
}

function key(v: Violation): string {
  return `${v.rule.name}|${v.from}|${v.to}`
}

/** Pure: sorted keys of a baseline file's content. */
function baselineKeys(content: string): string[] {
  return (JSON.parse(content) as Violation[]).map(key).sort()
}

/** Pure: sorted keys of the live violation set from a `--output-type json` run. */
function liveKeys(stdout: string): string[] {
  const parsed = JSON.parse(stdout) as { summary: { violations: Violation[] } }
  return parsed.summary.violations.map(key).sort()
}

function writeTree(root: string, files: Record<string, string>): void {
  for (const [rel, content] of Object.entries(files)) {
    const abs = join(root, rel)
    mkdirSync(dirname(abs), { recursive: true })
    writeFileSync(abs, content)
  }
}

function spawnDepcruise(
  cwd: string,
  args: string[],
  baseEnv: NodeJS.ProcessEnv
): { status: number | null; stdout: string; stderr: string } {
  const run = spawnSync(process.execPath, [DEPCRUISE, ...args], {
    cwd,
    encoding: 'utf-8',
    env: baseEnv,
    maxBuffer: 64 * 1024 * 1024
  })
  return { status: run.status, stdout: run.stdout, stderr: run.stderr }
}

/**
 * Runs `fn` with a fresh isolated profile and a temp project root inside it, seeded with
 * `files` plus a minimal tsconfig.
 */
function withSeededRoot<T>(
  files: Record<string, string>,
  fn: (ctx: {
    root: string
    env: NodeJS.ProcessEnv
    cruise: (extra?: string[]) => CruiseResult
  }) => T
): T {
  const profile = createFakeHomeProfile({ prefix: 'gamelib-depcruise-' })
  try {
    const root = mkdtempSync(join(profile.root, 'proj-'))
    writeTree(root, {
      'tsconfig.json': JSON.stringify({
        compilerOptions: { baseUrl: './src/', moduleResolution: 'node' }
      }),
      ...files
    })
    const env = profile.childEnv(process.env)
    const cruise = (extra: string[] = []): CruiseResult => {
      // The json reporter always exits 0, so the exit status comes from an `err` run.
      const run = spawnDepcruise(
        root,
        ['--config', CONFIG, '--output-type', 'json', ...extra, 'src'],
        env
      )
      const gate = spawnDepcruise(
        root,
        ['--config', CONFIG, '--output-type', 'err', ...extra, 'src'],
        env
      )
      const all = (
        JSON.parse(run.stdout) as { summary: { violations: Violation[] } }
      ).summary.violations
      return {
        status: gate.status,
        stderr: gate.stderr,
        all,
        active: all.filter((v) => v.rule.severity !== 'ignore')
      }
    }
    return fn({ root, env, cruise })
  } finally {
    profile.dispose()
  }
}

const names = (r: CruiseResult): string[] => r.active.map((v) => v.rule.name)

describe('dependency-cruiser boundary rules (seeded violations)', () => {
  jest.setTimeout(60_000)

  // 66.2 WR-01: an installed npm package resolves to node_modules/<pkg>/..., so the
  // bare-name anchor alone never matched it. Seed the packages as installed.
  test('no-child-process-in-backend fires on installed npm spawn packages', () => {
    const pkgs = ['execa', 'cross-spawn', 'shelljs', 'node-pty']
    const seeded: Record<string, string> = {}
    for (const pkg of pkgs) {
      seeded[`node_modules/${pkg}/package.json`] = JSON.stringify({
        name: pkg,
        version: '1.0.0',
        main: 'index.js'
      })
      seeded[`node_modules/${pkg}/index.js`] = `module.exports = {}\n`
    }
    withSeededRoot(
      {
        ...seeded,
        'src/backend/spawny.ts': pkgs.map((p) => `import '${p}'\n`).join('')
      },
      ({ cruise }) => {
        const r = cruise()
        expect(r.status).not.toBe(0)
        const hits = r.active
          .filter((v) => v.rule.name === 'no-child-process-in-backend')
          .map((v) => v.to)
          .sort()
        expect(hits).toEqual(
          pkgs.map((p) => `node_modules/${p}/index.js`).sort()
        )
      }
    )
  })

  test('no-child-process-in-backend fires on uninstalled npm spawn packages and child_process', () => {
    withSeededRoot(
      {
        'src/backend/spawny.ts': `import 'execa'\nimport 'node:child_process'\n`
      },
      ({ cruise }) => {
        const r = cruise()
        expect(r.status).not.toBe(0)
        expect(
          r.active.filter((v) => v.rule.name === 'no-child-process-in-backend')
            .length
        ).toBe(2)
      }
    )
  })

  // 66.2 WR-02: production value-imports testUtils, so only its tests are exempt.
  test('no-child-process-in-backend covers src/backend/testUtils, not its tests', () => {
    withSeededRoot(
      {
        'src/backend/testUtils/spawny.ts': `import 'node:child_process'\n`,
        'src/backend/testUtils/__tests__/ok.test.ts': `import 'node:child_process'\n`
      },
      ({ cruise }) => {
        const r = cruise()
        expect(r.status).not.toBe(0)
        expect(
          r.active
            .filter((v) => v.rule.name === 'no-child-process-in-backend')
            .map((v) => v.from)
        ).toEqual(['src/backend/testUtils/spawny.ts'])
      }
    )
  })

  test('a backend file with no spawn import is clean', () => {
    withSeededRoot(
      { 'src/backend/quiet.ts': `import 'node:path'\n` },
      ({ cruise }) => {
        const r = cruise()
        expect(r.status).toBe(0)
        expect(names(r)).toEqual([])
      }
    )
  })
})

describe('known-violations baseline (D-14)', () => {
  jest.setTimeout(60_000)

  const X = {
    'src/backend/x.ts': `import 'node:child_process'\n`
  }
  const Y = { 'src/backend/y.ts': `import 'node:child_process'\n` }

  test('a new violation Y is not absorbed by a baseline holding X', () => {
    withSeededRoot({ ...X, ...Y }, ({ root, env, cruise }) => {
      // Write a baseline containing only X by cruising a tree without Y first.
      const baselineFile = join(root, 'baseline.json')
      const xOnly = join(root, 'src/backend/y.ts')
      const yContent = readFileSync(xOnly, 'utf-8')
      writeFileSync(xOnly, 'export const y = 1\n')
      const wrote = spawnDepcruise(
        root,
        ['--config', CONFIG, '--baseline', baselineFile, 'src'],
        env
      )
      expect(wrote.status).toBe(0)
      writeFileSync(xOnly, yContent)
      const r = cruise(['--ignore-known', baselineFile])
      expect(r.status).not.toBe(0)
      expect(r.active.map((v) => v.from)).toEqual(['src/backend/y.ts'])
    })
  })

  test('--baseline-mode shrink-only leaves a new violation out of the rewritten baseline', () => {
    withSeededRoot({ ...X, ...Y }, ({ root, env }) => {
      const baselineFile = join(root, 'baseline.json')
      const yPath = join(root, 'src/backend/y.ts')
      const yContent = readFileSync(yPath, 'utf-8')
      writeFileSync(yPath, 'export const y = 1\n')
      spawnDepcruise(
        root,
        ['--config', CONFIG, '--baseline', baselineFile, 'src'],
        env
      )
      writeFileSync(yPath, yContent)
      spawnDepcruise(
        root,
        [
          '--config',
          CONFIG,
          '--baseline',
          baselineFile,
          '--baseline-mode',
          'shrink-only',
          'src'
        ],
        env
      )
      const keys = baselineKeys(readFileSync(baselineFile, 'utf-8'))
      expect(keys).toHaveLength(1)
      expect(keys[0]).toContain('src/backend/x.ts')
      expect(keys.join('\n')).not.toContain('backend/y.ts')
    })
  })

  test('stale-baseline check detects a fixed violation left in the baseline', () => {
    withSeededRoot(X, ({ root, env, cruise }) => {
      const baselineFile = join(root, 'baseline.json')
      spawnDepcruise(
        root,
        ['--config', CONFIG, '--baseline', baselineFile, 'src'],
        env
      )
      // Fix X; the baseline still lists it.
      writeFileSync(join(root, 'src/backend/x.ts'), 'export const x = 1\n')
      const run = spawnDepcruise(
        root,
        ['--config', CONFIG, '--output-type', 'json', 'src'],
        env
      )
      const live = liveKeys(run.stdout)
      expect(live).toEqual([])
      expect(baselineKeys(readFileSync(baselineFile, 'utf-8'))).not.toEqual(
        live
      )
      expect(cruise().status).toBe(0)
    })
  })
})

describe('real repository', () => {
  jest.setTimeout(120_000)

  function cruiseRepo(extra: string[]): {
    status: number | null
    stdout: string
    stderr: string
  } {
    const profile = createFakeHomeProfile({ prefix: 'gamelib-depcruise-' })
    try {
      return spawnDepcruise(
        REPO_ROOT,
        ['--config', CONFIG, ...extra, 'src/backend'],
        profile.childEnv(process.env)
      )
    } finally {
      profile.dispose()
    }
  }

  test('src/backend is clean with no baseline', () => {
    const run = cruiseRepo(['--output-type', 'err'])
    expect(run.status).toBe(0)
  })

  test('no baseline file exists and the boundaries script does not use one', () => {
    expect(existsSync(BASELINE)).toBe(false)
    const pkg = JSON.parse(
      readFileSync(join(REPO_ROOT, 'package.json'), 'utf-8')
    ) as { scripts: Record<string, string> }
    expect(pkg.scripts.boundaries).not.toContain('--ignore-known')
  })
})
