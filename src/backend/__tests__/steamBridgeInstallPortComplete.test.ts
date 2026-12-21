/**
 * Phase 95 deletion gate (SC4, D-05): the Steam bridge install, update, verify and uninstall live only in Rust
 * (`crates/gamelib-steambridge`, driven through the `steambridge_*` rustInvoke channels). Fails if a TS file 95 or its
 * sub-phases (95.1 shared-redist runner, 95.2 install op, 95.3 update, verify and uninstall) deleted comes back, if a
 * deleted module is imported again or a forbidden symbol reappears in non-test source (comments stripped), or if a kept
 * path (the two crate manifests, the two session shim files) goes missing.
 *
 * The shape is `steamInstallPortComplete.test.ts`'s (Phase 90.1): DELETED, FORBIDDEN, KEPT, SELF, a scan floor and a
 * planted empty walk that fails (82 D-05). The deleted-module imports are found by resolving each import, require,
 * dynamic import and mock specifier against the importing file (relative, or the `src/` baseUrl), so a specifier
 * spelled any way that reaches a deleted file convicts, and a same-named module elsewhere does not.
 *
 * The scaffold is 95-04's. `DELETED_MODULES` and `FORBIDDEN` started empty by design: 95-13, 95-14 and 95-15 fill them as
 * each file goes, so the gate never names a file before the plan that deletes it. 95-13 filled the TS shim placement
 * and launch-exe resolver; 95-14 the shim coverage tables and the exports the walk, originals and import-scan files
 * shed; 95-15 the import-parse, interface-version and managed-import modules; the scan floor, the planted empty walk,
 * KEPT and the crate source rules were live from the start. Phase 95's lists were complete with 95-15; 95.1 and 95.2
 * extended this same gate as each deleted its own files, and 95.2's lists are complete with 95.2-16 (the lease-held
 * install body, the redist wrapper, the install toast and the TS library flip, and the single-logon crate rule).
 * 95.3 deleted the update, verify and uninstall TypeScript and retired their six channels (95.3-15 to 95.3-20); the
 * 95-family DELETED and FORBIDDEN lists are final with 95.3-20. The 96 family (96 to 96.4) then deleted the helper, bottle
 * lifecycle, launch session and bottled-Steam TypeScript, retired its channels (96.4-06, eleven) and the four RETIRED
 * oracle shells (96.4-07); the DELETED and FORBIDDEN lists are final with 96.4-07. What remains is the 97 launch head and
 * the 98 router layer, each export a schedule row dated 97 or 98 by its last caller (D-964-01/02), not listed here. No
 * sidecar registration was deletable beyond 96.3-09's five and the retired channels (RESEARCH section E).
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, join, relative, resolve } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'
const CRATE = 'src-tauri/crates/gamelib-steambridge'
const CLI_CRATE = 'src-tauri/crates/gamelib-steambridge-cli'
// The crate's golden families exist on disk only once a plan records them, and a KEPT row for a manifest that is not
// there would fail. The plan that records a family adds its MANIFEST.json to KEPT (95-05: walk, originals, coverage; 95-06: place, verdict, launch_exe).
const GOLDEN = `${CRATE}/tests/fixtures/golden`

/** Directories 95 deletes whole: anything under them is deleted too. Empty until 95-13 to 95-15 fill it. */
const DELETED_DIRS: readonly string[] = []

/** Every production module 95 deletes by name: 95-13 the placement pair, 95-14 the coverage tables, 95-15 the import-parse, interface-version and managed-import modules. 95.1 to 95.3 add theirs. */
const DELETED_MODULES: readonly string[] = [
  // 95-13: placement is Rust's `place` op (`steambridge_place_shim`); the TS orchestrator and its placement body are gone.
  `${STEAM}/bridge/shimGenerate.ts`,
  `${STEAM}/bridge/shimPlacement.ts`,
  // 95-14 (G7): the shim coverage tables exist once, in Rust (`gamelib-steambridge` `coverage.rs` over the generated
  // `shim_tables.rs`); `gen_vtables.ts` no longer writes a TS export file.
  `${STEAM}/bridge/shimCoverage.ts`,
  `${STEAM}/bridge/shimExports.generated.ts`,
  // 95-15 (SC4): the import-table text parser, the interface-version resolution and the managed (CLI assembly) reader
  // are Rust's (`gamelib-scan` readers, `gamelib-steambridge` coverage and originals).
  `${STEAM}/bridge/importParse.ts`,
  `${STEAM}/bridge/interfaceVersions.ts`,
  `${STEAM}/bridge/managedImports.ts`,
  // 95.1-18 (SC4): the shared-redist runner is Rust's `steambridge_redist_install` op; every caller reaches it through the
  // `installBridgeSharedRedists` adapter (95.1-17), and the TS runner and its session shim are gone.
  `${STEAM}/bridge/sharedRedistInstall.ts`,
  // 95.1-19 (SC4): the pure helpers the runner left behind and the TS FIFO lock; the Rust `redist` module owns the helpers and
  // `gamelib-steaminstall::redist_locks` the lock. `bridge/__tests__/fixtures/sharedRedists/` stays (the oracle reads it).
  `${STEAM}/bridge/sharedRedists.ts`,
  `${STEAM}/bridge/sharedRedistLocks.ts`,
  // 95.2-14 (SC3): gameInstallBridge.ts was renamed to bridgeInstallDriver.ts (scheduled for 96, behaviour unchanged); a
  // re-created old file or an import of it fails here.
  `${STEAM}/gameInstallBridge.ts`,
  // 95.3-15 (SC1, SC3): the bridge uninstall is Rust's `steambridge_uninstall` (the removal and the owner's observation);
  // `driveBridgeUninstall` in bridgeMaintenanceDriver.ts is the TS driver over it. A re-created file or an import fails here.
  `${STEAM}/uninstallBridge.ts`,
  // 95.3-16 (SC1, SC3): the bridge verify is Rust's `steambridge_verify`; `driveBridgeVerify` in bridgeMaintenanceDriver.ts
  // is the TS driver over it. A re-created file or an import fails here.
  `${STEAM}/verifyBridge.ts`,
  // 95.3-17 (SC1, SC3): the bridge update is Rust's `steambridge_update`; `driveBridgeUpdate` in bridgeMaintenanceDriver.ts
  // is the TS driver over it, and its route (the router answer's three runs) went into the driver. A re-created file or an
  // import fails here.
  `${STEAM}/updateBridge.ts`,
  `${STEAM}/bridge/bridgeUpdateRoute.ts`,
  // 95.3-19 (SC3): the update and verify follow-ups are Rust's (the shim place, the DRM detect and mode write, the redist
  // pass, the one redist logon grant in `install/flow.rs`); the TS module held the last `allowLogon: true`. A re-created file
  // or an import fails here.
  `${STEAM}/bridge/bridgeUpdateFollowUps.ts`,
  // 96.2-19 (SC1, SC3): the bridged bottle's dead-wineserver watch is Rust's (the session monitor, 96.2-04); the TS watch and
  // its factory had one caller, the launch body 96.2-16 removed. A re-created file or an import fails here.
  `${STEAM}/bridgeServerWatch.ts`,
  // 96.2-20 (SC2): the TS arm of a bridge launch deadline and its handle. Rust's session owns the deadline and its effects
  // (96.2-05), so nothing in TS arms, cancels or stores one. A re-created file or an import fails here.
  `${STEAM}/engine/bridgeDeadline.ts`,
  // 97.3-14: the TS originals guard and restore (the shim-bytes marker check and the original backup probe) went with the TS DRM
  // mode that was their last caller; Rust's `gamelib-steambridge` owns both.
  `${STEAM}/bridge/shimOriginals.ts`,
  `${STEAM}/bridge/originalRestore.ts`
]

/** The unit tests that went with a deleted module: its behaviour lives in the goldens Rust replays. */
const DELETED_TESTS: readonly string[] = [
  `${STEAM}/bridge/__tests__/shimGenerate.test.ts`,
  `${STEAM}/bridge/__tests__/shimCoverage.test.ts`,
  `${STEAM}/bridge/__tests__/shimTablesRustParity.test.ts`,
  // 95-15: the tests of the three modules above, and the objdump text fixture only they and the parser cases used.
  `${STEAM}/bridge/__tests__/interfaceVersions.test.ts`,
  `${STEAM}/bridge/__tests__/managedImports.test.ts`,
  `${STEAM}/bridge/__tests__/fixtures/objdumpImports.ts`,
  // 95.1-18: the runner's unit test; its cases live in the `redist_run` goldens Rust replays.
  `${STEAM}/bridge/__tests__/sharedRedistInstall.test.ts`,
  // 95.1-19: the pure helpers' unit test; its vectors live in the `redist_pure` goldens Rust replays.
  `${STEAM}/bridge/__tests__/sharedRedists.test.ts`,
  // 95.3-16: the verify module's unit test; its cases live in the `verify_flow` goldens Rust replays.
  `${STEAM}/__tests__/verifyBridge.test.ts`,
  // 95.3-17: the update module's unit test; its cases live in the `update_flow` goldens Rust replays.
  `${STEAM}/__tests__/updateBridge.test.ts`,
  // 95.3-19: the follow-ups' unit test; its cases live in the `update_flow` and `verify_flow` goldens Rust replays.
  `${STEAM}/bridge/__tests__/bridgeUpdateFollowUps.test.ts`,
  // 96.2-19: the server watch's unit test; its cases live in the `session_monitor` goldens Rust replays.
  `${STEAM}/__tests__/bridgeServerWatch.test.ts`,
  // 96.2-20: the deadline arm's unit test; its cases live in the `session_monitor` goldens Rust replays.
  `${STEAM}/__tests__/bridgeDeadline.test.ts`
]

