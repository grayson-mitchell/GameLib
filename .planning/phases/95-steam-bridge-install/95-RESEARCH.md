# Phase 95: Steam bridge install - Research

**Researched:** 2026-12-08
**Domain:** Porting the TypeScript Steam bridge install (import scan, shim placement, shared redistributable install, installed state) to Rust, inside the v0.11 sidecar-retirement migration. macOS-only feature; the Rust code must still build and test on all three OSes.
**Confidence:** HIGH on where the code lives, who calls it and what the schedule tests already pin. MEDIUM on the Rust crate shape (a recommendation, not a locked decision). LOW on live-gate timings.

<user_constraints>
## User Constraints (from CONTEXT.md)

No `95-CONTEXT.md` exists. The user chose to plan without `/gsd-discuss-phase`, so there are no locked decisions, no Claude's-Discretion list and no deferred ideas. Every gray area is surfaced under "Gray Areas and Recommended Defaults" below with a default the planner can adopt or take to the user.

Standing constraints that bind regardless (from the task brief, CLAUDE.md and the user's memory files):
- "Bridge verified" is strict: shim `HELLO` plus a clean game-side Steam-init log; no game log means unverified; In-Game never counts. [CITED: memory `bridge-verified-criterion-is-strict`]
- Bottled Steam is a narrow fallback (CEG only); a known-bad title is never rerouted to it. [CITED: memory `bottled-steam-is-narrow-fallback`]
- No users yet, so no back-compat, migration or legacy-key protection for retired keys or shapes. [CITED: memory `no-users-yet-no-back-compat`]
- Fix TS quirks in the port, in a separate commit right after the golden lands. Do not file a todo for each one. The "copy the quirk and file a todo" rule (86 D-03 and successors) was regretted on 2026-12-06. [CITED: memory `parity-quirk-todo-rule-regretted`; STATE.md line 2004, quick 261206-cz5]
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STM-03 | "Bridge install (import scan, shim placement, shared redistributables) runs in Rust" [VERIFIED: .planning/REQUIREMENTS-v0.11.md:35] | The whole of this document. SC1 maps to the Rust crate plus goldens, SC2 to the live gate plus `pnpm bridge-census`, SC3 to the schedule rows `deletedBy: 95` and a new port-complete test. |

ROADMAP success criteria [VERIFIED: .planning/ROADMAP.md:1792-1795]: (1) a bridge install performs the import scan, shim placement and shared redistributable install and produces the same installed layout as before; (2) an already bridge-verified title installs and still verifies under the strict criterion; (3) the bridge install TypeScript and its sidecar registrations are deleted in this phase.
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- **Rust spawn and shutdown contract.** Spawn through `gamelib-proc` (`SpawnClass::Helper`; `Game` only for what must outlive GameLib). Hold a `gamelib_core::shutdown::global()` `Registrant` for in-flight work. Exit work fits `ExitBudget::DEFAULT` (5 s total, 1.5 s child grace, 3.5 s drains). Bound boot work. Never `PR_SET_PDEATHSIG`, never a hand-rolled kill (use `gamelib_proc::kill_tree::terminate_group`). Redist installers and `wineserver -k` runs are the new long-lived children in this phase. [CITED: Skill gamelib-conventions, "The Rust shutdown contract"]
- **Sidecar exit contract** still governs every TS file touched until Phase 99: `unref()` every handle, no unbounded boot work.
- **Fake-HOME two-profile rule.** Any test or `meta/` harness that spawns a child uses `createFakeHomeProfile()`; the real-profile arm (the census over the operator's real bottles) must be named and justified where it lives.
- **Every task `<verify>` block** runs `npx prettier --check` over the exact paths written, after `--file-info` shows they are not ignored. `.planning/**` and `public/locales/**` are ignored, so a check there is vacuous: say so and omit it.
- **Token economy.** Filter test, build and lint output (`2>&1 | tail -40`). Executors get only the specific prior SUMMARY files they depend on. Carry-forward obligations go into the receiving PLAN.md as tasks, not into improvised context blocks.
- **Todos** created in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` by hand.
- **GSD commands use a hyphen** (`/gsd-execute-phase`). **Dev launch is `pnpm tauri:dev`**, never `tauri:dev:run`. [CITED: memory]
- **Live-test prep.** `tauri dev` does not rebuild the sidecar, so restart dev before live-testing any backend change; a fresh worktree needs `build:sidecar-sea` and `vite build` first, and `build-steam-bridge` before bridge installs. [CITED: memory `tauri-dev-does-not-rebuild-sidecar`, `fresh-worktree-needs-build-prep`]
- GameLib is independent of Heroic; do not raise upstream-mergeability as a concern.

## Summary

The bridge install is already half in Rust. The depot download (`steaminstall_install`, `steaminstall_download_depots`, `steaminstall_verify`), the shared-redist **download** (`steaminstall_shared_redist`), the PE scanners (`gamelib-scan`: `scan_steam_api_imports`, `scan_steam_drm`), the route verdict (`gamelib-steamlaunch` `route.rs`), the `.bridge` verdict record reader/writer port (`LaunchStore::bridge_record` / `replace_bridge_record`), the library owner's `bridge_installed` op, the engine and bottle ops (`gamelib-engine` bottles, `engine_*` channels) and `gamelib-wine::run_wine_command` all exist. What is still TypeScript is the **orchestration and the decision logic around them**: roughly 8,100 lines across `gameInstallBridge.ts` (845), shim placement and its helpers (`shimGenerate` 205, `shimPlacement` 931, `shimOriginals` 371, `shimCoverage` 911, `shimDrmWrapper` 135, `importScan` 92, `importParse` 172, `interfaceVersions` 446, `managedImports` 450, `bridgeScan` 546), the launch-target resolver (`launchTarget` 484), the redist **runner** (`sharedRedistInstall` 995, `sharedRedists` 428, `sharedRedistLocks` 44), and the bridge update, verify and uninstall flows (`updateBridge` 319, `verifyBridge` 182, `uninstallBridge` 177, `bridgeUpdateFollowUps` 167, `bridgeInstallState` 190). [VERIFIED: `wc -l` of these files this session]

Three facts drive the plan. **First**, the schedule tests already say what 95 owns: 29 distinct rows carry `deletedBy: 95` (listed under "What 95 deletes"), and they include the bridge **update**, **verify** and **uninstall** branches, not just install. The ROADMAP text says "install" only. Scope is gray area G1; the default is to follow the schedule. **Second**, several files 95 must replace are shared with callers that outlive it: `placeShimForGame` and the redist runner are called from the TS bridge launch (96), `launchTarget` from launch (96), direct launch (97) and the Refresh backfill, and `bridgeScan` from the DRM files (97) and `moveNative.ts`. 95 therefore cannot just delete them: it ports the logic to Rust and leaves a thin `rustInvoke` shim scheduled `deletedBy: 96` or `97`, exactly as 90.1 and 90.2 did. **Third**, there is no current unit test of `installBridgeGame`: `games.test.ts` held the bridge install behaviour (about 1,350 bridge mentions) and was deleted in 90.2-25 (`ec3deff1f`). Goldens must be recorded from the TS before porting (D-14 shape), reviving that file from `ec3deff1f^` as the behavioural oracle.

**Primary recommendation:** Create `gamelib-steambridge` (plus a small `-cli` for `meta/` tools) above `gamelib-steaminstall`, with ops for install, place-shim, resolve-launch-exe, redist-install, update, verify, uninstall and bottle removal; keep the bottle **provisioning** prelude and the DRM-download **prefetch** tail in TS as relocated, scheduled files (96 and 97); record TS goldens first; delete the 29 scheduled rows plus the install-only TS; prove SC2 live on one already-verified title with `pnpm bridge-census`.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Depot download into the per-game bottle's `steamapps` | Rust `gamelib-steaminstall` (exists) | none | Already Rust; the bridge install calls it in process with `targetSteamappsDirOverride`, `os: 'windows'`, `pollerSource: 'bridge'`. |
| Windows launch-exe resolution (PICS `config.launch`) | Rust `gamelib-steambridge` (new) | `gamelib-steamcm` anonymous PICS | Shared by install, update, uninstall, launch (96), direct launch (97), Refresh backfill. Net-new in Rust. |
| Import scan (PE import tables, delay imports, closure) | Rust `gamelib-scan` (exists) | none | Already Rust since Phase 63. The Mono/managed scan and interface-version string reader are still TS and move into `gamelib-scan`. |
| Shim coverage evaluation, original backup/restore, shim placement | Rust `gamelib-steambridge` | `gamelib-scan` readers | Pure plus filesystem logic; the tables already have a Rust twin (`shim_tables.rs`, generated). |
| Scan verdict (`steam_metadata.<id>.bridge`) persistence | Rust (store host write-through) | TS mirror readers until 96/97 | Dual-writer window; write only the `.bridge` sub-record through the existing `replace_bridge_record` idiom. |
| Shared-redist runner (installscript `Run Process` entries in the bottle, ledger, HasRunKey, null display window) | Rust `gamelib-steambridge` | `gamelib-wine`, `gamelib-proc` | Spawns long-lived wine children; must live under the Rust shutdown contract. The cross-call lock flips to Rust here (D-09). |
| Bottle **provisioning** (create CrossOver or pinned-engine bottle) | TS, relocated unchanged, `deletedBy: 96` (default) | `gamelib-engine` bottle ops | The ROADMAP gives bottle create/reuse/remove to 96. Install treats a ready bottle as a precondition. |
| Per-game bottle **removal** on install dead ends and bridge uninstall | Rust `gamelib-steambridge` (default) | `gamelib-safety`, `gamelib-engine` | Both 95 flows need it and Rust must not call TS; 96 reuses the op (G2). |
| DRM-download prefetch at the end of install | TS tail, `deletedBy: 97` | Rust writes the mode verdict | The prefetch is CrossOver-clone and Valve-client work that is 97's. Rust must not call TS, so TS runs it between two Rust steps (G3). |
| Library `is_installed` flip, frames, toast | Rust (`bridge_installed` owner op, `Frontend`, `Notifier` ports) | none | Owner op exists; frames go through the `Frontend` port. |
| Install in-flight join, abort, cancel | Rust run registry (`steaminstall_cancel`) | TS download queue (Phase 93) holds the `AbortController` | The TS queue survives to 93; its signal maps to `steaminstall_cancel`. |

## Standard Stack

No new third-party dependency is needed. Everything is an in-repo crate or a crate the workspace already pins. [VERIFIED: src-tauri/crates/gamelib-depot/Cargo.toml:16 `sha1 = "0.11"`, :18 `sha2 = "0.10"`; gamelib-scan/Cargo.toml:13 `serde_json = "1"`, :16 `tempfile = "3"`; gamelib-engine/Cargo.toml:27 tokio features]

### Core (in-repo)
| Crate | Role in 95 | Why standard |
|-------|-----------|--------------|
| `gamelib-steambridge` (new) | Install, place-shim, launch-exe, redist runner, update, verify, uninstall, bottle removal | Named in the v0.11 stack research: "the bridge gets `gamelib-steambridge`" [VERIFIED: .planning/research/v0.11/STACK.md:211]. |
| `gamelib-steaminstall` | `install`, `download_depots`, `verify`, `shared_redist`, `bridge_facts`, `location`, `bridge_ops` | Already holds the depot jobs and the bridge-bottle facts (`bridge_bottle_name_for`, `is_bridge_bottle_ready`, `find_bridge_install_bottle`). |
| `gamelib-scan` | PE imports, delay imports, closure, DRM; gains interface-version and managed-import readers | Tauri-free scanner library with bounded readers and a CLI. |
| `gamelib-steamlaunch` | Owns the `.bridge` verdict parse (`route.rs`), `LaunchPaths`, `LaunchStore`, `shim_tables.rs` | 95 must not depend on it (96 will make it depend on `gamelib-steambridge`), so the verdict record schema and the generated tables move into the new crate and `steamlaunch` re-imports them. |
| `gamelib-engine`, `gamelib-wine`, `gamelib-proc`, `gamelib-safety`, `gamelib-store`, `gamelib-knownfix` | Bottle ops, wine runs, spawn seam, guarded removal, ledger/backup, `report` for the CEG known-fix report | Already the Rust owners of each. |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New `gamelib-steambridge` | Grow `gamelib-steamlaunch` | Launch (96) needs the same placement and redist ops; a crate that `steamlaunch` depends on avoids a cycle and keeps the schedule tests' file boundaries clean. Growing `steamlaunch` (16.5k lines already) is the lower-ceremony path but makes `steambridge` extraction impossible later. |
| Port `managedImports` / `interfaceVersions` into `gamelib-scan` | Keep them in `gamelib-steambridge` | `gamelib-scan` is where hostile-bytes readers and their goldens live; the census CLI already reaches it. Prefer `gamelib-scan` for the pure byte parsers, `steambridge` for orchestration. |

**Installation:** none. Add `crates/gamelib-steambridge` and `crates/gamelib-steambridge-cli` to the workspace `members` and `[dependencies]` in `src-tauri/Cargo.toml`, and add the crate to the explicit `-p` list in `.github/workflows/rust-test.yml` (every Tauri-free crate has its own test step there). [VERIFIED: .github/workflows/rust-test.yml:140-143]

## Package Legitimacy Audit

No external package is installed by this phase. The Rust crates above are already in `Cargo.lock`; the TS side adds none. `gsd_run query package-legitimacy check` was not run because there is nothing to check.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## What exists today (the measured baseline)

### TS files and their callers (non-test importers, measured by import-path grep this session)

The "95 only" column is what 95 can delete outright. "Shared" files have a caller in a later phase and must become a Rust shim or shrink.

| File (under `src/backend/storeManagers/steam/`) | Lines | Importers outside the 95 set | Disposition |
|---|---|---|---|
| `gameInstallBridge.ts` | 845 | `bottleInstallRoute.ts` (96), `bridge/bridgeLaunchNotices.ts` (96, for `ensureBuiltInEngineForInstall`), `router/steamRouter.ts` (98, same function) | Delete. Relocate the bottle-provisioning prelude (`provisionBridgeBottleForInstall`) unchanged to a bottle-named file, `deletedBy: 96`. Move `ensureBuiltInEngineForInstall` next to `engine/pinnedEngine.ts` (its Rust call) so launch and the router keep one caller path. |
| `bridgeInstallState.ts` | 190 | `gameBridgeLaunch.ts` (96), `gameBridgeWineLaunch.ts` (96), `bridge/directLaunchBridge.ts` (97) | Shared: shrink to what 96/97 still import (`persistBridgeDrmSignal`, `reconcileBridgePrescreen`, `resolveBridgeGameInstallRoot`), `deletedBy: 96`. |
| `updateBridge.ts`, `verifyBridge.ts`, `bridge/bridgeUpdateRoute.ts`, `bridge/bridgeUpdateFollowUps.ts` | 319, 182, 35, 167 | `gameMaintenance.ts` (verify), `router/steamRouter.ts` (update); the follow-ups import `shimGenerate`, `launchTarget`, `bridgeInstallState` | Delete (schedule rows say 95). |
| `uninstallBridge.ts` | 177 | `router/steamRouter.ts` | Delete (schedule row `uninstallBridgeGame` 95). |
| `bridge/shimGenerate.ts`, `bridge/shimPlacement.ts` | 205, 931 | `gameBridgeLaunch.ts` (96) calls `placeShimForGame` | Port; leave a one-call shim (`steambridgePlaceShim`) `deletedBy: 96`. |
| `bridge/shimOriginals.ts` | 371 | `bridge/originalRestore.ts` (97), `bridge/drm/drmRestore.ts` (97), `bridge/directLaunchBridge.ts` (97), `bridge/shimDrmWrapper.ts` | Shared with 97: keep only the exports 97 imports, or replace them with Rust ops. Run the importer pass first. |
| `bridge/bridgeScan.ts` | 546 | `moveNative.ts`, `bridge/drm/{drmScanExe,stageDrmTypes,stageDrmBottle,drmRestore}.ts` (97), `bridge/originalRestore.ts` (97), `bridge/directLaunchBridge.ts` (97), `meta/bridgeCensus.ts` | Shared; shrink to the 97/`moveNative` exports. `moveNative.ts` is Phase 101's (Verify & Move) caller. |
| `bridge/launchTarget.ts` | 484 | `gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts` (96), `bridge/directLaunchBridge.ts` (97), `session/refreshShim.ts` (98) | Port `resolveBridgeLaunchExe`; keep a shim for the later callers. |
| `bridge/sharedRedistInstall.ts`, `bridge/sharedRedists.ts`, `bridge/sharedRedistLocks.ts` | 995, 428, 44 | `gameBridgeWineLaunch.ts:281,362` calls `installSteamBridgeSharedRedists` at Play (96); `session/installReplies.ts` reads `sharedRedists` | Port; one `steambridgeRedistInstall` shim for the launch caller, `deletedBy: 96`. |
| `bridge/shimCoverage.ts` (+ `shimExports.generated.ts` 1,203) | 911 | `bridge/bridgeRoute.ts` (96 form), `bridge/bridgeInstallForm.ts` via `isScanVerdictNowCovered`, `meta/bridgeCensus.ts` | Port `evaluateShimCoverage`; the TS tables survive only while `bridgeRoute.ts` and the census need them. |
| `bridge/importScan.ts`, `bridge/importParse.ts`, `bridge/interfaceVersions.ts`, `bridge/managedImports.ts`, `bridge/shimDrmWrapper.ts`, `bridge/peScan.ts` | 92, 172, 446, 450, 135, 53 | `directLaunchBridge.ts` (97), `gameMakerRunner.ts`, `drmModeLaunch.ts`, `drmScanExe.ts` (97), `meta/bridgeCensus.ts` | Port the install-path logic; keep or shim what 97 still imports. |
| `installFlight.ts` | 140 | `bottleInstallRoute.ts` (96) | Not 95: the schedule moved `installDepotDownload` to `deletedBy: 96` (the bottle install is its last caller) [VERIFIED: steamLaunchShimSchedule.test.ts grep, `name: 'installDepotDownload'` ... `deletedBy: 96`]. |

[VERIFIED: import-path grep over `src` and `meta`, this session]

### The bridge install sequence in the TS (what must be reproduced)

From `gameInstallBridge.ts` [VERIFIED: read in full this session]:

1. Bottle name = `bridgeBottleNameFor(appId)` (per-game, numeric appId only, never `resolveBridgeBottleName`, quick 261016-u1w D-A).
2. `acquireAuthenticated({ reason: 'user-install', appName })`; a refusal returns `installResultForRefusal`.
3. If the bottle is not ready: reuse or create the abort controller, run the **provisioning prelude** (`decideCreationEngine`, pinned engine download via Rust, `provisionBridgeBottle`, CrossOver-failure fallback to the built-in engine), `steamBridgeSetupRequired` frame on failure.
4. `setBridgeInstallFinalized(false)`; depot download via `installDepotDownload` (`os: 'windows'`, `pollerSource: 'bridge'`, target override = the bottle's `steamapps`). `deferredToSetup`, abort and non-done outcomes return early (a non-done outcome marks `bridgeFailedThisSession`).
5. `resolveBridgeLaunchExe` (PICS anonymous first, then an already-open authenticated session, then the stored launch target); none found sends `steamBridgeSetupRequired` reason `launch-exe-not-resolved`.
6. `placeShimForGame`: appId and bottle-name sanitising, containment of the exe under the bottle, import scan, runtime-loaded walk, Unreal layout, managed (Mono) scan, interface-version capture, coverage evaluation, withhold rules, `.gamelib-orig` backup, identity-guarded copy, DRM stamp. Statuses: `placed`, `already-placed`, `placed-miss`, `no-steam-api`, `withheld`, `shim-not-built`, `error`.
7. Dead ends: `win64-no-shim` (clears `userRoute`, writes prescreen `x64`, stops the install poll, removes the per-game bottle, `steamBridgeSetupRequired`), CEG (`persistBridgeDrmSignal`, known-fix report, bottle removal, `drm-wrapped`), a plain error.
8. Persist the verdict, `reconcileBridgePrescreen`, `markBridgeGameInstalled` (owner `bridge_installed`), `clearBridgeFailedThisSession`.
9. Status `installing`/context `steam-bridge-finishing`; resolve the engine settings the wine steps use; shared-redist install under the install's logon (`allowLogon: true`); DRM prefetch (resolves and persists the bridge `mode` verdict, then downloads for SteamStub titles only).
10. `finally`: finalized marker, `done` status, "Installation Finished" toast (the one completion toast; the bridge poller skips it).

### What is already Rust and how the Rust side is composed

- **In-process op composition.** A crate calls the install crate as `gamelib_steaminstall::ops::dispatch(op, ctx.as_deref(), &settings, &wire_args(args))`, never through `rustInvoke` (D-17). [VERIFIED: gamelib-steamlaunch/src/prod.rs:216-230]
- **Bridge job entry points** (`download_steam_depots`, `select_files`, verify, estimate) with per-op lease, shutdown registrant and cancel exist in `gamelib-steaminstall/src/bridge_ops.rs` ("The bridge install, update, verify and restore paths (95-97) reach them through shims until they move"). [VERIFIED: bridge_ops.rs header]
- **Bridge bottle facts** (`bridge_bottle_name_for`, `bottle_dir`, `is_bridge_bottle_ready`, `find_bridge_install_bottle`, `DEFAULT_BRIDGE_BOTTLE_NAME = "GameLibSteamBridge"`) in `gamelib-steaminstall/src/bridge_facts.rs`. [VERIFIED: file read]
- **Redist download** `download_shared_redist` in `redist.rs`; it takes no cross-call lock and the header says: "Until Phase 95 the cross-call lock stays in TS (`bridge/sharedRedistLocks.ts`), around the whole call". [VERIFIED: redist.rs header]
- **Verdict record**: `LaunchStore::bridge_record(app_id)` and `replace_bridge_record(app_id, Option<Value>)` ("Replaces the `.bridge` member of an existing `steam_metadata` entry, or drops it on `None`. `Ok(false)` when the app has no entry"). [VERIFIED: gamelib-steamlaunch/src/ports.rs:438-460]
- **Library flip**: the owner op `bridge_installed` (`{ install_path, install_size: '', platform: 'Windows' }`), Rust also sends the uninstall `done`. [VERIFIED: bridgeInstallState.ts:143-172 comment text]
- **Engine and bottle ops** reachable in process: `engine_decide_creation`, `engine_decide_launch`, `engine_bottle_prepare`, `engine_bottle_create_fallback`, `engine_bottle_kill_wineserver`, `engine_bottle_reap_survivors`, `engine_bottle_remove_created`, `engine_bottle_remove_per_game`, `engine_bottle_record_pinned`, `engine_bottle_record_crossover`, `engine_resolve_tool_settings`, `engine_fallback_ensure`, `wine_run_command`. [VERIFIED: src/common/types/sidecarTransport.ts:1224-1575 grep]
- **Frames and notifications** go through the `Frontend` and `Notifier` ports in `gamelib-steamlaunch/src/ports.rs`; `LaunchPaths` already holds `built_bridge_shim64` but **not** the x86 shim path, which placement also needs (`builtBridgeShimPath`). [VERIFIED: ports.rs:523-536 and shimPlacement.ts:300-301]
- **Install route**: Rust's `install_route` answers a bridge or bottle install as `{ route, forceWindowsViaBottle, notice }` and runs no install step; the TS `installBottleOrBridge` runs the rest, and the bridge branch calls `installBridgeGame`. [VERIFIED: install_route.rs header; bottleInstallRoute.ts:1-30, 118-135]

### What 95 deletes (the schedule rows)

The schedule tests (`steamLaunchShimSchedule`, `steamServicesShimSchedule`, `steamLibShimSchedule`, `steamLibPortComplete`) are the contract: each row names a file, its callers and the phase that deletes it, and fails if a row outlives its phase or a moved piece is unscheduled. Rows with `deletedBy: 95`, verbatim names from the awk over those files this session:

- install crate shims and replies: `steaminstallInstall`, `steaminstallDownloadDepots`, `steaminstallEstimateUpdate`, `steaminstallBridgeUpdateContext`, `steaminstallReadAcfInstalledDepots`, `steaminstallVerify`, `steaminstallSharedRedist`; `parseInstallReply`, `parseBooleanReply`, `parseDepotOutcome`, `parseEstimateReply`, `parseBridgeUpdateContext`, `parseAcfInstalledDepotsReply`, `parseSharedRedistReply`
- session: `steamsvcSessionAcquire` ("Last caller is the bridge install (gameInstallBridge.ts, 95)"), `acquireAuthenticated`
- library/mirror shims: `steamlibBridgeInstalled`, `steamlibBridgeUninstalled`, `steamlibSessionNative`, `steamlibUpdateInvalidate`, `nativeInstallsInFlight`, `invokeSteamPoll`
- install-only TS: `installResultForRefusal`, `ensureBuiltInEngineForInstall`, `uninstallBridgeGame`, `updateBridgeAnswer` (twice, two `from` files), `gatherRemovalFacts`

[VERIFIED: awk output over `src/backend/__tests__/steam{Launch,Lib,Services}ShimSchedule.test.ts` and `steamLibPortComplete.test.ts`]

Two rows need a ruling because a later phase still reads them: `parseSharedRedistReply` also lives in `session/installReplies.ts` for the launch-time redist call (96), and `invokeSteamPoll` is read by `readRunningAppId` as a survivor row. The planner should reconcile each row against the importer pass before deleting it, not trust the `deletedBy` alone. [ASSUMED: that the two rows' last callers are not 96-only; confirm with the importer pass]

## Architecture Patterns

### System Architecture Diagram

```
Renderer install click
   |
   v
TS download queue (Phase 93 keeps it)  --AbortController-->  steaminstall_cancel (Rust, exists)
   |
   v
SteamRouterGame.install  (TS router, D-04: one call per branch)
   |-- steamlaunch_install_route (Rust, exists) --> { route, forceWindowsViaBottle, notice }
   |
   v
installBottleOrBridge  (TS, deletedBy 96)       notice / CrossOver-missing / bottle route stay here
   | route = 'bridge'
   v
[TS prelude, deletedBy 96]  ensure per-game bottle exists (decide engine, pinned-engine download,
   |                         cxbottle create | wineboot)   --> 'steamBridgeSetupRequired' on failure
   v
steambridge_install  (Rust, NEW)  ------------------------------------------------------------+
   | 1 lease (user-install)                                                                     |
   | 2 finalized=false; depot download (gamelib-steaminstall in process, pollerSource 'bridge') |
   | 3 resolve launch exe (anonymous PICS -> open session -> stored target)                     |
   | 4 place shim: scan imports -> importer/runtime walk -> coverage -> backup -> identity copy |
   | 5 verdict write (.bridge sub-record), prescreen reconcile, CEG/win64 dead ends            |
   |       dead end -> remove per-game bottle (Rust) -> frame -> error                         |
   | 6 bridge_installed (owner), clear failed-this-session                                      |
   | 7 'finishing' status; engine settings; redist runner (wine, lock, ledger)                  |
   | 8 write bridge mode verdict; answer { result, drmPrefetch? }  (terminal NOT yet sent)      |
   +---------------------------------------------------------------------------------------------+
   v
[TS DRM tail, deletedBy 97]  prefetchDrmDownloads (steamstub only)  -- sends 'drm-setup' statuses
   v
steambridge_install_finish (Rust, NEW)  finalized=true, 'done', "Installation Finished" toast
```

Update, verify and uninstall hang off the same crate: `steambridge_update` and `steambridge_verify` (depot delta/verify job, then the follow-ups: shim re-handover through `place_shim`, redists, cache invalidation) and `steambridge_uninstall` (guarded removal of the per-game bottle, or of the install root and ACF for the legacy shared bottle, then `bridge_uninstalled`).

### Recommended structure

```
src-tauri/crates/gamelib-steambridge/
  src/lib.rs            ops registry + dispatch (mirror gamelib-steaminstall/src/ops.rs)
  src/ports.rs          BridgeCtx: store, frontend, notifier, lease, owner, proc/wine, engine, clock, files
  src/install.rs        steambridge_install, steambridge_install_finish
  src/place.rs          placeShimForGame(Inner) port
  src/originals.rs      .gamelib-orig backup, fingerprints, identity guard
  src/coverage.rs       evaluateShimCoverage + generated shim_tables.rs (moved from steamlaunch)
  src/walk.rs           importer-PE walk, runtime-loaded walk, Unreal layout, containment
  src/launch_exe.rs     resolveBridgeLaunchExe + backfill
  src/verdict.rs        .bridge record schema (strict read, whole-record replace, never throws)
  src/redist/           run.rs ledger.rs lock.rs (per-depot FIFO then index), wine steps
  src/update.rs verify.rs uninstall.rs bottle_remove.rs
  tests/golden_*.rs, tests/fixtures/golden/<family>/ (recorded from TS, MANIFEST.json {count, floor})
src-tauri/crates/gamelib-scan/src/{interface_versions.rs, managed.rs}   pure byte parsers
src-tauri/src/steambridge_dispatch.rs                                    shell ports + rustInvoke arms
src/backend/storeManagers/steam/session/bridgeShims.ts                   thin shims, one schedule row each
src/backend/__tests__/steamBridgeInstallPortComplete.test.ts             deletion gate (shape of steamInstallPortComplete)
```

### Pattern 1: Goldens recorded from the TS first (D-14 shape)
**What:** Each family is a directory of JSON cases (`family`, `case`, `tag`, `platform: darwin`, `seed`, `steps[{op, input, result}]`) plus a `MANIFEST.json` `{count, floor}`; the Rust test replays through scripted ports and fails on a missing family, a manifest disagreement, a wrong argument or a leftover call. [VERIFIED: gamelib-steaminstall/tests/golden_loader.rs and fixtures/golden/redist/redist--failed-depot-key.json]
**When:** Before any port code. The TS recorder runs under `createFakeHomeProfile()`.
**Phase 95 families (proposed):** `place` (fixture trees through `placeShimForGame`), `originals`, `coverage`, `walk`, `launch_exe`, `verdict`, `redist_run`, `install_flow`, `update_followups`, `verify`, `uninstall`, `bottle_remove`.

### Pattern 2: A thin TS shim per Rust op, one schedule row each
Every Rust op the surviving TS still reaches gets one shim in a scheduled file, one `rustInvoke` call and one strict reply narrower (fail closed). Rows carry `usedBy` exactly and `deletedBy`. [VERIFIED: steamLaunchShimSchedule.test.ts header]

### Pattern 3: Two-step op when TS must run in the middle
`removeDemotedNativeOrphan` and the adoption tail show the idiom: Rust answers, TS finishes the part Rust cannot (here: the DRM prefetch), Rust finalises. The finalise step must be idempotent and the Rust op must hold a registrant until finalised or the shell exits, so a TS crash cannot leave "Finishing install" forever (G3).

### Anti-Patterns to Avoid
- **Deleting a shared TS file because it is "bridge install".** `placeShimForGame`, the redist runner, `launchTarget` and `bridgeScan` have live callers in 96 and 97; run the importer pass (raw, not comment-stripped, per the 90.1 deferred item) before each deletion plan.
- **Rust calling TS.** D-04 and the 90.1 rule: "Nothing in 90.1 makes Rust call TS". Use two-step ops.
- **A whole-entry write of `steam_metadata`.** Write only the `.bridge` sub-record; the TS writers' whole-entry `set` is the open data-loss todo (2026-11-29, `ready: blocked`, fix targeted at 97).
- **A "temporary" re-export or compat alias** when deleting a TS module (90.2 pitfall; and there are no users to protect).
- **Hand-rolled kill or bare `Command::spawn`** for the redist installers or `wineserver -k`.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Depot download, verify, delta | A second downloader | `gamelib_steaminstall::{install, bridge_ops, redist}` in process | Already golden-tested, lease and shutdown aware. |
| PE import and DRM scans | A new PE parser | `gamelib-scan` (`scan_steam_api_imports`, `scan_steam_drm`) | Bounded readers over hostile bytes. Add the two missing readers there. |
| Guarded directory removal | `std::fs::remove_dir_all` | `gamelib_safety::remove::{check_removal, remove_tree}` | Link, `..` and sibling safety (D-19); bottle removal is a data-loss class. |
| Process spawn and kill | `tokio::process` + `libc::kill` | `gamelib-proc` helper spawn, `kill_tree::terminate_group` | Shutdown contract; reaper and Job survive SIGKILL. |
| Wine invocation | A new env builder | `gamelib_wine::wine_cmd::run_wine_command` and `engine_resolve_tool_settings` | Environment merge, prefix check and CrossOver quirks are already ported and golden-tested. |
| Ledger versioning and backup | Own version gate | the store host's `store_version_gate` / `store_backup_file` ops | The redist ledger rewrite rules (Phase 85 D-17) are decided in Rust already. |
| Shim export tables | A hand-written table | the generated `shim_tables.rs` (`meta/gen_vtables.ts`) | A hand copy drifts from the C shim; `shimTablesRustParity.test.ts` exists for that reason. |

**Key insight:** the risk in this phase is not new capability; it is reproducing about 20 quick-task amendments to the placement rules (261023-oq7, 261024-j4l, 261026-lif, 261026-mhg, 261029-my4 and others) byte for byte, where the only oracle is the TS plus its tests. Record before porting.

## Runtime State Inventory

This is a port, not a rename, but it moves state ownership, so each category is answered.

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `steam_metadata.<appId>.bridge` (scan verdict, `steamApi`, `drm`, `mode`, `launchTarget`, `userRoute`, `originalFingerprints`, `interfaceVersions`); shared-redist cache index under `GameLib/steam/sharedRedist/steamapps`; per-bottle ledger `gamelib-shared-redists.json` (versioned) | Code edit only. The record keys and ledger shape are unchanged; Rust reads strictly and fails closed like the zod schema (`bridgeVerdictSchema` strips unknown keys on read, so the Rust parse must keep every declared key or it silently forgets one, Pitfall 2). No migration (no users). |
| Live service config | None in a UI or external service. | None - verified by reading the install path; nothing is configured outside git. |
| OS-registered state | Wine registry values inside each bottle: HasRunKey values (REG_DWORD 1, 32-bit view), `HKCU\Software\Wine\Drivers Graphics=null` window, Windows version `Windows 10` | Code edit only, but the null-display-window restore must survive a crash: the `displayDriver` ledger marker written before the switch and repaired at the next run stays exactly as is. |
| Secrets / env vars | The install lease is an authenticated Steam session; the token never crosses (T-90-49). Wine env passes through `setupWineEnvVars`. No secret key names change. | None. Keep log lines to app and depot ids and counts only (T-28-04). |
| Build artifacts | `meta/bridgeCensus.ts` and `meta/gen_vtables.ts` import the TS modules this phase deletes or shrinks; the built shim (`builtBridgeShimPath` / `builtBridgeShim64Path`, built by `pnpm build-steam-bridge`) must exist for a placement | Re-point the census at a `gamelib-steambridge-cli`; stop emitting `shimExports.generated.ts` once its last importer is gone. |

**Real data on the research machine (read-only observation, names only):** 39 per-game bridge bottles exist under `~/Library/Application Support/CrossOver/Bottles` (`GameLibSteamBridge-<appId>`), including 1167950, 1284190, 1363080 and 1603180. A sampled bottle holds `cxbottle.conf`, `gamelib-shared-redists.json`, `system.reg`, `user.reg`, `drive_c/Program Files (x86)/Steam/steamapps/{appmanifest_<id>.acf, common/<installdir>/steam_api64.dll{,.gamelib-orig}, gamelib-delta}`. [VERIFIED: `ls` this session] This is a free layout oracle for "same installed layout", but it is the operator's real profile: observe it read-only, never install into it from a test.

## Common Pitfalls

### Pitfall 1: Deleting a shared file whose caller is 96 or 97
**What goes wrong:** typecheck failure or a silently dead launch path. **Why:** `placeShimForGame` (`gameBridgeLaunch.ts:425`), the redist runner (`gameBridgeWineLaunch.ts:281,362`) and `resolveBridgeLaunchExe` (launch, direct launch, Refresh) are called outside the install. **Avoid:** shim plus schedule row; importer pass before each deletion plan. **Warning sign:** a `usedBy` list in a schedule row that disagrees with the grep.

### Pitfall 2: A Rust-to-TS call for the DRM prefetch
**What goes wrong:** the port invents a reverse channel, or drops the install-time prefetch and regresses first-Play (quick 261029-e2t made it install-time so "the first Play only stages the bottle"). **Avoid:** two-step op (G3). **Warning sign:** `drm-setup` status arriving after the terminal `done`.

### Pitfall 3: The terminal status sent twice or too early
**What goes wrong:** "Finishing install" cleared early shows Play for a moment (quick 261029-mbi); a second `done` or toast. **Why:** the TS ordering is subtle: `markBridgeGameInstalled` sends no `done`, the poller stays silent once the finalized marker is set (261031-ihs), and only the final update clears a lingering `redist` or `drm-setup` (56-16 Gap 3). **Avoid:** Rust sends exactly one terminal `done` and one toast, from `steambridge_install_finish` or an error path; golden the frame sequence.

### Pitfall 4: A cancel lost before the op registers
**What goes wrong:** a Stop or queue cancel that reaches Rust before the op registers is lost (open todo `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`). The install now has a TS prelude (bottle creation) then a Rust op. **Avoid:** carry the abort signal's state into the op (check `signal.aborted` synchronously before the call, as `updateBridge.ts` WR-02 already does), and let the op honour a cancel id set before registration. Fix the underlying todo here rather than copying it.

### Pitfall 5: Dual writers on `steam_metadata.<id>.bridge`
**What goes wrong:** the TS `bridgeVerdict.ts` writers (launch 96, DRM 97) do a whole-entry read-modify-write and can erase `mac_arch*` keys written by Rust (open todo, `ready: blocked`). **Avoid:** Rust writes only the `.bridge` sub-record via the existing `replace_bridge_record` idiom; add a golden that records both interleavings (the 89-06 dual-writer case shape). Closing the TS writers is 97.

### Pitfall 6: The shared-redist lock changes shape
**What goes wrong:** the TS holds one FIFO lock around the whole call; the TS original took a per-depot lock then an index lock. **Avoid:** implement `key -> FIFO mutex` with the depot lock taken before the index lock, never the reverse, drop the TS lock, and replay `redist--concurrent-same-cache-fifo` as two threads asserting the recorded `depot_job_run` order (todo `2026-12-04-steam-shared-redist-concurrent-calls-serialise-on-one-ts-lock-around-the-whole-call`). Both the install and the Play-time call go through the one Rust op, so the lock now serialises them across callers.

### Pitfall 7: Redist installers outlive the exit budget
**What goes wrong:** an installer runs up to `REDIST_PROCESS_TIMEOUT_MS = 300_000` and the null-display-window restore must run in a finally. The TS "accepted risk (T-rkj-09)": `runWineCommand` exposes no kill. **Avoid:** spawn through `gamelib-proc`, hold a registrant, watch `global().token()`, and on cancel kill the group with `terminate_group` and rely on the `displayDriver` marker (repaired next run) rather than blocking the 3.5 s drain on a registry restore. This also closes T-rkj-09 for free. [CITED: sharedRedistInstall.ts header; gamelib-conventions Rust shutdown contract]

### Pitfall 8: Shared-redist todos copied instead of fixed
Four open minor todos live on the code being ported: abort before the appinfo read leaves depots in no list; transient installscript problems filed as permanent skips; the op drops the "Installing X" component label (`on_component` is a no-op in `steaminstall_shared_redist`); the lock granularity. Under the amended rule, fix them as you port (a label needs an event path from Rust; with the runner in Rust it is a direct `Frontend` call). [VERIFIED: titles read from `.planning/todos/pending/2026-12-04-steam-shared-redist-*.md`]

### Pitfall 9: Hostile bytes and path escapes
Game PEs and DLLs are third-party. Keep the TS bounds: importer walk depth 4, 512-file cap, symlinks skipped (entry type plus `lstat` re-check), `.exe`/`.dll` only, exact-name `steam_api` exclusion, a `.gamelib-orig` backup never a candidate, containment by resolve-and-relative never `starts_with` on a string (T-24-06, T-oq7-03, T-br4-03), numeric-only appId, `gameExePath` inside the bottle. [CITED: bridgeScan.ts header; shimPlacement.ts:224-262]

### Pitfall 10: Meta tooling breaks silently
`meta/bridgeCensus.ts` imports `importParse`, `interfaceVersions`, `shimCoverage` and `drm/drmTrace`; `meta/gen_vtables.ts` emits `shimExports.generated.ts` and `shim_tables.rs` in one run; `shimTablesRustParity.test.ts` pins the two. Deleting the TS tables without re-pointing these breaks `pnpm bridge-census`, the live evidence tool for SC2. **Avoid:** a `gamelib-steambridge-cli` (the `scan-cli` / `steamfiles-cli` precedent) that the census calls for coverage and interface versions; keep `drm/drmTrace` (97).

### Pitfall 11: CI is three-OS
The crate must compile and test on Windows and Linux. Keep logic platform-neutral with a `platform` input (goldens carry `platform: darwin`), gate only the real-spawn adapters, and answer a typed "not supported on this platform" off macOS. Add the crate to the explicit `-p` list in `rust-test.yml`.

## Gray Areas and Recommended Defaults

No CONTEXT.md exists, so these are the decisions the user has not made. Each has a default the planner can use unless the user overrides it.

| # | Question | Recommended default | Alternative and cost |
|---|----------|--------------------|----------------------|
| G1 | **Scope.** ROADMAP says "install"; the schedule tests give 95 the bridge update, verify and uninstall as well. | Port all four, one crate, one gate. The schedule rows (`steaminstallDownloadDepots`, `steaminstallVerify`, `updateBridgeAnswer`, `uninstallBridgeGame`) and the 90.2 router table (`repair()`, `update()`) already assign them to 95, and the follow-ups they share (placement, redists, launch exe) are the install's. | Install only: reschedule four rows to 96 and keep `updateBridge`, `verifyBridge`, `uninstallBridge`, `bridgeUpdateFollowUps` in TS. Smaller 95, but 96 then also owns update and verify, and 95 SC3 ("bridge install TypeScript deleted") is met in a weaker sense. |
| G2 | **Bottle provisioning and removal.** | Provisioning stays TS (relocated unchanged, `deletedBy: 96`; 96 owns "created, reused and removed"). **Removal of the per-game bottle moves to Rust now**, because both the install dead ends and the bridge uninstall need it and Rust must not call TS; 96 reuses the op for stop and the sweep. Model it on `gamelib-engine/src/bottles/remove_per_game.rs` (guard check before any spawn, wineserver stop, `cxbottle --delete --force` as a capped helper, guarded `remove_tree`). | Rust answers `{ deadEnd, removeBottle: true }` and TS removes it (a TS tail, scheduled 96): keeps 95 smaller and 96 whole, at the cost of two more two-step ops and a data-loss-class op staying split. |
| G3 | **DRM prefetch tail.** | Two-step op: Rust finishes through the redist and writes the bridge `mode` verdict (the scan primitives exist), answers `{ result, drmPrefetch }` for SteamStub titles without the terminal `done`; a TS tail (`deletedBy: 97`) runs `prefetchDrmDownloads`; `steambridge_install_finish` sends the one `done` and toast. A registrant keeps the finish owed until it is sent. | Port the prefetch now: pulls CrossOver-clone, Valve-client and runner-staging work (97, DRM boundary rules) into 95. Or drop the install-time prefetch: a user-visible regression of quick 261029-e2t. Neither is recommended. |
| G4 | **Crate shape.** | New `gamelib-steambridge` + `gamelib-steambridge-cli`; the `.bridge` record schema and `shim_tables.rs` move into it and `steamlaunch` imports them (a one-way dependency, no cycle). | Extend `gamelib-steamlaunch`: less ceremony, but 96 then has no clean seam. |
| G5 | **Quirks.** | Fix as found, in a separate commit right after the golden. Fold the open todos on this code: the four shared-redist todos, `bridge-verify-clean-and-repaired-answer-the-same-done`, `cancel-before-op-registers-is-lost-in-rust` (install/update half), `bridge-launch-target-backfill-runs-after-refresh-apply`. | Copy and file todos: contradicts the user's stated position. |
| G6 | **Live gate shape.** | One operator gate at the end (the 90.1/90.2 D-03/D-12 shape): goldens and three-OS CI close the code plans; the live gate runs once. | A gate per plan: slower, and 90.1/90.2 found one gate sufficient. |
| G7 | **Meta tooling.** | Census calls the new CLI; TS tables deleted when `bridgeRoute.ts`/`bridgeInstallForm.ts` (96) no longer need `isScanVerdictNowCovered`, otherwise shrink `shimCoverage.ts` to that one export until 96. | Leave the TS tables to 96 whole: simplest, but leaves two table sources and the parity test alive another phase. |

## The 95 / 96 / 97 boundary

**95 owns (Rust):** `steambridge_install`/`_finish`, `place_shim`, `resolve_launch_exe` (and the Refresh backfill's read), the redist runner and lock, `update`, `verify`, `uninstall`, per-game bottle removal, the `.bridge` scan-verdict writes made at install, the install-time `mode` verdict, the `bridge_installed`/`_uninstalled` flips, deletion of the 29 schedule rows and the install-only TS.

**96 owns:** bottle provisioning and lifecycle (create, reuse, stop, session end, reap), bridge launch (`gameBridgeLaunch`, `gameBridgeWineLaunch`, `bridgeLaunchRoute`, `bridgeLaunchNotices`, helper spawn and registry), `installBottleOrBridge` and `bottleInstallRoute`, `installFlight.ts`, `bridgeInstallForm`/`bridgeRoute`, `uninstallBottle.ts`. **What 96 needs from 95:** (a) `steambridge_place_shim` callable in process so the Rust launch re-places the shim without a shim hop (launch re-runs `placeShimForGame` as the byte-identity no-op and refreshes a stale shim); (b) `resolve_launch_exe` with the offline/stored-target arm (`resolveBridgeLaunchExe: offline at launch ... using the stored launch target without a CM logon`); (c) the redist op with `allowLogon: false` (Play passes no `allowLogon`); (d) the bottle-removal op for stop and the sweep; (e) the crate exporting the `.bridge` record schema so launch reads and writes it without a second parser; (f) a documented list of the thin shims 96 deletes.

**97 owns:** DRM mode, overlay, known fixes, `originalRestore`/`drmRestore`, direct-launch bridge arm, the remaining `bridgeScan`/`shimOriginals` consumers, and the TS DRM prefetch tail 95 leaves.

## Code Examples

### The in-process op call (pattern to copy)
```rust
// Source: src-tauri/crates/gamelib-steamlaunch/src/prod.rs:216-230 [VERIFIED: read this session]
impl InstallOps for SteaminstallOps {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let ctx = gamelib_steaminstall::ctx::current();
        gamelib_steaminstall::ops::dispatch(op, ctx.as_deref(), &(self.settings)(), &wire_args(args))
    }
}
```

### The verdict write idiom (replace the `.bridge` sub-record only)
```rust
// Source: gamelib-steamlaunch/src/ports.rs LaunchStore [VERIFIED: ports.rs:438-460]
fn bridge_record(&self, app_id: &str) -> Option<Value>;
fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String>; // Ok(false): no entry, nothing written
```

### The golden case shape
```json
// Source: gamelib-steaminstall/tests/fixtures/golden/redist/redist--failed-depot-key.json [VERIFIED: read]
{ "family": "redist", "case": "redist--failed-depot-key", "tag": "none", "platform": "darwin",
  "seed": { "config": {...}, "library": null, "stores": {...}, "files": {} },
  "steps": [ { "op": "downloadSharedRedistDepots", "input": {...}, "result": {...} } ] }
```

## State of the Art

| Old approach | Current approach | When | Impact |
|--------------|------------------|------|--------|
| objdump import scan in the sidecar | Rust PE scan (`gamelib-scan`) | Phase 63 | Import scan is already Rust; 95 ports its orchestration. |
| TS depot path for bridge installs | `steaminstall_*` Rust ops via shims | 90.1 | The depot leg of 95 is a direct in-process call. |
| TS route verdict | Rust `steamlaunch` route | 90.2 | Install answer already says `bridge`; 95 runs what follows. |
| Parity quirks copied and filed | Fix as you go | 2026-12-06 | Fold the open bridge todos into the port. |

**Deprecated/outdated:** `steam-session` and `steam-user` are retired (Phase 79); the lease is a Rust session now. [CITED: CLAUDE.md Technology Stack]

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | A new `gamelib-steambridge` crate (rather than extending `steamlaunch`) is the right seam, and `steamlaunch` can import the record schema and tables from it without a cycle | Standard Stack, G4 | A layering rework in plan 1; low cost if caught at crate scaffold. |
| A2 | `gamelib-wine::run_wine_command` plus `gamelib-proc` helper spawns cover everything the redist runner does (reg add/query, wineserver -k, installer with a 300 s timeout, kill on cancel) | Pitfall 7 | A missing capability in `gamelib-wine` adds a prerequisite plan. Not checked in depth. |
| A3 | `engine_decide_launch`, `engine_bottle_prepare` and `engine_resolve_tool_settings` can replace `resolveInstallEngineSettings` fully in Rust | What exists today | The engine-settings step needs a small new engine op. |
| A4 | The two rows `parseSharedRedistReply` and `invokeSteamPoll` have no 96-only callers | What 95 deletes | A row deleted too early breaks the launch-time redist call. |
| A5 | Plan count is about 25 to 35 plans in 6 waves (90.1 and 90.2 ran about 26 and 41) | Validation | Planning estimate only. |
| A6 | The verified titles named in the live gate still read `verified` today on the operator's machines | Validation | Run `pnpm bridge-census` first; a title that has regressed since 2026-10 is a baseline defect, not a 95 defect. |
| A7 | Removing a per-game bottle in Rust can reuse the `remove_per_game.rs` guard shape for the Steam bridge request (`steamSafetyRequest`) | G2 | The Steam known-installs input differs from the non-Steam one; may need its own request builder and goldens. |

## Open Questions

1. **G1 scope: install only, or install plus update, verify, uninstall?** Recommendation: all four (the schedule already says so). Needs a user yes before planning, since it moves the plan count.
2. **G2: does bottle removal move to Rust in 95?** Recommendation: yes. The alternative leaves two data-loss-class removals split across languages for one phase.
3. **G3: is a TS DRM tail between two Rust steps acceptable?** It is the smallest design that keeps Rust from calling TS and keeps first-Play fast.
4. **Which titles for the live gate?** See Validation. The operator should confirm the titles are installed or installable on the gate machine.
5. **Does 90.2's `deferred-items.md` list anything bridge-install related?** Not read this session; the planner should read it before the first plan.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc | crate build and tests | yes | cargo 1.99.1 | none needed |
| node + pnpm | jest, meta tools, `bridge-census` | yes | node v22.23.4 | none needed |
| CrossOver | live gate, bottle creation | yes | `/Applications/CrossOver.app` (trial state not checked; run `wine --demo-status` per bottle before any launch) | pinned Wine-Staging + DXVK fallback |
| Mac Steam | install lease, owned-apps | yes | `/Applications/Steam.app` (signed-in state not checked) | Rust CM logon |
| mingw-w64 (`x86_64-w64-mingw32-gcc`, `i686-w64-mingw32-gcc`) | `pnpm build-steam-bridge` builds both shims | yes | `/opt/homebrew/bin` | none; no shim means `shim-not-built` |
| Existing per-game bridge bottles | layout oracle, regression baseline | yes (39) | operator's real profile | build fixtures instead |

**Missing dependencies with no fallback:** none on this machine. The operator works from three machines; the live gate machine must be a Mac with CrossOver and a signed-in Steam.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Rust | `cargo test` per crate; golden replay with scripted ports (`gamelib-steaminstall` and `-steamlaunch` shape) |
| TS | Jest 3-project setup (`pnpm jest`), schedule and port-complete source-text gates |
| Config files | `src-tauri/Cargo.toml` workspace, `.github/workflows/rust-test.yml` (add `-p gamelib-steambridge -p gamelib-steambridge-cli`), `jest.config.*` |
| Quick run | `cd src-tauri && cargo test -p gamelib-steambridge 2>&1 | tail -40` |
| Full suite | `cd src-tauri && cargo test -p gamelib-scan -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steambridge 2>&1 | tail -40`, then `pnpm jest src/backend/__tests__/steamBridgeInstallPortComplete.test.ts src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts 2>&1 | tail -40`, `pnpm codecheck`, `pnpm planning-gates`, `pnpm smoke:sidecar` |

### Phase Requirements to Test Map
| Req / SC | Behavior | Test Type | Automated Command | File Exists? |
|----------|----------|-----------|-------------------|-------------|
| STM-03 SC1 | Import scan, shim placement and redist install produce the same layout | golden replay over fixture trees (file tree manifest with sha1 of placed shim and backup, verdict record, ledger JSON, frames) | `cargo test -p gamelib-steambridge --test golden_place` etc. | Wave 0 |
| SC1 | Orchestration order and frames (lease, dead ends, finishing, one `done`, one toast) | golden over scripted ports, recorded from TS | `cargo test -p gamelib-steambridge --test golden_install_flow` | Wave 0; recorder revives `games.test.ts` install cases from `ec3deff1f^` |
| SC1 | Shim tables parity | existing generated table + parity test | `pnpm jest src/backend/storeManagers/steam/bridge/__tests__/shimTablesRustParity.test.ts` | exists; update when tables move |
| SC1 | Hostile PE and path escapes fail closed | Rust unit + CLI fuzz-style fixtures | `cargo test -p gamelib-scan` | exists for imports; Wave 0 for the two new readers |
| SC1 | Redist lock order and FIFO | two-thread replay of `redist--concurrent-same-cache-fifo` | `cargo test -p gamelib-steaminstall --test golden_redist` then the new runner test | partial |
| SC2 | A verified title installs and still verifies | live gate + `pnpm bridge-census` reading `verified` | `pnpm bridge-census` (real-profile arm, read-only) | exists; re-point at the CLI |
| SC3 | TS deleted, registrations gone | source-text gate: DELETED, FORBIDDEN, KEPT, SELF, scan floor, planted empty walk | `pnpm jest src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` | Wave 0 (shape of `steamInstallPortComplete.test.ts`) |
| SC3 | No schedule row outlives its phase | existing schedule tests, rows retired | the three `*ShimSchedule` tests | exist |
| Rust shutdown | A cancelled redist install leaves no child and the display driver is repaired next run | orphan-style harness on a stand-in wine | `cargo test -p gamelib-steambridge --test shutdown` | Wave 0 |

### Parity oracle: what "same installed layout" means (define it as a tree manifest)
Compare, after a TS run and a Rust run over the same seeded fixture: (1) the relative file tree under the bottle's `steamapps/common/<installdir>` with size and sha1 of every `steam_api*.dll` and `*.gamelib-orig`; (2) the `.bridge` record with `scannedAt` masked; (3) `appmanifest_<id>.acf`; (4) the bottle ledger `gamelib-shared-redists.json` (version stamp, per-GID entries, `settled`, `displayDriver` absent after success); (5) the shared-redist cache index; (6) the ordered frame list (`gameStatusUpdate` statuses and contexts, `steamBridgeSetupRequired` reasons, the single toast); (7) the library flip payload. Anything with a timestamp or an absolute home path is masked with `<HOME>` as in the existing goldens. Wine itself is a scripted port in goldens (record the argv and registry calls), never a real spawn.

### Live gate (SC2), one operator session, per the 90.2 shape
The strict criterion is HELLO plus a clean game-side init log; In-Game never counts. Candidates already verified in the Phase 53 census: Avernum 6 (206060, x86, init-only imports, so D-53-15 applies), Hell Clock (1782460) and Mining Mechs (1603180) (Unity, Player.log), Planet Crafter (1284190) (Unity). [VERIFIED: 53-VERIFICATION.md lines 41-44, 73-79 names and the verified list] Proposed items, each with `expected:` inline and `result:` opening with a status word: (1) `pnpm bridge-census` baseline on the operator's existing install reads `verified`; (2) uninstall then reinstall through the Rust path, then census reads `verified` and the installed tree matches the baseline manifest; (3) a fresh install of one x86 init-only title and one x64 Unity title; (4) a Verify on a bridge title that reports repaired vs clean; (5) an update delta if a stale title is available; (6) a Stop during install leaves no orphan and no half bottle; (7) a CEG title takes the dead end and removes only its own bottle (XCOM 200510 is the recorded CEG case; check a sibling bottle is untouched). Network-off steps follow the offline-UAT rule (off only at the action). Restart `pnpm tauri:dev` after backend changes. Use a throwaway bottle or the gate machine; never install into an operator bottle from a test.

### Sampling Rate
- **Per task commit:** the crate's quick command plus the one touched jest file.
- **Per wave merge:** the full suite command above.
- **Phase gate:** full suite green, three-OS CI green, then the live gate before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] TS golden recorders for each family (under `createFakeHomeProfile()`), revive `games.test.ts` bridge install cases from `ec3deff1f^`
- [ ] `crates/gamelib-steambridge` scaffold, ports, scripted-port test harness, `gate_tags.rs`, MANIFEST floors
- [ ] `steambridge-cli` and the census re-point
- [ ] `steamBridgeInstallPortComplete.test.ts` scaffold (DELETED list empty until the deletion plan, floor and planted-empty guard)
- [ ] `rust-test.yml` `-p` additions

## Security Domain

`security_enforcement` is not set to false in `.planning/config.json`, so this section applies.

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes (lease) | Rust `steamsvc` lease only; the token never crosses (T-90-49); no new credential store. |
| V3 Session Management | yes | A lease is held for the install's whole span and released on every exit (T-90.1-52). |
| V4 Access Control | yes | Containment of every path under the bottle (resolve-and-relative); guarded removal with a trust root (`gamelib-safety`). |
| V5 Input Validation | yes | Numeric-only appId (T-24-06), `sanitize_bottle_name` (no separator, `..` or NUL, T-17-01), bounded PE readers, strict zod-equivalent verdict parse that fails closed. |
| V6 Cryptography | yes (integrity only) | sha1 fingerprints of originals via the workspace `sha1` crate; never hand-rolled. |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Path traversal via exe path or installdir | Tampering / EoP | Containment under the bottle dir; installdir sanitising (`installdirShape` twin); symlinks skipped in walks. |
| Hostile PE (oversized tables, cycles) | DoS | Bounded readers, closure depth and file caps, results not panics. |
| Bottle removal reaching a sibling (the A-WR-01 data-loss class) | Tampering / DoS | `check_removal` before any spawn, `remove_tree` over a `Bottle` target with the Bottles root as trust root; goldens for a sibling name prefix. |
| Overwriting a game file | Tampering | Only `steam_api(64).dll` is replaced, always after a `.gamelib-orig` backup, identity-guarded; a backup carrying shim bytes is refused. This sits inside the DRM boundary (no exe edits, no decryption, no stand-in protocol answers). [CITED: Skill spike-findings-gamelib, "Steam DRM in the bridge"] |
| Secret leakage in logs | Information disclosure | Log app and depot ids, counts and statuses only (T-28-04); keep the log-secret gate green. |
| Child process outliving GameLib | DoS | `gamelib-proc` helper class, registrant, reaper; never a bare spawn. |

## Sources

### Primary (HIGH confidence, read this session)
- `src/backend/storeManagers/steam/gameInstallBridge.ts` (full), `bottleInstallRoute.ts`, `updateBridge.ts`, `verifyBridge.ts` (heads), `bridgeInstallState.ts`, `installFlight.ts` (head), `bridge/{shimGenerate,shimPlacement,shimOriginals,importScan,bridgeScan,peScan,launchTarget,sharedRedistInstall,bridgeRuntime,bridgeVerdict}.ts` (headers and key sections), `steamInstallRuntime.ts`
- `src-tauri/crates/gamelib-steaminstall/src/{bridge_ops,bridge_facts,redist}.rs`, `gamelib-steamlaunch/src/{ports,route,prod,install_route,macho,shim_tables}.rs`, `gamelib-scan/src/lib.rs`, `gamelib-engine/src/bottles/*` (headers), `gamelib-wine/src/wine_cmd/*`
- Schedule and gate tests: `src/backend/__tests__/steam{Launch,Lib,Services}ShimSchedule.test.ts`, `steamInstallPortComplete.test.ts`
- `.planning/{ROADMAP,REQUIREMENTS-v0.11,STATE}.md`, `.planning/research/v0.11/{ARCHITECTURE,FEATURES,STACK,SUMMARY,PITFALLS}.md`, `.planning/phases/90.2-*/90.2-RESEARCH.md` (D-04, D-09, H2, H6), `.planning/milestones/v0.9-phases/53-*/53-VERIFICATION.md`
- Open todos under `.planning/todos/pending/` (titles and bodies of the shared-redist, verify, cancel and metadata items)
- Project skills `spike-findings-gamelib`, `gamelib-conventions`; memory files listed under User Constraints

### Secondary (MEDIUM confidence)
- Local machine observation of bridge bottle layout (read-only `ls`), git history (`ec3deff1f` deleted `games.test.ts`)

### Tertiary (LOW confidence)
- Plan-count and wave estimates (A5)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH, in-repo crates only, no new packages.
- Architecture and boundary: MEDIUM; the schedule tests make the 95 row set hard, but the crate seam and the two-step ops are recommendations.
- Pitfalls: HIGH; each is tied to a file, a todo or a prior-phase decision.
- Live gate: LOW on timing and on which titles still read verified today.

**Research date:** 2026-12-08
**Valid until:** 2026-12-22 (the Steam phases and the schedule tests move quickly; re-run the importer pass and the `deletedBy: 95` awk before planning if more than a week passes)
