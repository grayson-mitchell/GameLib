/**
 * The Phase 89 survivor schedule (89-15, D-01, D-27, D-30): the Steam library's state is Rust's, and the TS that
 * stays is the read-only mirror, the listeners that feed it and the join tables and poll controls whose callers are
 * later-phase TS. This test lists every survivor with the phase that deletes it, so a survivor cannot exist
 * unscheduled and cannot outlive its row. It is the engineWine schedule's shape (`engineWineShimSchedule.test.ts`, 87-03),
 * extended by each later Phase 89 plan in the commit that creates the survivor.
 *
 * Shapes:
 * - shim / resolver: one returned typed `requestRustInvoke(RUST_STEAMLIB_*)` call (the 86 shape rule).
 * - apply-shim (89-16): an exported async function in `mirror/libraryShims.ts` that makes exactly one call to the
 *   file's `callAndApply`, naming exactly one `RUST_STEAMLIB_*` channel (the row's `channel`); `callAndApply` itself
 *   holds exactly one `requestRustInvoke` and one `applyReply`, the apply after the await, so each shim sends one call
 *   and applies one reply before it resolves (D-02). 89-17 and 89-19 add their shims as rows of this shape. A row can
 *   name another helper (`helper`): `callAndApplyFrame` applies a frame, and `callAndApplyFlag` (89-18, in
 *   `mirror/sessionShims.ts`) applies a per-app flag with `applyBridgeFailedReply`, and `callAndApplyMacArch` (89-19) is
 *   `callAndApply` for the channel whose `check` op answers a boolean.
 * - push-shim (89-18): an exported async function in `mirror/sessionShims.ts` that makes exactly one `requestRustInvoke`
 *   call, naming exactly one `RUST_STEAMLIB_*` channel (the row's `channel`), and applies no reply: the owner's flag is
 *   read by the install poll, so there is nothing the mirror holds to update.
 * - view: the write-through mirror of Rust's state, pinned to Rust by a `vectors` test that imports it.
 * - listener: a `register*` helper that installs a shell-frame listener.
 * - survivor: TS that stays only because a later phase's TS calls it (D-30): an export, or a member of an exported
 *   interface (`member: true`), whose file and name must exist.
 *
 * `deletedBy` is the phase that deletes the row: an integer in 90..99, or an inserted decimal phase the roadmap
 * declares (90.1, 90.2 and others; read from the `### Phase N.M:` headings of `.planning/ROADMAP.md`), or (90.2-14,
 * ruling 7) an integer phase above 99 the roadmap declares with a `### Phase N:` heading (101).
 *
 * Amended 2026-12-04 (Phase 90.2, 90.2-14, D-07): every row dated 90.2 was re-checked against its importers by a raw
 * pass (comments intact) beside `findImporters`. Rows whose callers all die in 90.2 stay 90.2; the others take their
 * last surviving caller's phase, named in the row comment (census table in `90.2-14-SUMMARY.md`, 82-STATE-OWNERSHIP.md
 * amended in the same commit).
 *
 * Re-scheduled 2026-12-02 (90-03, 90-CONTEXT D-07): each row carries the phase that ports its LAST TS caller, not the
 * 90 the Phase 89 plans guessed. `steamlibApplyRefresh` was the one 90 (its one caller, `rustRefresh.ts`, was deleted in
 * 90-18 and the Rust Refresh calls the owner itself, so its row went with it). The rest are 90.1 (depot, install, update and resume callers), 90.2 (games, launch, adoption, Mac arch and
 * the boot reconcile), 95 (bridge install and update callers), 96 (bridge launch) and 97 (the view's bridge readers,
 * D-04). Where the census (`findImporters` over each row's `usedBy` and importers) differed from the planning table, the
 * row's comment says so.
 *
 * Re-scheduled 2026-12-03 (90.1-03, D-07): the 90.1 census (`findImporters` over every file 90.1 deletes, 90.1-03-SUMMARY)
 * moved the two rows whose callers outlive 90.1: `steamlibUninstallObserve` to 96 (`pollUninstallOnce`'s surviving callers)
 * and the update-state invalidate shim to 95 (deleted in 95.3-18 after its last caller went in 95.3-17). The other 90.1 rows keep 90.1: every caller is deleted or
 * ported in 90.1.
 *
 * Discovery, in both directions against the rows (by file and name): every exported value binding under
 * `src/backend/storeManagers/steam/mirror/`, and every function holding a `requestRustInvoke(RUST_STEAMLIB_*` call
 * outside that directory. A `register*` helper is covered by a row in the same file naming it in `wiring`; the boot pull
 * and its bound are covered by `companions`. Survivor rows outside that directory are checked by file and name instead.
 * The planted fixtures keep each detector proven rather than vacuous (82 D-05).
 *
 * Floor: the walk reads the non-test .ts/.tsx files under src/backend, as the engineWine schedule's does (611 when
 * measured at 86-05); the floor sits under that so later deletions cannot trip it. Never lower it.
 *
 * 96-26 (2026-12-10): rows still scheduled for 96 moved to 96.4, the 96 family's final-deletion sub-phase
 * (D-05), as an upper bound; 96.1 to 96.3 pull a row forward when they delete it (the ROADMAP split rule).
 *
 * 96.4-04 (2026-12-12): the remaining 96.4 rows re-dated by last caller (D-964-01): the three session-mirror shims 97
 * (the launch head's session state), `bridgeLaunchesInFlight` 98 (its maintenance-driver caller); no row is dated 96.4.
 *
 * 97.3 review CR-61: `bridgeLaunchesInFlight` is deleted with its last reader; the maintenance driver asks Rust whether a
 * launch head is in flight.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  checkShimShape,
  findExportedValues,
  findImporters,
  findRustCalls,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { ShimRow, StrippedFile } from 'backend/testUtils/infoPortGate'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { dirname, join } from 'path'
import * as ts from 'typescript'

// 97.3-14: 400 -> 390; the DRM / overlay / bridge-runtime closure left the walk reading 393 files (anti-vacuity only).
// 97.3-16: 390 -> 389 (engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests are deleted; measured 389).
// 92.3-18: 389 -> 384. The plan deleted 11 files this walk counts (nile games, library, user, setup, constants, windowsPostInstall; umuGameId;
// runnerLaunchArgv; nileOracle harness, launchRig, scriptedRunner), so the walk reads 395 - 11 = 384; lowered by 5, under the 11 deleted.
// 92.3-19: 384 -> 375. The plan deleted 9 files this walk counts (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts`), so the walk reads 375.
// 92.3-20 (2026-12-17): 375 -> 367. The plan deleted 8 files this walk counts (launchAdapters, knownFixLaunchReply, launchrust/builders and
// prepare, info/recentGames, the gog, humble and legendary config stores, among them); measured 367.
// 367 -> 358 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 358.
// 358 -> 354 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 354.
// 354 -> 351 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 351.
// 351 -> 350 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted (98-04's onlineMonitorOracle/harness.ts added one first, so the walk read 352); measured 350.
// 350 -> 348 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted (the dead dev cookie-sweep channel and the three page URLs that moved to Rust); measured 348.
// 348 -> 346 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 346.
// 346 -> 345 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted (the `dialogDisplayed` ack table left with the Rust handler); measured 345.
// 345 -> 343 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 343.
// 343 -> 341 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke) and the oracle `testUtils/filesOracle/harness.ts` added; measured 341.
// 341 -> 340 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 340.
// 340 -> 339 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 339.
// 339 -> 338 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels) and the oracle `testUtils/gameDetailsOracle/harness.ts` added; measured 338.
// 338 -> 337 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native; the goldens stay in the gamelib-app crate); measured 337.
// 337 -> 336 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 336.
// 336 -> 332 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 332.
// 332 -> 329 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 329.
// 329 -> 328 at 98.1-14 (2026-12-19): `testUtils/wineFactsOracle/harness.ts` is deleted with the recorder's last cases (`callTool` is native); measured 328.
// 328 -> 324 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 324.
// 324 -> 322 at 98.1-15 (2026-12-19): `testUtils/shortcutInputsOracle/harness.ts` and `sidecar/shortcutsResolvers.ts` deleted (the six shortcut channels are native); measured 322.
// 98.2-01 (2026-12-19): 322 -> 321, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 321.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 318 -> 316; `launchrust/launchUtils.ts` and `humbleshortcuts/shortcuts.ts` are deleted.
// 98.2-16 (2026-12-20): 316 -> 314, `refreshShim.ts` and `humbleOwnership.ts` are deleted with the TS refresh; measured 314.
const BACKEND_FILES_FLOOR = 314
const MIRROR_DIR = 'src/backend/storeManagers/steam/mirror'
/** Directories whose exported values and typed Rust calls are discovered as schedule rows. */
const SHIM_DIRS = [MIRROR_DIR] as const
const CHANNEL_PREFIXES = ['RUST_STEAMLIB_'] as const

