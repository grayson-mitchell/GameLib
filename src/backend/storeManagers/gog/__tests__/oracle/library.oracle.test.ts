/**
 * The GOG library oracle (92-09, D-13, D-18): what the deployed TypeScript does to refresh the library, lay the
 * installed overlay over it, restore manifests at boot, read install info and updates, and answer the game page's
 * reads, recorded as `golden/library/<case>.json` in the `gamelib-gog` fixtures. 92-18 (refresh, overlay, mac-arch,
 * init, with the D-09 delta) and 92-19 (the reads) replay the goldens in `cargo test -p gamelib-gog --test
 * golden_library`.
 *
 * Every case drives the real `GOGLibraryManager` (`profile.gog`) and `GOGGame` (`profile.game`) over the real
 * `runRunnerCommand`, the real `createRunnerAdapter`, the scripted transport of `gogOracle/scriptedRunner.ts` and the
 * scripted HTTP of `gogOracle/scriptedHttp.ts`. No module is mocked: the spies only record, and each one passes the
 * call through unless it says otherwise (the sleep spy, the online callbacks of `init`, the mac-arch sweep and the
 * runner log writer replace a clock, a queue and a file with a recorder). Nothing is spawned, no network is reached
 * and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies (D-05). The tracer replays the real 92-05 `library-refresh` exchanges (the galaxy page and two gamesdb
 * answers) and the real `auth-cached` transcript. The `info` cases reply with the real `info-*` transcripts, the
 * boot manifest restore with the real `import-scratch-copy`. Every other reply is built here and labelled synthetic
 * (`replyNote`; an HTTP exchange carries `synthetic: true`). Builds replies are always synthetic: 92-07's capture of
 * them may not exist yet.
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust, threw, replyNote, timeline,
 *     logs, http, sleeps, emits, runnerLog, store, memory, disk, extra }
 * 92-18 and 92-19 replay it, so change it in both places or neither. `reply`, `runnerCalls` and `delivered` are aligned.
 *   - `input`: `{ args, seed, premise? }`: what the entry was given (a multi-call case lists its `steps`) and what the
 *     profile was seeded with. `premise: 'D-09'` marks the BEFORE-case of the install-state reconcile: an installed
 *     entry whose folder is missing. Seed paths read `<HOME>`, `<CONFIG>` and `<TOOLS>`.
 *   - `result`: what the entry returned (an array, one element per call, for a table case), `null` for nothing;
 *     `threw` is the error text or `null`. A refresh result is the `ExecResult` (`stdout`, `stderr`).
 *   - `timeline`: one string per HTTP, runner, store (`set`, `delete`, `clear`, `use_in_memory`, `commit`, `discard`),
 *     sleep and `call` step, in order.
 *   - `logs`: every `backend/logger` line, `{ step, level, prefix, text }`, `step` being the timeline length when it
 *     was written. A JSON.parse failure is `<JSON_PARSE_ERROR excerpt=yes|no>`.
 *   - `http`: the exchanges in the shape Rust's `Replay` reads, `bodyFile` inlined as `body` (text) or `bodyBase64`.
 *     A galaxy URL carries `<USER_ID>` decoded.
 *   - `sleeps`: the delays (ms) the code under test waited, each fired on the next microtask.
 *   - `emits`: the messages sent to the renderer. `runnerLog`: what the gog runner log writer was given (the
 *     `Games List` text).
 *   - `store`: `{ calls, before, after }`: the writes to the library, api-info, install-info, installed and
 *     private-branches stores, and each store's content before the entry ran and after it. `apiInfoCache` entries are
 *     digests (`id`, `etag`, `external_id`, `type`): the body is in `http`.
 *   - `memory`: the in-memory `library` (by app name) and `installedGames` (by app name) after the entry.
 *   - `disk`: the files and folders under `<CONFIG>` after the entry (gogdl manifests).
 *   - `extra`: case-specific facts (online callbacks, whether the download queue was used, the library file bytes).
 *
 * The password guard. A branch password runs on the sentinel below. The guard writes it as `<TOKEN>` in the argv slot
 * after `--password`, in the `gog_install_info` key (calls, timeline, snapshots) and in the `privateBranches` value,
 * and the scripted HTTP seam already records a builds `password=` query as `REDACTED`. Anywhere else the guard throws
 * `password leaked into <field>`. If it fires on a TS log, emit or answer, STOP: that is a security finding.
 *
 * A recorded answer that looks wrong is kept as recorded (D-13). `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and
 * the manifest; the default compares.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync
} from 'fs'
import { dirname, join, relative } from 'path'
import axios, { type AxiosAdapter } from 'axios'
import i18next from 'i18next'
import * as logger from 'backend/logger'
import { axiosClient } from 'backend/utils'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  withGogOracleProfile,
  type GogOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import {
  subcommandOf,
  type RunnerScriptStep
} from 'backend/testUtils/gogOracle/scriptedRunner'
import {
  loadRecordedExchanges,
  type HttpScriptStep
} from 'backend/testUtils/gogOracle/scriptedHttp'
import type GOGLibraryManager from 'backend/storeManagers/gog/library'
import { deriveGogPaths } from 'backend/storeManagers/gog/constants'
import type { GamesDBData, GogGameInfo } from 'common/types/gog'

const FAMILY = 'library'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LIBRARY_FLOOR = 1

/** The branch password every password case runs on; the golden holds `<TOKEN>` at its four sites. */
const PASSWORD_SENTINEL = 'gamelib-oracle-branch-pw'

