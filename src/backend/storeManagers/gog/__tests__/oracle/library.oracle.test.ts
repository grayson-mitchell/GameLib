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
import { deflateSync } from 'zlib'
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
import { applyGogMacArch } from 'backend/storeManagers/gog/library'
import type GOGLibraryManager from 'backend/storeManagers/gog/library'
import { GOGUser } from 'backend/storeManagers/gog/user'
import * as macArchRecovery from 'backend/macArch/recovery'
import type { TestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import { deriveGogPaths } from 'backend/storeManagers/gog/constants'
import type { GamesDBData, GogGameInfo } from 'common/types/gog'

const FAMILY = 'library'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LIBRARY_FLOOR = 46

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
  /** Scripts anything else the case needs (a rust channel, the login window), after the seed. */
  prepare?: (profile: GogOracleProfile) => void
  run: (ctx: RunCtx) => Promise<unknown>
}

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

// ---------------------------------------------------------------------------------------------
// Scripted answers
// ---------------------------------------------------------------------------------------------

/** The two games the synthetic cases run on. */
const GAME_A = '1000000001'
const GAME_B = '1000000002'
const TITLES: Record<string, string> = {
  [GAME_A]: 'Oracle Alpha',
  [GAME_B]: 'Oracle Beta'
}

const GALAXY_URL = 'https://galaxy-library.gog.com/users/<USER_ID>/releases'
const gamesdbUrl = (id: string): string =>
  `https://gamesdb.gog.com/platforms/gog/external_releases/${id}`

const SYNTHETIC_NOTE = 'synthetic answers (D-05)'

/** A synthetic JSON answer, labelled as such. */
const jsonStep = (
  method: string,
  url: string,
  body: unknown,
  extra: Partial<HttpScriptStep> = {}
): HttpScriptStep => ({
  method,
  url,
  status: 200,
  headers: { 'content-type': 'application/json' },
  body: typeof body === 'string' ? body : JSON.stringify(body),
  synthetic: true,
  ...extra
})

const galaxyItem = (id: string, platform = 'gog') => ({
  platform_id: platform,
  external_id: id,
  origin: 'client',
  certificate: '<TOKEN>',
  owned: true,
  hidden: false
})

/** A galaxy page; `next` is its `next_page_token`. */
const galaxyStep = (
  items: ReadonlyArray<ReturnType<typeof galaxyItem>>,
  next?: string
): HttpScriptStep =>
  jsonStep('GET', GALAXY_URL, {
    total_count: items.length,
    limit: 500,
    items,
    ...(next === undefined ? {} : { next_page_token: next })
  })

/** The part of a gamesdb answer `gogToUnifiedInfo` reads. */
function gamesdbData(
  id: string,
  title: string,
  systems: readonly string[] = ['windows']
): Record<string, unknown> {
  const image = (name: string) => ({
    url_format: `https://images.gog.invalid/${id}_${name}{formatter}.{ext}`
  })
  return {
    id: `release-${id}`,
    game_id: `game-${id}`,
    platform_id: 'gog',
    external_id: id,
    type: 'game',
    supported_operating_systems: systems.map((slug) => ({ slug, name: slug })),
    title: { '*': title },
    summary: { '*': `${title} summary` },
    game: {
      id: `game-${id}`,
      type: 'game',
      visible_in_library: true,
      developers: [{ name: 'Oracle Studio' }],
      genres: [{ name: { '*': 'Indie' } }],
      title: { '*': title },
      logo: image('logo'),
      background: image('bg'),
      vertical_cover: image('cover'),
      square_icon: image('square')
    }
  }
}

const gamesdbStep = (
  id: string,
  options: { etag?: string; systems?: readonly string[] } = {}
): HttpScriptStep =>
  jsonStep(
    'GET',
    gamesdbUrl(id),
    gamesdbData(id, TITLES[id] ?? `Oracle ${id}`, options.systems),
    {
      headers: {
        'content-type': 'application/json',
        ...(options.etag === undefined ? {} : { etag: options.etag })
      }
    }
  )

/** A gamesdb answer that is an error status. */
const gamesdbFailure = (id: string, status: number): HttpScriptStep =>
  jsonStep('GET', gamesdbUrl(id), { error: 'oracle' }, { status })

/** A library entry as the stored list holds it. */
const libraryOf = (id: string, overrides: Record<string, unknown> = {}) =>
  libraryEntry(id, TITLES[id] ?? `Oracle ${id}`, overrides)

/** A seeded gamesdb answer, as the api-info cache holds it. */
const cachedGamesdb = (id: string, etag = 'W/"cached"') => ({
  ...gamesdbData(id, TITLES[id] ?? `Oracle ${id}`),
  etag
})

