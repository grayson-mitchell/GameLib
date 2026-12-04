/**
 * The sync `SteamGame` members the router serves from the mirrors, not from Rust (Phase 90.2, 90.2-23, ruling 4,
 * Pitfall 6). A `rustInvoke` is async, and `isNative()`, `getGameInfo()` / `findGameInfo()` and the settings' bottle
 * test are sync, so these read the sidecar's mirrors of Rust's state instead.
 *
 * Two groups, scheduled apart:
 * - the bottle-eligibility rule (`isNativeFromMirror`, `isBottleEligibleFromMirror`, `isForcedWindowsViaBottleFromMirror`,
 *   `isBottleEligibleFromPlatforms`), lifted unchanged out of `gameEligibility.ts` over the `steam_metadata` mirror. It
 *   is the TS copy of Rust's one rule (`route::is_native` / `bottle_eligible_now`, 90.2-15), held to it by the parity
 *   replay in `memberReads.test.ts`, and it goes with that mirror (97);
 * - the library mirror reads (`findSteamGameInfo`, `steamExtraInfo`, `isSteamGameAvailable`), lifted out of
 *   `games.ts`, which fire the metadata enrichment in Rust (`steamlaunchEnrich`) where `findGameInfo` fired
 *   `fetchMetadataIfNeeded`; they go with `LibraryManager.getGame` (98).
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { existsSync } from 'graceful-fs'
import type { ExtraInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import { logWarning, LogPrefix } from 'backend/logger'
import { isMac } from 'backend/constants/environment'
import type { ManagerDeps } from 'backend/services/types'
import { depotSignalCaptured } from '../metadataCapture'
import { steamlaunchEnrich } from '../session/launchShims'

/** What the bottle-eligibility rule reads: the `steam_metadata` mirror, and nothing else. */
type MetadataMirrorDeps = Pick<ManagerDeps, 'stores'>

/**
 * D-11/MAC32 PLATFORM-derived half of the bottle-eligibility verdict —
 * true only for a CONFIRMED not-native macOS game. Split from
 * `isBottleEligibleFromMirror()` below by 34.13-14 so the Phase 24 bridge
 * (`isBridgeEligible()`) can compose ONLY this platform signal and never
 * the D-17 forced verdict (see `isBottleEligibleFromMirror()`'s own doc comment for
 * why). Body is byte-identical to the pre-34.13-14 `isBottleEligible()`.
 */
export function isBottleEligibleFromPlatforms(
  deps: MetadataMirrorDeps,
  appId: string
): boolean {
  if (!isMac) return false
  const meta = deps.stores.steam.steamMetadataStore.get(appId)
  // MAC32-02: a confirmed-32-bit mac build is bottle-eligible independent of
  // is_mac_native/platformsCaptured — a confirmed-32 game reports
  // is_mac_native true (it DOES have a mac depot, just not a runnable one on
  // modern macOS). Pre-install the min-OS heuristic (games.ts macArchFromMinOS)
  // NEVER yields '32', so this branch fires from Plan 18-03's post-install
  // Mach-O ground-truth check, or from a curated known-fix macArch "32" seed
  // on Apple silicon (macArchKnownFix.ts, quick 261027-bqe).
  if (meta?.mac_arch === '32') return true
  // Quick task 260816-hdg PIN — this gate deliberately keeps the raw read and
  // must NOT be routed through depotSignalCaptured. It asks the MAC question,
  // which a pre-D-17 residue entry genuinely did answer; narrowing here would
  // de-route bottle-eligible games over a fact already in the cache. A source
  // assertion in metadataCapture.test.ts holds this line in place.
  return meta?.platformsCaptured === true && meta?.is_mac_native === false
}