/**
 * The oracle runners that drove the deleted TS (95-13, 95-15). The runners are retired and the goldens and vectors they
 * recorded stay committed under their MANIFEST floor (the `place`, `launch_exe` and `coverage` families and the two
 * reader vector files are in KEPT), which the crate's `golden_place`, `golden_launch_exe` and `golden_coverage` and
 * `gamelib-scan`'s `readers` test replay (the 90.1-26 and 63-13 precedent).
 */
const DELETED_ORACLE_RUNNERS: readonly string[] = [
  'src/backend/__tests__/oracle/steamBridgeLaunchExe.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgePlace.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeCoverage.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeScanReaders.oracle.test.ts',
  // 95.1-15: the TS removal body `steamBridgeBottleRemove.oracle.test.ts` drove is gone (`removePerGameBridgeBottle` is
  // an adapter over `engine_bottle_remove_bridge`); its `bottle_remove` goldens stay counted and KEPT, and replay in
  // `gamelib-engine/tests/golden_bridge_bottle_remove.rs`.
  'src/backend/__tests__/oracle/steamBridgeBottleRemove.oracle.test.ts',
  // 95.1-18: the two redist recorders and the rig that drove the deleted TS runner. The `redist_run` and `redist_pure`
  // goldens stay counted and KEPT; `golden_redist_run`, `golden_redist_pure` and `redist_ledger` replay them in
  // `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeRedistRun.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeRedistPure.oracle.test.ts',
  'src/backend/testUtils/steamBridgeOracle/redistRig.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/redistRig.test.ts',
  // 95.2-15: the install_flow recorder, its rig and the rig's test, which drove the lease-held TS body the Rust op
  // replaced. The `install_flow` goldens stay counted and KEPT; `golden_install_flow` replays them in
  // `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeInstallFlow.oracle.test.ts',
  'src/backend/testUtils/steamBridgeOracle/installFlowRig.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/installFlowRig.test.ts',
  // 95.3-15: the uninstall_flow recorder, which drove the TS `uninstallBridgeGame`. The `uninstall_flow` goldens stay counted
  // and KEPT (below); `golden_uninstall` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeUninstallFlow.oracle.test.ts',
  // 95.3-16: the verify_flow recorder, which drove the TS `verifyBridgeGame`. The `verify_flow` goldens stay counted and KEPT
  // (below); `golden_verify` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeVerifyFlow.oracle.test.ts',
  // 95.3-17: the update_flow recorder, which drove the TS `updateBridgeGame`. The `update_flow` goldens stay counted and KEPT
  // (below); `golden_update` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeUpdateFlow.oracle.test.ts',
  // 95.3-19: the maintenance rig and its test, which the three recorders above drove. The three maintenance families
  // (`update_flow`, `verify_flow`, `uninstall_flow`) stay counted and KEPT, replayed by `golden_update`, `golden_verify`
  // and `golden_uninstall` in `gamelib-steambridge`.
  'src/backend/testUtils/steamBridgeOracle/maintenanceRig.ts',
  'src/backend/testUtils/steamBridgeOracle/__tests__/maintenanceRig.test.ts',
  // 96.1-08: the bottle_lifecycle recorder, which drove the TS stop family (`stopPerGameBridgeBottle` and the three kills).
  // Those are thin adapters over `steambridge_bottle_stop` now; the 64 `bottle_lifecycle` goldens stay counted and KEPT
  // (below) and `golden_bottle_lifecycle` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts',
  // 96.2-16: the launch_flow recorder, which drove the TS `launchBridgeGameBody` through its wine-launch tail. The tail is
  // the Rust launch op's now (the TS keeps the 97 head and one `steambridge_launch` call); the 56 `launch_flow` goldens stay
  // counted and KEPT (below) and `golden_launch_flow` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts',
  // 96.2-18: the session_monitor recorder and the rigs that drove it (`sessionRig.ts`, `launchRig.ts`, `bottleRig.ts`, and
  // `helperRig.ts`, which only the recorder imported). The
  // monitor and the Stop it recorded are the Rust session's; the 45 `session_monitor` goldens stay counted and KEPT (below)
  // and `golden_session_monitor` replays them in `gamelib-steambridge`.
  'src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts',
  'src/backend/testUtils/steamBridgeOracle/sessionRig.ts',
  'src/backend/testUtils/steamBridgeOracle/launchRig.ts',
  'src/backend/testUtils/steamBridgeOracle/bottleRig.ts',
  'src/backend/testUtils/steamBridgeOracle/helperRig.ts',
  // 96.4-07 (D-964-03): the four RETIRED 96 shells. No TS was left to record (96-17, 96-21, 96-24 deleted the helper TS);
  // they only kept a MANIFEST in step with a case list, which the Rust loader (tests/common/mod.rs) already enforces.
  // Their helper_protocol, helper_ready, helper_spawn and other_session goldens stay KEPT and replay in
  // golden_helper_protocol.rs, golden_helper_ready.rs, golden_helper_spawn.rs and golden_other_session.rs. BottledFacts,
  // harness.ts and the verdict and walk oracles went last, in 97.3-18 (steamLaunchPortComplete's DELETED_RECORDERS).
  'src/backend/__tests__/oracle/steamBridgeHelperProtocol.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts',
  'src/backend/__tests__/oracle/steamBridgeOtherSession.oracle.test.ts'
]

const DELETED: readonly string[] = [
  ...DELETED_DIRS,
  ...DELETED_MODULES,
  ...DELETED_TESTS,
  ...DELETED_ORACLE_RUNNERS
]

interface Forbidden {
  name: string
  re: RegExp
  /**
   * Repo-relative files where the name is a different, local thing and not the deleted export. The census tool
   * (`meta/bridgeCensus.ts`) names its own CLI-backed `partitionManagedImports` dependency and `readVersionsOrEmpty`
   * helper; both call `gamelib-steambridge-cli`, not the deleted TS.
   */
  except?: readonly string[]
}

