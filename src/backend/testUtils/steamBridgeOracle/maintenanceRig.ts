/**
 * The maintenance rig for the Phase 95.3 bridge oracles (95.3-01): the arrangement the `update_flow`, `verify_flow`
 * and `uninstall_flow` recorders drove the real `updateBridgeGame` (`updateBridge.ts`), the TS bridge verify and the
 * TS bridge uninstall through (the uninstall was deleted in 95.3-15 and the verify in 95.3-16, each with its recorder;
 * their goldens stay and `golden_uninstall` and `golden_verify` replay them), on a `withSteamBridgeOracleProfile` fake
 * HOME. One rig served all three, so a later recorder adds cases and never edits this file. It goes (with its test)
 * once the update_flow recorder is deleted (95.3-17).
 *
 * What it builds, and what it leaves real:
 *  - the game handle: `appId`, `getGameInfo` / `findGameInfo` over the seeded mirror entry, a `restorePinEngine`
 *    that records the pin and answers `null` (it cannot download), and `deps`, a `ManagerDeps` over the profile
 *    (`createTestManagerDeps`): `requestRustInvoke`, `sendFrontendMessage`, `appRuntime.events`, `notifications`,
 *    `paths` and the stores are the profile's, so every Rust call, frame, bus event and toast of the run lands in
 *    the step's recording. The handle is typed structurally here and cast by the oracle test, so this file
 *    imports none of the three flows nor `SteamGameHandle` (an importer of either would change the port-complete
 *    and schedule walks).
 *  - the session cluster is real (`createTestSteamSession`): the library mirror (a `seed` writes the title and the
 *    cached update state through the one test seam), the in-flight join table (no Rust is wired into it, so it
 *    sends no `steamlib_session_native` push) and `bridgeLaunchesInFlight`. `setInFlight` puts an entry in
 *    `nativeInstallsInFlight`; the abort registry is real, so a cancel is a real `AbortController`.
 *  - `steamLaunchRuntime` is the real runtime with one member over it: `monitors.getBottleProcessMonitorPhase`
 *    answers the phase `setRunning` set. `drmRunners` is the real, empty registry: no DRM runner, so the bottle's
 *    settings are the stock CrossOver ones.
 *  - `steamProcesses.drm.prefetchDrmDownloads` records one `drm_prefetch` pseudo entry in the ordered `rust` list
 *    through `profile.recordRust` and resolves. The entry carries `{ appId, drmWrapper, cegMarkers }` and no path
 *    (the TS argument also holds `appFolder`, a host path), so a Rust replay can hold its prefetch to it.
 *  - the free-disk read (`getDiskInfo`'s `df -P -k <dir>` through `deps.runner`) is answered from the scripted free
 *    bytes and recorded as one `disk_free` pseudo entry `{ path }` with reply `{ freeBytes }`, so its position
 *    against `steaminstall_cancel` is kept in the ordered `rust` list. No other process run is answered: the rig
 *    spawns nothing for real and an unscripted run rejects by name.
 *  - the bottle, the game folder and the `steam_metadata.<appId>` entry are real files and a real store over the
 *    fake HOME (`seed`).
 *
 * Nothing is mocked at module level. A Rust channel the run makes that the case did not script rejects by name
 * (the harness's rule), so a case lists every channel the TS touches.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { join } from 'path'
import type { GameInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import type { EnginePin, NonCrossoverEngine } from 'common/types/engine'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import type { ManagerDeps } from 'backend/services/types'
import type { InstallResult } from 'common/types/game_manager'
import type { SteamUpdateState } from 'backend/storeManagers/steam/mirror/updateTypes'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import {
  seedSteamUpdateState,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { seedBridgeBottle } from './fixtureTrees'
import { buildTree, type TreeEntry } from './treeSpec'
import { seedFiles, type SteamBridgeOracleProfile } from './harness'

/** The channel the DRM prefetch is recorded under (a pseudo entry, as `wine_run_command` was). */
export const DRM_PREFETCH = 'drm_prefetch'

