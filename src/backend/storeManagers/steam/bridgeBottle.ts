/**
 * Bridge bottle cluster (Phase 65 plan 08): per-game bridge bottle names and
 * readiness and the stock settings a bridge
 * launch runs under (the DRM / overlay runner registry left with the TS DRM and overlay in 97.3-14). Split out of bottle.ts; the base bottle helpers stay there.
 */
import { dirname, join } from 'path'
import { existsSync, readdirSync } from 'graceful-fs'
import type { GameSettings } from 'common/types'
import type { AppPaths } from 'backend/process/context'
import { getBottleDir, isBottleProvisioned } from 'backend/enginewine/twin'
import {
  DEFAULT_BRIDGE_BOTTLE_NAME,
  getBottleSteamappsDir,
  type SteamBottle
} from './bottle'
import { NUMERIC_APP_ID } from './gameConstants'

// ── 24-04: dedicated bridge bottle provisioning ─────────────────────────────

/**
 * The bridge bottle's readiness signal — DELIBERATELY narrower than
 * isBottleReady(): the bridge bottle never contains a bottled Steam client
 * (R6), so "ready" can only ever mean "the CrossOver bottle itself has been
 * created" (the same cxbottle.conf-existence signal isBottleProvisioned()
 * already uses), never "+ a bottled Windows Steam client exists". Reusing
 * isBottleReady() here would leave the bridge bottle perpetually
 * non-ready, since no Windows Steam client is ever installed on this path.
 *
 * quick/261016-u1w (D-E): `bottleName` is now required — every bridge-bottle
 * entry point must name the specific bottle (legacy or per-game) it means,
 * so `tsc` rejects any caller that forgot which one. Probes exactly the
 * named bottle; a per-game name never touches the legacy or Phase 17 dir.
 */
export function isBridgeBottleReady(
  paths: Pick<AppPaths, 'userHome'>,
  bottleName: string
): boolean {
  return isBottleProvisioned(paths, bottleName)
}

// ── quick/261016-u1w (D-A/D-B): per-game bridge bottles ─────────────────────
// Every bridge-routed Steam game gets its OWN dedicated CrossOver bottle
// (GameLibSteamBridge-<appId>, Proton-style). There is no shared bridge
// bottle: GameLib has no users yet, so nothing is kept for back-compat.

/**
 * D-A: pure, NUMERIC_APP_ID-guarded builder for a per-game bridge bottle
 * name. Mirrors buildSteamProtocolUrl's numeric-guard precedent (T-03-01) —
 * never constructs a name from an untrusted/non-numeric appId. Returns null
 * (never throws) for a non-numeric appId so callers can treat "no valid
 * per-game name" as a plain data case, not an exception path.
 */
export function bridgeBottleNameFor(appId: string): string | null {
  if (!NUMERIC_APP_ID.test(appId)) {
    return null
  }
  return `${DEFAULT_BRIDGE_BOTTLE_NAME}-${appId}`
}

/**
 * Phase 51 Plan 09 (D-51-09): "where does an EXISTING bridge install's bits
 * already live". `launch()` and `uninstall()` dispatch on it; acting against
 * a bottle that was never provisioned, or that holds no manifest for this
 * appId, would act against nothing. Answers the per-game bottle
 * (GameLibSteamBridge-<appId>) when it is ready and holds this appId's
 * manifest (appmanifest_<appId>.acf), else `null`. There is no shared bridge
 * bottle to fall back to.
 */
export function findBridgeInstallBottle(
  paths: Pick<AppPaths, 'userHome'>,
  appId: string
): string | null {
  const perGameName = bridgeBottleNameFor(appId)
  if (!perGameName) {
    return null
  }

  if (
    isBridgeBottleReady(paths, perGameName) &&
    existsSync(
      join(
        getBottleSteamappsDir(paths, perGameName),
        `appmanifest_${appId}.acf`
      )
    )
  ) {
    return perGameName
  }

  return null
}

/**
 * Composes a GameSettings-shaped object for a bridge bottle, mirroring
 * getSteamBottleSettings() in shape. quick/261016-u1w (D-E): `appId` is now
 * REQUIRED — every bridge-bottle entry point must name the specific game it
 * means, so `tsc` rejects any caller that forgot which one (the Task 1
 * optional/back-compat branch is gone). `appId` names the title's own
 * per-game bottle (bridgeBottleNameFor), always, whether or not that bottle
 * is provisioned yet. No per-install override is read back from
 * steamBottleConfigStore; bridge bottle names/engine are not
 * user-configurable.
 *
 * Throws when `appId` fails NUMERIC_APP_ID (e.g. 'abc') — unlike
 * bridgeBottleNameFor, which returns null for the same input, a caller
 * that bothered to pass an appId at all has a specific game in mind;
 * resolving settings for any other bottle would be the WRONG game rather
 * than surfacing the bad id.
 *
 * D-UAT-24-06: `wineVersion` must resolve the CrossOver runtime that CREATED
 * this bottle via cxbottle (D-08 CrossOver-only lifecycle) — never
 * globalSettings.wineVersion, which on a machine with Game Porting Toolkit
 * (GPTK) set as the global default resolves to GPTK's 64-bit-only `wine64`.
 * GPTK has no 32-bit `wine` loader, so a 32-bit bridge game exe aborts
 * instantly (`alloc_pages_vprot` assertion) instead of launching. Falls back
 * to globalSettings.wineVersion only when CrossOver is not present on disk —
 * identical to today's behavior for dev/CI/non-macOS.
 */
