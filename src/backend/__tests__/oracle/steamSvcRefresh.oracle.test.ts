/**
 * The Steam Refresh oracle (90-06, D-14, D-06): `refresh(deps)` and `rustRefresh.ts` recorded from
 * the real TypeScript before the Rust Refresh orchestration (90-10, 90-13) replaces them.
 *
 * What a golden pins, per case: the `steamSyncStatus` emits, the Rust calls in order (the session
 * acquire, `steamcm_refresh` with the inputs the TS built, the backfill, `steamlib_apply_refresh`,
 * `steamlib_reconcile`, the release), the `steam_metadata` file after the step and the ExecResult
 * (or the rejection) `refresh()` returned. The case `input` carries the roots and the in-flight set
 * the TS resolved (P-04: the Rust op takes them as arguments from the shim, it never resolves a
 * bottle itself).
 *
 * The deps are the real ones: a real `SteamUser` over the real slot token store and config store, the
 * real `RustCmClient`, the real stores and library mirror, the real installed-map builders, the real
 * known-fix reader and the real bridge-bottle resolvers, all over a fake HOME whose Steam root,
 * ACFs, bottles and fix files are written as `seed.files` (paths relative to HOME). Two seams are
 * scripted and nothing else: the Rust owner (every `steamcm_*`, `steamlib_*` and `keyring_*`
 * channel, through the harness) and the two `steamfiles_*` reads the installed maps make. The
 * steamfiles reads are answered by a small TS reader over the seeded files (the crate's real
 * parser is Rust) and are deliberately NOT recorded in `rust`: their effect is the `installState`
 * the `steamcm_refresh` arguments carry, and the seeded files are in `seed.files`. The bundled
 * bridge allowlist is replaced by a fixed two-id list so a data edit to the bundled file does not
 * rewrite every golden.
 *
 * P-03: a Rust call made inside `backfillBridgeLaunchTargets` carries `leg: 'backfill'`. The
 * backfill runs strictly between `steamcm_refresh` and `steamlib_apply_refresh`, so the legs are set
 * by that position after the step is closed.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import * as environment from 'backend/constants/environment'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import { bridgeAllowlist } from 'backend/storeManagers/steam/bridge/allowlist'
import { refresh } from 'backend/storeManagers/steam/library/refresh'
import { nativeSteamRoot } from 'backend/storeManagers/steam/pollRust/rustSteamPoll'
import {
  getBottleSteamappsRoot,
  getBridgeBottleSteamappsRoot
} from 'backend/storeManagers/steam/library/installRoot'
import { listReadyBridgeBottleNames } from 'backend/storeManagers/steam/bridgeBottle'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import {
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  recordStep,
  retiredCases,
  seedSteamConfig,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep,
  type SteamSvcOracleProfile
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { createTestTokenStoreSlot } from 'backend/testUtils/testTokenStore'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamGameInfo } from 'common/types/steam'

const FAMILY = 'refresh'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const REFRESH_FLOOR = 42

const TOKEN = 'fake-refresh-token-0001'
const STEAM_ID = '76561190000000001'

const REFRESH_DURING_INSTALL: GateTag = 'refresh-during-install'

/** The bridge allowlist every case runs with (the bundled list is data and would churn the goldens). */
const SEED_IDS = ['220', '730']

// ---------------------------------------------------------------------------------------------
// Scripting helpers
// ---------------------------------------------------------------------------------------------

/** A scripted channel reply that rejects with this message. */
class Rejects {
  constructor(readonly message: string) {}
}

/**
 * Scripts `channel` with an ordered queue of replies: a value, a `Rejects`, or a function (its
 * result, possibly a promise, is the reply). The returned list is what is left unused.
 */
function queue(
  p: SteamSvcOracleProfile,
  channel: string,
  replies: unknown[]
): unknown[] {
  const left = [...replies]
  p.scriptRust(channel, (): unknown => {
    if (left.length === 0) {
      throw new Error(`${channel} called more than scripted`)
    }
    const next = left.shift()
    if (next instanceof Rejects) throw new Error(next.message)
    if (typeof next === 'function') return (next as () => unknown)()
    return next
  })
  return left
}

