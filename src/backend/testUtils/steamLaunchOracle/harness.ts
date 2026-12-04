/**
 * The harness for the Phase 90.2 Steam launch oracles (90.2-01, D-14, D-20).
 *
 * An oracle test drives the real TypeScript Steam launch code (the route verdict and the install,
 * uninstall and launch route branches; later launch, the launch watch, stop, Mac Steam adoption and
 * direct launch) on an isolated fake HOME and records what it did as a golden under
 * `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/<family>/<case>.json`. The Rust owner
 * (90.2-05 onward) is later held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` writes the goldens from the TypeScript (write mode exists in
 * the TS oracle only, never from Rust), and the default mode compares against them, so a hand edit
 * of a golden fails the compare run. `deltas.json` is the one file the harness writes for a person:
 * `recordDelta` notes a deliberate Rust difference.
 *
 * Fixture layout, per family:
 *   golden/<family>/<case>.json     the case shape below
 *   golden/<family>/MANIFEST.json   `{ count, floor }`
 *   golden/<family>/deltas.json     case id -> a documented Rust-side difference (optional)
 *
 * Case shape (shared contract with the Rust loader in 90.2-05; change both or neither):
 *   { family, case, tag, platform, seed: { config, library, stores, files, metadata, bridge },
 *     steps: [{ op, input, result, rust, emits, bus, opens, spawns, kills,
 *               files: { created, removed }, atMs }] }
 * `rust` holds the rustInvoke calls in order (`steamcm_*`, `steamsvc_*`, `steamlib_*`, `steampoll_*`,
 * `safety_*`, `depot_*`, `steaminstall_*`), never `steamfiles_*`: the harness answers every
 * `steamfiles_*` channel itself from the files seeded in the fake HOME (the 90-06 rule) and the Rust
 * replay reads the same seeded files with `gamelib-steamfiles`. `emits` are `sendFrontendMessage`
 * calls, `bus` are `appRuntime.events` emits, `opens` are `openExternal` URLs, `spawns` are process
 * runs with their D-19 class (`helper`, or `game` for what must outlive GameLib), and `kills` are the
 * signals the stop path sends (`{ pid, signal, stamp }`, the stamp being the process start time the
 * kill was checked against). `seed.metadata` is the `steam_metadata` store the case starts from and
 * `seed.bridge` the session-held bridge facts (the failed-this-session set and the like). Empty lists
 * are written as `[]`. `atMs` is relative to `PINNED_NOW_MS`. Paths under the profile are spelled
 * `<HOME>`. Secrets are synthetic, never real.
 *
 * Every case runs on a fresh `createFakeHomeProfile()` (D-20), with `TZ=UTC` and `Date` pinned at
 * `PINNED_NOW_MS`. Time moves only when the case calls `advance`. The platform is macOS (Apple silicon)
 * on every host unless a case says otherwise. The Rust side (`requestRustInvoke`) is scripted per case
 * and an unscripted channel rejects by name. Nothing is mocked at module level and the harness spawns
 * nothing and reads no real process table (Pitfall 7): platform injection goes through
 * `jest.replaceProperty`, as the 89, 90 and 90.1 harnesses do. This plan has no real-profile arm.
 *
 * Copied from the Phase 90.1 harness (`steamInstallOracle/harness.ts`), not imported from it: its
 * recorders are retired and its root is the steaminstall crate.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync
} from 'fs'
import { dirname, join, relative } from 'path'
import { runInThisContext } from 'vm'
import * as environment from 'backend/constants/environment'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeClock, type FakeClock } from 'backend/testUtils/fakeClock'
import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from 'backend/testUtils/fakeHomeProfile'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { createTestStores } from 'backend/testUtils/testServices'
import type { RequestRustInvoke } from 'backend/host'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { fsBackedSteamFiles } from 'backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles'

export type SteamLaunchGoldenMode = 'write' | 'compare'

/** The instant every Steam launch oracle case treats as "now": the same instant as the 89, 90 and 90.1 harnesses. */
export const PINNED_NOW_MS = Date.UTC(2026, 10, 29, 12, 0, 0)

