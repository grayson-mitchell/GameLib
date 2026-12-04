/**
 * The Steam route oracle (Phase 90.2, D-14, D-05): the golden/route family, recorded from the TypeScript
 * before the Rust `route.rs` port (90.2-15).
 *
 * Drives the real route code on a real `SteamGame` over an isolated fake HOME, op by op:
 *  - `bridge-route`: `getBridgeRouteVerdict(deps, appId, windowsBuildChosen)`, the backend route read;
 *  - `bottle-eligible`: `getSteamBottleEligibilityVerdict(deps, appId)`, the install form's read;
 *  - `is-native`: `SteamGame.isNative()`;
 *  - `clear-stale`: `clearStaleBridgeVerdict(game)`, the D-51-07 auto-clear, with the count of the
 *    `.bridge` writes it made in the step;
 *  - `install-route`, `uninstall-route`, `launch-route`: the branch `install()` (`installRouteShell.ts`),
 *    `uninstall()` (`uninstallRouteShell.ts`) and `launch()` (`gameLaunch.ts`) take before their terminal,
 *    with every terminal stubbed and named: `{ route, forceWindowsViaBottle, notice, deferredToSetup,
 *    terminal }` plus the op's own answer.
 * Every step's `result` is `{ answer, metadata }`: the op's answer, and the appId's `steam_metadata` entry
 * after the op, because a route read hides writes (the known-fix `mac_arch` seed, the stale-scan clear,
 * the prescreen's `steamApi`, the forced Windows-via-bottle verdict; research H3).
 *
 * Every input the route reads is in the case's seed: the `steam_metadata` entries (`seed.metadata`), the
 * library entries (`seed.library`), the known-fix files, bridge bottles and the built 64-bit shim
 * (`seed.files`), the session-held facts (`seed.bridge`: the failed-this-session set, the metadata fetch
 * already in flight and when it lands, the Phase 17 bottle's readiness, whether CrossOver is installed,
 * the bottle monitor's phase, the authenticated-session answer) and the settings and paths
 * (`seed.config`). The bundled allowlist is the real `bridge-allowlist.json`, the JSON Rust will
 * `include_str!`, and the scan-miss coverage is the real shim export tables (ruling 3). Its `knownBad`
 * list is empty at recording, so a known-bad verdict here is always the CEG one (`verdict.drm` or a
 * known-fix `drm: "ceg"`).
 *
 * Rust calls the route makes are recorded in `rust` (the auth-trigger note, the known-fix `mac_arch`
 * seed, the resume, the prescreen, the hand-off, the native uninstall, the CrossOver pre-flight). The
 * terminals the route hands off to (the depot download, the bridge install, the bridge launch and its
 * update gate, bottled Steam, the bridge and bottle uninstalls, the adoption gate, the launch watch) are
 * stubbed and named in `answer.terminal`, never run. The clock moves only through the metadata poll
 * (`ensurePlatformsCaptured`'s 100 ms poll under the 15 s `METADATA_FETCH_TIMEOUT_MS` bound).
 *
 * Tags: cases that drive the Mac Steam adoption route are `mac-steam-managed`, the native launch route
 * `refresh-during-install`, the rest `none`. `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default
 * compares.
 */
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import { getBridgeRouteVerdict } from 'backend/storeManagers/steam/bridgeRouteVerdict'
import { getSteamBottleEligibilityVerdict } from 'backend/storeManagers/steam/installFormIpc'
import { install } from 'backend/storeManagers/steam/installRouteShell'
import { uninstall } from 'backend/storeManagers/steam/uninstallRouteShell'
import { launch } from 'backend/storeManagers/steam/gameLaunch'
import * as eligibility from 'backend/storeManagers/steam/gameEligibility'
import * as memberReads from 'backend/storeManagers/steam/router/memberReads'
import * as bridgeVerdict from 'backend/storeManagers/steam/bridge/bridgeVerdict'
import * as installFlight from 'backend/storeManagers/steam/installFlight'
import * as installBridge from 'backend/storeManagers/steam/gameInstallBridge'
import * as installShims from 'backend/storeManagers/steam/session/installShims'
import * as uninstallBridgeModule from 'backend/storeManagers/steam/uninstallBridge'
import * as uninstallBottleModule from 'backend/storeManagers/steam/uninstallBottle'
import * as bridgeLaunchGate from 'backend/storeManagers/steam/gameBridgeLaunchGate'
import * as launchUpdateGate from 'backend/storeManagers/steam/bridge/bridgeLaunchUpdateGate'
import * as bottledSteam from 'backend/storeManagers/steam/bottledSteam'
import * as playAdoption from 'backend/storeManagers/steam/playAdoption'
import * as steamLaunched from 'backend/storeManagers/steam/steamLaunchedDeps'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
import type { InstallArgs } from 'common/types'
import type { RemoveArgs } from 'common/types/game_manager'
import type LogWriter from 'backend/logger/targetWriter'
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
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'route'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const ROUTE_FLOOR = 105

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds and names only, T-90.2-01)
// ---------------------------------------------------------------------------------------------

/** A synthetic appId on no list. */
const APP = '900100'
/** A seed-list appId in the bundled allowlist (Avernum 6). */
const SEED_APP = '206060'
/** Above u32: numeric, so the TS guard passes it (recorded as it is, a D-18 quirk if odd). */
const U32_OVERFLOW = '4294967296'

/** Covered by both shims' export tables. */
const COVERED = 'SteamAPI_Init'
/** Covered by the 64-bit shim only: an x86 miss of it is never covered (CR-01, ruling 3). */
const X64_ONLY = 'SteamAPI_ISteamUser_GetSteamID'
/** Covered by neither shim. */
const UNCOVERED = 'SteamAPI_OracleNeverExported'

