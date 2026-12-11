/**
 * The harness for the Phase 92 GOG oracles (92-06, D-13, D-18).
 *
 * An oracle test drives the real TypeScript GOG code on an isolated fake HOME and records what it did as a
 * golden under `src-tauri/crates/gamelib-gog/tests/fixtures/golden/<family>/<case>.json`. The Rust port is
 * later held to those bytes. No expected value is typed by hand: `GAMELIB_WRITE_GOG_GOLDEN=1` writes the
 * goldens from the TypeScript, and the default mode compares against them (a hand edit therefore fails the
 * compare run). Write mode exists only here, in the TypeScript harness: nothing on the Rust side records a
 * golden. `deltas.json` is the one file `recordDelta` writes for a person: it notes a deliberate Rust
 * difference (D-20).
 *
 * Fixture layout, per family:
 *   golden/<family>/<case>.json     what the TypeScript produced for the case
 *   golden/<family>/MANIFEST.json   { count, floor }
 *   golden/<family>/deltas.json     case id -> a documented Rust-side difference (optional)
 *   transcripts/<case>/             the 92-05 captures (`loadTranscript` reads them)
 *   recorded/<case>/                the 92-05 library exchanges (`scriptedHttp.loadRecordedExchanges` reads them)
 *
 * Nothing here is a module mock: the `jest.mock` family is counted by the jestMock ratchet in
 * `meta/backendDiCeilings`, and this plan leaves that count unchanged. Seams are the injected deps of
 * `createTestManagerDeps`: the runner transport (`scriptedRunner.ts`), the HTTP adapter
 * (`scriptedHttp.ts`) and the login window seam (below). The command runner is the REAL
 * `createRunnerAdapter`, over the scripted `requestRustInvoke`.
 *
 * Two-profile rule (D-18): every case runs on a fresh `createFakeHomeProfile()` and never reads the real
 * HOME. The harness spawns nothing. `TZ` is `UTC` and `Date` is pinned at `PINNED_NOW_MS` for the length of
 * a case, and `process.platform` and the `environment` flags say the case's platform until it ends.
 *
 * Placeholders `normalisePaths` writes: `<HOME>` (the profile), `<CONFIG>` (the gogdl config folder), `<TOOLS>`,
 * `<REPO>` (the checkout) and `<BIN>` (the bundled `public/bin` root; the `process.arch` segment right after
 * it is `<ARCH>`). A golden that carries a profile path is a leak, so the matcher is applied to every string
 * of a recorded value.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeClock, type FakeClock } from 'backend/testUtils/fakeClock'
import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from 'backend/testUtils/fakeHomeProfile'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestGogRuntime } from 'backend/testUtils/testGogRuntime'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { injectPlatform } from 'backend/testUtils/launchOracle/probes'
import { pinDate, withUtc } from 'backend/testUtils/steamServicesOracle/harness'
import { derivePaths } from 'backend/process/appPaths'
import type { AppPaths } from 'backend/process/context'
import type { ManagerDeps } from 'backend/services/types'
import type { AppSettings, ExecResult } from 'common/types'
import type { GogGameInfo } from 'common/types/gog'
import { createRunnerAdapter } from 'backend/runnerAdapter'
import { runnerKill } from 'backend/launchrust/runner'
import LogWriter from 'backend/logger/targetWriter'
import GOGLibraryManager from 'backend/storeManagers/gog/library'
import type GOGGame from 'backend/storeManagers/gog/games'
import { deriveGogPaths } from 'backend/storeManagers/gog/constants'
import {
  createLoginWindowSeamSlot,
  type LoginWindowSeam
} from 'backend/login/loginWindowSeam'
import {
  installScriptedHttp,
  type HttpScriptStep,
  type ScriptedHttp
} from './scriptedHttp'
import {
  createRecordingRunnerStreams,
  createScriptedRustInvoke,
  type RecordedInvocation,
  type RecordedReply,
  type RecordedRunnerCall,
  type RunnerScriptStep,
  type ScriptedRustInvoke
} from './scriptedRunner'

/**
 * The instant every case runs at: `Date` and the profile's fake clock both say this.
 *
 * @public asserted by the harness self-test and by the family oracles of 92-08 and after
 */