const AUTH_STEP: RunnerScriptStep = AUTH_CACHED

/** Both library caches emptied, as the version change, Clear Cache and a sign-out do. */
const clearBoth = (ctx: RunCtx): void => {
  const { apiInfoCache, libraryStore } = ctx.profile.deps.stores.gog
  apiInfoCache.clear()
  libraryStore.clear()
}

// ---------------------------------------------------------------------------------------------
// Refresh
// ---------------------------------------------------------------------------------------------

const refreshRun = (ctx: RunCtx): Promise<unknown> => ctx.gog.refresh()

/** A refresh case: `refresh--<platform>--<variant>` over the scripted answers. */
const refreshCase = (
  platform: OraclePlatform,
  variant: string,
  options: {
    seed?: Seed
    online?: boolean
    note?: string
    runner?: readonly RunnerScriptStep[]
    http?: readonly HttpScriptStep[]
    prepare?: LibraryCase['prepare']
    entry?: string
    args?: Record<string, unknown>
    premise?: 'D-09'
    run?: LibraryCase['run']
  } = {}
): LibraryCase => ({
  id: `refresh--${platform}--${variant}`,
  platform,
  entry: options.entry ?? 'GOGLibraryManager.refresh',
  args: options.args ?? {},
  seed: options.seed ?? {},
  online: options.online,
  premise: options.premise,
  replyNote: options.note ?? SYNTHETIC_NOTE,
  runner: options.runner,
  http: options.http,
  prepare: options.prepare,
  run: options.run ?? refreshRun
})

/** The tracer: `refresh()` over the real recorded exchanges, with one game installed. */
const refreshSinglePass = (
  platform: OraclePlatform,
  installed: Record<string, unknown>
): LibraryCase =>
  refreshCase(platform, 'single-pass', {
    seed: { installed: [installed] },
    note: REAL_REFRESH_NOTE,
    runner: [AUTH_CACHED],
    http: loadRecordedExchanges(REAL_REFRESH_DIR)
  })

/** Both games listed and fetched in order. */
const bothGames = [
  AUTH_STEP,
  galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)])
] as const

const SEED_AB: Seed = { library: [libraryOf(GAME_A), libraryOf(GAME_B)] }

const FOLDER_A = 'Oracle Alpha'
const INSTALLED_A = installedEntry(GAME_A, FOLDER_A, 'windows')
const INFO_A = `<HOME>/Games/GameLib/${FOLDER_A}/goggame-${GAME_A}.info`

/** A seeded `goggame-<id>.info` with a clientId, so the cloud-save lookup has something to ask for. */
const infoFileA = {
  clientId: '1000000099',
  gameId: GAME_A,
  name: FOLDER_A,
  buildId: '1',
  playTasks: []
}

const REMOTE_CONFIG_URL =
  'https://remote-config.gog.com/components/galaxy_client/clients/1000000099'

const remoteConfig = (enabled: boolean, os = 'Windows'): HttpScriptStep =>
  jsonStep('GET', REMOTE_CONFIG_URL, {
    content: {
      [os]: {
        cloudStorage: {
          enabled,
          locations: enabled
            ? [{ name: 'Saves', location: '<?INSTALL>/saves' }]
            : []
        }
      }
    }
  })

/** `refresh()` while a store call runs `fn` after the `nth` write of the api-info cache. */
const clearingCase = (
  variant: string,
  options: {
    nth: number | 'every'
    http: readonly HttpScriptStep[]
    entry?: string
    run?: (ctx: RunCtx) => Promise<unknown>
    prepare?: LibraryCase['prepare']
    note?: string
  }
): LibraryCase =>
  refreshCase('darwin', variant, {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [...options.http],
    entry:
      options.entry ?? 'GOGLibraryManager.refresh, caches cleared mid-pass',
    args: { clearAfter: `apiInfoCache.set #${options.nth}` },
    note:
      options.note ??
      'synthetic answers (D-05); the real auth-cached transcript. The api-info and library caches are cleared by the test from inside the pass (D-11)',
    prepare: options.prepare,
    run: async (ctx) => {
      ctx.after('apiInfoCache', 'set', options.nth, () => {
        ctx.step('clear both library caches')
        clearBoth(ctx)
        if (options.nth !== 'every') ctx.extra.cleared = true
      })
      return (options.run ?? refreshRun)(ctx)
    }
  })