/**
 * D-17 (34.13-14) durability half of the bottle-eligibility verdict — true
 * only when a PRIOR install actually committed bits to the Phase 17
 * bottle via the D-17 override (34.13-06's `forceWindowsViaBottle`) and
 * that verdict was persisted (`markForcedWindowsViaBottle`,
 * `fetchMetadataIfNeeded`'s carry-forward). `=== true` strict equality
 * only — an absent or explicit-`false` field never re-routes. The `isMac`
 * guard here is independent of `isBottleEligibleFromMirror()`'s own (not merely
 * redundant with it): this method is reached on its own by the wrapper
 * below, and D-18 means a renderer-era flag must never resurrect a bottle
 * path on a host with no bottle at all.
 */
export function isForcedWindowsViaBottleFromMirror(
  deps: MetadataMirrorDeps,
  appId: string
): boolean {
  return (
    isMac &&
    deps.stores.steam.steamMetadataStore.get(appId)?.forcedWindowsViaBottle ===
      true
  )
}

/** `SteamGame`'s bottle-eligibility verdict (`isBottleEligible`): the platform half or the persisted forced verdict. */
export function isBottleEligibleFromMirror(
  deps: MetadataMirrorDeps,
  appId: string
): boolean {
  return (
    isBottleEligibleFromPlatforms(deps, appId) ||
    isForcedWindowsViaBottleFromMirror(deps, appId)
  )
}

/**
 * `SteamGame.isNative()`, per OS (D-11). Non-macOS always answers true (the native steam:// delegation; Proton is
 * Steam's own concern). On macOS it answers true UNLESS the game is bottle-eligible: confirmed not-native by a captured
 * appdetails fetch, a confirmed 32-bit build, or a persisted forced-Windows install.
 */
export function isNativeFromMirror(
  deps: MetadataMirrorDeps,
  appId: string
): boolean {
  return !isBottleEligibleFromMirror(deps, appId)
}

/**
 * The cached SteamGameInfo, or `undefined` on a double cache miss (the library mirror), as `SteamGame.findGameInfo()`.
 *
 * The entry comes from the library mirror, the read-only view of Rust's owner (Phase 89, D-01); the owner hydrates
 * it at boot, so an owned, previously-installed game is there before the first caller asks. A miss would resolve as
 * "not installed" and get persisted into the frontend's `nonAvailableGames` localStorage exclusion list (debug
 * session steam-library-22-games-missing), which is why the boot pull and the owner's full frame at READY fill the
 * mirror before the first read matters. The miss itself is logged once per appId (T-luf-01/T-luf-02); `getGameInfo()`
 * turns it into the `{}` sentinel (260905-luf).
 *
 * On a hit with art or platforms never fetched, it fires the enrichment in Rust (`steamlaunchEnrich`, 90.2-09's port
 * of `fetchMetadataIfNeeded`) without waiting: the caller gets the current entry now and the frontend an updated push
 * once the fetch lands. Rust dedups a fetch in flight (`joined`) and refuses a non-numeric appId.
 *
 * `enrich` replaces that fetch for the one caller that must keep the TS fetch: `ensurePlatformsCaptured`, the recorded
 * TS twin of the capture (the enrich and route oracles), which starts `fetchMetadataIfNeeded` here and then polls its
 * `pendingFetches` entry. It goes with that twin.
 */
