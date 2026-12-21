/**
 * The TS-mirror deletion schedule (Phase 85, D-19 / SC5).
 *
 * From Phase 85 the Rust `StoreHost` owns every persisted store, and the TS store classes are a
 * write-through mirror kept only for the TS consumers that still read them. Each mirror is deleted
 * in the slice that ports its last TS consumer: the "TS mirror deleted" column of
 * `.planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md`
 * (Persisted stores). SCHEDULE below is that column, copied, plus the two settings documents, whose
 * cells live in the same file's "Persisted state outside the store registry" notes.
 *
 * Phase 85 executes only the deletions due in 85 (D-19): `migrationsStore`'s mirror, with the TS
 * migration system (D-06). This suite fails if:
 *   - a store due after 85 has lost its TS registration (registeredStores.json) or its documented
 *     TS class (a mirror deleted early strands its remaining consumers);
 *   - a store due at or before 85 still has one (`migrationsStore`, and `uploadedLogs` from 84);
 *   - the schedule and the ownership table disagree, or a registered store has no schedule row.
 *
 * A slice that deletes a mirror moves the store's row here and in 82-STATE-OWNERSHIP.md together.
 *
 * Amended 2026-11-23 (Phase 87 planning, D-05): `pci_ids_device` and `pci_ids_vendor` move 87 -> 88,
 * because GPU system information ports with `launcher.ts` in Phase 88. `wineDownloaderInfoStore` and
 * `steam_engine_notices` stay at 87 (see the amendment in 82-STATE-OWNERSHIP.md).
 *
 * Amended 2026-11-24 (Phase 94 planning, D-03, D-24): `humbleConfigStore` moves 94 -> 92, because the
 * sign-in probe pass and verdict (ported in 92.2, deleted in 92.3) read it synchronously and keep a read-only TS
 * mirror while Rust is the sole writer from 94; `timestampStore` moves 94 -> 88, because `launcher.ts`
 * writes `${appName}.lastPlayed` and ports in 88 (see the amendment in 82-STATE-OWNERSHIP.md).
 *
 * Amended 2026-11-28 (Phase 89, D-28): `steam_metadata` moves 89 -> 97, because its synchronous read-modify-write consumers
 * (`bridgeVerdict.ts` and the routing reads) cannot be shimmed, and `macArchStore` moves 89 -> 92, because Steam has no
 * consumer of it (Rust writes the library entry's `mac_arch`, and GOG and Legendary read it through `recovery.ts`).
 * `steam_library` and `steam_sync` stay at 89 and are deleted by 89-20 (`DELETED_IN_PHASE_89`). 82-STATE-OWNERSHIP.md moved
 * with this file in the same commit.
 *
 * Amended 2026-12-02 (Phase 90 planning, D-07): `steamConfigStore` moves 90 -> 96, because it shares one file with
 * `steamBottleConfigStore` (R2) and its TS consumers end with the bottle helper's; `steam_pending_adoption`,
 * `steam_update_prompt_ack` and `steam_direct_launch_verdict` move 90 -> 90.2, because none has a bridge reader and their
 * last readers are 90.2 TS (`updateLaunchPrompt.ts` is imported only by `gameLaunch.ts`). `90.2` is a roadmap decimal
 * phase; the table parser reads it with `Number`. 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-03 (Phase 90.1, 90.1-03, D-07): `steam_update_prompt_ack` moves 90.2 -> 90.1, because the 90.1 census
 * found no TS reader after 90.1: the store's only reader is `updatePromptAck.ts`, imported only by `updateLaunchPrompt.ts`,
 * and both are deleted in 90.1 when the update-prompt decision and the ack move to Rust (user ruling 2; `gameLaunch.ts`
 * keeps only the dialog and the queue add, through shims). `steam_pending_adoption` stays 90.2. 82-STATE-OWNERSHIP.md
 * moved with this file in the same commit.
 *
 * Amended 2026-12-04 (Phase 90.2, 90.2-14, ruling 6, D-07): `steam_direct_launch_verdict` moves 90.2 -> 97, because
 * 90.2 ports only the Mac-native direct-launch arm (90.2-12) and the bridge arm's `computeBridge` moves unchanged to
 * `bridge/directLaunchBridge.ts` (97, 90.2-16), which reads the verdict. `steam_pending_adoption` stays 90.2 (its
 * readers are all 90.2 TS) and is listed in `DELETED_IN_PHASE_90_2` for 90.2-25. 82-STATE-OWNERSHIP.md moved with this
 * file in the same commit.
 *
 * Amended 2026-12 (Phase 91.2, 91.2-29, D-26, D-42): `legendaryConfigStore` moves 91 -> 92, because the expired-session
 * flag (the persisted Epic sign-in verdict) stays TS until 92.3 (D-26) and its registration survives the Epic TypeScript
 * deletion. The four `legendary_*` caches (`legendary_library`, `legendary_install_info`, `legendary_games_override`,
 * `legendary_gameinfo`) move 91 -> 91.2 and are listed in `DELETED_IN_PHASE_91_2` (91.2-14 deleted their TS registrations
 * with the Epic TypeScript; Rust is the sole owner and opens the files, so their `storeTable.json` rows stay in
 * `EXTRA_ROWS`). 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-11 (Phase 92 planning, 92-02, D-20..D-22): the sixteen cells at 92 move to the two sub-phases that really
 * delete them, so none is deleted in 92 itself. 92.1 (the GOG cut-over) takes `gogInstalledGamesStore`, `gog_library` (a Rust-fed
 * read-only `GogLibraryMirror` replaces them), `gogSyncStore`, `gogPrivateBranches`, `gog_api_info`, `gog_achievements`,
 * `gog_install_info` and `gog_playtime_sync_queue` (no TS reader is left after the GOG TypeScript goes), and `macArchStore`
 * (the 92-02 re-check of `macArch/recovery.ts` found `offerWindowsReinstall`, the Epic caller, never touches the store, so
 * GOG's `checkInstalledMacArch`, `recordedMacArch` and `scheduleMacArchSweep` are its only readers). 92.2 takes (92.2-01 moved these to 92.3, and `macArchStore` to 98; see the 2026-12-15 amendment)
 * `gogConfigStore`, `legendaryConfigStore` and `humbleConfigStore` (the generic probe pass reads them synchronously and ports
 * in 92.2, D-22), and `nileConfigStore`, `nile_library`, `nile_install_info` and `sideloadedStore` (Amazon and sideload). The
 * basis is the (b) retarget notes of 92-PLAN-OUTLINE.md. `92.1` and `92.2` are roadmap decimal phases; the table parser reads
 * them with `Number`. 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-13 (Phase 92.1, 92.1-17, D-19): the GOG TypeScript is deleted (92.1-16), so the eight 92.1 cells whose last
 * reader went with it (`gogInstalledGamesStore`, `gogSyncStore`, `gogPrivateBranches`, `gog_library`, `gog_api_info`,
 * `gog_achievements`, `gog_install_info`, `gog_playtime_sync_queue`) are listed in `DELETED_IN_PHASE_92_1` (their registrations
 * are gone and Rust opens the files, so their `storeTable.json` rows stay in `EXTRA_ROWS`; the renderer-side `typed_store.ts` entry
 * of `gogInstalledGamesStore` stays, the renderer reads it). `macArchStore` moves 92.1 -> 92.2: the 92-02 census said GOG's
 * TypeScript was its only reader, but `checkInstalledMacArch` is still called by the thin GOG router's `install`
 * (`gog/router/gogRouterGame.ts`), which is deleted in 98 with the cross-runner channels (`gogShimSchedule.test.ts`, H2), so the
 * store's registration stays until then. 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-15 (Phase 92.2, 92.2-01, ROADMAP 92.3 split): 92.2 is the Rust side and deletes no TypeScript, so the cells that said
 * 92.2 move to the phase that deletes their last reader. `gogConfigStore`, `nileConfigStore`, `legendaryConfigStore`, `humbleConfigStore`,
 * `sideloadedStore`, `nile_library` and `nile_install_info` go to 92.3 (nile, sideload, `storeManagerCommon` and the TS sign-in probe pass leave
 * there); `macArchStore` goes to 98 (its last reader is the thin GOG router, `gogRouterGame.ts`, which goes with the legendary router, H2).
 * 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-17 (Phase 92.3, 92.3-20, Decision F): the Amazon, sideload and sign-in probe TypeScript is deleted (92.3-16, -18, -19), so
 * the four config stores whose last TS reader was the probe pass (`gogConfigStore`, `nileConfigStore`, `legendaryConfigStore`,
 * `humbleConfigStore`) lose their TS registrations and are listed in `DELETED_IN_PHASE_92_3` (Rust opens the files and is their only
 * writer, so their `storeTable.json` rows stay in `EXTRA_ROWS`; the renderer-side `typed_store.ts` entries stay, the renderer reads them).
 * `nile_library` and `nile_install_info` move 92.3 -> 98: `nile/stores.ts` stays because `utils.ts` `clearCache` (TypeScript until the
 * shell cutover) empties and rewrites both on a sign-out. `sideloadedStore` moves 92.3 -> 98: the read-only view the sideload router reads
 * (`sideload/router/sideloadedStoreView.ts`) stays until the router pair goes. 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-15 (Phase 97.3, 97.3-17): `steam_metadata`, `steam_known_fix_reports` and `steam_direct_launch_verdict` move 97 -> 98. The
 * bridge TypeScript that read them (`bridgeVerdict.ts`, the direct-launch bridge arm, the known-fix shims) is deleted and 97 is closed, so
 * their registrations leave with the shell cutover (98). 82-STATE-OWNERSHIP.md moved with this file in the same commit.
 *
 * Amended 2026-12-20 (Phase 98.2, 98.2-23): Clear Cache is Rust, so `utils.ts` `clearCache`, the last TypeScript reader of
 * `nile_library` and `nile_install_info`, is deleted with `nile/stores.ts`. Both are listed in `DELETED_IN_PHASE_98_2`; the
 * Amazon stores are Rust-only and their `storeTable.json` rows are in `EXTRA_ROWS`. 82-STATE-OWNERSHIP.md records it.
 */
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'