const joinedRefresh = (): LibraryCase => {
  let joined: Promise<unknown> | undefined
  return clearingCase('joined-refresh', {
    nth: 1,
    entry:
      'GOGLibraryManager.refresh, then refresh() again right after the clear',
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ],
    run: async (ctx) => {
      ctx.after('apiInfoCache', 'set', 1, () => {
        joined = ctx.gog.refresh()
      })
      const outer = ctx.gog.refresh()
      const first = await outer
      const second = await joined
      return { sameValue: joined === outer, first, second }
    }
  })
}

const concurrentCallers = (): LibraryCase =>
  refreshCase('darwin', 'concurrent-callers', {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ],
    entry: 'GOGLibraryManager.refresh x3, started together',
    args: { callers: 3 },
    run: async (ctx) => {
      const calls = [ctx.gog.refresh(), ctx.gog.refresh(), ctx.gog.refresh()]
      const results = await Promise.all(calls)
      return {
        sameValue: calls[0] === calls[1] && calls[1] === calls[2],
        results
      }
    }
  })

const signOutMidPass = (): LibraryCase =>
  refreshCase('darwin', 'sign-out-mid-pass', {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A)
    ],
    entry: 'GOGLibraryManager.refresh, GOGUser.logout from inside the pass',
    args: { signOutAfter: 'apiInfoCache.set #1' },
    note: 'synthetic answers (D-05); the real auth-cached transcript. The test signs the user out from inside the pass (D-11)',
    prepare: (profile) => {
      profile.scriptRust({ info_wiki_cache_clear: () => null })
      profile.scriptLoginWindow({
        cookiesForDomain: () => ({ total: 0, matched: [] }),
        clearCookies: () => 0
      })
    },
    run: async (ctx) => {
      ctx.after('apiInfoCache', 'set', 1, () => {
        ctx.step('GOGUser.logout')
        void GOGUser.logout(ctx.profile.deps)
      })
      return ctx.gog.refresh()
    }
  })