/** Lets fire-and-forget Rust calls (a lease release) settle before the step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

const acquireOk = (leaseId: number, steamId = STEAM_ID) => ({
  ok: true,
  leaseId,
  steamId
})

const licensesOk = (ids: number[]) => ({
  ok: true,
  result: ids.map((package_id) => ({ package_id }))
})

const SIGNED_IN = {
  isLoggedIn: true,
  userData: { username: 'synthetic-user', steamId: STEAM_ID }
}

/** A metadata cache entry: the three required fields, then what the case varies. */
const meta = (
  over: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry => ({
  art_cover: 'https://cdn.example/cover.jpg',
  art_square: 'https://cdn.example/square.jpg',
  extra: { reqs: [] },
  ...over
})

const game = (id: string, title = `Synthetic Game ${id}`): SteamGameInfo =>
  steamGameInfoFixture({ app_name: id, title })

/** A `steamcm_refresh` result over `games` (`source` is the source the call named). */
function refreshResult(
  games: SteamGameInfo[],
  metadataUpdates: Record<string, SteamMetadataCacheEntry> = {},
  source: 'cm' | 'macSteam' = 'cm'
) {
  return {
    games,
    metadataUpdates,
    ownedCount: games.length,
    demoCount: 0,
    demosFailed: false,
    capture: {
      platforms: { scoped: 0, captured: 0, skipped: 0, failed: false },
      metacritic: { scoped: 0, captured: 0, skipped: 0, failed: false },
      anonCount: 0,
      heldCount: 0
    },
    enrich: {
      attempted: 0,
      enriched: 0,
      delisted: 0,
      failed: 0,
      rateLimited: false,
      budgetHit: false,
      notReached: []
    },
    source
  }
}

const refreshOk = (
  games: SteamGameInfo[],
  metadataUpdates: Record<string, SteamMetadataCacheEntry> = {},
  source: 'cm' | 'macSteam' = 'cm'
) => ({ ok: true, result: refreshResult(games, metadataUpdates, source) })

// ---------------------------------------------------------------------------------------------
// The seeded files
// ---------------------------------------------------------------------------------------------

/** One ACF, written the way Steam writes one. */
function acf(
  appId: string,
  opts: { stateFlags?: number; size?: number; buildid?: string } = {}
): string {
  const { stateFlags = 4, size = 1048576, buildid = '1001' } = opts
  return [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${appId}"`,
    `\t"name"\t\t"Synthetic Game ${appId}"`,
    `\t"installdir"\t\t"SyntheticGame${appId}"`,
    `\t"StateFlags"\t\t"${stateFlags}"`,
    `\t"SizeOnDisk"\t\t"${size}"`,
    `\t"buildid"\t\t"${buildid}"`,
    '}',
    ''
  ].join('\n')
}

/** A `libraryfolders.vdf` naming `paths` as libraries. */
function libraryFolders(paths: string[]): string {
  return [
    '"libraryfolders"',
    '{',
    ...paths.flatMap((path, i) => [
      `\t"${i}"`,
      '\t{',
      `\t\t"path"\t\t"${path}"`,
      '\t}'
    ]),
    '}',
    ''
  ].join('\n')
}

type OraclePlatform = 'darwin' | 'linux' | 'win32'

/** The Steam root of the injected platform, relative to HOME. */
const STEAM_ROOT_REL: Record<OraclePlatform, string> = {
  darwin: 'Library/Application Support/Steam',
  linux: '.local/share/Steam',
  win32: 'Program Files (x86)/Steam'
}

/** The native Steam root with `libraryfolders.vdf` and the given installed apps. */
function nativeFiles(
  platform: OraclePlatform,
  home: string,
  acfs: Record<string, string>
): Record<string, string> {
  const root = STEAM_ROOT_REL[platform]
  return {
    [`${root}/steamapps/libraryfolders.vdf`]: libraryFolders([
      join(home, root)
    ]),
    ...Object.fromEntries(
      Object.entries(acfs).map(([id, text]) => [
        `${root}/steamapps/appmanifest_${id}.acf`,
        text
      ])
    )
  }
}

// ---------------------------------------------------------------------------------------------
// The steamfiles reader
// ---------------------------------------------------------------------------------------------

const ACF_KEYS = /"(\w+)"\s+"([^"]*)"/g

function parseAcf(text: string) {
  const kv = new Map<string, string>()
  for (const m of text.matchAll(ACF_KEYS)) kv.set(m[1] as string, m[2] ?? '')
  const raw = kv.get('StateFlags') ?? null
  return {
    appid: kv.get('appid') ?? null,
    name: kv.get('name') ?? null,
    installdir: kv.get('installdir') ?? null,
    stateFlags: raw === null ? null : Number(raw),
    stateFlagsRaw: raw,
    sizeOnDisk: kv.get('SizeOnDisk') ?? null,
    buildid: kv.get('buildid') ?? null,
    lastOwner: null,
    bytesDownloaded: null,
    bytesToDownload: null,
    bytesStaged: null,
    bytesToStage: null,
    targetBuildId: null,
    scheduledAutoUpdate: null,
    betaKey: null,
    installedDepots: []
  }
}

/**
 * The two `steamfiles_*` reads the installed maps make, answered from the seeded files. Returns
 * `undefined` for any other channel. `failScan.remaining` scans reject (an unreadable library).
 */