/** Symbols that must not reappear in non-test source. 95-13 lists the removed placement and launch-exe exports, 95-14 the coverage, walk, originals and import-scan ones, 95-15 those of the import-parse, interface-version and managed-import modules. */
const FORBIDDEN: readonly Forbidden[] = [
  // Word-bounded, so `steambridgePlaceShim` and `steambridgeResolveLaunchExe` (the shims) never match. `placeShimForGame`
  // alone also skips a following colon: `placeShimForGame: ...` is a log prefix the Rust walk emits verbatim and
  // `golden_walk` pins in the walk goldens, so it stayed in bridgeScan.ts and
  // shimOriginals.ts (both since deleted). A call, an import or a mention in code still matches.
  { name: 'placeShimForGame', re: /\bplaceShimForGame\b(?!:)/ },
  { name: 'placeShimForGameInner', re: /\bplaceShimForGameInner\b/ },
  { name: 'resolveBridgeLaunchExe', re: /\bresolveBridgeLaunchExe\b/ },
  {
    name: 'backfillBridgeLaunchTargets',
    re: /\bbackfillBridgeLaunchTargets\b/
  },
  { name: 'withDrmWrapper', re: /\bwithDrmWrapper\b/ },
  // 95-14: the dead TS route resolver and the coverage tables (Rust's `coverage.rs` owns both).
  { name: 'resolveBridgeRoute', re: /\bresolveBridgeRoute\b/ },
  { name: 'isScanVerdictNowCovered', re: /\bisScanVerdictNowCovered\b/ },
  { name: 'evaluateShimCoverage', re: /\bevaluateShimCoverage\b/ },
  { name: 'SHIM_EXPORT_SET_VERSION', re: /\bSHIM_EXPORT_SET_VERSION\b/ },
  // 95-14: the importer-PE walk, the managed scan and the arch read (Rust's walk and `gamelib-scan` own them).
  { name: 'findSteamApiImporterPes', re: /\bfindSteamApiImporterPes\b/ },
  { name: 'scanManagedSteamApi', re: /\bscanManagedSteamApi\b/ },
  {
    name: 'partitionManagedImports',
    re: /\bpartitionManagedImports\b/,
    except: ['meta/bridgeCensus.ts']
  },
  { name: 'servedFamiliesFor', re: /\bservedFamiliesFor\b/ },
  { name: 'readFileEffectiveArch', re: /\breadFileEffectiveArch\b/ },
  // 95-14: the original-backup writer, restore, fingerprints and interface-version read (Rust's originals own them).
  {
    name: 'collectOriginalFingerprints',
    re: /\bcollectOriginalFingerprints\b/
  },
  {
    name: 'backupOriginalBeforeOverwrite',
    re: /\bbackupOriginalBeforeOverwrite\b/
  },
  { name: 'restoreOriginalIfBackedUp', re: /\brestoreOriginalIfBackedUp\b/ },
  {
    name: 'readVersionsOrEmpty',
    re: /\breadVersionsOrEmpty\b/,
    except: ['meta/bridgeCensus.ts']
  },
  // 95-14: the objdump text wrapper in importScan.ts (the scan is Rust's `scan_steam_api_imports`).
  { name: 'parseSteamApiImports', re: /\bparseSteamApiImports\b/ },
  // 95-15: the objdump table parser, the interface-version resolution and the managed-PE readers (Rust's `gamelib-scan`
  // readers and `gamelib-steambridge` coverage own them). The census tool defines a local, unrelated
  // `runtimeLoadedSteamApiMarker` message helper.
  { name: 'parseSteamApiImportTable', re: /\bparseSteamApiImportTable\b/ },
  {
    name: 'runtimeLoadedSteamApiMarker',
    re: /\bruntimeLoadedSteamApiMarker\b/,
    except: ['meta/bridgeCensus.ts']
  },
  {
    name: 'readInterfaceVersionStrings',
    re: /\breadInterfaceVersionStrings\b/
  },
  {
    name: 'readManagedInterfaceVersionStrings',
    re: /\breadManagedInterfaceVersionStrings\b/
  },
  {
    name: 'resolveRequiredInterfaceVersions',
    re: /\bresolveRequiredInterfaceVersions\b/
  },
  {
    name: 'selectInterfaceVersionPool',
    re: /\bselectInterfaceVersionPool\b/
  },
  {
    name: 'readManagedSteamApiImports',
    re: /\breadManagedSteamApiImports\b/
  },
  { name: 'readPeEffectiveArch', re: /\breadPeEffectiveArch\b/ },
  { name: 'readPeClrHeader', re: /\breadPeClrHeader\b/ },
  // 95.1-18: the TS shared-redist runner (the Rust `steambridge_redist_install` op owns it). A re-import of its path or
  // its factory would revive an unbounded installer spawn outside the Rust shutdown budget.
  { name: 'sharedRedistInstall', re: /\bsharedRedistInstall\b/ },
  {
    name: 'createSharedRedistInstaller',
    re: /\bcreateSharedRedistInstaller\b/
  },
  // 95.1-19: the pure helpers and the TS lock (their paths are in DELETED_MODULES, so an import also fires). A copy of the
  // lock would bypass the Rust FIFO lock; a copy of the reader or the classifier would fork the Rust vectors.
  { name: 'createSharedRedistLocks', re: /\bcreateSharedRedistLocks\b/ },
  { name: 'withSharedRedistLock', re: /\bwithSharedRedistLock\b/ },
  { name: 'readInstallScript', re: /\breadInstallScript\b/ },
  { name: 'classifySharedRedist', re: /\bclassifySharedRedist\b/ },
  // 95.2-15: the lease-held TS install body and the TS redist wrapper are gone (Rust's `steambridge_install` runs the
  // install and the one logon-permitted call; the follow-ups call the adapter directly). A copy would run the install
  // twice, once in TS and once in Rust.
  { name: 'installBridgeGameLeased', re: /\binstallBridgeGameLeased\b/ },
  {
    name: 'installSharedRedistsWithLogon',
    re: /\binstallSharedRedistsWithLogon\b/
  },
  // 95.2-15: the install toast is Rust's (`steambridge_install_finish` sends it once, GAME-02). `meta/genI18nGolden.ts` lists
  // the key as data for the i18n golden, so the only other use a Steam file could add is a second toast.
  {
    name: 'notify.install.finished',
    re: /\bnotify\.install\.finished\b/,
    except: ['meta/genI18nGolden.ts']
  },
  // 95.2-16: the TS library flip. The install's flip is the owner's `bridge_installed`, called in process by the Rust
  // op's `OwnerInstallLibrary`; the `steamlib_bridge_installed` channel is retired (`RETIRED_OPS`), so a TS flip would
  // have no way to reach the owner and, if one were rebuilt, would write the installed record a second time.
  { name: 'markBridgeGameInstalled', re: /\bmarkBridgeGameInstalled\b/ },
  { name: 'steamlibBridgeInstalled', re: /\bsteamlibBridgeInstalled\b/ },
  // 95.3-15: the TS bridge uninstall (the removal and the observation are Rust's `steambridge_uninstall`). A copy would
  // remove the bottle in TS beside the Rust guard. The driver is `driveBridgeUninstall`. No other local thing carries the name.
  { name: 'uninstallBridgeGame', re: /\buninstallBridgeGame\b/ },
  // 95.3-16: the TS bridge verify (the verify job and its follow-ups are Rust's `steambridge_verify`). A copy would verify
  // the tree in TS beside the Rust job. The driver is `driveBridgeVerify`. No other local thing carries the name.
  { name: 'verifyBridgeGame', re: /\bverifyBridgeGame\b/ },
  // 95.3-17: the TS bridge update, its router answer and its running probe (the update job and its follow-ups are Rust's
  // `steambridge_update`). A copy would run the delta in TS beside the Rust job. The driver is `driveBridgeUpdate`, whose
  // running probe is the private `bridgeGameRunning`. No other local thing carries these names.
  { name: 'updateBridgeGame', re: /\bupdateBridgeGame\b/ },
  { name: 'updateBridgeAnswer', re: /\bupdateBridgeAnswer\b/ },
  { name: 'isBridgeGameRunning', re: /\bisBridgeGameRunning\b/ },
  // 95.3-18: the update-state invalidate shim, deleted after 95.3-17 removed its last caller (Rust invalidates the state
  // itself). A rebuilt shim would have no channel to call once 95.3-20 retires it. No other local thing carries the name.
  { name: 'steamlibUpdateInvalidate', re: /\bsteamlibUpdateInvalidate\b/ },
  // 95.3-18: the update- and verify-path steaminstall shims and reply narrowers (the verify and update jobs are Rust's
  // `steambridge_verify` and `steambridge_update`; their channels retire in 95.3-20). A rebuilt one would run the depot work
  // in TS beside the Rust job. No other local thing carries these names.
  { name: 'steaminstallDownloadDepots', re: /\bsteaminstallDownloadDepots\b/ },
  { name: 'steaminstallEstimateUpdate', re: /\bsteaminstallEstimateUpdate\b/ },
  {
    name: 'steaminstallBridgeUpdateContext',
    re: /\bsteaminstallBridgeUpdateContext\b/
  },
  { name: 'steaminstallVerify', re: /\bsteaminstallVerify\b/ },
  {
    name: 'steaminstallReadAcfInstalledDepots',
    re: /\bsteaminstallReadAcfInstalledDepots\b/
  },
  { name: 'parseDepotOutcome', re: /\bparseDepotOutcome\b/ },
  { name: 'parseEstimateReply', re: /\bparseEstimateReply\b/ },
  { name: 'parseBridgeUpdateContext', re: /\bparseBridgeUpdateContext\b/ },
  {
    name: 'parseAcfInstalledDepotsReply',
    re: /\bparseAcfInstalledDepotsReply\b/
  },
  // 95.3-19: the shared update follow-ups, the TS DRM detect half and the shim filename constants. The follow-ups and the DRM
  // detect and mode write are Rust's (`steambridge_update`, `steambridge_verify`, `install/flow.rs`), and the shim names are
  // Rust's `gamelib-steambridge`. A rebuilt TS copy would run the follow-ups, or open a Steam logon, beside the Rust op.
  // No other local thing carries these names.
  { name: 'runBridgeUpdateFollowUps', re: /\brunBridgeUpdateFollowUps\b/ },
  { name: 'prefetchBridgeDrmDownloads', re: /\bprefetchBridgeDrmDownloads\b/ },
  { name: 'isSteamApiDllPath', re: /\bisSteamApiDllPath\b/ },
  { name: 'BRIDGE_SHIM_FILENAME', re: /\bBRIDGE_SHIM_FILENAME\b/ },
  { name: 'BRIDGE_SHIM64_FILENAME', re: /\bBRIDGE_SHIM64_FILENAME\b/ },
  // 95.3-20: the six retired channel constants (the bridge update and verify ask for what the five steaminstall channels
  // answered, and forget the update state, in process; the library functions and the owner op stay). A constant that came
  // back would re-open a sidecar to shell path the TS no longer needs. No other local thing carries these names.
  {
    name: 'RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT',
    re: /\bRUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT\b/
  },
  {
    name: 'RUST_STEAMINSTALL_ESTIMATE_UPDATE',
    re: /\bRUST_STEAMINSTALL_ESTIMATE_UPDATE\b/
  },
  {
    name: 'RUST_STEAMINSTALL_DOWNLOAD_DEPOTS',
    re: /\bRUST_STEAMINSTALL_DOWNLOAD_DEPOTS\b/
  },
  { name: 'RUST_STEAMINSTALL_VERIFY', re: /\bRUST_STEAMINSTALL_VERIFY\b/ },
  {
    name: 'RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS',
    re: /\bRUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS\b/
  },
  {
    name: 'RUST_STEAMLIB_UPDATE_INVALIDATE',
    re: /\bRUST_STEAMLIB_UPDATE_INVALIDATE\b/
  },
  // 96.2-16: the launch tail's exit hooks and the helper-ensure seam of the Play. The exit settle schedule, the
  // exited-before-start notice and the helper ensure are the Rust launch op's (`steambridge_launch`); the TS head makes that
  // one call. A copy would run a second settle schedule, notice or ensure beside the op. Word-bounded: no surviving name
  // contains them, and no other local thing carries them.
  { name: 'settleBottleAfterExit', re: /\bsettleBottleAfterExit\b/ },
  {
    name: 'reportExitedBeforeStartIfDue',
    re: /\breportExitedBeforeStartIfDue\b/
  },
  { name: 'ensureLaunchHelperReady', re: /\bensureLaunchHelperReady\b/ },
  // 96.2-17: the ensure reply no longer carries the launch secret (T-96-34): the shim and its narrower (which accepted a
  // 64-hex `secret`) and the reply type are deleted, and the `steambridge_helper_ensure` channel keeps no TypeScript caller
  // until 96.4 retires it. A copy would put the per-spawn secret back on a wire. Word-bounded.
  { name: 'steambridgeHelperEnsure', re: /\bsteambridgeHelperEnsure\b/ },
  { name: 'parseHelperEnsureReply', re: /\bparseHelperEnsureReply\b/ },
  { name: 'HelperEnsureReply', re: /\bHelperEnsureReply\b/ },
  // 96.2-17: the TS cfg writer, its secret pattern and the redist adapter with its one shim and narrower. Rust's `session::cfg`
  // is the only cfg writer (the secret never leaves Rust), and the launch op runs the redist pass in process. A copy would
  // be a second writer drifting from the goldens, or a redist pass run beside the op's. Word-bounded.
  { name: 'writeBridgeConfig', re: /\bwriteBridgeConfig\b/ },
  { name: 'BRIDGE_SECRET_PATTERN', re: /\bBRIDGE_SECRET_PATTERN\b/ },
  {
    name: 'installBridgeSharedRedists',
    re: /\binstallBridgeSharedRedists\b/
  },
  { name: 'steambridgeRedistInstall', re: /\bsteambridgeRedistInstall\b/ },
  { name: 'parseRedistInstallReply', re: /\bparseRedistInstallReply\b/ },
  // 96.2-18: the TS per-game bottle stop adapter and its reply narrower. The user's Stop is the Rust session's
  // (`steambridge_session_stop`), so `stopBridgeSession` sends one request and keeps no bottle stop of its own. A copy would be
  // a second Stop path guarding and killing a bottle beside the session's. Word-bounded.
  { name: 'stopPerGameBridgeBottle', re: /\bstopPerGameBridgeBottle\b/ },
  { name: 'parseBottleStopReply', re: /\bparseBottleStopReply\b/ },
  // 96.2-19: the TS dead-wineserver watch of a bridged session and its pid reader. The watch (the observe, the debounce and the
  // reap of a bottle whose server is gone) is the Rust session monitor's (`golden_session_monitor` replays its cases). A copy
  // would watch the bottle's server in TS beside the Rust session and reap it a second time. Word-bounded; no other local thing
  // carries these names.
  { name: 'wineServerPidOf', re: /\bwineServerPidOf\b/ },
  { name: 'createBridgeServerWatch', re: /\bcreateBridgeServerWatch\b/ },
  // 96.2-20 (SC2): the TS half of the bridge launch deadline: the arm and its monitor binding, the fired-deadline callback and
  // the kill it made, and the helper stop only that callback called. A fired deadline's effects (the bottle stop, the helper
  // stop, the record clear, the dialog) are the Rust session's `Effect` (96.2-05). A copy would stop the bottle or the helper
  // a second time, or arm a deadline Rust does not own. Word-bounded; no other local thing carries these names (the
  // `steambridge_helper_stop` channel keeps no TypeScript caller).
  { name: 'onBridgeLaunchDeadline', re: /\bonBridgeLaunchDeadline\b/ },
  { name: 'bindDeadlineToMonitor', re: /\bbindDeadlineToMonitor\b/ },
  { name: 'armBridgeLaunchDeadline', re: /\barmBridgeLaunchDeadline\b/ },
  {
    name: 'killBridgeBottleWineServer',
    re: /\bkillBridgeBottleWineServer\b/
  },
  { name: 'steambridgeHelperStop', re: /\bsteambridgeHelperStop\b/ },
  { name: 'parseHelperStopReply', re: /\bparseHelperStopReply\b/ },
  // 96.2-21 (SC2): the frame a fired bridge deadline used to send the sidecar, and its schema, tuple and origin in
  // `sidecarInternal.ts`. Rust's `DeadlineKind::Bridge`, the two engine deadline ops and the frame are deleted; a fired
  // deadline's effects are only the session's `Effect`. A copy would run them a second time in the sidecar. Word-bounded;
  // `steamBridgeSessionEvent` (96.2-14) and every other frame never match.
  { name: 'engineDeadlineFired', re: /\bengineDeadlineFired\b/ },
  // 96.2-22: the TS session table and the settle schedule's delay. A launched bridged session is Rust's alone (its registry,
  // 96.2-10), so the table that mirrored it, the minimum-appId reader over it and the TS copy of the settle delay (Rust
  // schedules the settle, 96.2-09) are deleted. A copy would be a second truth for the session or a second settle clock.
  // Word-bounded; no other local thing carries these names.
  { name: 'bridgeLaunchBottles', re: /\bbridgeLaunchBottles\b/ },
  { name: 'runningBridgedAppId', re: /\brunningBridgedAppId\b/ },
  { name: 'BOTTLE_SETTLE_DELAY_MS', re: /\bBOTTLE_SETTLE_DELAY_MS\b/ },
  // 96.1-08: the TS stop guard, the wineserver choice and its spawn helper (the stop family is Rust's `bottle::stop` behind
  // `steambridge_bottle_stop`; the four adapters in `bridgeBottleLifecycle.ts` send one request each). A copy would guard
  // and kill a bottle in TS beside the Rust op. Word-bounded, so the shim names and the adapters never match. No other
  // local thing carries these names.
  {
    name: 'guardPerGameBridgeBottleName',
    re: /\bguardPerGameBridgeBottleName\b/
  },
  { name: 'killForRegisteredEngine', re: /\bkillForRegisteredEngine\b/ },
  { name: 'killWith', re: /\bkillWith\b/ },
  // 96.1-09: the five retired TS-facing engine bottle channel constants (the bridge provision is `steambridge_bottle_provision`
  // and its siblings; the engine ops behind the five stay in `gamelib-engine` for the in-process BridgeEngine). A constant that
  // came back would reopen a sidecar to shell path nothing needs. No other local thing carries these names.
  {
    name: 'RUST_ENGINE_BOTTLE_CREATE_FALLBACK',
    re: /\bRUST_ENGINE_BOTTLE_CREATE_FALLBACK\b/
  },
  {
    name: 'RUST_ENGINE_BOTTLE_CANCEL_CREATE',
    re: /\bRUST_ENGINE_BOTTLE_CANCEL_CREATE\b/
  },
  {
    name: 'RUST_ENGINE_BOTTLE_REMOVE_CREATED',
    re: /\bRUST_ENGINE_BOTTLE_REMOVE_CREATED\b/
  },
  {
    name: 'RUST_ENGINE_BOTTLE_RECORD_PINNED',
    re: /\bRUST_ENGINE_BOTTLE_RECORD_PINNED\b/
  },
  {
    name: 'RUST_ENGINE_BOTTLE_RECORD_CROSSOVER',
    re: /\bRUST_ENGINE_BOTTLE_RECORD_CROSSOVER\b/
  },
  // 96.4-03 (D-964-01): the dead engine-ledger chain. No production caller since the 96.2 launch op marks the ledger in
  // process (session/stop.rs LEDGER_STOPPED_OP); the crate op stays, the rustInvoke channels retire in 96.4-06.
  // Word-bounded; no other local thing carries these names.
  { name: 'recordGameRunning', re: /\brecordGameRunning\b/ },
  { name: 'recordGameStopped', re: /\brecordGameStopped\b/ },
  { name: 'markGameRunning', re: /\bmarkGameRunning\b/ },
  { name: 'markGameStopped', re: /\bmarkGameStopped\b/ },
  // 96.4-03 (D-964-01): the raise twin. `raiseWineWindow` and `WindowRaiseRequest` were inlined into `createRustWindowRaiser` (the
  // one call, its caller sidecar/bootstrap.ts); `windowsExeNameFromCommand` had no caller (the Rust twin and the golden are the
  // contract). Word-bounded; no other local thing carries these names.
  { name: 'raiseWineWindow', re: /\braiseWineWindow\b/ },
  { name: 'WindowRaiseRequest', re: /\bWindowRaiseRequest\b/ },
  { name: 'windowsExeNameFromCommand', re: /\bwindowsExeNameFromCommand\b/ },
  // 96.4-03 (D-964-01): the last section-A dead symbols. `steaminstallInstall` has had no caller since 96.3-17 (its channel
  // retires in 96.4-06); `clearBridgeFailedThisSession` and `exitedBeforeStartText` have none either (Rust owns the bridge-failed
  // set and renders the exited-before-start notice). Word-bounded; no other local thing carries these names.
  { name: 'steaminstallInstall', re: /\bsteaminstallInstall\b/ },
  {
    name: 'clearBridgeFailedThisSession',
    re: /\bclearBridgeFailedThisSession\b/
  },
  { name: 'exitedBeforeStartText', re: /\bexitedBeforeStartText\b/ },
  // 96.4-06 (D-964-01): the rustInvoke channels with no TS sender, retired end to end; their crate ops stay for Rust's in-process callers. Word-bounded.
  {
    name: 'RUST_STEAMBRIDGE_HELPER_STOP',
    re: /\bRUST_STEAMBRIDGE_HELPER_STOP\b/
  },
  {
    name: 'RUST_STEAMBRIDGE_HELPER_ENSURE',
    re: /\bRUST_STEAMBRIDGE_HELPER_ENSURE\b/
  },
  {
    name: 'RUST_STEAMBRIDGE_REDIST_INSTALL',
    re: /\bRUST_STEAMBRIDGE_REDIST_INSTALL\b/
  },
  {
    name: 'RUST_ENGINE_BOTTLE_REAP_SURVIVORS',
    re: /\bRUST_ENGINE_BOTTLE_REAP_SURVIVORS\b/
  },
  {
    name: 'RUST_ENGINE_LEDGER_MARK_RUNNING',
    re: /\bRUST_ENGINE_LEDGER_MARK_RUNNING\b/
  },
  {
    name: 'RUST_ENGINE_LEDGER_MARK_STOPPED',
    re: /\bRUST_ENGINE_LEDGER_MARK_STOPPED\b/
  },
  {
    name: 'RUST_STEAMINSTALL_INSTALL',
    re: /\bRUST_STEAMINSTALL_INSTALL\b/
  },
  {
    name: 'RUST_STEAM_API_PIN_RESOLVE',
    re: /\bRUST_STEAM_API_PIN_RESOLVE\b/
  },
  {
    name: 'RUST_STEAMFILES_READ_LOGINUSERS_OFFLINE_MODE',
    re: /\bRUST_STEAMFILES_READ_LOGINUSERS_OFFLINE_MODE\b/
  },
  {
    name: 'RUST_LAUNCH_FLIGHT_BEGIN',
    re: /\bRUST_LAUNCH_FLIGHT_BEGIN\b/
  },
  {
    name: 'RUST_LAUNCH_FLIGHT_WAIT',
    re: /\bRUST_LAUNCH_FLIGHT_WAIT\b/
  }
]

