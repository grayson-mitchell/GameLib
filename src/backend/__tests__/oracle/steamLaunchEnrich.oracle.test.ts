/**
 * The Steam metadata enrichment oracle (Phase 90.2, D-14): the golden/enrich family, recorded from the TypeScript
 * before the Rust port of metadata and platform capture (90.2-09).
 *
 * Drives the real `fetchMetadataIfNeeded` (`gameMetadata.ts`) and `ensurePlatformsCaptured` (`gameEligibility.ts`) on a
 * real `SteamGame` over an isolated fake HOME, with the real per-boot library state (the `pendingFetches` single
 * flight, the 5-slot cap and its waiter queue) and the real platform-capture lock (`createPlatformCaptureQueue`). The
 * Rust side is scripted: `steamcm_store_enrich` answers the case's store reply (or holds it, so concurrency is visible
 * as calls with no `reply` yet), `steamlib_apply_enrichment` answers the owner's `{ rev, entry }`, and
 * `steamlib_mac_arch` answers as the owner's `seed_known_fix` does (gamelib-steamlib `mac_arch.rs`).
 *
 * Ops:
 *  - `fetch`: one `fetchMetadataIfNeeded(game, current)`;
 *  - `fetch-concurrent`: several fetches started in the same turn, their store replies held;
 *  - `release`: lets held store replies land (the first `n`, or all) and settles;
 *  - `fetch-under-held-lock`: a fetch while another capture section holds the platform-capture lock;
 *  - `capture`: one `ensurePlatformsCaptured(game)`;
 *  - `capture-with-fetch-in-flight`: `ensurePlatformsCaptured` while a render's fetch is already in flight, its store
 *    reply landing `landsAtMs` after the op starts (or never), with the 100 ms poll driven from the pinned clock so
 *    the 15 s bound (`METADATA_FETCH_TIMEOUT_MS`) is recorded at exact milliseconds.
 *
 * Every step's `result` is `{ answer, metadata, pendingFetches }` plus what the op adds: the `steam_metadata` entries
 * of the case's appIds after the op and the appIds still in flight. Rejected store replies are thrown inside the
 * script when the call is made (a thunk), never built ahead, so a filtered run cannot crash the worker.
 *
 * Tag `none` (no D-12 gate item). `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares. Quirks are
 * recorded as the TS behaves (D-18) and listed in 90.2-04-SUMMARY.md.
 */
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import { fetchMetadataIfNeeded } from 'backend/storeManagers/steam/gameMetadata'
import { ensurePlatformsCaptured } from 'backend/storeManagers/steam/gameEligibility'
import { createPlatformCaptureQueue } from 'backend/storeManagers/steam/platformCapture'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamGameInfo } from 'common/types/steam'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamLaunchGoldenMode,
  syncManifest,
  withSteamLaunchOracleProfile,
  writeOrCompareGolden,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'enrich'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const ENRICH_FLOOR = 25

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds and titles only, T-90.2-09)
// ---------------------------------------------------------------------------------------------

const APP = '900300'
/** Six appIds for the slot cap. */
const SIX = ['900301', '900302', '900303', '900304', '900305', '900306']
/** An appId outside u32 that `NUMERIC_APP_ID` still admits. */
const OVER_U32 = '4294967296'

const STEAM_ROOT = 'Library/Application Support/Steam'
const LOCAL_FIXES = 'Library/Application Support/GameLib/fixes/local'

/** A library entry, a valid `steamGameInfoSchema`. */
function libraryEntry(appId: string): SteamGameInfo {
  return {
    app_name: appId,
    art_cover: `https://oracle.invalid/${appId}/header.jpg`,
    art_square: '',
    install: {},
    is_installed: false,
    title: `Oracle Game ${appId}`,
    canRunOffline: true,
    runner: 'steam'
  } as unknown as SteamGameInfo
}

/** The metadata entry an enrichment writes: art, requirements, the captured platforms. */
function enrichedEntry(appId: string): Record<string, unknown> {
  return {
    art_cover: `https://oracle.invalid/${appId}/library_600x900.jpg`,
    art_square: `https://oracle.invalid/${appId}/header.jpg`,
    extra: { reqs: [], about: { description: `About ${appId}` } },
    platformsCaptured: true,
    is_mac_native: true,
    is_windows_native: true,
    is_linux_native: false
  }
}

/** The enriched game the store answers with. */
function enrichedGame(appId: string): Record<string, unknown> {
  return {
    ...libraryEntry(appId),
    art_cover: `https://oracle.invalid/${appId}/library_600x900.jpg`,
    art_square: `https://oracle.invalid/${appId}/header.jpg`,
    description: `About ${appId}`,
    is_delisted: false
  }
}