function steamFilesReply(
  channel: string,
  args: unknown[],
  failScan: { remaining: number }
): unknown {
  const arg = args[0] as Record<string, unknown>
  if (channel === 'steamfiles_read_library_folders') {
    const path = arg.path as string
    if (!existsSync(path)) {
      return { exists: false, parsed: false, readError: null, paths: [] }
    }
    const text = readFileSync(path, 'utf8')
    const paths = [...text.matchAll(/"path"\s+"([^"]*)"/g)].map(
      (m) => m[1] as string
    )
    return { exists: true, parsed: true, readError: null, paths }
  }
  if (channel === 'steamfiles_scan_acfs') {
    if (failScan.remaining > 0) {
      failScan.remaining--
      throw new Error('rustInvoke timed out')
    }
    const records: unknown[] = []
    const missingDirs: string[] = []
    for (const dir of arg.steamappsDirs as string[]) {
      if (!existsSync(dir)) {
        missingDirs.push(dir)
        continue
      }
      for (const fileName of readdirSync(dir).sort()) {
        if (!/^appmanifest_\d+\.acf$/.test(fileName)) continue
        records.push({
          steamappsDir: dir,
          fileName,
          record: parseAcf(readFileSync(join(dir, fileName), 'utf8'))
        })
      }
    }
    return { records, skipped: [], missingDirs }
  }
  return undefined
}

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamSvcOracleProfile
  deps: ManagerDeps
  home: string
  /** Scripts a channel with a queue and tracks it for `assertDrained`. */
  script(channel: string, replies: unknown[]): void
  /** Fails the case when a scripted queue was not used up (the script and the TS disagree). */
  assertDrained(): void
  /** The next `rev` of the scripted library owner. */
  nextRev(): number
  /** Seeds one library entry through the mirror, before the case runs. */
  metadata: ManagerDeps['stores']['steam']['steamMetadataStore']
  failScan: { remaining: number }
  /** One `refresh(deps)` call, recorded as one step. */
  refresh(
    note?: string,
    opts?: { stepInput?: Record<string, unknown> }
  ): Promise<GoldenStep>
}

interface RefreshCase {
  id: string
  tag: GateTag
  /** The injected host. Default `linux`. */
  platform?: OraclePlatform
  /** The host is Apple silicon (the known-fix catalogue is read). */
  appleSilicon?: boolean
  /** Seeded into `steam_store/config.json`; `null` leaves the file absent. */
  config?: Record<string, unknown> | null
  /** Seeded into `steam_metadata` through the store layer. */
  metadata?: Record<string, SteamMetadataCacheEntry>
  /** Seeded into the library mirror. */
  library?: SteamGameInfo[]
  /** Files under HOME, besides the native Steam root (which `acfs` writes). */
  files?: Record<string, string>
  /** The native Steam root's installed apps (`appId` -> ACF text). */
  acfs?: Record<string, string>
  /** How the grant is armed: the origin `noteRefreshTrigger` is called with, or none. */
  grant?: string | null
  /** Env for the run (`GAMELIB_STEAM_MAC_PATH`). */
  env?: Record<string, string>
  run(c: Ctx): Promise<void>
}

const REFRESH_BUTTON = 'action-icons-refresh-button'

/** Scripts the signed-in session for one lease: token, acquire, licences, release. */
function sessionScripts(c: Ctx, leaseId = 1): void {
  c.p.scriptRust('keyring_get', TOKEN)
  c.script('steamcm_session_acquire', [acquireOk(leaseId)])
  c.script('steamcm_licenses', [licensesOk([10])])
  c.script('steamcm_session_release', [{ ok: true }])
}

/** The scripted library owner: Refresh upserts what it was given; a reconcile changes nothing. */
function ownerScripts(c: Ctx, opts: { needsReconcile?: string[] } = {}): void {
  c.p.scriptRust('steamlib_apply_refresh', (args: unknown): unknown => {
    const { entries } = (args as Array<{ entries: SteamGameInfo[] }>)[0] as {
      entries: SteamGameInfo[]
    }
    return {
      rev: c.nextRev(),
      upserts: entries,
      removed: [],
      needsReconcile: opts.needsReconcile ?? []
    }
  })
  c.p.scriptRust('steamlib_reconcile', () => ({
    rev: c.nextRev(),
    upserts: [],
    surfaced: [],
    flippedNative: [],
    complete: true,
    skipped: false
  }))
}

/** A credential logon refusal as the Rust session reports it. */
const logonRejected = (kind: string, eresult?: number) => ({
  ok: false,
  refusal: 'logon-rejected',
  logonFailure: { kind, ...(eresult === undefined ? {} : { eresult }) }
})

const BOTTLES_REL = 'Library/Application Support/CrossOver/Bottles'
const bottleSteamappsRel = (bottle: string): string =>
  `${BOTTLES_REL}/${bottle}/drive_c/Program Files (x86)/Steam/steamapps`
const BOTTLE_CONF = '[Bottle]\n"WineArch" = "win64"\n'

/** The Phase 17 bottle with one installed app. */
const bottleFiles = (id: string): Record<string, string> => ({
  [`${BOTTLES_REL}/GameLibSteam/cxbottle.conf`]: BOTTLE_CONF,
  [`${bottleSteamappsRel('GameLibSteam')}/appmanifest_${id}.acf`]: acf(id)
})

/** One ready per-game bridge bottle with its app's ACF. */
const bridgeFiles = (id: string): Record<string, string> => ({
  [`${BOTTLES_REL}/GameLibSteamBridge-${id}/cxbottle.conf`]: BOTTLE_CONF,
  [`${bottleSteamappsRel(`GameLibSteamBridge-${id}`)}/appmanifest_${id}.acf`]:
    acf(id)
})