export const PINNED_NOW_MS = Date.UTC(2026, 11, 11, 12, 0, 0)

/** The host platforms a case can say it runs on. */
export type OraclePlatform = 'darwin' | 'linux' | 'win32'

const MANAGER_PLATFORM = {
  darwin: 'mac',
  linux: 'linux',
  win32: 'windows'
} as const

/** The mode of `GogGoldenOptions`, named for a later oracle's own options. */
type GogGoldenMode = 'write' | 'compare'

/** Where a golden lives and which mode it runs in; the default root is the crate's fixtures. */
export interface GogGoldenOptions {
  mode?: GogGoldenMode
  /** Overrides the fixtures root (the harness's own test points it at a scratch directory). */
  root?: string
}

/** The repo root, so `publicDir` points at the real `public/` tree. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

const DEFAULT_FIXTURES_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-gog',
  'tests',
  'fixtures'
)

const fixturesRootOf = (options?: GogGoldenOptions): string =>
  options?.root ?? DEFAULT_FIXTURES_ROOT

const goldenDir = (family: string, options?: GogGoldenOptions): string =>
  join(fixturesRootOf(options), 'golden', family)

/** `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens, anything else compares. */
function gogGoldenMode(options?: GogGoldenOptions): GogGoldenMode {
  if (options?.mode) return options.mode
  return process.env.GAMELIB_WRITE_GOG_GOLDEN === '1' ? 'write' : 'compare'
}

/**
 * Builds the profile-local `public/` tree the oracle profile's `publicDir` points at, and returns its root.
 *
 * Why it exists: `getGOGdlBin` -> `archSpecificBinary` throws when `<publicDir>/bin/<arch>/<platform>/...` is
 * absent, and `public/bin` is a gitignored download that `.github/workflows/test.yml` never makes. The oracles
 * script the runner and spawn nothing, so an empty placeholder file per platform is all the resolver needs.
 * Every other top-level entry of the real `public/` is a symlink to the real entry (read-only use);
 * `fake.dispose()` removes the links and never their targets (`rmSync` does not follow a symlink).
 */
function createOracleRunnerPlaceholders(home: string): string {
  const publicRoot = join(home, 'public')
  mkdirSync(publicRoot, { recursive: true })
  const realPublic = join(REPO_ROOT, 'public')
  if (existsSync(realPublic)) {
    for (const entry of readdirSync(realPublic)) {
      if (entry === 'bin') continue
      symlinkSync(join(realPublic, entry), join(publicRoot, entry))
    }
  }
  // The layout `archSpecificBinary` expects: a macOS onedir runner is `gogdl/gogdl`, Windows appends `.exe`,
  // anything else is a flat `gogdl`. Cases inject `process.platform`, and the resolver then looks under the
  // injected platform's folder, so every platform gets a placeholder, not only the host's.
  const runnerByPlatform: Record<OraclePlatform, string[]> = {
    darwin: ['gogdl', 'gogdl'],
    linux: ['gogdl'],
    win32: ['gogdl.exe']
  }
  for (const [platform, segments] of Object.entries(runnerByPlatform)) {
    const runner = join(publicRoot, 'bin', process.arch, platform, ...segments)
    mkdirSync(dirname(runner), { recursive: true })
    writeFileSync(runner, '')
  }
  return publicRoot
}

/**
 * One call the code under test made on the login window seam.
 *
 * @public the element type of `GogOracleProfile.loginWindow`, which 92-08's sign-out census records
 */
export interface LoginWindowCall {
  method: keyof LoginWindowSeam
  args: unknown[]
}

/**
 * What answers the seam's methods, by name; a method with no handler rejects.
 *
 * @public the argument of `GogOracleProfile.scriptLoginWindow`, which 92-08's sign-out census calls
 */
