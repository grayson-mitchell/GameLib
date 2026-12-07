/**
 * The harness for the Phase 89 Steam library oracles (89-01, D-17, D-22, D-25).
 *
 * An oracle test drives the real TypeScript Steam library code on an isolated fake HOME and records
 * what it did as a golden under
 * `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/<slice>/<case>.json`. The Rust owner
 * (89-07 onward) is later held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens from the TypeScript (write mode exists in the
 * TS oracle only), and the default mode compares against them, so a hand edit of a golden fails the
 * compare run. `deltas.json` is the one file the harness writes for a person: `recordDelta` notes a
 * deliberate Rust difference (D-20).
 *
 * Fixture layout, per slice:
 *   golden/<slice>/<case>.json     `{ tag, seed, steps: [{ input, entryAfter, emits, reply, rust, files, fileSha256 }] }`
 *   golden/<slice>/cases.json      the case list the oracle test replays in compare mode (optional)
 *   golden/<slice>/MANIFEST.json   `{ count, floor }`
 *   golden/<slice>/deltas.json     case id -> a documented Rust-side difference (optional)
 *
 * Every case runs on a fresh `createFakeHomeProfile()` (D-22), with `TZ=UTC` and `Date` pinned at
 * `PINNED_NOW_MS`, over a real `StoreRoot` rooted at the profile's `userData`: the in-process disk
 * sink (`testUtils/diskStoreSink.ts`) is the shell's one writer in miniature, so the file bytes a
 * step records are the ones the TS store layer produces. The platform is macOS on every host unless
 * a case says otherwise, so a recorded path or platform string is the same wherever the golden is
 * compared. The Rust side (`requestRustInvoke`) is scripted per case and an unscripted channel
 * rejects by name; nothing is mocked at module level and the harness spawns nothing.
 *
 * Shared by every golden family of Phase 89 (poll events 89-01, the library and sync families
 * 89-04 to 89-06).
 */
import { createHash } from 'crypto'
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
import type { AppSettings } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import * as environment from 'backend/constants/environment'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeClock, type FakeClock } from 'backend/testUtils/fakeClock'
import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from 'backend/testUtils/fakeHomeProfile'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import type { ManagerDeps } from 'backend/services/types'
import CacheStore from 'backend/cache'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import type { StoreFrame } from 'backend/stores/storeFrames'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'

export type SteamLibGoldenMode = 'write' | 'compare'

/** The instant every Steam library oracle case treats as "now": the clock and the pinned `Date`. */
export const PINNED_NOW_MS = Date.UTC(2026, 10, 29, 12, 0, 0)

/** The repo root. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** Where every Phase 89 golden family lives. */
const GOLDEN_ROOT = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-steamlib',
  'tests',
  'fixtures',
  'golden'
)

/**
 * The 90-CONTEXT D-12 gate item a case localises (D-14), or `none`.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export const GATE_TAGS = [
  'refresh-during-install',
  'update-badge',
  'crash-boot-reconcile',
  'mac-steam-managed',
  'none'
] as const

/** `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens, anything else compares. */
function steamLibGoldenMode(): SteamLibGoldenMode {
  return process.env.GAMELIB_WRITE_STEAMLIB_GOLDEN === '1' ? 'write' : 'compare'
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
 * One call the code under test made across a boundary the case records.
 *
 * @public the shape of a golden step's `emits` (this plan's contract names it)
 */
export interface RecordedEmit {
  channel: string
  args: unknown[]
}

/**
 * One scripted Rust request: the channel, its args and the reply the case scripted.
 *
 * @public the shape of a golden step's `rust` (this plan's contract names it)
 */
export interface RecordedRustCall {
  channel: string
  args: unknown[]
  reply: unknown
}

/**
 * One store write a case made, in order: which store, the op and the key. The value is left out (the
 * file bytes a step records say what was written); this says how many writes there were and where.
 *
 * @public the shape of a golden step's `storeWrites` (89-04 contract)
 */
export interface RecordedStoreWrite {
  store: string
  op: string
  key?: string
}

type RustScript = (args: unknown[]) => unknown

type OraclePlatform = 'darwin' | 'linux' | 'win32'