const KEPT = [
  // The crate and its CLI (95-01).
  `${CRATE}/Cargo.toml`,
  `${CLI_CRATE}/Cargo.toml`,
  // The walk, originals and coverage golden families recorded from the TS (95-05); each MANIFEST.json holds its floor.
  // The coverage family also holds the interface-version cases `steamBridgeCoverage.oracle.test.ts` recorded (95-15).
  `${GOLDEN}/walk/MANIFEST.json`,
  // 98.3-03: the install size, the route write and the sweep's handler, recorded from the TS before it was deleted and
  // replayed by the shell's `steam_bridge_native.rs` tests.
  `${GOLDEN}/small_channels/MANIFEST.json`,
  `${GOLDEN}/originals/MANIFEST.json`,
  `${GOLDEN}/coverage/MANIFEST.json`,
  // The place golden family (95-06), the SC2 layout oracle.
  `${GOLDEN}/place/MANIFEST.json`,
  // The verdict golden family (95-06): the `.bridge` schema, the writers and both dual-writer interleavings.
  `${GOLDEN}/verdict/MANIFEST.json`,
  // The launch_exe golden family (95-06): every resolution arm, the PICS entry choice and the backfill.
  `${GOLDEN}/launch_exe/MANIFEST.json`,
  // The redist_run golden family (95.1-01): the shared-redist runner recorded from the TS through the redist rig.
  `${GOLDEN}/redist_run/MANIFEST.json`,
  // The redist_pure golden family (95.1-01): the vectors of every pure sharedRedists.ts helper with no Rust twin yet.
  `${GOLDEN}/redist_pure/MANIFEST.json`,
  // The bottle_remove golden family (95.1-05): per-game bridge bottle removal recorded from the TS, with Bottles-root manifests.
  // 98.1-07: the bottled-title settings reply, replayed by `golden_bottle_game_settings.rs`.
  `${GOLDEN}/bottle_game_settings/MANIFEST.json`,
  `${GOLDEN}/bottle_remove/MANIFEST.json`,
  // 98.3-01: the driver-level families the bridge orchestrator replays (`golden_orchestrate_families.rs`).
  `${GOLDEN}/bridge_install/MANIFEST.json`,
  `${GOLDEN}/bridge_maintenance/MANIFEST.json`,
  `${GOLDEN}/native_orphan/MANIFEST.json`,
  `${GOLDEN}/queue_handoff/MANIFEST.json`,
  // 96.3-01, 96.3-05, 96.3-07 and 96.3-08: the bottled Steam fallback goldens.
  `${GOLDEN}/bottled_facts/MANIFEST.json`,
  `${GOLDEN}/bottled_launch/MANIFEST.json`,
  `${GOLDEN}/bottled_monitor/MANIFEST.json`,
  `${GOLDEN}/bottled_provision/MANIFEST.json`,
  // The remove_all_copies golden family (96.3-10): the remove-all-copies sweep recorded from the real removeAllSteamInstallCopies.
  `${GOLDEN}/remove_all_copies/MANIFEST.json`,
  // The install_flow golden family (95.2-01): the bridge install recorded from the real installBridgeGame through the install-flow rig.
  `${GOLDEN}/install_flow/MANIFEST.json`,
  // The update_flow golden family (95.3-01): the bridge update recorded from the real updateBridgeGame (deleted in 95.3-17, with its recorder) through the maintenance rig.
  `${GOLDEN}/update_flow/MANIFEST.json`,
  // The verify_flow golden family (95.3-04): the bridge verify recorded from the real verifyBridgeGame (deleted in 95.3-16, with its recorder) through the maintenance rig.
  `${GOLDEN}/verify_flow/MANIFEST.json`,
  // The uninstall_flow golden family (95.3-04): the bridge uninstall recorded from the real uninstallBridgeGame (deleted in 95.3-15, with its recorder) through the maintenance rig.
  `${GOLDEN}/uninstall_flow/MANIFEST.json`,
  // The helper_protocol golden family (96-01): the native helper's wire codec recorded from the TS `protocol.ts`, replayed by the crate's `helper/protocol.rs` (96-04).
  `${GOLDEN}/helper_protocol/MANIFEST.json`,
  // The helper_spawn golden family (96-03): the helper's spawn, line handling, relay text and registry recorded from the TS `helperSpawn.ts` and `helperRegistry.ts`, replayed by the crate's `helper/spawn.rs`, `helper/lines.rs` and `helper/registry.rs` (96-06).
  `${GOLDEN}/helper_spawn/MANIFEST.json`,
  // The helper_ready golden family (96-05): the helper readiness machine (spawn, probe, 480 fallback, setup frames) recorded from the TS `ensureLaunchHelperReady`, replayed by the crate's `helper/ready.rs` (96-12).
  `${GOLDEN}/helper_ready/MANIFEST.json`,
  // The other_session golden family (96-09): the other-session guard and the "Play here" kick recorded from the TS `otherSessionPlaying.ts` and `playHere.ts`, replayed by the crate's `helper/other_session.rs` (96-10).
  `${GOLDEN}/other_session/MANIFEST.json`,
  // The bottle_lifecycle golden family (96-11): the per-game bridge bottle provision, stop, wineserver kill and session-end kill recorded from the TS `bridgeBottleLifecycle.ts` (its recorder retired in 96.1-08), replayed by the 96.1 Rust port (`golden_bottle_lifecycle.rs`).
  `${GOLDEN}/bottle_lifecycle/MANIFEST.json`,
  // The launch_flow golden family (96-20, 96-21, 96-22): the bridged Play's launch body (`launchBridgeGameBody`) recorded from the TS after the helper cutover (its recorder, `steamBridgeLaunchFlow.oracle.test.ts`, retired in 96.2-16), replayed by the Rust launch op in `golden_launch_flow.rs`.
  `${GOLDEN}/launch_flow/MANIFEST.json`,
  // The session_monitor golden family (96-23): the bridged session's process monitor and headless wineserver watch (`createBottleProcessMonitors`, kind `bridge`) recorded from the TS over a fake clock and a scripted `ps` listing (its recorder, `steamBridgeSessionMonitor.oracle.test.ts`, retired in 96.2-18), replayed by the Rust session monitor (`golden_session_monitor.rs`).
  `${GOLDEN}/session_monitor/MANIFEST.json`,
  // The four Phase 97 families (97-01, 97-02; named here by 97-11, whose full `pnpm test` found them missing): the head's
  // arms (`launch_head`, replayed by `golden_launch_head.rs`), the per-game known fixes (`known_fixes`,
  // `golden_known_fixes.rs`), the head's notices (`notices`, `golden_notices.rs`) and the direct-launch bridge verdict
  // (`direct_bridge_verdict`, `golden_direct_bridge_verdict.rs`). Their TS recorders retire with the head in 97.3.
  `${GOLDEN}/launch_head/MANIFEST.json`,
  `${GOLDEN}/known_fixes/MANIFEST.json`,
  `${GOLDEN}/notices/MANIFEST.json`,
  `${GOLDEN}/direct_bridge_verdict/MANIFEST.json`,
  // The ten Phase 97.1 families (named here by 97.2-10, whose full `pnpm test` found them missing): the clone core (`clone`,
  // `golden_clone.rs`) and the DRM mode (`drm_ntdll`, `drm_trace`, `drm_pure`, `drm_valve`, `drm_component`, `drm_stage`,
  // `drm_restore`, `drm_setup`, `drm_launch`, each replayed by its `golden_drm_*.rs`). Their TS recorders retire in 97.3.
  `${GOLDEN}/clone/MANIFEST.json`,
  `${GOLDEN}/drm_ntdll/MANIFEST.json`,
  `${GOLDEN}/drm_trace/MANIFEST.json`,
  `${GOLDEN}/drm_pure/MANIFEST.json`,
  `${GOLDEN}/drm_valve/MANIFEST.json`,
  `${GOLDEN}/drm_component/MANIFEST.json`,
  `${GOLDEN}/drm_stage/MANIFEST.json`,
  `${GOLDEN}/drm_restore/MANIFEST.json`,
  `${GOLDEN}/drm_setup/MANIFEST.json`,
  `${GOLDEN}/drm_launch/MANIFEST.json`,
  // The five Phase 97.2 families (97.2-01..07): the overlay's pure vectors (`overlay_pure`), file effects (`overlay_files`),
  // attach watch (`overlay_watch`) and TCP preparation (`overlay_prepare`), and the session reactions (`session_reactions`),
  // each replayed by its `golden_overlay_*.rs` / `golden_session_reactions.rs`. Their TS recorders retire in 97.3.
  `${GOLDEN}/overlay_pure/MANIFEST.json`,
  `${GOLDEN}/overlay_files/MANIFEST.json`,
  `${GOLDEN}/overlay_watch/MANIFEST.json`,
  `${GOLDEN}/overlay_prepare/MANIFEST.json`,
  `${GOLDEN}/session_reactions/MANIFEST.json`,
  // The install-root vectors (95.2-03): `resolveInstallRoot`'s cases, recorded from the TS and replayed by the crate's `install/root.rs`.
  `${CRATE}/tests/fixtures/install_root/vectors.json`,
  // The reader vectors `steamBridgeScanReaders.oracle.test.ts` recorded from the TS (95-15): the interface-version and
  // managed-PE readers `gamelib-scan`'s `tests/readers.rs` replays.
  'src-tauri/crates/gamelib-scan/tests/fixtures/readers/interface_versions.json',
  'src-tauri/crates/gamelib-scan/tests/fixtures/readers/managed.json'
  // 98.2-20 (2026-12-20): what was left of the TS scan, `bridge/bridgeScan.ts` (`isContainedWithin`), is deleted with its
  // last caller, moveNative.ts.
  // 98.4-06 (2026-12-21): `session/bridgeShims.ts` and `session/bridgeReplies.ts` (the quit's bridged-session read) are deleted.
]

