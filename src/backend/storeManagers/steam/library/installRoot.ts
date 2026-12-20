import { InstallPlatform } from 'common/types'
import { isMac, isLinux } from 'backend/constants/environment'
import { getSteamLibraries, type SteamLibrariesDeps } from 'backend/utils'
import { resolve, relative, isAbsolute, sep } from 'path'
import type { Stores } from 'backend/services/types'
import { getBottleSteamappsDir, type BottleSettingsDeps } from '../bottle'
import { getBridgeBottleSettings, type BridgeBottleDeps } from '../bridgeBottle'

/**
 * Which Steam client's steamapps root an ACF scan/poll should target.
 * 'native' (default) preserves all pre-Phase-17 behavior; 'bottle' scans the
 * dedicated Phase 17 CrossOver bottle's (GameLibSteam) own steamapps dir
 * instead; 'bridge' scans the SEPARATE dedicated bridge bottle
 * (GameLibSteamBridge, D-UAT-24-05) — the bridge install writes its
 * StateFlags=4 ACF there, not into the native or Phase 17 bottle root. All
 * three roots must never be conflated (RESEARCH.md Pitfall 2).
 */
/** The stores slice the Steam library readers read (66.1 R3). */
export type SteamStoresDeps = { stores: Pick<Stores, 'steam'> }

export type AcfSource = 'native' | 'bottle' | 'bridge'

/**
 * Resolves the bottle's own steamapps dir from the dedicated Steam bottle's
 * stored GameSettings (falls back to DEFAULT_STEAM_BOTTLE_NAME internally via
 * getSteamBottleSettings()). Single chokepoint so every bottle-aware scan
 * roots at the same path.
 */
export function getBottleSteamappsRoot(deps: BottleSettingsDeps): string {
  return getBottleSteamappsDir(
    deps.paths,
    deps.steamBottle.getSteamBottleSettings().wineCrossoverBottle
  )
}

/**
 * Resolves a bridge bottle's own steamapps dir from getBridgeBottleSettings()
 * — the bridge install writes its StateFlags=4 appmanifest there, so the
 * post-install poll must read from this exact root, not the native
 * libraries and not the Phase 17 getBottleSteamappsRoot() bottle
 * (D-UAT-24-05: the poll previously looked in the wrong location and timed
 * out despite a correctly-written manifest). Mirrors getBottleSteamappsRoot()
 * but is a distinct, never-conflated root (RESEARCH.md Pitfall 2).
 *
 * quick/261016-u1w (D-E): `appId` is REQUIRED — this resolves that one
 * game's own per-game bridge bottle. Callers that need to scan EVERY ready bridge
 * bottle (buildBridgeInstalledMap) do not call this — they loop over
 * listReadyBridgeBottleNames() and resolve each name's steamapps dir
 * directly via getBottleSteamappsDir().
 */
export function getBridgeBottleSteamappsRoot(
  deps: BridgeBottleDeps,
  appId: string
): string {
  return getBottleSteamappsDir(
    deps.paths,
    getBridgeBottleSettings(deps, appId).wineCrossoverBottle
  )
}

// DETAIL-01 gap-fix: Steam installs the depot for the host OS, so the installed
// build reflects the platform GameLib is running on. Report that instead of a
// hardcoded 'Windows' (which made a Mac install read "Windows"). 'Mac'/'linux'/
// 'Windows' are all valid InstallPlatform members matched by the frontend's
// platform detection (['osx','Mac'] / ['linux','Linux']).
export function hostInstallPlatform(): InstallPlatform {
  if (isMac) return 'Mac'
  if (isLinux) return 'linux'
  return 'Windows'
}

/** resolve()+relative() containment idiom shared by resolveInstallRoot(deps)
 *  below (and, until its deletion in 96.3-17, the bottled uninstall's own
 *  ACF-installdir guard) — never string-prefix matching ("path.join is not
 *  containment", Phase 18). `root` and `candidate` must already be resolve()'d
 *  by the caller. An EMPTY relative path (candidate === root exactly) does
 *  NOT count as contained — a title's install must occupy a real subpath,
 *  never the common/ root itself. Since quick 261204-9n7 it compares the first
 *  segment, so a child whose own name begins with two dots is contained. */
export function isPathContainedIn(root: string, candidate: string): boolean {
  const rel = relative(root, candidate)
  return rel !== '' && rel.split(sep)[0] !== '..' && !isAbsolute(rel)
}

/**
 * debug/steam-bottle-uninstall-reverts (OPERATOR PRODUCT DECISION, LOCKED):
 * determines which known install root — if any — `installPath` resolves
 * inside. This is the SOLE source of truth for uninstall() routing
 * (games.ts) — never title attributes (windows-only / bottle-eligible /
 * forcedWindowsViaBottle), which may still legitimately
 * drive OTHER decisions (install destination, launch path).
 *
 * Checks, in order:
 *  1. the CrossOver bottle's steamapps/common/ (getBottleSteamappsRoot() —
 *     the SAME root readAcfState(deps, 'bottle')/pollUninstallOnce('bottle') use)
 *  2. EVERY native Steam library root from getSteamLibraries(deps)
 *     (libraryfolders.vdf) — not just the default
 *     ~/Library/Application Support/Steam path (a host can register more
 *     than one native library)
 *
 * Returns null when installPath resolves inside NEITHER known root — the
 * caller MUST refuse to delete rather than guessing (a stale, empty, or
 * unresolvable install_path must never fall through to deleting anything).
 * Containment-checked via isPathContainedIn() (resolve()+relative(), never
 * string-prefix matching — "path.join is not containment", Phase 18).
 *
 * Deliberately does NOT model the Phase 24 bridge bottle (GameLibSteamBridge)
 * — a THIRD, separately-provisioned root with its own dedicated
 * bridge removal path (Rust's `steambridge_uninstall`, 95.3-07),
 * routed independently via isBridgeEligible() BEFORE this
 * function is ever consulted. Not part of the bottle-vs-native routing bug
 * this function fixes.
 *
 * The bottle check is unconditional on `isBottleProvisioned()` — this is a
 * pure string/path containment check (no filesystem access), so an
 * unprovisioned bottle simply never contains any real installPath, and
 * skipping the provisioned-guard avoids an extra bottle-readiness dependency
 * for what is otherwise a computation with zero side effects.
 */
export async function resolveInstallRoot(
  deps: SteamLibrariesDeps & BottleSettingsDeps,
  installPath: string | undefined
): Promise<'bottle' | 'native' | null> {
  if (!installPath || !installPath.trim()) return null

  const resolvedInstallPath = resolve(installPath)

  if (isMac) {
    const bottleCommonRoot = resolve(getBottleSteamappsRoot(deps), 'common')
    if (isPathContainedIn(bottleCommonRoot, resolvedInstallPath)) {
      return 'bottle'
    }
  }

  const libraries = await getSteamLibraries(deps)
  for (const libraryPath of libraries) {
    const nativeCommonRoot = resolve(libraryPath, 'steamapps', 'common')
    if (isPathContainedIn(nativeCommonRoot, resolvedInstallPath)) {
      return 'native'
    }
  }

  return null
}