export type LoginWindowScript = {
  [M in keyof LoginWindowSeam]?: (
    ...args: Parameters<LoginWindowSeam[M]>
  ) => Awaited<ReturnType<LoginWindowSeam[M]>>
}

/** What a case runs over. */
export interface GogOracleProfile {
  /** The isolated fake HOME and its disposer (the eight home variables all point inside it). */
  readonly fake: FakeHomeProfile
  readonly home: string
  /** The platform the case says it runs on. */
  readonly platform: OraclePlatform
  /** `<appData>/GameLib`: where the store files live. */
  readonly userData: string
  /** The gogdl config folder the manager derives. */
  readonly gogdlConfigPath: string
  readonly toolsPath: string
  /** A full AppPaths over the profile. */
  readonly paths: AppPaths
  /** The deps every GOG module under test is given. */
  readonly deps: ManagerDeps
  /** The real GOG library manager over `deps`, as `createStoreManagers` builds it. */
  readonly gog: GOGLibraryManager
  /** The fake clock the deps run on, at `PINNED_NOW_MS` until `advance` moves it. */
  readonly clock: FakeClock
  /** The scripted transport: its recordings are what a golden holds. */
  readonly rust: ScriptedRustInvoke
  /** Every runner call the code under test made, in order. */
  readonly runnerCalls: readonly RecordedRunnerCall[]
  /** Every message sent to the renderer, `{ channel, payload }`, the payload taken at call time. */
  readonly emits: ReadonlyArray<{ channel: string; payload: unknown }>
  /** The scripted HTTP seam: every request is matched against its script, and an unscripted one rejects. */
  readonly http: ScriptedHttp
  /** Every call on the login window seam. */
  readonly loginWindow: readonly LoginWindowCall[]
  /** The game `id` as a `GOGGame`. */
  game(id: string): GOGGame
  /** Puts `entries` into the manager's in-memory library, as a refresh would. */
  seedLibrary(entries: readonly GogGameInfo[]): void
  /** Adds runner steps. */
  scriptRunner(steps: readonly RunnerScriptStep[]): void
  /** Adds HTTP answers. */
  scriptHttp(steps: readonly HttpScriptStep[]): void
  /** Answers the named channels other than `launch_runner_call`. */
  scriptRust(
    channels: Readonly<Record<string, (args: unknown[]) => unknown>>
  ): void
  /** Answers the named login window seam methods. */
  scriptLoginWindow(script: LoginWindowScript): void
  /** Moves the fake clock. */
  advance(ms: number): void
  /** Everything recorded so far, normalised and ready to be a golden's body. */
  takeRecorded(): RecordedCase
  /** `text` with every path of this profile replaced by its placeholder. */
  normalise(text: string): string
  /** `value` with `normalise` applied to every string in it (keys are left alone). */
  normaliseValue<T>(value: T): T
}

/** What a case recorded, in the shape a golden holds it. */
interface RecordedCase {
  runnerCalls: RecordedRunnerCall[]
  replies: RecordedReply[]
  delivered: string[][]
  execResults: ExecResult[]
  rust: RecordedInvocation[]
  http: Array<ScriptedHttp['exchanges'][number]>
  emits: Array<{ channel: string; payload: unknown }>
  loginWindow: LoginWindowCall[]
}

export interface GogOracleProfileOptions {
  /** The host platform the case runs on (default `darwin`). */
  platform?: OraclePlatform
  /** Files written under `userData`, `{ "<relative path>": "<utf8 text>" }` (`gog_store/*`, the caches). */
  seedFiles?: Readonly<Record<string, string>>
  /** The global settings `config.getSettings()` answers (`maxWorkers`, `altGogdlBin`, `disableLogs`, ...). */
  settings?: Partial<AppSettings>
  /** Whether the online monitor says online (default true). */
  online?: boolean
}