export function findSteamGameInfo(
  deps: ManagerDeps,
  appId: string,
  enrich: (entry: SteamGameInfo) => Promise<unknown> = () =>
    steamlaunchEnrich(deps, appId)
): SteamGameInfo | undefined {
  // The mirror is hydrated at boot (D-13) and is the only library the sidecar reads: the library is the owner's.
  const existing = deps.steamSession.libraryState.library.get(appId)
  if (!existing) {
    if (!deps.steamSession.gameSession.loggedEmptyGameInfoMisses.has(appId)) {
      deps.steamSession.gameSession.loggedEmptyGameInfoMisses.add(appId)
      logWarning(
        [
          `SteamGame.getGameInfo(): double cache miss for appId ${appId} —`,
          'the library mirror (hydrated at boot from the Rust owner) missed.',
          'getGameInfo() returns the {} sentinel (logged once per appId; see',
          '260905-luf).'
        ],
        LogPrefix.Steam
      )
    }
    return undefined
  }

  // Trigger lazy metadata fetch as fire-and-forget side effect (D-04).
  // Also self-heal games cached before DETAIL-01 shipped: their art_cover is
  // populated (so the original guard skipped the fetch) but their platform
  // support was never captured. Re-fetch once when platformsCaptured is not yet
  // true — excluding delisted games, whose terminal branch returns before
  // capturing platforms (avoids a re-fetch loop). The enricher's in-flight
  // dedup absorbs repeated calls while a fetch is in flight.
  const cached = deps.stores.steam.steamMetadataStore.get(appId)
  // Quick task 260816-hdg: resolved via depotSignalCaptured rather than the
  // bare flag, so a pre-D-17 residue entry (flagged complete, missing the
  // depot field the fetch was obliged to write) is recognised as NOT captured
  // and this existing self-heal refetch engages for it. Convergence is exactly
  // one fetch per appId, not a loop: the refetch writes the depot field
  // unconditionally, so the predicate flips true on the next read, with the
  // in-flight dedup and the metadata slot bounding the burst across a render.
  const platformsNeverCaptured =
    !existing.is_delisted && !depotSignalCaptured(cached)
  // 08.1 review WR-02: the art-based trigger needs the SAME delisted gate as
  // the platform one. The delisted branch writes `art_cover: ''` for an
  // appId that was never enriched and returns before populating it, so a game
  // whose FIRST-EVER fetch came back `success:false` leaves this predicate
  // permanently true — one store request plus one push per getGameInfo,
  // forever. The in-flight dedup only absorbs CONCURRENT calls, so it never
  // breaks that sequential loop.
  const artNeverFetched = !existing.is_delisted && !existing.art_cover
  if (artNeverFetched || platformsNeverCaptured) {
    // steam-startup-resume-crash (2026-07-18) hardening: this is a true
    // fire-and-forget call, and a `void` call does not prevent an unhandled
    // rejection (a Rust refusal, a reply that fails its parse). Chain an
    // explicit .catch() so this call site can never produce one, full stop.
    void enrich(existing).catch((err: unknown) => {
      logWarning(
        [
          `SteamGame: unexpected error in background metadata fetch for appId ${appId} (never blocks getGameInfo):`,
          err
        ],
        LogPrefix.Steam
      )
    })
  }

  return existing
}

/**
 * `SteamGame.getExtraInfo()`: the cached `GameInfo.extra` (written by the enrichment), or a safe default when it is
 * absent. A game page reads cached metadata only (Phase 54): opening it must not log on (ROADMAP SC2; debug
 * friends-signout-steam-user), so the auth trigger below only labels later keyring reads; it reads no keyring and opens
 * no connection.
 */
export function steamExtraInfo(
  deps: ManagerDeps,
  appId: string
): Promise<ExtraInfo> {
  deps.steamSession.authTrigger.noteSteamAuthTrigger('game-page')
  const info = findSteamGameInfo(deps, appId)
  return Promise.resolve(
    info?.extra ?? {
      reqs: [],
      about: { description: '', shortDescription: '' }
    }
  )
}

/**
 * `SteamGame.isGameAvailable()`: the game is installed and its install_path exists on disk (the question its
 * gog/nile/legendary analogs answer). LIB-07's forced-hide reading is SUPERSEDED by REQ-37-02 / D-15: a delisted store
 * page is not non-availability here; `is_delisted` is user-driven filterable state (filterEngine's delisted facet).
 */
export function isSteamGameAvailable(
  deps: ManagerDeps,
  appId: string
): Promise<boolean> {
  const info = findSteamGameInfo(deps, appId)
  return Promise.resolve(
    Boolean(
      info?.is_installed &&
      info.install?.install_path &&
      existsSync(info.install.install_path)
    )
  )
}