/** The 92-05 recorded library-refresh exchanges: the galaxy page and the gamesdb answers of two real games. */
const REAL_REFRESH_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-gog',
  'tests',
  'fixtures',
  'recorded',
  'real',
  'library-refresh'
)

/** The real games of that capture: Bloody Hell (windows) and Balrum (windows, macOS and Linux builds). */
const BLOODY_HELL = '1542190742'
const BALRUM = '1769415595'

// ---------------------------------------------------------------------------------------------
// The password guard and the parse-error normaliser
// ---------------------------------------------------------------------------------------------

/** The sentinel as the golden writes it. */
const scrubPassword = (text: string): string =>
  text.split(PASSWORD_SENTINEL).join('<TOKEN>')

/**
 * Writes the sentinel as `<TOKEN>` in the argv slot after `--password` and throws `password leaked into <field>`
 * when it is anywhere else in the recorded case. The key and value sites are scrubbed where they are recorded.
 */
function guardPassword<T extends Record<string, unknown>>(
  body: T,
  emits: unknown
): T {
  const guarded: Record<string, unknown> = { ...body }
  const calls = guarded.runnerCalls
  if (Array.isArray(calls)) {
    guarded.runnerCalls = calls.map((call: { commandParts: string[] }) => ({
      ...call,
      commandParts: call.commandParts.map((part, index, all) =>
        part === PASSWORD_SENTINEL && all[index - 1] === '--password'
          ? '<TOKEN>'
          : part
      )
    }))
  }
  for (const [field, value] of Object.entries(guarded)) {
    if (JSON.stringify(value)?.includes(PASSWORD_SENTINEL)) {
      throw new Error(`password leaked into ${field}`)
    }
  }
  if (JSON.stringify(emits)?.includes(PASSWORD_SENTINEL)) {
    throw new Error('password leaked into emits')
  }
  return guarded as T
}

/**
 * A JSON.parse failure is logged as `String(error)`, and V8 quotes the start of the text it could not parse. This keeps the
 * Node-version wording and that excerpt out of the golden: `yes` when the tail quotes at least 4 characters.
 */
function normaliseParseError(text: string): string {
  return text.replace(/SyntaxError: [\s\S]*$/, (tail) => {
    const quoted = /"([^"]*)"/.exec(tail)?.[1] ?? ''
    return `<JSON_PARSE_ERROR excerpt=${quoted.length >= 4 ? 'yes' : 'no'}>`
  })
}

// ---------------------------------------------------------------------------------------------
// The recorders (jest.spyOn only)
// ---------------------------------------------------------------------------------------------

type LogLevel = 'debug' | 'info' | 'warning' | 'error'

interface LogLine {
  step: number
  level: LogLevel
  prefix: string | null
  text: string
}

const LOGGER_FN = {
  debug: 'logDebug',
  info: 'logInfo',
  warning: 'logWarning',
  error: 'logError'
} as const

