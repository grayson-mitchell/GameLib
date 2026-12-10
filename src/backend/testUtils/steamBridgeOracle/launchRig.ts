/**
 * The launch rig for the bridged Play oracle (Phase 96-20): the `SteamGameHandle` that `launchBridgeGameBody` runs over,
 * built from the profile's fake HOME and its scripted Rust seam.
 *
 * No wine, no CrossOver, no helper, no Steam (T-96-48). The command runner answers a wine launch with a promise that
 * never settles and records the spec it was given; the process monitors record the arguments they were started with and
 * stay silent until a case calls one of the callbacks the rig hands back; the connectivity answer is the one the case
 * scripts; the bridge bottle is a directory tree inside the profile's fake HOME. Every rustInvoke the launch makes goes
 * through the harness, which rejects an unscripted channel by name, so a call the launch makes that the rig does not
 * know fails loudly.
 *
 * The launch secret is a synthetic 64-hex string. It reaches the written `gamelib_bridge.cfg` and the recorded ensure
 * reply, so `redactLaunchSecret` replaces it with `<secret>` in everything a golden holds (T-96-49).
 */
import { existsSync, readdirSync, readFileSync } from 'fs'
import { join, relative, sep } from 'path'
import type { GameInfo, GameSettings, WineInstallation } from 'common/types'
import {
  normalisePaths,
  seedFiles,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from './harness'
import { seedBridgeBottle } from './fixtureTrees'
import {
  bottlesRootOf,
  bridgeBottleNameOf,
  createBottleSpawn,
  scriptEngineHost
} from './bottleRig'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestHostServices } from 'backend/testUtils/testHostServices'
import { createDisplayAcks } from 'backend/dialog/displayAck'
import { stubRustScan } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/stubRustScan'
import type { ScanOp } from 'backend/scanners/scanTypes'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type {
  BottleMonitorStopReason,
  BottleProcessMonitors
} from 'backend/storeManagers/steam/bottleProcessMonitor'

/** The app the launch cases run for: a synthetic numeric id, the per-game bottle is `GameLibSteamBridge-<it>`. */
export const LAUNCH_APP = '206060'

/** The launch secret of the scripted helper: 64 lowercase hex, synthetic. Never written to a golden (`<secret>`). */
export const LAUNCH_SECRET = 'ab'.repeat(32)

/** The loopback port of the scripted helper (inside 1024..65535). */
export const LAUNCH_PORT = 40123

/** The game's folder name under `steamapps/common`, and its exe. */
const LAUNCH_INSTALLDIR = 'Launch Fixture Game'
const LAUNCH_EXE = 'LaunchFixture.exe'

/** A wine installation that exists nowhere: the global default the launch settings are built from. */
const FIXTURE_WINE: WineInstallation = {
  bin: '/fixed/crossover/bin/wine',
  name: 'CrossOver (fixture)',
  type: 'crossover',
  wineserver: '/fixed/crossover/bin/wineserver'
}

/**
 * Replaces the launch secret with `<secret>` in everything `value` holds, so the golden and the written cfg lines never
 * carry it (T-96-49).
 */
function redactLaunchSecret<T>(value: T): T {
  return JSON.parse(
    JSON.stringify(value).split(LAUNCH_SECRET).join('<secret>')
  ) as T
}

/** A recorded `runWineCommand`: the data the Rust launch op takes as input (D-06). */
interface RecordedWineLaunch {
  commandParts: string[]
  startFolder: string | null
  wait: boolean | null
  protonVerb: string | null
  skipPrefixCheck: boolean | null
  /** The final launch settings the wine child runs under, reduced to the members that decide the run. */
  settings: {
    wineVersion: Pick<WineInstallation, 'bin' | 'name' | 'type' | 'wineserver'>
    wineCrossoverBottle: string | null
    winePrefix: string | null
    env: Array<{ key: string; value: string }>
  }
  /** Whether the call asked for an output sink (overlay and DRM launches do). */
  hasOutputSink: boolean
}

/** A recorded `startBottleProcessMonitor`: what the Rust monitor will be started with. */
interface RecordedMonitorStart {
  appId: string
  installPath: string
  bottleDir: string
  kind: string | null
  hasServerWatch: boolean
}

/** A recorded `drmLaunchSetup`: what the DRM-mode arm was handed (97's internals are not run). */
interface RecordedDrmSetup {
  appId: string
  bottleName: string
  exePath: string
  installRoot: string
  installdir: string
  drmWrapper: string | null
  cegMarkers: string[]
  drmExe: string
}

