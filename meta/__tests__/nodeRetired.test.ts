/**
 * The return gate for what Phase 98.5 and Phase 99 deleted (RET-01, RET-03, D-07 source half): GameLib
 * ships no Node program. `src/backend`, the sidecar, its SEA build and checks, the backend jest project,
 * `externalBin` and the sidecar CI steps must not come back.
 *
 * "Back" means tracked by git or named in configuration. An untracked leftover on one machine, such as an
 * old binary in `src-tauri/binaries/`, does not fail this gate. The built package is not inspected here.
 *
 * The wire names `sidecar_invoke`, `sidecar_send` and `sidecar_store_snapshot` stay; no rule matches them.
 *
 * The convention about the sidecar is retired with it (Phase 99): the conventions table of `CLAUDE.md`
 * and the headings of the `gamelib-conventions` skill must not bring it back. Prose is not checked,
 * because both keep the history.
 */
import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import { load } from 'js-yaml'

const REPO_ROOT = path.resolve(__dirname, '..', '..')

const RETIRED_ROOTS: readonly string[] = [
  'src/backend/',
  'src/sidecar/',
  'src-tauri/binaries/'
]

const DELETED_FILES: readonly string[] = [
  'src/common/types/ipc/rustInvoke.ts',
  'src-tauri/src/sidecar.rs',
  'src-tauri/src/rust_dispatch.rs',
  'src-tauri/src/sidecar_served_ledger.rs',
  'meta/buildSidecar.ts',
  'meta/buildSidecarSea.ts',
  'meta/sidecarExitCheck.ts',
  'meta/sidecarStartupSmoke.cjs',
  'meta/coldBootTiming.ts',
  'meta/probeSeaInWorker.ts',
  'meta/esbuildWorkerBundleShared.ts'
]

/** Retired as `<name>.ts` under `src/`; the names are too common to ban elsewhere. */
const DELETED_MODULE_NAMES: readonly string[] = [
  'processGuards',
  'legacyZoomDataCleanup',
  'nativeImageShim',
  'quitHandler',
  'protocol',
  'bootstrap'
]

const DELETED_PACKAGES: readonly string[] = [
  'lzma',
  'zstddec',
  'lzma-native',
  'steam-user',
  'steam-session',
  'conf',
  '@node-steam/vdf',
  'steam-shortcut-editor',
  'postject'
]

/** A retired script, build variable, binary or `meta/` file, as a command line or an env entry names it. */
const RETIRED_COMMAND =
  /build:sidecar|smoke:sidecar|smoke:exit-check|GAMELIB_SIDECAR_TARGET_TRIPLE|sidecar_triple|gamelib-sidecar|src\/sidecar\b|\b(?:buildSidecar|buildSidecarSea|sidecarExitCheck|sidecarStartupSmoke|coldBootTiming|probeSeaInWorker|esbuildWorkerBundleShared)\b/

const TAURI_CONFIGS: readonly string[] = [
  'src-tauri/tauri.conf.json',
  'src-tauri/tauri.linux.conf.json',
  'src-tauri/tauri.macos.conf.json',
  'src-tauri/tauri.windows.conf.json'
]

const REQUIRED_WORKFLOWS: readonly string[] = [
  'release-tauri.yml',
  'rust-test.yml',
  'test.yml',
  'lint.yml'
]

function filesUnderRetiredRoots(tracked: readonly string[]): string[] {
  return tracked.filter((file) =>
    RETIRED_ROOTS.some((root) => file.startsWith(root))
  )
}

function revivedBasenames(tracked: readonly string[]): string[] {
  return tracked.filter((file) => {
    const base = path.posix.basename(file)
    return (
      base.startsWith('gamelib-sidecar') ||
      base.endsWith('FlowRegistration.ts') ||
      (file.startsWith('src/') &&
        DELETED_MODULE_NAMES.some((name) => base === `${name}.ts`))
    )
  })
}

function revivedFiles(tracked: readonly string[]): string[] {
  return tracked.filter((file) => DELETED_FILES.includes(file))
}