const REFRESH_CASES: LibraryCase[] = [
  refreshSinglePass(
    'darwin',
    installedEntry(BALRUM, 'Balrum.app', 'osx', { version: '1.7' })
  ),
  refreshSinglePass(
    'linux',
    installedEntry(BALRUM, 'Balrum', 'linux', { version: '1.7' })
  ),
  refreshSinglePass(
    'win32',
    installedEntry(BLOODY_HELL, 'Bloody Hell', 'windows', { version: '1.7' })
  ),
  refreshCase('darwin', 'offline', {
    seed: {
      library: [libraryOf(GAME_A)],
      installed: [INSTALLED_A]
    },
    online: false,
    note: 'no gogdl call and no request is made: the app is offline'
  }),
  refreshCase('darwin', 'signed-out', {
    seed: { signedIn: false, library: [libraryOf(GAME_A)] },
    note: 'no gogdl call and no request is made: nobody is signed in'
  }),
  refreshCase('darwin', 'galaxy-error', {
    seed: { library: [libraryOf(GAME_A)] },
    runner: [AUTH_STEP],
    http: [jsonStep('GET', GALAXY_URL, { error: 'oracle' }, { status: 500 })]
  }),
  refreshCase('darwin', 'galaxy-paginated', {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A)], 'page-two'),
      galaxyStep([galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ]
  }),
  refreshCase('darwin', 'galaxy-page-two-empty', {
    seed: { library: [libraryOf(GAME_A)], installed: [] },
    runner: [AUTH_STEP],
    http: [galaxyStep([galaxyItem(GAME_A)], 'page-two'), galaxyStep([])],
    note: 'synthetic answers (D-05). Quirk (b): an empty page after a full one empties the whole list, so nothing is written'
  }),
  refreshCase('darwin', 'non-gog-platform-filtered', {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem('2000000001', 'steam'), galaxyItem(GAME_A)]),
      gamesdbStep(GAME_A)
    ]
  }),
  refreshCase('darwin', 'gamesdb-404', {
    seed: { library: [], installed: [] },
    runner: [AUTH_STEP],
    http: [
      ...bothGames.slice(1),
      jsonStep('GET', gamesdbUrl(GAME_A), { error: 'gone' }, { status: 404 }),
      gamesdbStep(GAME_B)
    ] as HttpScriptStep[],
    note: 'synthetic answers (D-05). Quirk (a): a gamesdb 404 counts as fetched, so the game drops out of the written library'
  }),
  refreshCase('darwin', 'gamesdb-cached', {
    seed: {
      library: [],
      installed: [],
      apiInfo: { [`gog_${GAME_A}`]: cachedGamesdb(GAME_A) }
    },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ],
    note: 'synthetic answers (D-05). Beta is listed once and Alpha twice: the second Alpha is served from the in-pass batch with no request (a cached entry with an id needs none). The entry seeded from an earlier run is not used: the in-memory batch is copied without its timestamps, so the first lookup of each game misses'
  }),
  refreshCase('darwin', 'gamesdb-etag', {
    seed: {
      library: [],
      installed: [],
      apiInfo: { [`gog_${GAME_A}`]: { etag: 'W/"old"' } }
    },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A)]),
      gamesdbStep(GAME_A, { etag: 'W/"new"' })
    ],
    note: 'synthetic answers (D-05). The cached entry has an etag but no id, so it is fetched again; the recorded request does not pin If-None-Match'
  }),
  refreshCase('darwin', 'partial-fetch-failure', {
    seed: {
      library: [libraryOf(GAME_B, { title: 'Cached Beta' })],
      installed: []
    },
    runner: [AUTH_STEP],
    http: [
      ...bothGames.slice(1),
      gamesdbStep(GAME_A),
      ...Array.from({ length: 5 }, () => gamesdbFailure(GAME_B, 500))
    ] as HttpScriptStep[],
    note: 'synthetic answers (D-05). Beta fails every try, so its cached entry is kept in the written library'
  }),
  refreshCase('darwin', 'cloud-saves', {
    seed: {
      library: [libraryOf(GAME_A)],
      installed: [INSTALLED_A],
      files: { [INFO_A]: infoFileA }
    },
    runner: [AUTH_STEP],
    http: [
      galaxyStep([galaxyItem(GAME_A)]),
      gamesdbStep(GAME_A),
      remoteConfig(true)
    ]
  }),
  refreshCase('linux', 'no-cloud-saves-on-linux', {
    seed: {
      library: [libraryOf(GAME_A)],
      installed: [installedEntry(GAME_A, FOLDER_A, 'linux')],
      files: { [INFO_A]: infoFileA }
    },
    runner: [AUTH_STEP],
    http: [galaxyStep([galaxyItem(GAME_A)]), gamesdbStep(GAME_A)],
    note: 'synthetic answers (D-05). A linux install is never asked for its cloud saves'
  }),
  refreshCase('darwin', 'all-fetches-fail', {
    seed: {
      library: [libraryOf(GAME_A), libraryOf(GAME_B)],
      installed: [],
      apiInfo: {
        [`gog_${GAME_A}`]: { etag: 'W/"a"' },
        [`gog_${GAME_B}`]: { etag: 'W/"b"' }
      }
    },
    runner: [AUTH_STEP],
    http: [
      ...bothGames.slice(1),
      ...Array.from({ length: 5 }, () => gamesdbFailure(GAME_A, 503)),
      ...Array.from({ length: 5 }, () => gamesdbFailure(GAME_B, 503))
    ] as HttpScriptStep[],
    note: 'synthetic answers (D-05). Every try of both games fails: ten waits, the batch is discarded and both cache files stay as they were'
  }),
  // D-11: a clear landing in a pass is a parity case, no deltas.json entry.
  clearingCase('race', {
    nth: 2,
    entry: 'GOGLibraryManager.refresh, caches cleared after the last write',
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B),
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ]
  }),
  clearingCase('mid-batch-clear', {
    nth: 1,
    entry: 'GOGLibraryManager.refresh, caches cleared after the first game',
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      gamesdbStep(GAME_B)
    ]
  }),
  joinedRefresh(),
  concurrentCallers(),
  clearingCase('clear-every-pass', {
    nth: 'every',
    entry: 'GOGLibraryManager.refresh, caches cleared in every pass',
    http: [
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A),
      galaxyStep([galaxyItem(GAME_A), galaxyItem(GAME_B)]),
      gamesdbStep(GAME_A)
    ]
  }),
  signOutMidPass()
]

// ---------------------------------------------------------------------------------------------
// Overlay
// ---------------------------------------------------------------------------------------------

/** Racine, as the 87-59 live gate saw it: a numeric id, installed on windows, library `folder_name` empty. */
const RACINE = '1192621307'

/** Runs `fn` for each named call, recording `{ call, result }` and one timeline step apiece. */
async function callEach(
  ctx: RunCtx,
  calls: ReadonlyArray<[string, () => unknown]>
): Promise<unknown[]> {
  const out: unknown[] = []
  for (const [name, fn] of calls) {
    ctx.step(`call ${name}`)
    out.push({ call: name, result: (await fn()) ?? null })
  }
  return out
}