/** A Windows-only title, platforms captured. */
const WINDOWS_ONLY = {
  platformsCaptured: true,
  is_mac_native: false,
  is_windows_native: true
}
/** A Mac-native title that also ships Windows, platforms captured. */
const MAC_NATIVE = {
  platformsCaptured: true,
  is_mac_native: true,
  is_windows_native: true
}

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const STEAM_ROOT = 'Library/Application Support/Steam'
const STEAMAPPS = `${STEAM_ROOT}/steamapps`
const BOTTLE_STEAMAPPS = `${BOTTLES}/GameLibSteam/drive_c/Program Files (x86)/Steam/steamapps`
const LOCAL_FIXES = 'Library/Application Support/GameLib/fixes/local'
const SHIM64 =
  'GameLib.app/Contents/Resources/build/bin/arm64/darwin/steam_api64.dll'

const scan = (
  status: 'clean' | 'miss',
  arch: 'x86' | 'x64',
  missingSymbols: string[],
  extra: Record<string, unknown> = {}
) => ({
  status,
  arch,
  missingSymbols,
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: 'oracle-1',
  scannedAt: '2026-11-29T00:00:00.000Z',
  ...extra
})

/** A library entry, a valid `steamGameInfoSchema`. */
function libraryEntry(
  appId: string,
  install: Record<string, unknown> = {},
  isInstalled = false
): Record<string, unknown> {
  return {
    app_name: appId,
    art_cover: `https://oracle.invalid/${appId}/header.jpg`,
    art_square: '',
    install,
    is_installed: isInstalled,
    title: `Oracle Game ${appId}`,
    canRunOffline: true,
    runner: 'steam'
  }
}

/** A ready per-game bridge bottle holding the app's appmanifest. */
function bridgeBottleFiles(appId: string): Record<string, string> {
  const bottle = `${BOTTLES}/GameLibSteamBridge-${appId}`
  return {
    [`${bottle}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`]: `"AppState"\n{\n\t"appid"\t\t"${appId}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"Oracle Game"\n}\n`
  }
}

/** A local-layer tier-1 known fix. */
const knownFix = (
  appId: string,
  fix: Record<string, unknown>
): Record<string, string> => ({
  [`${LOCAL_FIXES}/${appId}-steam.json`]: `${JSON.stringify(fix)}\n`
})

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
const LIBRARY_FOLDERS = {
  [`${STEAMAPPS}/libraryfolders.vdf`]: `"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"\n\t\t"apps"\n\t\t{\n\t\t}\n\t}\n}\n`
}

// ---------------------------------------------------------------------------------------------
// The route world
// ---------------------------------------------------------------------------------------------

/** The paths the route code resolves, derived from roots inside the profile. */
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

/** A metadata fetch already in flight when the op starts, landing `landsAtMs` after it. */
interface MetadataFetch {
  appId: string
  landsAtMs: number
  entry: Record<string, unknown>
}

interface RouteWorldOpts {
  /** The library entries, by appId. */
  library?: Record<string, Record<string, unknown>>
  /** The `steam_metadata` entries, by appId. */
  metadata?: Record<string, Record<string, unknown>>
  /** Files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** The appIds the bridge failed for this session. */
  failedThisSession?: string[]
  /** A metadata fetch in flight (its appId is in `pendingFetches`), and when it lands. */
  metadataFetch?: MetadataFetch
  /** The Phase 17 `GameLibSteam` bottle is ready (default true). */
  bottleReady?: boolean
  /** CrossOver is installed (default true). */
  crossoverInstalled?: boolean
  /** The bottle process monitor's phase for every appId (default none). */
  monitorPhase?: 'starting' | 'running' | null
  /** The authenticated-session answer the prescreen asks for (default granted). */
  sessionRefusal?: string | null
  /** Settings over the defaults. */
  settings?: Record<string, unknown>
}

interface RouteWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
  fetch?: MetadataFetch
}

const metadataStoreOf = (p: SteamLaunchOracleProfile) =>
  p.stores.steam.steamMetadataStore as unknown as {
    get(key: string): Record<string, unknown> | undefined
    set(key: string, value: unknown): void
  }

/** `<HOME>` in a seeded value stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

function routeWorld(
  p: SteamLaunchOracleProfile,
  opts: RouteWorldOpts = {}
): RouteWorld {
  const paths = profilePaths(p)
  const settings = {
    defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/')),
    ...(opts.settings ?? {})
  }
  const metadataStore = metadataStoreOf(p)
  for (const [id, value] of Object.entries(opts.metadata ?? {})) {
    metadataStore.set(id, value)
  }
  // The store writes above are the seed, not a step's file change: the baseline starts after them.
  const files = seedFiles(p, { ...LIBRARY_FOLDERS, ...(opts.files ?? {}) })
  const library = Object.entries(opts.library ?? {})
  const libraryState = createTestSteamLibraryState(
    homeIn(library, p.home) as never
  )
  for (const id of opts.failedThisSession ?? []) {
    libraryState.library.applyBridgeFailedReply(1, id, true)
  }
  if (opts.metadataFetch) {
    libraryState.pendingFetches.add(opts.metadataFetch.appId)
  }
  const steamSession = {
    ...createTestSteamSession(p.rustDeps),
    libraryState
  }
  const bottleReady = opts.bottleReady ?? true
  const crossoverInstalled = opts.crossoverInstalled ?? true
  const monitorPhase = opts.monitorPhase ?? null
  const sessionRefusal = opts.sessionRefusal ?? null
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession,
    steamBottle: {
      isBottleReady: () => bottleReady,
      isCrossoverInstalled: () => Promise.resolve(crossoverInstalled),
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      persistedWineBins: () => []
    },
    steamUser: {
      acquireAuthenticated: () =>
        Promise.resolve(
          sessionRefusal === null
            ? { ok: true, release: () => undefined }
            : { ok: false, reason: sessionRefusal }
        )
    },
    steamLaunchRuntime: {
      monitors: { getBottleProcessMonitorPhase: () => monitorPhase },
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    libraryManagers: {
      steam: {
        getListOfGames: () => [...libraryState.library.values()],
        getGame: (id: string) => ({
          getGameInfo: () => libraryState.library.get(id) ?? { title: '' }
        })
      }
    },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    openExternal: { openExternal: (url: string) => p.openExternal(url) },
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  return {
    deps,
    fetch: opts.metadataFetch,
    seed: {
      config: {
        settings,
        paths: {
          userHome: paths.userHome,
          builtBridgeShim64Path: paths.builtBridgeShim64Path,
          fixesPath: paths.fixesPath,
          bundledFixesPath: paths.bundledFixesPath,
          localFixesPath: paths.localFixesPath
        }
      },
      library: Object.fromEntries(library),
      metadata: opts.metadata ?? {},
      files,
      bridge: {
        failedThisSession: opts.failedThisSession ?? [],
        metadataFetch: opts.metadataFetch ?? null,
        bottleReady,
        crossoverInstalled,
        monitorPhase,
        sessionRefusal
      }
    }
  }
}

/**
 * The owner's `steamlib_mac_arch` `seedKnownFix` (gamelib-steamlib `mac_arch.rs` `seed_known_fix`): a hint seeds
 * `mac_arch: '32'` / `mac_arch_source: 'known-fix'` unless already seeded; no hint retracts an unverified seed to
 * `'unknown'`. Answers the library entry (with its `mac_arch`) or null.
 */