/** Replaces the `backend/logger` functions with recorders; returns the restore. The prefix is `prefix` of an options object too. */
function spyLogs(sink: LogLine[], stepOf: () => number): () => void {
  const spies = (Object.keys(LOGGER_FN) as LogLevel[]).map((level) => {
    const spy = jest.spyOn(logger, LOGGER_FN[level]) as jest.SpyInstance
    spy.mockImplementation(((message: unknown, second?: unknown) => {
      const prefix =
        typeof second === 'string'
          ? second
          : typeof second === 'object' &&
              second !== null &&
              typeof (second as { prefix?: unknown }).prefix === 'string'
            ? (second as { prefix: string }).prefix
            : null
      sink.push({
        step: stepOf(),
        level,
        prefix,
        text: Array.isArray(message) ? message.join(' ') : String(message)
      })
    }) as never)
    return spy
  })
  return () => {
    for (const spy of spies) spy.mockRestore()
  }
}

type StoreOp =
  | 'set'
  | 'delete'
  | 'clear'
  | 'use_in_memory'
  | 'commit'
  | 'discard'

interface StoreCall {
  store: string
  op: StoreOp
  key?: string
  value?: unknown
}

/** The `gog_install_info` key carries the branch password: it is written `<TOKEN>` wherever it is recorded. */
const scrubKey = (store: string, key: string): string =>
  store === 'installInfoStore' ? scrubPassword(key) : key

/** What a cached gamesdb entry is recorded as: the body is in `http`, the cache holds that body and its `etag`. */
function digestGamesDb(value: unknown): unknown {
  const data = (value ?? {}) as Partial<GamesDBData> & { etag?: string }
  return {
    id: data.id ?? null,
    etag: data.etag ?? null,
    external_id: data.external_id ?? null,
    type: data.type ?? null
  }
}

/** A recorded store value: gamesdb bodies are digests, the branch password is `<TOKEN>`. */
function recordedValue(store: string, value: unknown): unknown {
  if (store === 'apiInfoCache') return digestGamesDb(value)
  if (store === 'privateBranchesStore' && value === PASSWORD_SENTINEL) {
    return '<TOKEN>'
  }
  return structuredClone(value)
}

/** A hook a case registers: runs after the `nth` call (1-based, or every call) of one store operation. */
interface StoreHook {
  store: string
  op: StoreOp
  nth: number | 'every'
  seen: number
  run: () => void
}

/** What a case's entry runs on. */
interface RunCtx {
  profile: GogOracleProfile
  gog: GOGLibraryManager
  /** Adds one timeline step. */
  step(event: string): void
  /** Runs `run` after the `nth` call of `store.op` (the call has completed). */
  after(
    store: string,
    op: StoreOp,
    nth: number | 'every',
    run: () => void
  ): void
  /** The delays the code waited (ms). */
  sleeps: number[]
  /** What the gog runner log writer was given. */
  runnerLog: string[]
  /** Case-specific facts, written as the golden's `extra`. */
  extra: Record<string, unknown>
}

interface Recording {
  ctx: RunCtx
  timeline: string[]
  logs: LogLine[]
  storeCalls: StoreCall[]
  restore(): void
}

const realSetImmediate = setImmediate

/** The member `name` of `target`, bound to it; throws when it is not a function. */
function bound(target: object, name: string): (...args: unknown[]) => unknown {
  const member = (target as Record<string, unknown>)[name]
  if (typeof member !== 'function') {
    throw new Error(`${name} is not a function on the recorded object`)
  }
  return (member as (...args: unknown[]) => unknown).bind(target)
}

/** Replaces `target[name]` with a spy that runs `before` with the arguments, then the original, then `afterCall`. */
function wrap(
  target: object,
  name: string,
  restores: Array<() => void>,
  before: (args: unknown[]) => void,
  afterCall?: () => void
): void {
  const original = bound(target, name)
  const spy = jest.spyOn(
    target as Record<string, (...args: unknown[]) => unknown>,
    name
  ) as unknown as jest.SpyInstance
  spy.mockImplementation(((...args: unknown[]) => {
    before(args)
    const out = original(...args)
    afterCall?.()
    return out
  }) as never)
  restores.push(() => spy.mockRestore())
}