/** The repo root. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/**
 * Where every Phase 90.2 golden family lives.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export const GOLDEN_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-steamlaunch',
  'tests',
  'fixtures',
  'golden'
)

/**
 * The 90-CONTEXT D-12 gate item a case localises (D-03), or `none`. Items 1-6 are
 * `refresh-during-install`, `update-badge`, `crash-boot-reconcile`, `mac-steam-managed`, `sign-in` and
 * `redeem-errors`. The vocabulary is identical to the 90 and 90.1 harnesses' (the Rust `gate_tags.rs`
 * is to read it from this source, 90.2-05).
 *
 * @public consumed by every Phase 90.2 oracle
 */
export const GATE_TAGS = [
  'sign-in',
  'redeem-errors',
  'refresh-during-install',
  'update-badge',
  'crash-boot-reconcile',
  'mac-steam-managed',
  'none'
] as const
export type GateTag = (typeof GATE_TAGS)[number]

/** `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` writes the goldens, anything else compares. */
export function steamLaunchGoldenMode(): SteamLaunchGoldenMode {
  return process.env.GAMELIB_WRITE_STEAMLAUNCH_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

// ---------------------------------------------------------------------------------------------
// The time zone and the date
// ---------------------------------------------------------------------------------------------

/**
 * Jest hands a test a COPY of `process.env`: assigning `TZ` there never reaches the real
 * environment. The real process is the one of the outer context.
 */
const realProcess = runInThisContext('process') as NodeJS.Process

class OracleHostError extends Error {}

async function withUtc<T>(fn: () => Promise<T>): Promise<T> {
  const before = realProcess.env.TZ
  realProcess.env.TZ = 'UTC'
  try {
    const offset = new Date(2026, 5, 1).getTimezoneOffset()
    if (offset !== 0) {
      throw new OracleHostError(
        `this host ignored TZ=UTC (offset ${offset}): refusing to record a case whose timestamps are zone-dependent`
      )
    }
    return await fn()
  } finally {
    if (before === undefined) delete realProcess.env.TZ
    else realProcess.env.TZ = before
  }
}

/** Fakes `Date` and nothing else: timers and sockets stay real. */
function pinDate(nowMs: number): () => void {
  jest.useFakeTimers({
    now: nowMs,
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate',
      'setInterval',
      'clearInterval',
      'setTimeout',
      'clearTimeout'
    ]
  })
  return () => jest.useRealTimers()
}

// ---------------------------------------------------------------------------------------------
// The recorded shapes
// ---------------------------------------------------------------------------------------------

/**
 * One rustInvoke request the code under test made, as a golden step's `rust` list holds it.
 *
 * @public the shape of a golden step's `rust`
 */
export interface RecordedRust {
  channel: string
  args: unknown[]
  reply?: unknown
  reject?: string
}

/** @public the shape of a golden step's `emits` (`sendFrontendMessage` calls) */
export interface RecordedEmit {
  channel: string
  args: unknown[]
}

/** @public the shape of a golden step's `bus` (`appRuntime.events` emits) */
export interface RecordedBus {
  event: string
  payload: unknown
}

/**
 * The D-19 class of a recorded process run: `helper` for anything GameLib runs for its own purposes,
 * `game` only for what must outlive GameLib.
 */
export type SpawnClass = 'helper' | 'game'

/** @public the shape of a golden step's `spawns` (process runs) */
export interface RecordedSpawn {
  argv: string[]
  class: SpawnClass
  timeoutMs: number | null
  reply: unknown
}

/**
 * One signal the stop path sent, as a golden step's `kills` holds it. `stamp` is the process start
 * time the kill was checked against (a pid is only ever killed with its stamp), or `null`.
 *
 * @public the shape of a golden step's `kills`
 */