const overlayCase = (
  variant: string,
  options: {
    seed: Seed
    online?: boolean
    note?: string
    premise?: 'D-09'
    runner?: readonly RunnerScriptStep[]
    http?: readonly HttpScriptStep[]
    entry?: string
    args?: Record<string, unknown>
    run: LibraryCase['run']
  }
): LibraryCase => ({
  id: `overlay--darwin--${variant}`,
  platform: 'darwin',
  entry:
    options.entry ??
    'GOGLibraryManager.getListOfGames, getGameInfo, getInstallAndGameInfo',
  args: options.args ?? {},
  seed: options.seed,
  online: options.online ?? false,
  premise: options.premise,
  replyNote:
    options.note ??
    'no gogdl call and no request is made: the overlay is read from the stores',
  runner: options.runner,
  http: options.http,
  run: options.run
})

const RACINE_SEED: Seed = {
  library: [libraryEntry(RACINE, 'Racine', { is_installed: false })],
  installed: [installedEntry(RACINE, 'Racine', 'windows')]
}

/** The reads of one game on a profile whose overlay is not loaded yet, then loaded. */
const overlayReads = (id: string) => (ctx: RunCtx) =>
  callEach(ctx, [
    ['getListOfGames (overlay not loaded)', () => ctx.gog.getListOfGames()],
    ['refreshInstalled', () => ctx.gog.refreshInstalled()],
    ['getListOfGames', () => ctx.gog.getListOfGames()],
    ['getGameInfo', () => ctx.gog.getGameInfo(id)],
    ['getInstallAndGameInfo', () => ctx.gog.getInstallAndGameInfo(id)],
    ['refresh', () => ctx.gog.refresh()],
    ['getGameInfo (after refresh)', () => ctx.gog.getGameInfo(id)]
  ])

const BLOODY_FOLDER = 'Bloody Hell'
/** The D-09 BEFORE-case: installed.json names a folder that is not there; only `Bloody Hell x` exists. */
const MISSING_FOLDER_SEED: Seed = {
  library: [libraryEntry(BLOODY_HELL, 'Bloody Hell', { is_installed: false })],
  installed: [installedEntry(BLOODY_HELL, BLOODY_FOLDER, 'windows')],
  dirs: [`<HOME>/Games/GameLib/${BLOODY_FOLDER} x`]
}

const OVERLAY_CASES: LibraryCase[] = [
  overlayCase('numeric-id-installed', {
    seed: RACINE_SEED,
    args: { appName: RACINE },
    entry:
      'GOGLibraryManager.getListOfGames, getGameInfo, getInstallAndGameInfo, refresh',
    run: overlayReads(RACINE)
  }),
  overlayCase('folder-name-empty-survives-refresh', {
    seed: {
      library: [libraryOf(GAME_A, { folder_name: '' })],
      installed: [INSTALLED_A]
    },
    online: true,
    args: { appName: GAME_A },
    entry: 'GOGLibraryManager.refresh',
    note: 'synthetic answers (D-05); the real auth-cached transcript',
    runner: [AUTH_STEP],
    http: [galaxyStep([galaxyItem(GAME_A)]), gamesdbStep(GAME_A)],
    run: async (ctx) => {
      await ctx.gog.refresh()
      return ctx.gog.getGameInfo(GAME_A)
    }
  }),
  overlayCase('appname-missing-dropped', {
    seed: {
      library: [libraryOf(GAME_A)],
      installed: [
        { ...INSTALLED_A, appName: undefined },
        installedEntry(GAME_B, 'Oracle Beta', 'windows')
      ]
    },
    entry: 'GOGLibraryManager.refreshInstalled, getListOfGames',
    run: (ctx) =>
      callEach(ctx, [
        ['refreshInstalled', () => ctx.gog.refreshInstalled()],
        ['getListOfGames', () => ctx.gog.getListOfGames()]
      ])
  }),
  overlayCase('getgameinfo-falls-back-to-store', {
    seed: { library: [libraryOf(GAME_A)], installed: [INSTALLED_A] },
    args: { appName: GAME_A },
    entry: 'GOGLibraryManager.getGameInfo',
    run: (ctx) =>
      callEach(ctx, [
        ['refreshInstalled', () => ctx.gog.refreshInstalled()],
        ['getGameInfo', () => ctx.gog.getGameInfo(GAME_A)],
        ['getGameInfo (unknown app)', () => ctx.gog.getGameInfo('unknown')]
      ])
  }),
  overlayCase('install-and-game-info-mutates-cache', {
    seed: { library: [libraryOf(GAME_A)], installed: [INSTALLED_A] },
    args: { appName: GAME_A },
    entry: 'GOGLibraryManager.getInstallAndGameInfo',
    note: 'no gogdl call and no request is made. Quirk (c): the call sets is_installed and install on the object the store returned',
    run: async (ctx) => {
      const { libraryStore } = ctx.profile.deps.stores.gog
      ctx.gog.refreshInstalled()
      const first = ctx.gog.getInstallAndGameInfo(GAME_A)
      const storeAfter = libraryStore.get('games', [])
      const second = ctx.gog.getInstallAndGameInfo(GAME_A)
      ctx.extra.storeAfterFirstCall = storeAfter
      ctx.extra.libraryFile = readFileSync(
        join(ctx.profile.userData, 'store_cache', 'gog_library.json'),
        'utf8'
      )
      return { first, second }
    }
  }),
  overlayCase('missing-install-folder', {
    seed: MISSING_FOLDER_SEED,
    premise: 'D-09',
    args: { appName: BLOODY_HELL },
    note: 'no gogdl call and no request is made. Quirk (f): an installed entry whose folder is missing reads as installed with no marker',
    run: overlayReads(BLOODY_HELL)
  }),
  overlayCase('missing-install-folder-refresh', {
    seed: MISSING_FOLDER_SEED,
    premise: 'D-09',
    online: true,
    args: { appName: BLOODY_HELL },
    entry: 'GOGLibraryManager.refresh',
    note: `${REAL_REFRESH_NOTE}. Quirk (f): checkForOfflineInstallerChanges skips the entry silently`,
    runner: [AUTH_CACHED],
    http: loadRecordedExchanges(REAL_REFRESH_DIR),
    run: async (ctx) => {
      await ctx.gog.refresh()
      return ctx.gog.getGameInfo(BLOODY_HELL)
    }
  })
]