const NOT_A_FALLBACK_ENV = { GAMELIB_STEAM_MAC_PATH: 'off' }

/** The signed-in CM Refresh body: session, owner, one refresh reply, one recorded step. */
async function cmRefresh(
  c: Ctx,
  reply: unknown,
  opts: { needsReconcile?: string[]; note?: string } = {}
): Promise<GoldenStep> {
  sessionScripts(c)
  ownerScripts(c, opts)
  c.script('steamcm_refresh', [reply])
  const step = await c.refresh(opts.note)
  c.assertDrained()
  return step
}

/** Replaces `acquireAuthenticated` on the case's user with `lease` (a stub for a path no real lease reaches). */
function stubLease(c: Ctx, client: unknown): void {
  const real = c.deps.steamUser
  const stub = new Proxy(real, {
    get(target, prop) {
      if (prop === 'acquireAuthenticated') {
        return () =>
          Promise.resolve({
            ok: true,
            client,
            release: () => c.p.recordOutcome('release')
          })
      }
      const value = Reflect.get(target, prop) as unknown
      return typeof value === 'function'
        ? (value as (...a: unknown[]) => unknown).bind(target)
        : value
    }
  })
  ;(c.deps as { steamUser: unknown }).steamUser = stub
}

const MAC_FALLBACK_REASONS = [
  'not-macos',
  'helper-missing',
  'helper-failed',
  'timeout',
  'not-logged-on',
  'account-mismatch',
  'ambiguous-slot',
  'parse',
  'pics-failed'
] as const

/** A Mac Steam source that falls back to CM, then the CM Refresh that succeeds. */
function macFallbackCase(
  id: string,
  first: unknown,
  opts: { failScan?: number } = {}
): RefreshCase {
  return {
    id,
    tag: 'mac-steam-managed',
    platform: 'darwin',
    config: SIGNED_IN,
    metadata: { '10': meta() },
    library: [game('10')],
    acfs: { '10': acf('10') },
    grant: REFRESH_BUTTON,
    async run(c) {
      c.failScan.remaining = opts.failScan ?? 0
      sessionScripts(c)
      ownerScripts(c)
      c.script('steamcm_refresh', [first, refreshOk([game('10'), game('20')])])
      await c.refresh()
      c.assertDrained()
    }
  }
}