function scriptMacArchOwner(p: SteamLaunchOracleProfile, w: RouteWorld): void {
  const store = metadataStoreOf(p)
  let rev = 100
  p.scriptRust('steamlib_mac_arch', (args: unknown[]) => {
    const a = args[0] as { appId: string; op: string; saysMac32?: boolean }
    const existing = store.get(a.appId)
    const library = w.deps.steamSession.libraryState.library
    const entry = library.get(a.appId) as Record<string, unknown> | undefined
    const seeded =
      existing?.mac_arch === '32' && existing?.mac_arch_source === 'known-fix'
    const reply = (macArch?: string) => ({
      rev: ++rev,
      entry: entry ? (macArch ? { ...entry, mac_arch: macArch } : entry) : null
    })
    if (a.saysMac32 === true) {
      if (seeded) return reply()
      store.set(a.appId, {
        ...(existing ?? { art_cover: '', art_square: '', extra: { reqs: [] } }),
        mac_arch: '32',
        mac_arch_source: 'known-fix'
      })
      return reply('32')
    }
    if (
      existing?.mac_arch_source === 'known-fix' &&
      existing?.mac_arch_verified !== true
    ) {
      const { mac_arch_source: _dropped, ...rest } = existing
      store.set(a.appId, { ...rest, mac_arch: 'unknown' })
      return reply('unknown')
    }
    return reply()
  })
}

/**
 * Runs `fn` with `ensurePlatformsCaptured`'s 100 ms poll driven from the pinned clock: each poll tick
 * advances the date by 100 ms, and the in-flight metadata fetch lands (its entry written, its appId
 * drained from `pendingFetches`) on the first tick at or past `landsAtMs`. Other timers stay real.
 */
async function withMetadataPoll<T>(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  fn: () => Promise<T>
): Promise<T> {
  const realSetTimeout = global.setTimeout
  const fetch = w.fetch
  const startAt = p.atMs()
  const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
    cb: () => void,
    ms?: number
  ) => {
    if (ms !== 100) return realSetTimeout(cb, ms)
    return realSetTimeout(() => {
      p.advance(100)
      if (
        fetch &&
        w.deps.steamSession.libraryState.pendingFetches.has(fetch.appId) &&
        p.atMs() - startAt >= fetch.landsAtMs
      ) {
        metadataStoreOf(p).set(fetch.appId, fetch.entry)
        w.deps.steamSession.libraryState.pendingFetches.delete(fetch.appId)
      }
      cb()
    }, 0)
  }) as never)
  try {
    return await fn()
  } finally {
    spy.mockRestore()
  }
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** What a terminal stub was handed. */
interface Terminal {
  name: string
  args: unknown
}

/** The appId's `steam_metadata` entry now, or null. */
const metadataNow = (p: SteamLaunchOracleProfile, appId: unknown) =>
  typeof appId === 'string' ? (metadataStoreOf(p).get(appId) ?? null) : null

/** Lets fire-and-forget sends land in their step. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

async function step(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  op: string,
  input: Record<string, unknown>,
  run: () => Promise<unknown>
): Promise<GoldenStep> {
  const answer = await withMetadataPoll(p, w, run)
  await settle()
  return recordStep(p, op, input, {
    answer,
    metadata: metadataNow(p, input.appId)
  })
}

const game = (w: RouteWorld, appId: string): SteamGame =>
  new SteamGame(appId, w.deps)

/** `bridge-route`: `getBridgeRouteVerdict(deps, appId, windowsBuildChosen)`. */
const bridgeRouteStep = (
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: unknown; windowsBuildChosen?: unknown }
) =>
  step(p, w, 'bridge-route', input, () =>
    getBridgeRouteVerdict(w.deps, input.appId, input.windowsBuildChosen)
  )

/** `bottle-eligible`: `getSteamBottleEligibilityVerdict(deps, appId)`. */
const bottleEligibleStep = (
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: unknown }
) =>
  step(p, w, 'bottle-eligible', input, () =>
    getSteamBottleEligibilityVerdict(w.deps, input.appId)
  )

/** `is-native`: `SteamGame.isNative()`. */
const isNativeStep = (
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: string }
) =>
  step(p, w, 'is-native', input, () =>
    Promise.resolve(game(w, input.appId).isNative())
  )

/** `clear-stale`: `clearStaleBridgeVerdict(game)` and the `.bridge` scan clears it made. */
async function clearStaleStep(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: string }
): Promise<GoldenStep> {
  const clears = jest.spyOn(bridgeVerdict, 'clearBridgeScanVerdict')
  try {
    return await step(p, w, 'clear-stale', input, () => {
      eligibility.clearStaleBridgeVerdict(game(w, input.appId))
      return Promise.resolve({ scanClears: clears.mock.calls.length })
    })
  } finally {
    clears.mockRestore()
  }
}