/** The slice the bridge-bottle settings resolvers read (66.3-08, D-66.3-03). */
/** Only the GameSettings view of the global settings is read, so the engine services' `globalGameSettings` satisfies it. */
export type BridgeBottleDeps = {
  config: { getSettings(): GameSettings }
  steamBottle: Pick<SteamBottle, 'resolveCrossoverWine'>
  /** The path roots the bottle names resolve under (66.4-05). */
  paths: Pick<AppPaths, 'userHome'>
}

function stockBridgeBottleSettings(
  deps: BridgeBottleDeps,
  appId: string
): GameSettings {
  const globalSettings = deps.config.getSettings()
  const resolved = bridgeBottleNameFor(appId)
  if (!resolved) {
    throw new Error(
      `getBridgeBottleSettings: invalid appId "${appId}" (must be numeric)`
    )
  }
  return {
    ...globalSettings,
    wineCrossoverBottle: resolved,
    wineVersion:
      deps.steamBottle.resolveCrossoverWine(
        'CrossOver (bridge bottle runtime)'
      ) ?? globalSettings.wineVersion
  }
}

/**
 * The stock settings of an app's own bridge bottle: the global settings under `GameLibSteamBridge-<appId>` with
 * CrossOver's wine. Since 97.3-12 this is the only composition TypeScript keeps: which wine a bridged title's bottle
 * runs under now (a registered DRM or overlay runner, then a registered non-CrossOver engine, then stock) is Rust's
 * answer (`steambridge_bridge_bottle_settings`), because the registries behind it live in the Rust head. The callers
 * that only need the bottle name (the steamapps dir) read it from here; nothing that runs wine does.
 */
export function getBridgeBottleSettings(
  deps: BridgeBottleDeps,
  appId: string
): GameSettings {
  return stockBridgeBottleSettings(deps, appId)
}

// quick/261016-u1w (D-C): matches a per-game bridge bottle name
// (GameLibSteamBridge-<appId>), capturing the numeric appId suffix.
// Derived from DEFAULT_BRIDGE_BOTTLE_NAME rather than hardcoded, so a rename
// of the shared prefix cannot silently desync the two. Module-private —
// only listReadyBridgeBottleNames below needs it.
//
// Built on use, not at module load: bridgeBottle.ts and bottle.ts import each
// other until the lifecycle code leaves bottle.ts, so DEFAULT_BRIDGE_BOTTLE_NAME
// can still be undefined while this module evaluates.
const perGameBridgeBottlePattern = (): RegExp =>
  new RegExp(`^${DEFAULT_BRIDGE_BOTTLE_NAME}-(\\d+)$`)

/**
 * The CrossOver Bottles directory every bottle lives in (the user's own, the
 * Phase 17/GOG/Epic ones and the per-game bridge ones). It names no bottle
 * and looks none up: the prefix only spells a child to take the parent of.
 */
function crossoverBottlesRoot(paths: Pick<AppPaths, 'userHome'>): string {
  return dirname(getBottleDir(paths, DEFAULT_BRIDGE_BOTTLE_NAME))
}

/**
 * D-C: every per-game bridge bottle that is currently ready
 * (GameLibSteamBridge-<appId>), sorted by ascending numeric appId. There is
 * no shared bridge bottle, so none is ever listed. Never includes
 * DEFAULT_STEAM_BOTTLE_NAME (Phase 17), a user's own bottle, or a
 * per-game-shaped but non-numeric-suffixed name.
 *
 * The Bottles root is `crossoverBottlesRoot(paths)`. Returns [] without ever
 * calling readdirSync when that root does not exist. A readdirSync throw
 * (e.g. permission denied) is also swallowed and returns [] silently — this
 * is called on every periodic library refresh, so a log line here would
 * repeat every cycle rather than surfacing once (mirrors
 * buildBridgeInstalledMap's own silent catch).
 */
export function listReadyBridgeBottleNames(
  paths: Pick<AppPaths, 'userHome'>
): string[] {
  const bottlesRoot = crossoverBottlesRoot(paths)
  if (!existsSync(bottlesRoot)) {
    return []
  }

  let entries: string[]
  try {
    entries = readdirSync(bottlesRoot)
  } catch {
    return []
  }

  return entries
    .map((entry) => {
      const match = perGameBridgeBottlePattern().exec(entry)
      return match ? { name: entry, appId: Number(match[1]) } : null
    })
    .filter(
      (candidate): candidate is { name: string; appId: number } =>
        candidate !== null && isBridgeBottleReady(paths, candidate.name)
    )
    .sort((a, b) => a.appId - b.appId)
    .map((candidate) => candidate.name)
}