/** The channel the free-disk read is recorded under (a pseudo entry: the TS asks `df`, the Rust op asks the port). */
export const DISK_FREE = 'disk_free'

/** What the TS hands `prefetchDrmDownloads` as its first argument. */
interface DrmPrefetchArgs {
  appId: string
  appFolder: string
  drmWrapper: string
  cegMarkers: string[]
}

/** An entry of `nativeInstallsInFlight`: the run another caller started, and whether it is tearing down. */
export interface MaintenanceInFlight {
  promise: Promise<InstallResult>
  aborted: boolean
}

/**
 * The members of `SteamGameHandle` the three flows read, typed here so the rig does not import the handle.
 * The oracle test casts it (`as unknown as SteamGameHandle`).
 */
export interface MaintenanceHandle {
  readonly appId: string
  readonly deps: ManagerDeps
  getGameInfo(): GameInfo
  findGameInfo(): SteamGameInfo | undefined
  restorePinEngine: (pin: EnginePin) => Promise<NonCrossoverEngine | null>
}

/** The options of `seed`. */
export interface MaintenanceSeedOptions {
  /** The folder name under `steamapps/common`. */
  installdir: string
  /** The declarative game tree (`treeSpec.ts`), built under the game folder; recorded in `seed.config`. */
  tree?: readonly TreeEntry[]
  /** The `steam_metadata.<appId>` entry the case starts from, or null for none. Default null. */
  metadata?: Record<string, unknown> | null
  /** The owner's cached update state for the app, or null for none. Default null. */
  updateState?: SteamUpdateState | null
  /** False lays no per-game bottle (an uninstall of an absent bottle). Default true. */
  bottle?: boolean
}

export interface MaintenanceSeeded {
  bottleDir: string
  gameDir: string
  /** `<bottle>/drive_c/Program Files (x86)/Steam/steamapps`: where the install's ACF lives. */
  steamappsDir: string
  /** The `seed.config` members this rig contributes: a replay rebuilds the same tree from them. */
  config: {
    appId: string
    installdir: string
    title: string
    tree: TreeEntry[]
    bottle: boolean
  }
  /** The `seed.library` this rig contributes: the mirror entry, keyed by app id. */
  library: Record<string, unknown>
  /** The `seed.stores` this rig contributes. */
  stores: {
    steam_metadata: Record<string, unknown>
    steamUpdateOwner?: Record<string, unknown>
  }
}

export interface MaintenanceRig {
  readonly steamGame: MaintenanceHandle
  readonly deps: ManagerDeps
  /** Every pin `restorePinEngine` was asked for, in order. */
  readonly restoredPins: EnginePin[]
  /** Lays the ready per-game bottle, the game tree, the mirror entry, the update state and the metadata entry. */
  seed(options: MaintenanceSeedOptions): MaintenanceSeeded
  /** True makes the bottle's process monitor answer a running phase; false answers none. Default false. */
  setRunning(running: boolean): void
  /** Puts (or with null removes) the app's entry in `nativeInstallsInFlight`. */
  setInFlight(entry: MaintenanceInFlight | null): void
  /** The free bytes the `df` read answers (a whole number of KiB). */
  setFreeBytes(freeBytes: number): void
  /** `steam_metadata.<appId>` now, or null: the `metadataEntry` of a step's result. */
  metadataEntry(): unknown
}

/** The options of `createMaintenanceRig`. */
export interface MaintenanceRigOptions {
  /** The app id (numeric, synthetic). */
  appId: string
  /** The library title the mirror entry carries (every case seeds one). */
  title: string
  /** The free bytes the `df` read starts with. Default 1 TiB. */
  freeBytes?: number
}

const KIB = 1024