type Manifest = Record<string, unknown>

/** `<section>: <name>` for each retired package in any dependency section of a `package.json`. */
function retiredPackages(manifest: Manifest): string[] {
  return Object.entries(manifest)
    .filter(([section]) => /dependencies$/i.test(section))
    .flatMap(([section, value]) => {
      const names = Array.isArray(value)
        ? (value as string[])
        : Object.keys((value ?? {}) as object)
      return names
        .filter((name) => DELETED_PACKAGES.includes(name))
        .map((name) => `${section}: ${name}`)
    })
}

function retiredScripts(manifest: Manifest): string[] {
  const scripts = (manifest.scripts ?? {}) as Record<string, string>
  return Object.entries(scripts)
    .filter(([name, command]) => RETIRED_COMMAND.test(`${name}\n${command}`))
    .map(([name]) => name)
}

interface TauriConfig {
  bundle?: { externalBin?: unknown; resources?: unknown }
}

function retiredBundleEntries(config: TauriConfig): string[] {
  const found: string[] = []
  const bundle = config.bundle ?? {}
  if ('externalBin' in bundle) found.push('bundle.externalBin')
  const resources = bundle.resources ?? []
  // Array form: each entry is a source. Object form: source -> target, and either side may name it.
  const entries = Array.isArray(resources)
    ? (resources as string[])
    : Object.entries(resources as Record<string, string>).flat()
  for (const entry of entries) {
    const base = path.posix.basename(entry)
    if (
      base === 'node' ||
      base === 'node.exe' ||
      base.endsWith('.node') ||
      base.startsWith('gamelib-sidecar')
    ) {
      found.push(entry)
    }
  }
  return found
}

interface JestProject {
  displayName?: string | { name?: string }
  rootDir?: string
  roots?: string[]
}

function retiredJestProjects(
  projects: readonly (string | JestProject)[]
): string[] {
  return projects.flatMap((project) => {
    const config = typeof project === 'string' ? {} : project
    const name =
      typeof config.displayName === 'string'
        ? config.displayName
        : config.displayName?.name
    const dirs =
      typeof project === 'string'
        ? [project]
        : [config.rootDir ?? '', ...(config.roots ?? [])]
    const retired =
      name === 'Backend' ||
      dirs.some((dir) => /src\/(backend|sidecar)\b/.test(dir))
    return retired ? [JSON.stringify(project)] : []
  })
}

interface Step {
  name?: string
  run?: string
  env?: Record<string, unknown>
}

interface Workflow {
  env?: Record<string, unknown>
  jobs?: Record<string, { env?: Record<string, unknown>; steps?: Step[] }>
}

/** Drops whole-line shell comments, so prose about a retired step is not a step. */
function withoutComments(script: string): string {
  return script
    .split('\n')
    .filter((line) => !line.trimStart().startsWith('#'))
    .join('\n')
}

function envText(env: Record<string, unknown> | undefined): string {
  return Object.entries(env ?? {})
    .map(([key, value]) => `${key}=${String(value)}`)
    .join('\n')
}

/** Every command body and env block of a parsed workflow. YAML comments are gone with the parse. */
function workflowCommands(workflow: Workflow): string[] {
  const commands = [envText(workflow.env)]
  for (const job of Object.values(workflow.jobs ?? {})) {
    commands.push(envText(job.env))
    for (const step of job.steps ?? []) {
      commands.push(withoutComments(step.run ?? ''), envText(step.env))
    }
  }
  return commands.filter(Boolean)
}

/** The lines of `commands` that name something retired. */
function retiredCommandLines(commands: readonly string[]): string[] {
  return commands
    .flatMap((command) => command.split('\n'))
    .filter((line) => RETIRED_COMMAND.test(line))
}

const CONVENTIONS_SKILL = '.claude/skills/gamelib-conventions/SKILL.md'
const RUST_CONTRACT_HEADING = 'The Rust shutdown contract'

