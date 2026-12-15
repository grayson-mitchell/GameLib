/**
 * The Phase 87 survivor schedule (87-03, D-15, D-23 and D-24).
 *
 * D-15: once the engine and wine services are ported, their TS survives only as one of four scheduled
 * shapes, each with a deletion phase. This test lists every one, so a survivor cannot exist
 * unscheduled and cannot outlive its row.
 *
 * - shim: one returned typed `requestRustInvoke` call whose arguments are built from the shim's
 *   parameters (the 86 shape rule, `checkShimShape`).
 * - resolver (D-23): `const` declarations that gather TS-only inputs, then exactly one returned typed
 *   call. The resolvers live in `src/backend/sidecar/engineWineResolvers.ts`.
 * - twin (D-24): a synchronous TS copy of a Rust-owned pure function, pinned to Rust by shared
 *   vectors. A twin row names the `vectors` test file that exercises it, and that test must import
 *   the twin's file.
 * - view (D-24): a write-through mirror of Rust's in-memory state, pinned the same way.
 *
 * `deletedBy` is the phase that deletes the row: an integer in 87..99, or an inserted decimal phase the
 * roadmap declares (88.1, 88.2, 88.3, 90.1, 90.2 at 88-02; read from the `### Phase N.M:` headings of
 * `.planning/ROADMAP.md`, D-30), or (90.2-14, ruling 7) an integer phase above 99 the roadmap declares with a
 * `### Phase N:` heading. 87 marks an intra-phase shim
 * that a TS module still alive inside Phase 87 uses; 87-56c asserts no 87 row remains
 * (`noIntraPhaseRowsLeft`), and 87-57 compares the final schedule item by item with the D-22, D-23
 * and D-24 survivor list.
 *
 * Discovery, in both directions against the in-scope rows (by file and name): every exported value
 * binding (a function or a const, never a type) under `src/backend/enginewine/`, every function
 * holding a `requestRustInvoke(RUST_ENGINE_*` or `RUST_WINE_*` call outside that directory, and every
 * export of `src/backend/sidecar/engineWineResolvers.ts`. An exported `register*` helper that only
 * installs `ipc.on` or `ipc.handle` listeners is covered only when a row in the same file names it in
 * its `wiring` list. Twin and view rows whose file lies outside that scope (launcher.ts,
 * commandRunner.ts, compatibility_layers.ts) are checked by file, export and vectors instead.
 *
 * The schedule started empty and the directory did not exist, so the discovered set equalled it and
 * the test was green from the first commit; 87-18 adds the first two rows. The planted fixtures keep
 * each detector proven rather than vacuous (82 D-05).
 *
 * Floor: the walk read 611 non-test .ts/.tsx files under src/backend when measured on 2026-11-22
 * (86-05). The floor sits under that so later deletions cannot trip it; never lower it.
 *
 * 96-26 (2026-12-10): rows still scheduled for 96 moved to 96.4, the 96 family's final-deletion sub-phase
 * (D-05), as an upper bound; 96.1 to 96.3 pull a row forward when they delete it (the ROADMAP split rule).
 *
 * 96.4-05 (2026-12-12): the remaining enginewine rows re-dated by per-symbol callers (D-964-01); no row is dated 96.4.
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

const BACKEND_FILES_FLOOR = 400
const ENGINEWINE_DIR = 'src/backend/enginewine'
/**
 * Directories whose exported values and typed Rust calls are discovered as schedule rows. 88 adds
 * `launchrust`, so every launch shim and twin is a row from the commit that creates it. A missing
 * directory contributes no files (the second does not exist until a 88 plan creates it).
 */
const SHIM_DIRS = [ENGINEWINE_DIR, 'src/backend/launchrust'] as const
const RESOLVERS_FILE = 'src/backend/sidecar/engineWineResolvers.ts'
const CHANNEL_PREFIXES = [
  'RUST_ENGINE_',
  'RUST_WINE_',
  'RUST_KNOWNFIX_',
  'RUST_LAUNCH_',
  'RUST_RUNNER_'
] as const

interface ScheduleRow extends ShimRow {
  /** The exported name (a function, or a const for a view). */
  name: string
  /** Repo-relative file holding it. */
  file: string
  /** Shims and resolvers: the `RUST_ENGINE_*` or `RUST_WINE_*` constant its one typed call sends. */
  channel?: string
  /** Twins and views: the repo-relative test file that pins the row to Rust; it must import `file`. */
  vectors?: string
  /**
   * `register*` helpers in `file` that only install this row's `ipc.on` or `ipc.handle` listeners.
   * A helper is covered by being named here, by a row in the same file.
   */
  wiring?: readonly string[]
  /** Repo-relative non-test files that import `file`. */
  callers: readonly string[]
  /**
   * The phase that deletes this row: an integer in 87..99, or an inserted decimal or later integer phase
   * the roadmap declares. 87 is an intra-phase shim; 87-56c asserts none remain.
   */
  deletedBy: number
}

/** Every non-test importer of `utils/compatibility_layers.ts` (the twin check is per file). */
const COMPATIBILITY_LAYERS_IMPORTERS: readonly string[] = [
  'src/backend/config.ts',
  'src/backend/storeManagers/nile/games.ts',
  'src/backend/utils.ts'
]
/**
 * Every non-test importer of `enginewine/twin.ts` (the check is per file, so every twin row lists them all):
 * the launcher and the five `games.ts` (`engineKeyFor`), the settings and install flows (the override
 * validation and the import settings), the engine flows (87-42 adds `prepareBottle`),
 * and (87-43) every bridge file that used to reach the helpers through the re-exporting engine modules.
 * 87-55 adds `gameLaunchOverlay.ts`, which takes `isNonCrossover` from here now. The TS engine's own importers of the
 * file (`src/backend/engine/*`) were deleted with the directory in 87-56c.
 */
const ENGINE_TWIN_IMPORTERS: readonly string[] = [
  'src/backend/sidecar/bootstrap.ts',
  'src/backend/sidecar/engineWineResolvers.ts',
  'src/backend/sidecar/installFlowRegistration.ts',
  'src/backend/sidecar/settingsFlowRegistration.ts',
  // 92.1-10: the GOG router's stop() (constructed from here on; deleted in 98 with the router pair).
  'src/backend/storeManagers/gog/router/gogRouterGame.ts',
  // 91.2-11: the Epic router's stop().
  'src/backend/storeManagers/legendary/router/legendaryRouterGame.ts',
  'src/backend/storeManagers/nile/games.ts',
  'src/backend/storeManagers/sideload/games.ts',
  'src/backend/storeManagers/steam/bottle.ts',
  'src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts',
  'src/backend/storeManagers/steam/bridge/directLaunchBridge.ts',
  'src/backend/storeManagers/steam/bridge/drm/drmModeLaunch.ts',
  'src/backend/storeManagers/steam/bridge/drm/stageDrmBottle.ts',
  'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts',
  'src/backend/storeManagers/steam/bridgeBottle.ts',
  'src/backend/storeManagers/steam/bridgeBottleLifecycle.ts',
  'src/backend/storeManagers/steam/bridgeKnownFixes.ts',
  'src/backend/storeManagers/steam/bridgeWineTools.ts',
  'src/backend/storeManagers/steam/engine/engineSync.ts',
  'src/backend/storeManagers/steam/engine/pinnedEngine.ts',
  'src/backend/storeManagers/steam/engine/prepareBottle.ts',
  'src/backend/storeManagers/steam/gameBridgeLaunch.ts',
  'src/backend/storeManagers/steam/gameEngineDialogs.ts',
  'src/backend/storeManagers/steam/bridgeInstallDriver.ts',
  'src/backend/storeManagers/storeManagerCommon/games.ts',
  'src/backend/testUtils/testEngineTransport.ts'
]
/**
 * Every non-test importer of `enginewine/tools.ts` (the check is per file, so every row of that file lists them all):
 * the Steam bridge's known fixes (87-56c deleted the still-TS engine's `installRemove`, `services/engineServices.ts`; 88.1-15
 * moved the launcher's DXVK step and installed-packages line into Rust).
 */
const TOOLS_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/bridgeKnownFixes.ts'
]
/**
 * Every non-test importer of `launchrust/builders.ts` (the check is per file, so every row of that file lists them
 * all): the launcher (`launchrust/launcher.ts` since 88.3-16) binds the shims into its members, which the three managers' `launch()` call (88.1-07). The command
 * runner's `wine` binding called three of them from `bootstrap.ts` (88.1-08) until the boot stopped building the TS runner
 * (88.2-21).
 */
const LAUNCH_BUILDER_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/launchrust/launcher.ts'
]
/** Every non-test importer of `launchrust/prepare.ts` (the check is per file): the interim prepare adapters (88.1-15). */
const LAUNCH_PREPARE_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/launchAdapters.ts'
]
/**
 * Every non-test importer of `launchrust/launchUtils.ts` (the check is per file, so every row of that file lists them all):
 * the two sidecar flow registrations that gate on the Epic status (`getEpicGamesStatus` is a native `legendary` channel since
 * 91.1-20, so `runnerAuthFlowRegistration.ts` no longer imports it), the download
 * manager's install and update gates (the legendary library left with the Epic TypeScript, 91.2-14), and the `checkWineBeforeLaunch` adapter (88.1-16).
 */
const LAUNCH_UTILS_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/downloadmanager/utils.ts',
  'src/backend/launchAdapters.ts',
  'src/backend/sidecar/installFlowRegistration.ts',
  'src/backend/sidecar/runnerMiscFlowRegistration.ts'
]
/**
 * Every non-test importer of `launchrust/knownFixes.ts` (the check is per file, so every row of that file lists them
 * all): the three managers' `launch()` and the download manager's install-time fetch (88-12), and the shared
 * launcher's per-launch registry fixes and overlay env (88-13), and the Steam bridge's registry fixes and overlay env
 * (88-14), and the Steam bridge's call site of the opt-in detected-fix report (88-15; the Mach-O check's moved into the
 * Rust owner in 89-19, which sends the report itself).
 */
const KNOWN_FIX_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/downloadmanager/utils.ts',
  'src/backend/storeManagers/nile/games.ts',
  'src/backend/storeManagers/steam/bridgeInstallState.ts',
  'src/backend/storeManagers/steam/bridgeKnownFixes.ts'
]
/**
 * Every non-test importer of `launchrust/knownFixTwins.ts` (the check is per file, so every row of that file lists them
 * all): storeManagerCommon's `withKnownFixEnv` (88-13; the launcher's own reads left with its builders in 88.1-17), and the Steam bridge's known-fix application (the profile and launch-override reads, the
 * env lookup) and the steamclient layer install (the overlay archive reader) (88-14), and the Steam library's
 * synchronous readers (the DRM and macArch known-fix hints, the overlay launch gate; the shared-redist install read
 * them too until 95.1-18 deleted its TS runner) (88-15), and the two build scripts that write and verify overlay archives (`readOverlayTarGz`, `buildOverlayTarGz`),
 * which imported the deleted TS `knownFixOverlayArchive` module until 88-16.
 */
