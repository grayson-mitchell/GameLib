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
export const REFRESH_FLOOR = 1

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
 * `undefined` for any other channel. `failScan` makes the scan reject (an unreadable library).
 */
function steamFilesReply(
  channel: string,
  args: unknown[],
  failScan: { value: boolean }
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
    if (failScan.value) throw new Error('rustInvoke timed out')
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
  failScan: { value: boolean }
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
        sessionScripts(c)
        ownerScripts(c)
        c.script('steamcm_refresh', [
          refreshOk([game('10'), game('20')], {
            '10': meta({ is_windows_native: true, metacritic_score: 88 })
          })
        ])
        await c.refresh()
        c.assertDrained()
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
        const failScan = { value: false }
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
            // P-03: what runs between the refresh op and the apply is the backfill.
            const from = step.rust.findIndex(
              (r) => r.channel === 'steamcm_refresh'
            )
            const to = step.rust.findIndex(
              (r) => r.channel === 'steamlib_apply_refresh'
            )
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

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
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
})