/** The table rows between the two markers of `CLAUDE.md`'s conventions region. */
function conventionRows(claude: string): string[] {
  const region =
    /<!-- GSD:conventions-start[\s\S]*?<!-- GSD:conventions-end/.exec(claude)
  return (region?.[0] ?? '').split('\n').filter((line) => line.startsWith('|'))
}

function claudeConventionProblems(claude: string): string[] {
  const rows = conventionRows(claude)
  const problems = rows
    .filter((row) => /sidecar/i.test(row))
    .map((row) => `row names a sidecar: ${row}`)
  // Also the guard against an empty walk: a lost region or table has no such row.
  if (!rows.some((row) => row.includes('gamelib-proc'))) {
    problems.push('no row names gamelib-proc')
  }
  return problems
}

function skillConventionProblems(skill: string): string[] {
  const headings = skill
    .split('\n')
    .filter((line) => /^#{1,6} /.test(line))
    .map((line) => line.replace(/^#+ /, ''))
  const problems = headings
    .filter((heading) => /sidecar/i.test(heading))
    .map((heading) => `heading names a sidecar: ${heading}`)
  if (!headings.some((heading) => heading.startsWith(RUST_CONTRACT_HEADING))) {
    problems.push(`no heading "${RUST_CONTRACT_HEADING}"`)
  }
  return problems
}

function read(relative: string): string {
  return readFileSync(path.join(REPO_ROOT, relative), 'utf8')
}

function trackedFiles(): string[] {
  return execFileSync('git', ['ls-files', '-z'], {
    cwd: REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024
  })
    .split('\0')
    .filter(Boolean)
}

describe('the detectors', () => {
  test('a planted file under each retired root is reported, tests included', () => {
    const planted = [
      'src/backend/sidecar/main.ts',
      'src/backend/planted.test.ts',
      'src/sidecar/index.ts',
      'src-tauri/binaries/.gitignore',
      'src/common/types.ts'
    ]
    expect(filesUnderRetiredRoots(planted)).toEqual([
      'src/backend/sidecar/main.ts',
      'src/backend/planted.test.ts',
      'src/sidecar/index.ts',
      'src-tauri/binaries/.gitignore'
    ])
  })

  test('a planted retired basename is reported by name', () => {
    expect(
      revivedBasenames([
        'public/gamelib-sidecar-x86_64-pc-windows-msvc.exe',
        'src/frontend/loginFlowRegistration.ts',
        'src/common/bootstrap.ts',
        'src/common/types/protocol.d.ts',
        'meta/bootstrap.ts'
      ])
    ).toEqual([
      'public/gamelib-sidecar-x86_64-pc-windows-msvc.exe',
      'src/frontend/loginFlowRegistration.ts',
      'src/common/bootstrap.ts'
    ])
  })

  test('a planted deleted file is reported', () => {
    expect(
      revivedFiles([
        'meta/buildSidecarSea.ts',
        'src-tauri/src/sidecar.rs',
        'src-tauri/src/sidecar_absent_proof.rs'
      ])
    ).toEqual(['meta/buildSidecarSea.ts', 'src-tauri/src/sidecar.rs'])
  })

  test('a planted retired package is reported in every dependency section', () => {
    expect(
      retiredPackages({
        dependencies: { conf: '1', react: '18' },
        devDependencies: { postject: '1' },
        optionalDependencies: { 'lzma-native': '8' },
        peerDependencies: { 'steam-user': '5' },
        bundledDependencies: ['zstddec'],
        scripts: { conf: 'tsc' }
      })
    ).toEqual([
      'dependencies: conf',
      'devDependencies: postject',
      'optionalDependencies: lzma-native',
      'peerDependencies: steam-user',
      'bundledDependencies: zstddec'
    ])
  })

  test('a planted sidecar script is reported and a node meta script is not', () => {
    expect(
      retiredScripts({
        scripts: {
          'build:sidecar': 'node meta/runTs.cjs meta/x.ts',
          'smoke:sidecar': 'node meta/x.cjs',
          packaged: 'pnpm build:sidecar-sea && tauri build',
          'sign:macos-resources': 'node meta/runTs.cjs meta/signMachO.ts'
        }
      })
    ).toEqual(['build:sidecar', 'smoke:sidecar', 'packaged'])
  })

  test('a planted externalBin, addon or node resource is reported', () => {
    expect(retiredBundleEntries({ bundle: { externalBin: [] } })).toEqual([
      'bundle.externalBin'
    ])
    expect(
      retiredBundleEntries({
        bundle: { resources: ['../build/addon.node', '../build/bin/'] }
      })
    ).toEqual(['../build/addon.node'])
    expect(
      retiredBundleEntries({
        bundle: { resources: { '../build/x': 'build/node.exe' } }
      })
    ).toEqual(['build/node.exe'])
  })

  test('a planted Backend jest project or backend root is reported', () => {
    const planted = [
      { displayName: 'Backend' },
      { displayName: { name: 'Backend' } },
      '<rootDir>/src/backend',
      { displayName: 'Other', roots: ['<rootDir>/src/backend'] },
      { displayName: 'Meta', roots: ['<rootDir>/meta'] },
      '<rootDir>/src/common'
    ]
    expect(retiredJestProjects(planted)).toEqual(
      planted.slice(0, 4).map((project) => JSON.stringify(project))
    )
  })

  test('a planted sidecar step is reported and the same words in a comment are not', () => {
    const planted = load(`
jobs:
  release:
    steps:
      # pnpm build:sidecar-sea
      - run: |
          # GAMELIB_SIDECAR_TARGET_TRIPLE
          echo ok
      - run: pnpm build:sidecar-sea
      - run: echo ok
        env:
          GAMELIB_SIDECAR_TARGET_TRIPLE: x
`) as Workflow
    expect(retiredCommandLines(workflowCommands(planted))).toEqual([
      'pnpm build:sidecar-sea',
      'GAMELIB_SIDECAR_TARGET_TRIPLE=x'
    ])
  })

  test('a planted sidecar row is reported, and so is a table without the Rust row', () => {
    const table = (...rows: string[]): string =>
      [
        '<!-- GSD:conventions-start source:hand-maintained -->',
        ...rows,
        '<!-- GSD:conventions-end -->',
        '| a sidecar row outside the region |'
      ].join('\n')
    const rust = '| add exit work in Rust | Spawn through `gamelib-proc` |'
    const old =
      '| create a timer, watcher, socket or child handle in the sidecar | `unref()` it |'
    expect(claudeConventionProblems(table(rust))).toEqual([])
    expect(claudeConventionProblems(table(old, rust))).toEqual([
      `row names a sidecar: ${old}`
    ])
    expect(claudeConventionProblems(table())).toEqual([
      'no row names gamelib-proc'
    ])
    expect(claudeConventionProblems(rust)).toEqual([
      'no row names gamelib-proc'
    ])
  })

  test('a planted sidecar heading is reported, and so is a missing Rust heading', () => {
    const rust = `### ${RUST_CONTRACT_HEADING} (gamelib-proc spawns)`
    const old = "### The sidecar's exit contract (stdin owns its lifetime)"
    expect(skillConventionProblems(`${rust}\n\nthe sidecar, in prose`)).toEqual(
      []
    )
    expect(skillConventionProblems(`${old}\n${rust}`)).toEqual([
      "heading names a sidecar: The sidecar's exit contract (stdin owns its lifetime)"
    ])
    expect(skillConventionProblems('## Conventions')).toEqual([
      `no heading "${RUST_CONTRACT_HEADING}"`
    ])
  })

  test('the wire names are not reported by any rule', () => {
    const wire = ['sidecar_invoke', 'sidecar_send', 'sidecar_store_snapshot']
    const files = wire.map((name) => `src/common/${name}.ts`)
    expect(filesUnderRetiredRoots(files)).toEqual([])
    expect(revivedBasenames(files)).toEqual([])
    expect(revivedFiles(files)).toEqual([])
    expect(retiredCommandLines(wire)).toEqual([])
    expect(
      retiredScripts({
        scripts: Object.fromEntries(wire.map((name) => [name, name]))
      })
    ).toEqual([])
    expect(retiredBundleEntries({ bundle: { resources: wire } })).toEqual([])
  })
})

describe('the live tree', () => {
  const tracked = trackedFiles()
  const manifest = JSON.parse(read('package.json')) as Manifest

  test('the listing is the repository', () => {
    expect(tracked).toContain('package.json')
    expect(tracked).toContain('src/common/types/sidecarTransport.ts')
  })

  test('nothing is tracked under a retired root', () => {
    expect(filesUnderRetiredRoots(tracked)).toEqual([])
  })

  test('no retired basename is tracked', () => {
    expect(revivedBasenames(tracked)).toEqual([])
  })

  test('no deleted file is tracked', () => {
    expect(revivedFiles(tracked)).toEqual([])
  })

  test('package.json has no retired package', () => {
    expect(retiredPackages(manifest)).toEqual([])
  })

  test('package.json has no sidecar script', () => {
    expect(retiredScripts(manifest)).toEqual([])
  })

  test('the conventions hold the Rust shutdown contract and no sidecar rule', () => {
    expect(claudeConventionProblems(read('CLAUDE.md'))).toEqual([])
    expect(skillConventionProblems(read(CONVENTIONS_SKILL))).toEqual([])
  })

  test('no tauri config bundles a second program', () => {
    const configs = tracked.filter((file) =>
      /^src-tauri\/tauri[^/]*\.conf\.json$/.test(file)
    )
    expect(configs).toEqual(expect.arrayContaining([...TAURI_CONFIGS]))
    for (const file of configs) {
      const config = JSON.parse(read(file)) as TauriConfig
      expect({ file, found: retiredBundleEntries(config) }).toEqual({
        file,
        found: []
      })
    }
  })

  test('no jest project is the backend', () => {
    // Read by plain node: the project configs require `tsconfig.json` with no extension, which the
    // Meta project's own module resolution does not take.
    const script = `
      const path = require('node:path')
      const root = require(path.resolve('jest.config.js'))
      const loaded = root.projects.map((project) =>
        require(path.join(project.replace('<rootDir>', process.cwd()), 'jest.config.js'))
      )
      process.stdout.write(JSON.stringify({ paths: root.projects, loaded }))
    `
    const { paths, loaded } = JSON.parse(
      execFileSync(process.execPath, ['-e', script], {
        cwd: REPO_ROOT,
        encoding: 'utf8'
      })
    ) as { paths: string[]; loaded: JestProject[] }
    expect(loaded.length).toBeGreaterThanOrEqual(5)
    expect(retiredJestProjects([...paths, ...loaded])).toEqual([])
  })

  test('no workflow step builds, ships or checks a sidecar', () => {
    const directory = '.github/workflows'
    const names = readdirSync(path.join(REPO_ROOT, directory)).filter((name) =>
      /\.ya?ml$/.test(name)
    )
    expect(names).toEqual(expect.arrayContaining([...REQUIRED_WORKFLOWS]))
    for (const name of names) {
      const commands = workflowCommands(
        load(read(`${directory}/${name}`)) as Workflow
      )
      // An empty walk of a workflow this gate must see would pass for the wrong reason.
      if (REQUIRED_WORKFLOWS.includes(name)) {
        expect({ name, read: commands.length > 0 }).toEqual({
          name,
          read: true
        })
      }
      expect({ name, found: retiredCommandLines(commands) }).toEqual({
        name,
        found: []
      })
    }
  })

  test('no git hook runs a sidecar command', () => {
    const hooks = readdirSync(path.join(REPO_ROOT, '.husky')).filter((name) =>
      statSync(path.join(REPO_ROOT, '.husky', name)).isFile()
    )
    expect(hooks).toContain('pre-commit')
    for (const name of hooks) {
      const script = withoutComments(read(`.husky/${name}`))
      expect({ name, found: retiredCommandLines([script]) }).toEqual({
        name,
        found: []
      })
    }
  })
})
