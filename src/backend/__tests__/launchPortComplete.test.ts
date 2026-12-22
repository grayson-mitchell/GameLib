/**
 * Phase 88 per-sub-slice delete gate (88-02, D-18, D-25 and D-30). Launch moves into Rust across four
 * sub-phases (88, 88.1, 88.2, 88.3), and each sub-slice gets its own `describe('<name>PortComplete')`
 * built on `runSlice` from `backend/testUtils/portSliceGate`, runnable alone with
 * `-t '<name>PortComplete'`. The plan that deletes a slice adds its describe here RED first (the files
 * and identifiers still exist), then deletes the TS and watches it go green: sub-phase 88 adds
 * `knownFixPortComplete`, and 88.1, 88.2 and 88.3 add theirs. A `SliceSpec` with nothing deleted would
 * pass vacuously, so no describe exists for a slice before its plan. Never lower a floor or widen an
 * allow-list to turn a red run green.
 *
 * D-18 no rollback: neither `GAMELIB_LAUNCH` nor `GAMELIB_KNOWNFIX` may appear anywhere under src/,
 * src-tauri/src or src-tauri/crates, from the first commit. There is no flag, no dual path and no
 * sidecar fallback; the `noRollbackFlag` describe holds that for the whole phase, independent of any
 * sub-slice. The scan reads raw text, so a flag named in a comment is still caught. This file names the
 * two flags to forbid them and lives under `__tests__`, which the walks skip.
 *
 * Every walk has a floor on the files it read, and the self-tests at the bottom plant each flag and watch
 * the scan fail. The crate walk reads non-test `.rs` files under `src-tauri/crates` (a crate's own
 * `tests/` directory is read too, so a flag named in an integration test is caught): 410 files when
 * measured on 2026-11-25 (88-02). `CRATE_FILES_FLOOR` sits under that so later deletions cannot trip it;
 * never lower it.
 *
 * Modelled on `engineWinePortComplete` (87-03) and loggerPortComplete (82 D-05).
 *
 * 98.5-11 (2026-12-22): every TS shim, twin and glue module of the launch port is deleted, so the survivor censuses
 * (`knownFixSurvivors`, `commandRunnerSurvivors`, `launchSurvivors`), their glue tables and the shim schedule they read
 * went with their subject. The two paragraphs below are the history of their dates.
 *
 * 96-26 (2026-12-10): rows still scheduled for 96 moved to 96.4, the 96 family's final-deletion sub-phase
 * (D-05), as an upper bound; 96.1 to 96.3 pull a row forward when they delete it (the ROADMAP split rule).
 *
 * 96.4-04 (2026-12-12): the last 96.4 glue rows re-dated by last caller (D-964-01): `checkWineBeforeLaunch` 92 (the GOG
 * and Nile setups), `createRustWindowRaiser` 98 (96.4-03); both glue allow-lists dropped 96.4.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { findRollbackFlag, walkStripped } from 'backend/testUtils/infoPortGate'
import type { SliceSpec } from 'backend/testUtils/portSliceGate'
import {
  BACKEND_FILES_FLOOR,
  flagWalk,
  RUST_FILES_FLOOR,
  runSlice,
  rustWalk,
  SCANNED_FILES_FLOOR,
  storeTable,
  tsWalk
} from 'backend/testUtils/portSliceGate'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

/** The two rollback flags D-18 forbids; named here once so the scan and its self-tests agree. */
const FORBIDDEN_FLAGS = ['GAMELIB_LAUNCH', 'GAMELIB_KNOWNFIX'] as const

/** Floor for the crate walk: 410 non-test `.rs` files measured on 2026-11-25; the floor sits under that. */
const CRATE_FILES_FLOOR = 300

/** The crate walk the flag scan adds to `flagWalk` (src and src-tauri/src). */
const crateWalk = walkStripped(['src-tauri/crates'], { ext: /\.rs$/ })

/** Every file the flag scan reads: `flagWalk` plus the crates. */
const scanned = [...flagWalk.files, ...crateWalk.files]