type Shape =
  | ShimRow['shape']
  | 'listener'
  | 'survivor'
  | 'apply-shim'
  | 'push-shim'

interface ScheduleRow extends Omit<ShimRow, 'shape'> {
  shape: Shape
  /** The exported name (a function, or a const or class for a view); for a member survivor, the member's name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  /** Shims, resolvers and apply-shims: the `RUST_STEAMLIB_*` constant its one typed call sends. */
  channel?: string
  /** `register*` helpers in `file` that only install this row's listeners; covered by being named here. */
  wiring?: readonly string[]
  /** Other exports of `file` that belong to this row (the boot pull and its bound, the stop beside a start). */
  companions?: readonly string[]
  /** A survivor that is a member of an exported interface, not an export of its own. */
  member?: boolean
  /** Why it survives, for a survivor (D-30). */
  why?: string
  /** Repo-relative non-test files that import `file`, when the row pins them. */
  callers?: readonly string[]
  /** Apply-shims and push-shims: the repo-relative non-test files (other than `file`) that call this export by name, exactly. */
  usedBy?: readonly string[]
  /** Apply-shims: the file's helper the one call goes through. `callAndApply` (an `{ rev, entry }` op) by default. */
  helper?:
    | 'callAndApply'
    | 'callAndApplyFrame'
    | 'callAndApplyFlag'
    | 'callAndApplyMacArch'
  /** The phase that deletes this row: an integer in 90..99, or an inserted decimal or later integer phase the roadmap declares. */
  deletedBy: number
}

const SESSION_FILE = 'src/backend/storeManagers/steam/gameSessionState.ts'
const LIBRARY_SHIMS = `${MIRROR_DIR}/libraryShims.ts`
const SESSION_SHIMS = `${MIRROR_DIR}/sessionShims.ts`
const UPDATE_SHIMS = `${MIRROR_DIR}/updateShims.ts`
const D30 =
  'D-30/D-07: survives because its callers are later-phase TS, which ports them and then deletes it'

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file, name, shape and
 * `deletedBy`; shims and resolvers a channel; views a vectors test.
 */