const macArchCase = (
  variant: string,
  seed: Seed,
  note: string
): LibraryCase => ({
  id: `mac-arch--darwin--${variant}`,
  platform: 'darwin',
  entry: 'applyGogMacArch',
  args: { appName: GAME_A, verdict: '64' },
  seed,
  replyNote: `no gogdl call and no request is made: ${note}`,
  online: false,
  run: async (ctx) => {
    ctx.gog.refreshInstalled()
    applyGogMacArch(ctx.profile.deps, GAME_A, '64')
    return null
  }
})

const MAC_ARCH_CASES: LibraryCase[] = [
  macArchCase(
    'cached-and-stored',
    {
      library: [libraryOf(GAME_A)],
      memoryLibrary: [libraryOf(GAME_A)],
      installed: [installedEntry(GAME_A, FOLDER_A, 'osx')]
    },
    'the verdict lands on the in-memory entry and the stored list, and the installed overlay is pushed'
  ),
  macArchCase(
    'stored-only',
    { library: [libraryOf(GAME_A)], installed: [] },
    'only the stored list has the game'
  ),
  macArchCase(
    'not-in-library',
    { library: [libraryOf(GAME_B)], installed: [] },
    'neither the memory nor the stored list has the game, so nothing is pushed'
  )
]

// ---------------------------------------------------------------------------------------------
// Boot init
// ---------------------------------------------------------------------------------------------

/** What `init()` registered at boot, and the callbacks it asked to run once online. */
interface BootInit {
  callbacks: Array<() => unknown>
}

const BALRUM_FOLDER = 'Balrum.app'
const BALRUM_INSTALLED = installedEntry(BALRUM, BALRUM_FOLDER, 'osx', {
  version: '1.7',
  buildId: '56333733286993264'
})
const MANIFEST_BALRUM = `<CONFIG>/heroic_gogdl/manifests/${BALRUM}`
const REDIST_MANIFEST = '<TOOLS>/redist/gog/.gogdl-redist-manifest'
const BUILDS_URL = `https://content-system.gog.com/products/${BALRUM}/os/osx/builds`
const META_GEN1_URL = 'https://cdn.gog.invalid/meta/gen1/manifest.json'
const META_GEN2_URL = 'https://cdn.gog.invalid/meta/gen2/manifest'
const REDIST_REPOSITORY_URL =
  'https://content-system.gog.com/dependencies/repository'

/** A builds answer listing one build. */
const buildsStep = (
  items: ReadonlyArray<Record<string, unknown>>,
  url = BUILDS_URL
): HttpScriptStep =>
  jsonStep('GET', url, {
    total_count: items.length,
    count: items.length,
    items
  })

const buildItem = (
  id: string,
  generation: 1 | 2,
  metaUrl: string,
  extra: Record<string, unknown> = {}
) => ({
  build_id: id,
  product_id: BALRUM,
  os: 'osx',
  branch: null,
  version_name: '1.7',
  generation,
  urls: [{ url: metaUrl, endpoint_name: 'cdn' }],
  ...extra
})

const GEN1_MANIFEST = {
  version: 1,
  product: { rootGameId: BALRUM, depots: [] }
}
const GEN2_MANIFEST = {
  version: 2,
  baseProductId: BALRUM,
  clientId: '1000000098',
  dependencies: []
}