/**
 * Runs `fn` over a fresh fake HOME profile (one per case, never reused) and disposes it afterwards, whatever
 * `fn` did. The layout is the macOS one on every host, on purpose, so a recorded path is the same wherever the
 * golden is compared.
 */
export async function withGogOracleProfile<T>(
  fn: (profile: GogOracleProfile) => Promise<T> | T,
  options: GogOracleProfileOptions = {}
): Promise<T> {
  const platform = options.platform ?? 'darwin'
  return withUtc(async () => {
    const restoreDate = pinDate(PINNED_NOW_MS)
    const restorePlatform = injectPlatform(MANAGER_PLATFORM[platform])
    const fake = createFakeHomeProfile({ prefix: 'gamelib-gog-oracle-' })
    try {
      return await runCase(fake, platform, options, fn)
    } finally {
      fake.dispose()
      restorePlatform()
      restoreDate()
    }
  })
}

async function runCase<T>(
  fake: FakeHomeProfile,
  platform: OraclePlatform,
  options: GogOracleProfileOptions,
  fn: (profile: GogOracleProfile) => Promise<T> | T
): Promise<T> {
  const home = fake.root
  const appData = join(home, 'Library', 'Application Support')
  const derived = derivePaths({
    appData,
    configRoot: join(home, '.config'),
    home,
    userHome: home,
    flatpakHome: home,
    appRoot: REPO_ROOT,
    assetDir: 'public',
    arch: process.arch,
    tempDir: join(home, 'tmp')
  })
  const publicDir = createOracleRunnerPlaceholders(home)
  const paths = createTestAppPaths(home, { ...derived, appData, publicDir })
  mkdirSync(derived.userData, { recursive: true })
  const { gogdlConfigPath } = deriveGogPaths(paths)
  for (const [rel, text] of Object.entries(options.seedFiles ?? {})) {
    assertSeedPath(rel)
    const target = join(derived.userData, ...rel.split('/'))
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, text)
  }
  const normalise = pathNormaliser({
    home,
    configPath: dirname(gogdlConfigPath),
    toolsPath: derived.toolsPath
  })
  const normaliseValue = <V>(value: V): V => normaliseDeep(value, normalise)

  // Always installed, so a request nobody scripted rejects instead of reaching the network.
  const http = installScriptedHttp([], { normalise })
  const clock = createFakeClock(PINNED_NOW_MS)
  const streams = createRecordingRunnerStreams({
    kill: (streamId) =>
      runnerKill({ requestRustInvoke: rust.requestRustInvoke }, streamId)
  })
  const rust = createScriptedRustInvoke({ streams, normaliseValue })

  // One writer per runner, as the boot caches them, so only a run's first call hands its rotation off.
  const runnerWriters = new Map<string, LogWriter>()
  const commandRunner = createRunnerAdapter({
    requestRustInvoke: rust.requestRustInvoke,
    streams,
    getRunnerLogWriter: (runner) => {
      const known = runnerWriters.get(runner)
      if (known) return known
      const writer = new LogWriter({ kind: 'runner', runner }, false)
      runnerWriters.set(runner, writer)
      return writer
    },
    flushLogs: () => Promise.resolve()
  })

  const emits: Array<{ channel: string; payload: unknown }> = []
  const loginCalls: LoginWindowCall[] = []
  const loginScript: LoginWindowScript = {}
  const loginSeam = createScriptedLoginSeam(loginCalls, loginScript)
  const loginWindowSeam = createLoginWindowSeamSlot()
  loginWindowSeam.install(loginSeam)

  const library = {} as ManagerDeps['libraryManagers']
  const deps = createTestManagerDeps({
    libraryManagers: library,
    paths,
    stores: createTestStores({}, createTestStoreRoot(derived.userData)),
    clock,
    config: createTestGlobalConfig(options.settings),
    commandRunner,
    requestRustInvoke: rust.requestRustInvoke,
    onlineMonitor: createTestOnlineMonitor({ online: options.online ?? true }),
    gogRuntime: createTestGogRuntime(clock),
    loginWindowSeam,
    sendFrontendMessage: ((channel: string, payload: unknown) => {
      emits.push({
        channel,
        payload: normaliseValue(jsonSafe(structuredClone(payload)))
      })
    }) as unknown as ManagerDeps['sendFrontendMessage']
  })
  const gog = new GOGLibraryManager(deps)
  Object.assign(library, { gog })

  const profile: GogOracleProfile = {
    fake,
    home,
    platform,
    userData: derived.userData,
    gogdlConfigPath,
    toolsPath: derived.toolsPath,
    paths,
    deps,
    gog,
    clock,
    rust,
    runnerCalls: rust.runnerCalls,
    emits,
    http,
    loginWindow: loginCalls,
    game: (id) => gog.getGame(id),
    seedLibrary(entries) {
      for (const entry of entries) {
        deps.gogRuntime.libraryState.library.set(entry.app_name, entry)
      }
    },
    scriptRunner: (steps) => rust.script(steps),
    scriptHttp: (steps) => http.script(steps),
    scriptRust: (channels) => rust.scriptChannels(channels),
    scriptLoginWindow: (script) => Object.assign(loginScript, script),
    advance: (ms) => clock.advance(ms),
    takeRecorded: () => ({
      runnerCalls: [...rust.runnerCalls],
      replies: [...rust.replies],
      delivered: rust.delivered.map((chunks) => [...chunks]),
      execResults: [...rust.execResults],
      rust: [...rust.invocations],
      http: [...http.exchanges],
      emits: [...emits],
      loginWindow: loginCalls.map((call) => ({
        method: call.method,
        args: normaliseValue(jsonSafe(structuredClone(call.args))) as unknown[]
      }))
    }),
    normalise,
    normaliseValue
  }
  try {
    return await fn(profile)
  } finally {
    http.restore()
  }
}