/**
 * The route answer every shell op records: the terminal it reached (or `null`), the user notice it
 * sent, whether it deferred to setup, and the Windows-via-bottle flag that routed it.
 */
function routeAnswer(
  terminals: Terminal[],
  emits: Array<{ channel: string; args: unknown[] }>,
  forceWindowsViaBottle: boolean,
  own: Record<string, unknown>
) {
  const notice =
    emits.find((e) => e.channel === 'steamBridgeRouteNotice')?.args[0] ?? null
  const setup = emits.some((e) => e.channel === 'steamBottleSetupRequired')
  const terminal =
    terminals.length > 0 ? terminals[terminals.length - 1]! : null
  return {
    route:
      terminal?.name ??
      (notice !== null ? 'notice' : setup ? 'bottle-setup' : 'none'),
    forceWindowsViaBottle,
    notice,
    deferredToSetup:
      own.deferredToSetup === true || (setup && own.refused === true),
    terminal,
    ...own
  }
}

/** Spies a module export as a named terminal that answers `reply`. */
function stubTerminal<M extends object>(
  terminals: Terminal[],
  mod: M,
  key: keyof M & string,
  name: string,
  reply: (args: unknown[]) => unknown,
  record: (args: unknown[]) => unknown = () => null
) {
  return jest.spyOn(mod, key as never).mockImplementation(((
    ...args: unknown[]
  ) => {
    terminals.push({ name, args: record(args) })
    return Promise.resolve(reply(args))
  }) as never)
}

/** The emits a shell op makes, peeked before `recordStep` takes them. */
function peekEmits(p: SteamLaunchOracleProfile, w: RouteWorld) {
  const seen: Array<{ channel: string; args: unknown[] }> = []
  ;(w.deps as { sendFrontendMessage: unknown }).sendFrontendMessage = (
    channel: string,
    ...args: unknown[]
  ) => {
    seen.push({ channel, args })
    return p.sendFrontendMessage(channel, ...args)
  }
  return seen
}

/** `install-route`: `install(game, args)` with every terminal stubbed. */
async function installRouteStep(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: string; args?: Record<string, unknown> }
): Promise<GoldenStep> {
  const terminals: Terminal[] = []
  const emits = peekEmits(p, w)
  let forced = false
  const realRoute = eligibility.bridgeRoute
  const spies = [
    jest.spyOn(eligibility, 'bridgeRoute').mockImplementation((g, o) => {
      forced = o?.windowsBuildChosen === true
      return realRoute(g, o)
    }),
    stubTerminal(
      terminals,
      installFlight,
      'installDepotDownload',
      'depot',
      () => ({ status: 'done' }),
      (a) => {
        const o = a[2] as Record<string, unknown>
        return {
          os: o.os,
          targetSteamappsDirOverride: o.targetSteamappsDirOverride ?? null,
          pollerSource: o.pollerSource ?? null
        }
      }
    ),
    stubTerminal(
      terminals,
      installBridge,
      'installBridgeGame',
      'bridge-install',
      () => ({ status: 'done' })
    ),
    stubTerminal(
      terminals,
      installShims,
      'steaminstallHandoff',
      'handoff',
      () => ({ result: { status: 'done' } }),
      (a) => a[1]
    )
  ]
  try {
    return await step(p, w, 'install-route', input, async () => {
      const result = await install(game(w, input.appId), {
        path: '',
        platformToInstall: 'Mac',
        ...(input.args ?? {})
      } as unknown as InstallArgs)
      await settle()
      return routeAnswer(terminals, emits, forced, {
        status: result.status,
        deferredToSetup: result.deferredToSetup === true,
        ...(result.error !== undefined ? { error: result.error } : {})
      })
    })
  } finally {
    for (const s of spies) s.mockRestore()
  }
}

/** `uninstall-route`: `uninstall(game, args)` with every terminal stubbed. */
async function uninstallRouteStep(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: string }
): Promise<GoldenStep> {
  const terminals: Terminal[] = []
  const emits = peekEmits(p, w)
  const spies = [
    stubTerminal(
      terminals,
      uninstallBridgeModule,
      'uninstallBridgeGame',
      'bridge-uninstall',
      () => ({ stdout: '', stderr: '' })
    ),
    stubTerminal(
      terminals,
      uninstallBottleModule,
      'uninstallBottleGameDirectly',
      'bottle-uninstall',
      () => ({ stdout: '', stderr: '' })
    ),
    stubTerminal(
      terminals,
      installShims,
      'steaminstallUninstallNative',
      'native-uninstall',
      () => ({ stdout: '', stderr: '' }),
      (a) => ({ mode: (a[1] as { mode: string }).mode })
    )
  ]
  try {
    return await step(p, w, 'uninstall-route', input, async () => {
      const g = game(w, input.appId)
      const result = await uninstall(g, {
        appName: input.appId,
        runner: 'steam'
      } as RemoveArgs)
      return routeAnswer(
        terminals,
        emits,
        memberReads.isForcedWindowsViaBottleFromMirror(g.deps, g.appId),
        {
          refused: result.refused === true,
          ...(result.stderr ? { stderr: result.stderr } : {})
        }
      )
    })
  } finally {
    for (const s of spies) s.mockRestore()
  }
}