/**
 * 88-16, D-18, D-25 and ROADMAP 88 SC4: the known-fix sub-slice is Rust's (88-08..88-11 ported it, 88-12..88-15
 * switched every caller onto a scheduled shim or twin). The eight TS modules, their eighteen unit tests and their five
 * oracle tests are deleted. The goldens and the recordings the oracles wrote stay, because the Rust replays
 * (`gamelib-knownfix/tests/golden_*.rs`) and the twins' vectors test read them. `src/common/knownFixReport.ts` (the
 * relay worker's shared schema) and `src/common/knownFixOverlayCatalogue.{ts,json}` are shared data, not runtime TS, and
 * `launchrust/knownFixTwins.ts` is the scheduled survivor (the last shim, and `launchrust/knownFixes.ts` with it, went with the
 * TS download queue in 93-21).
 *
 * Two files outside the plan's list of 31 go with them because their only subject is gone: the fetch oracle's cases
 * file (`oracle/knownFixFetch.cases.ts` imports the deleted fetcher's two base URLs and nothing else imports it).
 * `oracle/knownFixReader.cases.ts` and `oracle/knownFixOverlay.cases.ts` stay: the twins' vectors test imports them.
 *
 * `forbiddenIdentifiers` is every export of the deleted modules minus the names a shim or twin carries. Candidates
 * left out, each checked with `git grep -w` on 2026-11-25:
 *   - the shim and twin names themselves (readKnownFixes, readKnownFixProfile, readKnownFixLaunchOverrides,
 *     fetchRemoteKnownFixes, applyKnownFixProfileRegistry, knownFixProfileOverlayEnv, applyRegistryFixes,
 *     resolveKnownFixOverlayEnv, reportDetectedFix, DetectedFix, lastEnvOption, formatKnownFixEnvLine, logKnownFixEnv,
 *     withKnownFixEnv, buildOverlayTarGz, readOverlayTarGz, KnownFixPathsDeps, KnownFixLocalPathsDeps);
 *   - TIER1_KNOWN_FIX_KEYS, isValidExeOverrideShape, filterTier1KnownFixes and resolveKnownFixExeOverride, which the
 *     twins file carries as private helpers copied verbatim from the deleted modules;
 *   - validateOverlayEntries, which `src/common/knownFixOverlayCatalogue.ts` (kept shared data) defines for itself.
 */