const IMPORT_REAL: RunnerScriptStep = {
  subcommand: 'import',
  reply: { transcript: 'import-scratch-copy' }
}

/**
 * Runs `init()` with the online callbacks held back, then flips the monitor online and runs each callback in
 * order. The sweep registration and the download queue are recorders: nothing is scheduled and nothing is queued.
 */
async function bootInit(
  ctx: RunCtx,
  options: { runCallbacks: boolean } = { runCallbacks: true }
): Promise<BootInit> {
  const { profile, gog } = ctx
  const monitor = profile.deps.onlineMonitor as TestOnlineMonitor
  const restores: Array<() => void> = []
  const callbacks: Array<() => unknown> = []
  const manifestsDir = join(
    deriveGogPaths(profile.paths).gogdlConfigPath,
    'manifests'
  )
  let queueUsed = false
  const deps = profile.deps as { getDownloadQueue: unknown }
  const originalQueue = deps.getDownloadQueue
  deps.getDownloadQueue = () => {
    queueUsed = true
    ctx.step('getDownloadQueue')
    return {
      getQueueInformation: () => ({ elements: [] }),
      addToQueue: () => Promise.resolve()
    }
  }
  restores.push(() => {
    deps.getDownloadQueue = originalQueue
  })
  wrap(gog, 'refresh', restores, () => ctx.step('call refresh'))
  const once = jest.spyOn(
    monitor,
    'runOnceWhenOnline'
  ) as unknown as jest.SpyInstance
  once.mockImplementation(((callback: () => unknown) => {
    callbacks.push(callback)
    ctx.step(
      `runOnceWhenOnline #${callbacks.length} (manifests folder ${existsSync(manifestsDir) ? 'present' : 'absent'})`
    )
  }) as never)
  restores.push(() => once.mockRestore())
  const sweep = jest.spyOn(
    macArchRecovery,
    'scheduleMacArchSweep'
  ) as unknown as jest.SpyInstance
  sweep.mockImplementation(((
    _deps: unknown,
    runner: string,
    getCandidates: () => unknown
  ) => {
    ctx.step(`scheduleMacArchSweep ${runner}`)
    ctx.extra.macArchSweep = {
      runner,
      candidates: getCandidates()
    }
  }) as never)
  restores.push(() => sweep.mockRestore())
  try {
    await gog.init()
    ctx.extra.onlineCallbacks = callbacks.length
    if (options.runCallbacks) {
      monitor.setOnline(true)
      let index = 0
      for (const callback of callbacks) {
        index += 1
        ctx.step(`online callback #${index}`)
        await callback()
      }
    }
    ctx.extra.usedDownloadQueue = queueUsed
    return { callbacks }
  } finally {
    for (const restore of restores.reverse()) restore()
  }
}

const initCase = (
  platform: OraclePlatform,
  variant: string,
  options: {
    seed?: Seed
    note?: string
    runner?: readonly RunnerScriptStep[]
    http?: readonly HttpScriptStep[]
    runCallbacks?: boolean
  } = {}
): LibraryCase => ({
  id: `init--${platform}--${variant}`,
  platform,
  entry: 'GOGLibraryManager.init, then each online callback',
  args: { runCallbacks: options.runCallbacks ?? true },
  seed: options.seed ?? {},
  online: false,
  replyNote: options.note ?? SYNTHETIC_NOTE,
  runner: options.runner,
  http: options.http,
  run: async (ctx) => {
    await bootInit(ctx, { runCallbacks: options.runCallbacks ?? true })
    return null
  }
})

/** The redist manifest the boot check reads. */
const redistManifest = (
  installed: string[],
  buildId = 'redist-build-1'
): Record<string, unknown> => ({
  build_id: buildId,
  depots: [
    {
      dependencyId: 'ISI',
      executable: { path: '__redist/ISI/setup.exe' }
    }
  ],
  HGLInstalled: installed
})

const repositoryStep = (buildId: string): HttpScriptStep =>
  jsonStep('GET', REDIST_REPOSITORY_URL, { build_id: buildId })

const REDIST_SEED_BASE: Seed = { library: [], installed: [] }

