/**
 * Phase 87 per-sub-slice delete gate (87-03, D-06). The engine and wine ports are one phase with
 * several sub-slices, and each sub-slice gets its own `describe('<name>PortComplete')`, runnable
 * alone with `-t '<name>PortComplete'`, built on `runSlice` from `backend/testUtils/portSliceGate`
 * (the helper the 86 info gate uses). A slice's describe fails if a TS file the port deleted comes
 * back, a deleted identifier is named in non-test code, a TS `ipc.handle` or `ipc.on` registers one
 * of the slice's native channels, or a rollback flag string appears under src/ or src-tauri/src.
 *
 * The D-06 sub-slices, in the order the phase deletes them: runtimes (87-18, below), wineDownloads,
 * wineCore (87-24), tools, bottles, engine. A sub-slice with no describe yet has none because a `SliceSpec`
 * with nothing deleted would pass vacuously, so the plan that deletes a sub-slice adds its `describe('<name>PortComplete', () =>
 * runSlice(SPEC))` here RED first (the files and identifiers still exist), then deletes the TS and
 * watches it go green. Never lower a floor or widen an allow-list to turn a red run green.
 *
 * 98.5-11 (2026-12-22): every TS shim, twin and view of the engine and wine ports is deleted, so the shim schedule
 * (`engineWineShimSchedule`) and the `engineWineSurvivors` table that 87-57 compared with it went with their subject.
 *
 * D-06 no rollback: neither `GAMELIB_ENGINE` nor `GAMELIB_WINE` may appear anywhere under src/ or
 * src-tauri/src, from the first commit. There is no flag, no dual path and no fallback window; the
 * `noRollbackFlag` describe holds that for the whole phase, independent of any sub-slice. This file
 * names the two flags to forbid them and lives under `__tests__`, which the walk skips.
 *
 * Modelled on loggerPortComplete (82 D-05): every scan runs over comment-stripped text (the flag
 * scan reads raw text, so a flag named in a comment is still caught), every walk has a floor on the
 * files it read, and the self-tests at the bottom plant a violation and watch each scan fail.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { findRollbackFlag, walkStripped } from 'backend/testUtils/infoPortGate'
import type { SliceSpec } from 'backend/testUtils/portSliceGate'
import {
  BACKEND_FILES_FLOOR,
  flagWalk,
  rustWalk,
  runSlice,
  RUST_FILES_FLOOR,
  SCANNED_FILES_FLOOR,
  tsWalk
} from 'backend/testUtils/portSliceGate'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

/** The two rollback flags D-06 forbids; named here once so the scan and its self-tests agree. */
const FORBIDDEN_FLAGS = ['GAMELIB_ENGINE', 'GAMELIB_WINE'] as const

/**
 * 87-18, D-06, D-14 and D-15: the runtimes sub-slice is Rust's. The TS slice (the lutris list, the
 * installed check, the download and its tar helper), its unit test and its oracle are deleted; the
 * goldens and the recordings stay for the Rust replay (`golden_runtimes.rs`), and so does the
 * `test_data` archive the wine-manager oracle still serves until its own port. The renderer's
 * `isRuntimeInstalled` and `downloadRuntime` are native `wine` channels, and the launcher reaches the
 * same ops through two shims, deleted since with the TS launcher.
 */
const RUNTIMES: SliceSpec = {
  deleted: [
    'src/backend/wine/runtimes/runtimes.ts',
    'src/backend/wine/runtimes/util.ts',
    'src/backend/wine/runtimes/__tests__/runtimes/utils.test.ts',
    'src/backend/wine/__tests__/oracle/runtimes.oracle.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/runtimes',
    'src-tauri/crates/gamelib-wine/tests/fixtures/recorded/runtimes',
    'src/backend/wine/runtimes/__tests__/runtimes/test_data/ArchiveWithSubfolder.tar.xz'
  ],
  forbiddenIdentifiers: ['getAssetDataFromDownload', 'RuntimePaths'],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_WINE',
  manifestSlice: 'wine',
  channelsFloor: 2
}