/** `launch-route`: `launch(game, logWriter)` with every terminal stubbed. */
async function launchRouteStep(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: {
    appId: string
    updateGate?: 'launch' | 'abort'
    adoptionGate?: 'proceed' | 'launched' | 'opened-steam' | 'refused'
  }
): Promise<GoldenStep> {
  const terminals: Terminal[] = []
  const emits = peekEmits(p, w)
  const spies = [
    stubTerminal(
      terminals,
      bridgeLaunchGate,
      'launchBridgeGame',
      'bridge-launch',
      () => true
    ),
    stubTerminal(
      terminals,
      launchUpdateGate,
      'gateBridgeLaunchOnUpdate',
      'bridge-update-gate',
      () => input.updateGate ?? 'launch'
    ),
    stubTerminal(
      terminals,
      bottledSteam,
      'tellBottledSteamToLaunch',
      'bottled-steam-launch',
      () => ({ status: 'done' })
    ),
    stubTerminal(
      terminals,
      playAdoption,
      'gatePlayOnAdoption',
      'adoption-gate',
      () => input.adoptionGate ?? 'proceed'
    ),
    stubTerminal(
      terminals,
      steamLaunched,
      'watchSteamLaunch',
      'launch-watch',
      () => undefined
    )
  ]
  try {
    return await step(p, w, 'launch-route', input, async () => {
      const g = game(w, input.appId)
      const launched = await launch(g, {} as LogWriter)
      return {
        ...routeAnswer(
          terminals,
          emits,
          memberReads.isForcedWindowsViaBottleFromMirror(g.deps, g.appId),
          {}
        ),
        terminals: terminals.map((t) => t.name),
        launched
      }
    })
  } finally {
    for (const s of spies) s.mockRestore()
  }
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
  tag: GateTag
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<CaseRun>
}

type StepFn = (
  p: SteamLaunchOracleProfile,
  w: RouteWorld
) => Promise<GoldenStep>

/** A case of one world and its steps, in order. The auth-trigger note and the mac_arch owner are scripted. */
const routeCase = (
  id: string,
  opts: RouteWorldOpts,
  steps: StepFn[],
  extra: { tag?: GateTag; options?: SteamLaunchOracleOptions } = {}
): OracleCase => ({
  id,
  tag: extra.tag ?? 'none',
  options: extra.options,
  run: async (p) => {
    const w = routeWorld(p, opts)
    scriptMacArchOwner(p, w)
    p.scriptRust('steamsvc_note_auth_trigger', null)
    const out: GoldenStep[] = []
    for (const s of steps) out.push(await s(p, w))
    return { seed: w.seed, steps: out }
  }
})

const verdict = (bridge: Record<string, unknown>, base = WINDOWS_ONLY) => ({
  [APP]: { ...base, bridge }
})

const bridgeRoute =
  (appId: unknown = APP, windowsBuildChosen?: unknown): StepFn =>
  (p, w) =>
    bridgeRouteStep(
      p,
      w,
      windowsBuildChosen === undefined
        ? { appId }
        : { appId, windowsBuildChosen }
    )

const installRoute =
  (
    args?: Record<string, unknown>,
    before?: (p: SteamLaunchOracleProfile) => void
  ): StepFn =>
  (p, w) => {
    before?.(p)
    return installRouteStep(p, w, args ? { appId: APP, args } : { appId: APP })
  }

const uninstallRoute = (): StepFn => (p, w) =>
  uninstallRouteStep(p, w, { appId: APP })

const launchRoute =
  (
    input: Omit<Parameters<typeof launchRouteStep>[2], 'appId'> & {
      appId?: string
    } = {},
    before?: (p: SteamLaunchOracleProfile) => void
  ): StepFn =>
  (p, w) => {
    before?.(p)
    return launchRouteStep(p, w, { appId: APP, ...input })
  }

const FORCE_WINDOWS = { steamForceWindowsViaBottle: true }
const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }
const installedAt = (installPath: string) => ({
  [APP]: libraryEntry(APP, { install_path: installPath }, true)
})