import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const ROOT = join(__dirname, '..', '..', '..')
const OWNERSHIP_DOC =
  '.planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md'
const REGISTERED = 'src/backend/stores/__tests__/fixtures/registeredStores.json'

/** The phase this plan runs in: mirrors due here are gone, mirrors due later must still exist. */
const CURRENT_PHASE = 85

/**
 * Mirrors a Phase 86 plan has already deleted. Their schedule cell is still 86 (the slice that
 * deletes them, 82-STATE-OWNERSHIP.md), but 86 is not finished, so `CURRENT_PHASE` stays 85 and the
 * "due after 85 still exists" rule would fail them. Each 86 plan that deletes a registration adds its
 * store here (86-11: `gameOverridesStore`; 86-17: `itad_prices`, `itad_steam_gids`; 86-24: `crossover_index`, `umu`, `wikigameinfo`) and its `storeTable.json` row moves to `EXTRA_ROWS`
 * (D-29 row 5); when 86 closes, `CURRENT_PHASE` moves to 86 and this set empties.
 */
const DELETED_IN_PHASE_86: ReadonlySet<string> = new Set([
  'gameOverridesStore',
  'itad_prices',
  'itad_steam_gids',
  'crossover_index',
  'umu',
  'wikigameinfo'
])

/**
 * Mirrors a Phase 87 plan has already deleted, on the same terms as `DELETED_IN_PHASE_86`: the schedule cell is 87,
 * 87 is not finished, and `CURRENT_PHASE` stays 85. 87-37: `wineDownloaderInfoStore` (the wine manager and its store
 * are Rust's; the engine's synchronous release read opens the file itself), its `storeTable.json` row in `EXTRA_ROWS`.
 * 87-56c: `steam_engine_notices` (the engine state and its notices are Rust's; the TS registration in `createStores` is
 * gone, the file keeps its name on disk and its `storeTable.json` row stays in `EXTRA_ROWS` for the Rust host).
 */