/** Pins the language `getProductApi` and `getInstallInfo` read; returns the restore. */
function pinLocale(language: string, languages: string[]): () => void {
  const restores: Array<() => void> = []
  for (const [name, value] of [
    ['language', language],
    ['languages', languages]
  ] as const) {
    const previous = Object.getOwnPropertyDescriptor(i18next, name)
    Object.defineProperty(i18next, name, {
      value,
      configurable: true,
      writable: true,
      enumerable: true
    })
    restores.push(() => {
      if (previous) Object.defineProperty(i18next, name, previous)
      else delete (i18next as unknown as Record<string, unknown>)[name]
    })
  }
  return () => {
    for (const restore of restores.reverse()) restore()
  }
}

/** Replaces `setTimeout` for the case: the delay is recorded and the callback fires on the next microtask. */
function recordSleeps(
  sleeps: number[],
  step: (event: string) => void
): () => void {
  const spy = jest.spyOn(global, 'setTimeout') as unknown as jest.SpyInstance
  spy.mockImplementation(((
    callback: (...args: unknown[]) => void,
    ms?: number,
    ...args: unknown[]
  ) => {
    sleeps.push(ms ?? 0)
    step(`sleep ${ms ?? 0}`)
    queueMicrotask(() => callback(...args))
    return 0 as unknown as NodeJS.Timeout
  }) as never)
  return () => spy.mockRestore()
}

/** Stands in for the gog runner log writer: the `Games List` text is recorded and nothing is written. */
function spyRunnerLog(sink: string[]): () => void {
  const spy = jest.spyOn(
    logger,
    'getRunnerLogWriter'
  ) as unknown as jest.SpyInstance
  spy.mockImplementation(((runner: string) => ({
    logInfo: (text: string) => {
      sink.push(`${runner}: ${text}`)
      return Promise.resolve()
    }
  })) as never)
  return () => spy.mockRestore()
}

/** The stores a case's writes are recorded on, by the name the golden gives them. */
function storeTargets(
  profile: GogOracleProfile
): Array<[string, object, StoreOp[]]> {
  const { gog } = profile.deps.stores
  return [
    ['libraryStore', gog.libraryStore, ['set', 'delete', 'clear']],
    [
      'apiInfoCache',
      gog.apiInfoCache,
      ['set', 'delete', 'clear', 'use_in_memory', 'commit', 'discard']
    ],
    ['installInfoStore', gog.installInfoStore, ['set', 'delete', 'clear']],
    [
      'installedGamesStore',
      gog.installedGamesStore,
      ['set', 'delete', 'clear']
    ],
    [
      'privateBranchesStore',
      gog.privateBranchesStore,
      ['set', 'delete', 'clear']
    ]
  ]
}

