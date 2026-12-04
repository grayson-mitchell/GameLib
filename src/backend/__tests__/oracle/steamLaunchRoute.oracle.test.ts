/**
 * The Steam route oracle (Phase 90.2, D-14, D-05): the golden/route family, recorded from the TypeScript
 * before the Rust `route.rs` port (90.2-15).
 *
 * Drives the real route code on a real `SteamGame` over an isolated fake HOME: the bridge-route read
 * (`getBridgeRouteVerdict`, op `bridge-route`). Every input the verdict reads is in the case's seed:
 * the `steam_metadata` entries (`seed.metadata`), the library entries (`seed.library`), the known-fix
 * files and bridge bottles (`seed.files`), the session-held bridge facts (`seed.bridge`: the
 * failed-this-session set, the metadata fetches already in flight) and the paths the code resolves
 * (`seed.config.paths`). The bundled allowlist is the real one, the same JSON Rust will `include_str!`.
 *
 * `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares.
 */
import { join } from 'path'
import { getBridgeRouteVerdict } from 'backend/storeManagers/steam/bridgeRouteVerdict'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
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
const ROUTE_FLOOR = 1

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

interface RouteWorldOpts {
  /** The library entries, by appId. */
  library?: Record<string, Record<string, unknown>>
  /** The `steam_metadata` entries, by appId. */
  metadata?: Record<string, Record<string, unknown>>
  /** Files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** The appIds the bridge failed for this session. */
  failedThisSession?: string[]
  /** The appIds whose metadata fetch is already in flight. */
  pendingFetches?: string[]
}

interface RouteWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
}

function routeWorld(
  p: SteamLaunchOracleProfile,
  opts: RouteWorldOpts = {}
): RouteWorld {
  const paths = profilePaths(p)
  const metadataStore = p.stores.steam.steamMetadataStore as unknown as {
    set(key: string, value: unknown): void
  }
  for (const [id, value] of Object.entries(opts.metadata ?? {})) {
    metadataStore.set(id, value)
  }
  // The store writes above are the seed, not a step's file change: the baseline starts after them.
  const files = seedFiles(p, opts.files ?? {})
  const library = Object.entries(opts.library ?? {})
  const libraryState = createTestSteamLibraryState(library as never)
  for (const id of opts.failedThisSession ?? []) {
    libraryState.library.applyBridgeFailedReply(1, id, true)
  }
  for (const id of opts.pendingFetches ?? []) {
    libraryState.pendingFetches.add(id)
  }
  const steamSession = { ...createTestSteamSession(), libraryState }
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    steamSession,
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    openExternal: { openExternal: (url: string) => p.openExternal(url) },
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  return {
    deps,
    seed: {
      config: {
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
        pendingFetches: opts.pendingFetches ?? []
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** `bridge-route`: `getBridgeRouteVerdict(deps, appId, windowsBuildChosen)`. */
async function bridgeRouteStep(
  p: SteamLaunchOracleProfile,
  w: RouteWorld,
  input: { appId: unknown; windowsBuildChosen?: unknown }
): Promise<GoldenStep> {
  const result = await getBridgeRouteVerdict(
    w.deps,
    input.appId,
    input.windowsBuildChosen
  )
  return recordStep(p, 'bridge-route', input, result)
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

const CASES: readonly OracleCase[] = [
  {
    // An invalid appId is a rejected request, never a routing answer: fail closed to not-eligible.
    id: 'route--bridge-route-read-rejects-non-numeric',
    tag: 'none',
    run: async (p) => {
      const w = routeWorld(p)
      return {
        seed: w.seed,
        steps: [await bridgeRouteStep(p, w, { appId: 'not-numeric' })]
      }
    }
  }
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