export interface RecordedKill {
  pid: number
  signal: string
  stamp: number | string | null
}

/** A scripted reply: a value, or a function of the request args (it may throw or return a promise). */
type Script = unknown

type OraclePlatform = 'darwin' | 'linux' | 'win32'

export interface SteamLaunchOracleOptions {
  /** The host the case runs as. Default `darwin`, on every machine. */
  platform?: OraclePlatform
  /**
   * Whether a `darwin` host is Apple silicon (`isAppleSiliconMac`, the known-fix macArch seed's gate).
   * Default `true`; always `false` off `darwin`.
   */
  appleSilicon?: boolean
}

export interface SteamLaunchOracleProfile {
  /** The isolated fake HOME and its disposer (the eight home variables all point inside it). */
  readonly fake: FakeHomeProfile
  readonly home: string
  /** `<HOME>/Library/Application Support/GameLib`: where the store files live. */
  readonly userData: string
  readonly platform: OraclePlatform
  /** A clock pinned at `PINNED_NOW_MS`; time moves only through `advance`. */
  readonly clock: FakeClock
  readonly nowMs: number
  /** The real store families over this profile's root (built lazily on first read). */
  readonly stores: ReturnType<typeof createTestStores>
  /**
   * The scripted Rust seam: records every non-`steamfiles_*` request, answers it from the case
   * script, and rejects an unscripted channel by name. `steamfiles_*` is answered from the seeded
   * fake HOME and never recorded.
   */
  readonly requestRustInvoke: RequestRustInvoke
  /** `{ requestRustInvoke }`, the one-member slice most Steam modules take. */
  readonly rustDeps: RustInvokeDeps
  /** A `sendFrontendMessage` that records into `emits`. */
  sendFrontendMessage(channel: string, ...args: unknown[]): boolean
  /** An `appRuntime.events`-shaped bus that records into `bus`. */
  readonly events: { emit(event: string, payload?: unknown): boolean }
  /** An `openExternal` that records into `opens` and opens nothing. */
  openExternal(url: string): Promise<void>
  /**
   * A process run that records into `spawns` (with its D-19 class, `helper` by default) and answers
   * the next scripted spawn reply. Nothing is spawned.
   */
  runHelper(
    argv: string[],
    timeoutMs?: number,
    spawnClass?: SpawnClass
  ): Promise<unknown>
  /** A signal sent to a pid, recorded into `kills`. Nothing is signalled. */
  recordKill(kill: RecordedKill): void
  /** `steamfiles_*` requests answered from the seed (counted, never recorded in a step). */
  readonly steamfilesCalls: string[]
  /** `Date.now()` relative to `PINNED_NOW_MS`. */
  atMs(): number
  /** Scripts the reply of one Rust channel (a value, or a function of the request args). */
  scriptRust(channel: string, reply: Script): void
  /** Queues the reply of the next helper run (a value, or a function of the argv). */
  scriptSpawn(reply: Script): void
  /** Moves the date and the clock forward, and nothing else. */
  advance(ms: number): void
  /** Returns what was recorded since the last call and starts a new recording. */
  takeRecorded(): {
    rust: RecordedRust[]
    emits: RecordedEmit[]
    bus: RecordedBus[]
    opens: string[]
    spawns: RecordedSpawn[]
    kills: RecordedKill[]
  }
}

/** Plain, JSON-safe copy of a value; `undefined` becomes `null`. */
function plain(value: unknown): unknown {
  return value === undefined
    ? null
    : (JSON.parse(JSON.stringify(value)) as unknown)
}

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

function applyPlatform(
  platform: OraclePlatform,
  appleSilicon: boolean
): () => void {
  const replaced = [
    jest.replaceProperty(environment, 'isMac', platform === 'darwin'),
    jest.replaceProperty(
      environment,
      'isAppleSiliconMac',
      platform === 'darwin' && appleSilicon
    ),
    jest.replaceProperty(environment, 'isLinux', platform === 'linux'),
    jest.replaceProperty(environment, 'isWindows', platform === 'win32')
  ]
  return () => {
    for (const r of replaced) r.restore()
  }
}