const DELETED_IN_PHASE_87: ReadonlySet<string> = new Set([
  'wineDownloaderInfoStore',
  'steam_engine_notices'
])

/**
 * Mirrors a Phase 88 plan has already deleted, on the same terms as `DELETED_IN_PHASE_86`: the schedule cell is 88,
 * 88 is not finished, and `CURRENT_PHASE` stays 85. 88.1-18: `pci_ids_device` and `pci_ids_vendor` (the pci.ids GPU name
 * caches; system information is Rust's, so `createPciIdCaches` went with the TS `utils/systeminfo` tree), their
 * `storeTable.json` rows in `EXTRA_ROWS` for the Rust host. `timestampStore` is also due in 88 and is not deleted yet.
 */
const DELETED_IN_PHASE_88: ReadonlySet<string> = new Set([
  'pci_ids_device',
  'pci_ids_vendor'
])

/**
 * Mirrors a Phase 89 plan has already deleted, on the same terms as `DELETED_IN_PHASE_86`: the schedule cell is 89, 89
 * is not finished, and `CURRENT_PHASE` stays 85. 89-20 (D-28): `steam_library` and `steam_sync` (the Steam library and
 * its Refresh stamp are `gamelib-steamlib`'s; the sidecar reads them through the D-01 library mirror), their
 * `storeTable.json` rows in `EXTRA_ROWS` for the Rust host. `steam_metadata` and `macArchStore` were due in 89 and moved
 * out of it (97 and 92, later 92.1) in the same plan, so neither is listed here.
 */
const DELETED_IN_PHASE_89: ReadonlySet<string> = new Set([
  'steam_library',
  'steam_sync'
])

/**
 * Mirrors a Phase 90.1 plan has already deleted, on the same terms as `DELETED_IN_PHASE_86`: the schedule cell is 90.1,
 * 90.1 is not finished, and `CURRENT_PHASE` stays 85. 90.1-26 (2026-12-04): `steam_update_prompt_ack` (its one reader,
 * `updatePromptAck.ts`, and that file's one importer, `updateLaunchPrompt.ts`, are deleted; the prompt decision and the
 * ack are `gamelib-steaminstall`'s), its `storeTable.json` row in `EXTRA_ROWS` for the Rust host.
 */
const DELETED_IN_PHASE_90_1: ReadonlySet<string> = new Set([
  'steam_update_prompt_ack'
])

/**
 * Mirrors a Phase 90.2 plan has already deleted, on the same terms as `DELETED_IN_PHASE_90_1` (90.2-14 census, D-07:
 * every reader was SC4 TS). 90.2-25 (2026-12-05): `steam_pending_adoption` (its readers, `adoptionStatus`,
 * `adoptionWatch`, `macSteamAdoption`, `playAdoption`, the two route shells and the adoption-state listener, are deleted;
 * Rust holds the adoption watch list, 90.2-13), its `storeTable.json` row in `EXTRA_ROWS` for the Rust host.
 */
const DELETED_IN_PHASE_90_2: ReadonlySet<string> = new Set([
  'steam_pending_adoption'
])

/**
 * Mirrors a Phase 94 plan has already deleted, on the same terms as `DELETED_IN_PHASE_90_2`. 94-30 (2026-12-07): the ten
 * `store_cache/humble_*` stores (the Humble library, sync state, reveal, ownership override, gift, audit, local-redeemed,
 * notified-expiration, settle-declined and Steam app id caches; their readers, `src/backend/humble/`, are deleted and Rust
 * owns every file), their `storeTable.json` rows in `EXTRA_ROWS` for the Rust host. `humbleConfigStore` is also scheduled
 * for 94 in the 82 table's original text but moved to 92 (D-03, D-24; 92.3 since 92.2-01): TS reads it, Rust is its sole writer, so it is
 * not listed here and its registration stays.
 */