/** What a launch case scripts besides the Rust replies it sets on the profile. */
export interface LaunchScript {
  /** The app. Default {@link LAUNCH_APP}. */
  appId?: string
  /** The library title. Default `Launch Fixture`. */
  title?: string
  /** The Play's own connectivity reading (G25). Default online. */
  offline?: boolean
  /** The global settings the launch settings are built from. */
  settings?: Partial<GameSettings>
  /** The per-game env the game's own config holds. */
  gameEnv?: Array<{ key: string; value: string }>
  /** What `drmLaunchSetup` answers. Default `not-applicable` (the TCP arm). */
  drmSetup?:
    | { status: 'not-applicable' }
    | { status: 'error'; step: string; cause: string }
}

interface LaunchRig {
  handle: SteamGameHandle
  deps: ManagerDeps
  /** Every wine launch since the last take. */
  takeWineLaunches(): RecordedWineLaunch[]
  /** Every monitor start since the last take. */
  takeMonitorStarts(): RecordedMonitorStart[]
  /** Every DRM setup call since the last take. */
  takeDrmSetups(): RecordedDrmSetup[]
  /** The callbacks of the last monitor start, so a case can drive the session's end. */
  readonly monitorCallbacks: {
    onFirstMatch?: () => void
    onStopped?: (reason: BottleMonitorStopReason) => void
  }
}

/** The scan channels the launch's DRM probe reads, answered over the fake HOME's real files by the shared stub. */
const SCAN_CHANNELS = [
  'scan_contained_real',
  'scan_steamstub_section',
  'scan_steam_drm',
  'scan_pe_imported_dlls'
] as const

/**
 * Scripts the scan channels the launch reads (`detectLaunchDrmWrapper`, the CEG marker read) over the real files of the
 * profile, so a `.bind` exe is told from a plain one. The harness records each call in the step's `rust` list.
 */
export function scriptLaunchScans(profile: SteamBridgeOracleProfile): void {
  for (const channel of SCAN_CHANNELS) {
    profile.scriptRust(channel, (args: unknown) =>
      stubRustScan(channel as ScanOp, (args as [Record<string, string>])[0])
    )
  }
}

export interface LaunchBottleOptions {
  /**
   * The text of the exe. Default `MZ` and a plain marker: the scan stub the rig uses reads the file as text, so a
   * `.bind` marker makes it a SteamStub exe and a CEG marker a CEG one. No real PE is written (a golden's seed holds
   * text, and the Rust replay seeds the same bytes).
   */
  exe?: string
  /** Leave the exe out of the tree: the bottle is ready, the exe is gone. */
  omitExe?: boolean
  /** Extra files in the game folder, as text. */
  files?: Record<string, string>
}

/**
 * Seeds the per-game bridge bottle with the game folder and its exe, returns the exe's absolute path and the
 * `seed.files` a golden case holds. The caller runs `seedFiles(profile, {})` afterwards so the first recorded step does
 * not report the tree as created.
 */
export function seedLaunchBottle(
  profile: SteamBridgeOracleProfile,
  appId: string = LAUNCH_APP,
  options: LaunchBottleOptions = {}
): { exePath: string; seed: Record<string, string> } {
  const tree = seedBridgeBottle(profile.home, appId, {
    installdir: LAUNCH_INSTALLDIR,
    files: {
      ...(options.omitExe
        ? {}
        : { [LAUNCH_EXE]: options.exe ?? 'MZ launch fixture exe\n' }),
      ...(options.files ?? {})
    }
  })
  const root = join(bottlesRootOf(profile.home), bridgeBottleNameOf(appId))
  const seed: Record<string, string> = {}
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else {
        seed[relative(profile.home, full).split(sep).join('/')] = readFileSync(
          full,
          'utf8'
        )
          .split(profile.home)
          .join('<HOME>')
      }
    }
  }
  walk(root)
  return {
    exePath: join(tree.gameDir, LAUNCH_EXE),
    seed: Object.fromEntries(
      Object.entries(seed).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
  }
}

/** Where the app's exe lives in its per-game bottle, whether or not the tree is seeded. */
export function launchExePath(
  profile: SteamBridgeOracleProfile,
  appId: string = LAUNCH_APP
): string {
  return join(
    bottlesRootOf(profile.home),
    bridgeBottleNameOf(appId),
    'drive_c',
    'Program Files (x86)',
    'Steam',
    'steamapps',
    'common',
    LAUNCH_INSTALLDIR,
    LAUNCH_EXE
  )
}