// ---------------------------------------------------------------------------------------------
// The steamfiles reader over the seeded fake HOME
// ---------------------------------------------------------------------------------------------

/** Binary KeyValues as Steam stores it in a localconfig.vdf hex blob: 00 map, 01 string, 02 int32, 08 end. */
type BinNode = string | number | Map<string, BinNode>

function parseBinKv(bytes: Buffer): Map<string, BinNode> | null {
  let at = 0
  const cstr = (): string | null => {
    const end = bytes.indexOf(0, at)
    if (end < 0) return null
    const s = bytes.subarray(at, end).toString('utf8')
    at = end + 1
    return s
  }
  const map = (depth: number): Map<string, BinNode> | null => {
    if (depth > 16) return null
    const out = new Map<string, BinNode>()
    while (at < bytes.length) {
      const type = bytes[at++]
      if (type === 0x08) return out
      const name = cstr()
      if (name === null) return null
      if (type === 0x00) {
        const inner = map(depth + 1)
        if (!inner) return null
        out.set(name, inner)
      } else if (type === 0x01) {
        const value = cstr()
        if (value === null) return null
        out.set(name, value)
      } else if (type === 0x02) {
        if (at + 4 > bytes.length) return null
        out.set(name, bytes.readInt32LE(at))
        at += 4
      } else {
        return null
      }
    }
    return depth === 0 ? out : null
  }
  return map(0)
}

/**
 * The `steamfiles_read_localconfig_beta_key` answer over a seeded localconfig.vdf: the
 * `UserAppConfig` entry for the app, a hex binary-KeyValues blob, and its `UserConfig.BetaKey`.
 * A test double, not the parser: parsing is proven by the `gamelib-steamfiles` crate tests.
 */
function readLocalConfigBetaKey(path: string, appId: string): string | null {
  if (!/^\d+$/.test(appId) || !existsSync(path)) return null
  const text = readFileSync(path, 'utf8')
  const block = /"UserAppConfig"\s*\{([^{}]*)\}/i.exec(text)?.[1]
  if (block === undefined) return null
  const line = new RegExp(`"${appId}"\\s+"([0-9A-Fa-f]*)"`).exec(block)?.[1]
  if (line === undefined || line.length % 2 !== 0) return null
  const root = parseBinKv(Buffer.from(line, 'hex'))
  const userConfig = root?.get('UserConfig')
  if (!(userConfig instanceof Map)) return null
  const key = userConfig.get('BetaKey')
  return typeof key === 'string' && /^[A-Za-z0-9._-]{1,64}$/.test(key)
    ? key
    : null
}

function createSteamFilesReader() {
  return fsBackedSteamFiles({
    steamfiles_read_localconfig_beta_key: ({ path, appId }) => ({
      betaKey: readLocalConfigBetaKey(path, appId)
    })
  })
}

// ---------------------------------------------------------------------------------------------
// The profile
// ---------------------------------------------------------------------------------------------