/** An uncaptured metadata entry (art only, the platforms not read yet). */
const UNCAPTURED = {
  art_cover: '',
  art_square: '',
  extra: { reqs: [] },
  platformsCaptured: false
}

/** A local-layer tier-1 known fix. */
const knownFix = (
  appId: string,
  fix: Record<string, unknown>
): Record<string, string> => ({
  [`${LOCAL_FIXES}/${appId}-steam.json`]: `${JSON.stringify(fix)}\n`
})

// ---------------------------------------------------------------------------------------------
// The enrich world
// ---------------------------------------------------------------------------------------------

/** What `steamcm_store_enrich` answers. */
type StoreReply = 'enriched' | 'delisted' | 'noData' | 'error' | 'reject'

interface EnrichWorldOpts {
  /** The appIds in the library mirror (default `[APP]`). */
  library?: string[]
  /** The `steam_metadata` entries the case starts from. */
  metadata?: Record<string, Record<string, unknown>>
  /** Files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** What the store answers (default `enriched`). */
  store?: StoreReply
  /** Hold every store reply until a `release` (default false). */
  hold?: boolean
  /** How many store calls write the metadata entry before answering (a concurrent Refresh capture). */
  concurrentWrites?: number
  /** `steamlib_apply_enrichment` answers a reply that is not `{ rev, entry }`. */
  applyMalformed?: boolean
}

/** One held store reply. */
interface Held {
  appId: string
  land: () => void
}

interface EnrichWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
  held: Held[]
  /** The fetches started and not yet awaited. */
  inFlight: Array<Promise<unknown>>
  appIds: string[]
  opts: EnrichWorldOpts
}

/** The paths the code resolves, derived from roots inside the profile. */
function profilePaths(p: SteamLaunchOracleProfile) {
  const appData = join(p.home, 'Library', 'Application Support')
  return derivePaths({
    appData,
    configRoot: appData,
    home: p.home,
    userHome: p.home,
    flatpakHome: p.home,
    appRoot: join(p.home, 'GameLib.app', 'Contents', 'Resources'),
    assetDir: 'build',
    arch: 'arm64',
    tempDir: join(p.home, 'tmp')
  })
}

const metadataStoreOf = (p: SteamLaunchOracleProfile) =>
  p.stores.steam.steamMetadataStore as unknown as {
    get(key: string): Record<string, unknown> | undefined
    set(key: string, value: unknown): void
  }