/** Wraps every seam a case drives, and records them. */
function record(profile: GogOracleProfile): Recording {
  const timeline: string[] = []
  const logs: LogLine[] = []
  const storeCalls: StoreCall[] = []
  const hooks: StoreHook[] = []
  const sleeps: number[] = []
  const runnerLog: string[] = []
  const restores: Array<() => void> = []
  const step = (event: string): void => {
    timeline.push(event)
  }

  restores.push(spyLogs(logs, () => timeline.length))
  restores.push(recordSleeps(sleeps, step))
  restores.push(spyRunnerLog(runnerLog))

  for (const [store, target, ops] of storeTargets(profile)) {
    for (const op of ops) {
      const hooked = (): void => {
        for (const hook of hooks) {
          if (hook.store !== store || hook.op !== op) continue
          hook.seen += 1
          if (hook.nth === 'every' || hook.nth === hook.seen) hook.run()
        }
      }
      wrap(
        target,
        op,
        restores,
        (args) => {
          const key =
            op === 'set' || op === 'delete'
              ? typeof args[0] === 'string'
                ? scrubKey(store, args[0])
                : undefined
              : undefined
          storeCalls.push({
            store,
            op,
            ...(key === undefined ? {} : { key }),
            ...(op === 'set'
              ? {
                  value: profile.normaliseValue(recordedValue(store, args[1]))
                }
              : {})
          })
          step(`store.${store}.${op}${key === undefined ? '' : ` ${key}`}`)
        },
        hooked
      )
    }
  }

  // The runner call.
  wrap(profile.deps.commandRunner, 'callRunner', restores, (args) => {
    step(`runner ${subcommandOf(args[0] as string[])}`)
  })

  // HTTP: one step per request, the account id in the path as a placeholder. The scripted dispatcher answers it.
  const inner = axios.defaults.adapter as AxiosAdapter
  const timed: AxiosAdapter = (config) => {
    const url = new URL(axios.getUri(config))
    step(
      `http ${(config.method ?? 'get').toUpperCase()} ${url.host}${decodeURIComponent(url.pathname)}`
    )
    return inner(config)
  }
  for (const defaults of [axios.defaults, axiosClient.defaults]) {
    const spy = jest.spyOn(
      defaults as unknown as Record<string, AxiosAdapter>,
      'adapter'
    ) as unknown as jest.SpyInstance
    spy.mockImplementation(timed as never)
    restores.push(() => spy.mockRestore())
  }

  return {
    ctx: {
      profile,
      gog: profile.gog,
      step,
      after: (store, op, nth, run) => {
        hooks.push({ store, op, nth, seen: 0, run })
      },
      sleeps,
      runnerLog,
      extra: {}
    },
    timeline,
    logs,
    storeCalls,
    restore() {
      for (const restore of restores.reverse()) restore()
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** What a case's profile is seeded with, as the golden's `input.seed` records it. */
interface Seed {
  /** Signed in (default true): `configStore.isLoggedIn`. */
  signedIn?: boolean
  /** `gog_library.json` `games`. */
  library?: unknown[]
  /** The in-memory library, as a refresh would leave it. */
  memoryLibrary?: unknown[]
  /** `installed.json` `installed`; paths read `<HOME>`. */
  installed?: unknown[]
  /** `gog_api_info.json`, by `gog_<id>`. */
  apiInfo?: Record<string, unknown>
  /** `gog_install_info.json`, by key (`<TOKEN>` stands for the branch password). */
  installInfo?: Record<string, unknown>
  /** `privateBranches.json`, by app name (`<TOKEN>` stands for the branch password). */
  privateBranches?: Record<string, string>
  /** Files, by `<HOME>/`, `<CONFIG>/` or `<TOOLS>/` path: an object is written as JSON, a string as is. */
  files?: Record<string, unknown>
  /** Folders to create, by the same paths. */
  dirs?: string[]
  /** The language `getProductApi` and `getInstallInfo` read (default `en`). */
  languages?: string[]
}

const PLACEHOLDER_ROOTS = ['<HOME>', '<CONFIG>', '<TOOLS>'] as const

/** `path` with its leading placeholder replaced by the profile's own directory. */
function expandPath(profile: GogOracleProfile, path: string): string {
  const roots: Record<(typeof PLACEHOLDER_ROOTS)[number], string> = {
    '<HOME>': profile.home,
    '<CONFIG>': dirname(deriveGogPaths(profile.paths).gogdlConfigPath),
    '<TOOLS>': profile.toolsPath
  }
  for (const root of PLACEHOLDER_ROOTS) {
    if (path === root || path.startsWith(`${root}/`)) {
      return join(roots[root], path.slice(root.length))
    }
  }
  throw new Error(`seed path ${path} does not start with a placeholder root`)
}

/** `value` with every `<HOME>`, `<CONFIG>` and `<TOOLS>` in its strings replaced. */
function expandValue<T>(profile: GogOracleProfile, value: T): T {
  if (typeof value === 'string') {
    return PLACEHOLDER_ROOTS.reduce(
      (text, root) => text.split(root).join(expandPath(profile, root)),
      value as string
    ) as T
  }
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => expandValue(profile, entry)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        expandValue(profile, v)
      ])
    ) as T
  }
  return value
}

/** The branch password a seed names as `<TOKEN>` is the sentinel while the case runs. */
const seedPassword = (value: string): string =>
  value === '<TOKEN>' ? PASSWORD_SENTINEL : value