/** The paths the launch reads: the user's home is the profile's, the app folder is `<userData>`. */
function launchPaths(profile: SteamBridgeOracleProfile) {
  return createTestAppPaths(profile.userData, {
    userHome: profile.home,
    appFolder: profile.userData,
    gamesConfigPath: join(profile.userData, 'GamesConfig')
  } as never)
}

/**
 * Writes the title's stored config with the Steam overlay switched `off` (or `on`): the user's own per-game choice, so
 * the TCP launch carries no overlay payload and the overlay preparation (97's) stays out of the case. Returns the
 * `seed.files` entry a golden holds.
 */
export function seedOverlayOverride(
  profile: SteamBridgeOracleProfile,
  appId: string,
  value: 'off' | 'on'
): Record<string, string> {
  const rel = relative(
    profile.home,
    join(launchPaths(profile).gamesConfigPath, `${appId}.json`)
  )
    .split(sep)
    .join('/')
  return seedFiles(profile, {
    [rel]: `${JSON.stringify({ [appId]: { steamOverlayOverride: value } }, null, 2)}\n`
  })
}

/**
 * Writes the title's local tier-2 known-fix profile (`<appId>-steam.profile.json`) with `profile` as its content: the
 * source of the `fix.` lines the cfg carries. Returns the `seed.files` entry a golden holds.
 */
export function seedKnownFixProfile(
  profile: SteamBridgeOracleProfile,
  appId: string,
  content: Record<string, unknown>
): Record<string, string> {
  const rel = relative(
    profile.home,
    join(launchPaths(profile).localFixesPath, `${appId}-steam.profile.json`)
  )
    .split(sep)
    .join('/')
  return seedFiles(profile, { [rel]: `${JSON.stringify(content, null, 2)}\n` })
}

/** Every `gamelib_bridge.cfg` under the app's bottle, as normalised lines (the secret as `<secret>`), sorted by path. */
export function readWrittenCfg(
  profile: SteamBridgeOracleProfile,
  appId: string = LAUNCH_APP
): Array<{ path: string; lines: string[] }> {
  const root = join(bottlesRootOf(profile.home), bridgeBottleNameOf(appId))
  const found: Array<{ path: string; lines: string[] }> = []
  const walk = (dir: string): void => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else if (entry.name === 'gamelib_bridge.cfg') {
        found.push({
          path: full,
          lines: readFileSync(full, 'utf8')
            .split('\n')
            .filter((line) => line.length > 0)
        })
      }
    }
  }
  walk(root)
  return redactLaunchSecret(
    normalisePaths(
      found.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0)),
      profile.home
    )
  )
}

/** Replaces the launch secret in a closed step, so a golden never carries it. */
export function redactStep(step: GoldenStep): GoldenStep {
  return redactLaunchSecret(step)
}

const reducedSettings = (
  settings: GameSettings
): RecordedWineLaunch['settings'] => ({
  wineVersion: {
    bin: settings.wineVersion?.bin,
    name: settings.wineVersion?.name,
    type: settings.wineVersion?.type,
    ...(settings.wineVersion?.wineserver
      ? { wineserver: settings.wineVersion.wineserver }
      : {})
  } as RecordedWineLaunch['settings']['wineVersion'],
  wineCrossoverBottle: settings.wineCrossoverBottle ?? null,
  winePrefix: settings.winePrefix ?? null,
  env: (settings.enviromentOptions ?? []).map((e) => ({
    key: e.key,
    value: e.value
  }))
})

/**
 * The `SteamGameHandle` a bridged Play runs over: the profile's scripted Rust seam, its stores and paths, a scripted
 * command runner, scripted monitors and the scripted connectivity answer (`connectivity` is the test's own mock of
 * `backend/connectivityNow`, set here so the rig owns the answer).
 */