function enrichWorld(
  p: SteamLaunchOracleProfile,
  opts: EnrichWorldOpts = {}
): EnrichWorld {
  const paths = profilePaths(p)
  const settings = { defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/')) }
  const store = metadataStoreOf(p)
  for (const [id, value] of Object.entries(opts.metadata ?? {})) {
    store.set(id, value)
  }
  // The store writes above are the seed, not a step's file change: the baseline starts after them.
  const files = seedFiles(p, opts.files ?? {})
  const libraryIds = opts.library ?? [APP]
  const libraryState = createTestSteamLibraryState(
    libraryIds.map((id) => [id, libraryEntry(id)] as [string, SteamGameInfo])
  )
  const steamSession = {
    ...createTestSteamSession(p.rustDeps),
    libraryState
  }
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession,
    steamLaunchRuntime: { platformCapture: createPlatformCaptureQueue() },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  return {
    deps,
    held: [],
    inFlight: [],
    appIds: [APP, ...SIX, OVER_U32],
    opts,
    seed: {
      config: {
        settings,
        paths: {
          userHome: paths.userHome,
          localFixesPath: paths.localFixesPath
        }
      },
      library: Object.fromEntries(
        libraryIds.map((id) => [id, libraryEntry(id)])
      ),
      metadata: opts.metadata ?? {},
      files,
      bridge: {
        store: opts.store ?? 'enriched',
        hold: opts.hold ?? false,
        concurrentWrites: opts.concurrentWrites ?? 0,
        applyMalformed: opts.applyMalformed ?? false
      }
    }
  }
}

/** The store reply for `appId`, built when the call is made. A rejection is thrown here, lazily. */
function storeReply(kind: StoreReply, appId: string): unknown {
  switch (kind) {
    case 'reject':
      throw new Error('oracle: steamcm_store_enrich rejected')
    case 'error':
      return { ok: false, kind: 'timeout' }
    case 'noData':
      return { ok: true, result: { kind: 'noData' } }
    case 'delisted':
      return {
        ok: true,
        result: {
          kind: 'delisted',
          entry: { ...enrichedEntry(appId), is_delisted: true },
          game: { ...enrichedGame(appId), is_delisted: true }
        }
      }
    default:
      return {
        ok: true,
        result: {
          kind: 'enriched',
          entry: enrichedEntry(appId),
          game: enrichedGame(appId)
        }
      }
  }
}

/** Scripts the store, the owner's apply and the owner's known-fix seed. */
function scriptWorld(p: SteamLaunchOracleProfile, w: EnrichWorld): void {
  const store = metadataStoreOf(p)
  let writesLeft = w.opts.concurrentWrites ?? 0
  let refreshes = 0
  p.scriptRust('steamcm_store_enrich', (args: unknown[]) => {
    const a = args[0] as { appId: string }
    if (writesLeft > 0) {
      writesLeft -= 1
      refreshes += 1
      // A Refresh's PICS capture writes the entry while the fetch is out.
      store.set(a.appId, {
        ...(store.get(a.appId) ?? {}),
        art_cover: `https://oracle.invalid/${a.appId}/refresh-${refreshes}.jpg`
      })
    }
    const kind = w.opts.store ?? 'enriched'
    if (!w.opts.hold) return storeReply(kind, a.appId)
    return new Promise((resolve, reject) => {
      w.held.push({
        appId: a.appId,
        land: () => {
          try {
            resolve(storeReply(kind, a.appId))
          } catch (error) {
            reject(error as Error)
          }
        }
      })
    })
  })
  let rev = 100
  p.scriptRust('steamlib_apply_enrichment', (args: unknown[]) => {
    if (w.opts.applyMalformed) return { ok: true }
    const a = args[0] as { game: unknown }
    return { rev: ++rev, entry: a.game }
  })
  // The owner's seed_known_fix: a hint seeds mac_arch '32' (source known-fix) unless already seeded; no hint retracts
  // an unverified seed. Answers the library entry.
  p.scriptRust('steamlib_mac_arch', (args: unknown[]) => {
    const a = args[0] as { appId: string; saysMac32?: boolean }
    const existing = store.get(a.appId)
    const entry = w.deps.steamSession.libraryState.library.get(a.appId) ?? null
    const seeded =
      existing?.mac_arch === '32' && existing?.mac_arch_source === 'known-fix'
    if (a.saysMac32 === true && !seeded) {
      store.set(a.appId, {
        ...(existing ?? { art_cover: '', art_square: '', extra: { reqs: [] } }),
        mac_arch: '32',
        mac_arch_source: 'known-fix'
      })
      return { rev: ++rev, entry: entry ? { ...entry, mac_arch: '32' } : null }
    }
    return { rev: ++rev, entry }
  })
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** Lets fire-and-forget sends and microtask chains land. */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 4; i++) await new Promise((r) => setImmediate(r))
}

/** An op's answer, or `{ error }` when it rejected. */
const answerOf = (op: Promise<unknown>): Promise<unknown> =>
  op.then(
    (value) => (value === undefined ? null : value),
    (error: unknown) => ({
      error: error instanceof Error ? error.message : String(error)
    })
  )

type StepFn = (
  p: SteamLaunchOracleProfile,
  w: EnrichWorld
) => Promise<GoldenStep>

/** The case's metadata entries now (null when absent) and the appIds in flight, sorted. */
function snapshot(p: SteamLaunchOracleProfile, w: EnrichWorld) {
  const store = metadataStoreOf(p)
  const metadata: Record<string, unknown> = {}
  for (const id of w.appIds) {
    const entry = store.get(id)
    if (entry !== undefined) metadata[id] = entry
  }
  return {
    metadata,
    pendingFetches: [...w.deps.steamSession.libraryState.pendingFetches].sort()
  }
}

async function closeStep(
  p: SteamLaunchOracleProfile,
  w: EnrichWorld,
  op: string,
  input: Record<string, unknown>,
  answer: unknown,
  extra: Record<string, unknown> = {}
): Promise<GoldenStep> {
  await settle()
  return recordStep(p, op, input, {
    answer,
    ...extra,
    ...snapshot(p, w)
  })
}

const gameOf = (w: EnrichWorld, appId: string) => new SteamGame(appId, w.deps)

/** `fetch`: one `fetchMetadataIfNeeded`, with the mirror's entry (or a bare one) as `current`. */
const fetch =
  (appId = APP): StepFn =>
  async (p, w) => {
    const current =
      w.deps.steamSession.libraryState.library.get(appId) ?? libraryEntry(appId)
    const answer = await answerOf(
      fetchMetadataIfNeeded(gameOf(w, appId), current)
    )
    return closeStep(p, w, 'fetch', { appId }, answer)
  }