/** The `df -P -k` table a free-bytes figure answers: one header and one data line. */
function dfTable(freeBytes: number): string {
  const free = Math.floor(freeBytes / KIB)
  return [
    'Filesystem 1024-blocks Used Available Capacity Mounted on',
    `/dev/oracle ${free * 2} ${free} ${free} 50% /`,
    ''
  ].join('\n')
}

/**
 * Initialises the default i18next instance over the shipped `en` catalog, as the sidecar's init does, so a toast or
 * an error the flows render is recorded as the English the user reads. The calling test must `jest.unmock('i18next')`
 * first (the backend jest project shadows it with a key-echoing mock).
 */
export async function initMaintenanceI18n(localesDir: string): Promise<void> {
  // The default instance, because that is the one the flows call.
  // eslint-disable-next-line import-x/no-named-as-default-member
  await i18next.use(Backend).init({
    initImmediate: false,
    backend: {
      allowMultiLoading: false,
      loadPath: (lng: string, namespace: string) =>
        join(localesDir, ...localeFileSegments(lng, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions('en'),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
}

export function createMaintenanceRig(
  profile: SteamBridgeOracleProfile,
  options: MaintenanceRigOptions
): MaintenanceRig {
  const { appId, title } = options
  const { home, userData } = profile
  const restoredPins: EnginePin[] = []
  let running = false
  let freeBytes = options.freeBytes ?? 1024 ** 4

  const paths = createTestAppPaths(home, {
    userHome: home,
    // The derived defaults sit under `<root>/home/Games/...`, which the redaction scan reads as an account named
    // `Games`: the removal's protected roots are recorded, so they are rooted at the profile HOME itself.
    heroicInstallPath: join(home, 'Games', 'GameLib'),
    defaultWinePrefixDir: join(home, 'Games', 'GameLib', 'Prefixes'),
    defaultWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'default'),
    sharedWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'shared'),
    userData,
    steamSupportPath: join(userData, 'steam_store'),
    fixesPath: join(userData, 'fixes'),
    localFixesPath: join(userData, 'fixes', 'local'),
    bundledFixesPath: join(userData, 'bundled-fixes')
  })
  const config = createTestGlobalConfig({
    defaultSteamPath: join(home, 'Library', 'Application Support', 'Steam')
  })
  const steamSession = createTestSteamSession()
  const steamLaunchRuntime = createTestSteamLaunchRuntime({
    clock: profile.clock
  })
  const launchRuntime: ManagerDeps['steamLaunchRuntime'] = {
    ...steamLaunchRuntime,
    monitors: {
      ...steamLaunchRuntime.monitors,
      getBottleProcessMonitorPhase: () => (running ? 'running' : null)
    }
  }

  const prefetchDrmDownloads = (args: DrmPrefetchArgs): Promise<void> => {
    // The path stays out of the recording: `appFolder` is a host path, and a replay holds the call to the three
    // facts below.
    const entry = profile.recordRust(DRM_PREFETCH, [
      {
        appId: args.appId,
        drmWrapper: args.drmWrapper,
        cegMarkers: args.cegMarkers
      }
    ])
    entry.reply = null
    return Promise.resolve()
  }

  // The one process run the flows make: `getDiskInfo`'s `df -P -k <dir>`. Anything else rejects by name.
  const run = (cmd: string, argv: readonly string[]) => {
    if (cmd !== 'df') {
      return Promise.reject(
        new Error(`unscripted process run: ${[cmd, ...argv].join(' ')}`)
      )
    }
    const path = argv[argv.length - 1] ?? ''
    const entry = profile.recordRust(DISK_FREE, [{ path }])
    entry.reply = { freeBytes }
    return Promise.resolve({
      code: 0,
      signal: null,
      stdout: dfTable(freeBytes),
      stderr: '',
      timedOut: false,
      aborted: false,
      truncated: false,
      pid: undefined
    })
  }

  const deps = createTestManagerDeps({
    stores: profile.stores,
    config,
    paths,
    clock: profile.clock,
    requestRustInvoke: profile.requestRustInvoke,
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      profile.sendFrontendMessage(channel, ...args),
    notifications: profile.notifications,
    appRuntime: {
      events: profile.events
    } as unknown as ManagerDeps['appRuntime'],
    aborts: createTestAbortRegistry(),
    steamSession,
    steamBottle: createTestSteamBottle({
      stores: profile.stores,
      config,
      paths
    }),
    steamLaunchRuntime: launchRuntime,
    steamProcesses: {
      drm: { prefetchDrmDownloads }
    } as unknown as ManagerDeps['steamProcesses'],
    runner: { run } as unknown as ManagerDeps['runner']
  } as Partial<ManagerDeps>)

  const library = steamLibraryTestHandle(steamSession.libraryState)
  const entryOf = (installdir: string): Record<string, unknown> => ({
    app_name: appId,
    runner: 'steam',
    title,
    art_cover: '',
    art_square: '',
    is_installed: true,
    install: { install_path: installdir },
    canRunOffline: true
  })
  const emptyInfo = { app_name: appId, runner: 'steam', title } as const

  const steamGame: MaintenanceHandle = {
    appId,
    deps,
    getGameInfo: () => (library.get(appId) ?? emptyInfo) as unknown as GameInfo,
    findGameInfo: () => library.get(appId),
    restorePinEngine: (pin) => {
      restoredPins.push(pin)
      return Promise.resolve(null)
    }
  }

  return {
    steamGame,
    deps,
    restoredPins,
    seed: (seedOptions) => {
      const tree = [...(seedOptions.tree ?? [])]
      const withBottle = seedOptions.bottle !== false
      // Without a bottle nothing is laid, but the paths a replay names stay the same.
      const bottleDir = join(
        home,
        'Library',
        'Application Support',
        'CrossOver',
        'Bottles',
        `GameLibSteamBridge-${appId}`
      )
      const steamappsDir = join(
        bottleDir,
        'drive_c',
        'Program Files (x86)',
        'Steam',
        'steamapps'
      )
      const gameDir = join(steamappsDir, 'common', seedOptions.installdir)
      if (withBottle) {
        seedBridgeBottle(home, appId, { installdir: seedOptions.installdir })
        buildTree(home, gameDir, tree)
      }
      const metadata = seedOptions.metadata ?? null
      if (metadata !== null) {
        profile.stores.steam.steamMetadataStore.set(
          appId,
          structuredClone(metadata) as never
        )
      }
      const entry = entryOf(seedOptions.installdir)
      library.set(appId, entry as unknown as SteamGameInfo)
      const updateState = seedOptions.updateState ?? null
      if (updateState !== null) {
        seedSteamUpdateState(steamSession.libraryState, updateState)
      }
      // The seeded tree and store file are the baseline the first step's `files.created` diffs against.
      seedFiles(profile, {})
      return {
        bottleDir,
        gameDir,
        steamappsDir,
        config: {
          appId,
          installdir: seedOptions.installdir,
          title,
          tree,
          bottle: withBottle
        },
        library: { [appId]: entry },
        stores: {
          steam_metadata: metadata === null ? {} : { [appId]: metadata },
          ...(updateState === null
            ? {}
            : {
                steamUpdateOwner: {
                  [appId]: {
                    state: updateState,
                    picsAt: updateState.checkedAt
                  }
                }
              })
        }
      }
    },
    setRunning: (value) => {
      running = value
    },
    setInFlight: (entry) => {
      const table = steamSession.gameSession.nativeInstallsInFlight
      if (entry === null) table.delete(appId)
      else table.set(appId, entry)
    },
    setFreeBytes: (value) => {
      freeBytes = value
    },
    metadataEntry: () =>
      profile.stores.steam.steamMetadataStore.get(appId) ?? null
  }
}