/**
 * Runs `fn` over a fresh fake HOME profile (one per case, never reused) with `TZ=UTC`, `Date` pinned
 * and the platform injected, and disposes it afterwards, whatever `fn` did.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export async function withSteamLaunchOracleProfile<T>(
  fn: (profile: SteamLaunchOracleProfile) => Promise<T> | T,
  options: SteamLaunchOracleOptions = {}
): Promise<T> {
  return withUtc(async () => {
    const fake = createFakeHomeProfile({
      prefix: 'gamelib-steamlaunch-oracle-'
    })
    const restoreDate = pinDate(PINNED_NOW_MS)
    const platform = options.platform ?? 'darwin'
    const restorePlatform = applyPlatform(
      platform,
      options.appleSilicon ?? true
    )
    try {
      const home = fake.root
      const userData = join(home, 'Library', 'Application Support', 'GameLib')
      mkdirSync(userData, { recursive: true })

      const rust: RecordedRust[] = []
      const emits: RecordedEmit[] = []
      const bus: RecordedBus[] = []
      const opens: string[] = []
      const spawns: RecordedSpawn[] = []
      const kills: RecordedKill[] = []
      const steamfilesCalls: string[] = []
      const scripts = new Map<string, unknown>()
      const spawnScripts: unknown[] = []
      const steamFiles = createSteamFilesReader()

      const clock = createFakeClock(PINNED_NOW_MS)
      const root = createTestStoreRoot(userData)
      const stores = createTestStores({}, root)
      const atMs = (): number => Date.now() - PINNED_NOW_MS

      const requestRustInvoke = ((channel: string, args: unknown[]) => {
        if (channel.startsWith('steamfiles_')) {
          steamfilesCalls.push(channel)
          return steamFiles.requestRustInvoke(channel, args)
        }
        const entry: RecordedRust = { channel, args: plain(args) as unknown[] }
        rust.push(entry)
        if (!scripts.has(channel)) {
          const message = `unscripted rust channel: ${channel}`
          entry.reject = message
          return Promise.reject(new Error(message))
        }
        const script = scripts.get(channel)
        let produced: unknown
        try {
          produced =
            typeof script === 'function'
              ? (script as (a: unknown[]) => unknown)(args)
              : script
        } catch (error) {
          entry.reject = messageOf(error)
          return Promise.reject(
            error instanceof Error ? error : new Error(messageOf(error))
          )
        }
        return Promise.resolve(produced).then(
          (reply) => {
            entry.reply = plain(reply)
            return reply
          },
          (error: unknown) => {
            entry.reject = messageOf(error)
            throw error
          }
        )
      }) as unknown as RequestRustInvoke

      const profile: SteamLaunchOracleProfile = {
        fake,
        home,
        userData,
        platform,
        clock,
        nowMs: PINNED_NOW_MS,
        stores,
        requestRustInvoke,
        rustDeps: { requestRustInvoke },
        sendFrontendMessage: (channel, ...args) => {
          emits.push({ channel, args: plain(args) as unknown[] })
          return true
        },
        events: {
          emit: (event, payload) => {
            bus.push({ event, payload: plain(payload) })
            return true
          }
        },
        openExternal: (url) => {
          opens.push(url)
          return Promise.resolve()
        },
        runHelper: (argv, timeoutMs, spawnClass) => {
          const entry: RecordedSpawn = {
            argv: [...argv],
            class: spawnClass ?? 'helper',
            timeoutMs: timeoutMs ?? null,
            reply: null
          }
          spawns.push(entry)
          if (spawnScripts.length === 0) {
            const message = `unscripted helper run: ${argv.join(' ')}`
            entry.reply = { reject: message }
            return Promise.reject(new Error(message))
          }
          const script = spawnScripts.shift()
          try {
            const reply =
              typeof script === 'function'
                ? (script as (a: string[]) => unknown)(argv)
                : script
            entry.reply = plain(reply)
            return Promise.resolve(reply)
          } catch (error) {
            entry.reply = { reject: messageOf(error) }
            return Promise.reject(
              error instanceof Error ? error : new Error(messageOf(error))
            )
          }
        },
        recordKill: (kill) => {
          kills.push({ pid: kill.pid, signal: kill.signal, stamp: kill.stamp })
        },
        steamfilesCalls,
        atMs,
        scriptRust: (channel, reply) => {
          scripts.set(channel, reply)
        },
        scriptSpawn: (reply) => {
          spawnScripts.push(reply)
        },
        advance: (ms) => {
          clock.advance(ms)
          jest.setSystemTime(Date.now() + ms)
        },
        takeRecorded: () => ({
          rust: rust.splice(0),
          emits: emits.splice(0),
          bus: bus.splice(0),
          opens: opens.splice(0),
          spawns: spawns.splice(0),
          kills: kills.splice(0)
        })
      }
      fileBaselines.set(profile, listFiles(home))
      return await fn(profile)
    } finally {
      restorePlatform()
      restoreDate()
      fake.dispose()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// Seeds, snapshots and steps
// ---------------------------------------------------------------------------------------------

/** The profile root, and its real path (`/private/var/...` on macOS), spelled `<HOME>`. */
function rewriteHome(text: string, home: string): string {
  let real = home
  try {
    real = realpathSync(home)
  } catch {
    // The profile is gone or never existed: the given spelling is all there is to replace.
  }
  let out = text
  for (const spelling of [real, home]) {
    if (spelling.length > 1) out = out.split(spelling).join('<HOME>')
  }
  return out
}