const INIT_CASES: LibraryCase[] = [
  initCase('darwin', 'order', {
    seed: {
      library: [libraryOf(BALRUM, { title: 'Balrum' })],
      installed: [BALRUM_INSTALLED],
      files: { [MANIFEST_BALRUM]: GEN1_MANIFEST }
    },
    runner: [AUTH_STEP],
    note: 'the real auth-cached transcript; the manifest already exists, so no restore request is made'
  }),
  initCase('darwin', 'manifest-restore-gen1', {
    seed: { library: [], installed: [BALRUM_INSTALLED] },
    runner: [AUTH_STEP, IMPORT_REAL],
    http: [
      buildsStep([buildItem('56333733286993264', 1, META_GEN1_URL)]),
      jsonStep('GET', META_GEN1_URL, GEN1_MANIFEST)
    ],
    note: 'the real auth-cached and import-scratch-copy transcripts; the builds and meta answers are synthetic (D-05)'
  }),
  initCase('darwin', 'manifest-restore-gen2', {
    seed: { library: [], installed: [BALRUM_INSTALLED] },
    runner: [AUTH_STEP, IMPORT_REAL],
    http: [
      buildsStep([buildItem('56333733286993264', 2, META_GEN2_URL)]),
      {
        method: 'GET',
        url: META_GEN2_URL,
        status: 200,
        headers: { 'content-type': 'application/octet-stream' },
        body: deflateSync(Buffer.from(JSON.stringify(GEN2_MANIFEST))),
        synthetic: true
      }
    ],
    note: 'the real auth-cached and import-scratch-copy transcripts; the builds answer is synthetic and the meta body is deflated in the test (D-05)'
  }),
  initCase('darwin', 'manifest-exists-skip', {
    seed: {
      library: [],
      installed: [BALRUM_INSTALLED],
      files: { [MANIFEST_BALRUM]: GEN1_MANIFEST }
    },
    runner: [AUTH_STEP]
  }),
  initCase('darwin', 'linux-install-skip', {
    seed: {
      library: [],
      installed: [installedEntry(BALRUM, 'Balrum', 'linux')]
    },
    runner: [AUTH_STEP]
  }),
  initCase('darwin', 'import-unparseable', {
    seed: { library: [], installed: [BALRUM_INSTALLED] },
    runner: [
      AUTH_STEP,
      {
        subcommand: 'import',
        reply: {
          source: 'synthetic',
          chunks: [{ pipe: 'stdout', text: 'not json\n' }],
          exit: { code: 0, signal: null }
        }
      }
    ]
  }),
  initCase('darwin', 'no-current-build', {
    seed: { library: [], installed: [BALRUM_INSTALLED] },
    runner: [AUTH_STEP, IMPORT_REAL],
    http: [buildsStep([buildItem('1', 1, META_GEN1_URL)])],
    note: 'the real auth-cached and import-scratch-copy transcripts; the builds answer does not list the imported build (D-05)'
  }),
  // The redist check: only whether the download queue was used is recorded; the element is 92-11's.
  initCase('darwin', 'redist-no-manifest', {
    seed: REDIST_SEED_BASE,
    runner: [AUTH_STEP]
  }),
  initCase('darwin', 'redist-count-differs', {
    seed: {
      ...REDIST_SEED_BASE,
      files: { [REDIST_MANIFEST]: redistManifest([]) }
    },
    runner: [AUTH_STEP]
  }),
  initCase('darwin', 'redist-build-id-differs', {
    seed: {
      ...REDIST_SEED_BASE,
      files: { [REDIST_MANIFEST]: redistManifest(['ISI']) }
    },
    runner: [AUTH_STEP],
    http: [repositoryStep('redist-build-2')]
  }),
  initCase('darwin', 'redist-same', {
    seed: {
      ...REDIST_SEED_BASE,
      files: { [REDIST_MANIFEST]: redistManifest(['ISI']) }
    },
    runner: [AUTH_STEP],
    http: [repositoryStep('redist-build-1')]
  }),
  initCase('darwin', 'redist-manifest-unreadable', {
    seed: {
      ...REDIST_SEED_BASE,
      files: { [REDIST_MANIFEST]: 'not json' }
    },
    runner: [AUTH_STEP]
  }),
  ...(['linux', 'win32'] as const).map((platform) =>
    initCase(platform, 'mac-arch-candidates', {
      seed: {
        library: [
          libraryOf(GAME_A),
          libraryOf(GAME_B),
          libraryOf(BALRUM, { title: 'Balrum' })
        ],
        installed: [
          installedEntry(GAME_A, FOLDER_A, 'osx'),
          installedEntry(GAME_B, 'Oracle Beta', 'windows'),
          BALRUM_INSTALLED
        ]
      },
      runCallbacks: false,
      note: 'no gogdl call and no request is made: the online callbacks are registered and not run'
    })
  )
]

const CASES: LibraryCase[] = [
  ...REFRESH_CASES,
  ...OVERLAY_CASES,
  ...MAC_ARCH_CASES,
  ...INIT_CASES
]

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
        c.prepare?.(profile)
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