const KNOWN_FIX: SliceSpec = {
  deleted: [
    'src/backend/knownFixes.ts',
    'src/backend/knownFixesRegistry.ts',
    'src/backend/knownFixesFetcher.ts',
    'src/backend/knownFixLaunch.ts',
    'src/backend/knownFixOverlays.ts',
    'src/backend/knownFixOverlayArchive.ts',
    'src/backend/knownFixOverlayInstall.ts',
    'src/backend/knownFixReport.ts',
    'src/backend/__tests__/knownFixLaunch.test.ts',
    'src/backend/__tests__/knownFixOverlayArchive.test.ts',
    'src/backend/__tests__/knownFixOverlayInstall.test.ts',
    'src/backend/__tests__/knownFixOverlays.test.ts',
    'src/backend/__tests__/knownFixReport.test.ts',
    'src/backend/__tests__/knownFixReportDrift.test.ts',
    'src/backend/__tests__/knownFixReportUrl.test.ts',
    'src/backend/__tests__/knownFixes.test.ts',
    'src/backend/__tests__/knownFixesCegSeeds.test.ts',
    'src/backend/__tests__/knownFixesDrm.test.ts',
    'src/backend/__tests__/knownFixesFetcher.test.ts',
    'src/backend/__tests__/knownFixesGamelibStatus.test.ts',
    'src/backend/__tests__/knownFixesLayered.test.ts',
    'src/backend/__tests__/knownFixesMacArch.test.ts',
    'src/backend/__tests__/knownFixesMacArchSeeds.test.ts',
    'src/backend/__tests__/knownFixesOverlay.test.ts',
    'src/backend/__tests__/knownFixesRegistry.test.ts',
    'src/backend/__tests__/knownFixesWithLayer.test.ts',
    'src/backend/__tests__/oracle/knownFixReader.oracle.test.ts',
    'src/backend/__tests__/oracle/knownFixLaunch.oracle.test.ts',
    'src/backend/__tests__/oracle/knownFixRegistry.oracle.test.ts',
    'src/backend/__tests__/oracle/knownFixOverlay.oracle.test.ts',
    'src/backend/__tests__/oracle/knownFixFetch.oracle.test.ts',
    'src/backend/__tests__/oracle/knownFixFetch.cases.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/reader',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/registry',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_archive',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_install',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/launch_overrides',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/report',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/recorded',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/recorded/fetcher',
    'src-tauri/crates/gamelib-knownfix/tests/fixtures/recorded/report',
    'src/common/knownFixReport.ts',
    'src/common/knownFixOverlayCatalogue.json',
    'src/common/knownFixOverlayCatalogue.ts'
  ],
  forbiddenIdentifiers: [
    'TIER1_ROUTING_KEYS',
    'isRoutingOnlyTier1Fix',
    'readKnownFixesWithLayer',
    'readGamelibFixStatus',
    'REGISTRY_FIX_TIMEOUT_MS',
    'ValidRegistryFix',
    'validateRegistryFixes',
    'dllOverridesToRegistryFixes',
    'knownFixProfileRegistryFixes',
    'buildRegistryFixCommandParts',
    'wineRegistryValueIsSet',
    'knownFixPrefixDir',
    'GAMELIB_KNOWN_FIXES_BASE',
    'HEROIC_KNOWN_FIXES_BASE',
    'KnownFixesGet',
    'KnownFixesFetchDeps',
    'OverlayEnvDeps',
    'MAX_OVERLAY_ENTRIES',
    'appendPathList',
    'OverlayArchiveFetch',
    'OverlayInstallDeps',
    'verifyInstalledOverlay',
    'KnownFixOverlayInstalls',
    'createKnownFixOverlayInstalls',
    'RELAY_URL_PENDING_SENTINEL',
    'GAMELIB_FIX_RELAY_URL',
    'relayUrl',
    'ReportDeps',
    'knownFixReportDeps',
    'runKnownFixReport'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_KNOWNFIX',
  manifestSlice: 'knownfix',
  channelsFloor: 2
}

describe('knownFixPortComplete', () => {
  runSlice(KNOWN_FIX)
})

/**
 * 88.1-17, D-18, D-25 and ROADMAP 88.1 SC3 (builder half): the launch builders are Rust's (88.1-03..88.1-10 ported
 * them, 88.1-07/08 pointed the managers at the shims, 88.1-15/16 retired the prepare steps, the wine self-heal and the
 * Epic status). The builder TS in `launcher.ts`, `gamescopeCommand.ts` and the replaced `utils.ts` rows (with
 * `utils/epicServiceStatus.ts`) are deleted, and so are the oracle tests that drove them. Every golden and recording
 * those oracles wrote stays, because the Rust replays (`gamelib-launch/tests/golden_*.rs`) read them.
 *
 * `launchPrepare.oracle.test.ts` and `launchPrepareWine.oracle.test.ts` went with the prepare adapters in 88.1-15, so
 * they are named here only to hold them deleted.
 *
 * `forbiddenIdentifiers` is every export of the deleted TS minus the names something else carries. Candidates left out,
 * each checked with `git grep -w` on 2026-11-26:
 *   - installFixes, which `launchrust/knownFixTwins.ts` and `steam/bridgeKnownFixes.ts` define for themselves;
 *   - setupEnvVars, setupWrapperEnvVars, setupWineEnvVars, setupWrappers, verifyWinePrefix, getKnownFixesEnvVariables,
 *     prepareLaunch, prepareWineLaunch, isEpicServiceOffline and checkWineBeforeLaunch, which live on as shim, adapter
 *     or Launcher member names; the two `defines no` tests below hold those instead.
 */
const BUILDERS: SliceSpec = {
  deleted: [
    'src/backend/gamescopeCommand.ts',
    'src/backend/__tests__/gamescopeCommand.test.ts',
    'src/backend/__tests__/launcher_wineLibFolders.test.ts',
    'src/backend/utils/epicServiceStatus.ts',
    'src/backend/utils/__tests__/epicServiceStatus.test.ts',
    'src/backend/__tests__/oracle/launchBuilders.oracle.test.ts',
    'src/backend/__tests__/oracle/launchGamescope.oracle.test.ts',
    'src/backend/__tests__/oracle/launchPrepare.oracle.test.ts',
    'src/backend/__tests__/oracle/epicStatus.oracle.test.ts',
    'src/backend/__tests__/oracle/launchPrepareWine.oracle.test.ts',
    'src/backend/__tests__/oracle/checkWine.oracle.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/classes.json',
    'src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status'
  ],
  forbiddenIdentifiers: [
    'wrapperStoreEnv',
    'filterGameSettingsForLog',
    'getCrossoverBottleFolder',
    'buildGameScopeCommand',
    'probeGamescopeHelp',
    'removeQuoteIfNecessary',
    'isMacSonomaOrHigher',
    'constructAndUpdateRPC',
    'ContinueWithFoundWine',
    'downloadDefaultWine',
    'checkEpicServiceOffline',
    'isNetworkLevelFailure',
    'getFormattedOsName'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('buildersPortComplete', () => {
  runSlice(BUILDERS)
})

/**
 * 92.3 WR-11 and WR-12: the tombstone of the launch and store TS 92.3-20 deleted. The interim glue 88.1 left (`launchAdapters.ts`,
 * `knownFixLaunchReply.ts`) and the last builder and prepare shims (`launchrust/builders.ts`, `launchrust/prepare.ts`) went with their last
 * callers (the TS Amazon, sideload and common store managers, 92.3-16 and 92.3-18); the GOG, Humble and Epic account config stores
 * went with their last reader, the TS sign-in probe pass (92.3-19), and Rust is their one writer now. The empty interim glue table that
 * used to stand here checked nothing (a resurrected file was in no list), so this slice holds the files deleted instead: a merge or a
 * cherry-pick that brings one back fails here, where the backend file floors (which only fall) would not see it.
 * (`info/recentGames.ts` is held by `infoPortComplete`.)
 *
 * `forbiddenIdentifiers` is every export of those files that nothing in non-test `src/backend` names, each checked with `git grep -w`
 * on 2026-12-17. Left out because a live name carries them: `prepareLaunch` and `prepareWineLaunch` (Launcher members),
 * `checkWineBeforeLaunch`, `setupEnvVars`, `setupWrapperEnvVars`, `setupWrappers`, `verifyWinePrefix` and `getKnownFixesEnvVariables`
 * (the `buildersPortComplete` `defines no` tests hold those).
 */
const LAUNCH_CLEANUP: SliceSpec = {
  deleted: [
    'src/backend/launchAdapters.ts',
    'src/backend/knownFixLaunchReply.ts',
    'src/backend/stores/gogConfigStore.ts',
    'src/backend/stores/humbleConfigStore.ts',
    'src/backend/storeManagers/legendary/stores.ts'
    // 98.2-13: the last shim file 88.1 left, `isEpicServiceOffline`'s, went with its last caller, the TS import.
  ],
  forbiddenIdentifiers: [
    'writeLaunchLog',
    'PrepareWineLaunchResult',
    'CheckWineBeforeLaunchDeps',
    'KnownFixLaunchOverrides',
    'settleKnownFixLaunchOverrides',
    'PrepareLaunchArgs',
    'PrepareWineBeginArgs',
    'PrepareWineFinishArgs',
    'prepareWineLaunchBegin',
    'prepareWineLaunchFinish',
    'createGogConfigStores',
    'createHumbleStores',
    'createLegendaryStores'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('launchCleanupPortComplete', () => {
  runSlice(LAUNCH_CLEANUP)
})

/**
 * 88.1-18, D-18, D-24, D-25 and ROADMAP 88.1 SC3 (system-information half): system information is Rust's
 * (88.1-05 ported the probes and the formatter into `gamelib-info`, 88.1-10 made `getSystemInfo` and
 * `copySystemInfoToClipboard` native, 88.1-15 moved the launch log's system-information line). The whole
 * `utils/systeminfo` tree is deleted, its oracle with it, and so are the TS mirrors of the two pci.ids caches
 * (`createPciIdCaches`, store mirror deletion cell 88). Their `storeTable.json` rows move to `meta/genStoreTable.ts`
 * `EXTRA_ROWS`, so the Rust host keeps owning `store_cache/pci_ids_device` and `store_cache/pci_ids_vendor`
 * (`storeRowKeys`). The goldens the oracle wrote stay: `gamelib-info`'s `golden_sysinfo.rs` replays them.
 *
 * `forbiddenIdentifiers` is every export of the deleted tree that nothing else names, each checked with
 * `git grep -w` on 2026-11-26. `getHeroicVersion` is still a renderer-facing channel name, but it has no TS handle
 * under `src/backend` (the Rust `app` slice serves it), so no non-test backend code names it either.
 * `channelsFloor` is the measured count of the `info` slice in `nativeChannels.json` (17 on 2026-11-26).
 */
const SYSTEM_INFO: SliceSpec = {
  deleted: [
    'src/backend/utils/systeminfo/__tests__/gpuLinux.test.ts',
    'src/backend/utils/systeminfo/__tests__/index.test.ts',
    'src/backend/utils/systeminfo/__tests__/probes.test.ts',
    'src/backend/utils/systeminfo/gpu/index.ts',
    'src/backend/utils/systeminfo/gpu/linux.ts',
    'src/backend/utils/systeminfo/gpu/pci_ids.ts',
    'src/backend/utils/systeminfo/gpu/windows.ts',
    'src/backend/utils/systeminfo/heroicVersion.ts',
    'src/backend/utils/systeminfo/index.ts',
    'src/backend/utils/systeminfo/memory/index.ts',
    'src/backend/utils/systeminfo/memory/linux.ts',
    'src/backend/utils/systeminfo/memory/macos.ts',
    'src/backend/utils/systeminfo/memory/windows.ts',
    'src/backend/utils/systeminfo/osInfo/index.ts',
    'src/backend/utils/systeminfo/osInfo/linux.ts',
    'src/backend/utils/systeminfo/osInfo/windows.ts',
    'src/backend/utils/systeminfo/steamDeck.ts',
    'src/backend/__tests__/oracle/systemInfo.oracle.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo',
    'src/common/types/systemInfo.ts'
  ],
  forbiddenIdentifiers: [
    'createSystemInfoCache',
    'formatSystemInfo',
    'createPciIdCaches',
    'populateDeviceAndVendorName',
    'parseLspciGpus',
    'getGpuInfo',
    'getMemoryInfo',
    'getOsInfo',
    'getSteamDeckInfo',
    'getHeroicVersion'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH',
  manifestSlice: 'info',
  channelsFloor: 17,
  storeRowKeys: ['store_cache/pci_ids_device', 'store_cache/pci_ids_vendor']
}

describe('systemInfoPortComplete', () => {
  runSlice(SYSTEM_INFO)

  it('no file is left under src/backend/utils/systeminfo', () => {
    expect(
      tsWalk.files
        .filter((f) => f.path.startsWith('src/backend/utils/systeminfo/'))
        .map((f) => f.path)
    ).toEqual([])
  })

  it('the two pci cache rows keep their cache kind and renderer names after the TS stores went (EXTRA_ROWS)', () => {
    for (const name of ['pci_ids_device', 'pci_ids_vendor']) {
      const row = storeTable.rows.find((r) => r.key === `store_cache/${name}`)
      expect(row).toMatchObject({ kind: 'cache', tsNames: [name] })
    }
    const generator = tsWalk.files.find(
      (f) => f.path === 'meta/genStoreTable.ts'
    )
    expect(generator?.code).toContain('pci_ids_device')
    expect(generator?.code).toContain('pci_ids_vendor')
  })
})

/**
 * 88.2-23, D-11, D-18 and D-25 (runner half): the TS drivers that recorded 88.2's runner goldens are deleted now that
 * every golden has its Rust replay (`gamelib-launch/tests/golden_*.rs`, `gamelib-wine`'s `golden_wine_core`): the runner
 * oracle (slices `runner` and `redaction`), the wine-command oracle (`wine_launch`, `wine_path`, `script`), the error
 * handler oracle and `runnerTrace.ts`, the trace harness all three drive, with its self-test.
 * `spawnAsync.oracle.test.ts` went with the spawnAsync adapter in 88.2-21 (`git rm`); it is named here to hold it deleted.
 * Every golden slice those drivers recorded stays, because the Rust replays read them.
 *
 * `launcher.crossoverEnv.test.ts` is deleted in the same plan, after its RF1 invariants ported to
 * `gamelib-wine/tests/crossover_env.rs` (D-15, task 2). `commandRunner.ts`, its test, the twin's vectors test and
 * `envBuildersFixture.ts` stay for 88.2-24, whose own gate deletes them.
 *
 * `forbiddenIdentifiers` is `createRunnerTrace` and `recordStream`, the only exports of `runnerTrace.ts` that something
 * else could name; each was checked with `git grep -w` on 2026-11-27: only the three drivers and the trace's own
 * self-test named them, all deleted here.
 */
const RUNNER_ORACLE: SliceSpec = {
  deleted: [
    'src/backend/__tests__/oracle/runner.oracle.test.ts',
    'src/backend/__tests__/oracle/runnerWine.oracle.test.ts',
    'src/backend/__tests__/oracle/errorHandler.oracle.test.ts',
    'src/backend/__tests__/oracle/spawnAsync.oracle.test.ts',
    'src/backend/testUtils/launchOracle/runnerTrace.ts',
    'src/backend/testUtils/launchOracle/__tests__/runnerTrace.test.ts',
    'src/backend/__tests__/launcher.crossoverEnv.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_path',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/script',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/error_handler',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/classes.json'
  ],
  forbiddenIdentifiers: ['createRunnerTrace', 'recordStream'],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('runnerOraclePortComplete', () => {
  runSlice(RUNNER_ORACLE)
})

/**
 * 88.2-24, D-02, D-18, D-25 and ROADMAP 88.2 SC4: the TypeScript command runner is deleted. `commandRunner.ts` (the
 * `createCommandRunner` twin), its test, the twin's vectors test (`wine/__tests__/oracle/wineCore.oracle.test.ts`) and
 * the test-only env copy only that vectors test used (`wine/__tests__/oracle/envBuildersFixture.ts`) are gone. The runner's
 * behaviour lives in Rust (`gamelib-launch`, `gamelib-wine`), and every golden slice stays: the Rust replays read them.
 * The 82 amendment closes here too: `utils.ts` no longer defines `errorHandler` or `askForceUninstall` (the names live on
 * as Rust ops and a shim), and gog's and nile's `authLogSanitizer` are gone (Rust's `LogSanitizer` replaced them).
 *
 * `forbiddenIdentifiers` is the runner-internal names with no surviving use, each checked with `git grep -w` on
 * 2026-11-27 after the deletion: `RunnerProps` and `WineCommandResult` moved to `runnerAdapter.ts` and `CommandRunner` is
 * `services/types.ts`'s, so none of the three is listed (`RunnerProps` has since gone with `callRunner`, 98.2-02). The two `defines no` tests hold the utils names, which live on
 * as op and shim names elsewhere.
 */
const COMMAND_RUNNER: SliceSpec = {
  deleted: [
    'src/backend/commandRunner.ts',
    'src/backend/__tests__/commandRunner.test.ts',
    'src/backend/wine/__tests__/oracle/wineCore.oracle.test.ts',
    'src/backend/wine/__tests__/oracle/envBuildersFixture.ts'
  ],
  kept: RUNNER_ORACLE.kept,
  forbiddenIdentifiers: [
    'createCommandRunner',
    'CommandRunnerDeps',
    'getRunnerCallWithoutCredentials',
    'appNameFromCommandParts',
    'appNameIndexFinders',
    'WINESERVER_WAIT_TIMEOUT_MS',
    'ErrorHandlerDeps',
    'authLogSanitizer'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('commandRunnerPortComplete', () => {
  runSlice(COMMAND_RUNNER)
})

/**
 * 88.3-14, D-18 and D-25 (funnel half): the TS drivers that recorded `golden/funnel` and `golden/single_flight` are
 * deleted now that Rust replays every case they recorded (`gamelib-launch/tests/funnel.rs` prints `golden funnel: compared
 * 59 floor 59`, `tests/single_flight.rs` prints `golden single_flight: compared 24 floor 24`). The two drivers, `funnelTrace.ts`
 * (the transcript harness both drive) and its self-test go, and so do the two harness files only the drivers used:
 * `fakeLauncherDeps.ts` (imported by the single-flight driver, `funnelTrace.ts` and its own test) and `spawnClass.ts` (no
 * importer outside its own test), each with its test. Every golden stays, because the Rust replays read them.
 *
 * Kept on purpose until 98.1-10: `runsForMe.vectors.test.ts` (not a driver; it pinned the surviving TS runs-for-me to the
 * vectors Rust reads). 98.1-10 (2026-12-19) deleted that TypeScript with its test, so it is listed as deleted now and only
 * the Rust replay reads `golden/runs_for_me`. Also kept: the four harness files a surviving test still imports: `baseEnv.ts` and `probes.ts`
 * (`launchrust/__tests__/knownFixTwins.vectors.test.ts`), `pairwise.ts` and `census.ts` (the `oracle/knownFix*.cases.ts`
 * files, whose twins 97 deletes; `census.ts` and `probes.ts` also serve the window-raise driver, which 88.3-20 retires
 * with the TS raiser). `golden/window_raise` stays kept by the same rule.
 *
 * `forbiddenIdentifiers` is the exports of the deleted files that something else could still name, each checked with
 * `git grep -w` on 2026-11-28: only the deleted files named them (`probes.ts` mentions `createFakeLauncherDeps` in a
 * comment, which this walk strips). The scenario and transcript types are not listed: they are unnamed anywhere else too,
 * but they are exports of one file this slice already holds deleted.
 */
const FUNNEL_ORACLE: SliceSpec = {
  deleted: [
    'src/backend/__tests__/oracle/funnel.oracle.test.ts',
    'src/backend/__tests__/oracle/singleFlight.oracle.test.ts',
    'src/backend/testUtils/launchOracle/funnelTrace.ts',
    'src/backend/testUtils/launchOracle/__tests__/funnelTrace.test.ts',
    'src/backend/testUtils/launchOracle/fakeLauncherDeps.ts',
    'src/backend/testUtils/launchOracle/__tests__/fakeLauncherDeps.test.ts',
    'src/backend/testUtils/launchOracle/spawnClass.ts',
    'src/backend/testUtils/launchOracle/__tests__/spawnClass.test.ts',
    'src/backend/runsForMe/__tests__/runsForMe.vectors.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/runs_for_me',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/window_raise'
  ],
  forbiddenIdentifiers: [
    'recordFunnel',
    'createFakeLauncherDeps',
    'recordingLogWriter',
    'attachSpawnClass',
    'loadClasses'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('funnelOraclePortComplete', () => {
  runSlice(FUNNEL_ORACLE)
})

/**
 * 88.3-17, D-18, D-25 and ROADMAP 88.3 SC4: the TypeScript launch funnel is deleted. `launcher.ts` held only the funnel
 * body and `createTsLaunchFunnel` after 88.3-16 moved the boot's launcher into `launchrust/launcher.ts`; its two test
 * files, `launcher.engineStep.test.ts` and `launcher_launchSingleFlight.test.ts`, drove it. Their titles live on as
 * `golden/funnel` (`launcher.engineStep--*`) and `golden/single_flight` (`launcher_launchSingleFlight--*`) cases that
 * `gamelib-launch/tests/funnel.rs` and `single_flight.rs` replay in Rust, so the goldens and both replays are kept on
 * purpose.
 *
 * `forbiddenIdentifiers` is the funnel body's names that something else could still name, each checked with `git grep -w`
 * on 2026-11-28: only `launcher.ts` and tests named them (`launchrust/funnelHooks.ts` mentions `runLaunchEventCallback`
 * in a comment, which this walk strips; `engineWineShimSchedule.test.ts` is a test (`launcherOverlayCensus.test.ts` went with `launchAdapters.ts` in 92.3-20)).
 */
const FUNNEL: SliceSpec = {
  deleted: [
    'src/backend/launcher.ts',
    // 98.4-08 (2026-12-21): the Launcher (`createLauncher`) and `settleLaunchStatus` are deleted; `launchRun` went with them.
    'src/backend/launchBuilderReply.ts',
    'src/backend/__tests__/launcher.engineStep.test.ts',
    'src/backend/__tests__/launcher_launchSingleFlight.test.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel',
    'src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight',
    'src-tauri/crates/gamelib-launch/tests/funnel.rs',
    'src-tauri/crates/gamelib-launch/tests/single_flight.rs'
  ],
  forbiddenIdentifiers: [
    'runLaunchEventCallback',
    'createTsLaunchFunnel',
    'TsLaunchFunnelDeps',
    'releaseDisplaySleepBlock',
    'runBeforeLaunchScript',
    'runAfterLaunchScript'
  ],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('funnelPortComplete', () => {
  runSlice(FUNNEL)
})

/**
 * 88.3-18, D-04, D-18 and ROADMAP 88.3 SC4: the TypeScript launch single-flight table is deleted. `launchSingleFlight.ts` held
 * `createLaunchFlights` and the `LaunchFlights` interface; the table now has one owner, Rust's (88.3-11), and the boot's
 * `appRuntime.launchFlights` is `createRustLaunchFlights` over the three flight shims in `launchrust/flights.ts`, which keeps the
 * interface. The golden `single_flight` cases and their Rust replay stay on purpose: they are what the Rust table is held to.
 *
 * `forbiddenIdentifiers` is `createLaunchFlights`, checked with `git grep -w` on 2026-11-28: only the deleted file, its test and
 * the three importers this plan moved (`appRuntime.ts`, `adoptionStatus.test.ts`, a comment) named it. `LaunchFlights` is not listed:
 * the glue's interface in `launchrust/flights.ts` kept the name. 90.2-25 deleted that glue and `appRuntime.launchFlights` with the
 * Steam dispatch's last flight callers; `launchrust/flights.ts` keeps only the `end` shim.
 */
const SINGLE_FLIGHT: SliceSpec = {
  deleted: [
    'src/backend/launchSingleFlight.ts',
    'src/backend/__tests__/launchSingleFlight.test.ts'
  ],
  kept: ['src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight'],
  forbiddenIdentifiers: ['createLaunchFlights'],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('singleFlightPortComplete', () => {
  runSlice(SINGLE_FLIGHT)
})

/**
 * 88.3-20, D-18, D-25 and ROADMAP 88.3 SC4: the TypeScript Wine window raiser is deleted. `utils/wineWindowRaise.ts` held
 * `createWineWindowRaiser` (the `osascript` loop with its cancel flag and live timers), the exe-name helper and the
 * `WineWindowRaiser` type; the raise itself is Rust's (88.3-13, `gamelib-launch`'s `raise_wine_window`) and the boot builds
 * `createRustWindowRaiser` over it. The unit test and the golden driver that recorded `golden/window_raise` (88.3-02) go with
 * it, and the golden and its Rust replay (`gamelib-launch/tests/golden_window_raise.rs`) stay on purpose: they are what the
 * Rust raise is held to.
 *
 * `windowsExeNameFromCommand`, which the Steam bottle monitor called, moved to `launchrust/raise.ts` as a scheduled twin; it had no
 * caller left once the monitor was deleted (96.3-16) and 96.4-03 deleted it (the Rust `windows_exe_name_from_command` and the
 * golden's name vectors are the contract). The `WineWindowRaiser` type comes from `raise.ts` everywhere.
 *
 * `forbiddenIdentifiers` is `createWineWindowRaiser`, checked with `git grep -w` on 2026-11-28: only the deleted files and
 * `testAbortRegistry.ts` (rewritten here as a recording fake) named it. `WindowRaiseDeps` is not listed: `launchrust/raise.ts`
 * keeps a private interface of that name.
 */
const WINDOW_RAISER: SliceSpec = {
  deleted: [
    'src/backend/utils/wineWindowRaise.ts',
    'src/backend/utils/__tests__/wineWindowRaise.test.ts',
    'src/backend/__tests__/oracle/windowRaise.oracle.test.ts'
  ],
  kept: ['src-tauri/crates/gamelib-launch/tests/fixtures/golden/window_raise'],
  forbiddenIdentifiers: ['createWineWindowRaiser'],
  identifierRoot: 'src/backend',
  flag: 'GAMELIB_LAUNCH'
}

describe('windowRaiserPortComplete', () => {
  runSlice(WINDOW_RAISER)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'launchPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'launchPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'launchPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'launchPortComplete flag walk files',
      flagWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'launchPortComplete src-tauri/crates files',
      crateWalk.count,
      CRATE_FILES_FLOOR
    )
  })

  it.each(FORBIDDEN_FLAGS)(
    'no %s rollback flag text exists in src/, src-tauri/src or src-tauri/crates',
    (flag) => {
      expect(findRollbackFlag(flagWalk.files, flag)).toEqual([])
      expect(findRollbackFlag(crateWalk.files, flag)).toEqual([])
      expect(findRollbackFlag(scanned, flag)).toEqual([])
    }
  )

  describe('planted violations', () => {
    const planted = (path: string, raw: string) => ({
      path,
      raw,
      code: raw
    })

    it('self-test: each planted flag is caught in code, in a comment and as a longer name, a different flag is not', () => {
      const [launch, knownfix] = FORBIDDEN_FLAGS
      const files = [
        planted('flag.ts', `const on = process.env['${launch}']`),
        planted('doc.rs', `// ${knownfix}=0 falls back`),
        planted('longer.ts', `process.env['${launch}_SWITCH']`),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, launch)).toEqual(['flag.ts', 'longer.ts'])
      expect(findRollbackFlag(files, knownfix)).toEqual(['doc.rs'])
    })

    it('self-test: a planted tree holding each flag is walked, crates included, and the scan returns it', () => {
      const [launch, knownfix] = FORBIDDEN_FLAGS
      const dir = mkdtempSync(join(tmpdir(), 'launch-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'crates', 'gamelib-x', 'src'), {
          recursive: true
        })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          `export const a = process.env['${launch}']\n`
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          `// ${knownfix} is the old switch\nfn b() {}\n`
        )
        writeFileSync(
          join(dir, 'src-tauri', 'crates', 'gamelib-x', 'src', 'c.rs'),
          `fn c() { let _ = std::env::var("${launch}"); }\n`
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          `process.env['${launch}']\n`
        )
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        const crates = walkStripped(['src-tauri/crates'], {
          ext: /\.rs$/,
          base: dir
        })
        expect(walk.count).toBe(3)
        expect(crates.count).toBe(1)
        expect(findRollbackFlag(walk.files, launch)).toEqual([
          'src/backend/a.ts'
        ])
        expect(findRollbackFlag(walk.files, knownfix)).toEqual([
          'src-tauri/src/b.rs'
        ])
        expect(findRollbackFlag(crates.files, launch)).toEqual([
          'src-tauri/crates/gamelib-x/src/c.rs'
        ])
        expect(
          findRollbackFlag([...walk.files, ...crates.files], launch)
        ).toEqual(['src/backend/a.ts', 'src-tauri/crates/gamelib-x/src/c.rs'])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('self-test: an empty directory walks no files and fails the flag-walk and crate-walk floors', () => {
      const dir = mkdtempSync(join(tmpdir(), 'launch-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        const crates = walkStripped(['src-tauri/crates'], {
          ext: /\.rs$/,
          base: dir
        })
        expect(walk.count).toBe(0)
        expect(crates.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAGS[0])).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'launchPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/launchPortComplete flag walk files/)
        expect(() =>
          assertAtOrAboveFloor(
            'launchPortComplete src-tauri/crates files',
            crates.count,
            CRATE_FILES_FLOOR
          )
        ).toThrow(/launchPortComplete src-tauri\/crates files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