/**
 * Replaces the profile root (and its real path, `/private/var/...` on macOS) with `<HOME>` in any
 * string inside `value`, so a golden never carries a path of the machine that recorded it
 * (T-90.2-01).
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function normalisePaths<T>(value: T, home: string): T {
  return JSON.parse(rewriteHome(JSON.stringify(value), home)) as T
}

/** Every file under `root`, as `<HOME>/`-relative paths with forward slashes, sorted. */
function listFiles(root: string): string[] {
  const out: string[] = []
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else out.push(`<HOME>/${relative(root, full).split('\\').join('/')}`)
    }
  }
  walk(root)
  return out.sort()
}

/** The file listing each live profile last recorded against (`files.created` / `files.removed`). */
const fileBaselines = new WeakMap<SteamLaunchOracleProfile, string[]>()

/**
 * Writes `files` (paths relative to `<HOME>`, content with `<HOME>` standing for the profile root)
 * into the profile and returns them unchanged, as the golden's `seed.files` holds them. The seeded
 * files are the baseline the next step's `files.created` / `files.removed` diff against.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function seedFiles(
  profile: SteamLaunchOracleProfile,
  files: Record<string, string>
): Record<string, string> {
  for (const [rel, content] of Object.entries(files)) {
    if (rel.split('/').includes('..') || rel.startsWith('/')) {
      throw new Error(`seedFiles: ${rel} is not a path inside the profile`)
    }
    const file = join(profile.home, ...rel.split('/'))
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, content.split('<HOME>').join(profile.home))
  }
  fileBaselines.set(profile, listFiles(profile.home))
  return { ...files }
}

/** One recorded step of a golden case, in the contract's key order. */
export interface GoldenStep {
  op: string
  input: unknown
  result: unknown
  rust: RecordedRust[]
  emits: RecordedEmit[]
  bus: RecordedBus[]
  opens: string[]
  spawns: RecordedSpawn[]
  kills: RecordedKill[]
  files: { created: string[]; removed: string[] }
  atMs: number
}

/**
 * Closes a step: takes what the profile recorded since the last step, the files created and removed
 * under the profile since the last step (or the seed), and the time, and normalises paths. Key order
 * is the contract's.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function recordStep(
  profile: SteamLaunchOracleProfile,
  op: string,
  input: unknown,
  result: unknown
): GoldenStep {
  const taken = profile.takeRecorded()
  const before = fileBaselines.get(profile) ?? []
  const after = listFiles(profile.home)
  fileBaselines.set(profile, after)
  const was = new Set(before)
  const now = new Set(after)
  return normalisePaths(
    {
      op,
      input: plain(input),
      result: plain(result),
      rust: taken.rust,
      emits: taken.emits,
      bus: taken.bus,
      opens: taken.opens,
      spawns: taken.spawns,
      kills: taken.kills,
      files: {
        created: after.filter((f) => !was.has(f)),
        removed: before.filter((f) => !now.has(f))
      },
      atMs: profile.atMs()
    },
    profile.home
  )
}

/**
 * What a case starts from (the golden's `seed`): the settings, the library entries, the other stores,
 * the files seeded in the profile, the `steam_metadata` entries, and the session-held bridge facts.
 */