// This file names every deleted path and forbidden symbol by design.
const SELF = join(__dirname, 'steamBridgeInstallPortComplete.test.ts')

/**
 * Floor on files scanned (D-05): the walk read 1,343 files (1,262 non-test .ts/.tsx/.cjs/.js files under src and meta,
 * and the shell's 81 .rs files) when measured at 95-04 (2026-12-08), rounded down to a hundred. Never lower, save to follow a
 * deletion: re-measured 1,299 at the merge of main into phase/95 (2026-12-11), where the Phase 91.2 Epic TypeScript
 * deletion and the Phase 95-96.2 bridge deletions met, so 1,200 by the same rounding.
 */
// 1200 -> 1199 at Phase 98 plan 98-07 (2026-12-18): the plan's deletions this walk reads (`storeEmbedFlowRegistration.ts`, `storeEmbedSeam.ts` and their tests; the oracle files it added and removed within the plan net out); measured 1199.
// 1199 -> 1198 at Phase 98 plan 98-08 (2026-12-18): the plan's deletions this walk reads (`utils/filesystem/{index,unix,windows}.ts` and their two tests, `checkDiskSpace` being a native `app-shell` invoke; the oracle files it added net out against the ones it removed); measured 1198.
// 1198 -> 1197 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 1197.
// 1197 -> 1196 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 1196.
// 1196 -> 1195 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native); measured 1195.
// 1195 -> 1193 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 1193.
// 1193 -> 1191 at 98.1-11 (2026-12-19): the deleted runner-channel files under the walked roots; measured 1191.
// 1191 -> 1187 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 1187.
// 1187 -> 1185 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` and `common/types/ipc/shortcuts.ts` deleted; measured 1185.
// 98.2-01 (2026-12-19): 1185 -> 1184, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 1184.
// 98.2-13 (2026-12-19): 1184 -> 1183 with the TS import deletions (measured 1183).
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 1183 -> 1181, measured 1181.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 1181 -> 1176, measured 1176.
// 1176 -> 1173 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 1173.
// 1173 -> 1172 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` and `common/types/ipc/shellFiles.ts` are deleted; measured 1172.
// 98.3-07 (2026-12-21): 1172 -> 1171, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 1171.
// 98.3-10 (2026-12-21): 1171 -> 1163, the TS Stop surface and its recorder are deleted with their tests (`kill` is native); measured 1163.
// 98.3-12 (2026-12-21): 1163 -> 1156, the TS 32-bit recovery is deleted with its tests; measured 1156.
// 98.3-13 (2026-12-21): 1156 -> 1143, the TS bridge install route is deleted with its tests; measured 1143.
// 98.3-14 (2026-12-21): 1143 -> 1138, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 1138.
// 98.3-16 (2026-12-21): 1138 -> 1129, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 1129.
// 1104 -> 1098 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 1098.
// 1098 -> 1091 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 1091.
// 1083 -> 800 at 98.5-11 (2026-12-22): 98.5-09 and 98.5-10 deleted the sidecar backend and the rustInvoke contract with
// their tests; the walk read 903 afterwards.
const SCANNED_FILES_FLOOR = 800 // 1084 -> 1083 (98.5-04, 2026-12-22: `meta/captureShellScrollback.ts` and its test are deleted with the sidecar diagnostic they watched; measured 1083); // 1086 -> 1084 (98.5-04, 2026-12-22: 98.5-01 deleted `sidecar.rs`, `shell_state.rs` and `sidecar_served_ledger.rs`, 98.5-02 `rust_dispatch.rs`, `scan_dispatch.rs`, `steamfiles_dispatch.rs` and `store_dispatch.rs`; measured 1084); // 1091 -> 1086 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 1086); // 1129 -> 1104 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 1104)

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that
    // lists the file and then reads it after the unlink died with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    if (/\.test\.(ts|tsx)$/.test(e.name)) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|cjs|js|rs)$/.test(e.name)) out.push(full)
  }
}