const DELETED_IN_PHASE_94: ReadonlySet<string> = new Set([
  'humble_library',
  'humble_sync',
  'humble_revealed',
  'humble_ownership_override',
  'humble_gifted_at',
  'humble_audit',
  'humble_local_redeemed',
  'humble_notified_expiration',
  'humble_settle_declined',
  'humble_steam_appid'
])

/**
 * Mirrors a Phase 91.2 plan has already deleted, on the same terms as `DELETED_IN_PHASE_90_2`. 91.2-14 (2026-12-09): the
 * four `store_cache/legendary_*` stores (the Epic library, install info, per-game override list and game info caches;
 * their readers, the Epic TypeScript, are deleted and Rust owns every file), their `storeTable.json` rows in
 * `EXTRA_ROWS` for the Rust host. `legendaryConfigStore` is also scheduled in the 82 table's original text for 91 but
 * moved to 92 (D-26: the expired flag stays TS; 92.3 since 92.2-01), so it is not listed here and its registration stays.
 */
const DELETED_IN_PHASE_91_2: ReadonlySet<string> = new Set([
  'legendary_library',
  'legendary_install_info',
  'legendary_games_override',
  'legendary_gameinfo'
])

/**
 * Mirrors a Phase 92.1 plan has already deleted, on the same terms as `DELETED_IN_PHASE_91_2`. 92.1-16 (2026-12-13): the
 * eight GOG stores whose last TS reader went with the GOG TypeScript: the three `gog_store` user-state files (installed games,
 * save timestamps, private branches) and the five `store_cache/gog_*` files (library, API info, achievements, install info,
 * playtime sync queue). Their `storeTable.json` rows are in `EXTRA_ROWS` for the Rust host; the Rust `gog` crate owns every
 * file. `gogConfigStore` is also a GOG store but stays registered until 92.3 (D-22: the probe pass reads it), and
 * `macArchStore` moved to 98 (the router's install still calls `checkInstalledMacArch`), so neither is listed here.
 */
const DELETED_IN_PHASE_92_1: ReadonlySet<string> = new Set([
  'gogInstalledGamesStore',
  'gogSyncStore',
  'gogPrivateBranches',
  'gog_library',
  'gog_api_info',
  'gog_achievements',
  'gog_install_info',
  'gog_playtime_sync_queue'
])

/**
 * Mirrors a Phase 92.3 plan has already deleted, on the same terms as `DELETED_IN_PHASE_92_1`. 92.3-20 (2026-12-17): the four account
 * config stores whose last TS reader was the TS sign-in probe pass (deleted in 92.3-19): `gogConfigStore`, `humbleConfigStore`,
 * `legendaryConfigStore` (its `storeExpired` launch hook went with it; Rust's Epic funnel reads the flag from the file, A10) and
 * `nileConfigStore` (dropped from `nile/stores.ts`, which stays for the two caches below). Their `storeTable.json` rows are in `EXTRA_ROWS`
 * for the Rust host. `nile_library` and `nile_install_info` went later, in 98.2 (`DELETED_IN_PHASE_98_2`).
 */
const DELETED_IN_PHASE_92_3: ReadonlySet<string> = new Set([
  'gogConfigStore',
  'nileConfigStore',
  'legendaryConfigStore',
  'humbleConfigStore'
])

/**
 * The two Amazon caches, deleted by 98.2-23 with `storeManagers/nile/stores.ts`: their last TS reader was `utils.ts`
 * `clearCache`, which is Rust's now. Their `storeTable.json` rows are in `EXTRA_ROWS`.
 */
const DELETED_IN_PHASE_98_2: ReadonlySet<string> = new Set([
  'nile_library',
  'nile_install_info'
])

/**
 * `downloadManager`, deleted by 93-21 with the TS download queue (D-16). Rust's `gamelib-downloads` actor is the only writer of
 * the file and the renderer still reads the name, so its `storeTable.json` row is in `EXTRA_ROWS`.
 */
const DELETED_IN_PHASE_93: ReadonlySet<string> = new Set(['downloadManager'])

/**
 * `runsForMeStore`, deleted by 98.1-10 with `src/backend/runsForMe/`. Rust's funnel and the native `setRunsForMe` channel write the
 * file, so its `storeTable.json` row is in `EXTRA_ROWS`.
 */
const DELETED_IN_PHASE_98_1: ReadonlySet<string> = new Set(['runsForMeStore'])