function seedProfile(profile: GogOracleProfile, seed: Seed): void {
  const stores = profile.deps.stores.gog
  if (seed.signedIn !== false) stores.configStore.set('isLoggedIn', true)
  for (const dir of seed.dirs ?? []) {
    mkdirSync(expandPath(profile, dir), { recursive: true })
  }
  for (const [path, content] of Object.entries(seed.files ?? {})) {
    const target = expandPath(profile, path)
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(
      target,
      typeof content === 'string'
        ? content
        : JSON.stringify(expandValue(profile, content))
    )
  }
  if (seed.library) {
    stores.libraryStore.set(
      'games',
      expandValue(profile, seed.library) as GogGameInfo[]
    )
  }
  if (seed.installed) {
    stores.installedGamesStore.set(
      'installed',
      expandValue(profile, seed.installed) as never
    )
  }
  for (const [key, value] of Object.entries(seed.apiInfo ?? {})) {
    stores.apiInfoCache.set(key, value as GamesDBData)
  }
  for (const [key, value] of Object.entries(seed.installInfo ?? {})) {
    stores.installInfoStore.set(seedPassword(key), value as never)
  }
  for (const [appName, password] of Object.entries(
    seed.privateBranches ?? {}
  )) {
    stores.privateBranchesStore.set(appName, seedPassword(password))
  }
  if (seed.memoryLibrary) {
    profile.seedLibrary(
      expandValue(profile, seed.memoryLibrary) as GogGameInfo[]
    )
  }
}

// ---------------------------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------------------------

/** The stores' content as the golden records it: every file-backed store the library code writes. */
function snapshotStores(profile: GogOracleProfile): Record<string, unknown> {
  const stores = profile.deps.stores.gog
  const privateBranches = Object.fromEntries(
    Object.entries(
      JSON.parse(
        JSON.stringify(stores.privateBranchesStore.raw_store)
      ) as Record<string, unknown>
    )
      .filter(([key]) => key !== '__internal__')
      .map(([key, value]) => [
        key,
        recordedValue('privateBranchesStore', value)
      ])
  )
  return profile.normaliseValue(
    JSON.parse(
      JSON.stringify({
        games: stores.libraryStore.get('games') ?? null,
        apiInfoCache: Object.fromEntries(
          stores.apiInfoCache
            .entries()
            .map(([key, value]) => [key, digestGamesDb(value)])
        ),
        installInfo: Object.fromEntries(
          stores.installInfoStore
            .entries()
            .map(([key, value]) => [scrubKey('installInfoStore', key), value])
        ),
        installed:
          stores.installedGamesStore.get_nodefault('installed') ?? null,
        privateBranches
      })
    ) as Record<string, unknown>
  )
}

const byName =
  (field: string) =>
  (a: Record<string, unknown>, b: Record<string, unknown>): number => {
    const left = String(a[field] ?? '')
    const right = String(b[field] ?? '')
    return left < right ? -1 : left > right ? 1 : 0
  }

/** The in-memory library and installed overlay, sorted by app name. */
function snapshotMemory(profile: GogOracleProfile): Record<string, unknown> {
  const { library, installedGames } = profile.deps.gogRuntime.libraryState
  return profile.normaliseValue(
    JSON.parse(
      JSON.stringify({
        library: [...library.values()].sort(byName('app_name') as never),
        installedGames: [...installedGames.values()].sort(
          byName('appName') as never
        )
      })
    ) as Record<string, unknown>
  )
}

interface DiskEntry {
  path: string
  /** Absent for a folder. */
  text?: string
}

/** The files and folders under `<CONFIG>`, sorted by path. */
function snapshotDisk(profile: GogOracleProfile): DiskEntry[] {
  const root = dirname(deriveGogPaths(profile.paths).gogdlConfigPath)
  const out: DiskEntry[] = []
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      const path = `<CONFIG>/${relative(root, full).split('\\').join('/')}`
      if (entry.isDirectory()) {
        out.push({ path })
        walk(full)
      } else {
        out.push({
          path,
          text: profile.normalise(readFileSync(full, 'utf8'))
        })
      }
    }
  }
  walk(root)
  return out.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
}

// ---------------------------------------------------------------------------------------------
// Replies and cases
// ---------------------------------------------------------------------------------------------

const REAL_REFRESH_NOTE =
  'the real 92-05 library-refresh exchanges (the galaxy page and the gamesdb answers of Bloody Hell and Balrum) and the real 92-05 auth-cached transcript'

const AUTH_CACHED: RunnerScriptStep = {
  subcommand: 'auth',
  reply: { transcript: 'auth-cached' }
}

/** The app names of the real capture, in the order the galaxy page lists them. */
const REAL_GAMES = [BLOODY_HELL, BALRUM] as const