export interface SteamLibOracleOptions {
  /** The host the case runs as. Default `darwin`, on every machine. */
  platform?: OraclePlatform
  /** The global settings `deps.config.getSettings()` answers. Default: none set. */
  settings?: Partial<AppSettings>
}

/**
 * What a case runs over.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export interface SteamLibOracleProfile {
  /** The isolated fake HOME and its disposer (the eight home variables all point inside it). */
  readonly fake: FakeHomeProfile
  readonly home: string
  /** `<appData>/GameLib`: where the store files live (`store_cache/`). */
  readonly userData: string
  /** A clock pinned at `PINNED_NOW_MS`; time moves only when the case advances it. */
  readonly clock: FakeClock
  readonly nowMs: number
  /** The manager deps over the real store families on this profile's root. */
  readonly deps: ManagerDeps
  /** `sendFrontendMessage` and dialog calls since the last `takeRecorded`, in order. */
  readonly emits: RecordedEmit[]
  /** Rust requests since the last `takeRecorded`, in order. */
  readonly rust: RecordedRustCall[]
  /** Store frames (set, delete, clear, replace; never flush) since the last `takeRecorded`. */
  readonly storeWrites: RecordedStoreWrite[]
  /** Scripts the reply of one Rust channel (a value, or a function of the request args). */
  scriptRust(channel: string, reply: unknown): void
  /** Returns what was recorded since the last call and starts a new recording. */
  takeRecorded(): {
    emits: RecordedEmit[]
    rust: RecordedRustCall[]
    storeWrites: RecordedStoreWrite[]
  }
}

function storeWritesOf(frames: readonly StoreFrame[]): RecordedStoreWrite[] {
  return frames
    .filter((f) => f.op !== 'flush')
    .map((f) => ({
      store: f.store,
      op: f.op,
      ...(f.key !== undefined ? { key: f.key } : {})
    }))
}

/** Plain, JSON-safe copy of a value; `undefined` becomes `null`. */
function plain(value: unknown): unknown {
  return value === undefined
    ? null
    : (JSON.parse(JSON.stringify(value)) as unknown)
}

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

/**
 * Runs `fn` over a fresh fake HOME profile (one per case, never reused) with `TZ=UTC`, `Date` pinned
 * and the platform injected, and disposes it afterwards, whatever `fn` did.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export async function withSteamLibOracleProfile<T>(
  fn: (profile: SteamLibOracleProfile) => Promise<T> | T,
  options: SteamLibOracleOptions = {}
): Promise<T> {
  return withUtc(async () => {
    const fake = createFakeHomeProfile({ prefix: 'gamelib-steamlib-oracle-' })
    const restoreDate = pinDate(PINNED_NOW_MS)
    const restorePlatform = applyPlatform(options.platform ?? 'darwin')
    try {
      const home = fake.root
      const userData = join(home, 'Library', 'Application Support', 'GameLib')
      mkdirSync(userData, { recursive: true })

      const emits: RecordedEmit[] = []
      const rust: RecordedRustCall[] = []
      const scripts = new Map<string, unknown>()

      const clock = createFakeClock(PINNED_NOW_MS)
      const frames: StoreFrame[] = []
      const root = createTestStoreRoot(userData, { recordFrames: frames })
      const stores = createTestStores({}, root)

      const requestRustInvoke = ((channel: string, args: unknown[]) => {
        const copy = plain(args) as unknown[]
        if (!scripts.has(channel)) {
          rust.push({ channel, args: copy, reply: { unscripted: true } })
          return Promise.reject(
            new Error(`unscripted rust channel: ${channel}`)
          )
        }
        const script = scripts.get(channel)
        const reply =
          typeof script === 'function' ? (script as RustScript)(args) : script
        rust.push({ channel, args: copy, reply: plain(reply) })
        return Promise.resolve(reply)
      }) as unknown as ManagerDeps['requestRustInvoke']

      const sendFrontendMessage = ((channel: string, ...args: unknown[]) => {
        emits.push({ channel, args: plain(args) as unknown[] })
        return true
      }) as unknown as ManagerDeps['sendFrontendMessage']

      // A dialog is recorded as an event and never shown; the answer is the safe decline.
      const dialogs = {
        showMessageBox: (options: unknown) => {
          emits.push({
            channel: 'dialog:showMessageBox',
            args: [plain(options)]
          })
          return Promise.resolve({ response: 1, checkboxChecked: false })
        }
      } as unknown as ManagerDeps['dialogs']

      // The seed writes the two store files the TS stack no longer registers (89-20) on this root.
      const deps: ManagerDeps = {
        ...createTestManagerDeps({
          stores,
          clock,
          config: createTestGlobalConfig(options.settings),
          steamSession: createTestSteamSession(),
          sendFrontendMessage,
          requestRustInvoke,
          dialogs
        }),
        storeRoot: root
      }

      return await fn({
        fake,
        home,
        userData,
        clock,
        nowMs: PINNED_NOW_MS,
        deps,
        emits,
        rust,
        get storeWrites() {
          return storeWritesOf(frames)
        },
        scriptRust: (channel, reply) => {
          scripts.set(channel, reply)
        },
        takeRecorded: () => {
          return {
            emits: emits.splice(0),
            rust: rust.splice(0),
            storeWrites: storeWritesOf(frames.splice(0))
          }
        }
      })
    } finally {
      restorePlatform()
      restoreDate()
      fake.dispose()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// Seeds and snapshots
// ---------------------------------------------------------------------------------------------

/** What a case starts from. Plain data, so the golden's `seed` can rebuild the case in Rust. */
export interface SteamLibSeed {
  /** The library the in-memory Map and `store_cache/steam_library.json` start with. */
  library: SteamGameInfo[]
  /** `steam_metadata` entries by appId. */
  metadata?: Record<string, SteamMetadataCacheEntry>
  /** `steam_sync.syncedAt`, when the case starts from a synced library. */
  syncedAt?: number
  /** `steam_pending_adoption` records by appId (shape: `PendingAdoptionRecord`). */
  pendingAdoption?: Record<string, unknown>
}