const KNOWN_FIX_TWIN_IMPORTERS: readonly string[] = [
  'meta/buildOverlayArchive.ts',
  'meta/buildSteamClientLayerArchive.ts',
  'src/backend/storeManagers/steam/bridge/drm/steamclientLayerInstall.ts',
  'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts',
  'src/backend/storeManagers/steam/bridgeKnownFixes.ts',
  'src/backend/storeManagers/steam/drmKnownFix.ts',
  'src/backend/storeManagers/steam/macArchKnownFix.ts',
  'src/backend/storeManagers/storeManagerCommon/games.ts'
]
/** Every non-test importer of `enginewine/bottles.ts` (the check is per file, so every row of that file lists them all). */
const BOTTLES_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/bridgeBottleLifecycle.ts',
  'src/backend/storeManagers/steam/engine/engineSync.ts',
  'src/backend/storeManagers/steam/engine/prepareBottle.ts',
  'src/backend/storeManagers/steam/gameBridgeLaunch.ts',
  // 87-65 (F3): shutdownWine routes a CrossOver bottle overlay's Stop to the bottle's wineserver kill.
  'src/backend/utils.ts',
  // 87-70 (F5): removePrefix routes a non-Steam game's own per-game bottle to the crate's removal op.
  'src/backend/utils/uninstaller.ts'
]
/** Every non-test importer of `enginewine/launch.ts` (the check is per file, so every row of that file lists them all). */
const LAUNCH_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/launchEngineStep.ts',
  'src/backend/sidecar/appShellFlowRegistration.ts',
  'src/backend/storeManagers/nile/setup.ts'
]
/**
 * Every non-test importer of `enginewine/decision.ts` (the check is per file, so every row of that file lists them all):
 * the Steam launch and its engine adapter (87-54) and the CrossOver bin-dir lookup (87-55); the still-TS decision module
 * that took its types from here went with the engine directory in 87-56c.
 */
const DECISION_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/enginewine/state.ts',
  'src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts',
  // 90.2-25: bridge/bridgeLaunchRoute.ts left the list with launchBridgeRoute (its bottled-Steam CrossOver pre-flight);
  // Rust's steamlaunch_play answers crossover-required itself.
  'src/backend/storeManagers/steam/engine/crossoverBinDir.ts',
  'src/backend/storeManagers/steam/engine/engineDecisionReply.ts',
  'src/backend/storeManagers/steam/engine/steamEngineDeps.ts',
  'src/backend/storeManagers/steam/gameBridgeLaunch.ts',
  'src/backend/storeManagers/steam/gameEngineDialogs.ts',
  'src/backend/storeManagers/steam/bridgeInstallDriver.ts'
]
/**
 * Every non-test importer of `enginewine/runTool.ts` (the check is per file, so both rows list them): the one `RunTool`
 * factory over the two shims (87-55) and the pinned-engine download's cancel (87-56a, one cancel registry).
 */
const RUN_TOOL_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/engine/pinnedEngine.ts',
  'src/backend/storeManagers/steam/engine/rustRunTool.ts'
]
/**
 * Every non-test importer of `enginewine/toolSettings.ts` (the check is per file, so every row of that file lists them
 * all): the Winetricks and Run EXE target, the sideload Run installer's pending install and the Steam Wine-tool engine
 * (87-56a).
 */
const TOOL_SETTINGS_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/services/gameCommandFacts.ts',
  'src/backend/services/winetricksTarget.ts',
  'src/backend/storeManagers/steam/bridgeWineTools.ts'
]
/**
 * Every non-test importer of `enginewine/fallback.ts` (the check is per file): the Steam first-need download wrapper
 * (87-56a).
 */
const FALLBACK_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/engine/pinnedEngine.ts'
]
/**
 * Every non-test importer of `enginewine/state.ts` (the check is per file, so every row of that file lists them all): the
 * Steam launch, its overlay policy and the wine launch that publishes the overlay exit notice.
 */
const STATE_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts',
  // 96.2-14: the session reactions publish the overlay exit notice from Rust's session events (97 residue).
  'src/backend/storeManagers/steam/bridge/bridgeSessionReactions.ts',
  'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts'
]
// 88.3-12: the importers of `launchrust/funnel.ts`, every one counted per file. The Launcher's `launchEventCallback` (in
// `launchrust/launcher.ts` since 88.3-16) calls `launchRun`; the sidecar's `frontendReady` handler calls `announceReadoptedGames`.
const FUNNEL_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/launchrust/launcher.ts',
  'src/backend/sidecar/appShellFlowRegistration.ts'
]

// 88.3-18: the importers of `launchrust/flights.ts`, every one counted per file. 90.2-24: the router's bridge branch
// (`bridge/bridgeLaunchRoute.ts`) calls `launchFlightEnd` on the flight Rust adopted for it. 90.2-25: the app runtime left
// the list with the `createRustLaunchFlights` glue it built, deleted with the `begin` and `wait` shims.
const FLIGHTS_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/storeManagers/steam/bridge/bridgeLaunchRoute.ts'
]

// 88.3-16: the importers of `launchrust/launcher.ts`, every one counted per file. `createStoreManagers` builds the launcher, the
// service types name its interface and the prepare adapters read its deps (88.3-17 deleted the test-facing TS funnel that extended them). 91.1-13 added the legendary oracle launch rig as an importer; it was deleted with the Epic TypeScript (91.2-14, 91.2-29).
const LAUNCHER_IMPORTERS: readonly string[] = [
  'src/backend/launchAdapters.ts',
  'src/backend/services/types.ts',
  'src/backend/storeManagers/index.ts',
  // 92.2-10: the nile oracle launch rig names the `Launcher` type (goes with nile in 92.3).
  'src/backend/testUtils/nileOracle/launchRig.ts'
]

// 88.3-13: the importers of `launchrust/raise.ts`, every one counted per file. The sidecar bootstrap builds the raiser, and the
// service types name its interface, and the test services' recording fake names the type. (88.3-20: the Steam bottle monitor and
// the bottled-Steam launch imported it too; both were deleted in 96.3-16.)
const RAISE_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/services/types.ts',
  'src/backend/sidecar/bootstrap.ts',
  'src/backend/testUtils/testAbortRegistry.ts'
]

// 88.2-16: the importers of `launchrust/runner.ts`, every one counted per file. The adapter calls `runnerCall`. 88.2-19: the
// sidecar bootstrap imports `gamesRunning` and `trackedKillAll` for the quit handler (D-27). 88.2-20: `handlers.ts` imports
// `registerLaunchManagerHooks` to answer the shell's hook calls. 88.2-21: the bootstrap also builds the kill-aware stream
// table and the abort forwarding (`runnerKill`, `runnerAbort`), `handlers.ts` registers the output listener,
// and the spawnAsync adapter calls `spawnAsyncRun` and `runnerKill`. 88.2-22: the legendary, nile and sideload managers' `stop()`
// calls `trackedKill`, and gog's launch and the launcher's folder-missing prompt call `askForceUninstall`. 91.1-13 added the legendary
// oracle launch rig as an importer (it recorded the TS launch); the rig was deleted with the Epic TypeScript (91.2-14, 91.2-29).
const RUNNER_SHIM_IMPORTERS: readonly string[] = [
  'src/backend/runnerAdapter.ts',
  'src/backend/sidecar/bootstrap.ts',
  'src/backend/sidecar/handlers.ts',
  'src/backend/spawnAsync.ts',
  // 92.1-10: the GOG router's stop() (`trackedKill`; constructed from here on, deleted in 98 with the router pair).
  'src/backend/storeManagers/gog/router/gogRouterGame.ts',
  // 91.2-11: the Epic router's stop() (`trackedKill`).
  'src/backend/storeManagers/legendary/router/legendaryRouterGame.ts',
  'src/backend/storeManagers/nile/games.ts',
  'src/backend/storeManagers/sideload/games.ts',
  // 92.2-04/92.2-10: the nile oracle's scripted runner and launch rig record what the TS asks the runner shim; they go with
  // the nile TypeScript in 92.3.
  'src/backend/testUtils/nileOracle/launchRig.ts',
  'src/backend/testUtils/nileOracle/scriptedRunner.ts'
]

// 91.1-13: the importers of `launchrust/funnelHooks.ts`: the runner shim, and the legendary oracle launch rig (91.1-05) that
// answers the funnel ops the way the TS funnel did.
const FUNNEL_HOOK_IMPORTERS: readonly string[] = [
  'src/backend/launchrust/runner.ts',
  // 92.2-10: the nile oracle launch rig answers the funnel hooks the same way (goes with nile in 92.3).
  'src/backend/testUtils/nileOracle/launchRig.ts'
]

/**
 * Rows are added by the plan that creates the survivor, in the same commit. Each row needs its file,
 * name, shape and callers; shims and resolvers a channel; twins and views a vectors test.
 */