/** Block comments, then whole-line `//` comments (Rust `///` and `//!` docs included). */
const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

const SPECIFIER =
  /(?:from\s*|require\(\s*|import\(\s*|mock\(\s*|import\s+)['"]([^'"]+)['"]/g

/** The repo-relative deleted path a specifier reaches, or null. */
function deletedTarget(
  spec: string,
  fromRel: string,
  deletedDirs: readonly string[] = DELETED_DIRS,
  deletedFiles: ReadonlySet<string> = new Set(DELETED_MODULES)
): string | null {
  const base = spec.startsWith('.')
    ? resolve(ROOT, dirname(fromRel), spec)
    : join(ROOT, 'src', spec)
  const rel = relative(ROOT, base)
  for (const dir of deletedDirs) {
    if (rel === dir || rel.startsWith(`${dir}/`)) return rel
  }
  for (const candidate of [rel, `${rel}.ts`, `${rel}.tsx`, `${rel}/index.ts`]) {
    if (deletedFiles.has(candidate)) return candidate
  }
  return null
}

const findHits = (
  src: string,
  rel: string,
  forbidden: readonly Forbidden[] = FORBIDDEN,
  deletedDirs: readonly string[] = DELETED_DIRS,
  deletedFiles: ReadonlySet<string> = new Set(DELETED_MODULES)
): string[] => {
  const code = stripComments(src)
  const hits = forbidden
    .filter(({ re, except }) => re.test(code) && !except?.includes(rel))
    .map(({ name }) => name)
  if (!rel.endsWith('.rs')) {
    for (const m of code.matchAll(SPECIFIER)) {
      const target = deletedTarget(m[1] ?? '', rel, deletedDirs, deletedFiles)
      if (target) hits.push(`import of deleted ${target}`)
    }
  }
  return hits
}

describe('steam bridge install port complete (Phase 95 SC4)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  walk(join(ROOT, 'src-tauri/src'), files)
  const scanned = files.filter((f) => f !== SELF)

  // A plain loop rather than `it.each`, which would throw on an empty list.
  for (const p of DELETED) {
    it(`${p} stays deleted`, () => {
      expect(existsSync(join(ROOT, p))).toBe(false)
    })
  }

  it('no deleted module is imported and no forbidden symbol remains in non-test source (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const rel = relative(ROOT, f)
      for (const needle of findHits(readFileSync(f, 'utf8'), rel))
        hits.push(`${rel}: ${needle}`)
    }
    expect(hits).toEqual([])
  })

  it('the scan can fail: a forbidden symbol or deleted import in code is caught, the same in a comment is not', () => {
    // The planted cases run against planted lists, so the detector is proven whatever the live lists hold.
    const planted: readonly Forbidden[] = [
      { name: 'PlantedSymbol', re: /\bPlantedSymbol\b/ }
    ]
    const dirs = [`${STEAM}/plantedDir`]
    const files = new Set([`${STEAM}/planted.ts`])
    const at = `${STEAM}/a.ts`
    expect(
      findHits('const x = new PlantedSymbol()', at, planted, dirs, files)
    ).toContain('PlantedSymbol')
    expect(
      findHits("import { p } from './planted'", at, planted, dirs, files)
    ).toContain(`import of deleted ${STEAM}/planted.ts`)
    expect(
      findHits(
        "import { p } from './plantedDir/inner'",
        at,
        planted,
        dirs,
        files
      )
    ).toContain(`import of deleted ${STEAM}/plantedDir/inner`)
    expect(
      findHits(
        "jest.mock('backend/storeManagers/steam/planted')",
        'src/backend/x.ts',
        planted,
        dirs,
        files
      )
    ).toContain(`import of deleted ${STEAM}/planted.ts`)
    // An exemption holds for the file it names and for no other.
    const exempt: readonly Forbidden[] = [
      { name: 'PlantedSymbol', re: /\bPlantedSymbol\b/, except: [at] }
    ]
    expect(findHits('PlantedSymbol()', at, exempt, dirs, files)).toEqual([])
    expect(
      findHits('PlantedSymbol()', `${STEAM}/b.ts`, exempt, dirs, files)
    ).toContain('PlantedSymbol')
    // A same-named module somewhere else is not the deleted one.
    expect(
      findHits(
        "import x from './planted'",
        'src/backend/other/a.ts',
        planted,
        dirs,
        files
      )
    ).toEqual([])
    expect(
      findHits(
        '// PlantedSymbol was retired\n/* PlantedSymbol */\n/// PlantedSymbol',
        at,
        planted,
        dirs,
        files
      )
    ).toEqual([])
  })

  it('the live FORBIDDEN list can fail: each name fires on itself, and the shim names never match', () => {
    for (const { name, re } of FORBIDDEN) {
      expect({ name, hit: re.test(`await ${name}(deps)`) }).toEqual({
        name,
        hit: true
      })
    }
    // The pinned log prefix is not a use of the removed export.
    expect(
      findHits('`placeShimForGame: appId ${appId} kept it`', `${STEAM}/a.ts`)
    ).toEqual([])
    const shims =
      'steambridgePlaceShim(deps, a); steambridgeResolveLaunchExe(deps, a); resolveBridgeLaunchWorkingDir(d, id)'
    expect(findHits(shims, `${STEAM}/a.ts`)).toEqual([])
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('KEPT holds the MANIFEST.json of every golden family on disk (every family on disk, no hard-coded count)', () => {
    const families = readdirSync(join(ROOT, GOLDEN), { withFileTypes: true })
      .filter((e) => e.isDirectory())
      .map((e) => e.name)
      .sort()
    // Never lower: 44 families recorded by 95-05, 95-06, 95.1-01, 95.1-05, 95.2-01, 95.3-01, 95.3-04, 96-01, 96-03, 96-05, 96-09, 96-11, 96-20, 97-01, 97-02, 97.1 (ten) and 97.2 (five).
    assertAtOrAboveFloor('golden families', families.length, 44)
    const manifests = families.map((f) => `${GOLDEN}/${f}/MANIFEST.json`)
    expect(KEPT.filter((p) => p.endsWith('/MANIFEST.json')).sort()).toEqual(
      manifests
    )
  })

  it('anti-vacuity: the walk scanned a real tree, the shell included', () => {
    assertAtOrAboveFloor(
      'steamBridgeInstallPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    expect(scanned.some((f) => f.endsWith('depot_dispatch.rs'))).toBe(true)
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-bridge-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamBridgeInstallPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/steamBridgeInstallPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

/**
 * The crate's own source rules (the Rust shutdown contract and D-19), scanned comments stripped over
 * `gamelib-steambridge/src` only (its tests may call anything):
 *
 * - no bare process spawn: `gamelib-proc`'s `ProcSpec` is the one way to start a child (`std::process::Command` and
 *   `Command::new(`, std and tokio alike);
 * - no hand-rolled kill: `libc::kill` and `PR_SET_PDEATHSIG` (a child must outlive neither the shutdown budget nor
 *   GameLib by accident; `gamelib-proc` owns termination);
 * - no `remove_dir_all`: every removal goes through `gamelib-safety` (`check_removal`, `remove_tree`).
 */
const CRATE_FORBIDDEN: readonly Forbidden[] = [
  { name: 'std::process::Command', re: /\bstd::process::Command\b/ },
  {
    name: 'std::process import of Command',
    re: /\bstd::process::\{[^}]*\bCommand\b/
  },
  { name: 'Command::new(', re: /\bCommand::new\s*\(/ },
  { name: 'libc::kill', re: /\blibc::kill\b/ },
  { name: 'PR_SET_PDEATHSIG', re: /\bPR_SET_PDEATHSIG\b/ },
  { name: 'remove_dir_all', re: /\bremove_dir_all\b/ }
]

/**
 * 95.2-16 (T-95.2-30): the Rust twin of TS Rule I. The one install-flow call that may ask for a logon-permitted
 * shared-redist pass is `install/flow.rs`; every other `allow_logon: Some(true)` in the crate source would be a second
 * logon-allowed path. Counted comments stripped, and it must be exactly one (the test fakes that read the field back
 * spell it `.allow_logon, Some(true)`, which does not match).
 */
const ALLOW_LOGON_RE = /\ballow_logon:\s*Some\(true\)/g
const allowLogonCount = (src: string): number =>
  stripComments(src).match(ALLOW_LOGON_RE)?.length ?? 0

const crateHits = (src: string): string[] => {
  const code = stripComments(src)
  return CRATE_FORBIDDEN.filter(({ re }) => re.test(code)).map(
    ({ name }) => name
  )
}

describe('gamelib-steambridge source rules (Rust shutdown contract, D-19)', () => {
  const crateFiles: string[] = []
  walk(join(ROOT, CRATE, 'src'), crateFiles)

  it('no bare spawn, hand-rolled kill, PR_SET_PDEATHSIG or remove_dir_all in the crate source (comments stripped)', () => {
    const hits: string[] = []
    for (const f of crateFiles) {
      for (const h of crateHits(readFileSync(f, 'utf8')))
        hits.push(`${relative(ROOT, f)}: ${h}`)
    }
    expect(hits).toEqual([])
  })

  it('anti-vacuity: the crate walk read its real source, the modules the rules guard included', () => {
    // Six .rs files under src/ at 95-04 (2026-12-08): lib, ops, ports, prod, verdict, launch_exe. 95.1-19 (2026-12-09)
    // re-measured 16 (the 12 top-level files plus `redist/{mod,pure,ledger,run}.rs`) and raised the floor to it. 95.2-16
    // (2026-12-09) re-measured 22 (those 16 plus `install/{mod,ports,root,flow,finish,test_fakes}.rs`) and raised the
    // floor to it. 96.1-02 (2026-12-10) re-measured 47 (every `.rs` under `src/` after the helper, maintenance, flight and
    // `bottle/{mod,guard,session_end}.rs` modules landed) and raised the floor to it. Never lower.
    assertAtOrAboveFloor('steambridge crate src files', crateFiles.length, 47)
    for (const m of ['lib.rs', 'ops.rs', 'launch_exe.rs', 'install/flow.rs'])
      expect(crateFiles.some((f) => f.endsWith(`/src/${m}`))).toBe(true)
  })

  it('allow_logon: Some(true) appears exactly once in the crate source, in install/flow.rs (T-95.2-30)', () => {
    const where: string[] = []
    for (const f of crateFiles) {
      const n = allowLogonCount(readFileSync(f, 'utf8'))
      for (let i = 0; i < n; i++) where.push(relative(ROOT, f))
    }
    expect(where).toEqual([`${CRATE}/src/install/flow.rs`])
  })

  it('the allow_logon rule can fail: two occurrences count two, a commented one counts none, and the field read back is not a grant', () => {
    const grant = 'let a = RedistArgs { allow_logon: Some(true), ..d };'
    expect(allowLogonCount(grant)).toBe(1)
    expect(allowLogonCount(`${grant}\n${grant}`)).toBe(2)
    expect(
      allowLogonCount(
        grant.replace('allow_logon: Some(true)', 'allow_logon:Some(true)')
      )
    ).toBe(1)
    expect(allowLogonCount(`// ${grant}\n/// ${grant}\n/* ${grant} */`)).toBe(0)
    expect(
      allowLogonCount('assert_eq!(calls[0].allow_logon, Some(true));')
    ).toBe(0)
    expect(allowLogonCount('allow_logon: Some(false)')).toBe(0)
  })

  it('the crate scan can fail: each planted rule fires, the same in comments does not', () => {
    expect(crateHits('use std::process::Command;')).toContain(
      'std::process::Command'
    )
    expect(crateHits('let c = std::process::Command::new("wine");')).toEqual(
      expect.arrayContaining(['std::process::Command', 'Command::new('])
    )
    expect(crateHits('use std::process::{Child, Command};')).toContain(
      'std::process import of Command'
    )
    expect(
      crateHits('let c = tokio::process::Command::new("wine");')
    ).toContain('Command::new(')
    expect(crateHits('unsafe { libc::kill(pid, libc::SIGKILL) };')).toContain(
      'libc::kill'
    )
    expect(
      crateHits('libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);')
    ).toContain('PR_SET_PDEATHSIG')
    expect(crateHits('std::fs::remove_dir_all(&dir)?;')).toContain(
      'remove_dir_all'
    )
    expect(crateHits('use std::fs::{remove_dir_all, read};')).toContain(
      'remove_dir_all'
    )
    // Legal shapes: a ProcSpec through the proc seam.
    expect(
      crateHits(
        'let spec = ProcSpec::new("redist", bin).argv(args);\nctx.proc.run(spec)?;'
      )
    ).toEqual([])
    // The same text in comments is not code.
    expect(
      crateHits(
        '//! Never std::process::Command or Command::new( here\n/// no libc::kill, no PR_SET_PDEATHSIG\n/* remove_dir_all */'
      )
    ).toEqual([])
  })
})

/**
 * 96.1-02 (OD-1, SC2): the bottle module spawns, kills and deletes nothing itself. SC2's "same primitives" reading is
 * that the Stop and the end-of-session kill reuse the engine primitives the removal core uses: the kill, the reap, the
 * create and the delete are the engine's existing ops, reached as strings through `BridgeEngine::op`. A `ProcSpec`, a
 * `gamelib_proc` import, a `spawn_helper` call, a `ProcRunner` or a file removal written under `src/bottle/` would be a
 * second implementation of what the engine already does (RESEARCH Pitfall 6), so it turns this gate red. Scanned comments
 * stripped over `gamelib-steambridge/src/bottle` only; the crate-wide rules above still hold for it too.
 */
const BOTTLE_FORBIDDEN: readonly Forbidden[] = [
  { name: 'ProcSpec', re: /\bProcSpec\b/ },
  { name: 'gamelib_proc', re: /\bgamelib_proc\b/ },
  { name: 'spawn_helper', re: /\bspawn_helper\b/ },
  { name: 'ProcRunner', re: /\bProcRunner\b/ },
  { name: 'remove_tree', re: /\bremove_tree\b/ },
  { name: 'std::fs::remove_', re: /\bstd::fs::remove_/ },
  { name: 'fs::remove_ (after use std::fs)', re: /\bfs::remove_/ },
  {
    name: 'std::fs import of remove_',
    re: /\bstd::fs::\{[^}]*\bremove_/
  }
]

const bottleHits = (src: string): string[] => {
  const code = stripComments(src)
  return BOTTLE_FORBIDDEN.filter(({ re }) => re.test(code)).map(
    ({ name }) => name
  )
}

describe('gamelib-steambridge bottle module rules (OD-1, SC2)', () => {
  const bottleFiles: string[] = []
  walk(join(ROOT, CRATE, 'src', 'bottle'), bottleFiles)

  it('nothing under src/bottle names a spawn seam, a hand-rolled kill or a file removal (comments stripped)', () => {
    const hits: string[] = []
    for (const f of bottleFiles) {
      for (const h of bottleHits(readFileSync(f, 'utf8')))
        hits.push(`${relative(ROOT, f)}: ${h}`)
    }
    expect(hits).toEqual([])
  })

  it('anti-vacuity: the bottle walk read at least 3 files, the guard and the one session end among them', () => {
    // 96.1-02 (2026-12-10): `bottle/{mod,guard,session_end}.rs`, three files. Never lower.
    assertAtOrAboveFloor('steambridge bottle src files', bottleFiles.length, 3)
    for (const m of ['mod.rs', 'guard.rs', 'session_end.rs'])
      expect(bottleFiles.some((f) => f.endsWith(`/src/bottle/${m}`))).toBe(true)
  })

  it('the bottle scan can fail: each planted token fires in code, the same in a comment does not', () => {
    const planted: ReadonlyArray<readonly [string, string]> = [
      ['ProcSpec', 'let spec = ProcSpec::new("wineserver", bin);'],
      ['gamelib_proc', 'use gamelib_proc::SpawnClass;'],
      ['spawn_helper', 'let child = spawn_helper(spec)?;'],
      ['ProcRunner', 'fn run(r: &dyn ProcRunner) {}'],
      ['remove_tree', 'remove_tree(&dir)?;'],
      ['std::fs::remove_', 'std::fs::remove_dir(&dir)?;'],
      ['fs::remove_ (after use std::fs)', 'fs::remove_file(&marker)?;'],
      ['std::fs import of remove_', 'use std::fs::{read, remove_file};']
    ]
    for (const [name, code] of planted) {
      expect(bottleHits(code)).toContain(name)
      expect(bottleHits(`// ${code}\n/// ${code}\n//! ${code}`)).toEqual([])
      expect(bottleHits(`/* ${code} */`)).toEqual([])
    }
    // Legal shapes: an engine string op, and a guard that reads no file.
    expect(
      bottleHits(
        'engine.op("engine_bottle_kill_wineserver", json!({ "bottleName": name }))'
      )
    ).toEqual([])
    expect(bottleHits('let dir = bottle_dir(home, &name);')).toEqual([])
  })
})