/**
 * A login window seam that records every call and answers it from the script. An unscripted method rejects
 * naming only the method: a label, a domain or a url can be an account's.
 */
function createScriptedLoginSeam(
  calls: LoginWindowCall[],
  script: LoginWindowScript
): LoginWindowSeam {
  const method = <M extends keyof LoginWindowSeam>(
    name: M
  ): LoginWindowSeam[M] =>
    ((...args: unknown[]) => {
      calls.push({ method: name, args })
      const handler = script[name] as
        | ((...handlerArgs: unknown[]) => unknown)
        | undefined
      if (!handler) {
        return Promise.reject(
          new Error(`unscripted login window seam method: ${name}`)
        )
      }
      try {
        return Promise.resolve(handler(...args))
      } catch (error) {
        return Promise.reject(
          error instanceof Error ? error : new Error(String(error))
        )
      }
    }) as LoginWindowSeam[M]
  return {
    open: method('open'),
    cookies: method('cookies'),
    cookiesForDomain: method('cookiesForDomain'),
    takeEvents: method('takeEvents'),
    close: method('close'),
    clearCookies: method('clearCookies'),
    clearStorage: method('clearStorage')
  }
}

/** A relative seed path is plain: no empty or dot segment, no backslash, not absolute. */
function assertSeedPath(rel: string): void {
  const plain =
    rel !== '' &&
    !rel.startsWith('/') &&
    !rel.includes('\\') &&
    rel.split('/').every((part) => part !== '' && part !== '.' && part !== '..')
  if (!plain) {
    throw new Error(
      `seed path ${JSON.stringify(rel)} is not a plain relative path`
    )
  }
}

/** A value as JSON keeps it: a non-finite number is its name, a Map and a Set are their entries. */
function jsonSafe(value: unknown): unknown {
  if (typeof value === 'number' && !Number.isFinite(value)) return String(value)
  if (value instanceof Map) return [...value.entries()].map(jsonSafe)
  if (value instanceof Set) return [...value.values()].map(jsonSafe)
  if (Array.isArray(value)) return value.map(jsonSafe)
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        jsonSafe(v)
      ])
    )
  }
  return value
}