export function buildLaunchHandle(
  profile: SteamBridgeOracleProfile,
  script: LaunchScript,
  connectivity: jest.Mock
): LaunchRig {
  const appId = script.appId ?? LAUNCH_APP
  const wineLaunches: RecordedWineLaunch[] = []
  const monitorStarts: RecordedMonitorStart[] = []
  const drmSetups: RecordedDrmSetup[] = []
  const monitorCallbacks: LaunchRig['monitorCallbacks'] = {}

  connectivity.mockImplementation(() =>
    Promise.resolve({
      offline: script.offline === true,
      source: script.offline === true ? 'no-interface' : 'dns-ok',
      elapsedMs: 0
    })
  )

  const config = createTestGlobalConfig({
    wineVersion: FIXTURE_WINE,
    enviromentOptions: [],
    ...(script.settings ?? {})
  } as never)
  const paths = launchPaths(profile)
  // The engine channels the launch's wineserver stop and survivor reap reach, and the one process it spawns itself
  // (`wineserver -k`): scripted, recorded by the harness, and never a real process (T-96-48).
  scriptEngineHost(profile)
  const { spawnAsync } = createBottleSpawn(profile)
  const stores = profile.stores

  const realRuntime = createTestSteamLaunchRuntime({ clock: profile.clock })
  const monitors: BottleProcessMonitors = {
    ...realRuntime.monitors,
    startBottleProcessMonitor: (_deps, args) => {
      monitorStarts.push({
        appId: args.appId,
        installPath: args.installPath,
        bottleDir: args.bottleDir,
        kind: args.kind ?? null,
        hasServerWatch: args.serverWatch !== undefined
      })
      monitorCallbacks.onFirstMatch = args.onFirstMatch
      monitorCallbacks.onStopped = args.onStopped
      return {
        launcherExited: () => undefined,
        cancel: () => undefined
      } as never
    },
    getBottleProcessMonitorPhase: () => 'starting',
    stopBottleProcessMonitor: () => undefined
  }

  const commandRunner = {
    runWineCommand: (spec: {
      commandParts?: string[]
      gameSettings: GameSettings
      wait?: boolean
      protonVerb?: string
      startFolder?: string
      skipPrefixCheckIKnowWhatImDoing?: boolean
      options?: { onOutput?: unknown }
    }) => {
      wineLaunches.push({
        commandParts: [...(spec.commandParts ?? [])],
        startFolder: spec.startFolder ?? null,
        wait: spec.wait ?? null,
        protonVerb: spec.protonVerb ?? null,
        skipPrefixCheck: spec.skipPrefixCheckIKnowWhatImDoing ?? null,
        settings: reducedSettings(spec.gameSettings),
        hasOutputSink: spec.options?.onOutput !== undefined
      })
      // The game's wrapper process lives as long as the game: this one never settles.
      return new Promise(() => undefined)
    }
  }

  // The in-app dialogs carry an ack id the real table draws at random; a golden needs the same bytes every run.
  const hostDialogs = createTestHostServices().dialogs
  const acks = createDisplayAcks()
  let ackCount = 0
  const dialogs = Object.assign(
    Object.create(hostDialogs) as typeof hostDialogs,
    {
      displayAcks: { ...acks, newId: () => `ack-${(ackCount += 1)}` }
    }
  )

  const gameConfigs = {
    get: () => ({
      config: { enviromentOptions: script.gameEnv } as unknown,
      getSettings: () =>
        Promise.resolve({ enviromentOptions: script.gameEnv } as unknown)
    }),
    forget: () => undefined
  }

  const deps = createTestManagerDeps({
    config,
    stores,
    paths,
    dialogs,
    spawnAsync,
    requestRustInvoke: profile.requestRustInvoke,
    sendFrontendMessage: (channel, ...args) =>
      profile.sendFrontendMessage(channel, ...args),
    notifications: {
      show: (options, callbacks) =>
        profile.notifications.show(options, callbacks)
    } as ManagerDeps['notifications'],
    onlineMonitor: createTestOnlineMonitor(),
    steamSession: createTestSteamSession(profile.rustDeps),
    steamBottle: createTestSteamBottle({ stores, config, paths }),
    steamLaunchRuntime: { ...realRuntime, monitors },
    steamProcesses: {
      drm: {
        drmLaunchSetup: (arg: RecordedDrmSetup) => {
          drmSetups.push({
            appId: arg.appId,
            bottleName: arg.bottleName,
            exePath: arg.exePath,
            installRoot: arg.installRoot,
            installdir: arg.installdir,
            drmWrapper: arg.drmWrapper ?? null,
            cegMarkers: [...(arg.cegMarkers ?? [])],
            drmExe: arg.drmExe
          })
          return Promise.resolve(
            script.drmSetup ?? { status: 'not-applicable' }
          )
        }
      }
    } as unknown as ManagerDeps['steamProcesses'],
    commandRunner: commandRunner as unknown as ManagerDeps['commandRunner'],
    gameConfigs: gameConfigs as unknown as ManagerDeps['gameConfigs']
  })

  const info = { title: script.title ?? 'Launch Fixture' } as GameInfo
  const handle: SteamGameHandle = {
    appId,
    deps,
    getGameInfo: () => info,
    findGameInfo: () => undefined,
    restorePinEngine: () => Promise.resolve(null)
  }

  return {
    handle,
    deps,
    takeWineLaunches: () => wineLaunches.splice(0),
    takeMonitorStarts: () => monitorStarts.splice(0),
    takeDrmSetups: () => drmSetups.splice(0),
    monitorCallbacks
  }
}