export interface GoldenSeed {
  config: unknown
  library: unknown
  stores: Record<string, unknown>
  files: Record<string, string>
  metadata: Record<string, unknown>
  bridge: Record<string, unknown>
}

/** One golden case, in the contract's key order. */
export interface GoldenCase {
  family: string
  case: string
  tag: GateTag
  platform: OraclePlatform
  seed: GoldenSeed
  steps: GoldenStep[]
}

/**
 * Builds a golden case in the contract's key order, defaulting each missing seed part to its empty
 * value (`null`, `{}`), and normalises paths.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function goldenCase(
  profile: SteamLaunchOracleProfile,
  value: {
    family: string
    case: string
    tag: GateTag
    seed?: Partial<GoldenSeed>
    steps: GoldenStep[]
  }
): GoldenCase {
  if (!(GATE_TAGS as readonly string[]).includes(value.tag)) {
    throw new Error(`golden case ${value.case}: unknown tag ${value.tag}`)
  }
  return normalisePaths(
    {
      family: value.family,
      case: value.case,
      tag: value.tag,
      platform: profile.platform,
      seed: {
        config: plain(value.seed?.config ?? null),
        library: plain(value.seed?.library ?? null),
        stores: (plain(value.seed?.stores ?? {}) ?? {}) as Record<
          string,
          unknown
        >,
        files: { ...(value.seed?.files ?? {}) },
        metadata: (plain(value.seed?.metadata ?? {}) ?? {}) as Record<
          string,
          unknown
        >,
        bridge: (plain(value.seed?.bridge ?? {}) ?? {}) as Record<
          string,
          unknown
        >
      },
      steps: value.steps
    },
    profile.home
  )
}

// ---------------------------------------------------------------------------------------------
// Goldens
// ---------------------------------------------------------------------------------------------

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

const goldenDir = (family: string, root: string): string => join(root, family)

/** Files in a family folder that are not cases. */
const RESERVED = new Set(['MANIFEST', 'deltas', 'cases'])

/** A golden file name must be one plain segment; a case id is built from ASCII ids and `-`. */
function assertCaseId(caseId: string): void {
  if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(caseId)) {
    throw new Error(
      `golden case id ${JSON.stringify(caseId)} is not a plain name`
    )
  }
  if (RESERVED.has(caseId)) {
    throw new Error(`golden case id ${JSON.stringify(caseId)} is reserved`)
  }
}

/**
 * Write mode: writes `<family>/<caseId>.json` from `value`. Compare mode: asserts the committed file
 * holds exactly the same text, so a hand edit of a golden (or a change in the TypeScript) fails.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function writeOrCompareGolden(
  family: string,
  caseId: string,
  value: unknown,
  mode: SteamLaunchGoldenMode = steamLaunchGoldenMode(),
  root: string = GOLDEN_ROOT
): void {
  assertCaseId(caseId)
  const file = join(goldenDir(family, root), `${caseId}.json`)
  const text = json(value)
  if (mode === 'write') {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
    return
  }
  if (!existsSync(file)) {
    throw new Error(
      `${family}/${caseId}: golden is missing, record it with GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(file, 'utf8'))
}

interface Manifest {
  count: number
  floor: number
  [extra: string]: unknown
}

function readManifest(family: string, root: string): Manifest | null {
  const file = join(goldenDir(family, root), 'MANIFEST.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as Manifest
}

/** The golden case ids on disk for `family`, sorted (MANIFEST, deltas and cases excluded). */
function committedCaseIds(family: string, root: string): string[] {
  const dir = goldenDir(family, root)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))
    .filter((id) => !RESERVED.has(id))
    .sort()
}