const SCHEDULE: readonly ScheduleRow[] = [
  // 89-15 (D-01, D-02): the sidecar's read-only mirror of Rust's Steam library owner. The sync readers
  // (`SteamGame.getGameInfo()` and the rest) read it; `registerSteamLibraryMirror` installs the one
  // `steamLibraryChanged` listener and `hydrateSteamLibraryMirror` is the bounded boot pull. 90-03 (D-07, D-04): games.ts and
  // state.ts (90.2) move to Rust, but the bridge modules read the library through
  // `SteamGameHandle` until the bridge slices end (the wait notice was deleted in 96-24 and is Rust's; `bottledSteam.ts`
  // was deleted in 96.3-16), so the view is deleted in 97, not 90.
  {
    name: 'SteamLibraryMirror',
    file: `${MIRROR_DIR}/SteamLibraryMirror.ts`,
    shape: 'view',
    vectors: `${MIRROR_DIR}/__tests__/SteamLibraryMirror.test.ts`,
    wiring: ['registerSteamLibraryMirror'],
    companions: ['hydrateSteamLibraryMirror', 'STEAM_LIBRARY_PULL_BOUND_MS'],
    callers: [
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/sidecar/handlers.ts',
      'src/backend/storeManagers/steam/state.ts'
    ],
    // 97.3-16 (D-03): 97 -> 98. The bridge modules no longer read the mirror; the importer pass finds `sidecar/bootstrap.ts`, `sidecar/handlers.ts` and
    // `steam/state.ts`, the boot wiring and the router layer 98 cuts over.
    // 98-03 (2026-12-18): 98 -> 98.5: a mirror whose readers are the boot wiring (`sidecar/bootstrap.ts`, `sidecar/handlers.ts`) and `steam/state.ts`; mirrors and the wiring that feeds them are 98.5
    deletedBy: 98.5
  },
  // 89-15 (D-27): the two ack-less shell frames for the state that stays TS-side (the adoption page status and the i386
  // recovery prompt). Each listener is deleted with the TS it feeds: 90.2 for both (90-03, D-07: `adoptionStatus.ts` and
  // `adoptionWatch.ts` for the adoption status, `promptI386Recovery` in `library/macArch.ts` for the verdict).

  // 90.2-14 (H7, D-07): the Mac arch verdict listener 90.2 -> 96. Its consumer, promptI386Recovery in library/macArch.ts,
  // re-enters install (forceUninstall then install) once the router owns install, and the reinstall can route to the
  // bottle (96), so the listener lives with the bottle install. The adoption state listener stays 90.2: its consumers
  // (adoptionStatus.ts, adoptionWatch.ts) die and 90.2-25 retires the frame: Rust's steamlaunch slice handles the reading in
  // process (`adoption::on_adoption_state`), and the listener and its row are deleted.
  {
    name: 'registerSteamMacArchVerdictListener',
    file: `${MIRROR_DIR}/oneWayFrames.ts`,
    shape: 'listener',
    callers: ['src/backend/sidecar/handlers.ts'],
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The bottled install is Rust's since 96.3-13, so "lives with the bottle install" no
    // longer holds. The importer pass finds the boot registration (handlers.ts:406) and its consumer `promptI386Recovery`
    // (library/macArch.ts:110, called only from oneWayFrames.ts:41), which reinstalls through `new SteamRouterGame(..)`
    // (forceUninstall then install): the router, cut over in 98, is the last caller.
    // 98-03 (2026-12-18): 98 -> 98.3: its consumer `promptI386Recovery` is the 32-bit reinstall prompt chain (`library/macArch.ts`), 98.3
    deletedBy: 98.3
  },
  // 89-16 (D-01, D-02, D-10): the install and resume field groups' TS writers are typed async shims over the owner. Each
  // sends one call and applies the `{ rev, entry }` reply to the mirror before it resolves. 90-03 (D-07): each is deleted
  // in the phase that ports its last TS caller (resume 90.1, install clear 90.2 `games.ts`, bridge installed (deleted 95.2-16, the Rust
  // install op flips it in process), bridge uninstalled 95 `bridgeInstallState.ts`, uninstall observe 96, below).
  // 90.1-26 (2026-12-04): `steamlibResume` is deleted with its last caller, `library/resumeBreadcrumbs.ts` (the resume
  // breadcrumb is gamelib-steaminstall's, which calls the owner in-process), as 90.1-03 scheduled.
  {
    name: 'steamlibInstallClear',
    file: LIBRARY_SHIMS,
    shape: 'apply-shim',
    channel: 'RUST_STEAMLIB_INSTALL_CLEAR',
    usedBy: ['src/backend/storeManagers/steam/router/steamRouter.ts'],
    // 90.2-14 (ruling 4, D-07): 90.2 -> 98. games.ts dies in 90.2, but the router's non-routed forceUninstall member calls
    // it (90.2-24, "steamlibInstallClear and its log"), and ruling 4 schedules those members for 98.
    // 98-03 (2026-12-18): 98 -> 98.3: called by the router's forceUninstall member, whose last caller is `library/macArch.ts` (the 32-bit reinstall, 98.3; `launchrust/runner.ts` is 98.2)
    deletedBy: 98.3
  },
  {
    name: 'steamlibUninstallObserve',
    file: LIBRARY_SHIMS,
    shape: 'apply-shim',
    channel: 'RUST_STEAMLIB_UNINSTALL_OBSERVE',
    usedBy: ['src/backend/storeManagers/steam/library/uninstallPolling.ts'],
    // 90.1-03 (D-07): 90.1 -> 96. Its caller is `pollUninstallOnce` (uninstallPolling.ts), which outlives 90.1: after
    // `gameInstall.ts`, `gameUninstall.ts` and `removeAllCopies.ts` go, it is called by the install route shell (90.2),
    // the bridge uninstall half (95) and the bottle uninstall half and relocated remove-all sweep (`uninstallBottle.ts`,
    // 96), which is last.
    //
    // 96.3-18 (D-03, D-06): 96.4 -> 98. The importer pass finds one caller, `pollUninstallOnce` (uninstallPolling.ts:41), and
    // its one non-test importer is bottleInstallRoute.ts:162 (`removeDemotedNativeOrphan`, the router's install member's
    // pre-step): `uninstallBottle.ts` and the install route shell are gone (96.3-17, 90.2), so the router (98) is the last
    // caller.
    // 98-03 (2026-12-18): 98 -> 98.3: `pollUninstallOnce` is called by `removeDemotedNativeOrphan` in `bottleInstallRoute.ts`, the bridge install route, 98.3
    deletedBy: 98.3
  },
  // 89-17 (D-10, D-13): the last library writers outside the Mac arch group. The enrichment hands the owner what Rust
  // assembled and it merges by field group; the reconcile is the boot, focus, after-Refresh and restore-local
  // install-state diff, and answers entries applied as one frame (`callAndApplyFrame`). 90-03 (D-07): the enrichment is
  // 90.2 (`gameMetadata.ts`; 90.2-25 deleted it with its one caller, the Rust enrichment applies in process) and the
  // reconcile is 90.2 (`library/index.ts` and `installReconcile.ts`). 90-18: the Refresh
  // apply shim (`steamlibApplyRefresh`) and the `rustRefresh.ts` leg of the reconcile are gone; the Rust Refresh calls the
  // owner itself.

  {
    name: 'steamlibReconcile',
    file: LIBRARY_SHIMS,
    shape: 'apply-shim',
    helper: 'callAndApplyFrame',
    channel: 'RUST_STEAMLIB_RECONCILE',
    usedBy: [
      'src/backend/storeManagers/steam/library/index.ts',
      'src/backend/storeManagers/steam/library/installReconcile.ts'
    ],
    // 90.2-14 (H7, ruling 7, D-07): 90.2 -> 101. Both callers survive 90.2: library/index.ts (the LibraryManager's boot
    // reconcile, 98) and installReconcile.ts, whose refreshInstallState is also moveNative.ts's reconcile collaborator
    // (after a Move) and so lives to Phase 101. H7 proposed 98 from the manager alone; the raw census found moveNative.ts.
    deletedBy: 101
  },
  // 89-18 (D-26, D-02, D-03 group 2): the session flags. The native install's run tokens are pushed to the owner, which
  // holds the in-flight flag the install poll reads (`StateSink::native_in_flight`); `steamlibSessionNative` applies no
  // reply. `bridgeFailedThisSession` is the owner's set: the awaited call applies the app's flag to the mirror, and the
  // readers (`gameEligibility.ts`, `gameLaunch.ts`) read `mirror.bridgeFailedHas`. 90-03 (D-07): `steamlibBridgeFailed` is
  // 96 (the bridge launch sets the flag). CENSUS DIFFERENCE from the planning table (90.2): `steamlibSessionNative` is
  // called from `TokenedInFlightMap` (gameSessionState.ts), whose `set` and `delete` the bridge install and, until 95.3-16 and
  // 95.3-17 deleted them, `verifyBridge.ts` and `updateBridge.ts` also reach directly, so its last TS caller is the bridge install slice, 95.
  {
    name: 'steamlibSessionNative',
    file: SESSION_SHIMS,
    shape: 'push-shim',
    channel: 'RUST_STEAMLIB_SESSION_NATIVE',
    usedBy: [SESSION_FILE],
    // 95-04 (D-06): 95 -> 101, differing from the 98 the plan's table gave. The raw importer pass finds gameSessionState.ts the one caller (TokenedInFlightMap.set and delete push to the owner), and that class is the member nativeInstallsInFlight's, which libraryShims.ts's reconcile helper (steamlibReconcile, 101) still reads; it outlives the 95 family, so the shim waits with it.
    deletedBy: 101
  },
  {
    name: 'steamlibBridgeFailed',
    file: SESSION_SHIMS,
    shape: 'apply-shim',
    helper: 'callAndApplyFlag',
    channel: 'RUST_STEAMLIB_BRIDGE_FAILED',
    usedBy: [SESSION_FILE],
    // 96.4-04 (D-03, D-964-01): 96.4 -> 97. The importer pass finds gameSessionState.ts (its sync into the session mirror)
    // and mirror/sessionShims.ts, both in the launch head's session state; the launch head (97) is the last caller.
    // 97.3-16 (D-03): 97 -> 98. gameSessionState.ts's `markBridgeFailedThisSession` is called by `bridgeInstallDriver.ts` (98).
    // 98-03 (2026-12-18): 98 -> 98.3: `markBridgeFailedThisSession` is called by `bridgeInstallDriver.ts`, 98.3
    deletedBy: 98.3
  },
  // 89-19 (D-03 group 3, D-24, D-31): the update-state cache is the owner's. `detectSteamUpdates` keeps the ACF read, the
  // one batched PICS call and the Steam-process probe, asks the owner which apps the call must name
  // (`steamlibUpdateNeedsPics`, a read: nothing to apply) and sends one observation per app per pass
  // (`steamlibUpdateObserve`); invalidation and the size estimate are shims too. Each answers `{ rev, appId, state }`, applied
  // to the mirror (by an update-state apply helper, deleted in 95.3-18), which `getLastKnownSteamUpdateState` and the badge's unchanged pull read. 90-03
  // (D-07): their one caller `updateDetection.ts` ports in 90.1 (`update*.ts`). 90.1-03 (D-07): needs-PICS, observe and
  // set-estimate keep 90.1 (detection and the estimate move into Rust, which calls the owner in-process); invalidate is 95.
  // 90.1-26 (2026-12-04): needs-PICS, observe and set-estimate are deleted with `updateDetection.ts`, their one caller,
  // as 90.1-03 scheduled.
  // 2026-12-10 (95.3-18): the `steamlibUpdateInvalidate` row is deleted with its shim and the reply-applying helper it
  // alone used. `updateBridge.ts`, its last caller, went in 95.3-17 (Rust invalidates the update state itself); the channel
  // retired in 95.3-20.
  // 90.1-23 (S6): the mirror read relocated verbatim from `updateDetection.ts` (deleted in 90.1-26).
  // Its callers were `updateBridge.ts` (bridge update; deleted in 95.3-17) and `autoUpdateAttempts.ts` (S4, read by
  // `library/index.ts`, 98), so it is deleted with the last one (D-07): 98, not the 95 the plan named for the bridge caller.
  {
    name: 'getLastKnownSteamUpdateState',
    file: UPDATE_SHIMS,
    shape: 'survivor',
    why: 'a mirror read of the update state Rust holds; the auto-update marker (98) reads it',
    // 98-03 (2026-12-18): 98 -> 98.3: read by `autoUpdateAttempts.ts`, whose callers are `bridgeMaintenanceDriver.ts` and `downloadHandOff.ts` (98.3) and the library's auto-update check (98.2)
    deletedBy: 98.3
  },
  // 89-19 (D-04, D-28): the Mac arch group. `check` answers whether the Mach-O probe is needed, `verdict` and `seedKnownFix`
  // answer the entry they left (`callAndApplyMacArch`, an `applyReply`). Rust sends the `steamMacArchVerdict` frame the i386
  // prompt starts from (the listener, 89-15), so `verifyMacArchGroundTruth` never prompts. 90-03 (D-07): its callers
  // `library/macArch.ts` and `macArchKnownFix.ts` are 90.2.
  {
    name: 'steamlibMacArch',
    file: LIBRARY_SHIMS,
    shape: 'apply-shim',
    helper: 'callAndApplyMacArch',
    channel: 'RUST_STEAMLIB_MAC_ARCH',
    usedBy: [
      'src/backend/storeManagers/steam/library/macArch.ts',
      'src/backend/storeManagers/steam/macArchKnownFix.ts'
    ],
    // 90.2-14 (H7, D-07): 90.2 -> 96, with registerSteamMacArchVerdictListener. library/macArch.ts is the listener's
    // consumer (96), and macArchKnownFix.ts is imported by the dying gameEligibility.ts and gameMetadata.ts and by
    // oneWayFrames.ts (the listener, 96).
    // 96.3-18 (D-03, D-06): 96.4 -> 98, with registerSteamMacArchVerdictListener. The importer pass finds macArch.ts (whose
    // `promptI386Recovery` reinstalls through the router, and whose `verifyMacArchGroundTruth` installReconcile.ts calls) and
    // macArchKnownFix.ts (router/memberReads.ts, a 98 row's file) as the callers: the router (98) is the last.
    // 98-03 (2026-12-18): 98 -> 98.3: callers `library/macArch.ts` (the 32-bit reinstall prompts) and `macArchKnownFix.ts`, 98.3
    deletedBy: 98.3
  },
  // The per-session join tables (D-05): which installs and launches are in flight in this process. Rust holds the
  // owner's own flags; these join the TS install and launch flows to them until their TS moves. 90-03 (D-07): CENSUS
  // DIFFERENCE from the planning table (90.1): `nativeInstallsInFlight` is also read and written by `games.ts` and
  // `updateLaunchPrompt.ts` (90.2) and joined directly by `updateBridge.ts` (bridge; deleted in 95.3-17, as `verifyBridge.ts` was in 95.3-16), so it
  // is deleted in 95; the 90.1 install files (`gameInstallDepot.ts`, `cancelDelete.ts`, `resumeBreadcrumbs.ts`) leave first.
  {
    name: 'nativeInstallsInFlight',
    file: SESSION_FILE,
    shape: 'survivor',
    member: true,
    why: 'the native install in flight, joined to the Rust session flag (89-18); the TS install flow holds its promise',
    // 95-04 (D-06): 95 -> 101, differing from the 98 the plan's table gave. The raw importer pass finds live readers past 98: libraryShims.ts's reconcileCalls (steamlibReconcile, 101) reads .keys(), beside refreshShim.ts (98), installFlight.ts and bridgeLaunchUpdateGate.ts (96); never retire early.
    deletedBy: 101
  },
  // D-30/D-07: the poll controls. The polls run in Rust; these start, stop and read them for callers that are later-phase TS.
  // `startInstallPolling`: census of the export is 90.1 (`gameInstall`, `gameInstallDepot`, `updateNative`, `resume`), but
  // its file also serves `games.ts` (`cancelDelegatedInstall`, 90.2) and `gamedetails/dispatch.ts`
  // (`isDelegatedInstallPolling`, porting phase not known), so the higher candidate, 90.2, is kept. `startUninstallPolling`
  // is called only by `gameUninstall.ts` (90.1). `readRunningAppId` is called by 90.1 files (`gameUninstall`, `updateNative`,
  // `validateNative`, `nativeDelete`, `moveNative`) and 90.2 files (`steamLaunchedDeps`, `steamLaunchWatch`,
  // `adoptionStatus`, `runningFromFolder`, `macSteamAdoption`): 90.2. `invokeSteamPoll` is imported by
  // `bridgeInstallDriver.ts` (bridge install, 95; named `gameInstallBridge.ts` before 95.2-14), so it stays to 95.
  // 90.1-03 (D-07): `startUninstallPolling` keeps 90.1: its one caller `gameUninstall.ts` is deleted in 90.1, and the
  // `steam://uninstall` delegate that called it is ported to Rust (90.1-08), so 90.1-24 retires the export. `readRunningAppId`
  // keeps 90.2: `moveNative.ts`, its one caller outside 90.1 and 90.2 lists, is imported only by `gameMaintenance.ts`, which
  // only `games.ts` (90.2) imports.
  // 90.1-24 (2026-12-04): `startUninstallPolling` (and its companion `stopUninstallPolling`) is deleted with its last
  // caller, `gameUninstall.ts`, and its row with it: the one way this schedule's row count legitimately falls.
  // 90.2-14 (H7, D-07): `startInstallPolling` is split from `isDelegatedInstallPolling`. The start's one caller left is
  // installRouteShell.ts (the downloadmanager mentions are comments), which dies in 90.2, so it stays 90.2;
  // `isDelegatedInstallPolling`, same file, is called by the cross-store dispatcher gamedetails/dispatch.ts (kill()),
  // which ports with the shell cutover (98), so it is its own row at 98 and the file outlives 90.2. 90.2-25 deleted
  // `startInstallPolling` with installRouteShell.ts, and its row.
  // `readRunningAppId` 90.2 -> 101 (ruling 7): moveNative.ts (Phase 101) reads it; its other callers die in 90.2.

  {
    name: 'isDelegatedInstallPolling',
    file: 'src/backend/storeManagers/steam/library/installPolling.ts',
    shape: 'survivor',
    why: D30,
    // 98-03 (2026-12-18): 98 -> 98.3: called by `gamedetails/dispatch.ts` kill(), and kill is the Steam Stop channel (D-13), 98.3
    deletedBy: 98.3
  },
  {
    name: 'readRunningAppId',
    file: 'src/backend/storeManagers/steam/library/runningPoll.ts',
    shape: 'survivor',
    why: D30,
    deletedBy: 101
  },
  {
    name: 'invokeSteamPoll',
    file: 'src/backend/storeManagers/steam/pollRust/rustSteamPoll.ts',
    shape: 'survivor',
    why: D30,
    // 95-04 (D-06): 95 -> 101. The raw importer pass finds live callers in library/runningPoll.ts (readRunningAppId, 101) and installReconcile.ts (steamlibReconcile, 101), beside installPolling.ts (98) and macArch.ts (96); gameInstallBridge.ts is the only 95-family caller.
    deletedBy: 101
  }
  // 94-30: the `steamLibraryGames` row (89-20, A10: Humble's Steam ownership gate read the library mirror through an injected
  // reader in src/backend/humble/library.ts) is deleted with that file; the gate is Rust's.
]