interface NormaliserRoots {
  home: string
  configPath: string
  toolsPath: string
}

/** A macOS temp dir is a symlink (`/var` is `/private/var`), so a path can appear in either spelling. */
function spellings(path: string): string[] {
  const out = new Set([path])
  try {
    out.add(realpathSync(path))
  } catch {
    // The path does not exist (yet): only the given spelling can appear.
  }
  return [...out]
}

function pathNormaliser(roots: NormaliserRoots): (text: string) => string {
  const pairs: Array<[string, string]> = []
  const add = (path: string, placeholder: string) => {
    for (const spelling of spellings(path)) pairs.push([spelling, placeholder])
  }
  add(roots.configPath, '<CONFIG>')
  add(roots.toolsPath, '<TOOLS>')
  add(join(REPO_ROOT, 'public', 'bin'), '<BIN>')
  add(join(roots.home, 'public', 'bin'), '<BIN>')
  add(REPO_ROOT, '<REPO>')
  add(roots.home, '<HOME>')
  // Longest first, so a nested path takes its own placeholder rather than its parent's.
  pairs.sort((a, b) => b[0].length - a[0].length)
  const arch = `<BIN>/${process.arch}`
  return (text) => {
    let out = text
    for (const [path, placeholder] of pairs) {
      out = out.split(path).join(placeholder)
    }
    return out.split(arch).join('<BIN>/<ARCH>')
  }
}

function normaliseDeep<T>(value: T, normalise: (text: string) => string): T {
  if (typeof value === 'string') return normalise(value) as T
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => normaliseDeep(entry, normalise)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        normaliseDeep(v, normalise)
      ])
    ) as T
  }
  return value
}

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

/** A golden file name must be one plain segment; a case id is built from ASCII ids and `-`. */
function assertCaseId(caseId: string): void {
  if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(caseId)) {
    throw new Error(
      `golden case id ${JSON.stringify(caseId)} is not a plain name`
    )
  }
}

/**
 * Write mode: writes `<family>/<caseId>.json` from `value`. Compare mode: asserts the committed file holds
 * exactly the same text, so a hand edit of a golden (or a change in the TypeScript) fails.
 */
