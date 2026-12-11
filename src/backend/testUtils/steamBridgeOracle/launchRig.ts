/**
 * The launch rig's remnant (96.2-16): the `SteamGameHandle` over the profile's fake HOME and its scripted Rust seam, and
 * the per-game bridge bottle tree. The launch recorder this rig served (`steamBridgeLaunchFlow.oracle.test.ts`) retired with
 * the TypeScript it recorded (the launch session is the Rust op's now; its goldens stay committed and replay in
 * `golden_launch_flow.rs`), so what is left is what `sessionRig.ts` (the deadline and Stop rig) and the session-monitor
 * oracle still import. 96.2-18 deletes those and this file with them.
 *
 * No wine, no CrossOver, no helper, no Steam (T-96-48). The command runner answers a wine launch with a promise that
 * never settles; the connectivity answer is the one the case scripts; the bridge bottle is a directory tree inside the
 * profile's fake HOME. Every rustInvoke goes through the harness, which rejects an unscripted channel by name.
 */
import { readdirSync, readFileSync } from 'fs'
import { join, relative, sep } from 'path'
import type { GameInfo, GameSettings, WineInstallation } from 'common/types'
import type { SteamBridgeOracleProfile } from './harness'
import { seedBridgeBottle } from './fixtureTrees'
import { RUST_STEAMBRIDGE_BOTTLE_STOP } from 'common/types/sidecarTransport'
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
import type { ManagerDeps } from 'backend/services/types'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'

/** The app the launch cases run for: a synthetic numeric id, the per-game bottle is `GameLibSteamBridge-<it>`. */
const LAUNCH_APP = '206060'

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

/** What a launch case scripts besides the Rust replies it sets on the profile. */
interface LaunchScript {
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
}

interface LaunchRig {
  handle: SteamGameHandle
  deps: ManagerDeps
}

interface LaunchBottleOptions {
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

/** The paths the launch reads: the user's home is the profile's, the app folder is `<userData>`. */
function launchPaths(profile: SteamBridgeOracleProfile) {
  return createTestAppPaths(profile.userData, {
    userHome: profile.home,
    appFolder: profile.userData,
    gamesConfigPath: join(profile.userData, 'GamesConfig')
  } as never)
}

/**
 * The `SteamGameHandle` the deadline and Stop rig runs over: the profile's scripted Rust seam, its stores and paths, a
 * scripted command runner and the scripted connectivity answer (`connectivity` is the test's own mock of
 * `backend/connectivityNow`, set here so the rig owns the answer).
 */
export function buildLaunchHandle(
  profile: SteamBridgeOracleProfile,
  script: LaunchScript,
  connectivity: jest.Mock
): LaunchRig {
  const appId = script.appId ?? LAUNCH_APP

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
  // The engine channels the Stop's wineserver stop and survivor reap reach, and the one process it spawns itself
  // (`wineserver -k`): scripted, recorded by the harness, and never a real process (T-96-48).
  scriptEngineHost(profile)
  const { spawnAsync } = createBottleSpawn(profile)
  // 96.1-08: the stop family is one Rust op (`steambridge_bottle_stop`): the Stop answers `stopped` and the three kills
  // `{ killed: true }`. What the op does to the bottle is Rust's, held by the `bottle_lifecycle` goldens.
  profile.scriptRust(RUST_STEAMBRIDGE_BOTTLE_STOP, (args: unknown) =>
    (args as [{ mode: string }])[0].mode === 'stop'
      ? { status: 'stopped' }
      : { killed: true }
  )
  const stores = profile.stores

  const realRuntime = createTestSteamLaunchRuntime({ clock: profile.clock })

  const commandRunner = {
    // The game's wrapper process lives as long as the game: this one never settles.
    runWineCommand: () => new Promise(() => undefined)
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
    steamLaunchRuntime: realRuntime,
    steamProcesses: {
      drm: {
        drmLaunchSetup: () => Promise.resolve({ status: 'not-applicable' })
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

  return { handle, deps }
}