/** Store (TS name) -> the slice that deletes its TS mirror (82-STATE-OWNERSHIP.md). */
const SCHEDULE: Readonly<Record<string, number>> = {
  // 98-02 (2026-12-17): the cells that said 98 name the 98 sub-phase that deletes the last TS reader (97 D-03, the 98 family split);
  // `82-STATE-OWNERSHIP.md` moved with them. configStore: the sign-in frames (`steam/session`) and the boot read it until 98.4.
  // 98.4-12 (2026-12-21): 98.4 -> 98.5. The sign-in frames are deleted; `sessionShim.ts` still reads it (`isLoggedIn`) and
  // `sidecar/bootstrap.ts` builds the registry that holds it, so it goes with the sidecar boot (98.5).
  configStore: 98.5,
  timestampStore: 88,
  // R2: steamConfigStore and steamBottleConfigStore are one file; the file's mirror lives to 96.
  // D-07: its TS consumers end with the bottle helper's.
  steamConfigStore: 96,
  steamBottleConfigStore: 96,
  // 92-02 (D-20..D-22): the 92 cells split by the last reader. gog's TS is deleted in 92.1; the generic probe pass, Amazon and
  // sideload in 92.3 (92.2 is their Rust side; 92.2-01 moved the cells). 92.3-20: the four config stores are deleted
  // (`DELETED_IN_PHASE_92_3`); the Amazon caches and the sideload view stay until 98.
  gogConfigStore: 92.3,
  gogInstalledGamesStore: 92.1,
  gogSyncStore: 92.1,
  gogPrivateBranches: 92.1,
  nileConfigStore: 92.3,
  // 91.2-29 (D-26): the expired flag stayed TS until the TS probe pass was deleted (92.3-19); 92.3-20 deleted the registration.
  legendaryConfigStore: 92.3,
  // 92.3-20 (Decision F): the read-only view the sideload router reads (`sideloadedStoreView.ts`) stays until 98.
  // 98-02: the library router's `games()` feeds the library mirror, so the view goes with the mirrors (98.5).
  sideloadedStore: 98.5,
  humbleConfigStore: 92.3,
  downloadManager: 93,
  gameOverridesStore: 86,
  migrationsStore: 85,
  wineDownloaderInfoStore: 87,
  // 92-02: GOG is the only reader (`offerWindowsReinstall`, the Epic caller, never touches the store). 92.1-17: that reader is the
  // thin GOG router's `install` (`checkInstalledMacArch`), deleted in 98 with the router pair (92.2-01, H2).
  // 98-02: the reader is `macArch/recovery.ts` (`checkInstalledMacArch`), a `macArch/*` file (98.3).
  // 98.3-16 (2026-12-21): 98.3 -> 98.5. `macArch/recovery.ts` is deleted (98.3-12); no TS reader is left, so the store goes with
  // `macArch/stores.ts` and the mirrors (98.5).
  macArchStore: 98.5,
  // 98.1-10 (2026-12-19): the last TS reader was the compatibility-marks toggle (96 had deleted the earlier ones), so the cell moved
  // 96 -> 98.1 with the channels going native; `82-STATE-OWNERSHIP.md` moved with it.
  runsForMeStore: 98.1,
  uploadedLogs: 84,
  steam_library: 89,
  gog_library: 92.1,
  legendary_library: 91.2,
  // 92.3-20: `utils.ts` `clearCache` still emptied and rewrote both Amazon caches, so `nile/stores.ts` stayed until 98.
  // 98-02: `utils.ts` `clearCache` was the last reader of both Amazon caches (98.2); 98.2-23 deleted it and the store module.
  nile_library: 98.2,
  // 98-02: the readers are `bridge/bridgeVerdict.ts` and `bottleInstallRoute.ts` (Steam bridge, 98.3).
  // 98.3-16 (2026-12-21): 98.3 -> 98.4. `bridgeVerdict.ts` is deleted; the one reader left is the Steam router's `memberReads.ts`,
  // whose last caller is `protocol.ts` (98.4).
  // 98.4-12 (2026-12-21): 98.4 -> 98.5. `protocol.ts` and `memberReads.ts` are deleted and no code reads the store, but
  // `steam/stores.ts` still constructs it; it goes with `steam/stores.ts` and the mirrors (98.5).
  steam_metadata: 98.5,
  steam_sync: 89,
  steam_pending_adoption: 90.2,
  steam_update_prompt_ack: 90.1,
  // 98-02: no TS reader is left; the store goes with `steam/stores.ts` and the mirrors (98.5).
  steam_known_fix_reports: 98.5,
  // 90.2-14 (ruling 6): the bridge arm reads it from bridge/directLaunchBridge.ts until the DRM slice.
  // 98-02: its readers (`directLaunch/`, the bridge arm) are deleted; the store goes with `steam/stores.ts` and the mirrors (98.5).
  steam_direct_launch_verdict: 98.5,
  steam_engine_notices: 87,
  gog_api_info: 92.1,
  gog_achievements: 92.1,
  gog_install_info: 92.1,
  gog_playtime_sync_queue: 92.1,
  // 98-02: as `nile_library` (98.2).
  nile_install_info: 98.2,
  legendary_install_info: 91.2,
  legendary_games_override: 91.2,
  legendary_gameinfo: 91.2,
  humble_library: 94,
  humble_sync: 94,
  humble_revealed: 94,
  humble_ownership_override: 94,
  humble_gifted_at: 94,
  humble_audit: 94,
  humble_local_redeemed: 94,
  humble_notified_expiration: 94,
  humble_settle_declined: 94,
  humble_steam_appid: 94,
  crossover_index: 86,
  itad_prices: 86,
  itad_steam_gids: 86,
  pci_ids_device: 88,
  pci_ids_vendor: 88,
  wikigameinfo: 86,
  umu: 86
}