export function writeOrCompareGolden(
  family: string,
  caseId: string,
  value: unknown,
  options?: GogGoldenOptions
): void {
  assertCaseId(caseId)
  const file = join(goldenDir(family, options), `${caseId}.json`)
  const text = json(value)
  if (gogGoldenMode(options) === 'write') {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
    return
  }
  if (!existsSync(file)) {
    throw new Error(
      `${family}/${caseId}: golden is missing, record it with GAMELIB_WRITE_GOG_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(file, 'utf8'))
}

interface Manifest {
  count: number
  floor: number
  [extra: string]: unknown
}

function readManifest(
  family: string,
  options?: GogGoldenOptions
): Manifest | null {
  const file = join(goldenDir(family, options), 'MANIFEST.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as Manifest
}

/** The golden case ids on disk for `family`, sorted (MANIFEST and deltas excluded). */
function committedCaseIds(
  family: string,
  options?: GogGoldenOptions
): string[] {
  const dir = goldenDir(family, options)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter(
      (name) =>
        name.endsWith('.json') &&
        name !== 'MANIFEST.json' &&
        name !== 'deltas.json'
    )
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

/**
 * Write mode: records `{ count, floor, ...extra }` for the family and removes goldens no case produces any
 * more. The floor is the one already committed (never lowered by a rewrite) or, for a new family,
 * `defaultFloor`. Compare mode does nothing.
 */
export function syncManifest(
  family: string,
  caseIds: readonly string[],
  defaultFloor: number,
  extra: Record<string, unknown> = {},
  options?: GogGoldenOptions
): void {
  if (gogGoldenMode(options) !== 'write') return
  const existing = readManifest(family, options)
  const manifest: Manifest = {
    count: caseIds.length,
    floor: Math.max(existing?.floor ?? 0, defaultFloor),
    ...extra
  }
  const dir = goldenDir(family, options)
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'MANIFEST.json'), json(manifest))
  const keep = new Set(caseIds)
  for (const id of committedCaseIds(family, options)) {
    if (!keep.has(id)) rmSync(join(dir, `${id}.json`))
  }
}

/**
 * The vacuous-pass guard (82 D-05): the case list is at or above the floor the test itself carries
 * (`minFloor`, so lowering the JSON alone cannot weaken it), the committed MANIFEST agrees with it (`count`
 * equals the cases, `floor` is not below `minFloor`), and the family folder holds exactly one golden per case.
 * Compare mode only for the on-disk checks.
 */
export function assertManifest(
  family: string,
  caseIds: readonly string[],
  minFloor: number,
  options?: GogGoldenOptions
): Manifest | null {
  assertAtOrAboveFloor(`${family} oracle cases`, caseIds.length, minFloor)
  if (gogGoldenMode(options) !== 'compare') return null
  const manifest = readManifest(family, options)
  if (!manifest) throw new Error(`${family}: MANIFEST.json is missing`)
  assertAtOrAboveFloor(
    `${family} oracle manifest floor`,
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(caseIds.length)
  assertAtOrAboveFloor(`${family} oracle cases`, caseIds.length, manifest.floor)
  expect(new Set(caseIds).size).toBe(caseIds.length)
  // A case-insensitive disk (Windows, default macOS) would fold two such goldens into one file.
  expect(new Set(caseIds.map((id) => id.toLowerCase())).size).toBe(
    caseIds.length
  )
  expect(committedCaseIds(family, options)).toEqual([...caseIds].sort())
  return manifest
}

/** Test-only: an empty case list must fail the floor guard. Each oracle test calls it. */
export function expectEmptyCasesToFail(family: string, minFloor: number): void {
  expect(() =>
    assertManifest(family, [], minFloor, { mode: 'compare' })
  ).toThrow(/below the floor/)
}

/**
 * Notes a deliberate difference the Rust port will have from the TypeScript for one case (D-20) in
 * `<family>/deltas.json`, keeping the file sorted. The only golden file written by hand-driven code; the
 * reason is mandatory.
 *
 * @public consumed by the GOG flow oracles from 92-08 on (92-13 and 92-14 name the deltas)
 */
export function recordDelta(
  family: string,
  caseId: string,
  reason: string,
  options?: GogGoldenOptions
): void {
  assertCaseId(caseId)
  if (reason.trim().length === 0) {
    throw new Error(`recordDelta ${family}/${caseId}: a delta needs a reason`)
  }
  const file = join(goldenDir(family, options), 'deltas.json')
  const current: Record<string, string> = existsSync(file)
    ? (JSON.parse(readFileSync(file, 'utf8')) as Record<string, string>)
    : {}
  current[caseId] = reason
  const sorted = Object.fromEntries(
    Object.entries(current).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  )
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, json(sorted))
}

// ---------------------------------------------------------------------------------------------
// Transcripts
// ---------------------------------------------------------------------------------------------

/**
 * One recorded read of a pipe (the 92-05 `chunks.json` element).
 *
 * @public the element type of `Transcript.chunks`
 */
export interface TranscriptChunk {
  pipe: 'stdout' | 'stderr'
  delayMs: number
  text: string
}

export interface Transcript {
  caseId: string
  chunks: TranscriptChunk[]
  /** `meta.json` as committed. */
  meta: Record<string, unknown> & {
    exit: { code: number | null; signal: string | null }
    source?: string
    gogdlVersion?: string
  }
  /** Every chunk's text joined in arrival order, both pipes. */
  text: string
}

/**
 * Reads one committed transcript case (`transcripts/<caseId>/{chunks,meta}.json`) of 92-05. A missing case
 * throws naming it, so a typo cannot answer an empty run.
 *
 * @public consumed by the GOG flow oracles from 92-08 on, through `{ transcript }` replies
 */
export function loadTranscript(
  caseId: string,
  options?: GogGoldenOptions
): Transcript {
  assertCaseId(caseId)
  const dir = join(fixturesRootOf(options), 'transcripts', caseId)
  if (!existsSync(join(dir, 'chunks.json'))) {
    throw new Error(
      `transcript case ${JSON.stringify(caseId)} is not committed`
    )
  }
  const chunks = JSON.parse(
    readFileSync(join(dir, 'chunks.json'), 'utf8')
  ) as TranscriptChunk[]
  const meta = JSON.parse(
    readFileSync(join(dir, 'meta.json'), 'utf8')
  ) as Transcript['meta']
  return { caseId, chunks, meta, text: chunks.map((c) => c.text).join('') }
}

/**
 * Every transcript case id on disk, sorted.
 *
 * @public consumed by the GOG flow oracles from 92-08 on (a census of the committed captures)
 */
export function listTranscriptIds(options?: GogGoldenOptions): string[] {
  const dir = join(fixturesRootOf(options), 'transcripts')
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()
}

export type FragmentMode = 'recorded' | 'line' | 'whole' | 'split-mid-line'

export interface FragmentPiece {
  pipe: 'stdout' | 'stderr'
  text: string
}

/**
 * Re-cuts a transcript's chunks the way a pipe could have delivered them. The text of each pipe, joined, is
 * the same in every mode (and in CRLF form, with each `\n` as `\r\n`):
 *   - `recorded`: the chunks as captured;
 *   - `line`: whole lines, one piece per line (a line a recorded chunk cut is rejoined per pipe), the last
 *     partial line of a pipe at the end;
 *   - `whole`: one piece per pipe, in the order the pipes first appeared;
 *   - `split-mid-line`: `line`, with each line of two or more characters cut in half before its terminator.
 */
export function fragment(
  chunks: ReadonlyArray<{ pipe: 'stdout' | 'stderr'; text: string }>,
  mode: FragmentMode,
  options: { crlf?: boolean } = {}
): FragmentPiece[] {
  const source = chunks.map((chunk) => ({
    pipe: chunk.pipe,
    text: options.crlf ? chunk.text.replace(/\r?\n/g, '\r\n') : chunk.text
  }))
  if (mode === 'recorded') return source.filter((piece) => piece.text !== '')
  if (mode === 'whole') {
    const out: FragmentPiece[] = []
    const order = [...new Set(source.map((piece) => piece.pipe))]
    for (const pipe of order) {
      const text = source
        .filter((piece) => piece.pipe === pipe)
        .map((piece) => piece.text)
        .join('')
      if (text !== '') out.push({ pipe, text })
    }
    return out
  }
  const lines: FragmentPiece[] = []
  const held: Record<'stdout' | 'stderr', string> = { stdout: '', stderr: '' }
  for (const piece of source) {
    held[piece.pipe] += piece.text
    let newline = held[piece.pipe].indexOf('\n')
    while (newline !== -1) {
      lines.push({
        pipe: piece.pipe,
        text: held[piece.pipe].slice(0, newline + 1)
      })
      held[piece.pipe] = held[piece.pipe].slice(newline + 1)
      newline = held[piece.pipe].indexOf('\n')
    }
  }
  for (const pipe of ['stdout', 'stderr'] as const) {
    if (held[pipe] !== '') lines.push({ pipe, text: held[pipe] })
  }
  if (mode === 'line') return lines
  const out: FragmentPiece[] = []
  for (const line of lines) {
    const content = line.text.replace(/\r?\n$/, '')
    if (content.length < 2) {
      out.push(line)
      continue
    }
    const cut = Math.floor(content.length / 2)
    out.push(
      { pipe: line.pipe, text: line.text.slice(0, cut) },
      { pipe: line.pipe, text: line.text.slice(cut) }
    )
  }
  return out
}