/** A library entry as `gogToUnifiedInfo` writes it, with the install data a persisted entry never carries left out. */
function libraryEntry(
  appName: string,
  title: string,
  overrides: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    runner: 'gog',
    developer: 'Oracle Studio',
    app_name: appName,
    art_cover: `https://images.gog.invalid/${appName}_logo.jpg`,
    art_square: `https://images.gog.invalid/${appName}_square.jpg`,
    art_background: `https://images.gog.invalid/${appName}_bg.webp`,
    cloud_save_enabled: false,
    art_icon: `https://images.gog.invalid/${appName}_icon.jpg`,
    extra: {
      about: { description: `${title} summary`, shortDescription: '' },
      reqs: [],
      genres: ['Indie']
    },
    folder_name: '',
    install: { is_dlc: false },
    is_installed: false,
    save_folder: '',
    title,
    canRunOffline: true,
    is_mac_native: false,
    is_linux_native: false,
    ...overrides
  }
}

/** An installed.json entry; the install folder sits under `<HOME>/Games/GameLib`. */
function installedEntry(
  appName: string,
  folder: string,
  platform: 'windows' | 'osx' | 'linux',
  overrides: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    appName,
    install_path: `<HOME>/Games/GameLib/${folder}`,
    executable: `<HOME>/Games/GameLib/${folder}`,
    install_size: '1.00 GB',
    is_dlc: false,
    version: '1.0',
    platform,
    buildId: '1',
    language: 'en-US',
    installedDLCs: [],
    installedWithDLCs: false,
    ...overrides
  }
}

interface LibraryCase {
  /** `<entry>--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  /** What the entry is given. */
  args: Record<string, unknown>
  seed: Seed
  online?: boolean
  /** `D-09`: the install-state reconcile's BEFORE-case. */
  premise?: 'D-09'
  /** Which reply it is, in words: real transcript or synthetic. */
  replyNote: string
  runner?: readonly RunnerScriptStep[]
  http?: readonly HttpScriptStep[]
  run: (ctx: RunCtx) => Promise<unknown>
}

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

/** The tracer: `refresh()` over the real recorded exchanges, with one game installed. */
const refreshSinglePass = (
  platform: OraclePlatform,
  installed: Record<string, unknown>
): LibraryCase => ({
  id: `refresh--${platform}--single-pass`,
  platform,
  entry: 'GOGLibraryManager.refresh',
  args: {},
  seed: { installed: [installed] },
  replyNote: REAL_REFRESH_NOTE,
  runner: [AUTH_CACHED],
  http: loadRecordedExchanges(REAL_REFRESH_DIR),
  run: (ctx) => ctx.gog.refresh()
})

const REFRESH_CASES: LibraryCase[] = [
  refreshSinglePass(
    'darwin',
    installedEntry(BALRUM, 'Balrum.app', 'osx', { version: '1.7' })
  )
]

const CASES: LibraryCase[] = [...REFRESH_CASES]

// ---------------------------------------------------------------------------------------------
// The recorder
// ---------------------------------------------------------------------------------------------

/** Settles the work a fire-and-forget call started. */
const settle = (): Promise<void> =>
  new Promise((resolve) => realSetImmediate(resolve))