/**
 * The settings documents (`<appFolder>/config.json` and `GamesConfig/<app>.json`): not registry
 * stores, so their deletion cells are in the ownership table's notes. R3: their last TS readers (the
 * config.json-wins settings resync and the settingChanged bus) port at the shell cutover, 98.
 */
const SETTINGS_SCHEDULE: Readonly<Record<string, number>> = {
  // 98-02: the readers are config.ts and game_config.ts importers up to `protocol.ts`, `appshell/releases.ts`, `appshell/themes.ts`
  // and the boot (98.4).
  // 98.4-12 (2026-12-21): 98.4 -> 98.5. Those readers are deleted; `sidecar/bootstrap.ts` still builds `createGlobalConfig` and
  // `createGameConfigs` (the config.json and GamesConfig mirrors), so they go with the sidecar boot (98.5).
  'settings/global': 98.5,
  'GamesConfig/*': 98.5
}

/** The ownership table's row name for each settings document. */
const SETTINGS_OWNERSHIP_ROW: Readonly<Record<string, string>> = {
  'settings/global': 'global-config',
  'GamesConfig/*': 'games-config'
}

/**
 * TS mirrors no registration in registeredStores.json reaches, named by the class or construction
 * that is the mirror: the settings documents are the config classes. (The `steam_update_prompt_ack` cache, built
 * through a helper the registration scan does not see, was the last such cache; 90.1-26 deleted it.)
 */
const DOCUMENTED_CLASSES: Readonly<
  Record<string, { file: string; code: string }>
> = {
  'settings/global': {
    file: 'src/backend/config.ts',
    code: 'abstract class GlobalConfig'
  },
  'GamesConfig/*': {
    file: 'src/backend/game_config.ts',
    code: 'abstract class GameConfig'
  }
}

/** Measured 2026-11-22 (85-21): 55 registry rows plus 2 settings documents. Never lower it. */
const SCHEDULE_FLOOR = 50

interface Registration {
  registeredAs: string | null
  options: { name?: string }
}

/** The TS name a registration is known by (a CacheStore by its file name). */
function registeredNames(registrations: readonly Registration[]): Set<string> {
  return new Set(
    registrations.map((r) => r.registeredAs ?? r.options.name ?? 'config')
  )
}

/** Whether a documented TS class still exists: its code, comments stripped, in its file. */
function hasDocumentedClass(entry: { file: string; code: string }): boolean {
  const path = join(ROOT, entry.file)
  return (
    existsSync(path) &&
    stripSourceComments(readFileSync(path, 'utf8')).includes(entry.code)
  )
}

/** Whether `store`'s TS mirror still exists, by registration or by documented class. */
function mirrorExists(store: string, registered: ReadonlySet<string>): boolean {
  if (registered.has(store)) return true
  const doc = DOCUMENTED_CLASSES[store]
  return doc !== undefined && hasDocumentedClass(doc)
}

/** Mirrors on the wrong side of the current phase (empty when the schedule holds). */
function scheduleViolations(
  schedule: Readonly<Record<string, number>>,
  registered: ReadonlySet<string>,
  phase: number,
  deletedEarly: ReadonlySet<string> = new Set()
): string[] {
  const out: string[] = []
  for (const [store, due] of Object.entries(schedule)) {
    const exists = mirrorExists(store, registered)
    const gone = due <= phase || deletedEarly.has(store)
    if (!gone && !exists) out.push(`${store}: due ${due}, mirror missing`)
    if (gone && exists) out.push(`${store}: due ${due}, mirror still present`)
  }
  return out
}

/** Cells of a markdown table row, trimmed, with backticks dropped. */
function cells(line: string): string[] {
  return line
    .split('|')
    .slice(1, -1)
    .map((c) => c.trim().replace(/`/g, ''))
}

/** The "Persisted stores" table of the ownership doc: store -> its "TS mirror deleted" phase. */
function ownershipDocSchedule(doc: string): Record<string, number> {
  const start = doc.indexOf('## Persisted stores')
  const end = doc.indexOf('### Persisted state outside the store registry')
  if (start < 0 || end < start) throw new Error('ownership doc sections moved')
  const lines = doc
    .slice(start, end)
    .split('\n')
    .filter((l) => l.startsWith('|'))
  const header = cells(lines[0] ?? '')
  const col = header.indexOf('TS mirror deleted')
  if (col < 0) throw new Error('no "TS mirror deleted" column')
  const out: Record<string, number> = {}
  for (const line of lines.slice(2)) {
    const row = cells(line)
    out[row[0] ?? ''] = Number(row[col])
  }
  return out
}

/** The notes cell of a row in "Persisted state outside the store registry". */
function outsideRegistryNotes(doc: string, rowName: string): string {
  const start = doc.indexOf('### Persisted state outside the store registry')
  const end = doc.indexOf('## In-memory owners')
  const line = doc
    .slice(start, end)
    .split('\n')
    .find((l) => l.startsWith(`| \`${rowName}\` |`))
  return line === undefined ? '' : (cells(line).at(-1) ?? '')
}

