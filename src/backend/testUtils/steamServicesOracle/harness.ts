/**
 * The harness for the Phase 90 Steam services oracles (90-01, D-14, D-20).
 *
 * An oracle test drives the real TypeScript Steam services code (the keyring token store, the auth
 * trigger, the boot probe, and in later plans sign-in, redeem, refresh and the client setup) on an
 * isolated fake HOME and records what it did as a golden under
 * `src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/<family>/<case>.json`. The Rust owner
 * (90-02 onward) is later held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens from the TypeScript (write mode exists in the
 * TS oracle only, never from Rust), and the default mode compares against them, so a hand edit of a
 * golden fails the compare run. `deltas.json` is the one file the harness writes for a person:
 * `recordDelta` notes a deliberate Rust difference.
 *
 * Fixture layout, per family:
 *   golden/<family>/<case>.json     the case shape below
 *   golden/<family>/MANIFEST.json   `{ count, floor }`
 *   golden/<family>/deltas.json     case id -> a documented Rust-side difference (optional)
 *
 * Case shape (shared contract with the Rust loader in 90-02; change both or neither):
 *   { family, case, tag, platform, seed: { config, metadata, files },
 *     steps: [{ op, input, result, rust, keyring, emits, outcomes, config, atMs }] }
 * `atMs` is relative to `PINNED_NOW_MS`. Secrets are synthetic (`fake-refresh-token-0001`,
 * `fake-password-0001`, `AAAAA-BBBBB-CCCCC`), never real.
 *
 * Every case runs on a fresh `createFakeHomeProfile()` (D-20), with `TZ=UTC` and `Date` pinned at
 * `PINNED_NOW_MS`. Time moves only when the case calls `advance`. The platform is macOS on every host
 * unless a case says otherwise. The Rust side (`requestRustInvoke`) is scripted per case and an
 * unscripted channel rejects by name; the `keyring_*` channels are recorded as `keyring` entries with
 * the pinned-clock time, every other channel as a `rust` entry. Nothing is mocked at module level and
 * the harness spawns nothing (platform injection goes through `jest.replaceProperty`, as the 89
 * harness does).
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
import { dirname, join } from 'path'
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
import { createTestSignInProbe } from 'backend/testUtils/testSignInProbe'
import type { RequestRustInvoke } from 'backend/host'
import type { SignInProbeServices } from 'backend/services/types'

export type SteamSvcGoldenMode = 'write' | 'compare'

/** The instant every Steam services oracle case treats as "now": the same instant as the 89 harness. */
export const PINNED_NOW_MS = Date.UTC(2026, 10, 29, 12, 0, 0)

/** The repo root. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** Where every Phase 90 golden family lives. */
export const GOLDEN_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-steamsvc',
  'tests',
  'fixtures',
  'golden'
)