describe('runtimesPortComplete', () => {
  runSlice(RUNTIMES)
})

/**
 * 87-22, D-06 and D-15: the wine-downloads sub-slice is Rust's (87-19 ported it, 87-20 switched the
 * three channels). The TS wine manager (the install, the remove and the list refresh, the seven
 * release feeds and the downloader), their five unit tests and the wine-manager oracle are deleted;
 * the goldens, the state and the recordings stay for the Rust replay (`golden_wine_manager.rs`).
 * `stores.ts` stayed until 87-37, which deleted it with the `wineDownloaderInfoStore` mirror (the TS DXMT that read
 * it went in the same plan): the store's `storeTable.json` row lives on in the generator's EXTRA_ROWS so the Rust
 * `StoreHost` keeps owning it (T-87-35, D-29 row 5), and the engine's synchronous release read opens the file Rust
 * writes (`engine/wineManagerReleases.ts`).
 */
const WINE_DOWNLOADS: SliceSpec = {
  deleted: [
    'src/backend/wine/manager/utils.ts',
    'src/backend/wine/manager/downloader/main.ts',
    'src/backend/wine/manager/downloader/utilities.ts',
    'src/backend/wine/manager/downloader/constants.ts',
    'src/backend/wine/manager/__tests__/removeWineVersion.test.ts',
    'src/backend/wine/manager/downloader/__tests__/main/getter.test.ts',
    'src/backend/wine/manager/downloader/__tests__/utilities/geProtonArch.test.ts',
    'src/backend/wine/manager/downloader/__tests__/utilities/rest.test.ts',
    'src/backend/wine/manager/downloader/__tests__/utilities/unzip.test.ts',
    'src/backend/wine/__tests__/oracle/wineManager.oracle.test.ts',
    'src/backend/wine/manager/stores.ts',
    'src/backend/wine/manager'
  ],
  kept: [
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/wine_manager',
    'src-tauri/crates/gamelib-wine/tests/fixtures/recorded/wine_manager'
  ],
  forbiddenIdentifiers: [
    'updateWineListsIfOutdated',
    'WineManagerDeps',
    'getAvailableVersions',
    'fetchReleases',
    'PROTONGE_URL',
    'WINESTAGINGMACOS_URL',
    'createWineManagerStores',
    'wineDownloaderInfoStore'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_WINE',
  manifestSlice: 'wine',
  channelsFloor: 5,
  storeRowKeys: ['store/wine-downloader-info']
}

describe('wineDownloadsPortComplete', () => {
  runSlice(WINE_DOWNLOADS)
})

/**
 * 87-24, D-06, D-14, D-15 and D-22: the wine core is Rust's (87-21 ported it, 87-24 switched its callers).
 * The renderer's `wine.isValidVersion` is a native `wine` channel and `validWine` is one scheduled shim
 * (`enginewine/wineCore.ts`). 88.2-24 deleted the shim with the TS command runner, the last caller of `launcher.validWine`
 * (the member went too), and the runner's `runWineCommand` twin with its wineCore oracle and test-only env copy. The
 * fixtures that oracle recorded stay: `gamelib-wine`'s `golden_wine_core` replays them. The sync env builders
 * (`setupEnvVars`, `setupWineEnvVars`) were deleted from `launcher.ts` in 88.1-17. `validWine` is no forbidden identifier
 * because `wine_valid` (the Rust op) is named for it and the renderer's `wine.isValidVersion` runs it; it is asserted below.
 */
const WINE_CORE: SliceSpec = {
  deleted: [],
  kept: [
    'src-tauri/crates/gamelib-wine/tests/fixtures/vectors/wine_env.json',
    'src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json',
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/wine_command'
  ],
  forbiddenIdentifiers: [],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_WINE',
  manifestSlice: 'wine',
  channelsFloor: 6
}

describe('wineCorePortComplete', () => {
  runSlice(WINE_CORE)
})

/**
 * 87-26, D-06, D-14, D-15 and D-22: wine discovery is Rust's (87-23 ported it, 87-26 switched its callers).
 * The renderer's `getAlternativeWine` is a native `wine` channel; `config.ts`'s `getAlternativeWine` and its
 * shim (`enginewine/wineDiscovery.ts`) are deleted (98.1-06); the still-TS engine's CrossOver
 * locator reaches `wine_discover_crossover` through one intra-phase shim (`enginewine/intraPhase.ts`,
 * `discoverCrossover`, removed with the engine TS in 87-56). The TS discovery functions in
 * `utils/compatibility_layers.ts` and the discovery oracle test are deleted; the goldens and vectors stay for
 * the Rust replay (`golden_discovery.rs`), and `getDefaultWineBinary` stays as a scheduled twin pinned to
 * `default_wine.json` (`enginewine/__tests__/defaultWineTwin.test.ts`), so it is not a forbidden identifier.
 */
const WINE_DISCOVERY: SliceSpec = {
  deleted: [
    'src/backend/wine/__tests__/oracle/wineDiscovery.oracle.test.ts',
    // 98.1-06: the `discoverAlternativeWine` shim left with `config.ts`'s `getAlternativeWine`.
    'src/backend/enginewine/wineDiscovery.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/discovery',
    'src-tauri/crates/gamelib-wine/tests/fixtures/vectors/default_wine.json'
  ],
  forbiddenIdentifiers: [
    'getLinuxWineSet',
    'getWineOnMac',
    'getWineskinWine',
    'getCrossover',
    'getGamePortingToolkitWine',
    'getSystemGamePortingToolkitWine',
    'getWhisky',
    'getCustomWinePaths',
    'getWineLibs',
    'getMacOsWineSet',
    'WineDiscoveryDeps',
    'LinuxWineDiscoveryDeps'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_WINE',
  manifestSlice: 'wine',
  channelsFloor: 7
}

describe('wineDiscoveryPortComplete', () => {
  runSlice(WINE_DISCOVERY)
})

/**
 * 87-37, D-06, D-08, D-14 and D-15: the tools sub-slice is Rust's (87-27..87-33 ported it, 87-34..87-36 switched
 * every caller). The TS tools tree (`index`, `dxmt`, `machoExports`, `toolsState`, the five winetricks modules),
 * its unit tests and the dxvk, dxmt and winetricks oracles are deleted with the `tools-state` and
 * `winetricks-queue` boot steps. The goldens, the recordings and the pure-parse vectors stay for the Rust replay
 * (`golden_dxvk.rs`, `golden_dxmt.rs`, `golden_winetricks.rs`). The three source-text gates dropped with the
 * tree (`winetricksInstallPathInvariant`, `toolSettingsWiring`, `runWineCommandOnGameGuard`) are covered by the
 * Rust tests the 87-37 SUMMARY names.
 */
const TOOLS: SliceSpec = {
  deleted: [
    'src/backend/tools/index.ts',
    'src/backend/tools/dxmt.ts',
    'src/backend/tools/machoExports.ts',
    'src/backend/tools/toolsState.ts',
    'src/backend/tools/winetricksApplyGuard.ts',
    'src/backend/tools/winetricksEnvironment.ts',
    'src/backend/tools/winetricksListParse.ts',
    'src/backend/tools/winetricksOutputClassifier.ts',
    'src/backend/tools/winetricksQueue.ts',
    'src/backend/tools/__tests__',
    'src/backend/tools/__tests__/oracle/dxvk.oracle.test.ts',
    'src/backend/tools/__tests__/oracle/dxmt.oracle.test.ts',
    'src/backend/tools/__tests__/oracle/winetricks.oracle.test.ts',
    'src/backend/testUtils/testToolsState.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/dxvk',
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/dxmt',
    'src-tauri/crates/gamelib-wine/tests/fixtures/golden/winetricks',
    'src-tauri/crates/gamelib-wine/tests/fixtures/recorded/dxvk',
    'src-tauri/crates/gamelib-wine/tests/fixtures/recorded/dxmt',
    'src-tauri/crates/gamelib-wine/tests/fixtures/recorded/winetricks',
    'src-tauri/crates/gamelib-wine/tests/fixtures/vectors/winetricks_pure.json'
  ],
  forbiddenIdentifiers: [
    'createTools',
    'createDxvk',
    'createWinetricks',
    'createWinetricksQueue',
    'createToolsState',
    'createWinetricksEnvironment',
    'registerDxmtListeners',
    'installOrUpdateTool'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_WINE',
  manifestSlice: 'wine',
  channelsFloor: 9
}

describe('toolsPortComplete', () => {
  runSlice(TOOLS)
})

/**
 * 87-43, D-06, D-08, D-16 and D-24: the bottle switch, the TS bottle primitives and the conf writer are Rust's
 * (87-38..87-41 ported them, 87-42 switched every caller). `bottlePrimitives.ts` (the kill, the guarded removal and
 * the fallback creation reference, plus the re-exports of the twin's helpers), `engineSwitch.ts` (the switcher, the
 * marker writers and the switch context) and `adoptBottle.ts` (the cxbottle.conf writer) are deleted with their unit
 * tests and the two bottle oracles. The fake that stood in for Rust's bottle ops no longer runs a TS reference. The
 * goldens, the state bottles and the vectors stay for the Rust replay (`golden_bottles.rs`, `golden_switch.rs`,
 * `switch_incidents.rs`, `twin_vectors.rs`).
 *
 * Four modules the plan named stay, because the still-TS launch step (`launchEngine.ts`, `toolSettings.ts`,
 * `gameEngineState.ts`, `engineDecision.ts`) still calls them synchronously until 87-50..87-56 move it to Rust:
 * `bottleLedger.ts` (the running-games mirror `engineDecision` reads), `engineRegistry.ts` (the validating selection
 * registry over the view), `perGameBottle.ts` (`ensureGameBottle`) and `gamePrefix.ts` (`resolveGamePrefix`). The two
 * identifiers of the gate that name them (`createBottleLedger`, `createEngineRegistry`, `createPerGameBottleFlights`,
 * `resolveGamePrefix`) are therefore not forbidden here; the engine slice's own gate (87-56) forbids them.
 */
const BOTTLES: SliceSpec = {
  deleted: [
    'src/backend/engine/bottlePrimitives.ts',
    'src/backend/engine/engineSwitch.ts',
    'src/backend/engine/adoptBottle.ts',
    'src/backend/engine/__tests__/bottlePrimitives.test.ts',
    'src/backend/engine/__tests__/engineSwitch.test.ts',
    'src/backend/engine/__tests__/adoptBottle.test.ts',
    'src/backend/engine/__tests__/oracle/bottles.oracle.test.ts',
    'src/backend/engine/__tests__/oracle/engineSwitch.oracle.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-engine/tests/fixtures/state/bottles',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/bottles',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/switch',
    'src-tauri/crates/gamelib-engine/tests/fixtures/vectors/bottle_twin.json',
    'src-tauri/crates/gamelib-engine/tests/fixtures/vectors/selection_registry.json'
  ],
  forbiddenIdentifiers: [
    'createEngineSwitcher',
    'EngineSwitcher',
    'EngineSwitchDeps',
    'EngineSwitchContext',
    'buildCxbottleConf',
    'writeCxbottleConf',
    'switchServicesFrom',
    'switchContextFrom'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_ENGINE',
  manifestSlice: 'engine',
  channelsFloor: 3
}

describe('bottlesPortComplete', () => {
  runSlice(BOTTLES)

  // 98.3-16 (2026-12-21): the bottle fake (`testUtils/fakeBottleRust.ts`) is deleted with its last user, so its "runs no TS
  // reference" check goes with its subject.
})

/**
 * 87-56, D-06 and D-21: the engine sub-slice, as far as it can go. 87-52 moved the launch step to Rust (the select,
 * the settings read, the deadline and the end), 87-53 the dialogs and the flows, 87-54 the Steam decision, deadline and
 * state record, 87-55 the bridge's tool runs. `launchEngine.ts` (the step, its deadline arming and its end),
 * `launchDeadline.ts`, `gameProcessWatch.ts` (the first-match watcher), `engineDialogs.ts` and `pinEngine.ts` (the TS
 * pin download the step handed its switch) have no caller left, so they are deleted with their unit tests, the launch
 * oracle and `legacyBottleUntouched.test.ts` (it ran the TS step over a legacy bottle; the legacy bottle is replayed
 * by `gamelib-engine`'s switch goldens, `switch_incidents.rs`, and its launch goldens). The runtime builds no
 * deadlines and no per-launch state. The launch goldens stay for the Rust replay (`golden_launch.rs`).
 *
 * `processListing.ts` (the `ps` / `pgrep` listing) moved to `storeManagers/steam/`, beside the one monitor that reads it.
 *
 * 87-56c deleted the rest: `src/backend/engine` does not exist, with its tests, the four oracles and
 * `oracle/fixtureBottles.ts`, as do `services/engineServices.ts`, `testUtils/testEngineRuntime.ts`,
 * `testUtils/testEngineState.ts` and `enginewine/intraPhase.ts`. The two census tests that guarded live code
 * (`launcherOverlayCensus` for `launcher.ts`, T-61-43, and `managerOverlayCensus` for the store managers, T-61-45) moved to
 * `src/backend/__tests__` unchanged in what they assert; both went later with their subjects (92.3-20, 98.3-10). The measured-importer map
 * (`describe('engineOutsideImporters')`) that 87-56a added to drive the switches is gone with the directory it mapped:
 * the deleted list below supersedes it, and the TS factories and builders that died are forbidden identifiers. The
 * `engineRuntime` and `engineState` boot steps and deps members, the `steam_engine_notices` TS registration (its
 * `storeTable.json` row stays for the Rust host, `storeRowKeys`) and the "engine runtime builds no launch deadlines"
 * check (its subject is gone) went in the same plan.
 */
const ENGINE: SliceSpec = {
  deleted: [
    'src/backend/engine/launchEngine.ts',
    'src/backend/engine/launchDeadline.ts',
    'src/backend/engine/gameProcessWatch.ts',
    'src/backend/engine/engineDialogs.ts',
    'src/backend/engine/pinEngine.ts',
    'src/backend/engine/processListing.ts',
    'src/backend/engine/__tests__/launchEngine.test.ts',
    'src/backend/engine/__tests__/launchEngine.deadline.test.ts',
    'src/backend/engine/__tests__/launchDeadline.test.ts',
    'src/backend/engine/__tests__/gameProcessWatch.test.ts',
    'src/backend/engine/__tests__/processListing.test.ts',
    'src/backend/engine/__tests__/legacyBottleUntouched.test.ts',
    'src/backend/engine/__tests__/oracle/launchEngine.oracle.test.ts',
    // 87-56c: the rest of the engine directory, the services builder, the two test helpers and the intra-phase shim list.
    'src/backend/engine/__tests__/bottleLedger.test.ts',
    'src/backend/engine/__tests__/crossoverLocation.test.ts',
    'src/backend/engine/__tests__/defined.ts',
    'src/backend/engine/__tests__/demoStatus.test.ts',
    'src/backend/engine/__tests__/engineConfig.test.ts',
    'src/backend/engine/__tests__/engineDecision.test.ts',
    'src/backend/engine/__tests__/engineIds.test.ts',
    'src/backend/engine/__tests__/engineRegistry.test.ts',
    'src/backend/engine/__tests__/engineRuntime.test.ts',
    'src/backend/engine/__tests__/engineState.test.ts',
    'src/backend/engine/__tests__/fallbackEngine.test.ts',
    'src/backend/engine/__tests__/fixtures/stub-cxbottle.sh',
    'src/backend/engine/__tests__/fixtures/stub-wine.sh',
    'src/backend/engine/__tests__/gameEngineState.test.ts',
    'src/backend/engine/__tests__/gameKey.test.ts',
    'src/backend/engine/__tests__/gamePrefix.test.ts',
    'src/backend/engine/__tests__/launchSettings.test.ts',
    'src/backend/engine/__tests__/oracle/engineConfig.oracle.test.ts',
    'src/backend/engine/__tests__/oracle/engineDecision.oracle.test.ts',
    'src/backend/engine/__tests__/oracle/engineState.oracle.test.ts',
    'src/backend/engine/__tests__/oracle/fallbackEngine.oracle.test.ts',
    'src/backend/engine/__tests__/oracle/fixtureBottles.ts',
    'src/backend/engine/__tests__/perGameBottle.test.ts',
    'src/backend/engine/__tests__/pinnedEngineProgress.test.ts',
    'src/backend/engine/__tests__/testedCrossoverVersions.test.ts',
    'src/backend/engine/__tests__/toolSettings.test.ts',
    'src/backend/engine/bottleLedger.ts',
    'src/backend/engine/crossoverLocation.ts',
    'src/backend/engine/demoStatus.ts',
    'src/backend/engine/engineConfig.ts',
    'src/backend/engine/engineDecision.ts',
    'src/backend/engine/engineEligibility.ts',
    'src/backend/engine/engineIds.ts',
    'src/backend/engine/engineNoticeStore.ts',
    'src/backend/engine/enginePins.ts',
    'src/backend/engine/engineRegistry.ts',
    'src/backend/engine/engineRuntime.ts',
    'src/backend/engine/engineServices.ts',
    'src/backend/engine/engineState.ts',
    'src/backend/engine/engineTypes.ts',
    'src/backend/engine/fallbackEngine.ts',
    'src/backend/engine/gameEngineState.ts',
    'src/backend/engine/gameKey.ts',
    'src/backend/engine/gamePrefix.ts',
    'src/backend/engine/launchSettings.ts',
    'src/backend/engine/perGameBottle.ts',
    'src/backend/engine/pinnedEngineProgress.ts',
    'src/backend/engine/testedCrossoverVersions.ts',
    'src/backend/engine/toolSettings.ts',
    'src/backend/engine/wineManagerReleases.ts',
    'src/backend/testUtils/testEngineRuntime.ts',
    'src/backend/testUtils/testEngineState.ts',
    'src/backend/enginewine/intraPhase.ts',
    // 96.1-09 (OD-2): the cancellable fallback creation existed only for the TS bridge provision, which is Rust's now.
    'src/backend/storeManagers/steam/engine/fallbackBottleCall.ts',
    'src/backend/storeManagers/steam/__tests__/fallbackBottleCall.test.ts',
    // 96.2-20 (SC2): the TS bridge deadline. Rust's session owns the deadline and its effects (96.2-05); nothing in TS arms,
    // cancels, stores or receives one. The channels and the frame stay for 96.2-21.
    'src/backend/enginewine/deadline.ts',
    'src/backend/enginewine/__tests__/deadline.test.ts',
    'src/backend/storeManagers/steam/engine/bridgeDeadline.ts',
    'src/backend/storeManagers/steam/__tests__/bridgeDeadline.test.ts',
    // 98.3-13 (2026-12-21): the TS bridge install route is deleted; the bottle preparation is Rust's (`orchestrate`).
    'src/backend/storeManagers/steam/engine/prepareBottle.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/launch',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/config',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/decision',
    // 87-56c: the Rust replay's fixtures, which outlive the TS oracles that read some of them, and the two census tests
    // that guard live code and move out of the engine tree.
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/bottles',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/config',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/demo_status',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/fallback',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/state',
    'src-tauri/crates/gamelib-engine/tests/fixtures/golden/switch',
    'src-tauri/crates/gamelib-engine/tests/fixtures/vectors'
    // 98.3-13 (2026-12-21): `steam/engine/prepareBottle.ts` moved to the deleted list above.
    // 92.3-20: `launcherOverlayCensus.test.ts` left this list; it read only `launchAdapters.ts`, which is deleted.
    // 98.3-10: `managerOverlayCensus.test.ts` left it too; it read only the Epic router's stop(), which is deleted.
  ],
  forbiddenIdentifiers: [
    'createLaunchEngineState',
    'LaunchEngineState',
    'createLaunchDeadlines',
    'LaunchDeadlines',
    'watchForGameProcess',
    'deriveGameProcessPrefixes',
    'deriveGameProcessPrefix',
    'GameProcessWatchDeps',
    'showEngineNotice',
    'notifyEngineFallback',
    'ensurePinEngineFrom',
    'EnsurePinEngine',
    // 87-56c: the TS factories and builders that die with the directory.
    'createEngineRuntime',
    'createEngineState',
    'createFallbackEngine',
    'createLaunchSettingsRegistry',
    'createCrossoverLocator',
    'createEngineRegistry',
    'createBottleLedger',
    'createPerGameBottleFlights',
    'createEngineStores',
    'engineServicesFrom',
    'steamEngineServicesFrom',
    'requireEngineRuntime',
    'createTestEngineRuntime',
    'createTestEngineState',
    'EngineStateService',
    // 96.2-20 (SC2): the TS bridge deadline's shims, callback map, fired-frame listener and Steam arm. Word-bounded by the
    // slice's own scan; no surviving name contains any of them.
    'armBridgeDeadline',
    'cancelBridgeDeadline',
    'bridgeDeadlines',
    'registerEngineDeadlineFired',
    'BridgeDeadlineCancelReason',
    'armBridgeLaunchDeadline',
    'bindDeadlineToMonitor'
  ],
  // 87-56c: the Rust host still opens `steam_engine_notices`; only its TS registration goes.
  storeRowKeys: ['store_cache/steam_engine_notices'],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_ENGINE',
  manifestSlice: 'engine',
  channelsFloor: 3
}

describe('enginePortComplete', () => {
  runSlice(ENGINE)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'engineWinePortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'engineWinePortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'engineWinePortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'engineWinePortComplete flag walk files',
      flagWalk.count,
      SCANNED_FILES_FLOOR
    )
  })

  it.each(FORBIDDEN_FLAGS)(
    'no %s rollback flag text exists in src/ or src-tauri/src',
    (flag) => {
      expect(findRollbackFlag(flagWalk.files, flag)).toEqual([])
    }
  )

  describe('planted violations', () => {
    const planted = (path: string, raw: string) => ({
      path,
      raw,
      code: raw
    })

    it('self-test: a planted flag is caught in code, in a comment and as a longer name, a different flag is not', () => {
      const files = [
        planted('flag.ts', "const on = process.env['GAMELIB_ENGINE']"),
        planted('doc.rs', '// GAMELIB_WINE=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_ENGINE_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, 'GAMELIB_ENGINE')).toEqual([
        'flag.ts',
        'longer.ts'
      ])
      expect(findRollbackFlag(files, 'GAMELIB_WINE')).toEqual(['doc.rs'])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'engine-wine-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_ENGINE']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_WINE is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_ENGINE']\n"
        )
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(3)
        expect(findRollbackFlag(walk.files, 'GAMELIB_ENGINE')).toEqual([
          'src/backend/a.ts'
        ])
        expect(findRollbackFlag(walk.files, 'GAMELIB_WINE')).toEqual([
          'src-tauri/src/b.rs'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('self-test: an empty directory walks no files and fails the flag-walk floor', () => {
      const dir = mkdtempSync(join(tmpdir(), 'engine-wine-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, 'GAMELIB_ENGINE')).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'engineWinePortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/engineWinePortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