const CASES: readonly OracleCase[] = [
  // ── bridge-route: the fail-closed reads (empty, non-numeric, type, precision) ──
  routeCase('route--bridge-route-read-rejects-non-numeric', {}, [
    bridgeRoute('not-numeric')
  ]),
  routeCase('route--bridge-route-read-rejects-empty', {}, [bridgeRoute('')]),
  routeCase('route--bridge-route-read-rejects-a-number', {}, [
    bridgeRoute(Number(APP))
  ]),
  routeCase('route--bridge-route-read-rejects-signed', {}, [
    bridgeRoute('-900100')
  ]),
  routeCase('route--bridge-route-u32-overflow-unknown-app', {}, [
    bridgeRoute(U32_OVERFLOW)
  ]),
  routeCase(
    'route--bridge-route-u32-overflow-windows-only',
    { metadata: { [U32_OVERFLOW]: WINDOWS_ONLY } },
    [bridgeRoute(U32_OVERFLOW)]
  ),

  // ── bridge-route: row 1, platform eligibility ──
  routeCase(
    'route--row1-mac-native-not-eligible',
    { metadata: { [APP]: MAC_NATIVE } },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row1-off-mac-not-eligible',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [bridgeRoute()],
    { options: LINUX }
  ),
  routeCase(
    'route--row1-mac-arch-32-eligible',
    { metadata: { [APP]: { ...MAC_NATIVE, mac_arch: '32' } } },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row1-known-fix-mac-arch-32-seeded-first',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: { [APP]: libraryEntry(APP) },
      files: knownFix(APP, { macArch: '32' })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row1-known-fix-mac-arch-32-intel-not-seeded',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: { [APP]: libraryEntry(APP) },
      files: knownFix(APP, { macArch: '32' })
    },
    [bridgeRoute()],
    { options: { appleSilicon: false } }
  ),
  routeCase(
    'route--row1-known-fix-seed-retracted-when-hint-gone',
    {
      metadata: {
        [APP]: { ...MAC_NATIVE, mac_arch: '32', mac_arch_source: 'known-fix' }
      },
      library: { [APP]: libraryEntry(APP) }
    },
    [bridgeRoute()]
  ),

  // ── bridge-route: rows 2-11 and the pairs that touch ──
  routeCase(
    'route--row2-failed-this-session',
    { metadata: { [APP]: WINDOWS_ONLY }, failedThisSession: [APP] },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row2-beats-row3-user-forced-bottle',
    {
      metadata: verdict({ userRoute: 'bottle' }),
      failedThisSession: [APP]
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row2-beats-row4-ceg',
    { metadata: verdict({ drm: 'ceg' }), failedThisSession: [APP] },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row3-user-forced-bottle',
    { metadata: verdict({ userRoute: 'bottle' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row3-beats-row4-ceg',
    { metadata: verdict({ userRoute: 'bottle', drm: 'ceg' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row4-detected-ceg-notice',
    { metadata: verdict({ drm: 'ceg' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row4-detected-ceg-acknowledged',
    { metadata: verdict({ drm: 'ceg', noticeAcknowledgedFor: 'known-bad' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row4-known-fix-ceg',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      files: knownFix(APP, { drm: 'ceg' })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row4-ceg-user-forced-bridge-falls-to-row6',
    { metadata: verdict({ drm: 'ceg', userRoute: 'bridge' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row4-beats-row5-ceg-x64-no-shim',
    { metadata: verdict({ drm: 'ceg', steamApi: 'x64' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row5-win64-no-shim',
    { metadata: verdict({ steamApi: 'x64' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row5-beats-row6-user-forced-bridge',
    { metadata: verdict({ steamApi: 'x64', userRoute: 'bridge' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row5-x64-scan-miss-carries-symbols',
    {
      metadata: verdict({ scan: scan('miss', 'x64', [UNCOVERED, COVERED]) })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row5-shim-present-falls-to-pending-scan',
    {
      metadata: verdict({ steamApi: 'x64' }),
      files: { [SHIM64]: 'MZ' }
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row6-user-forced-bridge-with-miss',
    {
      metadata: verdict({
        userRoute: 'bridge',
        scan: scan('miss', 'x86', [UNCOVERED])
      })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-scan-miss-order-kept',
    {
      metadata: verdict({
        scan: scan('miss', 'x86', [UNCOVERED, COVERED, X64_ONLY])
      })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-x86-miss-of-x64-only-symbol-not-covered',
    { metadata: verdict({ scan: scan('miss', 'x86', [X64_ONLY]) }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-scan-miss-acknowledged',
    {
      metadata: verdict({
        scan: scan('miss', 'x86', [UNCOVERED]),
        noticeAcknowledgedFor: 'scan-miss'
      })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-scan-miss-steamstub-owes-no-notice',
    {
      metadata: verdict({
        scan: scan('miss', 'x86', [UNCOVERED], { drmWrapper: 'steamstub' })
      })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-beats-row8-seed',
    {
      metadata: {
        [SEED_APP]: {
          ...WINDOWS_ONLY,
          bridge: { scan: scan('miss', 'x86', [UNCOVERED]) }
        }
      }
    },
    [bridgeRoute(SEED_APP)]
  ),
  routeCase(
    'route--row7-covered-miss-falls-to-pending-scan',
    { metadata: verdict({ scan: scan('miss', 'x86', [COVERED]) }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row7-x64-miss-covered-with-shim',
    {
      metadata: verdict({ scan: scan('miss', 'x64', [X64_ONLY]) }),
      files: { [SHIM64]: 'MZ' }
    },
    [bridgeRoute()]
  ),
  routeCase('route--row8-seed', { metadata: { [SEED_APP]: WINDOWS_ONLY } }, [
    bridgeRoute(SEED_APP)
  ]),
  routeCase(
    'route--row8-beats-row9-no-steam-api',
    {
      metadata: {
        [SEED_APP]: { ...WINDOWS_ONLY, bridge: { steamApi: 'none' } }
      }
    },
    [bridgeRoute(SEED_APP)]
  ),
  routeCase(
    'route--row9-no-steam-api',
    { metadata: verdict({ steamApi: 'none' }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row9-beats-row10-scan-clean',
    {
      metadata: verdict({ steamApi: 'none', scan: scan('clean', 'x86', []) })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row10-scan-clean',
    { metadata: verdict({ scan: scan('clean', 'x86', []) }) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row11-pending-scan',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [bridgeRoute()]
  ),
  routeCase(
    'route--row11-malformed-verdict-reads-never-scanned',
    {
      metadata: verdict({ scan: { status: 'partial' }, userRoute: 'nowhere' })
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--verdict-asked-twice-answers-the-same',
    { metadata: verdict({ scan: scan('miss', 'x86', [UNCOVERED]) }) },
    [bridgeRoute(), bridgeRoute()]
  ),

  // ── bridge-route: installedIn (LOCATION) and the Windows-build choice ──
  routeCase(
    'route--installed-in-bridge-bottle',
    { metadata: { [APP]: WINDOWS_ONLY }, files: bridgeBottleFiles(APP) },
    [bridgeRoute()]
  ),
  routeCase(
    'route--installed-in-bottled-steam',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      library: { [APP]: libraryEntry(APP, {}, true) }
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--windows-build-chosen-on-mac-native',
    { metadata: { [APP]: MAC_NATIVE } },
    [bridgeRoute(APP, true)]
  ),
  routeCase(
    'route--windows-build-chosen-no-windows-depot',
    { metadata: { [APP]: { ...MAC_NATIVE, is_windows_native: false } } },
    [bridgeRoute(APP, true)]
  ),
  routeCase(
    'route--windows-build-chosen-not-boolean-ignored',
    { metadata: { [APP]: MAC_NATIVE } },
    [bridgeRoute(APP, 'true')]
  ),
  routeCase(
    'route--windows-build-chosen-off-mac-ignored',
    { metadata: { [APP]: MAC_NATIVE } },
    [bridgeRoute(APP, true)],
    { options: LINUX }
  ),
  routeCase(
    'route--forced-windows-located-in-bridge-bottle',
    {
      metadata: { [APP]: { ...MAC_NATIVE, forcedWindowsViaBottle: true } },
      files: bridgeBottleFiles(APP)
    },
    [bridgeRoute()]
  ),
  routeCase(
    'route--forced-windows-not-in-bridge-bottle',
    { metadata: { [APP]: { ...MAC_NATIVE, forcedWindowsViaBottle: true } } },
    [bridgeRoute()]
  ),

  // ── bridge-route: the 15 s platform-capture bound (boundary) ──
  ...[14_999, 15_000, 15_001].map((landsAtMs) =>
    routeCase(
      `route--platform-capture-lands-at-${landsAtMs}ms`,
      {
        library: { [APP]: libraryEntry(APP) },
        metadata: { [APP]: { platformsCaptured: false } },
        metadataFetch: { appId: APP, landsAtMs, entry: WINDOWS_ONLY }
      },
      [bridgeRoute()]
    )
  ),

  // ── bottle-eligible and is-native ──
  routeCase('route--bottle-eligible-rejects-non-numeric', {}, [
    (p, w) => bottleEligibleStep(p, w, { appId: '900100x' })
  ]),
  routeCase(
    'route--bottle-eligible-windows-only',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [(p, w) => bottleEligibleStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--bottle-eligible-forced-windows',
    { metadata: { [APP]: { ...MAC_NATIVE, forcedWindowsViaBottle: true } } },
    [(p, w) => bottleEligibleStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--bottle-eligible-mac-native',
    { metadata: { [APP]: MAC_NATIVE } },
    [(p, w) => bottleEligibleStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--is-native-mac-native',
    { metadata: { [APP]: MAC_NATIVE } },
    [(p, w) => isNativeStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--is-native-windows-only',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [(p, w) => isNativeStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--is-native-forced-windows',
    { metadata: { [APP]: { ...MAC_NATIVE, forcedWindowsViaBottle: true } } },
    [(p, w) => isNativeStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--is-native-uncaptured',
    { metadata: { [APP]: { platformsCaptured: false } } },
    [(p, w) => isNativeStep(p, w, { appId: APP })]
  ),
  routeCase(
    'route--is-native-off-mac',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [(p, w) => isNativeStep(p, w, { appId: APP })],
    { options: LINUX }
  ),

  // ── clear-stale: the D-51-07 auto-clear writes at most once (idempotency) ──
  routeCase(
    'route--clear-stale-covered-miss-clears-once',
    { metadata: verdict({ scan: scan('miss', 'x86', [COVERED]) }) },
    [
      (p, w) => clearStaleStep(p, w, { appId: APP }),
      (p, w) => clearStaleStep(p, w, { appId: APP })
    ]
  ),
  routeCase(
    'route--clear-stale-uncovered-miss-kept',
    { metadata: verdict({ scan: scan('miss', 'x86', [UNCOVERED]) }) },
    [(p, w) => clearStaleStep(p, w, { appId: APP })]
  ),

  // ── install-route ──
  routeCase(
    'route--install-native-handoff',
    {
      metadata: { [APP]: MAC_NATIVE },
      settings: { enableSteamNativeInstall: false }
    },
    [installRoute()]
  ),
  routeCase(
    'route--install-native-depot',
    { metadata: { [APP]: MAC_NATIVE } },
    [installRoute()]
  ),
  routeCase(
    'route--install-off-mac-native-depot',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [installRoute()],
    { options: LINUX }
  ),
  routeCase(
    'route--install-bridge-after-prescreen',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [
      installRoute(undefined, (p) =>
        p.scriptRust('steaminstall_prescreen', 'x86')
      )
    ]
  ),
  routeCase(
    'route--install-prescreen-x64-no-shim-notice',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [
      installRoute(undefined, (p) =>
        p.scriptRust('steaminstall_prescreen', 'x64')
      )
    ]
  ),
  routeCase(
    'route--install-prescreen-session-refused',
    { metadata: { [APP]: WINDOWS_ONLY }, sessionRefusal: 'signed-out' },
    [installRoute()]
  ),
  routeCase(
    'route--install-bridge-scan-miss-notice',
    { metadata: verdict({ scan: scan('miss', 'x86', [UNCOVERED]) }) },
    [installRoute()]
  ),
  routeCase(
    'route--install-clears-covered-miss-before-routing',
    {
      metadata: verdict({
        steamApi: 'x86',
        scan: scan('miss', 'x86', [COVERED])
      })
    },
    [installRoute()]
  ),
  routeCase(
    'route--install-ceg-notice',
    { metadata: verdict({ drm: 'ceg' }) },
    [installRoute()]
  ),
  routeCase(
    'route--install-ceg-acknowledged-bottle-depot',
    { metadata: verdict({ drm: 'ceg', noticeAcknowledgedFor: 'known-bad' }) },
    [installRoute()]
  ),
  routeCase(
    'route--install-bottle-not-ready-setup',
    { metadata: verdict({ userRoute: 'bottle' }), bottleReady: false },
    [installRoute()]
  ),
  routeCase(
    'route--install-crossover-missing-bottle-route',
    { metadata: verdict({ userRoute: 'bottle' }), crossoverInstalled: false },
    [installRoute()]
  ),
  routeCase(
    'route--install-crossover-missing-bridge-route-proceeds',
    { metadata: verdict({ steamApi: 'x86' }), crossoverInstalled: false },
    [installRoute()]
  ),
  routeCase(
    'route--install-forced-windows-accepted',
    { metadata: { [APP]: { ...MAC_NATIVE, bridge: { steamApi: 'x86' } } } },
    [installRoute(FORCE_WINDOWS)]
  ),
  routeCase(
    'route--install-forced-windows-rejected-uncaptured-depot',
    { metadata: { [APP]: { platformsCaptured: true, is_mac_native: true } } },
    [installRoute(FORCE_WINDOWS)]
  ),
  routeCase(
    'route--install-forced-windows-rejected-off-mac',
    { metadata: { [APP]: MAC_NATIVE } },
    [installRoute(FORCE_WINDOWS)],
    { options: LINUX }
  ),
  routeCase(
    'route--install-forced-windows-ceg-notice-replays-choice',
    { metadata: { [APP]: { ...MAC_NATIVE, bridge: { drm: 'ceg' } } } },
    [installRoute(FORCE_WINDOWS)]
  ),
  routeCase(
    'route--install-bottled-copy-keeps-bottle-route',
    {
      metadata: verdict({ steamApi: 'x86' }),
      library: {
        [APP]: libraryEntry(APP, {
          steamResumeTargetSteamappsDir: `<HOME>/${BOTTLE_STEAMAPPS}`
        })
      }
    },
    [installRoute()]
  ),
  routeCase(
    'route--install-bottled-copy-user-forced-bridge-stays-bridge',
    {
      metadata: verdict({ steamApi: 'x86', userRoute: 'bridge' }),
      library: {
        [APP]: libraryEntry(APP, {
          steamResumeTargetSteamappsDir: `<HOME>/${BOTTLE_STEAMAPPS}`
        })
      }
    },
    [installRoute()]
  ),
  routeCase(
    'route--install-resume-pending-runs-resume-first',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: { [APP]: libraryEntry(APP, { steamResumePending: true }) }
    },
    [
      installRoute(undefined, (p) =>
        p.scriptRust('steaminstall_resume', { status: 'nothing-to-resume' })
      )
    ]
  ),
  routeCase(
    'route--install-mac-arch-32-orphan-check',
    {
      metadata: {
        [APP]: { ...MAC_NATIVE, mac_arch: '32', bridge: { steamApi: 'x86' } }
      }
    },
    [
      installRoute(undefined, (p) =>
        p.scriptRust('steampoll_acf_read_state', { state: 'absent' })
      )
    ]
  ),

  // ── uninstall-route ──
  routeCase(
    'route--uninstall-bridge-bottle',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      files: bridgeBottleFiles(APP),
      library: { [APP]: libraryEntry(APP, {}, true) }
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-bottle-not-ready-setup',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      bottleReady: false,
      library: { [APP]: libraryEntry(APP, {}, true) }
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-bottle-root',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      library: installedAt(`<HOME>/${BOTTLE_STEAMAPPS}/common/Oracle Game`)
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-native-gamelib-delete',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: installedAt(`<HOME>/${STEAMAPPS}/common/Oracle Game`)
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-native-delegate',
    {
      metadata: { [APP]: MAC_NATIVE },
      settings: { enableSteamNativeDelete: false },
      library: installedAt(`<HOME>/${STEAMAPPS}/common/Oracle Game`)
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-refused-no-install-path',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: { [APP]: libraryEntry(APP, {}, true) }
    },
    [uninstallRoute()]
  ),
  routeCase(
    'route--uninstall-refused-outside-known-roots',
    {
      metadata: { [APP]: MAC_NATIVE },
      library: installedAt('<HOME>/Games/Elsewhere/Oracle Game')
    },
    [uninstallRoute()]
  ),

  // ── launch-route ──
  routeCase(
    'route--launch-native-rungameid',
    { metadata: { [APP]: MAC_NATIVE } },
    [launchRoute()],
    { tag: 'refresh-during-install' }
  ),
  routeCase(
    'route--launch-native-off-mac',
    { metadata: { [APP]: WINDOWS_ONLY } },
    [launchRoute()],
    { tag: 'refresh-during-install', options: LINUX }
  ),
  routeCase(
    'route--launch-native-adoption-restart-launched',
    { metadata: { [APP]: MAC_NATIVE } },
    [launchRoute({ adoptionGate: 'launched' })],
    { tag: 'mac-steam-managed' }
  ),
  routeCase(
    'route--launch-native-adoption-opened-steam',
    { metadata: { [APP]: MAC_NATIVE } },
    [launchRoute({ adoptionGate: 'opened-steam' })],
    { tag: 'mac-steam-managed' }
  ),
  routeCase(
    'route--launch-native-adoption-refused',
    { metadata: { [APP]: MAC_NATIVE } },
    [launchRoute({ adoptionGate: 'refused' })],
    { tag: 'mac-steam-managed' }
  ),
  routeCase(
    'route--launch-bottle-single-flight',
    { metadata: { [APP]: WINDOWS_ONLY }, monitorPhase: 'running' },
    [launchRoute()]
  ),
  routeCase(
    'route--launch-bridge-bottle',
    { metadata: { [APP]: WINDOWS_ONLY }, files: bridgeBottleFiles(APP) },
    [launchRoute()]
  ),
  routeCase(
    'route--launch-bridge-update-gate-aborts',
    { metadata: { [APP]: WINDOWS_ONLY }, files: bridgeBottleFiles(APP) },
    [launchRoute({ updateGate: 'abort' })]
  ),
  routeCase(
    'route--launch-bridge-failed-this-session-retries-bridge',
    {
      metadata: { [APP]: WINDOWS_ONLY },
      files: bridgeBottleFiles(APP),
      failedThisSession: [APP]
    },
    [launchRoute()]
  ),
  routeCase(
    'route--launch-bridge-failed-ceg-falls-to-bottled-steam',
    {
      metadata: verdict({ drm: 'ceg' }),
      files: bridgeBottleFiles(APP),
      failedThisSession: [APP]
    },
    [
      launchRoute({}, (p) =>
        p.scriptRust('engine_preflight_crossover', { kind: 'healthy' })
      )
    ]
  ),
  routeCase(
    'route--launch-bottle-not-ready-setup',
    { metadata: { [APP]: WINDOWS_ONLY }, bottleReady: false },
    [launchRoute()]
  ),
  routeCase(
    'route--launch-forced-windows-bridge-bottle',
    {
      metadata: { [APP]: { ...MAC_NATIVE, forcedWindowsViaBottle: true } },
      files: bridgeBottleFiles(APP)
    },
    [launchRoute()]
  ),
  routeCase('route--launch-non-numeric-app', {}, [
    launchRoute({ appId: 'not-numeric' })
  ])
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, ROUTE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, ROUTE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, ROUTE_FLOOR)
  })
})
