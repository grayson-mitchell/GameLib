import { readdirSync } from 'fs'
import type { ExecResult } from 'common/types'
import { logWarning, LogPrefix } from 'backend/logger'
import { isMac } from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import { getBottleSteamappsDir } from '../bottle'
import { listReadyBridgeBottleNames } from '../bridgeBottle'
import { backfillBridgeLaunchTargets } from '../bridge/launchTarget'
import {
  getBottleSteamappsRoot,
  getBridgeBottleSteamappsRoot
} from '../library/installRoot'
import { NUMERIC_APP_ID } from '../gameConstants'
import { nativeSteamRoot } from '../pollRust/rustSteamPoll'
import { steamsvcRefresh, type SteamsvcRefreshCall } from './steamsvcShims'

/**
 * The manager side of a Steam Refresh (Phase 90, 90-18, SC1, P-02, P-03, P-04). The Refresh itself runs in Rust
 * (`gamelib-steamsvc`): the trigger grant, the session lease, the status frames, the owned-library read, the metadata
 * and library apply and the install-state reconcile. What Rust cannot reach is passed in the one call: the roots
 * (the profile paths and the bottle resolvers are TS) and the native installs in flight. What Rust cannot do is run
 * after it: the bridge launch-target backfill reads PICS over a signed-in lease, and that lease logic is TS until the
 * bridge ports (95 to 97).
 *
 * Exit contract: no timer, no handle, nothing at load. Logging: counts and fixed words only.
 */

type Roots = SteamsvcRefreshCall['roots']

/** A root the TS resolvers cannot name is not provisioned: it holds no copy. */
function rootOrNull(resolve: () => string): string | null {
  try {
    return resolve()
  } catch {
    return null
  }
}

/** A Steam app id the owner accepts: digits, at most ten. */
const isAppId = (id: string): boolean =>
  NUMERIC_APP_ID.test(id) && id.length <= 10

const MANIFEST_NAME = /^appmanifest_(\d+)\.acf$/
const PER_GAME_BOTTLE_SUFFIX = /-(\d+)$/

/**
 * Every app a ready bridge bottle can hold, not only the ids the library has: the library's, the numeric suffix of
 * each per-game bottle (`GameLibSteamBridge-<appId>`) and the app id of every manifest found in a ready bottle. A
 * Refresh can insert an app the library does not hold yet, and Rust attributes a bridge manifest to an app only when
 * this map names that bottle for it (90-10 and 90-13 carry-over).
 */
function bridgeCandidateIds(
  deps: ManagerDeps,
  bottles: ReadonlyArray<{ name: string; steamappsDir: string }>
): string[] {
  const ids = new Set<string>()
  for (const id of deps.steamSession.libraryState.library.keys()) {
    if (isAppId(id)) ids.add(id)
  }
  for (const bottle of bottles) {
    const suffix = PER_GAME_BOTTLE_SUFFIX.exec(bottle.name)?.[1]
    if (suffix !== undefined && isAppId(suffix)) ids.add(suffix)
    let entries: string[]
    try {
      entries = readdirSync(bottle.steamappsDir)
    } catch {
      // A bottle with no steamapps yet holds no manifest.
      continue
    }
    for (const entry of entries) {
      const id = MANIFEST_NAME.exec(entry)?.[1]
      if (id !== undefined && isAppId(id)) ids.add(id)
    }
  }
  return [...ids]
}

/**
 * The roots one Refresh scans (P-04): the native Steam root, the Phase 17 bottle's `steamapps` (only when provisioned),
 * every ready bridge bottle with its `steamapps`, and for each app the bridge bottle the resolver attributes it to
 * (null when it names none; absent altogether when no bridge bottle is ready or off macOS).
 */
function buildRefreshRoots(deps: ManagerDeps): Roots {
  const steamRoot = nativeSteamRoot(deps)
  const bottleSteamappsRoot =
    isMac && deps.steamBottle.isSteamBottleProvisioned()
      ? rootOrNull(() => getBottleSteamappsRoot(deps))
      : null
  const bridgeBottles = isMac
    ? listReadyBridgeBottleNames(deps.paths).map((name) => ({
        name,
        steamappsDir: getBottleSteamappsDir(deps.paths, name)
      }))
    : []
  if (bridgeBottles.length === 0) {
    return { steamRoot, bottleSteamappsRoot }
  }
  const bridgeRootByApp: Record<string, string | null> = {}
  for (const id of bridgeCandidateIds(deps, bridgeBottles)) {
    bridgeRootByApp[id] = rootOrNull(() =>
      getBridgeBottleSteamappsRoot(deps, id)
    )
  }
  return { steamRoot, bottleSteamappsRoot, bridgeBottles, bridgeRootByApp }
}

type RefreshReply = { exec: ExecResult; bridgeAppIds: string[] }

/**
 * Narrows what Rust answered. A reply that is not `{ exec: { stdout, stderr }, bridgeAppIds }` is a contract break,
 * so it throws: a null or partial `exec` included (quick 261205-402).
 */
function parseRefreshReply(raw: unknown): RefreshReply {
  const r = (typeof raw === 'object' && raw !== null ? raw : {}) as Record<
    string,
    unknown
  >
  const exec = r.exec as Partial<ExecResult> | null | undefined
  const ids = r.bridgeAppIds
  if (
    typeof exec !== 'object' ||
    exec === null ||
    typeof exec.stdout !== 'string' ||
    typeof exec.stderr !== 'string' ||
    !Array.isArray(ids) ||
    ids.some((i) => typeof i !== 'string')
  ) {
    throw new Error('steamsvc_refresh answered a malformed reply')
  }
  return {
    exec: { stdout: exec.stdout, stderr: exec.stderr },
    bridgeAppIds: ids as string[]
  }
}

/**
 * One Steam Refresh: the roots and the in-flight native installs go to Rust in one `steamsvc_refresh` call, which
 * does the rest and answers the `ExecResult` and the bridge app ids.
 *
 * The `ExecResult` is always an object (quick 261205-402): `N games synced` in `stdout` when it synced; otherwise an
 * empty `stdout` and a `stderr` that opens with the reason word (`deferred`, `client-not-ready`, `logon-rejected`,
 * `owned-apps-failed`, `sync-failed`) and adds `: <detail>` when there is one. A Refresh that did not sync still
 * resolves: the renderer reads its reason from `steamSyncStatus`. A rejection means the call itself did not run (bad
 * args, the services not installed, a malformed reply), and it propagates.
 *
 * When bridge apps are held, the launch-target backfill then reads PICS over the session the Refresh left open:
 * fail-soft (P-03), the lease released in `finally`. It runs after the apply, not before as the TypeScript Refresh
 * ran it. Rust answers no bridge app ids on an ending that did not sync, so the backfill runs only after a synced
 * Refresh.
 */
export async function refreshThroughRust(
  deps: ManagerDeps
): Promise<ExecResult> {
  const reply = parseRefreshReply(
    await steamsvcRefresh(deps, {
      roots: buildRefreshRoots(deps),
      inFlight: [...deps.steamSession.gameSession.nativeInstallsInFlight.keys()]
    })
  )
  if (reply.bridgeAppIds.length > 0) {
    const lease = await deps.steamUser.acquireOpenAuthenticated('user-refresh')
    if (lease) {
      try {
        await backfillBridgeLaunchTargets(
          deps,
          lease.client,
          reply.bridgeAppIds
        ).catch((err: unknown) => {
          logWarning(
            ['Steam bridge launch-target backfill failed:', err],
            LogPrefix.Steam
          )
        })
      } finally {
        lease.release()
      }
    }
  }
  return reply.exec
}