/** `fetch-concurrent`: fetches for `appIds` started in the same turn, left in flight. */
const fetchConcurrent =
  (appIds: string[]): StepFn =>
  async (p, w) => {
    const started = appIds.map((id) =>
      answerOf(fetchMetadataIfNeeded(gameOf(w, id), libraryEntry(id)))
    )
    w.inFlight.push(...started)
    await settle()
    return closeStep(p, w, 'fetch-concurrent', { appIds }, null, {
      heldStoreReplies: w.held.map((h) => h.appId)
    })
  }

/** `release`: lands the first `n` held store replies (all when null), then settles; awaits every fetch when all. */
const release =
  (n: number | null): StepFn =>
  async (p, w) => {
    const landing = n === null ? w.held.splice(0) : w.held.splice(0, n)
    for (const h of landing) h.land()
    await settle()
    let answers: unknown = null
    if (n === null) {
      answers = await Promise.all(w.inFlight.splice(0))
    }
    return closeStep(
      p,
      w,
      'release',
      { count: n, appIds: landing.map((h) => h.appId) },
      answers,
      { heldStoreReplies: w.held.map((h) => h.appId) }
    )
  }

/**
 * `fetch-under-held-lock`: another capture section holds the platform-capture lock while the fetch runs. `mid` is the
 * state with the fetch's store reply in hand and the lock still held; when `heldWrites`, the held section writes the
 * entry before it lets go.
 */
const fetchUnderHeldLock =
  (heldWrites: boolean): StepFn =>
  async (p, w) => {
    const lock = w.deps.steamLaunchRuntime.platformCapture
    let releaseLock!: () => void
    const held = lock.withPlatformCaptureLock(
      () =>
        new Promise<void>((resolve) => {
          releaseLock = resolve
        })
    )
    const fetching = answerOf(
      fetchMetadataIfNeeded(gameOf(w, APP), libraryEntry(APP))
    )
    await settle()
    const mid = snapshot(p, w)
    if (heldWrites) {
      metadataStoreOf(p).set(APP, {
        ...UNCAPTURED,
        art_cover: `https://oracle.invalid/${APP}/held-section.jpg`
      })
    }
    releaseLock()
    await held
    const answer = await fetching
    return closeStep(p, w, 'fetch-under-held-lock', { heldWrites }, answer, {
      mid
    })
  }

/** `capture`: one `ensurePlatformsCaptured`. */
const capture =
  (appId = APP): StepFn =>
  async (p, w) => {
    const answer = await answerOf(ensurePlatformsCaptured(gameOf(w, appId)))
    return closeStep(p, w, 'capture', { appId }, answer)
  }

/**
 * `capture-with-fetch-in-flight`: a render's fetch for the app is in flight (its store reply held) when
 * `ensurePlatformsCaptured` runs. Each 100 ms poll tick advances the date by 100 ms; the held reply lands on the first
 * tick at or past `landsAtMs` after the op started (never when null) and its write settles before the poll checks.
 */
const captureWithFetchInFlight =
  (landsAtMs: number | null): StepFn =>
  async (p, w) => {
    const render = answerOf(
      fetchMetadataIfNeeded(gameOf(w, APP), libraryEntry(APP))
    )
    w.inFlight.push(render)
    await settle()
    const startAt = p.atMs()
    const realSetTimeout = global.setTimeout
    let ticks = 0
    const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
      cb: () => void,
      ms?: number
    ) => {
      if (ms !== 100) return realSetTimeout(cb, ms)
      return realSetTimeout(() => {
        void (async () => {
          ticks += 1
          p.advance(100)
          if (
            landsAtMs !== null &&
            w.held.length > 0 &&
            p.atMs() - startAt >= landsAtMs
          ) {
            for (const h of w.held.splice(0)) h.land()
            await settle()
          }
          cb()
        })()
      }, 0)
    }) as never)
    let answer: unknown
    try {
      answer = await answerOf(ensurePlatformsCaptured(gameOf(w, APP)))
    } finally {
      spy.mockRestore()
    }
    const captured = metadataStoreOf(p).get(APP)?.platformsCaptured === true
    return closeStep(
      p,
      w,
      'capture-with-fetch-in-flight',
      { appId: APP, landsAtMs },
      answer,
      {
        captured,
        pollTicks: ticks,
        heldStoreReplies: w.held.map((h) => h.appId)
      }
    )
  }

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface CaseRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<CaseRun>
}

const enrichCase = (
  id: string,
  opts: EnrichWorldOpts,
  steps: StepFn[],
  options?: SteamLaunchOracleOptions
): OracleCase => ({
  id,
  options,
  run: async (p) => {
    const w = enrichWorld(p, opts)
    scriptWorld(p, w)
    const out: GoldenStep[] = []
    for (const s of steps) out.push(await s(p, w))
    return { seed: w.seed, steps: out }
  }
})