const key = (file: string, name: string): string => `${file}#${name}`

/** True for a file under a shim directory. */
const inShimDir = (path: string): boolean =>
  SHIM_DIRS.some((dir) => path.startsWith(`${dir}/`))

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (inShimDir(f.path) && /\.tsx?$/.test(f.path)) {
      for (const name of findExportedValues(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const call of findRustCalls(
    files.filter((f) => !inShimDir(f.path)),
    CHANNEL_PREFIXES
  )) {
    found.add(key(call.path, call.fn))
  }
  return [...found].sort()
}

/** `file#name` the in-scope rows cover: a row's own name, its wiring and its companions. Survivor rows outside are not in it. */
function scheduledKeys(schedule: readonly ScheduleRow[]): string[] {
  const keys = new Set<string>()
  for (const row of schedule) {
    if (row.shape === 'survivor' && !inShimDir(row.file)) continue
    keys.add(key(row.file, row.name))
    for (const w of row.wiring ?? []) keys.add(key(row.file, w))
    for (const c of row.companions ?? []) keys.add(key(row.file, c))
  }
  return [...keys].sort()
}

/** Both directions of the set-equality check. */
function diff(
  discovered: readonly string[],
  scheduled: readonly string[]
): { unscheduled: string[]; orphaned: string[] } {
  return {
    unscheduled: discovered.filter((k) => !scheduled.includes(k)),
    orphaned: scheduled.filter((k) => !discovered.includes(k))
  }
}

/** Why `row.wiring` is not valid: each entry must be a `register*` name the file exports. */
function wiringProblems(row: ScheduleRow, source: string): string[] {
  const exported = findExportedValues(row.file, source)
  const problems: string[] = []
  for (const w of row.wiring ?? []) {
    if (!/^register[A-Z0-9]/.test(w)) {
      problems.push(`${row.name}: wiring '${w}' is not a register* helper`)
    } else if (!exported.includes(w)) {
      problems.push(`${row.name}: wiring '${w}' is not exported by ${row.file}`)
    }
  }
  return problems
}

/** Why a row's file, name or companions do not exist: an export, or (for a member) a word in the file's code. */
function existenceProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (${row.shape})`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const source = readFileSync(filePath, 'utf8')
  const exported = findExportedValues(row.file, source)
  const problems: string[] = []
  if (row.member) {
    if (!new RegExp(`\\b${row.name}\\b`).test(source)) {
      problems.push(`${label}: ${row.file} does not name member '${row.name}'`)
    }
  } else if (!exported.includes(row.name)) {
    problems.push(`${label}: ${row.file} does not export '${row.name}'`)
  }
  for (const c of row.companions ?? []) {
    if (!exported.includes(c)) {
      problems.push(`${label}: ${row.file} does not export companion '${c}'`)
    }
  }
  return problems
}

/** Why a view row is not pinned to Rust: it names a vectors test that exists and imports the file. */
function viewProblems(row: ScheduleRow, base: string = REPO_ROOT): string[] {
  const label = `${row.name} (${row.shape})`
  if (row.vectors === undefined || row.vectors === '') {
    return [`${label}: no vectors test names how it is pinned to Rust`]
  }
  const vectorsPath = join(base, row.vectors)
  if (!existsSync(vectorsPath)) {
    return [`${label}: vectors test ${row.vectors} does not exist`]
  }
  const raw = readFileSync(vectorsPath, 'utf8')
  const asFile: StrippedFile = { path: row.vectors, raw, code: raw }
  return findImporters([asFile], row.file).length === 0
    ? [`${label}: vectors test ${row.vectors} does not import ${row.file}`]
    : []
}

const ROADMAP_FILE = '.planning/ROADMAP.md'

/**
 * The legal `deletedBy` values: the integers 90..99, every inserted decimal phase the roadmap declares with a
 * `### Phase N.M:` heading whose N lies in 90..99, and (90.2-14, ruling 7) every integer phase above 99 the roadmap
 * declares with a `### Phase N:` heading. A missing roadmap contributes no decimal and no later phase.
 */
function allowedDeletedBy(roadmap: string): ReadonlySet<number> {
  const allowed = new Set<number>()
  for (let n = 90; n <= 99; n++) allowed.add(n)
  for (const m of roadmap.matchAll(/^### Phase (\d+)\.(\d+):/gm)) {
    const major = Number(m[1])
    if (major >= 90 && major <= 99) allowed.add(Number(`${m[1]}.${m[2]}`))
  }
  for (const m of roadmap.matchAll(/^### Phase (\d+):/gm)) {
    const phase = Number(m[1])
    if (phase > 99) allowed.add(phase)
  }
  return allowed
}

const ROADMAP_TEXT = existsSync(join(REPO_ROOT, ROADMAP_FILE))
  ? readFileSync(join(REPO_ROOT, ROADMAP_FILE), 'utf8')
  : ''
const ALLOWED_DELETED_BY = allowedDeletedBy(ROADMAP_TEXT)

/**
 * Why a row's `deletedBy` is not a phase in 90..99 (an integer, or a decimal the roadmap declares) or a later integer
 * phase the roadmap declares.
 */
function deletedByProblems(
  schedule: readonly ScheduleRow[],
  allowed: ReadonlySet<number> = ALLOWED_DELETED_BY
): string[] {
  return schedule
    .filter((r) => !allowed.has(r.deletedBy))
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not a phase in 90..99 or a roadmap-declared phase above 99`
    )
}

const isShimShape = (
  row: ScheduleRow
): row is ScheduleRow & { shape: 'shim' | 'resolver' } =>
  row.shape === 'shim' || row.shape === 'resolver'

/** The top-level function declaration called `name`, or undefined. */
function topLevelFunction(
  sf: ts.SourceFile,
  name: string
): ts.FunctionDeclaration | undefined {
  return sf.statements.find(
    (st): st is ts.FunctionDeclaration =>
      ts.isFunctionDeclaration(st) && st.name?.text === name
  )
}

/** Every node under `root` for which `pick` returns a value. */
function collect<T>(root: ts.Node, pick: (n: ts.Node) => T | undefined): T[] {
  const out: T[] = []
  const visit = (n: ts.Node): void => {
    const hit = pick(n)
    if (hit !== undefined) out.push(hit)
    ts.forEachChild(n, visit)
  }
  visit(root)
  return out
}

/** The names of calls under `root`: `f(` gives `f`, `a.b(` gives `b`. */
const calleeNames = (root: ts.Node): string[] =>
  collect(root, (n) => {
    if (!ts.isCallExpression(n)) return undefined
    const c = n.expression
    if (ts.isIdentifier(c)) return c.text
    if (ts.isPropertyAccessExpression(c)) return c.name.text
    return undefined
  })

/**
 * Why an apply-shim row does not have its shape (89-16): the exported function is async, makes exactly one call to the
 * file's `callAndApply` and names exactly one `RUST_STEAMLIB_*` constant (the row's channel); `callAndApply` makes one
 * `requestRustInvoke` call and one `applyReply` call, the apply after the request (so the reply is applied before the
 * shim resolves).
 */
/** The mirror call each apply helper ends in. */
const APPLY_CALL = {
  callAndApply: 'applyReply',
  callAndApplyFrame: 'applyFrame',
  callAndApplyFlag: 'applyBridgeFailedReply',
  callAndApplyMacArch: 'applyReply'
} as const
const APPLY_CALLS: ReadonlySet<string> = new Set(Object.values(APPLY_CALL))

function applyShimProblems(source: string, row: ScheduleRow): string[] {
  const label = `${row.name} (apply-shim)`
  const sf = ts.createSourceFile(
    'shims.ts',
    source,
    ts.ScriptTarget.Latest,
    true
  )
  const fn = topLevelFunction(sf, row.name)
  if (!fn) return [`${label}: no function of that name in the file`]
  const problems: string[] = []
  const isAsync = fn.modifiers?.some(
    (m) => m.kind === ts.SyntaxKind.AsyncKeyword
  )
  if (!isAsync) problems.push(`${label}: the shim is not async`)
  const channels = collect(fn, (n) =>
    ts.isIdentifier(n) && /^RUST_STEAMLIB_[A-Z_]+$/.test(n.text)
      ? n.text
      : undefined
  )
  if (channels.length !== 1) {
    problems.push(
      `${label}: names ${String(channels.length)} RUST_STEAMLIB_ constants, expected exactly one`
    )
  } else if (channels[0] !== row.channel) {
    problems.push(
      `${label}: sends ${channels[0]}, the row says ${String(row.channel)}`
    )
  }
  const helperName = row.helper ?? 'callAndApply'
  const applyName = APPLY_CALL[helperName]
  const own = calleeNames(fn)
  if (own.filter((c) => c === helperName).length !== 1) {
    problems.push(`${label}: does not make exactly one ${helperName} call`)
  }
  if (own.some((c) => c === 'requestRustInvoke' || APPLY_CALLS.has(c))) {
    problems.push(
      `${label}: calls requestRustInvoke, applyReply, applyFrame or applyBridgeFailedReply itself`
    )
  }
  const helper = topLevelFunction(sf, helperName)
  if (!helper) return [...problems, `${label}: the file has no ${helperName}`]
  const inner = calleeNames(helper)
  if (inner.filter((c) => c === 'requestRustInvoke').length !== 1) {
    problems.push(`${label}: ${helperName} does not make exactly one request`)
  }
  if (inner.filter((c) => c === applyName).length !== 1) {
    problems.push(
      `${label}: ${helperName} does not make exactly one ${applyName}`
    )
  }
  const at = (name: string): number =>
    collect(helper, (n) => {
      if (!ts.isCallExpression(n)) return undefined
      const c = n.expression
      const hit =
        (ts.isPropertyAccessExpression(c) && c.name.text === name) ||
        (ts.isIdentifier(c) && c.text === name)
      return hit ? n.getStart(sf) : undefined
    })[0] ?? -1
  if (
    !(at('requestRustInvoke') >= 0 && at(applyName) > at('requestRustInvoke'))
  ) {
    problems.push(
      `${label}: ${helperName} does not apply the reply after the request`
    )
  }
  return problems
}

/** The non-test files in `files`, other than `row.file`, that call `row.name(`. */
function callersOf(files: readonly StrippedFile[], row: ScheduleRow): string[] {
  const call = new RegExp(`\\b${row.name}\\(`)
  return files
    .filter((f) => f.path !== row.file && call.test(f.code))
    .map((f) => f.path)
    .sort()
}

/**
 * Why a push-shim row does not have its shape (89-18): the exported function is async, makes exactly one
 * `requestRustInvoke` call, names exactly one `RUST_STEAMLIB_*` constant (the row's channel) and applies no reply.
 */
function pushShimProblems(source: string, row: ScheduleRow): string[] {
  const label = `${row.name} (push-shim)`
  const sf = ts.createSourceFile(
    'shims.ts',
    source,
    ts.ScriptTarget.Latest,
    true
  )
  const fn = topLevelFunction(sf, row.name)
  if (!fn) return [`${label}: no function of that name in the file`]
  const problems: string[] = []
  const isAsync = fn.modifiers?.some(
    (m) => m.kind === ts.SyntaxKind.AsyncKeyword
  )
  if (!isAsync) problems.push(`${label}: the shim is not async`)
  const channels = collect(fn, (n) =>
    ts.isIdentifier(n) && /^RUST_STEAMLIB_[A-Z_]+$/.test(n.text)
      ? n.text
      : undefined
  )
  if (channels.length !== 1) {
    problems.push(
      `${label}: names ${String(channels.length)} RUST_STEAMLIB_ constants, expected exactly one`
    )
  } else if (channels[0] !== row.channel) {
    problems.push(
      `${label}: sends ${channels[0]}, the row says ${String(row.channel)}`
    )
  }
  const own = calleeNames(fn)
  if (own.filter((c) => c === 'requestRustInvoke').length !== 1) {
    problems.push(`${label}: does not make exactly one requestRustInvoke call`)
  }
  if (own.some((c) => APPLY_CALLS.has(c))) {
    problems.push(`${label}: applies a reply, a push-shim applies none`)
  }
  return problems
}

const isApplyShim = (
  row: ScheduleRow
): row is ScheduleRow & { shape: 'apply-shim' } => row.shape === 'apply-shim'

const isPushShim = (
  row: ScheduleRow
): row is ScheduleRow & { shape: 'push-shim' } => row.shape === 'push-shim'

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('steamLibShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'steamLibShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
  })

  it('the discovered survivors equal the in-scope schedule rows, by file and name', () => {
    expect(diff(discover(allWalk.files), scheduledKeys(SCHEDULE))).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  // 90.1-24 (2026-12-04): 89-15 scheduled four poll controls; `startUninstallPolling` is deleted with its last caller, so
  // three remain and the floor is nine. 90.2-14 (H7): `isDelegatedInstallPolling` is split out of `startInstallPolling`'s
  // file as its own row, so four.
  // 90.2-25: the adoption-state listener and startInstallPolling are deleted with their consumers, so one listener and
  // three poll controls are left.
  it('holds the rows 89-15 schedules: the mirror, one listener, three join tables and the three surviving poll controls', () => {
    const count = (shape: Shape) =>
      SCHEDULE.filter((r) => r.shape === shape).length
    expect(count('view')).toBe(1)
    expect(count('listener')).toBe(1)
    // Two join tables. 96.2-22 deleted `bridgeLaunchBottles` with its last reader and writer (four became three); 97.3-13
    // deleted `bottleSettles` (the early cancel of the exit settle) with the head's launch gate (three became two);
    // the 97.3 review (CR-61) deleted `bridgeLaunchesInFlight` with its last reader (two became one).
    expect(SCHEDULE.filter((r) => r.file === SESSION_FILE)).toHaveLength(1)
    expect(
      SCHEDULE.filter((r) => r.shape === 'survivor' && r.why === D30)
    ).toHaveLength(3)
    expect(SCHEDULE.length).toBeGreaterThanOrEqual(9)
  })

  // One loop per check rather than `it.each`, so an empty list does not trip jest's empty-table refusal.
  it('every shim and resolver row has the shape it claims and sends its row channel', () => {
    const calls = findRustCalls(allWalk.files, CHANNEL_PREFIXES)
    for (const row of SCHEDULE) {
      if (!isShimShape(row)) continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: checkShimShape(source, row.name, row, CHANNEL_PREFIXES)
      }).toEqual({ row: row.name, problems: [] })
      const sent = calls.find((c) => c.path === row.file && c.fn === row.name)
      expect({ row: row.name, channel: sent?.constant }).toEqual({
        row: row.name,
        channel: row.channel
      })
    }
  })

  it('every apply-shim row has the shape it claims and names its channel', () => {
    for (const row of SCHEDULE) {
      if (!isApplyShim(row)) continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: applyShimProblems(source, row)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every push-shim row has the shape it claims and names its channel', () => {
    for (const row of SCHEDULE) {
      if (!isPushShim(row)) continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: pushShimProblems(source, row)
      }).toEqual({ row: row.name, problems: [] })
    }
  })

  it('every apply-shim and push-shim row names its channel and the files that call it, exactly', () => {
    for (const row of SCHEDULE) {
      if (!isApplyShim(row) && !isPushShim(row)) continue
      expect({ row: row.name, channel: row.channel !== undefined }).toEqual({
        row: row.name,
        channel: true
      })
      expect({
        row: row.name,
        usedBy: callersOf(allWalk.files, row)
      }).toEqual({ row: row.name, usedBy: [...(row.usedBy ?? [])].sort() })
    }
  })

  it("holds the apply-shims 89-16 to 89-19 schedule, each deleted by its last caller's phase (re-scheduled 90-03 and 90.1-03, D-07)", () => {
    const rows = SCHEDULE.filter(isApplyShim)
    // 90.2-25: steamlibApplyEnrichment is deleted with gameMetadata.ts (the Rust enrichment applies in process).
    expect(rows.map((r) => r.name).sort()).toEqual([
      'steamlibBridgeFailed',
      'steamlibInstallClear',
      'steamlibMacArch',
      'steamlibReconcile',
      'steamlibUninstallObserve'
    ])
    // 2026-12-10 (95.3-18): steamlibUpdateInvalidate is deleted (95.3-17 removed its last caller; the channel retires in 95.3-20).
    expect(Object.fromEntries(rows.map((r) => [r.name, r.deletedBy]))).toEqual({
      // 96.4-04: 96.4 -> 97, the launch head's session state is the last caller.
      // 97.3-16: 97 -> 98, `bridgeInstallDriver.ts` is the last caller.
      // 98-03 (2026-12-18): 98 -> 98.3, `bridgeInstallDriver.ts` (98.3) is the last caller.
      steamlibBridgeFailed: 98.3,
      // 90.2-14 (D-07): the router's forceUninstall (ruling 4, 98); the i386 listener's consumer (96); moveNative.ts's
      // reconcile collaborator (ruling 7, 101).
      // 98-03: 98 -> 98.3, the router's forceUninstall is last called by the 32-bit reinstall in `library/macArch.ts`.
      steamlibInstallClear: 98.3,
      // 96.3-18: the i386 listener's consumer reinstalls through the router (98), so the listener, its mac arch shim and the
      // uninstall observe (`pollUninstallOnce`, whose one caller is the router's install pre-step) are 98 rows.
      // 98-03: 98 -> 98.3 for both: the 32-bit reinstall prompts and the bridge install route's pre-step.
      steamlibMacArch: 98.3,
      steamlibReconcile: 101,
      steamlibUninstallObserve: 98.3
    })
  })

  it("holds the push-shim 89-18 schedules (89-19's left in 90.1-26), deleted by its last caller's phase (re-scheduled 90-03, D-07)", () => {
    const rows = SCHEDULE.filter(isPushShim)
    // 90.1-26 (2026-12-04): steamlibUpdateNeedsPics is deleted with updateDetection.ts. 97.3-17: the bridge-running set and
    // clear are retired with their channel (no TS caller since 97.3-16).
    expect(rows.map((r) => r.name)).toEqual(['steamlibSessionNative'])
    expect(Object.fromEntries(rows.map((r) => [r.name, r.deletedBy]))).toEqual({
      // 95-04 (D-06): 101, the phase of the member whose writes it pushes (nativeInstallsInFlight); its readers outlive 98.
      steamlibSessionNative: 101
    })
  })

  it('every update and Mac arch shim has a schedule row with its re-scheduled deletedBy (89-19, re-scheduled 90-03 and 90.1-03, D-07)', () => {
    // 90.1-26 (2026-12-04): observe, set-estimate and needs-PICS are deleted with updateDetection.ts.
    // 2026-12-10 (95.3-18): invalidate is deleted with its shim (95.3-17 removed its last caller).
    const expected: Record<string, number> = {
      // 90.2-14 (H7): with the i386 recovery listener, 96. 96.3-18: its consumer reinstalls through the router, 98.
      // 98-03 (2026-12-18): 98 -> 98.3, the 32-bit reinstall prompts.
      steamlibMacArch: 98.3
    }
    for (const [name, deletedBy] of Object.entries(expected)) {
      const row = SCHEDULE.find((r) => r.name === name)
      expect({ name, deletedBy: row?.deletedBy }).toEqual({ name, deletedBy })
    }
  })

  it('the three surviving poll controls keep the phase of their last TS caller (re-scheduled 90-03, re-checked 90.1-03 and 90.2-14, D-07; startUninstallPolling deleted 90.1-24, startInstallPolling 90.2-25)', () => {
    const rows = SCHEDULE.filter((r) => r.shape === 'survivor' && r.why === D30)
    expect(Object.fromEntries(rows.map((r) => [r.name, r.deletedBy]))).toEqual({
      // 95-04 (D-06): runningPoll.ts and installReconcile.ts (101) are the last callers.
      invokeSteamPoll: 101,
      // 90.2-14: moveNative.ts (ruling 7, Phase 101).
      readRunningAppId: 101,
      // 90.2-14 (H7): gamedetails/dispatch.ts kill() (98). 98-03: 98 -> 98.3, kill is the Steam Stop channel (D-13).
      isDelegatedInstallPolling: 98.3
    })
  })

  it('both session shims have a schedule row with their re-scheduled deletedBy (89-18, re-scheduled 90-03, D-07)', () => {
    const expected: Record<string, number> = {
      steamlibSessionNative: 101,
      // 96.4-04: 96.4 -> 97, the launch head's session state is the last caller.
      // 97.3-16: 97 -> 98, `bridgeInstallDriver.ts` is the last caller.
      // 98-03 (2026-12-18): 98 -> 98.3, `bridgeInstallDriver.ts` is deleted by 98.3.
      steamlibBridgeFailed: 98.3
    }
    for (const [name, deletedBy] of Object.entries(expected)) {
      const row = SCHEDULE.find((r) => r.name === name)
      expect({ name, deletedBy: row?.deletedBy }).toEqual({ name, deletedBy })
    }
  })

  it('every row exists in its file: the export, its companions, or the member it names', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, problems: existenceProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every view row is pinned by a vectors test that imports it', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'view') continue
      expect({ row: row.name, problems: viewProblems(row) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every wiring entry is an exported register* helper in the row file', () => {
    for (const row of SCHEDULE) {
      if (!row.wiring || row.wiring.length === 0) continue
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({ row: row.name, problems: wiringProblems(row, source) }).toEqual({
        row: row.name,
        problems: []
      })
    }
  })

  it('every listener row is a register* helper that handlers.ts calls', () => {
    const handlers = readFileSync(
      join(REPO_ROOT, 'src/backend/sidecar/handlers.ts'),
      'utf8'
    )
    for (const row of SCHEDULE) {
      if (row.shape !== 'listener') continue
      expect(row.name).toMatch(/^register[A-Z]/)
      expect({
        row: row.name,
        called: handlers.includes(`${row.name}(`)
      }).toEqual({ row: row.name, called: true })
    }
  })

  it('every survivor row says why it survives', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'survivor') continue
      expect({ row: row.name, why: (row.why ?? '').length > 0 }).toEqual({
        row: row.name,
        why: true
      })
    }
  })

  it('every row is scheduled for deletion in a roadmap phase in 90..99 or a declared phase above 99', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  it('every row that lists callers is imported by exactly them', () => {
    for (const row of SCHEDULE) {
      if (!row.callers) continue
      expect({
        row: row.name,
        importers: findImporters(allWalk.files, row.file).sort()
      }).toEqual({ row: row.name, importers: [...row.callers].sort() })
    }
  })
})

describe('steamLibShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_STEAMLIB_X, [{ a }]) }'

  describe('discovery set-equality', () => {
    it('with no rows and no mirror directory the discovered set is empty and equals the schedule', () => {
      expect(diff(discover([]), scheduledKeys([]))).toEqual({
        unscheduled: [],
        orphaned: []
      })
      expect(
        diff(
          discover([planted('src/backend/a.ts', 'export const a = 1')]),
          scheduledKeys([])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
    })

    it('a planted unscheduled export in a temp mirror directory fails set equality', () => {
      const dir = mkdtempSync(join(tmpdir(), 'steamlib-shim-schedule-'))
      try {
        mkdirSync(join(dir, MIRROR_DIR), { recursive: true })
        writeFileSync(
          join(dir, MIRROR_DIR, 'things.ts'),
          `${SHIM}\nexport const g = 1\nfunction hidden() {}\n`
        )
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [
            `${MIRROR_DIR}/things.ts#f`,
            `${MIRROR_DIR}/things.ts#g`
          ],
          orphaned: []
        })
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a typed RUST_STEAMLIB_ call outside the mirror directory is discovered, one on another prefix is not', () => {
      expect(
        discover([planted('src/backend/storeManagers/steam/x.ts', SHIM)])
      ).toEqual(['src/backend/storeManagers/steam/x.ts#f'])
      expect(
        discover([
          planted(
            'src/backend/x.ts',
            SHIM.replace('RUST_STEAMLIB_X', 'RUST_ENGINE_X')
          )
        ])
      ).toEqual([])
    })

    it('a type is never discovered, a class and a const are', () => {
      const file = planted(
        `${MIRROR_DIR}/mixed.ts`,
        'export interface I {}\nexport type T = 1\nexport class C {}\nexport const k = 1\n'
      )
      expect(discover([file])).toEqual([
        `${MIRROR_DIR}/mixed.ts#C`,
        `${MIRROR_DIR}/mixed.ts#k`
      ])
    })

    it('a row with no discovered survivor, and an export no row covers, each fail', () => {
      const row: ScheduleRow = {
        name: 'gone',
        file: `${MIRROR_DIR}/gone.ts`,
        shape: 'listener',
        deletedBy: 90
      }
      expect(diff([], scheduledKeys([row]))).toEqual({
        unscheduled: [],
        orphaned: [`${MIRROR_DIR}/gone.ts#gone`]
      })
      expect(
        diff([`${MIRROR_DIR}/new.ts#fresh`], scheduledKeys([row]))
      ).toEqual({
        unscheduled: [`${MIRROR_DIR}/new.ts#fresh`],
        orphaned: [`${MIRROR_DIR}/gone.ts#gone`]
      })
    })

    it('wiring and companions cover their exports; a survivor outside the mirror directory is not in the set', () => {
      const view: ScheduleRow = {
        name: 'V',
        file: `${MIRROR_DIR}/v.ts`,
        shape: 'view',
        wiring: ['registerV'],
        companions: ['pullV'],
        deletedBy: 90
      }
      expect(scheduledKeys([view])).toEqual([
        `${MIRROR_DIR}/v.ts#V`,
        `${MIRROR_DIR}/v.ts#pullV`,
        `${MIRROR_DIR}/v.ts#registerV`
      ])
      expect(
        scheduledKeys([
          {
            name: 's',
            file: 'src/backend/a.ts',
            shape: 'survivor',
            deletedBy: 90
          }
        ])
      ).toEqual([])
    })
  })

  describe('apply-shim shape', () => {
    const SHIM_FILE = `
async function callAndApply(deps, channel, appId, args) {
  const answer = await deps.requestRustInvoke(channel, args)
  deps.library.applyReply(answer.rev, appId, answer.entry)
  return answer.entry
}
export async function f(deps, appId) {
  return callAndApply(deps, RUST_STEAMLIB_X, appId, [{ appId }])
}
`
    const row: ScheduleRow = {
      name: 'f',
      file: 'x.ts',
      shape: 'apply-shim',
      channel: 'RUST_STEAMLIB_X',
      deletedBy: 90
    }

    it('a conforming shim has no problems', () => {
      expect(applyShimProblems(SHIM_FILE, row)).toEqual([])
    })

    it('a second channel, a second call, a wrong channel and a missing function each fail', () => {
      expect(
        applyShimProblems(
          SHIM_FILE.replace(
            '[{ appId }])',
            '[{ appId }]) && callAndApply(deps, RUST_STEAMLIB_Y, appId, [])'
          ),
          row
        ).length
      ).toBeGreaterThan(0)
      expect(
        applyShimProblems(SHIM_FILE, { ...row, channel: 'RUST_STEAMLIB_Z' })
      ).toHaveLength(1)
      expect(applyShimProblems(SHIM_FILE, { ...row, name: 'g' })).toHaveLength(
        1
      )
    })

    it('a shim that sends or applies by itself, or is not async, fails', () => {
      expect(
        applyShimProblems(
          SHIM_FILE.replace(
            'return callAndApply',
            'deps.requestRustInvoke(RUST_STEAMLIB_X, []); return callAndApply'
          ),
          row
        ).length
      ).toBeGreaterThan(0)
      expect(
        applyShimProblems(
          SHIM_FILE.replace('export async function f', 'export function f'),
          row
        )
      ).toEqual([expect.stringMatching(/not async/)])
    })

    it('a callAndApply that applies before the request, twice, or not at all fails', () => {
      const before = SHIM_FILE.replace(
        'const answer = await deps.requestRustInvoke(channel, args)\n  deps.library.applyReply(answer.rev, appId, answer.entry)',
        'deps.library.applyReply(0, appId, null)\n  const answer = await deps.requestRustInvoke(channel, args)'
      )
      expect(applyShimProblems(before, row)).toEqual([
        expect.stringMatching(/after the request/)
      ])
      const none = SHIM_FILE.replace(
        'deps.library.applyReply(answer.rev, appId, answer.entry)',
        ''
      )
      expect(
        applyShimProblems(none, row).some((p) =>
          /exactly one applyReply/.test(p)
        )
      ).toBe(true)
      const twice = SHIM_FILE.replace(
        'return answer.entry',
        'deps.library.applyReply(1, appId, null); return answer.entry'
      )
      expect(
        applyShimProblems(twice, row).some((p) =>
          /exactly one applyReply/.test(p)
        )
      ).toBe(true)
    })

    it('a frame shim goes through callAndApplyFrame and applyFrame, and a mismatch of either fails', () => {
      const FRAME_FILE = `
async function callAndApplyFrame(deps, channel, args) {
  const answer = await deps.requestRustInvoke(channel, args)
  deps.library.applyFrame({ rev: answer.rev, upserts: answer.upserts })
  return answer
}
export async function f(deps) {
  return callAndApplyFrame(deps, RUST_STEAMLIB_X, [])
}
`
      const frameRow: ScheduleRow = { ...row, helper: 'callAndApplyFrame' }
      expect(applyShimProblems(FRAME_FILE, frameRow)).toEqual([])
      // The frame row against a file whose shim calls the op helper, and a helper that applies a reply instead.
      expect(
        applyShimProblems(
          FRAME_FILE.replace('return callAndApplyFrame', 'return callAndApply'),
          frameRow
        ).length
      ).toBeGreaterThan(0)
      expect(
        applyShimProblems(
          FRAME_FILE.replace('applyFrame({', 'applyReply({'),
          frameRow
        ).some((p) => /exactly one applyFrame/.test(p))
      ).toBe(true)
      expect(
        applyShimProblems(
          FRAME_FILE.replace(
            'return callAndApplyFrame',
            'deps.library.applyFrame({}); return callAndApplyFrame'
          ),
          frameRow
        ).length
      ).toBeGreaterThan(0)
    })

    it('a flag shim goes through callAndApplyFlag and applyBridgeFailedReply, and a mismatch of either fails', () => {
      const FLAG_FILE = `
async function callAndApplyFlag(deps, channel, appId, args) {
  const answer = await deps.requestRustInvoke(channel, args)
  deps.library.applyBridgeFailedReply(answer.rev, appId, answer.bridgeFailed)
}
export async function f(deps, appId) {
  return callAndApplyFlag(deps, RUST_STEAMLIB_X, appId, [{ appId }])
}
`
      const flagRow: ScheduleRow = { ...row, helper: 'callAndApplyFlag' }
      expect(applyShimProblems(FLAG_FILE, flagRow)).toEqual([])
      expect(
        applyShimProblems(
          FLAG_FILE.replace('applyBridgeFailedReply(', 'applyReply('),
          flagRow
        ).some((p) => /exactly one applyBridgeFailedReply/.test(p))
      ).toBe(true)
      expect(
        applyShimProblems(
          FLAG_FILE.replace(
            'return callAndApplyFlag',
            'deps.library.applyBridgeFailedReply(0, appId, true); return callAndApplyFlag'
          ),
          flagRow
        ).length
      ).toBeGreaterThan(0)
    })

    it('callersOf lists the files that call the export by name and not the file itself', () => {
      const files = [
        planted('a.ts', 'await f(deps, "1")'),
        planted('b.ts', 'const g = 1'),
        planted('x.ts', 'export async function f() {}'),
        planted('c.ts', 'diff(1)')
      ]
      expect(callersOf(files, row)).toEqual(['a.ts'])
    })
  })

  describe('push-shim shape', () => {
    const PUSH_FILE = `
export async function f(deps, input) {
  await deps.requestRustInvoke(RUST_STEAMLIB_X, [input])
}
`
    const row: ScheduleRow = {
      name: 'f',
      file: 'x.ts',
      shape: 'push-shim',
      channel: 'RUST_STEAMLIB_X',
      deletedBy: 90
    }

    it('a conforming push shim has no problems', () => {
      expect(pushShimProblems(PUSH_FILE, row)).toEqual([])
    })

    it('a shim that applies a reply, sends twice, names two channels, a wrong channel, is not async or is missing fails', () => {
      expect(
        pushShimProblems(
          PUSH_FILE.replace(
            'await deps.requestRustInvoke(RUST_STEAMLIB_X, [input])',
            'const a = await deps.requestRustInvoke(RUST_STEAMLIB_X, [input]); deps.library.applyReply(a.rev, 1, null)'
          ),
          row
        )
      ).toEqual([expect.stringMatching(/applies a reply/)])
      expect(
        pushShimProblems(
          PUSH_FILE.replace(
            '[input])',
            '[input]); await deps.requestRustInvoke(RUST_STEAMLIB_X, [])'
          ),
          row
        )
      ).toContainEqual(expect.stringMatching(/exactly one requestRustInvoke/))
      expect(
        pushShimProblems(
          PUSH_FILE.replace('[input])', '[input]); void RUST_STEAMLIB_Y'),
          row
        ).length
      ).toBeGreaterThan(0)
      expect(
        pushShimProblems(PUSH_FILE, { ...row, channel: 'RUST_STEAMLIB_Z' })
      ).toHaveLength(1)
      expect(
        pushShimProblems(
          PUSH_FILE.replace('export async function', 'export function'),
          row
        )
      ).toEqual([expect.stringMatching(/not async/)])
      expect(pushShimProblems(PUSH_FILE, { ...row, name: 'g' })).toHaveLength(1)
    })
  })

  describe('row checks', () => {
    const dirOf = () => mkdtempSync(join(tmpdir(), 'steamlib-shim-schedule-'))
    const write = (base: string, rel: string, body: string) => {
      mkdirSync(dirname(join(base, rel)), { recursive: true })
      writeFileSync(join(base, rel), body)
    }

    it('a missing file, export, member or companion is reported', () => {
      const base = dirOf()
      try {
        write(base, 'a.ts', 'export const ok = 1\ninterface S { held: 1 }\n')
        const row = (over: Partial<ScheduleRow>): ScheduleRow => ({
          name: 'ok',
          file: 'a.ts',
          shape: 'survivor',
          deletedBy: 90,
          ...over
        })
        expect(existenceProblems(row({}), base)).toEqual([])
        expect(
          existenceProblems(row({ name: 'held', member: true }), base)
        ).toEqual([])
        expect(existenceProblems(row({ name: 'nope' }), base)).toHaveLength(1)
        expect(
          existenceProblems(row({ name: 'nope', member: true }), base)
        ).toHaveLength(1)
        expect(
          existenceProblems(row({ companions: ['missing'] }), base)
        ).toHaveLength(1)
        expect(existenceProblems(row({ file: 'b.ts' }), base)[0]).toMatch(
          /does not exist/
        )
      } finally {
        rmSync(base, { recursive: true, force: true })
      }
    })

    it('a view without a vectors test, or whose vectors test does not import it, fails', () => {
      const base = dirOf()
      try {
        write(base, 'src/v.ts', 'export const V = 1\n')
        write(base, 'src/__tests__/v.test.ts', "import { V } from '../v'\n")
        write(base, 'src/__tests__/other.test.ts', 'export {}\n')
        const view: ScheduleRow = {
          name: 'V',
          file: 'src/v.ts',
          shape: 'view',
          vectors: 'src/__tests__/v.test.ts',
          deletedBy: 90
        }
        expect(viewProblems(view, base)).toEqual([])
        expect(
          viewProblems({ ...view, vectors: undefined }, base)
        ).toHaveLength(1)
        expect(
          viewProblems({ ...view, vectors: 'src/__tests__/none.test.ts' }, base)
        ).toHaveLength(1)
        expect(
          viewProblems(
            { ...view, vectors: 'src/__tests__/other.test.ts' },
            base
          )
        ).toHaveLength(1)
      } finally {
        rmSync(base, { recursive: true, force: true })
      }
    })

    it('a wiring entry that is not a register* helper, or not exported, fails', () => {
      const row: ScheduleRow = {
        name: 'V',
        file: 'v.ts',
        shape: 'view',
        wiring: ['registerA', 'plain', 'registerMissing'],
        deletedBy: 90
      }
      const problems = wiringProblems(
        row,
        'export function registerA() {}\nexport function plain() {}'
      )
      expect(problems).toHaveLength(2)
      expect(problems[0]).toMatch(/'plain' is not a register\* helper/)
      expect(problems[1]).toMatch(/'registerMissing' is not exported/)
    })

    it('the shim shape check runs on a real shim row and fails a wrong one', () => {
      const row = {
        name: 'f',
        file: 'x.ts',
        shape: 'shim' as const,
        channel: 'RUST_STEAMLIB_X',
        deletedBy: 90
      }
      expect(isShimShape(row)).toBe(true)
      expect(checkShimShape(SHIM, 'f', row, CHANNEL_PREFIXES)).toEqual([])
      expect(
        checkShimShape(
          'export async function f(deps, a) { const x = 1; return deps.requestRustInvoke(RUST_STEAMLIB_X, [{ a }]) }',
          'f',
          row,
          CHANNEL_PREFIXES
        ).length
      ).toBeGreaterThan(0)
    })
  })

  describe('deletedBy', () => {
    const row = (deletedBy: number): ScheduleRow => ({
      name: 'f',
      file: `${MIRROR_DIR}/f.ts`,
      shape: 'listener',
      deletedBy
    })

    it('a deletedBy that is not a roadmap phase in 90..99 fails', () => {
      expect(deletedByProblems([row(90), row(99), row(96)])).toEqual([])
      // 90.2-14: 100 and 101 are declared by the real roadmap, so the undeclared later phase is 189.
      // 90.77 stands for a decimal the roadmap does not declare (90.4 became a real phase, so it no longer can).
      for (const bad of [89, 189, 0, 92.5, 90.77, 101.5, Number.NaN]) {
        expect(deletedByProblems([row(bad)])).toHaveLength(1)
      }
      expect(deletedByProblems([row(90.77)])[0]).toMatch(
        /deletedBy 90\.77 is not a phase in 90\.\.99/
      )
    })

    it('an integer phase above 99 passes only when the roadmap declares it (90.2-14, ruling 7)', () => {
      const fixture = allowedDeletedBy(
        '### Phase 101: Steam Verify & Move install\n### Phase 101.1: a decimal above the window\n'
      )
      expect(deletedByProblems([row(101)], fixture)).toEqual([])
      expect(deletedByProblems([row(102)], fixture)).toHaveLength(1)
      expect(deletedByProblems([row(101.1)], fixture)).toHaveLength(1)
      expect(deletedByProblems([row(101)], allowedDeletedBy(''))).toHaveLength(
        1
      )
    })

    it('an inserted decimal phase passes only when the roadmap declares it', () => {
      const fixture = allowedDeletedBy(
        '### Phase 90.4: A planted phase (INSERTED)\n### Phase 12.3: outside the window\n'
      )
      expect(deletedByProblems([row(90.4)], fixture)).toEqual([])
      expect(deletedByProblems([row(12.3)], fixture)).toHaveLength(1)
      expect(deletedByProblems([row(90.1)], allowedDeletedBy(''))).toHaveLength(
        1
      )
    })

    it('the real roadmap declares the inserted phases 90.1 and 90.2 and the later phase 101', () => {
      for (const d of [90.1, 90.2, 101]) {
        expect(ALLOWED_DELETED_BY.has(d)).toBe(true)
      }
      expect(ALLOWED_DELETED_BY.has(34.7)).toBe(false)
      expect(ALLOWED_DELETED_BY.has(189)).toBe(false)
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steamlib-shim-schedule-'))
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamLibShimSchedule src/backend files',
          walk.count,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/steamLibShimSchedule src\/backend files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
