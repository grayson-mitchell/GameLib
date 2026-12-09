/**
 * The install-flow rig for the Phase 95.2 bridge install oracles (95.2-01): the arrangement the
 * `install_flow` recorder drives the real `installBridgeGame` (`gameInstallBridge.ts`) through, on a
 * `withSteamBridgeOracleProfile` fake HOME.
 *
 * What it builds, and what it leaves real:
 *  - the game handle: `appId`, `getGameInfo` / `findGameInfo` over the seeded title, a `restorePinEngine`
 *    that records the pin and answers `null` (it cannot download), and `deps`, a `ManagerDeps` over the
 *    profile (`createTestManagerDeps`): `requestRustInvoke`, `sendFrontendMessage`, `appRuntime.events`,
 *    `notifications`, `paths` and the stores are the profile's, so every Rust call, frame, bus event and
 *    toast of the run lands in the step's recording. The handle is typed structurally here and cast by
 *    the oracle test, so this file imports neither `gameInstallBridge.ts` nor `SteamGameHandle` (an
 *    importer of either would change the port-complete and schedule walks).
 *  - the session lease: `steamUser` is the real session shim (`createTestSteamUser`) over the scripted
 *    invoke, so the `steamsvc_session_acquire` and `steamcm_session_release` calls are recorded. The Rust
 *    replay strips them as TS-side (D-95.2-A).
 *  - the in-flight join table and the abort registry are real (`createTestSteamSession`,
 *    `createTestAbortRegistry`): no Rust is wired into the table, so it sends no `steamlib_session_native`
 *    push, and a cancel is a real `AbortController`.
 *  - `steamLaunchRuntime.drmRunners` is the real registry, empty: it answers no DRM runner, so the bottle's
 *    settings are the stock CrossOver ones.
 *  - `steamProcesses.drm.prefetchDrmDownloads` records one `drm_prefetch` entry in the ordered `rust` list
 *    through `profile.recordRust` and resolves. The entry carries `{ appId, drmWrapper, cegMarkers }` and no
 *    path (the TS argument also holds `appFolder`, which is a host path), so the Rust replay can hold its
 *    `drmPrefetch` to it.
 *  - the bottle, the game folder and the `steam_metadata.<appId>` entry are real files and a real store over
 *    the fake HOME (`seed`).
 *
 * Nothing is mocked at module level and the rig spawns nothing. A Rust channel the run makes that the case
 * did not script rejects by name (the harness's rule), so a case lists every channel the TS touches.
 */
import { join } from 'path'
import type { GameInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import type { EnginePin, NonCrossoverEngine } from 'common/types/engine'
import type { ManagerDeps } from 'backend/services/types'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { seedBridgeBottle } from './fixtureTrees'
import { buildTree, type TreeEntry } from './treeSpec'
import { seedFiles, type SteamBridgeOracleProfile } from './harness'

/**
 * The channel the DRM prefetch is recorded under (a pseudo-entry, as `wine_run_command` was).
 *
 * @public consumed by the rig's own proofs and the install_flow replays
 */
export const DRM_PREFETCH = 'drm_prefetch'

/** What the TS hands `prefetchDrmDownloads` as its first argument. */
interface DrmPrefetchArgs {
  appId: string
  appFolder: string
  drmWrapper: string
  cegMarkers: string[]
}

/**
 * The members of `SteamGameHandle` the install reads, typed here so the rig does not import the handle. The
 * oracle test casts it (`as unknown as SteamGameHandle`).
 *
 * @public the handle shape the oracle test casts
 */
export interface InstallFlowHandle {
  readonly appId: string
  readonly deps: ManagerDeps
  getGameInfo(): GameInfo
  findGameInfo(): SteamGameInfo | undefined
  restorePinEngine: (pin: EnginePin) => Promise<NonCrossoverEngine | null>
}

/** @public the options of `seed` */
export interface InstallFlowSeedOptions {
  /** The folder name under `steamapps/common`. */
  installdir: string
  /** The declarative game tree (`treeSpec.ts`), built under the game folder; recorded in `seed.config`. */
  tree?: readonly TreeEntry[]
  /** The `steam_metadata.<appId>` entry the case starts from, or null for none. Default null. */
  metadata?: Record<string, unknown> | null
}

export interface InstallFlowSeeded {
  bottleDir: string
  gameDir: string
  /** The `seed.config` members this rig contributes: replay rebuilds the same tree from them. */
  config: { appId: string; installdir: string; tree: TreeEntry[] }
  /** The `seed.stores` this rig contributes. */
  stores: { steam_metadata: Record<string, unknown> }
}

export interface InstallFlowRig {
  readonly steamGame: InstallFlowHandle
  readonly deps: ManagerDeps
  /** Every pin `restorePinEngine` was asked for, in order. */
  readonly restoredPins: EnginePin[]
  /**
   * Lays the ready per-game bottle `GameLibSteamBridge-<appId>`, the game tree and the metadata entry, and
   * makes the result the baseline the first step's `files.created` diffs against.
   */
  seed(options: InstallFlowSeedOptions): InstallFlowSeeded
  /** `steam_metadata.<appId>` now, or null: the `metadataEntry` of a step's result. */
  metadataEntry(): unknown
}

/** @public the options of `createInstallFlowRig` */
export interface InstallFlowRigOptions {
  /** The app id (numeric, synthetic). */
  appId: string
  /** The library title the handle answers (every case seeds one). */
  title: string
}

export function createInstallFlowRig(
  profile: SteamBridgeOracleProfile,
  options: InstallFlowRigOptions
): InstallFlowRig {
  const { appId, title } = options
  const { home, userData } = profile
  const restoredPins: EnginePin[] = []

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
  const config = createTestGlobalConfig({})
  const steamUser = createTestSteamUser({
    stores: profile.stores,
    rustInvoke: { requestRustInvoke: profile.requestRustInvoke }
  })

  const prefetchDrmDownloads = (args: DrmPrefetchArgs): Promise<void> => {
    // The path stays out of the recording: `appFolder` is a host path, and the replay holds the call to
    // the three facts below.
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
    steamSession: createTestSteamSession(),
    steamUser,
    steamBottle: createTestSteamBottle({
      stores: profile.stores,
      config,
      paths
    }),
    steamLaunchRuntime: createTestSteamLaunchRuntime({ clock: profile.clock }),
    steamProcesses: {
      drm: { prefetchDrmDownloads }
    } as unknown as ManagerDeps['steamProcesses']
  } as Partial<ManagerDeps>)

  const gameInfo = {
    app_name: appId,
    runner: 'steam',
    title
  } as unknown as GameInfo

  const steamGame: InstallFlowHandle = {
    appId,
    deps,
    getGameInfo: () => gameInfo,
    findGameInfo: () => gameInfo as unknown as SteamGameInfo,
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
      const bottle = seedBridgeBottle(home, appId, {
        installdir: seedOptions.installdir
      })
      buildTree(home, bottle.gameDir, tree)
      const metadata = seedOptions.metadata ?? null
      if (metadata !== null) {
        profile.stores.steam.steamMetadataStore.set(
          appId,
          structuredClone(metadata) as never
        )
      }
      // The seeded tree and store file are the baseline the first step's `files.created` diffs against.
      seedFiles(profile, {})
      return {
        bottleDir: bottle.bottleDir,
        gameDir: bottle.gameDir,
        config: { appId, installdir: seedOptions.installdir, tree },
        stores: {
          steam_metadata: metadata === null ? {} : { [appId]: metadata }
        }
      }
    },
    metadataEntry: () =>
      profile.stores.steam.steamMetadataStore.get(appId) ?? null
  }
}