export const SCHEDULE: readonly ScheduleRow[] = [
  // 87-18 (D-15): the launcher's pre-launch runtime step. Phase 88 moves launch into Rust and deletes both.
  // 87-20 (D-15): the wine manager. The `releasesInfoReady` listener's shim goes with the config in Phase 98. `callers`
  // lists every importer of the file (the check is per file), so each row names the same set (87-26: config.ts no longer
  // imports it, the empty-list refresh inside `getAlternativeWine` is Rust's own). 88.1-17 deleted `installWineVersion`
  // and `listWineReleases` with `downloadDefaultWine` (the wine self-heal is Rust's since 88.1-16), which also took
  // `utils.ts` off the importer list; 88.1-19 deleted `updateWineVersionInfos` (no TS caller left) with its channel.
  {
    name: 'wineReleasesInfoReady',
    file: 'src/backend/enginewine/wineManager.ts',
    shape: 'shim',
    channel: 'RUST_WINE_RELEASES_INFO_READY',
    callers: ['src/backend/sidecar/engineWineResolvers.ts'],
    // Only caller: the `releasesInfoReady` listener in engineWineResolvers.ts:426, emitted by utils/releases.ts; not a launch path, so it goes with the resolvers in 98 (88-02, RESEARCH open question 8).
    deletedBy: 98
  },
  // 87-24 (D-15, D-22): the wine core. `validWine` was its one async TS reach; its last caller was the TS command runner's
  // binding, so 88.2-24 deleted the shim (`enginewine/wineCore.ts`) with the runner. The renderer's `wine.isValidVersion` is native.
  // 87-26 (D-15, D-22): wine discovery. `discoverAlternativeWine` is the one async TS reach into the Rust discovery
  // (config.ts's `getAlternativeWine`, which utils.ts and the Steam install form call), deleted with the config in
  // Phase 98. The intra-phase `discoverCrossover` shim (`enginewine/intraPhase.ts`, for the still-TS engine's CrossOver
  // locator) went with the engine TS in 87-56c.
  {
    name: 'discoverAlternativeWine',
    file: 'src/backend/enginewine/wineDiscovery.ts',
    shape: 'shim',
    channel: 'RUST_WINE_DISCOVER_ALTERNATIVES',
    callers: ['src/backend/config.ts'],
    deletedBy: 98
  },
  // 87-31 (D-17): the online monitor's status, written through to `EngineCtx.online` at boot and on every
  // change. The monitor itself (the probing) stays TS until the config and its callers move in Phase 98.
  {
    name: 'setEngineOnline',
    file: 'src/backend/enginewine/engineOnline.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_SET_ONLINE',
    callers: ['src/backend/sidecar/bootstrap.ts'],
    deletedBy: 98
  },
  // 87-42 (D-03, D-15): the bottle shims. The engine switch is one typed call into Rust; the TS callbacks became values
  // and the pin download, the status update and the selection view are `steam/engine/prepareBottle.ts`'s work around it.
  // The Steam launch, the DRM launch, the install's redist step and the still-TS launch step call it through
  // `prepareBottle`; Phase 96 moves the last Steam callers into Rust and deletes the shim.
  {
    name: 'prepareBottleForEngine',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_BOTTLE_PREPARE',
    callers: BOTTLES_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/engine/prepareBottle.ts, whose prepareBottle bridgeInstallDriver.ts (98) calls beside the launch head's bridge/bridgeLaunchNotices.ts and gameEngineDialogs.ts (97); the driver decides.
    deletedBy: 98
  },
  // 87-42 (D-03, D-15): the rest of the bottle shims. Each is one typed call; the callers are the bridge's bottle
  // lifecycle, the launch and the still-TS engine files that reach Rust through `engine/engineSync.ts` and the files
  // listed. `callers` is every importer of the file (the check is per file). 96.1-09 (OD-2) deleted the five that existed
  // only for the TS bridge provision (the fallback creation and its cancel, the created-bottle removal and the two creation
  // markers) with `engine/fallbackBottleCall.ts`; the Rust engine ops behind them stay for the in-process BridgeEngine.
  {
    name: 'killBottleWineServerWith',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_BOTTLE_KILL_WINESERVER',
    callers: BOTTLES_SHIM_IMPORTERS,
    // 96.1-08 (OD-2): its bridge caller left (the stop family is `steambridge_bottle_stop` now). The last caller is
    // `shutdownWine` in `utils.ts`, the non-Steam CrossOver overlay Stop, which ports with the 98 shell cutover.
    deletedBy: 98
  },
  // 96.3-15: `requestBottleReap` (the one-call shim of the reap op) went with its last caller, `bridgeBottleReap.ts`, and the
  // setup it served; the Rust lifecycle reaps in process. The op itself, `engine_bottle_reap_survivors`, lost its channel in 96.4-06.
  // 87-70 (F5, the user's 2026-11-24 gap decision 5): the non-Steam uninstall removes a game's own per-game bottle
  // through the crate op. Its one caller is `utils/uninstaller.ts` `removePrefix`, which serves every non-Steam
  // runner; no ROADMAP section names that file (Phase 91 ports Epic and Phase 92 GOG, Amazon and sideload, each as
  // "uninstall a game"), so it goes with the join phase, 98, like the other shims whose callers have no single owner.
  {
    name: 'removeGameBottle',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_BOTTLE_REMOVE_PER_GAME',
    callers: BOTTLES_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 95.1-15 (D-06): the Steam bridge's per-game bottle removal. `library/acfState.ts` (96) is its last live caller, so
  // it goes with that phase.
  {
    name: 'removeBridgeBottle',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_BOTTLE_REMOVE_BRIDGE',
    callers: BOTTLES_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/bridgeBottleLifecycle.ts, the bottle lifecycle adapter under the install driver.
    deletedBy: 98
  },
  {
    name: 'reconcileBottleEngineMarker',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_BOTTLE_RECONCILE_MARKER',
    callers: BOTTLES_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds steam/gameBridgeLaunch.ts, the launch head, as its only caller.
    deletedBy: 97
  },
  {
    name: 'clearEngineSelection',
    file: 'src/backend/enginewine/bottles.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_SELECTION_CLEAR',
    callers: BOTTLES_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchNotices.ts and steam/engine/engineSync.ts (called only by the launch head), the launch head's engine step.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/bridgeLaunchNotices.ts and engine/engineSync.ts (which only bridgeLaunchNotices.ts, gameBridgeLaunchGate.ts and gameBridgeWineLaunch.ts import); 97-09 ported it to `EnginePorts::clear_selection`.
    deletedBy: 97.3
  },
  // 87-52 (D-01, D-15): the launch shims. The launcher and the GOG and Amazon setup run the engine step of a non-Steam
  // launch in Rust through `launchEngineStep.ts` (which narrows the reply and writes its lines) while Phase 88 still builds
  // the argv and the environment in TS. The launcher's own arm of the deadline goes away with its launch (88); the setup
  // runs, and the settings reads of every store manager. `selectEngineForLaunch` and `endEngineLaunch` are called only by
  // `runLaunchEngineStep` in `launchEngineStep.ts` (its one caller is `nile/setup.ts`), so they go in 92.3 with the Amazon setup
  // (re-derived at 92.2-01; the plan said 98 for the file). `getLaunchSettings` outlives them: `launchSettingsFor` in the same file is
  // still called by `legendaryRouterGame.ts` and `gogRouterGame.ts`'s `getGame` legs (98, 92-02 flag F-L).
  {
    name: 'selectEngineForLaunch',
    file: 'src/backend/enginewine/launch.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_LAUNCH_SELECT',
    callers: LAUNCH_SHIM_IMPORTERS,
    deletedBy: 92.3
  },
  {
    name: 'endEngineLaunch',
    file: 'src/backend/enginewine/launch.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_LAUNCH_END',
    callers: LAUNCH_SHIM_IMPORTERS,
    deletedBy: 92.3
  },
  {
    name: 'getLaunchSettings',
    file: 'src/backend/enginewine/launch.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_LAUNCH_SETTINGS_GET',
    callers: LAUNCH_SHIM_IMPORTERS,
    // 92-02 flag F-L, resolved at 92.2-01 by a move to 98: reached through `launchSettingsFor`, which `legendaryRouterGame.ts` (98)
    // still calls (the cross-runner router keeps a Steam leg until 98, H2).
    deletedBy: 98
  },
  // 87-53 (D-02): the renderer's `dialogDisplayed` send is still the app shell's, so an ack id Rust's engine dialogs
  // issued (the `engine:` prefix) is forwarded to Rust by the shell registration until the dialogs move native (98).
  {
    name: 'engineDialogDisplayed',
    file: 'src/backend/enginewine/launch.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_DIALOG_DISPLAYED',
    callers: LAUNCH_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 87-54 (D-03, D-15): the Steam bridge's engine decisions. The bridge gathers the stored override, the monitor's phase
  // and the wine-binary hints as values (`steamEngineFacts`), makes one call, and narrows the reply
  // (`engineDecisionReply.ts`); Phase 96 moves the bridge's launch into Rust and deletes the shims.
  {
    name: 'decideLaunchEngine',
    file: 'src/backend/enginewine/decision.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_DECIDE_LAUNCH',
    callers: DECISION_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridge/bridgeLaunchNotices.ts (97) and bridgeInstallDriver.ts (98); the install driver decides.
    deletedBy: 98
  },
  {
    name: 'decideCreationEngine',
    file: 'src/backend/enginewine/decision.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_DECIDE_CREATION',
    callers: DECISION_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts, the install driver, as its only caller.
    deletedBy: 98
  },
  {
    name: 'preflightCrossover',
    file: 'src/backend/enginewine/decision.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_PREFLIGHT_CROSSOVER',
    callers: DECISION_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds steam/gameBridgeLaunch.ts, the launch head, as its only caller.
    deletedBy: 97
  },
  {
    name: 'isCrossoverMissing',
    file: 'src/backend/enginewine/decision.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_IS_CROSSOVER_MISSING',
    callers: DECISION_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchNotices.ts and gameEngineDialogs.ts (called only by the launch head).
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/bridgeLaunchNotices.ts and gameEngineDialogs.ts (which only bridgeLaunchNotices.ts and gameBridgeLaunch.ts import); 97-09 ported it to `EnginePorts::is_crossover_missing`.
    deletedBy: 97.3
  },
  // 87-55 (D-04, D-15): where CrossOver's bin directory is. The bridge's call sites (`steam/engine/crossoverBinDir.ts`, which
  // folds a rejection into "not installed" as the TS locator did) and the app shell's App Management probe ask Rust; the
  // sync fast path `bottle.ts` reads inline is the twin `crossoverBinDirSync` (87-56b). Phase 98 moves the lookup's last
  // callers (the App Management probe, with the settings flows) into Rust.
  {
    name: 'resolveCrossoverBinDir',
    file: 'src/backend/enginewine/decision.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_CX_RESOLVE_BIN_DIR',
    callers: DECISION_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 87-54 (D-03, D-15): the Steam bridge's engine-state writes. The launch records what it used (`recordLaunchDecision`,
  // with the bridge's facts as values) and the overlay setup and exit notices are pushed over the last state; Rust
  // pushes `engineStateChanged` itself. Phase 96 moves the launch's decision record, Phase 97 the overlay's notices.
  {
    name: 'recordLaunchDecision',
    file: 'src/backend/enginewine/state.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_STATE_RECORD_DECISION',
    callers: STATE_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchNotices.ts, the launch head, as its only caller.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds only bridge/bridgeLaunchNotices.ts; 97-09 ported it to `EnginePorts::record_decision`.
    deletedBy: 97.3
  },
  {
    name: 'publishOverlayNotice',
    file: 'src/backend/enginewine/state.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE',
    callers: STATE_SHIM_IMPORTERS,
    deletedBy: 97
  },
  {
    name: 'publishOverlayExitNotice',
    file: 'src/backend/enginewine/state.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_STATE_PUBLISH_OVERLAY_EXIT_NOTICE',
    callers: STATE_SHIM_IMPORTERS,
    deletedBy: 97
  },
  // 87-54 (D-17, D-24): a Steam bridge launch's deadline rows (`armBridgeDeadline`, `cancelBridgeDeadline`, `bridgeDeadlines`) were
  // deleted in 96.2-20 with `enginewine/deadline.ts`: Rust's session owns the deadline and its effects (96.2-05).
  // 87-55 (D-03, Pitfall 10): the Steam bridge's tool runs. The `RunTool` call signature `(tool, args, {timeoutMs, signal})`
  // is kept by `steam/engine/rustRunTool.ts`, which names each run with a cancel id and sends `engine_cancel` for it when
  // the signal aborts; Phase 97 moves the bridge's runner setup into Rust and deletes the shims.
  {
    name: 'rustRunTool',
    file: 'src/backend/enginewine/runTool.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_RUN_TOOL',
    callers: RUN_TOOL_SHIM_IMPORTERS,
    deletedBy: 97
  },
  {
    name: 'cancelRunTool',
    file: 'src/backend/enginewine/runTool.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_CANCEL',
    callers: RUN_TOOL_SHIM_IMPORTERS,
    deletedBy: 97
  },
  // 87-56a (D-03, D-23): the settings a Wine tool acts on for a game. Rust reads the live selection and the per-launch
  // overlay from its own registry, so a Winetricks apply or a Run EXE during a live fallback-engine launch acts on the
  // launch's engine. `services/winetricksTarget.ts` narrows the reply; Phase 98 moves the config reads it gathers into Rust.
  {
    name: 'resolveEngineToolSettings',
    file: 'src/backend/enginewine/toolSettings.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_RESOLVE_TOOL_SETTINGS',
    callers: TOOL_SETTINGS_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 87-56a: the engine an id runs on, for the Steam Wine-tool path (`steam/bridgeWineTools.ts`).
  {
    name: 'resolveNonCrossoverEngine',
    file: 'src/backend/enginewine/toolSettings.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_NON_CROSSOVER_ENGINE',
    callers: TOOL_SETTINGS_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 87-56a (D-01, D-10): the Steam first-need pinned-engine download. `steam/engine/pinnedEngine.ts` names each run with a
  // cancel id and sends `engine_cancel` for it when the signal aborts; Rust sends the `engine-download` statuses itself.
  {
    name: 'ensureFallbackEngine',
    file: 'src/backend/enginewine/fallback.ts',
    shape: 'shim',
    channel: 'RUST_ENGINE_FALLBACK_ENSURE',
    callers: FALLBACK_SHIM_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/engine/pinnedEngine.ts (ensurePinnedEngineThroughRust), reached through ensureBuiltInEngineForInstall, which steamRouter.ts and bridgeInstallDriver.ts (98) call; the router decides.
    deletedBy: 98
  },
  // 87-42 (D-24): the engine selection view, the write-through mirror of Rust's registry. The sync bridge reads
  // (`getBridgeBottleSettings` and the launch settings) stay sync; `registerEngineSelectionView` installs the one
  // `engineSelectionChanged` listener Rust's own registry changes reach it through.
  {
    name: 'engineSelectionView',
    file: 'src/backend/enginewine/selectionView.ts',
    shape: 'view',
    vectors: 'src/backend/enginewine/__tests__/selectionView.test.ts',
    wiring: ['registerEngineSelectionView'],
    callers: [
      'src/backend/sidecar/handlers.ts',
      'src/backend/storeManagers/steam/bridgeBottle.ts',
      'src/backend/storeManagers/steam/bridgeBottleLifecycle.ts',
      'src/backend/storeManagers/steam/bridgeWineTools.ts',
      'src/backend/storeManagers/steam/engine/engineSync.ts',
      'src/backend/storeManagers/steam/engine/prepareBottle.ts',
      // 90.2-16: moved out of gameLaunch.ts and gameLaunchOverlay.ts. 96.2-20: `bridgeLaunchNotices.ts` read the view only in
      // the fired-deadline callback, deleted with it.
      'src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts',
      // 87-56c: the test transport empties the view per test.
      // 96.2-18: the 96-25 deadline and Stop recorder (`sessionRig.ts`) retired with the TS it recorded.
      'src/backend/testUtils/testEngineTransport.ts',
      // 97.2-10: the overlay recorder rig (`overlayRig.ts`, 97.2-02/04) reads the view for the TS overlay preparation it
      // records. It records the overlay the 97.3 cutover deletes, so it goes with it.
      'src/backend/testUtils/steamBridgeOracle/overlayRig.ts'
    ],
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts (98), beside the launch head's launchOverlay.ts, bridgeBottle.ts and engine/engineSync.ts (97); the lifecycle adapter decides.
    deletedBy: 98
  },
  // 87-34 (D-23): the DXVK family's resolvers. `toggleDXVK` is the first, registered by
  // `registerEngineWineResolvers` (named in `wiring`, one owner, D-06); the TS-only input is the game's merged
  // settings. Phase 98 deletes the resolvers with the config and the game-config store they read.
  {
    name: 'toggleDXVK',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['gameSettings'],
    channel: 'RUST_WINE_DXVK_INSTALL_REMOVE',
    wiring: ['registerEngineWineResolvers'],
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  {
    name: 'toggleDXVKNVAPI',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['gameSettings'],
    channel: 'RUST_WINE_DXVK_INSTALL_REMOVE',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  {
    name: 'toggleVKD3D',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['gameSettings'],
    channel: 'RUST_WINE_DXVK_INSTALL_REMOVE',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  // 87-52 (D-23): the renderer's `getEngineState`. TypeScript gathers the library's native and Browser facts and a Steam
  // title's bridge facts as one request value, then makes the one typed call; Rust derives the rest. Phase 98 deletes it
  // with the config and the library it reads.
  {
    name: 'getEngineState',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['request'],
    channel: 'RUST_ENGINE_STATE_GET',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  // 87-34 (D-15): the DXVK shim. The launcher's DXVK step and the Steam bridge's known fixes reach the Rust op through it
  // (the still-TS engine's `installRemove` went with `services/engineServices.ts` in 87-56c); Phase 88
  // moves launch into Rust and deletes it.
  // 87-35 (D-15): the Winetricks shims. The launcher's known-fix install and its installed-packages log line, and the
  // Steam bridge's known fixes, reach the Rust Winetricks ops through them with the settings they already hold; Phase
  // 88 moves launch into Rust and deletes them. `callers` is every importer of the file (the check is per file).
  {
    name: 'winetricksInstallVerbs',
    file: 'src/backend/enginewine/tools.ts',
    shape: 'shim',
    channel: 'RUST_WINE_WINETRICKS_INSTALL',
    callers: TOOLS_SHIM_IMPORTERS,
    // The Steam bridge still calls it (bridgeKnownFixes.ts:290), so it outlives 88.1's launcher.ts:1198 caller and goes with the bridge in 97 (88-02).
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds enginewine/tools.ts (its own file) and bridgeKnownFixes.ts; 97-07 ported its caller to `KnownFixPorts::winetricks_install` behind `head::known_fixes::apply`.
    deletedBy: 97.3
  },
  // 87-35 (D-23): the Winetricks family's resolvers, registered by the same `registerEngineWineResolvers`. The
  // TS-only input is the Wine environment a game's tools act on (`target`: the tool settings or the reason there are
  // none, decided by `services/winetricksTarget.ts` from the game config, the live launch selection and the bottle
  // markers); Phase 98 deletes the resolvers with the config and the engine state those read.
  {
    name: 'winetricksApply',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['target'],
    channel: 'RUST_WINE_WINETRICKS_APPLY',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  {
    name: 'winetricksAvailable',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['target'],
    channel: 'RUST_WINE_WINETRICKS_AVAILABLE',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  {
    name: 'winetricksInstalled',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['target'],
    channel: 'RUST_WINE_WINETRICKS_INSTALLED',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  // Every resolver row now lists `launcher.ts` among its callers: it imports `engineWineResolvers.ts` for
  // `runWineCommandForGame` (87-36), and the importer check is per file.
  // 87-36 (D-23): the wine command on a game. `facts` is the game's library entry and tool settings
  // (`services/gameCommandFacts.ts`: the native flag, the folder and install path, the Steam eligibility and the
  // resolved settings or the reason there are none); every guard, the command-shape check and the spawn are Rust's.
  // The renderer's channel and the launcher's known-fix `runInPrefix` step both call it. Phase 98 deletes it with the
  // library and the config those read.
  {
    name: 'runWineCommandForGame',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['facts'],
    channel: 'RUST_WINE_RUN_COMMAND_FOR_GAME',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  // 87-36 (D-23): the renderer's `runWineCommand` (`command` is the payload with the global settings spread under its
  // `gameSettings`) and the Wine tool buttons' `callTool` (`facts` as above; the GOG offline-installer check, the
  // library push and the `done` status run in the registration after it, in the TS order). Phase 98 deletes both with
  // the config and the library they read; the TS command runner's `runWineCommand` twin went in 88.2-24.
  {
    name: 'runWineCommand',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['command'],
    channel: 'RUST_WINE_RUN_COMMAND',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  {
    name: 'callTool',
    file: 'src/backend/sidecar/engineWineResolvers.ts',
    shape: 'resolver',
    inputs: ['facts'],
    channel: 'RUST_WINE_TOOL_CALL',
    callers: ['src/backend/sidecar/handlers.ts'],
    deletedBy: 98
  },
  // 87-26 (D-22 deviation, for the checker and the operator): `getDefaultWineBinary` is read synchronously by
  // `getFactoryDefaults` in config.ts before any rustInvoke transport exists, so it cannot become an async shim over
  // the Rust `default_wine_from_path`; it stays as a twin pinned to the shared `default_wine.json` vectors that
  // `golden_discovery.rs` replays against the Rust side, and goes with the config in Phase 98.
  {
    name: 'getDefaultWineBinary',
    file: 'src/backend/utils/compatibility_layers.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/defaultWineTwin.test.ts',
    callers: COMPATIBILITY_LAYERS_IMPORTERS,
    deletedBy: 98
  },
  // 87-24 (D-22 deviation): the command runner's `runWineCommand` was a scheduled twin (`createCommandRunner`) pinned to the
  // `wine_command` goldens. 88.2-24 deleted it with its vectors test (`wineCore.oracle.test.ts`) and the test-only env copy; the
  // goldens stay and `gamelib-wine`'s `golden_wine_core` replays them.
  // 87-28 (D-24 extended, for the checker and the operator): the non-bridge sync pure helpers of the engine
  // configuration. They are called synchronously from the launch paths (`engineKeyFor`: launcher.ts and the five
  // games.ts, Phase 92.1 for gog's and 92.3 for the rest) and from the settings and install flows' engine-override validation (Phase 98), so they
  // cannot become async shims; each lives once in `enginewine/twin.ts`, pinned to Rust by the shared
  // `engine_twin.json` vectors that `twinVectors.test.ts` and `gamelib-engine`'s `twin_vectors.rs` both replay.
  // `callers` is every importer of the file (the check is per file). `perGameBottleName` is the naming rule the
  // bottle functions share; it was an intra-phase row until 87-56c deleted the engine TS that called it and made it private.
  {
    name: 'engineKeyFor',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 92-02 flags F-L and F-S, resolved at 92.2-01 by a move to 98: gog (92.1), nile, sideload and `storeManagerCommon` leave by 92.3,
    // but callers outlive it: `legendaryRouterGame.ts` and `gogRouterGame.ts` (98), `steam/engine/engineSync.ts` (96, the bottle
    // lifecycle) and `sidecar/engineWineResolvers.ts` (98, the settings validation above). The latest is 98.
    deletedBy: 98
  },
  // 87-55 (D-24): the engine selection's two pure helpers, which the bridge calls inline (a type guard in the bottle and
  // launch code, the launch-log line in the deadline handler). Rust owns them as `EngineSelection::engine` and
  // `log_label`; `selection_twin.json` pins the two sides (`twinVectors.test.ts` and `twin_vectors.rs`). They go with the
  // bridge's launch in Phase 96.
  {
    name: 'isNonCrossover',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeBottleLifecycle.ts and bridgeInstallDriver.ts (98), beside the launch head's bridgeLaunchNotices.ts, launchOverlay.ts, bridgeBottle.ts and engine/engineSync.ts (97); the install driver decides.
    deletedBy: 98
  },
  {
    name: 'engineLogLabel',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds steam/engine/engineSync.ts, which only the launch head (bridgeLaunchNotices.ts, gameBridgeLaunchGate.ts, gameBridgeWineLaunch.ts) imports.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds only engine/engineSync.ts, which only bridgeLaunchNotices.ts, gameBridgeLaunchGate.ts and gameBridgeWineLaunch.ts import; 97-09 ported it to `EngineSelection::log_label`.
    deletedBy: 97.3
  },
  {
    name: 'isWritableEngineOverride',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'importEngineSettings',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'getPerGameBottleNameFor',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    deletedBy: 98
  },
  // 87-39 (D-24): the bridge's sync pure bottle helpers, moved out of `bottlePrimitives`, `engineSwitch` and
  // `fallbackEngine` into `enginewine/twin.ts` and pinned to the Rust `bottles::paths`, `bottles::marker`,
  // `bottles::pin_marker`, `engines` and `tool_settings` by the shared `bottle_twin.json` vectors that
  // `twinVectors.test.ts` and `twin_vectors.rs` both replay. The launch path and the bridge call them inline, so
  // they stay synchronous until Phase 96 moves the Steam bridge; `ENGINE_PINS` and `pinById` read the
  // `common/enginePins.json` the Rust crate reads. The helpers the marker
  // writers and pinned-engine installer shared with the readers were intra-phase rows until 87-56c deleted their callers
  // and made them private (the plan named ten rows).
  {
    name: 'getBottleDir',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/bottle.ts (its createSteamBottle is wired at sidecar/bootstrap.ts, 98) beside the launch head's directLaunchBridge.ts, drm/*, bridgeBottle.ts, bridgeKnownFixes.ts and gameBridgeLaunch.ts (97); the boot wiring decides.
    deletedBy: 98
  },
  {
    name: 'sanitizeBottleName',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/drm/stageDrmBottle.ts, the DRM launch setup (97), as its only caller.
    deletedBy: 97
  },
  {
    name: 'isBottleProvisioned',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/bottle.ts (createSteamBottle, wired at sidecar/bootstrap.ts, 98) and bridgeBottle.ts (97); the boot wiring decides.
    deletedBy: 98
  },
  {
    name: 'buildFallbackGameSettings',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts (98), beside bridgeBottle.ts (97) and bridgeWineTools.ts; the install driver decides.
    deletedBy: 98
  },
  {
    name: 'readBottleEngineMarkerKind',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeWineTools.ts (reached from services/gameCommandFacts.ts and winetricksTarget.ts, imported by sidecar/, 98), beside the launch head's bridgeLaunchNotices.ts and gameEngineDialogs.ts (97); the sidecar decides.
    deletedBy: 98
  },
  {
    name: 'readBottleEngineMarkerSummary',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/engine/prepareBottle.ts, whose prepareBottle bridgeInstallDriver.ts (98) calls; the install driver decides.
    deletedBy: 98
  },
  {
    name: 'restoreNeedsAbsentPin',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 97. The importer pass finds bridge/bridgeLaunchNotices.ts, engine/offlineRefusal.ts and gameEngineDialogs.ts, all reached only from the launch head.
    // 97-11 (D-01, D-03): 97 -> 97.3. The importer pass finds bridge/bridgeLaunchNotices.ts and gameEngineDialogs.ts (and engine/offlineRefusal.ts, reached only from those two); 97-09 ported it to `EnginePorts::pin_facts`.
    deletedBy: 97.3
  },
  {
    name: 'isPinnedEngineInstalled',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/engine/pinnedEngine.ts (pinnedEngineReader, which bridgeWineTools.ts reaches from the sidecar services, 98), beside the launch head's bridgeLaunchNotices.ts and gameEngineDialogs.ts (97); the sidecar decides.
    deletedBy: 98
  },
  {
    name: 'ENGINE_PINS',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds bridgeInstallDriver.ts and steam/engine/prepareBottle.ts (98), beside the launch head's bridgeLaunchNotices.ts and gameEngineDialogs.ts (97); the install driver decides.
    deletedBy: 98
  },
  {
    name: 'pinById',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds steam/engine/prepareBottle.ts, whose prepareBottle bridgeInstallDriver.ts (98) calls; the install driver decides.
    deletedBy: 98
  },
  // 87-56b (D-24): the Steam bottle's synchronous CrossOver read and the override grammar. Rust owns them as
  // `CrossoverLocator::resolve_bin_dir_sync` and `ids::parse_engine_override`; `bottle_twin.json` and
  // `override_twin.json` pin the two sides (`twinVectors.test.ts` here, `twin_vectors.rs` in Rust). The first goes
  // with the bridge's launch in Phase 96, the second with the settings and install flows in Phase 98.
  {
    name: 'crossoverBinDirSync',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    // 96.4-05 (D-03, D-964-01): 96.4 -> 98. The importer pass finds sidecar/bootstrap.ts, the boot wiring, as its only caller.
    deletedBy: 98
  },
  {
    name: 'parseEngineOverride',
    file: 'src/backend/enginewine/twin.ts',
    shape: 'twin',
    vectors: 'src/backend/enginewine/__tests__/twinVectors.test.ts',
    callers: ENGINE_TWIN_IMPORTERS,
    deletedBy: 98
  },
  // 88-12 (D-01, D-03): the known-fix shims. The managers keep their `launch()` until 91, 92.1 and 92.3 and read the game's
  // known-fix launch overrides from Rust through this shim (legendary leaves in 91, gog in 92.1 and nile in 92.3, so the row
  // goes with the last of them; its one remaining caller is `nile/games.ts`, re-derived at 92.2-01); `settleKnownFixLaunchOverrides` narrows the untyped answer. `callers` is every importer.
  {
    name: 'readKnownFixLaunchOverrides',
    file: 'src/backend/launchrust/knownFixes.ts',
    shape: 'shim',
    channel: 'RUST_KNOWNFIX_LAUNCH_OVERRIDES',
    callers: KNOWN_FIX_SHIM_IMPORTERS,
    deletedBy: 92.3
  },
  // 88-12 (D-01, D-03): the download manager's fire-and-forget remote fixes fetch at install time. It is called from
  // `downloadmanager/utils.ts`, which the download manager's own phase (93) deletes.
  {
    name: 'fetchRemoteKnownFixes',
    file: 'src/backend/launchrust/knownFixes.ts',
    shape: 'shim',
    channel: 'RUST_KNOWNFIX_FETCH_REMOTE',
    callers: KNOWN_FIX_SHIM_IMPORTERS,
    deletedBy: 93
  },
  // 88-13 (D-03): the launcher's per-launch tier-2 registry fixes and overlay env. `prepareWineLaunch` awaits both; 88.1
  // moves `prepare_wine_launch` into Rust, which calls the two ops in-process, so both rows go with it
  // (`settleKnownFixRegistry` and `settleKnownFixOverlayEnv` keep a rejected call from failing the launch).
  // 88-14 (D-03): the Steam bridge's registry fixes and overlay env. `applySteamBridgeKnownFixes` awaits both inside its
  // existing async body (`settleKnownFixRegistry` and `settleKnownFixOverlayEnv` keep a rejected call from failing a
  // launch). The bridge's known-fix application is TS until 97 deletes the bridge's TS known-fix modules, so both rows go
  // with it.
  {
    name: 'applyRegistryFixes',
    file: 'src/backend/launchrust/knownFixes.ts',
    shape: 'shim',
    channel: 'RUST_KNOWNFIX_APPLY_REGISTRY',
    callers: KNOWN_FIX_SHIM_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds bridgeKnownFixes.ts (the file's other importers call other rows); 97-07 ported its caller to `head::known_fixes::apply`, which runs `gamelib_knownfix::registry::apply_registry_fixes` in process.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'resolveKnownFixOverlayEnv',
    file: 'src/backend/launchrust/knownFixes.ts',
    shape: 'shim',
    channel: 'RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV',
    callers: KNOWN_FIX_SHIM_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds bridgeKnownFixes.ts (the file's other importers call other rows); 97-07 ported its caller to `KnownFixPorts::resolve_overlay_env`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  // 88-15 (D-03): the opt-in detected-fix report. The Steam library's detector hook (the CEG probe in
  // `bridgeInstallState.persistBridgeDrmSignal`) calls it fire-and-forget with a logged rejection (the Mach-O check's
  // hook left in 89-19: the Rust owner reports its own verdicts); `enabled` is their `shareDetectedFixes === true` setting fact (config is
  // TS until 98). The bridge's launch files import bridgeInstallState, so the row goes with them in 97.
  {
    name: 'reportDetectedFix',
    file: 'src/backend/launchrust/knownFixes.ts',
    shape: 'shim',
    channel: 'RUST_KNOWNFIX_REPORT_DETECTED',
    callers: KNOWN_FIX_SHIM_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds bridgeInstallState.ts, which only gameBridgeLaunch.ts, gameBridgeWineLaunch.ts and bridge/directLaunchBridge.ts import; 97-10 ported it to `HeadOps::report_ceg` over `gamelib_knownfix::report::report_detected_fix`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  // 88.1-07 (D-01, D-19): the launch builders the managers call. The managers' `launch()` awaits each member of the
  // launcher, which `createLauncher` binds to these shims and narrows through `launchBuilderReply.ts`. They go when
  // 91 (legendary), 92.1 (gog) and 92.3 (nile) move the launch flow into Rust, which calls the builders in process.
  {
    name: 'setupWrapperEnvVars',
    file: 'src/backend/launchrust/builders.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_SETUP_WRAPPER_ENV_VARS',
    callers: LAUNCH_BUILDER_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  {
    name: 'setupEnvVars',
    file: 'src/backend/launchrust/builders.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_SETUP_ENV_VARS',
    callers: LAUNCH_BUILDER_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  {
    name: 'setupWrappers',
    file: 'src/backend/launchrust/builders.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_SETUP_WRAPPERS',
    callers: LAUNCH_BUILDER_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  {
    name: 'getKnownFixesEnvVariables',
    file: 'src/backend/launchrust/builders.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_KNOWN_FIX_ENV',
    callers: LAUNCH_BUILDER_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  // 88.1-08 (D-01, D-19, 87 D-22): the prefix check. The Amazon setup reaches it through the launcher's member, and the command
  // runner's `wine` binding through `bootstrap.ts`; it goes when the setup modules leave (92.3; its callers are `launcher.ts` for `nile/setup.ts` only, the `bridgeKnownFixes.ts` hit is a comment). (`setupWineEnvVars`, whose one
  // caller was the GOG save sync, was deleted with it in 92.1-17.)
  {
    name: 'verifyWinePrefix',
    file: 'src/backend/launchrust/builders.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_VERIFY_WINE_PREFIX',
    callers: LAUNCH_BUILDER_SHIM_IMPORTERS,
    // `nile/setup.ts` leaves in 92.3 ( `save_sync.ts` and `gog/setup.ts` left in 92.1)
    deletedBy: 92.3
  },
  // 88.1-15 (D-01, D-19, D-30): the prepare step. The Launcher's `prepareLaunch` is bound to the interim adapter in
  // `launchAdapters.ts`, which gathers the TS-only facts, makes this one call and replays the log; 88.3 replaces the adapter
  // and the managers' launch leaves in 91, 92.1 and 92.3 (callers: `nile/games.ts` and `storeManagerCommon/games.ts` through `launcher.ts`).
  {
    name: 'prepareLaunch',
    file: 'src/backend/launchrust/prepare.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_PREPARE',
    callers: LAUNCH_PREPARE_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  {
    name: 'prepareWineLaunchBegin',
    file: 'src/backend/launchrust/prepare.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_PREPARE_WINE_BEGIN',
    callers: LAUNCH_PREPARE_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  {
    name: 'prepareWineLaunchFinish',
    file: 'src/backend/launchrust/prepare.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_PREPARE_WINE_FINISH',
    callers: LAUNCH_PREPARE_SHIM_IMPORTERS,
    // legendary's launch leaves in 91, gog's in 92.1 and nile's in 92.3 (the row goes with the last; callers re-derived at 92.2-01: nile and storeManagerCommon only)
    deletedBy: 92.3
  },
  // 88.1-16 (D-01, D-19): whether Epic is down. Every caller asks Rust; the online answer is the engine's own flag, which the TS
  // monitor feeds through `setEngineOnline`. The sidecar flow registrations calling it leave at the shell cutover (98).
  {
    name: 'isEpicServiceOffline',
    file: 'src/backend/launchrust/launchUtils.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_EPIC_SERVICE_OFFLINE',
    callers: LAUNCH_UTILS_SHIM_IMPORTERS,
    // the three sidecar flow registrations (install, runnerAuth, runnerMisc) are the last callers
    deletedBy: 98
  },
  // 88.1-16 (D-28, D-01, D-19): the wine self-heal. The launcher funnel, the GOG and Amazon setups and the Steam bottle
  // provisioning call the adapter in `launchAdapters.ts`, which applies the writes the reply carries; the Steam bottle
  // provisioning is the last caller.
  {
    name: 'checkWineBeforeLaunchRust',
    file: 'src/backend/launchrust/launchUtils.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH',
    callers: LAUNCH_UTILS_SHIM_IMPORTERS,
    // the GOG and Nile setups are the last callers (92)
    // 96.4-05 (D-03, D-964-01): 96.4 -> 92. The importer pass finds launchAdapters.ts, whose checkWineBeforeLaunch the GOG and Nile setups (storeManagers/gog/setup.ts, nile/setup.ts, 92) call, matching 96.4-04's checkWineBeforeLaunch glue.
    deletedBy: 92
  },
  // 88.2-15 (D-02, D-19): the runner command transport. `runnerCall` is `callRunner`'s helper path as one streaming call over
  // `launch_runner_call`; the output and spawn frames the shell writes ahead of the reply reach the stream that asked
  // through `registerRunnerOutputListener` (named in `wiring`, one owner). The adapter over these shims (88.2-16,
  // `runnerAdapter.ts`) is the one importer; its boot wiring is 88.2-21. The managers' runner calls leave in 92.1 (gog) and 92.3
  // (nile and `storeManagerCommon`; `runnerCall`'s only callers are `nile/library.ts`, `storeManagerCommon/games.ts` and `signInProbe/`, re-derived at 92.2-01), which move gog, nile and sideload into Rust (`winePathGet`'s three callers are all GOG, so it goes in 92.1).
  {
    name: 'runnerCall',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_RUNNER_CALL',
    wiring: ['registerRunnerOutputListener'],
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 92.3
  },
  // 88.2-15: ending a runner run. `runnerKill` is the spawned handle's `kill()` and spawnAsync's abort (both go with the shell
  // cutover in 98); `runnerAbort` is `abortController.abort()` for the download manager's cancel (93). Same file as
  // `runnerCall`, so the same `callers`.
  {
    name: 'runnerKill',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_RUNNER_KILL',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'runnerAbort',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_RUNNER_ABORT',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 93
  },
  // 88.2-17 (D-02, D-19): the rest of the runner transport. `wineCommandRun` is `runWineCommand` (the wine command core with the
  // game and helper spawn classes) and goes with the Steam bridge's wine launch, which 97 moves into Rust; `winePathGet`, the
  // `getWinePath` shim whose only caller was the GOG TS, was deleted with it in 92.1-17. (A third row, `scriptRun`, the
  // launcher's before and after scripts, left with its shim in 88.3-19: the Rust funnel runs them itself.) Same file as `runnerCall`, so the same
  // `callers`: the adapter (88.2-16, 88.2-17) is the one importer until the boot wiring (88.2-21).
  {
    name: 'wineCommandRun',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_WINE_COMMAND',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 97
  },
  // 88.2-17 (D-02, D-07, D-19): spawnAsync, the tracked kills and the running-game query. `spawnAsyncRun` is `spawnAsync` over a
  // stream, and `trackedKillAll` and `gamesRunning` are the quit handler's reads of the Rust registry; all three go with the shell
  // cutover in 98. `trackedKill` is `killTracked`, the managers' stop (nile and sideload leave in 92.3, but `legendaryRouterGame.ts` and `gogRouterGame.ts` keep it until 98). The same file as `runnerCall`, so the same `callers`.
  {
    name: 'spawnAsyncRun',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_SPAWN_ASYNC',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'trackedKill',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_TRACKED_KILL',
    callers: RUNNER_SHIM_IMPORTERS,
    // 92-02 flag F-L, resolved at 92.2-01 by a move to 98: `nile/games.ts` and `sideload/games.ts` leave in 92.3, but
    // `legendaryRouterGame.ts` and `gogRouterGame.ts` (98) still call it.
    // 92.1-17: also carries the `registerLaunchManagerHooks` wiring, which `askForceUninstall`'s row owned until 92.1 deleted it;
    // the wiring stays here and follows the row to 98: it serves the Steam hook arm (operator 2026-12-12).
    wiring: ['registerLaunchManagerHooks'],
    deletedBy: 98
  },
  {
    name: 'trackedKillAll',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_TRACKED_KILL_ALL',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'gamesRunning',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_GAMES_RUNNING',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'gamesList',
    file: 'src/backend/launchrust/runner.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_GAMES_LIST',
    callers: RUNNER_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 88.2-20 (D-26, D-19): the deleted-folder prompt. The TS `askForceUninstall` shim (one call to Rust, which asks the user and on Yes
  // asks the managers back through `launchManagerCall`) was deleted with the GOG TS in 92.1-17 (`gog/games.ts` was its one caller).
  // `registerLaunchManagerHooks`, which answers that call and the funnel's other manager hook ops, lives until the `ManagerHooks`
  // channel is deleted (92.3, D-16), so its `wiring` moved to the `trackedKill` row above (98).
  // 88.3-08 (D-26, D-29): the TS side of the Rust launch funnel's eight manager hook ops. `answerFunnelHook` answers each
  // `launchManagerCall` op as the TS funnel (`runLaunchEventCallback`) made the same call, `hookRefusal` is the one refusal text
  // that names only the op; `registerLaunchManagerHooks` (the `trackedKill` row's wiring) hands every funnel op to it. They
  // are pinned by `managerHooks.test.ts`, which drives each op's answer and refusal against scripted managers. Both go in 98:
  // the Steam arm of the TS funnel hooks and `wine_settings_write` stay until then (operator 2026-12-12; 92.2-01 moved them off 92.2).
  {
    name: 'answerFunnelHook',
    file: 'src/backend/launchrust/funnelHooks.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/managerHooks.test.ts',
    callers: FUNNEL_HOOK_IMPORTERS,
    deletedBy: 98
  },
  {
    name: 'hookRefusal',
    file: 'src/backend/launchrust/funnelHooks.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/managerHooks.test.ts',
    callers: FUNNEL_HOOK_IMPORTERS,
    deletedBy: 98
  },
  // 88.3-10 (D-01, D-04, D-25): one Play of a non-Steam game, through the Rust launch funnel. `launchRun` is the one typed
  // `RUST_LAUNCH_RUN` call, reached through the Launcher's `launchEventCallback` member from its two entry points: the sidecar
  // `launch` handler's non-Steam arm (`steamFlowRegistration.ts`) and the `gamelib://launch` deep link (`protocol.ts`). Both go
  // through `deps.launcher`, so `launcher.ts` is the one importer. The `launch` channel's own move into Rust is 90.2; the deep
  // link moves in 98, which is the phase that deletes the shim. Its settle helper, `settleLaunchStatus`, lives in
  // `launchBuilderReply.ts` with the other narrowing helpers, outside the discovery scope.
  {
    name: 'launchRun',
    file: 'src/backend/launchrust/funnel.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_RUN',
    callers: FUNNEL_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 88.3-16 (D-01, D-25): the Launcher the TS managers call, built once per boot by `createStoreManagers`. Every member is one of the
  // shims above (the builders, the prepare adapters over `prepare.ts`, `launchRun`) behind a `launchBuilderReply.ts` narrowing, so
  // the module holds no launch logic; it was `createLauncher` in `backend/launcher.ts` until the Rust funnel took every Play. It is
  // glue over shims, the same kind as `createRustWindowRaiser`, pinned by the builder shim tests. Its last member leaves with the
  // `launch` channel and the deep link in 98, the phase that deletes `launchRun`.
  {
    name: 'createLauncher',
    file: 'src/backend/launchrust/launcher.ts',
    shape: 'twin',
    vectors: 'src/backend/__tests__/launcher.builderShims.test.ts',
    callers: LAUNCHER_IMPORTERS,
    deletedBy: 98
  },
  // 88.3-12 (D-19, Pitfall 9): the announcement of the games the shell re-adopted at boot. `announceReadoptedGames` is the one typed
  // `RUST_LAUNCH_READOPTED_ANNOUNCE` call, reached from the sidecar's `frontendReady` handler on every delivery (outside the one-shot
  // boot-work guard). `frontendReady` itself moves out of the sidecar in Phase 98, which is the phase that deletes the shim.
  {
    name: 'announceReadoptedGames',
    file: 'src/backend/launchrust/funnel.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_READOPTED_ANNOUNCE',
    callers: FUNNEL_SHIM_IMPORTERS,
    deletedBy: 98
  },
  // 88.3-18 (D-04, SC4): the one launch single-flight table is Rust's (88.3-11); the TS Steam dispatch joins it through three
  // typed calls, the `launch_flight_begin`, `_wait` and `_end` channels (the first two retired in 96.4-06), reached only through the glue `createRustLaunchFlights` (the boot's
  // `appRuntime.launchFlights`). Its three Steam callers are `dispatchSteamLaunch`, `dispatchSteamLaunchWithoutSteamOnce` and
  // `restartSteamNowForAdoption`; 90.2 moves the Steam dispatch into Rust, the phase that deletes the shims and the glue. The glue is
  // the same kind as `createRustWindowRaiser`: a twin of the TS table's `singleFlightLaunch` call shape, pinned by
  // `flights.shims.test.ts` over a fake of the Rust table.
  // 90.2-14 (D-16, ruling 6, D-07): `begin`, `wait` and the glue stay 90.2: their callers (launchDispatch.ts, the
  // adoption restart in adoptionStatus.ts, directLaunch/) die, and Play, Restart and launch-without-Steam enter the flight
  // in Rust (90.2-13, 90.2-17). `end` survives: the bridge launch branch ends the flight Rust adopted for it through this
  // shim (D-16; bridge/bridgeLaunchRoute.ts, 96), and so does the bridge launch-without-Steam arm in
  // bridge/directLaunchBridge.ts (ruling 6, 97), through that same one ending point (90.2-24: the arm runs inside
  // `launchBridgeRouteInFlight`, which ends the flight once). The later caller wins: 90.2 -> 97.
  // 90.2-25: `begin`, `wait` and the glue are deleted with their last callers (D-07); `end` is the file's one row.
  {
    name: 'launchFlightEnd',
    file: 'src/backend/launchrust/flights.ts',
    shape: 'shim',
    channel: 'RUST_LAUNCH_FLIGHT_END',
    callers: FLIGHTS_SHIM_IMPORTERS,
    deletedBy: 97
  },
  // 88.3-13 (D-19, D-21): the Wine window raiser. `createRustWindowRaiser` is the raiser the boot's 'abort-registry' step builds
  // (`bootstrap.ts`); `services/types.ts` imports the interface. The glue is a twin of the TS raiser's call shape (`raise(deps, opts)`,
  // never rejects), pinned by `raise.shims.test.ts`.
  // 96.4-03 (D-03, D-964-01): 96.4 -> 98; the importer pass finds sidecar/bootstrap.ts only. 96.4-03 also deleted `raiseWineWindow`
  // (inlined into the raiser) and `windowsExeNameFromCommand` (no caller; its Rust twin and the golden are the contract).
  {
    name: 'createRustWindowRaiser',
    file: 'src/backend/launchrust/raise.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/raise.shims.test.ts',
    callers: RAISE_SHIM_IMPORTERS,
    // Its last caller is the sidecar boot (`sidecar/bootstrap.ts`), which phase 98 cuts over.
    deletedBy: 98
  },
  // 88-13 (87 D-24): the synchronous known-fix twins, for callers 88 cannot make async. The launcher's `installFixes`
  // and `getKnownFixesEnvVariables` read the tier-1 fix inline until 88.1-17 deleted them; the Steam bridge keeps its own
  // reads until 97. `withKnownFixEnv` builds the settings storeManagerCommon launches with, which the sideload and
  // store-manager phase (92.3) replaces; its one caller is `storeManagerCommon/games.ts`. Each is pinned to the Rust `golden/reader` and `golden/overlay_install` answers by
  // `knownFixTwins.vectors.test.ts`.
  {
    name: 'readKnownFixes',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    deletedBy: 97
  },
  {
    name: 'formatKnownFixEnvLine',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds only knownFixTwins.ts itself, where logKnownFixEnv is its one caller; 97-07 ported it with its caller to the env line of `head::known_fixes::apply`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'logKnownFixEnv',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds knownFixTwins.ts (its own file) and bridgeKnownFixes.ts; 97-07 ported it to the env line of `head::known_fixes::apply`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'withKnownFixEnv',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    deletedBy: 92.3
  },
  // 88-14 (87 D-24): the Steam bridge's synchronous known-fix reads, which `applySteamBridgeKnownFixes` and
  // `steamBridgeLaunchCommandParts` make inline (the tier-2 profile for the shim-feature lines and the registry and
  // overlay gates, the launch overrides for the wine command, the merged-env lookup for the overlay base values), the
  // overlay archive reader the steamclient layer install verifies a download with and the writer its test builds
  // fixture archives with. Each is pinned to the Rust `golden/reader`, `golden/launch_overrides`,
  // `golden/overlay_install` and `golden/overlay_archive` answers by `knownFixTwins.vectors.test.ts`; 97 deletes the
  // bridge's TS known-fix modules and these go with it.
  {
    name: 'readKnownFixProfile',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds knownFixTwins.ts (its own file) and bridgeKnownFixes.ts; 97-07 ported it to `gamelib_knownfix::reader::read_known_fix_profile`, called in process by `head::known_fixes`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'readKnownFixLaunchOverridesSync',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds knownFixTwins.ts (its own file) and bridgeKnownFixes.ts; 97-07 ported it to the launch-override read of `head::known_fixes`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'lastEnvOption',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    // 97-11 (D-01, D-03): stays 97. Its deleter is 97.3: the importer pass finds knownFixTwins.ts (its own file) and bridgeKnownFixes.ts; 97-07 ported it to `head::known_fixes::last_env`.
    // The date 97.3 is refused here (knownFixSurvivors admits 88.1, 92, 93 or 97 for a known-fix row); the gate is not widened, so the 97.3 census dates it.
    deletedBy: 97
  },
  {
    name: 'readOverlayTarGz',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    deletedBy: 97
  },
  {
    name: 'buildOverlayTarGz',
    file: 'src/backend/launchrust/knownFixTwins.ts',
    shape: 'twin',
    vectors: 'src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts',
    callers: KNOWN_FIX_TWIN_IMPORTERS,
    deletedBy: 97
  }
]

const key = (file: string, name: string): string => `${file}#${name}`

/** True for a file under one of the shim directories (enginewine, and launchrust from 88). */
const inShimDir = (path: string): boolean =>
  SHIM_DIRS.some((dir) => path.startsWith(`${dir}/`))

/** True for the files discovery reads exports from: the shim directories and the resolvers file. */
const inScopeFile = (path: string): boolean =>
  inShimDir(path) || path === RESOLVERS_FILE

/** `file#name` for every survivor the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (inScopeFile(f.path) && /\.tsx?$/.test(f.path)) {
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

/**
 * `file#name` the in-scope rows cover: a row's own name, and every `register*` helper in its file
 * that it lists in `wiring`. Twin and view rows outside the discovery scope are not in this set.
 */
function scheduledKeys(schedule: readonly ScheduleRow[]): string[] {
  const keys = new Set<string>()
  for (const row of schedule) {
    const isTwinOrView = row.shape === 'twin' || row.shape === 'view'
    if (isTwinOrView && !inScopeFile(row.file)) continue
    keys.add(key(row.file, row.name))
    for (const w of row.wiring ?? []) keys.add(key(row.file, w))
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

/**
 * Why a twin or view row is not pinned to Rust: its file must exist, export its name, and name a
 * `vectors` test that exists and imports the file. Empty when the row is sound.
 */
function twinViewProblems(
  row: ScheduleRow,
  base: string = REPO_ROOT
): string[] {
  const label = `${row.name} (${row.shape})`
  const filePath = join(base, row.file)
  if (!existsSync(filePath))
    return [`${label}: file ${row.file} does not exist`]
  const problems: string[] = []
  const source = readFileSync(filePath, 'utf8')
  if (!findExportedValues(row.file, source).includes(row.name)) {
    problems.push(`${label}: ${row.file} does not export '${row.name}'`)
  }
  if (row.vectors === undefined || row.vectors === '') {
    problems.push(`${label}: no vectors test names how it is pinned to Rust`)
    return problems
  }
  const vectorsPath = join(base, row.vectors)
  if (!existsSync(vectorsPath)) {
    problems.push(`${label}: vectors test ${row.vectors} does not exist`)
    return problems
  }
  const vectorsRaw = readFileSync(vectorsPath, 'utf8')
  const asFile: StrippedFile = {
    path: row.vectors,
    raw: vectorsRaw,
    code: vectorsRaw
  }
  if (findImporters([asFile], row.file).length === 0) {
    problems.push(
      `${label}: vectors test ${row.vectors} does not import ${row.file}`
    )
  }
  return problems
}

const ROADMAP_FILE = '.planning/ROADMAP.md'

/**
 * The legal `deletedBy` values (D-30): the integers 87..99, every inserted decimal phase the
 * roadmap declares with a `### Phase N.M:` heading whose N lies in 87..99, and (90.2-14, ruling 7)
 * every integer phase above 99 the roadmap declares with a `### Phase N:` heading. `roadmap` is the
 * text of `ROADMAP.md`; a missing file contributes no decimal and no later phase.
 */
function allowedDeletedBy(roadmap: string): ReadonlySet<number> {
  const allowed = new Set<number>()
  for (let n = 87; n <= 99; n++) allowed.add(n)
  for (const m of roadmap.matchAll(/^### Phase (\d+)\.(\d+):/gm)) {
    const major = Number(m[1])
    if (major >= 87 && major <= 99) allowed.add(Number(`${m[1]}.${m[2]}`))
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
 * Why a row's `deletedBy` is not a phase in 87..99 (an integer, or a decimal the roadmap declares) or a later
 * integer phase the roadmap declares.
 */
function deletedByProblems(
  schedule: readonly ScheduleRow[],
  allowed: ReadonlySet<number> = ALLOWED_DELETED_BY
): string[] {
  return schedule
    .filter((r) => !allowed.has(r.deletedBy))
    .map(
      (r) =>
        `${key(r.file, r.name)}: deletedBy ${String(r.deletedBy)} is not a phase in 87..99 or a roadmap-declared phase above 99`
    )
}

/**
 * 87-56c calls this over the final schedule (`enginePortComplete`, in `engineWinePortComplete.test.ts`): throws naming every row still marked `deletedBy: 87`,
 * an intra-phase shim that a TS module alive inside Phase 87 used and that must be gone by the end.
 */
export function noIntraPhaseRowsLeft(
  schedule: readonly Pick<ScheduleRow, 'name' | 'file' | 'deletedBy'>[]
): void {
  const left = schedule
    .filter((r) => r.deletedBy === 87)
    .map((r) => key(r.file, r.name))
  if (left.length > 0) {
    throw new Error(
      `intra-phase rows (deletedBy 87) still scheduled: ${left.join(', ')}`
    )
  }
}

/**
 * The rows `phase` deletes (`deletedBy === phase`). Each 88.x sub-phase finds its own rows with this,
 * so a plan deleting a slice names exactly the rows it owes (D-30).
 */
export function rowsDueIn<T extends Pick<ScheduleRow, 'deletedBy'>>(
  schedule: readonly T[],
  phase: number
): T[] {
  return schedule.filter((r) => r.deletedBy === phase)
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('engineWineShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'engineWineShimSchedule src/backend files',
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

  // One loop per check rather than `it.each`, so an empty schedule does not trip jest's empty-table refusal.
  it('every shim and resolver row has the shape it claims and sends its row channel', () => {
    const calls = findRustCalls(allWalk.files, CHANNEL_PREFIXES)
    for (const row of SCHEDULE) {
      if (row.shape !== 'shim' && row.shape !== 'resolver') continue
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

  it('every twin and view row exists, exports its name and is pinned by a vectors test that imports it', () => {
    for (const row of SCHEDULE) {
      if (row.shape !== 'twin' && row.shape !== 'view') continue
      expect({ row: row.name, problems: twinViewProblems(row) }).toEqual({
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

  it('every row is scheduled for deletion in a roadmap phase in 87..99 or a declared phase above 99', () => {
    expect(deletedByProblems(SCHEDULE)).toEqual([])
  })

  it('every row is imported by exactly its listed callers', () => {
    for (const row of SCHEDULE) {
      expect({
        row: row.name,
        importers: findImporters(allWalk.files, row.file).sort()
      }).toEqual({ row: row.name, importers: [...row.callers].sort() })
    }
  })
})

describe('engineWineShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_ENGINE_X, [{ a }]) }'

  describe('discovery set-equality', () => {
    it('with no rows and no enginewine directory the discovered set is empty and equals the schedule', () => {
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

    it('a planted unscheduled exported function in a temp enginewine directory fails set equality', () => {
      const dir = mkdtempSync(join(tmpdir(), 'engine-wine-shim-schedule-'))
      try {
        mkdirSync(join(dir, ENGINEWINE_DIR), { recursive: true })
        writeFileSync(
          join(dir, ENGINEWINE_DIR, 'things.ts'),
          `${SHIM}\nexport const g = 1\nfunction hidden() {}\n`
        )
        const walk = walkStripped(['src/backend'], {
          base: dir,
          ext: /\.tsx?$/
        })
        expect(walk.count).toBe(1)
        expect(diff(discover(walk.files), [])).toEqual({
          unscheduled: [
            `${ENGINEWINE_DIR}/things.ts#f`,
            `${ENGINEWINE_DIR}/things.ts#g`
          ],
          orphaned: []
        })
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('discovers exported values (functions, consts, classes) and never a type', () => {
      const file = planted(
        `${ENGINEWINE_DIR}/mixed.ts`,
        [
          'export function fn() {}',
          'export const value = 1',
          'export const arrow = () => 1',
          'export class Holder {}',
          'export type Alias = string',
          'export interface Shape { a: string }',
          'export { fn as renamed }',
          'export type { Alias as Other }',
          'const local = 1'
        ].join('\n')
      )
      expect(discover([file])).toEqual([
        `${ENGINEWINE_DIR}/mixed.ts#Holder`,
        `${ENGINEWINE_DIR}/mixed.ts#arrow`,
        `${ENGINEWINE_DIR}/mixed.ts#fn`,
        `${ENGINEWINE_DIR}/mixed.ts#renamed`,
        `${ENGINEWINE_DIR}/mixed.ts#value`
      ])
    })

    it('a planted registerX export that no row lists in wiring fails set equality, and passes once a row in the same file lists it', () => {
      const file = planted(
        `${ENGINEWINE_DIR}/wire.ts`,
        `${SHIM}\nexport function registerX(ipc) { ipc.handle('x', () => 1) }`
      )
      const row: ScheduleRow = {
        name: 'f',
        file: `${ENGINEWINE_DIR}/wire.ts`,
        shape: 'shim',
        channel: 'RUST_ENGINE_X',
        callers: [],
        deletedBy: 98
      }
      expect(diff(discover([file]), scheduledKeys([row]))).toEqual({
        unscheduled: [`${ENGINEWINE_DIR}/wire.ts#registerX`],
        orphaned: []
      })
      expect(
        diff(
          discover([file]),
          scheduledKeys([{ ...row, wiring: ['registerX'] }])
        )
      ).toEqual({ unscheduled: [], orphaned: [] })
    })

    it('a wiring entry in another file does not cover a register helper, and a non-register name is refused', () => {
      const file = planted(
        `${ENGINEWINE_DIR}/wire.ts`,
        'export function registerX(ipc) { ipc.on("x", () => 1) }'
      )
      const elsewhere: ScheduleRow = {
        name: 'h',
        file: `${ENGINEWINE_DIR}/other.ts`,
        shape: 'shim',
        channel: 'RUST_ENGINE_X',
        callers: [],
        deletedBy: 98,
        wiring: ['registerX']
      }
      expect(
        diff(discover([file]), scheduledKeys([elsewhere])).unscheduled
      ).toEqual([`${ENGINEWINE_DIR}/wire.ts#registerX`])
      const row: ScheduleRow = {
        name: 'f',
        file: `${ENGINEWINE_DIR}/wire.ts`,
        shape: 'shim',
        channel: 'RUST_ENGINE_X',
        callers: [],
        deletedBy: 98,
        wiring: ['f', 'registerGone']
      }
      expect(
        wiringProblems(row, `${SHIM}\nexport function registerX() {}`)
      ).toEqual([
        "f: wiring 'f' is not a register* helper",
        `f: wiring 'registerGone' is not exported by ${ENGINEWINE_DIR}/wire.ts`
      ])
    })

    it('a row with no discovered survivor fails the check', () => {
      const file = planted(`${ENGINEWINE_DIR}/things.ts`, SHIM)
      const rows: ScheduleRow[] = [
        {
          name: 'f',
          file: `${ENGINEWINE_DIR}/things.ts`,
          shape: 'shim',
          channel: 'RUST_ENGINE_X',
          callers: [],
          deletedBy: 98
        },
        {
          name: 'gone',
          file: `${ENGINEWINE_DIR}/things.ts`,
          shape: 'shim',
          channel: 'RUST_ENGINE_Y',
          callers: [],
          deletedBy: 98
        }
      ]
      expect(diff(discover([file]), scheduledKeys(rows))).toEqual({
        unscheduled: [],
        orphaned: [`${ENGINEWINE_DIR}/things.ts#gone`]
      })
    })

    it('an outside call is discovered by the function holding it, for RUST_ENGINE_ and RUST_WINE_ but no other prefix', () => {
      const engine = planted(
        'src/backend/launch/engine.ts',
        'export function useEngine(deps) { return deps.requestRustInvoke(RUST_ENGINE_Z, []) }'
      )
      const wine = planted(
        'src/backend/launch/wine.ts',
        'export const useWine = (deps) => { deps.list.forEach(() => deps.requestRustInvoke(RUST_WINE_Z, [])) }'
      )
      const info = planted(
        'src/backend/launch/info.ts',
        'export function useInfo(deps) { return deps.requestRustInvoke(RUST_INFO_Z, []) }'
      )
      expect(discover([engine, wine, info])).toEqual([
        'src/backend/launch/engine.ts#useEngine',
        'src/backend/launch/wine.ts#useWine'
      ])
      expect(diff(discover([engine]), [])).toEqual({
        unscheduled: ['src/backend/launch/engine.ts#useEngine'],
        orphaned: []
      })
    })

    it('88 discovery: launchrust exports are rows, and RUST_KNOWNFIX_, RUST_LAUNCH_ and RUST_RUNNER_ calls outside the shim directories are discovered', () => {
      const shim = planted(
        'src/backend/launchrust/prepare.ts',
        'export function prepareRust(deps) { return deps.requestRustInvoke(RUST_LAUNCH_PREPARE, []) }'
      )
      expect(discover([shim])).toEqual([
        'src/backend/launchrust/prepare.ts#prepareRust'
      ])
      expect(diff(discover([shim]), scheduledKeys([])).unscheduled).toEqual([
        'src/backend/launchrust/prepare.ts#prepareRust'
      ])
      for (const prefix of ['KNOWNFIX', 'LAUNCH', 'RUNNER']) {
        const outside = planted(
          `src/backend/other/${prefix.toLowerCase()}.ts`,
          `export function use${prefix}(deps) { return deps.requestRustInvoke(RUST_${prefix}_Z, []) }`
        )
        expect(discover([outside])).toEqual([
          `src/backend/other/${prefix.toLowerCase()}.ts#use${prefix}`
        ])
      }
      const scheduled: ScheduleRow = {
        name: 'prepareRust',
        file: 'src/backend/launchrust/prepare.ts',
        shape: 'shim',
        channel: 'RUST_LAUNCH_PREPARE',
        callers: [],
        deletedBy: 88.1
      }
      expect(diff(discover([shim]), scheduledKeys([scheduled]))).toEqual({
        unscheduled: [],
        orphaned: []
      })
    })

    it('every export of the resolvers file is discovered, and a sibling sidecar file is not', () => {
      const resolvers = planted(
        RESOLVERS_FILE,
        'export async function getEngineState(deps) { return deps.requestRustInvoke(RUST_ENGINE_STATE, []) }\nexport const toggleDXVK = 1\nexport type T = string'
      )
      const sibling = planted(
        'src/backend/sidecar/other.ts',
        'export const notScanned = 1'
      )
      expect(discover([resolvers, sibling])).toEqual([
        `${RESOLVERS_FILE}#getEngineState`,
        `${RESOLVERS_FILE}#toggleDXVK`
      ])
    })
  })

  describe('shim shape with the engine and wine channel prefixes', () => {
    it('a planted shim passes as shape shim for a RUST_ENGINE_ and a RUST_WINE_ channel', () => {
      expect(
        checkShimShape(SHIM, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([])
      expect(
        checkShimShape(
          'export const g = (deps, a) => deps.requestRustInvoke(RUST_WINE_Y, [a])',
          'g',
          { shape: 'shim' },
          CHANNEL_PREFIXES
        )
      ).toEqual([])
    })

    it('a planted shim body with two requestRustInvoke calls fails checkShimShape', () => {
      const twice =
        'export async function f(deps, a) { await deps.requestRustInvoke(RUST_ENGINE_X, [a]); return deps.requestRustInvoke(RUST_WINE_Y, [a]) }'
      expect(
        checkShimShape(twice, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([expect.stringContaining('holds 2 requestRustInvoke calls')])
    })

    it('a planted call to an info channel or an unrelated channel fails for the engine prefixes', () => {
      const info =
        'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [a]) }'
      expect(
        checkShimShape(info, 'f', { shape: 'shim' }, CHANNEL_PREFIXES)
      ).toEqual([
        expect.stringContaining(
          'the first argument must be a RUST_ENGINE_* or RUST_WINE_* or RUST_KNOWNFIX_* or RUST_LAUNCH_* or RUST_RUNNER_* constant'
        )
      ])
    })

    it('the default prefix stays RUST_INFO_ so the 86 schedule is unchanged', () => {
      expect(
        checkShimShape(
          'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [a]) }',
          'f',
          { shape: 'shim' }
        )
      ).toEqual([])
      expect(checkShimShape(SHIM, 'f', { shape: 'shim' })).toEqual([
        expect.stringContaining('the first argument must be a RUST_INFO_*')
      ])
    })

    it('a planted resolver passes with its const inputs and an engine channel', () => {
      const src =
        'export async function r(deps, id) { const settings = await load(id); return deps.requestRustInvoke(RUST_ENGINE_Y, [{ settings }]) }'
      expect(
        checkShimShape(
          src,
          'r',
          { shape: 'resolver', inputs: ['settings'] },
          CHANNEL_PREFIXES
        )
      ).toEqual([])
    })
  })

  describe('twin and view rows', () => {
    const makeTree = (
      files: Record<string, string>
    ): { dir: string; cleanup: () => void } => {
      const dir = mkdtempSync(join(tmpdir(), 'engine-wine-shim-schedule-'))
      for (const [path, content] of Object.entries(files)) {
        mkdirSync(dirname(join(dir, path)), { recursive: true })
        writeFileSync(join(dir, path), content)
      }
      return {
        dir,
        cleanup: () => rmSync(dir, { recursive: true, force: true })
      }
    }

    const TWIN: ScheduleRow = {
      name: 'getBottleDir',
      file: 'src/backend/launcher.ts',
      shape: 'twin',
      vectors: 'src/backend/__tests__/bottleVectors.test.ts',
      callers: [],
      deletedBy: 96
    }

    it('a twin whose file exports its name and whose vectors test imports the file passes', () => {
      const { dir, cleanup } = makeTree({
        [TWIN.file]: 'export function getBottleDir() { return 1 }',
        [TWIN.vectors as string]:
          "import { getBottleDir } from 'backend/launcher'\nit('x', () => getBottleDir())"
      })
      try {
        expect(twinViewProblems(TWIN, dir)).toEqual([])
        expect(twinViewProblems({ ...TWIN, shape: 'view' }, dir)).toEqual([])
      } finally {
        cleanup()
      }
    })

    it('a planted twin row with no vectors field fails', () => {
      const { dir, cleanup } = makeTree({
        [TWIN.file]: 'export function getBottleDir() { return 1 }'
      })
      try {
        const { vectors: _omit, ...noVectors } = TWIN
        void _omit
        expect(twinViewProblems(noVectors, dir)).toEqual([
          expect.stringContaining('no vectors test names how it is pinned')
        ])
      } finally {
        cleanup()
      }
    })

    it('a planted twin row whose vectors test file does not exist fails', () => {
      const { dir, cleanup } = makeTree({
        [TWIN.file]: 'export function getBottleDir() { return 1 }'
      })
      try {
        expect(twinViewProblems(TWIN, dir)).toEqual([
          expect.stringContaining('vectors test')
        ])
        expect(twinViewProblems(TWIN, dir)[0]).toContain('does not exist')
      } finally {
        cleanup()
      }
    })

    it('a twin row whose vectors test does not import the twin file fails, a sibling import is not enough', () => {
      const { dir, cleanup } = makeTree({
        [TWIN.file]: 'export function getBottleDir() { return 1 }',
        [TWIN.vectors as string]:
          "import { x } from 'backend/launcherMore'\nit('x', () => x)"
      })
      try {
        expect(twinViewProblems(TWIN, dir)).toEqual([
          expect.stringContaining('does not import src/backend/launcher.ts')
        ])
      } finally {
        cleanup()
      }
    })

    it('a twin row whose file does not export its name, or does not exist, fails', () => {
      const { dir, cleanup } = makeTree({
        [TWIN.file]: 'function getBottleDir() { return 1 }',
        [TWIN.vectors as string]: "import 'backend/launcher'"
      })
      try {
        expect(twinViewProblems(TWIN, dir)).toEqual([
          expect.stringContaining("does not export 'getBottleDir'")
        ])
        expect(
          twinViewProblems({ ...TWIN, file: 'src/backend/missing.ts' }, dir)
        ).toEqual([expect.stringContaining('does not exist')])
      } finally {
        cleanup()
      }
    })

    it('a twin row outside the discovery scope is not part of the set-equality check', () => {
      expect(scheduledKeys([TWIN])).toEqual([])
      expect(
        scheduledKeys([{ ...TWIN, file: `${ENGINEWINE_DIR}/bottlePaths.ts` }])
      ).toEqual([`${ENGINEWINE_DIR}/bottlePaths.ts#getBottleDir`])
    })
  })

  describe('deletedBy', () => {
    const row = (deletedBy: number): ScheduleRow => ({
      name: 'f',
      file: `${ENGINEWINE_DIR}/f.ts`,
      shape: 'shim',
      channel: 'RUST_ENGINE_X',
      callers: [],
      deletedBy
    })

    it('a deletedBy that is not a roadmap phase in 87..99 fails', () => {
      expect(deletedByProblems([row(87), row(99), row(93)])).toEqual([])
      // 90.2-14: 100 and 101 are declared by the real roadmap, so the undeclared later phase is 189.
      for (const bad of [86, 189, 0, 92.5, 88.4, 88.15, 101.5, Number.NaN]) {
        expect(deletedByProblems([row(bad)])).toHaveLength(1)
      }
      expect(deletedByProblems([row(88.4)])[0]).toMatch(
        /deletedBy 88\.4 is not a phase in 87\.\.99/
      )
    })

    it('an inserted decimal phase passes only when the roadmap declares it', () => {
      expect(deletedByProblems([row(88.1)])).toEqual([])
      expect(deletedByProblems([row(88.4)])).toHaveLength(1)
      const fixture = allowedDeletedBy(
        '### Phase 88.4: A planted phase (INSERTED)\n### Phase 12.3: outside the window\n'
      )
      expect(deletedByProblems([row(88.4)], fixture)).toEqual([])
      expect(deletedByProblems([row(12.3)], fixture)).toHaveLength(1)
      expect(deletedByProblems([row(88.1)], allowedDeletedBy(''))).toHaveLength(
        1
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
      expect(ALLOWED_DELETED_BY.has(101)).toBe(true)
    })

    it('the real roadmap declares the five inserted decimal phases', () => {
      for (const d of [88.1, 88.2, 88.3, 90.1, 90.2]) {
        expect(ALLOWED_DELETED_BY.has(d)).toBe(true)
      }
      expect(ALLOWED_DELETED_BY.has(34.7)).toBe(false)
      expect(ALLOWED_DELETED_BY.has(999.2)).toBe(false)
    })

    it('rowsDueIn returns the rows whose deletedBy equals the phase, and only those', () => {
      const rows = [row(88.1), row(88.2), row(88.1), row(98)]
      expect(rowsDueIn(rows, 88.1)).toHaveLength(2)
      expect(rowsDueIn(rows, 88.2)).toHaveLength(1)
      expect(rowsDueIn(rows, 88)).toEqual([])
      expect(rowsDueIn([], 98)).toEqual([])
      expect(rowsDueIn(SCHEDULE, 88)).toEqual([])
      // 88.1-15 retired every row the TS prepare steps called, 88.1-16 the Epic status and wine self-heal rows, and 88.1-17
      // the two env builder twins and the two wine manager shims `downloadDefaultWine` called: nothing is due in 88.1 now.
      expect(rowsDueIn(SCHEDULE, 88.1)).toEqual([])
      // 88.2-24 deleted `createCommandRunner` and the `validWine` shim, the last two rows 88.2 owned: nothing is due in 88.2 now.
      expect(rowsDueIn(SCHEDULE, 88.2)).toEqual([])
      // 88.3-19 deleted `scriptRun`, the one row 88.3 owned (the Rust funnel runs the launch scripts in process): nothing is due in 88.3.
      expect(rowsDueIn(SCHEDULE, 88.3)).toEqual([])
    })

    it('noIntraPhaseRowsLeft fails while a row has deletedBy 87 and passes once none does', () => {
      expect(() => noIntraPhaseRowsLeft([row(87), row(98)])).toThrow(
        /intra-phase rows.*f\.ts#f/
      )
      expect(() => noIntraPhaseRowsLeft([row(88), row(98)])).not.toThrow()
      expect(() => noIntraPhaseRowsLeft([])).not.toThrow()
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'engine-wine-shim-schedule-'))
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'engineWineShimSchedule src/backend files',
          walk.count,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/engineWineShimSchedule src\/backend files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