/**
 * Write mode: records `{ count, floor }` for the family and removes goldens no case produces any
 * more. The floor is the one already committed (never lowered by a rewrite) or `defaultFloor`.
 * Compare mode does nothing. `caseIds` includes the retired cases, whose goldens are kept.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function syncManifest(
  family: string,
  caseIds: readonly string[],
  defaultFloor: number,
  mode: SteamLaunchGoldenMode = steamLaunchGoldenMode(),
  root: string = GOLDEN_ROOT
): void {
  if (mode !== 'write') return
  const existing = readManifest(family, root)
  const manifest: Manifest = {
    count: caseIds.length,
    floor: Math.max(existing?.floor ?? 0, defaultFloor)
  }
  mkdirSync(goldenDir(family, root), { recursive: true })
  writeFileSync(join(goldenDir(family, root), 'MANIFEST.json'), json(manifest))
  const keep = new Set(caseIds)
  for (const id of committedCaseIds(family, root)) {
    if (!keep.has(id)) rmSync(join(goldenDir(family, root), `${id}.json`))
  }
}

/**
 * The vacuous-pass guard (82 D-05): the case list is at or above the floor the test itself carries
 * (`minFloor`, so lowering the JSON alone cannot weaken it), the committed MANIFEST agrees with it
 * (`count` equals the cases, `floor` is not below `minFloor`), and the family folder holds exactly one
 * golden per case. Compare mode only for the on-disk checks.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function assertManifest(
  family: string,
  caseIds: readonly string[],
  minFloor: number,
  mode: SteamLaunchGoldenMode = steamLaunchGoldenMode(),
  root: string = GOLDEN_ROOT
): Manifest | null {
  assertAtOrAboveFloor(`${family} oracle cases`, caseIds.length, minFloor)
  if (mode !== 'compare') return null
  const manifest = readManifest(family, root)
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
  expect(committedCaseIds(family, root)).toEqual([...caseIds].sort())
  return manifest
}

/**
 * Test-only: an empty case list must fail the floor guard. Each oracle test calls it.
 *
 * @public consumed by every Phase 90.2 oracle
 */
export function expectEmptyCasesToFail(family: string, minFloor: number): void {
  expect(() => assertManifest(family, [], minFloor, 'compare')).toThrow(
    /below the floor/
  )
}

/**
 * Notes a deliberate difference the Rust owner will have from the TypeScript for one case in
 * `<family>/deltas.json`, keeping the file sorted. The only golden file written by hand-driven code;
 * the reason is mandatory.
 *
 * @public consumed by the Rust-port plans
 */
export function recordDelta(
  family: string,
  caseId: string,
  reason: string,
  root: string = GOLDEN_ROOT
): void {
  assertCaseId(caseId)
  if (reason.trim().length === 0) {
    throw new Error(`recordDelta ${family}/${caseId}: a delta needs a reason`)
  }
  const file = join(goldenDir(family, root), 'deltas.json')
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

/**
 * A later cutover plan retires a case once the TS it drives is converted or deleted. `retiredCases`
 * is the one place that says so: it returns the set of retired case ids, and in compare mode asserts
 * that each retired case's golden file is still committed (the manifest and the Rust replay keep it).
 * The oracle test skips the TS run of every case in the returned set.
 *
 * @public consumed by the cutover plans
 */
export function retiredCases(
  family: string,
  names: readonly string[],
  mode: SteamLaunchGoldenMode = steamLaunchGoldenMode(),
  root: string = GOLDEN_ROOT
): ReadonlySet<string> {
  for (const name of names) assertCaseId(name)
  if (mode === 'compare') {
    for (const name of names) {
      const file = join(goldenDir(family, root), `${name}.json`)
      if (!existsSync(file)) {
        throw new Error(
          `${family}/${name}: a retired case must keep its golden file, ${file} is missing`
        )
      }
    }
  }
  return new Set(names)
}