const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }
const INTEL: SteamLaunchOracleOptions = { appleSilicon: false }

const CASES: readonly OracleCase[] = [
  // ── one fetch: the store's answers ──
  enrichCase('enrich--fetch-enriched-writes-and-applies', {}, [fetch()]),
  enrichCase('enrich--fetch-delisted', { store: 'delisted' }, [fetch()]),
  enrichCase('enrich--fetch-no-data-writes-nothing', { store: 'noData' }, [
    fetch()
  ]),
  enrichCase('enrich--fetch-store-error-settles', { store: 'error' }, [
    fetch()
  ]),
  enrichCase(
    'enrich--fetch-invoke-rejects-releases-slot',
    { store: 'reject' },
    [fetch()]
  ),
  enrichCase('enrich--fetch-apply-malformed-reply', { applyMalformed: true }, [
    fetch()
  ]),
  enrichCase(
    'enrich--fetch-cached-entry-sent-as-cached',
    {
      metadata: { [APP]: UNCAPTURED }
    },
    [fetch()]
  ),
  enrichCase('enrich--fetch-non-numeric-appid-no-call', {}, [
    fetch('../900300')
  ]),
  enrichCase(
    'enrich--fetch-appid-outside-u32-still-fetches',
    { library: [OVER_U32] },
    [fetch(OVER_U32)]
  ),
  enrichCase('enrich--fetch-sequential-same-appid-fetches-twice', {}, [
    fetch(),
    fetch()
  ]),

  // ── the single flight and the 5-slot cap (probe STM-02-p3a) ──
  enrichCase(
    'enrich--fetch-two-concurrent-one-appid-one-call',
    { hold: true },
    [fetchConcurrent([APP, APP]), release(null)]
  ),
  enrichCase(
    'enrich--fetch-six-appids-sixth-waits-for-slot',
    { hold: true, library: SIX },
    [fetchConcurrent(SIX), release(1), release(null)]
  ),

  // ── stale merges and the platform-capture lock ──
  enrichCase('enrich--fetch-stale-once-reruns', { concurrentWrites: 1 }, [
    fetch()
  ]),
  enrichCase('enrich--fetch-stale-twice-gives-up', { concurrentWrites: 2 }, [
    fetch()
  ]),
  enrichCase('enrich--fetch-waits-for-capture-lock', {}, [
    fetchUnderHeldLock(false)
  ]),
  enrichCase('enrich--fetch-capture-lock-write-makes-stale', {}, [
    fetchUnderHeldLock(true)
  ]),

  // ── ensurePlatformsCaptured ──
  enrichCase(
    'enrich--capture-already-captured-no-call',
    { metadata: { [APP]: enrichedEntry(APP) } },
    [capture()]
  ),
  enrichCase(
    'enrich--capture-captured-now',
    { metadata: { [APP]: UNCAPTURED } },
    [capture()]
  ),
  enrichCase(
    'enrich--capture-off-mac-no-op',
    { metadata: { [APP]: UNCAPTURED } },
    [capture()],
    LINUX
  ),
  enrichCase('enrich--capture-double-miss-no-fetch', { library: [] }, [
    capture()
  ]),
  enrichCase(
    'enrich--capture-known-fix-seeds-mac-arch-before-fetch',
    {
      metadata: { [APP]: UNCAPTURED },
      files: knownFix(APP, { macArch: '32' })
    },
    [capture()]
  ),
  enrichCase(
    'enrich--capture-known-fix-intel-no-seed',
    {
      metadata: { [APP]: UNCAPTURED },
      files: knownFix(APP, { macArch: '32' })
    },
    [capture()],
    INTEL
  ),

  // ── the 15 s bound on a fetch already in flight ──
  enrichCase(
    'enrich--capture-in-flight-lands-14999',
    { metadata: { [APP]: UNCAPTURED }, hold: true },
    [captureWithFetchInFlight(14_999)]
  ),
  enrichCase(
    'enrich--capture-in-flight-lands-15000',
    { metadata: { [APP]: UNCAPTURED }, hold: true },
    [captureWithFetchInFlight(15_000)]
  ),
  enrichCase(
    'enrich--capture-in-flight-lands-15001-bound-hit',
    { metadata: { [APP]: UNCAPTURED }, hold: true },
    [captureWithFetchInFlight(15_001), release(null)]
  )
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: 'none',
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, ENRICH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, ENRICH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, ENRICH_FLOOR)
  })
})