async function recordCase(c: LibraryCase): Promise<void> {
  await withGogOracleProfile(
    async (profile) => {
      const restoreLocale = pinLocale(
        c.seed.languages?.[0] ?? 'en',
        c.seed.languages ?? ['en']
      )
      try {
        seedProfile(profile, c.seed)
        profile.scriptRunner(c.runner ?? [])
        profile.scriptHttp(c.http ?? [])
        const before = snapshotStores(profile)

        const recording = record(profile)
        let result: unknown = null
        let threw: string | null = null
        try {
          result = (await c.run(recording.ctx)) ?? null
          await settle()
        } catch (error) {
          threw = String(error)
        } finally {
          recording.restore()
        }
        profile.rust.expectAllConsumed()
        profile.http.expectAllConsumed()

        const recorded = profile.takeRecorded()
        const body = {
          family: FAMILY,
          case: c.id,
          platform: c.platform,
          entry: c.entry,
          input: {
            args: c.args,
            seed: c.seed,
            ...(c.premise ? { premise: c.premise } : {})
          },
          reply: recorded.replies,
          runnerCalls: recorded.runnerCalls,
          delivered: recorded.delivered,
          result: profile.normaliseValue(
            JSON.parse(JSON.stringify(result)) as unknown
          ),
          rust: recorded.rust,
          threw: threw === null ? null : profile.normalise(threw),
          replyNote: c.replyNote,
          timeline: recording.timeline.map((line) => profile.normalise(line)),
          logs: recording.logs.map((line) => ({
            ...line,
            text: normaliseParseError(profile.normalise(line.text))
          })),
          http: recorded.http.map((exchange) => {
            const { bodyFile, ...response } = exchange.response
            const bytes =
              bodyFile === undefined
                ? undefined
                : profile.http.bodies.get(bodyFile)
            const text = bytes?.toString('utf8')
            const isText =
              bytes !== undefined &&
              text !== undefined &&
              Buffer.from(text, 'utf8').equals(bytes)
            return {
              ...exchange,
              request: {
                ...exchange.request,
                url: exchange.request.url.replace(/%3C([A-Z_]+)%3E/g, '<$1>')
              },
              response: {
                ...response,
                ...(bytes === undefined
                  ? {}
                  : isText
                    ? { body: text }
                    : { bodyBase64: bytes.toString('base64') })
              }
            }
          }),
          sleeps: recording.ctx.sleeps,
          emits: recorded.emits,
          runnerLog: recording.ctx.runnerLog.map((line) =>
            profile.normalise(line)
          ),
          store: {
            calls: recording.storeCalls,
            before,
            after: snapshotStores(profile)
          },
          memory: snapshotMemory(profile),
          disk: snapshotDisk(profile),
          extra: profile.normaliseValue(
            JSON.parse(JSON.stringify(recording.ctx.extra)) as unknown
          )
        }
        writeOrCompareGolden(
          FAMILY,
          c.id,
          guardPassword(
            { ...body, input: profile.normaliseValue(body.input) },
            profile.emits
          )
        )
      } finally {
        restoreLocale()
      }
    },
    {
      platform: c.platform,
      online: c.online ?? true
    }
  )
}

describe('golden/library: what the TS does to refresh, overlay and read the GOG library', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, LIBRARY_FLOOR)
    assertManifest(FAMILY, ids, LIBRARY_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, LIBRARY_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('the password guard writes the argv slot as <TOKEN> and throws anywhere else', () => {
    const call = (commandParts: string[]) => ({
      commandParts,
      runner: { name: 'gog' }
    })
    const ok = guardPassword(
      {
        runnerCalls: [call(['info', '1', '--password', PASSWORD_SENTINEL])],
        logs: []
      },
      []
    )
    expect(ok.runnerCalls).toEqual([
      call(['info', '1', '--password', '<TOKEN>'])
    ])
    expect(() =>
      guardPassword(
        { runnerCalls: [call(['info', PASSWORD_SENTINEL])], logs: [] },
        []
      )
    ).toThrow('password leaked into runnerCalls')
    expect(() =>
      guardPassword({ runnerCalls: [], logs: [`pw ${PASSWORD_SENTINEL}`] }, [])
    ).toThrow('password leaked into logs')
    expect(() =>
      guardPassword({ runnerCalls: [] }, [PASSWORD_SENTINEL])
    ).toThrow('password leaked into emits')
    expect(
      scrubKey('installInfoStore', `1_osx_null_undefined_${PASSWORD_SENTINEL}`)
    ).toBe('1_osx_null_undefined_<TOKEN>')
    expect(scrubKey('libraryStore', PASSWORD_SENTINEL)).toBe(PASSWORD_SENTINEL)
  })

  it('a JSON.parse failure keeps neither the Node wording nor the excerpt', () => {
    const parse = (text: string): string => {
      try {
        JSON.parse(text)
        return ''
      } catch (error) {
        return `parse failed, error ${String(error)}`
      }
    }
    expect(normaliseParseError(parse('access_token=<TOKEN>'))).toBe(
      'parse failed, error <JSON_PARSE_ERROR excerpt=yes>'
    )
    expect(normaliseParseError(parse(''))).toBe(
      'parse failed, error <JSON_PARSE_ERROR excerpt=no>'
    )
    expect(normaliseParseError('nothing to rewrite')).toBe('nothing to rewrite')
  })
})