/**
 * Sets the library mirror (through the test handle: the mirror has no writer of its own since 89-20) and writes the seed
 * stores, so the seed files are the bytes the store layer writes, not hand-typed ones. The TS registrations of
 * `steam_library` and `steam_sync` are deleted (D-28: Rust owns both files), so the two are written here through
 * stores built for the seed alone, on the store rows that stay in the store table.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function seedSteamLibraryState(
  deps: ManagerDeps,
  seed: SteamLibSeed
): void {
  const { steamMetadataStore } = deps.stores.steam
  const { storeRoot } = deps
  if (!storeRoot)
    throw new Error('seedSteamLibraryState: deps carry no store root')
  const library = steamLibraryTestHandle(deps.steamSession.libraryState)
  library.clear()
  for (const entry of seed.library) library.set(entry.app_name, entry)
  const libraryFile = new CacheStore<SteamGameInfo[], 'games'>(
    'steam_library',
    null,
    { root: storeRoot, kind: 'user-state' }
  )
  libraryFile.set('games', seed.library)
  for (const [appId, entry] of Object.entries(seed.metadata ?? {})) {
    steamMetadataStore.set(appId, entry)
  }
  if (seed.syncedAt !== undefined) {
    const syncFile = new CacheStore<number, 'syncedAt'>('steam_sync', null, {
      root: storeRoot,
      kind: 'cache'
    })
    syncFile.set('syncedAt', seed.syncedAt)
  }
  // 90.2-25: the TS registration of `steam_pending_adoption` is deleted (Rust owns the adoption watch list), so the
  // records are written through a store built for the seed alone, on the row that stays in the store table.
  const pending = Object.entries(seed.pendingAdoption ?? {})
  if (pending.length > 0) {
    const pendingFile = new CacheStore<unknown>(
      'steam_pending_adoption',
      null,
      { root: storeRoot, kind: 'user-state' }
    )
    for (const [appId, record] of pending) pendingFile.set(appId, record)
  }
}

/**
 * The three files the Steam library flows write, relative to `<userData>/store_cache/`.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export const STEAMLIB_FILES = {
  steam_library: 'steam_library.json',
  steam_sync: 'steam_sync.json',
  steam_metadata: 'steam_metadata.json'
} as const
export type SteamLibFileKey = keyof typeof STEAMLIB_FILES

/**
 * The exact text of `store_cache/steam_library.json`, `steam_sync.json` and `steam_metadata.json`
 * under `userData`; a file that does not exist is `null`.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function snapshotSteamLibFiles(
  userData: string
): Record<SteamLibFileKey, string | null> {
  const out = {} as Record<SteamLibFileKey, string | null>
  for (const [key, name] of Object.entries(STEAMLIB_FILES)) {
    const file = join(userData, 'store_cache', name)
    out[key as SteamLibFileKey] = existsSync(file)
      ? readFileSync(file, 'utf8')
      : null
  }
  return out
}

/**
 * A snapshot as a step records it: `files` holds each file parsed (so a diff reads), `fileSha256`
 * the digest of the exact bytes (so a tab or a key order cannot slip past the parse).
 *
 * When `home` is given, the profile root (and its real path) is rewritten to `<HOME>` in the text
 * before it is parsed and hashed, so a file that carries a profile path (an install path) digests the
 * same on every machine and every run. The digest is then of the exact bytes with that one rewrite.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function recordFiles(
  userData: string,
  home?: string
): {
  files: Record<SteamLibFileKey, unknown>
  fileSha256: Record<SteamLibFileKey, string | null>
} {
  const snapshot = snapshotSteamLibFiles(userData)
  const files = {} as Record<SteamLibFileKey, unknown>
  const fileSha256 = {} as Record<SteamLibFileKey, string | null>
  for (const key of Object.keys(STEAMLIB_FILES) as SteamLibFileKey[]) {
    const raw = snapshot[key]
    const text =
      raw === null || home === undefined ? raw : rewriteHome(raw, home)
    files[key] = text === null ? null : (JSON.parse(text) as unknown)
    fileSha256[key] =
      text === null ? null : createHash('sha256').update(text).digest('hex')
  }
  return { files, fileSha256 }
}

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
 * string inside `value`, so a golden never carries a path of the machine that recorded it (T-89-01).
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function normalisePaths<T>(value: T, home: string): T {
  return JSON.parse(rewriteHome(JSON.stringify(value), home)) as T
}

// ---------------------------------------------------------------------------------------------
// Goldens
// ---------------------------------------------------------------------------------------------

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

const goldenDir = (slice: string, root: string): string => join(root, slice)

/** Files in a slice folder that are not cases. */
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
 * Write mode: writes `<slice>/<caseId>.json` from `value`. Compare mode: asserts the committed file
 * holds exactly the same text, so a hand edit of a golden (or a change in the TypeScript) fails.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function writeOrCompareGolden(
  slice: string,
  caseId: string,
  value: unknown,
  mode: SteamLibGoldenMode = steamLibGoldenMode(),
  root: string = GOLDEN_ROOT
): void {
  assertCaseId(caseId)
  const file = join(goldenDir(slice, root), `${caseId}.json`)
  const text = json(value)
  if (mode === 'write') {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
    return
  }
  if (!existsSync(file)) {
    throw new Error(
      `${slice}/${caseId}: golden is missing, record it with GAMELIB_WRITE_STEAMLIB_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(file, 'utf8'))
}

interface Manifest {
  count: number
  floor: number
  [extra: string]: unknown
}

function readManifest(slice: string, root: string): Manifest | null {
  const file = join(goldenDir(slice, root), 'MANIFEST.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as Manifest
}

/** The golden case ids on disk for `slice`, sorted (MANIFEST, deltas and cases excluded). */
function committedCaseIds(slice: string, root: string): string[] {
  const dir = goldenDir(slice, root)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))
    .filter((id) => !RESERVED.has(id))
    .sort()
}

/**
 * Write mode: records `{ count, floor }` for the slice and removes goldens no case produces any
 * more. The floor is the one already committed (never lowered by a rewrite) or `defaultFloor`.
 * Compare mode does nothing. `caseIds` includes the retired cases, whose goldens are kept.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function syncManifest(
  slice: string,
  caseIds: readonly string[],
  defaultFloor: number,
  mode: SteamLibGoldenMode = steamLibGoldenMode(),
  root: string = GOLDEN_ROOT
): void {
  if (mode !== 'write') return
  const existing = readManifest(slice, root)
  const manifest: Manifest = {
    count: caseIds.length,
    floor: Math.max(existing?.floor ?? 0, defaultFloor)
  }
  mkdirSync(goldenDir(slice, root), { recursive: true })
  writeFileSync(join(goldenDir(slice, root), 'MANIFEST.json'), json(manifest))
  const keep = new Set(caseIds)
  for (const id of committedCaseIds(slice, root)) {
    if (!keep.has(id)) rmSync(join(goldenDir(slice, root), `${id}.json`))
  }
}

/**
 * The vacuous-pass guard (82 D-05): the case list is at or above the floor the test itself carries
 * (`minFloor`, so lowering the JSON alone cannot weaken it), the committed MANIFEST agrees with it
 * (`count` equals the cases, `floor` is not below `minFloor`), and the slice folder holds exactly one
 * golden per case. Compare mode only for the on-disk checks.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function assertManifest(
  slice: string,
  caseIds: readonly string[],
  minFloor: number,
  mode: SteamLibGoldenMode = steamLibGoldenMode(),
  root: string = GOLDEN_ROOT
): Manifest | null {
  assertAtOrAboveFloor(`${slice} oracle cases`, caseIds.length, minFloor)
  if (mode !== 'compare') return null
  const manifest = readManifest(slice, root)
  if (!manifest) throw new Error(`${slice}: MANIFEST.json is missing`)
  assertAtOrAboveFloor(
    `${slice} oracle manifest floor`,
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(caseIds.length)
  assertAtOrAboveFloor(`${slice} oracle cases`, caseIds.length, manifest.floor)
  expect(new Set(caseIds).size).toBe(caseIds.length)
  // A case-insensitive disk (Windows, default macOS) would fold two such goldens into one file.
  expect(new Set(caseIds.map((id) => id.toLowerCase())).size).toBe(
    caseIds.length
  )
  expect(committedCaseIds(slice, root)).toEqual([...caseIds].sort())
  return manifest
}

/**
 * Test-only: an empty case list must fail the floor guard. Each oracle test calls it.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function expectEmptyCasesToFail(slice: string, minFloor: number): void {
  expect(() => assertManifest(slice, [], minFloor, 'compare')).toThrow(
    /below the floor/
  )
}

/**
 * Notes a deliberate difference the Rust owner will have from the TypeScript for one case (D-20) in
 * `<slice>/deltas.json`, keeping the file sorted. The only golden file written by hand-driven code;
 * the reason is mandatory.
 *
 * @public consumed by the Steam library oracles from 89-04 on (this plan's contract names it)
 */
export function recordDelta(
  slice: string,
  caseId: string,
  reason: string,
  root: string = GOLDEN_ROOT
): void {
  assertCaseId(caseId)
  if (reason.trim().length === 0) {
    throw new Error(`recordDelta ${slice}/${caseId}: a delta needs a reason`)
  }
  const file = join(goldenDir(slice, root), 'deltas.json')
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
 * The cutover plans (89-15 to 89-19) retire a case once the TS it drives is converted or deleted.
 * `retiredCases` is the one place that says so: it returns the set of retired case ids, and in
 * compare mode asserts that each retired case's golden file is still committed (the manifest and the
 * Rust replay keep it). The oracle test skips the TS run of every case in the returned set.
 *
 * @public consumed by the cutover plans 89-15 to 89-19 (this plan's contract names it)
 */
export function retiredCases(
  slice: string,
  names: readonly string[],
  mode: SteamLibGoldenMode = steamLibGoldenMode(),
  root: string = GOLDEN_ROOT
): ReadonlySet<string> {
  for (const name of names) assertCaseId(name)
  if (mode === 'compare') {
    for (const name of names) {
      const file = join(goldenDir(slice, root), `${name}.json`)
      if (!existsSync(file)) {
        throw new Error(
          `${slice}/${name}: a retired case must keep its golden file, ${file} is missing`
        )
      }
    }
  }
  return new Set(names)
}