describe('TS-mirror deletion schedule (D-19)', () => {
  const registrations = JSON.parse(
    readFileSync(join(ROOT, REGISTERED), 'utf8')
  ) as Registration[]
  const registered = registeredNames(registrations)
  const doc = readFileSync(join(ROOT, OWNERSHIP_DOC), 'utf8')

  it('pins a row for every persisted store and both settings documents', () => {
    assertAtOrAboveFloor(
      'storeMirrorSchedule rows',
      Object.keys(SCHEDULE).length + Object.keys(SETTINGS_SCHEDULE).length,
      SCHEDULE_FLOOR
    )
  })

  it('equals the "TS mirror deleted" column of 82-STATE-OWNERSHIP.md', () => {
    expect(ownershipDocSchedule(doc)).toEqual(SCHEDULE)
  })

  it.each(Object.entries(SETTINGS_SCHEDULE))(
    '%s is due at %d in the ownership notes (R3)',
    (docKey, due) => {
      const row = SETTINGS_OWNERSHIP_ROW[docKey] ?? ''
      const notes = outsideRegistryNotes(doc, row)
      expect(notes).toContain(`TS mirror deleted: ${due}`)
      expect(notes).toContain('R3')
    }
  )

  it('every registered store has a schedule row', () => {
    const unscheduled = [...registered].filter((n) => !(n in SCHEDULE))
    expect(unscheduled).toEqual([])
  })

  it(`every mirror due after ${CURRENT_PHASE} still exists and none due by ${CURRENT_PHASE} does`, () => {
    expect(
      scheduleViolations(
        { ...SCHEDULE, ...SETTINGS_SCHEDULE },
        registered,
        CURRENT_PHASE,
        new Set([
          ...DELETED_IN_PHASE_86,
          ...DELETED_IN_PHASE_87,
          ...DELETED_IN_PHASE_88,
          ...DELETED_IN_PHASE_89,
          ...DELETED_IN_PHASE_90_1,
          ...DELETED_IN_PHASE_90_2,
          ...DELETED_IN_PHASE_91_2,
          ...DELETED_IN_PHASE_92_1,
          ...DELETED_IN_PHASE_92_3,
          ...DELETED_IN_PHASE_93,
          ...DELETED_IN_PHASE_94,
          ...DELETED_IN_PHASE_98_1,
          ...DELETED_IN_PHASE_98_2
        ])
      )
    ).toEqual([])
  })

  it('every store a Phase 87 plan deleted is scheduled for 87 and has no registration', () => {
    for (const store of DELETED_IN_PHASE_87) {
      expect([store, SCHEDULE[store]]).toEqual([store, 87])
      expect([store, registered.has(store)]).toEqual([store, false])
    }
  })

  it('every store a Phase 88 plan deleted is scheduled for 88 and has no registration', () => {
    for (const store of DELETED_IN_PHASE_88) {
      expect([store, SCHEDULE[store]]).toEqual([store, 88])
      expect([store, registered.has(store)]).toEqual([store, false])
    }
  })

  it('every store a Phase 89 plan deleted is scheduled for 89 and has no registration', () => {
    for (const store of DELETED_IN_PHASE_89) {
      expect([store, SCHEDULE[store]]).toEqual([store, 89])
      expect([store, registered.has(store)]).toEqual([store, false])
    }
  })

  it('every store a Phase 90.1 plan deleted is scheduled for 90.1, has no registration and no documented class', () => {
    for (const store of DELETED_IN_PHASE_90_1) {
      expect([store, SCHEDULE[store]]).toEqual([store, 90.1])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
    }
  })

  it('DELETED_IN_PHASE_90_2 lists every mirror scheduled for 90.2 and no other (D-07, SC4)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 90.2)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_90_2].sort())
  })

  it('every store a Phase 90.2 plan deleted is scheduled for 90.2, has no registration and no documented class', () => {
    expect(DELETED_IN_PHASE_90_2.size).toBeGreaterThan(0)
    for (const store of DELETED_IN_PHASE_90_2) {
      expect([store, SCHEDULE[store]]).toEqual([store, 90.2])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
  })

  it('DELETED_IN_PHASE_98_2 lists every mirror scheduled for 98.2 and no other, each with no registration and no documented class (98.2-23)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 98.2)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_98_2].sort())
    for (const store of DELETED_IN_PHASE_98_2) {
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
  })

  it('DELETED_IN_PHASE_93 lists every mirror scheduled for 93 and no other, each with no registration and no documented class (93-21)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 93)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_93].sort())
    for (const store of DELETED_IN_PHASE_93) {
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
  })

  it('DELETED_IN_PHASE_94 lists every mirror scheduled for 94 and no other (94-30, SC4)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 94)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_94].sort())
  })

  it('DELETED_IN_PHASE_91_2 lists every mirror scheduled for 91.2 and no other (91.2-29)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 91.2)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_91_2].sort())
  })

  it('DELETED_IN_PHASE_92_1 lists every mirror scheduled for 92.1 and no other (92.1-17)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 92.1)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_92_1].sort())
  })

  it('DELETED_IN_PHASE_92_3 lists every mirror scheduled for 92.3 and no other (92.3-20)', () => {
    const due = Object.entries(SCHEDULE)
      .filter(([, phase]) => phase === 92.3)
      .map(([store]) => store)
      .sort()
    expect(due).toEqual([...DELETED_IN_PHASE_92_3].sort())
  })

  it('every store a Phase 92.3 plan deleted is scheduled for 92.3, has no registration and no documented class, and the sideload view stays registered until its 98 sub-phase (92.3-20, 98-02)', () => {
    expect(DELETED_IN_PHASE_92_3.size).toBe(4)
    for (const store of DELETED_IN_PHASE_92_3) {
      expect([store, SCHEDULE[store]]).toEqual([store, 92.3])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
    // 98-02 (2026-12-17): 98 -> the 98 sub-phase that deletes each store's last reader (the sideload view's library router,
    // 98.5; the Amazon caches' `clearCache` went in 98.2-23).
    const STAYS_UNTIL: Readonly<Record<string, number>> = {
      sideloadedStore: 98.5
    }
    for (const [store, due] of Object.entries(STAYS_UNTIL)) {
      expect([store, SCHEDULE[store]]).toEqual([store, due])
      expect([store, registered.has(store)]).toEqual([store, true])
    }
  })

  it('every store a Phase 92.1 plan deleted is scheduled for 92.1, has no registration and no documented class, and macArchStore stays registered until 98.5 (92.1-17, 92.2-01, 98-02, 98.3-16)', () => {
    expect(DELETED_IN_PHASE_92_1.size).toBe(8)
    for (const store of DELETED_IN_PHASE_92_1) {
      expect([store, SCHEDULE[store]]).toEqual([store, 92.1])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
    expect(SCHEDULE['macArchStore']).toBe(98.5)
    expect(registered.has('macArchStore')).toBe(true)
  })

  it('every store a Phase 91.2 plan deleted is scheduled for 91.2, has no registration and no documented class, and legendaryConfigStore went in 92.3 (91.2-29, 92.3-20)', () => {
    expect(DELETED_IN_PHASE_91_2.size).toBe(4)
    for (const store of DELETED_IN_PHASE_91_2) {
      expect([store, SCHEDULE[store]]).toEqual([store, 91.2])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
    expect(SCHEDULE['legendaryConfigStore']).toBe(92.3)
    expect(registered.has('legendaryConfigStore')).toBe(false)
  })

  it('every store a Phase 94 plan deleted is scheduled for 94, has no registration and no documented class, and humbleConfigStore went in 92.3 (94-30, 92.3-20)', () => {
    expect(DELETED_IN_PHASE_94.size).toBe(10)
    for (const store of DELETED_IN_PHASE_94) {
      expect([store, SCHEDULE[store]]).toEqual([store, 94])
      expect([store, registered.has(store)]).toEqual([store, false])
      expect([store, DOCUMENTED_CLASSES[store]]).toEqual([store, undefined])
      expect([store, mirrorExists(store, registered)]).toEqual([store, false])
    }
    expect(SCHEDULE['humbleConfigStore']).toBe(92.3)
    expect(registered.has('humbleConfigStore')).toBe(false)
  })

  it('every store a Phase 86 plan deleted is scheduled for 86 and has no registration', () => {
    for (const store of DELETED_IN_PHASE_86) {
      expect([store, SCHEDULE[store]]).toEqual([store, 86])
      expect([store, registered.has(store)]).toEqual([store, false])
    }
  })

  it('the migrations store has no registration and no TS class (D-06)', () => {
    expect(registered.has('migrationsStore')).toBe(false)
    expect(registrations.some((r) => r.options.name === 'migrations')).toBe(
      false
    )
    expect(DOCUMENTED_CLASSES['migrationsStore']).toBeUndefined()
  })

  it('every documented TS class names a real construction today', () => {
    for (const [store, entry] of Object.entries(DOCUMENTED_CLASSES)) {
      expect([store, hasDocumentedClass(entry)]).toEqual([store, true])
    }
  })

  it('self-test: a store due later with no mirror, and a store due now with one, both fail', () => {
    const fake = new Set(['configStore', 'migrationsStore'])
    expect(
      scheduleViolations(
        { configStore: 98.5, gogConfigStore: 92, migrationsStore: 85 },
        fake,
        CURRENT_PHASE
      )
    ).toEqual([
      'gogConfigStore: due 92, mirror missing',
      'migrationsStore: due 85, mirror still present'
    ])
  })

  it('self-test: a store deleted early in 86 passes, and one still registered while listed fails', () => {
    const early = new Set(['crossover_index'])
    expect(
      scheduleViolations({ crossover_index: 86 }, new Set(), 85, early)
    ).toEqual([])
    expect(
      scheduleViolations(
        { crossover_index: 86 },
        new Set(['crossover_index']),
        85,
        early
      )
    ).toEqual(['crossover_index: due 86, mirror still present'])
  })

  it('self-test: the doc parser reads a store row and its phase', () => {
    const fixture = [
      '## Persisted stores',
      '',
      '| store | kind | TS mirror deleted | notes |',
      '| --- | --- | --- | --- |',
      '| `configStore` | user-state | 98.5 | x |',
      '',
      '### Persisted state outside the store registry',
      '',
      '| state | notes |',
      '| --- | --- |',
      '| `global-config` | TS mirror deleted: 98.5 (R3) |',
      '',
      '## In-memory owners'
    ].join('\n')
    expect(ownershipDocSchedule(fixture)).toEqual({ configStore: 98.5 })
    expect(outsideRegistryNotes(fixture, 'global-config')).toBe(
      'TS mirror deleted: 98.5 (R3)'
    )
  })
})