/**
 * The 90-CONTEXT D-12 gate item a case localises (D-03), or `none`.
 *
 * @public consumed by every Phase 90 oracle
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

/** `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens, anything else compares. */
export function steamSvcGoldenMode(): SteamSvcGoldenMode {
  return process.env.GAMELIB_WRITE_STEAMSVC_GOLDEN === '1' ? 'write' : 'compare'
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
// The profile
// ---------------------------------------------------------------------------------------------

/**
 * One request the code under test made across a boundary the case records, as a golden step's
 * `rust` list holds it. `leg` is `backfill` for the TS step that runs after a Rust refresh returns.
 *
 * @public the shape of a golden step's `rust`
 */
export interface RecordedRust {
  channel: string
  args: unknown[]
  reply?: unknown
  reject?: string
  leg: 'main' | 'backfill'
}

/**
 * One keyring call, with the pinned-clock time it was issued at. For `set`, `value` is the secret
 * written; for the other ops `reply` carries the answer (a read's secret is only ever synthetic).
 *
 * @public the shape of a golden step's `keyring`
 */
export interface RecordedKeyring {
  op: 'get' | 'set' | 'delete' | 'available'
  slot: unknown
  value?: unknown
  atMs: number
  reply?: unknown
  reject?: string
}

/** @public the shape of a golden step's `emits` */
export interface RecordedEmit {
  channel: string
  args: unknown[]
}

/** @public the shape of a golden step's `outcomes` */
export interface RecordedOutcome {
  call: string
  args: unknown[]
}

/** A scripted reply: a value, or a function of the request args (it may throw or return a promise). */
export type RustScript = unknown

type OraclePlatform = 'darwin' | 'linux' | 'win32'

export interface SteamSvcOracleOptions {
  /** The host the case runs as. Default `darwin`, on every machine. */
  platform?: OraclePlatform
}

export interface SteamSvcOracleProfile {
  /** The isolated fake HOME and its disposer (the eight home variables all point inside it). */
  readonly fake: FakeHomeProfile
  readonly home: string
  /** `<appData>/GameLib`: where the store files live (`steam_store/config.json`). */
  readonly userData: string
  readonly platform: OraclePlatform
  /** A clock pinned at `PINNED_NOW_MS`; time moves only through `advance`. */
  readonly clock: FakeClock
  readonly nowMs: number
  /** The real store families over this profile's root (built lazily on first read). */
  readonly stores: ReturnType<typeof createTestStores>
  /** The scripted Rust seam: records, and rejects an unscripted channel by name. */
  readonly requestRustInvoke: RequestRustInvoke
  /** `sendFrontendMessage` calls since the last `takeRecorded`. */
  readonly emits: RecordedEmit[]
  /** Non-keyring Rust requests since the last `takeRecorded`. */
  readonly rust: RecordedRust[]
  /** Keyring calls since the last `takeRecorded`. */
  readonly keyring: RecordedKeyring[]
  /** Sign-in outcome calls since the last `takeRecorded`. */
  readonly outcomes: RecordedOutcome[]
  /** A sign-in owner whose outcome calls are recorded into `outcomes`. */
  readonly signIn: Pick<SignInProbeServices, 'epochs' | 'outcomes'>
  /** `Date.now()` relative to `PINNED_NOW_MS`. */
  atMs(): number
  /** Scripts the reply of one Rust channel (a value, or a function of the request args). */
  scriptRust(channel: string, reply: RustScript): void
  /** Moves the date and the clock forward, and nothing else. */
  advance(ms: number): void
  /** Records an outcome call a case drove directly (a call the profile has no wrapper for). */
  recordOutcome(call: string, ...args: unknown[]): void
  /** Returns what was recorded since the last call and starts a new recording. */
  takeRecorded(leg?: 'main' | 'backfill'): {
    emits: RecordedEmit[]
    rust: RecordedRust[]
    keyring: RecordedKeyring[]
    outcomes: RecordedOutcome[]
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

const KEYRING_OPS = {
  keyring_get: 'get',
  keyring_set: 'set',
  keyring_delete: 'delete',
  keyring_available: 'available'
} as const

function applyPlatform(platform: OraclePlatform): () => void {
  const replaced = [
    jest.replaceProperty(environment, 'isMac', platform === 'darwin'),
    jest.replaceProperty(environment, 'isLinux', platform === 'linux'),
    jest.replaceProperty(environment, 'isWindows', platform === 'win32')
  ]
  return () => {
    for (const r of replaced) r.restore()
  }
}

const OUTCOME_CALLS = [
  'noteSignInSucceeded',
  'noteSignedOut',
  'record',
  'publish'
] as const

/**
 * Runs `fn` over a fresh fake HOME profile (one per case, never reused) with `TZ=UTC`, `Date` pinned
 * and the platform injected, and disposes it afterwards, whatever `fn` did.
 *
 * @public consumed by every Phase 90 oracle
 */
export async function withSteamSvcOracleProfile<T>(
  fn: (profile: SteamSvcOracleProfile) => Promise<T> | T,
  options: SteamSvcOracleOptions = {}
): Promise<T> {
  return withUtc(async () => {
    const fake = createFakeHomeProfile({ prefix: 'gamelib-steamsvc-oracle-' })
    const restoreDate = pinDate(PINNED_NOW_MS)
    const platform = options.platform ?? 'darwin'
    const restorePlatform = applyPlatform(platform)
    try {
      const home = fake.root
      const userData = join(home, 'Library', 'Application Support', 'GameLib')
      mkdirSync(userData, { recursive: true })

      const emits: RecordedEmit[] = []
      const rust: RecordedRust[] = []
      const keyring: RecordedKeyring[] = []
      const outcomes: RecordedOutcome[] = []
      const scripts = new Map<string, unknown>()

      const clock = createFakeClock(PINNED_NOW_MS)
      const root = createTestStoreRoot(userData)
      const stores = createTestStores({}, root)
      const atMs = (): number => Date.now() - PINNED_NOW_MS

      const requestRustInvoke = ((channel: string, args: unknown[]) => {
        const copy = plain(args) as unknown[]
        const op = (KEYRING_OPS as Record<string, RecordedKeyring['op']>)[
          channel
        ]
        let settle: (result: { reply: unknown } | { reject: string }) => void
        if (op !== undefined) {
          const entry: RecordedKeyring = {
            op,
            slot: op === 'set' ? copy[1] : copy[0],
            ...(op === 'set' ? { value: copy[0] } : {}),
            atMs: atMs()
          }
          keyring.push(entry)
          settle = (result) => {
            if ('reply' in result) entry.reply = plain(result.reply)
            else entry.reject = result.reject
          }
        } else {
          const entry: RecordedRust = { channel, args: copy, leg: 'main' }
          rust.push(entry)
          settle = (result) => {
            if ('reply' in result) entry.reply = plain(result.reply)
            else entry.reject = result.reject
          }
        }
        if (!scripts.has(channel)) {
          const message = `unscripted rust channel: ${channel}`
          settle({ reject: message })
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
          settle({ reject: messageOf(error) })
          return Promise.reject(
            error instanceof Error ? error : new Error(messageOf(error))
          )
        }
        return Promise.resolve(produced).then(
          (reply) => {
            settle({ reply })
            return reply
          },
          (error: unknown) => {
            settle({ reject: messageOf(error) })
            throw error
          }
        )
      }) as unknown as RequestRustInvoke

      let signInBase: ReturnType<typeof createTestSignInProbe> | undefined
      const recordOutcome = (call: string, ...args: unknown[]): void => {
        outcomes.push({ call, args: plain(args) as unknown[] })
      }

      const profile: SteamSvcOracleProfile = {
        fake,
        home,
        userData,
        platform,
        clock,
        nowMs: PINNED_NOW_MS,
        stores,
        requestRustInvoke,
        emits,
        rust,
        keyring,
        outcomes,
        get signIn() {
          if (!signInBase) {
            signInBase = createTestSignInProbe()
            const wrapped = signInBase.outcomes as unknown as Record<
              string,
              (...a: unknown[]) => unknown
            >
            for (const call of OUTCOME_CALLS) {
              const inner = wrapped[call] as (...a: unknown[]) => unknown
              wrapped[call] = (...a: unknown[]) => {
                recordOutcome(call, ...a)
                return inner(...a)
              }
            }
          }
          return { epochs: signInBase.epochs, outcomes: signInBase.outcomes }
        },
        atMs,
        scriptRust: (channel, reply) => {
          scripts.set(channel, reply)
        },
        advance: (ms) => {
          clock.advance(ms)
          jest.setSystemTime(Date.now() + ms)
        },
        recordOutcome,
        takeRecorded: (leg = 'main') => {
          const taken = rust.splice(0)
          for (const entry of taken) entry.leg = leg
          return {
            emits: emits.splice(0),
            rust: taken,
            keyring: keyring.splice(0),
            outcomes: outcomes.splice(0)
          }
        }
      }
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
 * string inside `value`, so a golden never carries a path of the machine that recorded it (T-90-01).
 *
 * @public consumed by every Phase 90 oracle
 */
export function normalisePaths<T>(value: T, home: string): T {
  return JSON.parse(rewriteHome(JSON.stringify(value), home)) as T
}

/**
 * The parsed `steam_store/config.json` under `userData`, or null when the file does not exist.
 *
 * @public consumed by every Phase 90 oracle
 */
export function snapshotSteamConfig(userData: string): unknown {
  const file = join(userData, 'steam_store', 'config.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as unknown
}

/**
 * Seeds `steam_store/config.json` through the real store layer (so the seed bytes are the ones the
 * store writes, not hand-typed ones) and returns the parsed view the golden's `seed.config` holds.
 */
export function seedSteamConfig(
  profile: SteamSvcOracleProfile,
  values: Record<string, unknown>
): unknown {
  const store = profile.stores.steam.configStore as unknown as {
    set(key: string, value: unknown): void
  }
  for (const [key, value] of Object.entries(values)) store.set(key, value)
  return normalisePaths(snapshotSteamConfig(profile.userData), profile.home)
}

/** One recorded step of a golden case. */
export interface GoldenStep {
  op: string
  input: unknown
  result: unknown
  rust: RecordedRust[]
  keyring: RecordedKeyring[]
  emits: RecordedEmit[]
  outcomes: RecordedOutcome[]
  config: unknown
  atMs: number
}

/** The case file shape (see the header). */
export interface GoldenCase {
  family: string
  case: string
  tag: GateTag
  platform: OraclePlatform
  seed: {
    config: unknown
    metadata: unknown
    files: Record<string, string>
  }
  steps: GoldenStep[]
}

/**
 * Closes a step: takes what the profile recorded since the last step, snapshots the config and the
 * time, and normalises paths. Key order is the contract's.
 */
export function recordStep(
  profile: SteamSvcOracleProfile,
  op: string,
  input: unknown,
  result: unknown,
  leg: 'main' | 'backfill' = 'main'
): GoldenStep {
  const taken = profile.takeRecorded(leg)
  return normalisePaths(
    {
      op,
      input: plain(input),
      result: plain(result),
      rust: taken.rust,
      keyring: taken.keyring,
      emits: taken.emits,
      outcomes: taken.outcomes,
      config: snapshotSteamConfig(profile.userData),
      atMs: profile.atMs()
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
 * @public consumed by every Phase 90 oracle
 */
export function writeOrCompareGolden(
  family: string,
  caseId: string,
  value: unknown,
  mode: SteamSvcGoldenMode = steamSvcGoldenMode(),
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
      `${family}/${caseId}: golden is missing, record it with GAMELIB_WRITE_STEAMSVC_GOLDEN=1`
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
 * @public consumed by every Phase 90 oracle
 */
export function syncManifest(
  family: string,
  caseIds: readonly string[],
  defaultFloor: number,
  mode: SteamSvcGoldenMode = steamSvcGoldenMode(),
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
 * @public consumed by every Phase 90 oracle
 */
export function assertManifest(
  family: string,
  caseIds: readonly string[],
  minFloor: number,
  mode: SteamSvcGoldenMode = steamSvcGoldenMode(),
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
 * @public consumed by every Phase 90 oracle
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
  mode: SteamSvcGoldenMode = steamSvcGoldenMode(),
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