function refreshCases(): RefreshCase[] {
  return [
    // The tracer: one granted CM Refresh over a fake profile with one native ACF.
    {
      id: 'refresh--granted-cm-one-native',
      tag: REFRESH_DURING_INSTALL,
      config: SIGNED_IN,
      metadata: { '10': meta({ is_windows_native: true }) },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(
          c,
          refreshOk([game('10'), game('20')], {
            '10': meta({ is_windows_native: true, metacritic_score: 88 })
          })
        )
      }
    },
    // -- no logon: the deferral and the open session -------------------------------------------
    {
      id: 'refresh--deferred-no-grant-no-session',
      tag: 'crash-boot-reconcile',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: null,
      async run(c) {
        ownerScripts(c)
        c.script('steamcm_session_acquire_open', [{ ok: false }])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--open-session-reused',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: null,
      async run(c) {
        ownerScripts(c)
        c.script('steamcm_session_acquire_open', [acquireOk(5)])
        c.script('steamcm_licenses', [licensesOk([10])])
        c.script('steamcm_session_release', [{ ok: true }])
        c.script('steamcm_refresh', [refreshOk([game('10')])])
        await c.refresh()
        c.assertDrained()
      }
    },
    // -- the grants ----------------------------------------------------------------------------
    {
      id: 'refresh--store-exit-acquires-user-refresh',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: 'steam-store-exit',
      async run(c) {
        await cmRefresh(c, refreshOk([game('10')]))
      }
    },
    {
      id: 'refresh--login-grant',
      tag: 'sign-in',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: 'steam-login',
      async run(c) {
        await cmRefresh(c, refreshOk([game('10')]))
      }
    },
    // -- refusals and failures -----------------------------------------------------------------
    {
      id: 'refresh--refused-client-not-ready',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [
          new Rejects('rustInvoke timed out')
        ])
        ownerScripts(c)
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--refused-logon-rejected',
      tag: 'sign-in',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [logonRejected('AccessDenied', 15)])
        ownerScripts(c)
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--no-steamid',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        ownerScripts(c)
        // No real lease has no SteamID: the held client is a stub.
        stubLease(c, { steamID: null, licenses: [] })
        await c.refresh()
      }
    },
    {
      id: 'refresh--not-a-rust-lease',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        ownerScripts(c)
        // A client with a SteamID and no Rust lease id.
        stubLease(c, {
          steamID: { toString: () => STEAM_ID, getSteamID64: () => STEAM_ID },
          licenses: []
        })
        await c.refresh()
      }
    },
    {
      id: 'refresh--owned-apps-failed',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(c, { ok: false, kind: 'ownedFailed' })
      }
    },
    {
      id: 'refresh--transport-failure',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(c, new Rejects('rustInvoke timed out'))
      }
    },
    {
      id: 'refresh--apply-throws-sync-failed',
      tag: 'none',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        c.p.scriptRust('steamlib_apply_refresh', () => {
          throw new Error('steamlib apply refused')
        })
        c.script('steamcm_refresh', [
          refreshOk([game('10')], {
            '10': meta({ metacritic_score: 70 })
          })
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--inputs-read-fails-sync-failed',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        c.failScan.remaining = Infinity
        sessionScripts(c)
        ownerScripts(c)
        await c.refresh()
        c.assertDrained()
      }
    },
    // -- what a Refresh applies ----------------------------------------------------------------
    {
      id: 'refresh--needs-reconcile-after-refresh',
      tag: 'none',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(c, refreshOk([game('10'), game('20'), game('30')]), {
          needsReconcile: ['20', '30']
        })
      }
    },
    {
      id: 'refresh--metadata-unchanged-applied',
      tag: 'none',
      config: SIGNED_IN,
      metadata: { '10': meta({ is_windows_native: true }) },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(
          c,
          refreshOk([game('10')], {
            '10': meta({ is_windows_native: true, metacritic_score: 91 })
          })
        )
      }
    },
    {
      id: 'refresh--metadata-changed-by-ts-before-apply-skipped',
      tag: 'update-badge',
      config: SIGNED_IN,
      metadata: { '10': meta({ is_windows_native: true }) },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        // A TS writer (lazy enrichment, per-game capture) lands while the Rust op runs.
        c.script('steamcm_refresh', [
          () => {
            c.metadata.set(
              '10',
              meta({ is_windows_native: true, mac_arch: '64' })
            )
            return refreshOk([game('10'), game('20')], {
              '10': meta({ is_windows_native: true, metacritic_score: 91 }),
              '20': meta({ metacritic_score: 60 })
            })
          }
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--metadata-rewritten-equal-still-applied',
      tag: 'update-badge',
      config: SIGNED_IN,
      metadata: {
        '10': meta({
          is_windows_native: true,
          extra: { reqs: [], genres: ['A'] }
        })
      },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        // The same value written again as a new object: the compare is deep, so it is not stale.
        c.script('steamcm_refresh', [
          () => {
            c.metadata.set(
              '10',
              meta({
                is_windows_native: true,
                extra: { reqs: [], genres: ['A'] }
              })
            )
            return refreshOk([game('10')], {
              '10': meta({ is_windows_native: true, metacritic_score: 91 })
            })
          }
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--metadata-new-appid-applied',
      tag: 'none',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(
          c,
          refreshOk([game('10'), game('20')], {
            '20': meta({ metacritic_score: 77 })
          })
        )
      }
    },
    {
      id: 'refresh--metadata-new-appid-written-by-ts-skipped',
      tag: 'update-badge',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        c.script('steamcm_refresh', [
          () => {
            c.metadata.set('20', meta({ is_mac_native: true }))
            return refreshOk([game('10'), game('20')], {
              '20': meta({ metacritic_score: 77 })
            })
          }
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    // -- the Mac Steam source ------------------------------------------------------------------
    {
      id: 'refresh--mac-steam-source-ok',
      tag: 'mac-steam-managed',
      platform: 'darwin',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        ownerScripts(c)
        c.script('steamcm_refresh', [
          refreshOk(
            [game('10'), game('20')],
            { '20': meta({ metacritic_score: 50 }) },
            'macSteam'
          )
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    ...MAC_FALLBACK_REASONS.map((reason) =>
      macFallbackCase(`refresh--mac-steam-fallback-${reason}`, {
        ok: false,
        kind: 'macFallback',
        reason
      })
    ),
    macFallbackCase('refresh--mac-steam-fallback-without-reason', {
      ok: false,
      kind: 'macFallback'
    }),
    macFallbackCase('refresh--mac-steam-fallback-other-kind', {
      ok: false,
      kind: 'ownedFailed'
    }),
    macFallbackCase(
      'refresh--mac-steam-fallback-transport',
      new Rejects('rustInvoke timed out')
    ),
    {
      ...macFallbackCase('refresh--mac-steam-fallback-inputs-read', {
        ok: false,
        kind: 'unused'
      }),
      // The first inputs read fails, so the macSteam call is never made; the CM path reads them again.
      async run(c) {
        c.failScan.remaining = 1
        sessionScripts(c)
        ownerScripts(c)
        c.script('steamcm_refresh', [refreshOk([game('10'), game('20')])])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--mac-steam-no-persisted-steamid',
      tag: 'mac-steam-managed',
      platform: 'darwin',
      // Signed in without a stored SteamID64: no Mac Steam attempt, straight to CM.
      config: { isLoggedIn: true },
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        await cmRefresh(c, refreshOk([game('10')]))
      }
    },
    {
      id: 'refresh--mac-steam-path-off',
      tag: 'mac-steam-managed',
      platform: 'darwin',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      env: NOT_A_FALLBACK_ENV,
      async run(c) {
        await cmRefresh(c, refreshOk([game('10')]))
      }
    },
    {
      id: 'refresh--mac-steam-no-grant-never-attempted',
      tag: 'mac-steam-managed',
      platform: 'darwin',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: null,
      async run(c) {
        ownerScripts(c)
        c.script('steamcm_session_acquire_open', [{ ok: false }])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--mac-apply-failure-not-a-fallback',
      tag: 'mac-steam-managed',
      platform: 'darwin',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      grant: REFRESH_BUTTON,
      async run(c) {
        ownerScripts(c)
        c.p.scriptRust('steamlib_apply_refresh', () => {
          throw new Error('steamlib apply refused')
        })
        c.script('steamcm_refresh', [refreshOk([game('10')], {}, 'macSteam')])
        await c.refresh()
        c.assertDrained()
      }
    },
    // -- the install maps and the backfill -----------------------------------------------------
    {
      id: 'refresh--bridge-bottle-backfill',
      tag: 'none',
      platform: 'darwin',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      acfs: {},
      files: bridgeFiles('10'),
      grant: REFRESH_BUTTON,
      env: NOT_A_FALLBACK_ENV,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        c.script('steamcm_product_info', [
          {
            ok: true,
            result: {
              apps: {
                10: {
                  appinfo: {
                    config: {
                      installdir: 'SyntheticGame10',
                      launch: {
                        0: {
                          executable: 'game.exe',
                          type: 'default',
                          config: { oslist: 'windows' }
                        }
                      }
                    }
                  }
                }
              },
              packages: {},
              unknownApps: [],
              unknownPackages: []
            }
          }
        ])
        // The backfill writes app 10's metadata before the apply, so the Refresh's own update for 10 is stale.
        c.script('steamcm_refresh', [
          refreshOk([game('10'), game('20')], {
            '10': meta({ metacritic_score: 99 })
          })
        ])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--bridge-bottle-backfill-fails-soft',
      tag: 'none',
      platform: 'darwin',
      config: SIGNED_IN,
      metadata: { '10': meta() },
      library: [game('10')],
      files: bridgeFiles('10'),
      grant: REFRESH_BUTTON,
      env: NOT_A_FALLBACK_ENV,
      async run(c) {
        sessionScripts(c)
        ownerScripts(c)
        c.script('steamcm_product_info', [new Rejects('rustInvoke timed out')])
        c.script('steamcm_refresh', [refreshOk([game('10')])])
        await c.refresh()
        c.assertDrained()
      }
    },
    {
      id: 'refresh--bottle-installed-map',
      tag: 'none',
      platform: 'darwin',
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      files: bottleFiles('20'),
      grant: REFRESH_BUTTON,
      env: NOT_A_FALLBACK_ENV,
      async run(c) {
        await cmRefresh(c, refreshOk([game('10'), game('20')]))
      }
    },
    {
      id: 'refresh--known-fix-mac32',
      tag: 'none',
      platform: 'darwin',
      appleSilicon: true,
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10') },
      files: {
        'fixes/local/20-steam.json': '{"macArch":"32"}\n',
        'fixes/local/30-steam.json': '{"launchArgs":["-windowed"]}\n'
      },
      grant: REFRESH_BUTTON,
      env: NOT_A_FALLBACK_ENV,
      async run(c) {
        await cmRefresh(c, refreshOk([game('10'), game('20'), game('30')]))
      }
    },
    {
      id: 'refresh--install-in-flight',
      tag: REFRESH_DURING_INSTALL,
      config: SIGNED_IN,
      library: [game('10')],
      acfs: { '10': acf('10', { stateFlags: 1026, size: 524288 }) },
      grant: REFRESH_BUTTON,
      async run(c) {
        // A native install of app 10 is running (its ACF is the 1026 handoff): the reconcile carries it.
        c.deps.steamSession.gameSession.nativeInstallsInFlight.set('10', {
          promise: new Promise(() => undefined),
          aborted: false
        })
        await cmRefresh(c, refreshOk([game('10'), game('20')]), {
          needsReconcile: ['10']
        })
      }
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

/** The roots and the in-flight set the TS resolves for a Refresh (P-04), as the case `input`. */
function resolveInputs(deps: ManagerDeps): Record<string, unknown> {
  const isMac = environment.isMac
  const rootOrNull = (resolve: () => string): string | null => {
    try {
      return resolve()
    } catch {
      return null
    }
  }
  const ready = isMac ? listReadyBridgeBottleNames(deps.paths) : []
  const library = [...deps.steamSession.libraryState.library.keys()]
  return {
    nativeSteamRoot: nativeSteamRoot(deps),
    bottleSteamappsRoot:
      isMac && deps.steamBottle.isSteamBottleProvisioned()
        ? rootOrNull(() => getBottleSteamappsRoot(deps))
        : null,
    readyBridgeBottles: ready,
    bridgeSteamappsRoots:
      ready.length > 0
        ? Object.fromEntries(
            library.map((id) => [
              id,
              rootOrNull(() => getBridgeBottleSteamappsRoot(deps, id))
            ])
          )
        : {},
    nativeInstallsInFlight: [
      ...deps.steamSession.gameSession.nativeInstallsInFlight.keys()
    ],
    libraryAppIds: library
  }
}

const metadataFile = (userData: string): string =>
  join(userData, 'store_cache', 'steam_metadata.json')

async function runCase(c: RefreshCase): Promise<GoldenCase> {
  const platform = c.platform ?? 'linux'
  return withSteamSvcOracleProfile(
    async (p) => {
      const home = p.home
      const restoreSilicon = jest.replaceProperty(
        environment,
        'isAppleSiliconMac',
        c.appleSilicon === true
      )
      const seedIds = jest
        .spyOn(bridgeAllowlist, 'seedIds')
        .mockReturnValue([...SEED_IDS])
      const savedEnv = { ...process.env }
      Object.assign(process.env, c.env ?? {})
      try {
        const files = {
          ...nativeFiles(platform, home, c.acfs ?? {}),
          ...(c.files ?? {})
        }
        for (const [rel, text] of Object.entries(files)) {
          const abs = join(home, rel)
          mkdirSync(dirname(abs), { recursive: true })
          writeFileSync(abs, text)
        }

        const seedConfig =
          c.config === null || c.config === undefined
            ? null
            : seedSteamConfig(p, c.config)
        const config = createTestGlobalConfig({
          defaultSteamPath: join(home, STEAM_ROOT_REL[platform])
        })
        const paths = createTestAppPaths(home, {
          userHome: home,
          steamBridgeHelperPath: join(home, 'bin', 'steam-bridge-helper'),
          localFixesPath: join(home, 'fixes', 'local'),
          bundledFixesPath: join(home, 'fixes', 'bundled'),
          fixesPath: join(home, 'fixes', 'remote')
        })
        const metadata = p.stores.steam.steamMetadataStore
        for (const [id, entry] of Object.entries(c.metadata ?? {})) {
          metadata.set(id, entry)
        }
        const seededMetadata =
          existsSync(metadataFile(p.userData)) &&
          Object.keys(c.metadata ?? {}).length > 0
            ? (JSON.parse(
                readFileSync(metadataFile(p.userData), 'utf8')
              ) as unknown)
            : null

        const emit = ((channel: string, ...args: unknown[]) => {
          p.emits.push({
            channel,
            args: JSON.parse(JSON.stringify(args)) as unknown[]
          })
          return true
        }) as never
        const steamSession = createTestSteamSession()
        const user = createTestSteamUser({
          stores: p.stores,
          steamSession,
          signIn: p.signIn,
          config,
          tokenStore: createTestTokenStoreSlot(
            new SidecarKeyringTokenStore(p.requestRustInvoke)
          ),
          sendFrontendMessage: emit,
          rustInvoke: { requestRustInvoke: p.requestRustInvoke }
        })
        const failScan = { remaining: 0 }
        const requestRustInvoke = ((channel: string, args: unknown[]) => {
          const reply = steamFilesReply(channel, args, failScan)
          return reply === undefined
            ? p.requestRustInvoke(channel as never, args as never)
            : Promise.resolve(reply)
        }) as unknown as ManagerDeps['requestRustInvoke']
        const deps = createTestManagerDeps({
          config,
          paths,
          stores: p.stores,
          steamSession,
          signIn: p.signIn,
          steamUser: user,
          steamBottle: createTestSteamBottle({
            stores: p.stores,
            config,
            paths
          }),
          sendFrontendMessage: emit,
          requestRustInvoke
        })
        // The mirror is seeded by one full frame at rev 1; the scripted owner answers from rev 2.
        let rev = 1
        deps.steamSession.libraryState.library.applyFrame({
          rev,
          full: true,
          upserts: c.library ?? [],
          removed: []
        })

        const queues: Array<[string, unknown[]]> = []
        const steps: GoldenStep[] = []
        const ctx: Ctx = {
          p,
          deps,
          home,
          metadata,
          failScan,
          nextRev: () => ++rev,
          script: (channel, replies) =>
            void queues.push([channel, queue(p, channel, replies)]),
          assertDrained: () => {
            for (const [channel, left] of queues) {
              expect({ channel, unused: left.length }).toEqual({
                channel,
                unused: 0
              })
            }
          },
          refresh: async (note, opts) => {
            if (c.grant) {
              deps.steamSession.authTrigger.noteRefreshTrigger('steam', c.grant)
            }
            const input = {
              ...(note ? { note } : {}),
              ...resolveInputs(deps),
              ...(opts?.stepInput ?? {})
            }
            let exec: unknown
            try {
              exec = await refresh(deps)
            } catch (error) {
              exec = {
                rejected: error instanceof Error ? error.message : String(error)
              }
            }
            await settle()
            const step = recordStep(p, 'refresh', input, {
              exec,
              metadata: existsSync(metadataFile(p.userData))
                ? JSON.parse(readFileSync(metadataFile(p.userData), 'utf8'))
                : null
            })
            // P-03: the backfill runs on the lease the Refresh holds, after its (last) `steamcm_refresh`
            // and before the apply; a Mac Steam attempt that fell back to CM is not one.
            const to = step.rust.findIndex(
              (r) => r.channel === 'steamlib_apply_refresh'
            )
            const from = step.rust
              .slice(0, to < 0 ? 0 : to)
              .map((r) => r.channel)
              .lastIndexOf('steamcm_refresh')
            if (from >= 0 && to > from) {
              for (const r of step.rust.slice(from + 1, to)) {
                r.leg = 'backfill'
              }
            }
            steps.push(step)
            return step
          }
        }
        await c.run(ctx)
        return {
          family: FAMILY,
          case: c.id,
          tag: c.tag,
          platform,
          seed: {
            config: seedConfig,
            metadata: seededMetadata,
            files: normalisePaths(
              Object.fromEntries(
                Object.entries(files).sort(([a], [b]) =>
                  a < b ? -1 : a > b ? 1 : 0
                )
              ),
              home
            )
          },
          steps
        }
      } finally {
        seedIds.mockRestore()
        restoreSilicon.restore()
        for (const key of Object.keys(process.env)) {
          if (!(key in savedEnv)) delete process.env[key]
        }
        Object.assign(process.env, savedEnv)
      }
    },
    { platform }
  )
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: refresh', () => {
  const cases = refreshCases()
  const retired = retiredCases(FAMILY, [], MODE)
  const produced = new Map<string, GoldenCase>()

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    produced.set(c.id, golden)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, REFRESH_FLOOR, MODE)
    assertManifest(FAMILY, ids, REFRESH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REFRESH_FLOOR)
  })

  describe('what the plan pins, asserted on the recorded cases', () => {
    const only = (id: string): GoldenStep => {
      const golden = produced.get(id)
      if (!golden) throw new Error(`${id} was not recorded`)
      expect(golden.steps).toHaveLength(1)
      return golden.steps[0] as GoldenStep
    }
    const callsOn = (step: GoldenStep, channel: string) =>
      step.rust.filter((r) => r.channel === channel)
    const metadataOf = (step: GoldenStep): Record<string, unknown> =>
      (step.result as { metadata: Record<string, unknown> }).metadata

    it('the tracer emits syncing then idle and hands the op the native install and the allowlist', () => {
      const step = only('refresh--granted-cm-one-native')
      expect(
        step.emits.map((e) => (e.args[0] as { status: string }).status)
      ).toEqual(['syncing', 'idle'])
      const args = callsOn(step, 'steamcm_refresh')[0]?.args[0] as {
        installState: { native: Record<string, unknown> }
        bridgeAllowlist: string[]
      }
      expect(Object.keys(args.installState.native)).toEqual(['10'])
      expect(args.bridgeAllowlist).toEqual(SEED_IDS)
    })

    it('the metadata a TS writer changed before the apply is the one left behind (P-05)', () => {
      const step = only('refresh--metadata-changed-by-ts-before-apply-skipped')
      const ten = metadataOf(step)['10'] as Record<string, unknown>
      expect(ten.mac_arch).toBe('64')
      expect(ten.metacritic_score).toBeUndefined()
      // An app the TS never touched is still applied.
      expect(
        (metadataOf(step)['20'] as Record<string, unknown>).metacritic_score
      ).toBe(60)
    })

    it('an unchanged and a deep-equal rewritten entry are applied', () => {
      for (const id of [
        'refresh--metadata-unchanged-applied',
        'refresh--metadata-rewritten-equal-still-applied'
      ]) {
        expect(
          (metadataOf(only(id))['10'] as Record<string, unknown>)
            .metacritic_score
        ).toBe(91)
      }
    })

    it('only the bridge backfill case holds a backfill leg, and only on a product info read', () => {
      for (const [id, golden] of produced) {
        const legs = golden.steps.flatMap((s) =>
          s.rust.filter((r) => r.leg === 'backfill')
        )
        if (id.startsWith('refresh--bridge-bottle-backfill')) {
          expect(legs.length).toBeGreaterThan(0)
          expect(legs.every((r) => r.channel === 'steamcm_product_info')).toBe(
            true
          )
        } else {
          expect(legs).toEqual([])
        }
      }
    })

    it('the backfill runs before the apply', () => {
      const channels = only('refresh--bridge-bottle-backfill').rust.map(
        (r) => r.channel
      )
      expect(channels.indexOf('steamcm_product_info')).toBeGreaterThan(
        channels.indexOf('steamcm_refresh')
      )
      expect(channels.indexOf('steamcm_product_info')).toBeLessThan(
        channels.indexOf('steamlib_apply_refresh')
      )
    })

    it('every case names a gate tag a person can read', () => {
      const tags = new Set([...produced.values()].map((g) => g.tag))
      for (const tag of [
        'refresh-during-install',
        'update-badge',
        'crash-boot-reconcile',
        'mac-steam-managed'
      ]) {
        expect(tags.has(tag as GateTag)).toBe(true)
      }
    })
  })
})
