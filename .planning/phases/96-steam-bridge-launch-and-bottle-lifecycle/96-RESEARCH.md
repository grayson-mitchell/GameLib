# Phase 96: Steam bridge launch and bottle lifecycle - Research

**Researched:** 2026-12-10
**Domain:** Rust port of the macOS Steam bridge launch path (native helper, per-game bottle lifecycle, wine launch, session monitor, Stop), TS deletion, live gate
**Confidence:** MEDIUM-HIGH (code facts read this session; plan-count and seam recommendations are judgement)

<user_constraints>
## User Constraints (from 96-CONTEXT.md)

### Locked Decisions

- **D-01 (split):** The planner measures first, then splits. The first planner pass sizes the phase. If it comes to more than about 15 plans, the planner proposes a 96 family (96, 96.1, ...) that runs in strict sequence and shares this CONTEXT.md, and the operator approves the split before execution. This is the Phase 95 D-05 precedent. That phase was 8,178 TS lines, measured about 39 plans, and was split four ways. Phase 96 is about 7.5k TS lines scheduled `deletedBy: 96`, plus about 1.8k for the helper under D-02. Retired rows carry the sub-phase that deletes them as their `deletedBy` value, which is legal once the ROADMAP heading exists (91.1 precedent).
- **D-02 (native helper in scope):** The native-helper TypeScript ports to Rust in 96, although it has no `deletedBy` row today. The files are: `src/backend/storeManagers/steam/bridge/helperProcess.ts`, `helperSpawn.ts`, `helperRegistry.ts`, `protocol.ts`, `otherSessionPlaying.ts`, `bridgeRuntime.ts`. Every bridge launch goes through them. The planner adds their schedule rows, and deletes them in 96 unless a 97 caller still needs a shim (D-03). In Rust the helper is a `gamelib-proc` spawn that holds a `shutdown::global()` Registrant (the Rust shutdown convention). Keep D-51-01 and D-51-03 semantics: one helper per appId, and two bridge games may run at once with no lock. The LISTEN/READY line formats are byte-exact with `bridge_helper.c`.
- **D-03 (shared files):** Code that a later phase still calls becomes thin `rustInvoke` shims tagged with that later phase's `deletedBy` (the 90.1, 90.2 and 95 pattern). Phase 96 never pulls in 97 or 98 caller code (95 D-06). The files with mixed 96/97/98 rows include: `gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, `directLaunchBridge.ts`, `bridgeLaunchNotices.ts`, `bridgeInstallDriver.ts`, `enginewine/bottles.ts`, `decision.ts`, `state.ts` and `twin.ts`. Run the raw importer pass and the row census before each deletion plan.
- **Carried forward:** Bottle removal is the Rust shared removal core in `gamelib-engine` (95 D-02, 95.1 OD-1): a guard check, the wineserver stop, a capped `cxbottle --delete --force`, a guard re-check, then a guarded `remove_tree`. Phase 96 reuses it for stop and the sweep (`removeAllSteamInstallCopies`). Only per-game `GameLibSteamBridge-<appid>` bottles exist; the shared bridge bottle is retired, and `sharedBridgeBottleRetired.test.ts` (rules R1-R3) gates TS and Rust. Every new op takes a per-game bottle name only. Rust never calls TS (95 D-03). The bridge deadline's callback map (`bridgeDeadlines`, TS module state sanctioned until 96 by 87-54) goes away; the fired deadline's effects (stop the bottle, the helper and the monitor, then the dialog) become Rust's. Writes into a bottle use a same-directory temp file and a rename, inside a resolved real parent (`originals.rs` `write_file_atomically`, `parent_is_within_bottle`). Ops follow the `src-tauri/src/steambridge_dispatch.rs` pattern: each op holds a Registrant and refuses new work once shutdown starts. Standing rules: fix quirks during the port, do not copy them and file a todo; no back-compat or migration code (there are no users yet); bottled Steam is a narrow fallback and known-bad titles are not rerouted to it; the bridge-verified criterion is strict (HELLO plus a clean game Steam-init log, In-Game never counts).

### Claude's Discretion

- **Bottled Steam (`steam/bottle.ts`, the Phase 17 `GameLibSteam` bottle, `deletedBy: 96`; also `uninstallBottle.ts` and `bottleInstallRoute.ts`):** The default is to port what is scheduled, with no widening of the path. If research finds the bottled-Steam path has no live caller, or that it could be retired instead of ported, put that to the operator as a decision. Do not assume it either way. It is one-way: a retired path cannot be restored without re-porting it. Standing rule: the goal is to eliminate the bottled-Steam path.
- **Live gate (success criterion 2):** The default follows 95 D-04: one operator live gate at the end of the phase, or of the last sub-phase, on this Mac; `pnpm bridge-census` first; then a live launch, run and stop of the titles the census reports as verified, each re-verified under the strict criterion; Phase 53 candidates: Avernum 6 (206060), The Planet Crafter (1284190), Hell Clock (1782460), Mining Mechs (1603180). The planner states how many of the verified titles get a live relaunch versus census-only proof, and why. The roadmap's "every title" wording is the bar to meet or to explicitly negotiate.
- **Game lifetime when GameLib exits:** whether a running bridged game is `SpawnClass::Game` (survives GameLib) or is stopped with its helper and wineserver inside the 5 s `ExitBudget`. The default is to research the current TS behaviour and the todo `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`, then propose. The helper is `SpawnClass::Helper` either way. Treat the choice as a checkpoint decision if it changes what the player sees.
- **Crate shape:** extend `gamelib-steambridge` (it already has `flight.rs`, `ops.rs` and `maintenance/`) and `gamelib-engine` (`bottles/`, `launch/deadline.rs`, `launch/watch.rs`), or add a launch module. The research default is the starting point.
- **Todos:** fold in the open todos that land on ported code (standing rule). The candidates are in `<deferred>`.

### Deferred Ideas (OUT OF SCOPE)

None came up in discussion. Out of scope: Phase 97 (DRM mode, the overlay, known fixes, the bridge arm of the verdict), Phase 98 (shell cutover), Phase 101 (the running poll).

Reviewed todos (not folded; the researcher decides under the fold-in standing rule): `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`, `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge.md`, `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped.md`, `2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md`, `2026-12-05-retire-the-launch-flight-begin-and-wait-rustinvoke-channels.md`, `2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md`.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STM-04 | Bridge launch and bottle lifecycle run in Rust (no requirements file; described in ROADMAP "Phase 96") | Sections "Sizing", "Architecture Patterns" (helper, bottle, session), "Game lifetime", "Golden strategy", "Live gate". SC1 launch/run/stop and bottle create/reuse/remove; SC2 verified titles still verified; SC3 TS and sidecar registrations deleted |
</phase_requirements>

## Project Constraints (from ./CLAUDE.md)

- Tech stack is React + TS on a Rust/Tauri shell; GameLib is independent, so upstream mergeability is not a concern and must not be raised as one.
- Conventions (load `Skill("gamelib-conventions")`): (1) every new `.planning/todos/pending/*.md` carries `severity:`, `platform:`, `ready:` in that order, bare lowercase; (2) a child spawned from `src/` or `meta/` uses `createFakeHomeProfile()`, never a hand-rolled env literal, plus a named real-profile arm where a defect only arms under a populated profile; (3) sidecar handles are `unref()`ed and there is no unbounded boot work; (4) Rust spawns go through `gamelib-proc` (`SpawnClass::Helper`; `Game` only for what must outlive GameLib), long-lived work holds a `gamelib_core::shutdown::global()` Registrant, exit work fits `ExitBudget::DEFAULT` (5 s total, 1.5 s child grace, 3.5 s drains), boot work is bounded, never `PR_SET_PDEATHSIG`, never a hand-rolled kill (`gamelib_proc::kill_tree::terminate_group`); (5) UAT items: `### N.` at column 0, `expected:` inline, `result:` opens with a status word; (6) every task `<verify>` runs `npx prettier --check` over the exact written paths, after `--file-info` shows they are not ignored (`.planning`, `public/locales/`, `.claude`, `graphify-out` are ignored: omit the check there and say so).
- Token economy: executors get named SUMMARY frontmatter only, never "all prior summaries"; carry-forward obligations go into the receiving PLAN.md; test/build/lint output filtered to failures plus the summary line.
- Memory rules that bind this phase: bridge "verified" is strict (HELLO + clean game Steam-init log; no game log = unverified; non-Unity may use a game-originated bridge call D-53-13, init-only imports the shim-logged init D-53-15; DRM mode is 97); bottled Steam is a narrow fallback; `tauri dev` does not rebuild the sidecar (`pnpm build:sidecar` first); dev launch is `pnpm tauri:dev` never `tauri:dev:run`; fresh worktree needs build prep; fix quirks as you go (no "copy and file a todo"); no back-compat; UAT checkpoints explained in plain language; never ask the operator to type "quit"; commit via `--files` only.
- gsd-tools `commit "msg" path` sweeps all dirty `.planning`; use `--files`.

## Summary

Phase 96 is the largest Steam-bridge port so far and does not fit in one phase. A raw census over the four schedule tests finds 107 object rows with `deletedBy: 96` (98 resolve to a real source file or named table; the rest are planted gate fixtures), over 27 row-carrying files totalling 6,507 lines. That is the "7.5k" figure and it undercounts, because the biggest files carry no row: the launch cluster (`gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, `bridgeBottleLifecycle.ts`, `bottleProcessMonitor.ts`) are covered only by the whole-directory bridge-file rules. Measured by working set, the production TS in play is about 13.7k lines (helper 2.5k, bottle lifecycle and engine shims 2.2k, launch cluster 4.0k, session monitor 1.2k, bottled Steam 1.8k, drivers 1.4k, `twin.ts` 0.65k) with about 20.5k lines of tests around it. Phase 95 measured 8,178 lines, was first estimated at about 39 plans, was planned as 15+21+16+21 = 73 and executed as 22+21+18+24 = 85. At that density 96 is well above 15 plans. **Recommend a four-way split** (96 native helper; 96.1 bottle lifecycle and engine shims; 96.2 launch session; 96.3 cutover, TS deletion, bottled-Steam disposition and the live gate), with a fifth sub-phase only if the operator chooses to port bottled Steam.

Three findings change the plan shape. (1) **The 96/97 seam runs through `fireBridgeWineLaunch`**: one 670-line function interleaves the TCP launch (96) with DRM mode, the overlay, known fixes and DLL overrides (97). Rust cannot call TS, so 96 must make the Rust launch an op that takes the 97-prepared inputs as data (final settings, command parts, cfg fix lines) and let a thin TS residue (tagged 97) keep orchestrating until 97. (2) **The ops are synchronous** (`ops.rs` sync-entry rule) but a game session lasts hours, so the session, monitor and fired-deadline effects must be tokio tasks holding Registrants, the way `gamelib-engine`'s deadline and watch already are, not an op that blocks. (3) **Bottled Steam has live callers** (a "Fall back to bottled Steam" button, CEG titles, user-forced route, Rust `route.rs` arms, five installs in this Mac's `GameLibSteam` bottle). It cannot be called dead; that is an operator decision, evidence below.

**Primary recommendation:** Split 96 into 96, 96.1, 96.2, 96.3 in strict sequence, record every flow from the real TS before porting it, make the Rust launch op take 97 inputs as data, keep bridged games as stop-on-exit (no player-visible change), and decide bottled Steam (port vs retire) before the first planner pass because it sizes 96.3 and the monitor port.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Native helper spawn, readiness probe, other-session guard, one-per-appId registry | Rust crate (`gamelib-steambridge`, new `helper/`) | Rust shell (`steambridge_dispatch.rs` fills ports) | Helper is a `gamelib-proc` Helper child holding a Registrant; crate never calls TS |
| Helper protocol frames (HEALTH/HELLO/WHOAMI) | Rust crate | — | Readiness probe is the only TS-side protocol client; wire is also spoken by the C shim and helper |
| Per-game bottle provision / stop / end-of-session kill / discard / reap | Rust (`gamelib-engine` bottles + a new bridge composition in `gamelib-steambridge`) | Shell `ShellBridgeEngine` op port | Engine already owns create, kill, reap, remove ops; the TS file only composes them |
| Wine launch of the game and its capture | Rust (`gamelib-wine` `run_wine_command`, Helper class) | `gamelib-steambridge` session module | Same function the TS reaches today through `wine_command` |
| Process monitor, launch deadline, fired-deadline effects, session registry | Rust (tokio tasks in `gamelib-steambridge` session module, reusing `gamelib-engine` deadline/process_listing) | Shell notification/dialog ports | Replaces the TS monitor and the `bridgeDeadlines` callback map |
| Per-appId launch single flight, the `monitors.phase` answer the route reads | Rust | — | Replaces the `NoLiveBottleMonitors` placeholder (`steamlaunch_dispatch.rs:148`) |
| DRM mode, overlay, known fixes, DLL overrides, engine-dialog prep | TS (kept as thin residue, `deletedBy: 97`) | Rust op takes their outputs | 97 owns them; Rust never calls TS |
| Router, quit handler, sidecar registrations that name these modules | TS (98/99) | — | Shell cutover is out of scope |
| UI dialogs for failures (`steamBridgeSetupRequired`, didn't-start) | Frontend via frames from Rust | — | Frames already exist; keep payload shapes |

## Standard Stack

### Core (all in-repo; no new external packages expected)

| Crate | Role | Why |
|-------|------|-----|
| `gamelib-steambridge` | home of the new `helper/` and `session/` (launch, monitor, stop) modules and ops | already holds install/maintenance ops, flights, ports, `BridgeCtx`, `steambridge_dispatch.rs` wiring [VERIFIED: `src-tauri/crates/gamelib-steambridge/src/lib.rs`, `ops.rs:1-110`] |
| `gamelib-proc` | `spawn_helper_tokio` for the native helper; `kill_tree::terminate_group`; `ChildSet` | the only allowed spawn path [VERIFIED: `gamelib-proc/src/spawn.rs:89-113`] |
| `gamelib-engine` | bottle ops (`bottles/*`), deadline (`launch/deadline.rs`), process listing (`launch/process_listing.rs`), ledger | already reached from the bridge crate through the `BridgeEngine` op port [VERIFIED: `steambridge_dispatch.rs:75-86`] |
| `gamelib-wine` | `run_wine_command` for the game launch | already a dependency of `gamelib-steambridge` [VERIFIED: `Cargo.toml` `gamelib-wine`] |
| `gamelib-launch` | game-class spawn and funnel flights | only if the Game-class option is chosen (not recommended) |

### Supporting
`tokio` (`rt`, `time` today; the helper readiness probe needs `net` and `io-util`, the session needs `sync`; features of an already-locked crate, so no new package) and `tokio-util` (`CancellationToken`). A direct dependency of `gamelib-steambridge` on `gamelib-engine` and `gamelib-proc` is cycle-free: neither depends on a steam crate [VERIFIED: `gamelib-engine/Cargo.toml` deps list: core, store, proc, safety, i18n]. [ASSUMED: `gamelib-steambridge` does not yet list `gamelib-proc`/`gamelib-engine` directly; the Cargo.toml read this session shows neither, so adding them is a manifest change the planner must make.]

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| New modules in `gamelib-steambridge` | a new `gamelib-steamsession` crate | Splitting later is cheap; a new crate adds workspace, CI and README work for no gain now. Keep in the bridge crate. |
| Reuse `gamelib-engine` `launch/watch.rs` | write a bridge monitor | `watch.rs` is the non-Steam first-match signal with no stop/emptying semantics; reuse its prefix derivation and `process_listing`, write the monitor state machine new. |

**Installation:** none. **Version verification:** not applicable (workspace crates). **Package legitimacy audit:** no external package is introduced; if a plan adds one, run `gsd_run query package-legitimacy check --ecosystem crates <pkg>` first and gate it behind `checkpoint:human-verify`.

## Sizing (question 1)

### Row census (steamLaunch, steamServices, engineWine, steamLib schedules; AST scan, this session)

| Schedule test | Rows `deletedBy: 96` (AST) | Rows 97 | Rows 98 |
|---|---|---|---|
| `steamLaunchShimSchedule.test.ts` | 27 | | |
| `steamServicesShimSchedule.test.ts` | 30 | | |
| `engineWineShimSchedule.test.ts` | 41 | | |
| `steamLibShimSchedule.test.ts` | 9 | | |
| **Total** | **107** (98 resolve to a source path or named table) | 65 | 56 |

`launchPortComplete.test.ts` adds two glue rows (`launchrust/raise.ts` `createRustWindowRaiser`, `launchrust/launchUtils.ts` `checkWineBeforeLaunchRust`, lines 1196 and 1210, `deletedBy: 96`); `engineWinePortComplete.test.ts` lists the survivor set (no `deletedBy` field; comment at 748 names `removeBridgeBottle`); `steamLaunchPortComplete.test.ts:482` and `steamLibPortComplete.test.ts:906` carry `deletedBy: 96` only inside planted fixtures; `sharedBridgeBottleRetired.test.ts` has none. [VERIFIED: grep and AST census this session.]

Row-carrying files (rows per file, lines): `enginewine/twin.ts` 13 rows (653), `enginewine/bottles.ts` 13 (288), `bottleInstallRoute.ts` 4 (300), `bridgeInstallDriver.ts` 5 (569), `bridgeMaintenanceDriver.ts` 5 (461), `uninstallBottle.ts` 6 (536), `bridge/bridgeStopProbe.ts` 3 (80), `session/bridgeShims.ts` 7 and `bridgeReplies.ts` 7 (shared with 97, partial), `session/installShims.ts` 3, `installReplies.ts` 3, `installFlight.ts` 3, `enginewine/decision.ts` 4 (150), `deadline.ts` 3 (151), `bridge/bridgeInstallForm.ts` 2 (264), `bottleGameSettings.ts` 2 (61), `bridge/bridgeLaunchUpdateGate.ts` 1, `bridgeLaunchNotices.ts` 1 (573), `launchTarget.ts` 1, `enginewine/state.ts` 1, `fallback.ts` 1, `selectionView.ts` 1, `launchrust/raise.ts` 3, `launchUtils.ts` 1, `launcher.ts` 1, `mirror/oneWayFrames.ts` 1, and three named tables (`SESSION_SHIMS` 3 rows, `LIBRARY_SHIMS` 2, `SESSION_FILE` 3: `bridgeLaunchesInFlight`, `bridgeLaunchBottles`, `bottleSettles`). The 27 files total 6,507 lines but several (session shims/replies, `installFlight.ts`) shrink rather than disappear. [VERIFIED: census JSON; line counts by `wc`.]

### Files with no row that the phase must still delete or shrink (the larger half)

| Group | Production lines | Test lines | Owner after 96 |
|---|---|---|---|
| Native helper (D-02): `helperProcess` 822, `helperSpawn` 343, `helperRegistry` 186, `protocol` 439, `otherSessionPlaying` 360, `playHere` , `bridgeWaitNotice`, `steamOfflineMode`, `steamApiPin`, `bridgeRuntime` 39 | 2,501 | 7,887 | delete (see `bridgeRuntime.ts` finding) |
| Bottle lifecycle and engine shims: `bridgeBottleLifecycle` 812, `provisionBottle` 542, `bridgeBottleReap/Settle`, `engine/{fallbackBottleCall,prepareBottle,engineSync}`, `enginewine/{bottles,fallback,decision}` | 2,231 | 3,622 | delete |
| Launch cluster: `gameBridgeLaunch` 687, `gameBridgeWineLaunch` 866, `gameBridgeLaunchGate` 100, `bridgeLaunchNotices` 573, route/update-gate/stop-probe/launchTarget/bridgeConfig, `gameEngineDialogs` 228, `gameSessionState` 395, `steamLaunchRuntime`, `engine/bridgeDeadline`, `enginewine/{deadline,state,selectionView}` | 3,955 | (in monitor row) | shrink to 97 residue, rest delete |
| Session monitor: `bottleProcessMonitor` 890, `bottleLaunchSignals` 220, `bridgeServerWatch` 82 | 1,192 | 3,488 | delete (two monitor kinds: see bottled Steam) |
| Bottled Steam: `bottle.ts` 476, `bottledSteam.ts` 484, `uninstallBottle.ts` 536, `bottleInstallRoute.ts` 300 | 1,796 | 1,201 | operator decision |
| Drivers: `bridgeInstallDriver`, `bridgeMaintenanceDriver`, `bottleGameSettings`, `bridgeInstallForm` | 1,355 | 2,297 | shrink or delete |
| `enginewine/twin.ts` | 653 | — | 13 rows 96, 4 rows 98 |
| **Total** | **~13.7k** | **~20.5k** | |

[VERIFIED: `sizes.cjs` scan this session; groups are my classification, so the totals are a working-set size, not a deletion count. About 3-4k of the launch and driver lines stay as 97/98 residue.]

### Importer graph (prod importers only; raw pass, comments intact; re-run before each deletion plan per D-03)

- `gameBridgeLaunch.ts` <- `gameBridgeLaunchGate.ts` only. `gameBridgeLaunchGate.ts` <- `bridge/bridgeLaunchRoute.ts` (row `launchBridgeRouteInFlight`, 97) and `bridge/directLaunchBridge.ts` (rows 97). Both entry points <- `router/steamRouter.ts` (98). So the TS launch chain bottoms out in 97 entry points: `launchBridgeGame` survives 96 as a thin shim.
- `gameBridgeWineLaunch.ts` <- `gameBridgeLaunch.ts` and `bridge/drm/drmModeLaunch.ts` (97). The 97 DRM arm calls `fireBridgeWineLaunch(drm)`, so that export stays as a 97-tagged residue.
- `bridgeLaunchNotices.ts` <- bridgeLaunchRoute (97), drmModeLaunch (97), gameBridgeLaunch, gameBridgeWineLaunch.
- Helper cluster: `helperProcess.ts` <- `gameBridgeLaunch.ts` only; `helperSpawn.ts` <- helperProcess, `bridgeWaitNotice.ts`; `helperRegistry.ts` <- `services/types.ts`, `sidecar/bootstrap.ts`, helperProcess, helperSpawn; `protocol.ts` <- helperProcess, helperSpawn; `otherSessionPlaying.ts` <- helperProcess, `gameBridgeLaunch.ts`, **`playHere.ts`** (the "Play here" kick, registered in `sidecar/steamFlowRegistration.ts:109`). `bridgeRuntime.ts` <- `services/types.ts`, `bootstrap.ts`, `drm/drmLaunchSetup.ts`, `overlay/overlayLaunch.ts`.
- `bridgeBottleLifecycle.ts` <- bridgeLaunchNotices, bridgeStopProbe, `drm/bottleProcesses.ts`, `drm/drmLaunchSetup.ts`, `overlay/launchOverlay.ts` (all 97), `bridgeInstallDriver.ts`, `gameBridgeWineLaunch.ts`, `library/acfState.ts`, `uninstallBottle.ts`. So 97 files still call lifecycle exports (stop, end-session kill): they become shims, not deletions.
- `bottle.ts` has 21 prod importers including `library/{acfState,acfUpdateState,installRoot,installedMap,uninstallPolling}`, `session/refreshShim.ts`, `bridge/launchTarget.ts`, `services/types.ts` and `sidecar/bootstrap.ts` (`getBottleSteamappsDir`, `BottleSettingsDeps`, `SteamBottle`). **`bottle.ts` has no schedule row** (only an importer-list entry at `engineWineShimSchedule.test.ts:126`), contrary to the CONTEXT annotation; its library-facing helpers outlive 96 whatever happens to bottled Steam.
- `enginewine/twin.ts` has 29 prod importers; the non-Steam managers import only `engineKeyFor`, which is not a 96 row, so the 13 rows are Steam-only. `enginewine/deadline.ts` <- `sidecar/handlers.ts` (the `engineDeadlineFired` handler), `engine/bridgeDeadline.ts`, `gameBridgeWineLaunch.ts`.
- `steamLaunchRuntime.ts` <- `services/types.ts`, `bootstrap.ts`, `bottle.ts`, `bridgeBottleLifecycle.ts`, `provisionBottle.ts`.

### Estimate and split

Phase 95 as a ratio: 8,178 TS lines gave 85 executed plans (about 96 lines per plan, gap closures included); the first planner pass said 39, the four sub-phase plans summed to 73. 96's gross working set is about 1.7x that, but 25-30% remains as 97/98 residue. **Planning estimate: 60-90 plans at 95's depth; certainly above 15.** [ASSUMED: scaling by line count; flow complexity (a live helper state machine, a process monitor, a deadline) argues for the upper half of the range.]

Proposed 96 family (strict sequence, shared `96-CONTEXT.md`, each with its own record, port, delete rhythm; mirror of 95 / 95.1 / 95.2 / 95.3 where 95 = foundation + tracer, 95.1 = leaf runner and removal, 95.2 = main op, 95.3 = remaining ops, deletion and the live gate):

| Sub-phase | Covers | Rough plans | Why this order |
|---|---|---|---|
| **96** | Recorders and tracer (rig, first family, gate_tags + MANIFEST floors). The native helper: protocol frames, spawn (`spawn_helper_tokio`), LISTEN/READY/INIT parsing, readiness state machine with Steam wait and 480 fallback, other-session guard and "Play here" kick, per-appId registry, pin resolver call, `isBridgeHosting` re-point. Ops `steambridge_helper_ensure`, `_stop`, `_hosting`, `_other_session`, `_play_here`. TS helper files deleted, TS launch calls the ops through shims tagged 96.2 | 20-26 | The leaf everything else calls (monitor `onStopped`, deadline effects, Stop all stop a helper) |
| **96.1** | Bottle lifecycle: `provisionBridgeBottle`, `stopPerGameBridgeBottle`, `endPerGameBridgeBottleSession`, `discardNewBridgeBottle`, `killBridgeBottleWineServer`, settle and reap scheduling, shared-redist adapter, the engine shims (`bottles`, `fallback`, `decision`, `selectionView`, engine sync, prepare, fallback-bottle call). Install driver stops calling TS provisioning | 18-24 | The monitor end and the deadline effects need these; provisioning must leave TS before the install driver can shrink |
| **96.2** | The launch session: `steambridge_launch` op (resolve exe, readiness gates, placement, helper, cfg write, wine fire), tokio session registry (replaces `NoLiveBottleMonitors`), the process monitor (bridge kind), the launch deadline with Rust-owned effects, first-match, self-exit settle, headless-wineserver watch, Stop (`stopBridgeSession`), exit-budget drain, session-end wait op for the 97 residue | 22-30 | Depends on helper and bottle ops; the largest and riskiest sub-phase |
| **96.3** | Cutover: TS launch files shrunk to 97 residue or deleted, enginewine shims and `twin.ts` rows deleted, sidecar registrations and channels retired, schedules and port-complete lists final, todo folds, bottled-Steam disposition, **the one live gate** (D-04 shape) | 14-22 | Deletion needs everything ported; the gate runs last |
| *96.4 (only if the operator ports bottled Steam)* | `bottle.ts`, `bottledSteam.ts`, `uninstallBottle.ts`, `bottleInstallRoute.ts`, the second monitor kind | 10-16 | Sized by the disposition decision |

Retired rows carry the deleting sub-phase as `deletedBy` (legal once the `### Phase 96.N:` ROADMAP headings exist; 91.1 precedent). [CITED: 96-CONTEXT D-01; `steamLaunchShimSchedule.test.ts:12-16` states `deletedBy` may be an inserted decimal phase the roadmap declares.]

## Architecture Patterns

### System Architecture Diagram

```
Play click -> Rust steamlaunch_play (route verdict; single flight) -> bridge route
   |  (unchanged in 96) hands { route, flightId } to TS bridge branch
   v
TS residue (deletedBy 97): launchBridgeRouteInFlight -> update gate (Rust gate op) -> launchBridgeGame shim
   |  TS-only 97 steps run here and PRODUCE DATA: DRM detect/mode, overlay env, known fixes, DLL overrides, engine dialogs
   v   rustInvoke steambridge_launch { appId, exePath, final launch settings, command parts, cfg fix lines, flags }
gamelib-steambridge session::launch   (op holds `steambridge` Registrant, refuses after shutdown)
   |  resolve exe -> bottle/exe readiness -> engine decision (engine ops) -> place shim (existing op, in-process)
   |  -> record bridge verdict / DRM signal / prescreen -> helper::ensure (spawn + readiness, Steam wait)
   |  -> write gamelib_bridge.cfg (atomic, contained) -> arm deadline -> record game running (ledger)
   |  -> wine launch (Helper-class run, wait:false) -> start session task -> op returns { launched }
   v
tokio session task (holds a `steambridge-session` Registrant while the session lives)
   monitor poll (ps listing) --first match--> cancel deadline, status 'playing'
        |-- game gone --> stop helper, ledger stopped, settle bottle (self-exit only), 'done'
        |-- launcher exits before match --> didn't-start notice rules
        |-- wineserver gone while game matched --> end session (headless watch)
   deadline fired (180 s, no match) --> stop monitor, `wineserver -k` (15 s cap), stop helper, clear record, done, didn't-start dialog
   quit/shutdown token --> drain: stop helper + wineserver within the 3.5 s drain budget
   v
TS residue awaits `steambridge_session_wait` (97 hooks: DRM trace re-log, overlay exit notice), then `launch_flight_end`
Stop click -> steambridge_stop (bottle stop, helper, monitor)  -> Rust stop cascade (router calls it until 98)
```

### Recommended structure
```
src-tauri/crates/gamelib-steambridge/src/
  helper/   mod.rs (ops, registry) spawn.rs (spawn_helper_tokio, line relay) lines.rs (LISTEN/READY/INIT) probe.rs (frames, HEALTH/HELLO/WHOAMI)
            ready.rs (state machine) other_session.rs (guard, kick) ports.rs
  session/  launch.rs monitor.rs deadline.rs stop.rs registry.rs (per-appId; replaces NoLiveBottleMonitors) cfg.rs (gamelib_bridge.cfg)
  bottle/   provision.rs stop.rs end_session.rs discard.rs settle.rs
  ops.rs    OPS gains the new channels
tests/golden_helper_ready.rs golden_other_session.rs golden_launch_flow.rs golden_session.rs golden_bottle_lifecycle.rs shutdown_session.rs
tests/fixtures/golden/{helper_ready,helper_pure,other_session,launch_flow,session_monitor,bottle_lifecycle}/ + MANIFEST.json {count, floor}
src/backend/testUtils/steamBridgeOracle/  new rigs (helperRig, launchRig, bottleRig) + *.oracle.test.ts; deleted with their TS
```

### Pattern 1: Record from the real TS, then replay (95.1 to 95.3 rhythm)
**What:** an oracle test drives the real TS under `createFakeHomeProfile()`, `TZ=UTC`, pinned `Date`, with a scripted `requestRustInvoke` that rejects an unscripted channel by name; `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` writes, default compares; Rust replays through scripted ports. Families get a `MANIFEST.json {count, floor}` and are named in `gate_tags.rs` `FAMILIES` (now 13) with `TAG_FLOOR` per live-gate tag. [VERIFIED: `testUtils/steamBridgeOracle/harness.ts:1-75`, `tests/gate_tags.rs:25-60`, `golden/bottle_remove/MANIFEST.json` = `{"count": 26, "floor": 26}`]
**Rule:** record before deleting (95.3 Pitfall 1). The install rig `installFlowRig.ts` and the maintenance rig were deleted with their flows, so each new rig is written fresh from git history patterns.

### Pattern 2: A port per effect, filled by the shell, scripted in goldens
Put each effect behind a trait in the crate (`install/ports.rs` is the example): process listing, clock, notifier/frontend frames, wine runner, helper spawner, engine ops (`BridgeEngine`), owner store (`bridge_failed`, `bridge_running`), disk and file ports. The shell fills them at boot with no I/O (`steambridge_dispatch.rs:60-90`). Do not widen `BridgeCtx` (built as a literal in several places per the 95.3 research); give the session its own slot like `RedistCtx` and `InstallCtx`.

### Pattern 3: Start/wait ops for long-lived work, never a blocking op
`ops.rs` states every op is synchronous on the rustInvoke worker thread. A session outlives any op. Follow `gamelib-engine`: the crate-owned runtime (`lib.rs:1461-1485`) runs deadline tasks that hold an `engine-deadline` registrant, end with the shutdown token, and are cancelled by op [VERIFIED: `launch/deadline.rs:103-146`]. The launch op returns when the game is spawned (or refused); a separate `steambridge_session_wait` op (long-poll like `launch_flight_wait`) lets 97 TS residue observe the end without a reverse channel.

### Pattern 4: Inputs from 97 arrive as data
`fireBridgeWineLaunch` today calls `applySteamBridgeKnownFixes`, `applyBridgeBottleDllOverrides`, `buildDrmLaunchEnvironment`, overlay token merges and registry commands inline (`gameBridgeWineLaunch.ts:331-528`). Rust must not call TS (95 D-03). Split so TS runs those steps first and passes: the final `GameSettings` (env), the `commandParts` (exe, `steamBridgeLaunchCommandParts`, drm prefix, extra args), the cfg `fixLines`, `startFolder`, and flags (`withoutSteam`, `drm`, `overlay`). The same two-step shape as 95.2 install (`{ result, drmPrefetch }` then `_finish`, [VERIFIED: 95.3-RESEARCH Pattern 3]). 97 later moves the data producers into Rust and the TS residue vanishes. [ASSUMED: this seam; it is the one that avoids both a Rust-to-TS call and duplicating the session machinery until 97. Confirm with the operator at the 96 checkpoint.]

### Anti-Patterns to Avoid
- **A blocking launch op** that waits for the game. Use start plus tasks plus wait.
- **A hand-rolled spawn or kill** in the crate; the port-complete source rules fail on `Command::spawn`, `libc::kill`, `PR_SET_PDEATHSIG`, `remove_dir_all`.
- **Copying a TS quirk and filing a todo** (memory: regretted). Fix as you go; record deliberate deltas in `deltas.json`.
- **Keeping a TS-side registry** (`helpers`, `bridgeLaunchBottles`, `bridgeLaunchesInFlight`, `bottleSettles`) alongside the Rust one: two truths. The Rust registry is the only one once its op lands.
- **Reading `bridgeRuntime.ts` as helper code.** See Pitfall 8.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Child spawn, group kill, reaper coverage | a `Command::spawn` + manual signals | `gamelib_proc::spawn_helper_tokio` / `terminate_group` | pgid<=1 refusal, kill-on-close Job, reaper on SIGKILL [CITED: gamelib-conventions] |
| Bottle stop, kill wineserver, reap, remove | new shell-outs to `wineserver`/`cxbottle` | engine ops `engine_bottle_kill_wineserver`, `_reap_survivors`, `_remove_bridge`, `_create_fallback`, `create_crossover_bottle` | guards and caps already ported and tested (95.1) |
| Pinned dylib resolution | re-fetch/verify the dylib | existing `steam_api_pin_resolve` Rust op, called in-process | TS `steamApiPin.ts` is a thin 10 s-bounded caller [VERIFIED: `steamApiPin.ts:1-40`] |
| Shim placement, launch-exe resolution, verdict writes | re-port | the Phase 95 ops, called in-process | already Rust |
| Atomic cfg write | `fs::write` | `write_file_atomically` and `parent_is_within_bottle` (`originals.rs`) | carried-forward rule |
| Wine command assembly | argv building | `gamelib_wine::wine_cmd::command::prepare_wine_command` via `run_wine_command` | the same function 87/88 use (D-22 "extend, never re-port") [VERIFIED: `wine_command.rs:1-20`] |
| i18n for dialogs | string literals | the engine `Catalog` and `t_unescaped` (`deadline.rs` didn't-start/notDetected copy) | profile-language rendering (G-95.2-3) |
| Game status frames | new frame shapes | `gameStatusUpdate` through the existing frontend port (`stop.rs` `GAME_STATUS_UPDATE`) | UI already consumes them |

**Key insight:** every leaf this phase needs already exists in Rust as an op or function. The port is composition (a helper state machine, a launch sequence, a monitor) plus deleting the TS that composed them, not new low-level capability.

## Runtime State Inventory (migration phase)

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `steam_metadata` `.bridge` record (verdict, scan, mode, `launchTarget`); engine ledger and bottle engine markers; owner `bridge_failed` ids and bridge-running flags (`steamlib_bridge_failed`, `_bridge_running_set/clear`) | Code only: the Rust session writes the same records through the owner and engine in-process. No data migration (no users, no back-compat). |
| Live service config | None outside git (the bridge talks to the operator's running Mac Steam) | None |
| OS-registered state | Per-game CrossOver bottles `GameLibSteamBridge-<appId>` (about 40 on this Mac) and the bottled-Steam bottle `GameLibSteam` | Code only; bottles are reused as-is (verified in census). Do not create, delete or modify them from tests; the operator's bottles are a read-only layout oracle. |
| Secrets/env vars | Per-spawn `GAMELIB_BRIDGE_SECRET` (env only, 64 hex), written to `gamelib_bridge.cfg` | Rust generates the 256-bit secret with the OS RNG (`getrandom` or equivalent already locked), never logs it, same env name. [VERIFIED: `protocol.ts:168`, `helperSpawn.ts:151-163`] |
| Build artifacts | `public/bin/<arch>/darwin/` bridge helper binary and shims (`pnpm build-steam-bridge`); the sidecar bundle (`pnpm build:sidecar`); per-appId helper state dirs `<steamBridgeHelperStateDir>/<appId>[/identity]` with `steam_appid.txt` | Keep the helper path, state-dir layout and `steam_appid.txt` behaviour identical; rebuild the sidecar before live tests (memory). |

## Bottled Steam (question 2): evidence only, operator decision

**Live callers exist; it cannot be called dead.** [VERIFIED: files read this session]
- **UI:** `SteamBridgeSetup.tsx:299-314` renders "Fall back to bottled Steam" whenever `fallbackAvailable` is set, and `gameBridgeLaunch.ts` sends `fallbackAvailable: true` on most failures (exe not resolved, bridge not installed, shim refresh failed, CEG, helper not ready except Steam-state causes, cfg write). `setSteamBridgeUserRoute` (`common/types/ipc/steamAuth.ts:65-68`) accepts `'bottle'`.
- **Rust routing:** `route.rs` yields `Route::Bottle` for failed-this-session (535), user-forced bottle (545), SteamStub-or-CEG `known-bad` drm-wrapped (556), and an x64 title with no win64 shim (579). `launch_route` returns `LaunchRoute::BottledSteam` or `BottleSetupRequired` when no per-game bridge bottle holds the bits (`route.rs:1316-1362`); `install_route` returns `InstallRoute::Bottle` and `has_bottled_steam_copy` keeps a title on the bottled path (`route.rs:1087-1095`).
- **TS callers (prod):** `bottledSteam.ts` <- `bridgeLaunchRoute.ts`, `provisionBottle.ts`, `steamLaunchRuntime.ts`; `uninstallBottle.ts` <- `steamAuthFlowRegistration.ts`, `bridgeMaintenanceDriver.ts`, `steamRouter.ts`; `bottleInstallRoute.ts` <- `steamRouter.ts`, `launchReplies.ts`; `provisionBottle.ts` <- `steamAuthFlowRegistration.ts`.
- **Data on this Mac:** the `GameLibSteam` bottle exists with 5 appmanifests: 200510 (XCOM, CEG), 206020 and 206040 (Avernum 4/5), 2142790 (Fields of Mistria), 228980 (shared redists); `common/` holds Avernum 4, Avernum 5, Fields of Mistria, Gothic 1 Remake, Steamworks Shared, XCom-Enemy-Unknown. Census shows XCOM as `known-bad | drm-wrapped` and Avernum 4/5 "unverified (no per-game bridge bottle)".
- **Spike basis:** CEG (`drm-wrapped`, 3 of 389 owned games) "is the only justified route into bottled Steam" (spike 036/037/044/045); SteamStub titles take 97's DRM mode instead. [CITED: spike-findings-gamelib, Steam DRM in the bridge]

**What retiring would do** (one-way): CEG titles lose their only launch route; the "Fall back" button and `fallbackAvailable` would go; `route.rs` `BottledSteam`/`BottleSetupRequired`/`InstallRoute::Bottle`/`Route::Bottle` arms and their goldens would be removed (Rust work in `gamelib-steamlaunch`, which 96 otherwise does not touch); the `kind: 'bottled-steam'` monitor arm would not be ported; `bottle.ts` still cannot be deleted (21 prod importers, library helpers); the 5 installs here become unmanaged. **What porting costs:** about 1.8k TS plus a second monitor kind, a bottle setup (`provisionBottle`) flow, a bottled depot install and a launch via `tellBottledSteamToLaunch`, roughly a fifth sub-phase.
**Ask the operator before the first planner pass**, because it sizes 96.3/96.4 and the monitor design. Standing rule says the goal is to eliminate the path; the evidence says the only defensible user is CEG titles (3 of 389).

## Game lifetime on GameLib exit (question 3)

**Current TS behaviour** [VERIFIED unless noted]:
- The game's wine launch is `runWineCommand({ wait: false, ... })` with no `spawnClass` (`gameBridgeWineLaunch.ts:780-808`); `runnerAdapter.ts:264` defaults `spawnClass: options?.spawnClass ?? 'helper'`, so the Rust run is a `SpawnClass::Helper` (`wine_command.rs:15` "Helper class (every other wine command)"). Helpers die with GameLib: group kill at graceful exit within the child grace, reaper on SIGKILL.
- The native bridge helper is a TS-spawned long-lived child of the sidecar (`helperSpawn.ts:298`, `runner.spawnLongLived`), so it dies with the sidecar group.
- Graceful quit: `quitHandler.ts:195-260` asks "quit anyway?" when `isBridgeHosting` (the TS registry `hasLive()`), a game is running or a download is; on Yes it runs `runner.teardownAll()` (stops the helper), `killAllTracked()`, `killTrackedRust()` (Rust-tracked games and helpers) and `abortAll()`.
- SIGKILL: the sidecar group and helper-class runs are killed by the reaper (todo premise, `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`; `.planning` conventions "D-15 interim").
- So **today a bridged game ends when GameLib exits, on every path**, and the helper ends with it. The todo's own 88.3-22 update says non-bridge launches became Game class and survive, and that bridge titles "keep the D-15 interim until Phases 95 to 97".

**Proposal: stop-on-exit, not `SpawnClass::Game`.** The shim in the game process talks to a loopback helper GameLib owns (port and secret in `gamelib_bridge.cfg`); the helper is `SpawnClass::Helper` either way (CONTEXT) and cannot outlive GameLib. A Game-class game left running would have a dead helper: no achievements, stats, friends or presence, Mac Steam's "playing" claim released, and no re-adoption path for a bridged session (88's re-adoption covers Game-class tracked runs, not helper plus cfg state). Stop-on-exit also keeps the quit dialog meaning what it says. Implementation: the session holds a `steambridge-session` Registrant; its drain (within `ExitBudget` 3.5 s) runs the Rust equivalents of helper stop and `wineserver -k` for the session's own bottle; the wine launcher stays a Helper-class child covered by the child grace and the reaper. **Player-visible change: none.** `isBridgeHosting` must be re-pointed to a Rust query (`steambridge_helper_hosting`, or the session registry) because the TS `hasLive()` registry is deleted; `quitHandler.ts` is a 98/99 file, so it keeps a one-call shim. [ASSUMED: a surviving wineserver after a SIGKILL is reclaimed by the existing reap/settle logic on the next launch; not measured.]

**Todo `...ts-launched-games-die-on-gamelib-sigkill-unix.md`:** fold in as a disposition, not a fix. The bridge arm resolves as "bridged games intentionally die with GameLib" (record in the todo's closure section and move it to `completed/`), unless the operator picks Game class. **Treat as a checkpoint decision** only if the operator wants Game class, since that changes what the player sees (game survives, Steam features lost) and needs a re-adoption design. Default: no checkpoint.

## Crate shape, dispatch, and the deadline move (question 4)

- **Home:** new modules in `gamelib-steambridge` (`helper/`, `session/`, `bottle/`), calling engine ops through the existing `BridgeEngine` port and the Phase 95 ops in-process. Add direct deps on `gamelib-proc` and `gamelib-engine` (cycle-free). The shell wiring stays in `steambridge_dispatch.rs`: `ShellBridgeEngine` (`:75-86`) already reaches `engine_bottle_kill_wineserver`, `engine_bottle_reap_survivors`, `engine_cx_resolve_bin_dir`. [VERIFIED]
- **Dispatch:** add ops to `ops.rs` `OPS` and `route()`, add TS constants to `RUST_STEAMBRIDGE_*` and `RUST_STEAMBRIDGE_CHANNELS` (`sidecarTransport.ts:1014-1031, 2499-2508`), zod tuples, `pnpm gen:ipc-contract`, and the shell's `run_op` handler (`steambridge_dispatch.rs:337`). Long-running ops (`_helper_ensure` up to 60 s Steam wait plus 20 s init, `_session_wait`) belong on the long/unbounded rustInvoke list as 95.2 did for install. Every op: `steambridge` Registrant, `SHUTTING_DOWN` once the token is cancelled, `<op>:panic` mapping (`ops.rs:85-100`).
- **Deadline:** `DeadlineKind::Bridge` today only sends the `engineDeadlineFired` frame to the sidecar (`deadline.rs:77-81, 195-206`). Replace it with a Rust-side variant that carries a boxed effect (host trait object) the session supplies, running the TS `onBridgeLaunchDeadline` effects in order: stop the monitor, `kill_bridge_bottle_wine_server` (15 s cap), stop the helper, clear the launch record, drop the engine selection, send `done`, show the "Game didn't start" dialog with `{title, seconds: 180}`. Then delete: TS `armBridgeDeadline`/`cancelBridgeDeadline`/`bridgeDeadlines`, `engine/bridgeDeadline.ts`, the sidecar `handlers.ts` frame handler, and the channels `RUST_ENGINE_DEADLINE_ARM/CANCEL`, `BRIDGE_DEADLINE_CHANNEL`. Keep cancel semantics: reasons `first-match`, `launcher-exited`, `launch-error`, `superseded`, `monitor-unavailable` [VERIFIED: `deadline.rs:46-79`]; `stand_down_without_monitor` when no monitor starts (59-REVIEW CR-01).
- **Monitor:** write `session/monitor.rs` new (poll `ps` through `process_listing`, match by install path and bottle forms using `derive_game_process_prefixes`). Its states and signals are in the TS header: `starting`/`running` phase, no deadline on first match (LD-4), `launcherExited()` bounds the no-match case, `onStopped` fires once on every terminal path but supersede/cancel, `serverWatch` ends a headless session after `SERVER_GONE_CONFIRM_TICKS` ticks, window raise on first match through the existing Rust raiser. The 1,693-line `bottleProcessMonitor.test.ts` is the case list. [VERIFIED: `bottleProcessMonitor.ts:1-60`]
- **Registry:** Rust session registry per appId answers the route's live-monitor check, replacing `NoLiveBottleMonitors` (`steamlaunch_dispatch.rs:148, 286`) and the TS check in `runHandedRoute` (`bridgeLaunchRoute.ts:88-98`).
- **Owner state:** `markBridgeFailedThisSession` and `syncBridgeRunning` become in-process owner calls (`steamlib_bridge_failed`, `bridge_running_*`); their TS shims and channels retire when the last TS caller goes (rows `SESSION_SHIMS` 96).

## Golden/oracle strategy (question 5)

Apply record, port, delete per flow; recording happens in the sub-phase that ports the flow, before the TS is touched.

| Flow | Existing TS evidence (case list source) | Needs a new recorder? |
|---|---|---|
| Helper line parsing, `classifyInitFlatError` | `helperSpawn.test.ts` (419) | pure vectors, record from the real functions |
| Readiness state machine (Steam wait, 480 fallback, identity reuse, other-session) | `helperProcess.test.ts` (1,791), `helperIntegration/NetHarness.test.ts` | yes: scripted spawn plus scripted socket replies; a loopback TCP fake works in Rust |
| Protocol frames | `protocol.test.ts` (536) | pure vectors |
| Other-session verdict, kick | `otherSessionPlaying.test.ts` (535), `steamPlayingSessionHelper.test.ts`, `playHere.test.ts` | yes (scripted run) |
| Bottle lifecycle (provision, stop, end-session, discard, reap, settle) | `bridgeBottleLifecycle.test.ts` (1,935), reap, settle, `provisionBottle.test.ts` | extend `bottle_remove` pattern; new `bottle_lifecycle` family |
| Process monitor, serverWatch, deadline | `bottleProcessMonitor.test.ts` (1,693), serverWatch, `bridgeDeadline.test.ts`, `bridgeExitedBeforeStart.test.ts` | yes: scripted clock plus scripted `ps` listing (fake clock exists) |
| **Launch flow** (`launchBridgeGameBody` TCP arm, `fireBridgeWineLaunch`) | **none**: only `gameBridgeLaunchGate.settle.test.ts` and `bridgeUserGameEnv.test.ts` touch it | **yes, written from the code**: arms to enumerate from `gameBridgeLaunch.ts`: exe-not-resolved, bridge-not-installed, wantsDrm+withoutSteam fallback (97, stays TS), engine select failure, shim-not-built/error, CEG refusal, no-steam-api/withheld direct launch, helper not ready (Steam-state vs bridge cause, session mark), other-session-playing, cfg write error, success, withoutSteam direct launch; and in fire: deadline fired between steps, known-fix input, redist step, monitor first-match/self-exit, wrapper reject, launcher exit before match |

Manifest and floors: add each family to `gate_tags.rs` `FAMILIES` (13 now) and give each live-gate item a tag with a `TAG_FLOOR` (`launch-verified-relaunch`, `stop-mid-session`, `deadline-fired`, `helper-steam-wait`, `bottle-reuse`, `bottle-remove-sibling-untouched`) with the planted-failure guards (82 D-05). Deltas go in per-family `deltas.json`. Rust replay tests that spawn: `shutdown_session.rs` as its own test binary (the global shutdown token cannot be reset). Source-text port-complete gates: lists DELETED / FORBIDDEN move as in 95.3; crate rules add no `Command::spawn`, `libc::kill`, `PR_SET_PDEATHSIG` for the new modules.

## Native helper protocol (question 6)

Byte-exact contracts [VERIFIED: `bridge_helper.c:460-466, 3401-3426, 655-672`; `helperSpawn.ts:23-38`]:
- Log line format from `logts`: `[<%Y-%m-%dT%H:%M:%SZ>] %-6s <msg>\n` on **stderr**. LISTEN: `LISTEN 127.0.0.1:<port> appid=<appid> mode=<full|identity-only>`; the regexp the parent uses is `LISTEN 127\.0\.0\.1:(\d+) appid=(\d+)`. READY: `READY  init=<ok|failed|dylib-missing> appid=<appid>` with **two spaces** (the `%-6s` padding of the 5-char category); regexp `READY {2}init=(ok|failed|dylib-missing) appid=(\d+)`. INIT failure: `InitFlat failed r=<int> err=<text> appid=<id> (is Steam running + signed in?) -- ...`, parsed with `InitFlat failed r=-?\d+ err=(.*?) appid=(\d+) \(is Steam running`. `classifyInitFlatError`: text containing `Could not determine Steam client install directory` -> steam-not-running; `ConnectToGlobalUser failed` -> steam-not-signed-in; else not transient.
- Acceptance rules: a LISTEN/READY/INIT line counts only when its `appid` equals the spawn's expected id (`'480'` for the identity-only fallback, the real id otherwise; T-51-05, T-k6o-01), the port is an integer in 1024..65535, and only from this child's own stream. Lines are reassembled across chunks (carry the trailing partial; flush at stdio close, not exit; 53-18 WR-05, B-WR-1).
- Argv: full `--appid <id> --port 0`; identity-only `--appid 480 --port 0 --identity-only --report-appid <id>`; optional `--steam-api-dylib <path>` when pinned. Env: the real ambient environment plus `GAMELIB_BRIDGE_SECRET=<64 lowercase hex>` (env only, never argv, never logged). Working dir `<steamBridgeHelperStateDir>/<appId>` (`/identity` for the fallback), mode 0700, so two helpers never race on `steam_appid.txt`.
- Readiness constants: port wait 6 x 250 ms, probe timeout 250 ms, WHOAMI timeout 1,500 ms, READY wait 20,000 ms; Steam wait budget 60,000 ms with a 3,000 ms respawn interval (`DEFAULT_STEAM_WAIT_SCHEDULE`); frame cap 65,536 bytes; reply statuses `ready | not-inited | steam-client-updated | unreachable | fallback-identity | steam-not-running | steam-not-signed-in | other-session-playing`. CONTROL ordinal `0xffff`, slots health 0, whoami 1, hello 2 (secret arg), WHOAMI error reasons `0x02` accessor missing, `0x03` not signed in, `0x04` not logged on. [VERIFIED: `helperProcess.ts:88-153`, `protocol.ts:50-230`]
- **One helper per appId, no lock (D-51-01, D-51-03):** the registry is a map keyed by appId; `ensureHelperSpawned` returns the live entry whatever its `identityOnly` flag and two appIds get two entries and two state dirs [VERIFIED: `helperSpawn.ts:72-113`; `helperRegistry.ts:103-125`]. An entry whose InitFlat failed is stopped and respawned (InitFlat runs once per process). Rust: a `Mutex<HashMap<AppId, Entry>>` where the lock is held only for map operations, never across the readiness wait; add a two-concurrent-games replay case.
- **Log relay contract with the census (do not break):** each helper stdout line is logged INFO and each stderr line WARN as `bridge helper [<appId>]: <trimmed line>`, one log line per helper line. `meta/bridgeCensus.ts:857-858` attributes by `bridge helper \[(\d+)\]:\s?` and a header regex `^\(\d{1,2}:\d{2}:\d{2}\) \[`; the HELLO match is anchored `^\[[^\]]*\]\s+HELLO\s+shim attached appid=<id>`. The Rust log format `(HH:MM:SS) [LEVEL]: [Prefix]: ...` already satisfies the header regex [VERIFIED: `gamelib-log/src/format.rs:38,118-126`]. A relay that drops the prefix, merges lines or lowercases HELLO turns every title unverified. Make this a hygiene test.
- Other-session guard: the helper's `--steam-playing-session` subcommand, fail open (verdict `playing {otherAppId} | clear | unknown {reason}`), 10 s timeout, 2 s sign-in settle; `kickOtherSession` uses `--steam-kick-other-session` (8 s wait, 15 s timeout), only after the user presses "Play here". The guard runs before every real-AppID spawn (first, each Steam-wait respawn, the DRM launch). [VERIFIED: `otherSessionPlaying.ts:1-76, 177-200`; `helperProcess.ts:609-692`]

## Live gate (question 7)

`pnpm bridge-census` ran this session (read-only, three Rust CLIs, about 10 ms after build): **32 of 33 routed to the bridge; 2 of 33 verified running (HELLO + clean game log; 0 init-failed, 31 unverified); 1 of 33 play recorded in the allowlist**; verified rows are **Avernum 6 (206060, x86, allowlist yes)** and **The Planet Crafter (1284190, x64)**, exactly the two titles reinstalled in the 95.3 gate. Hell Clock (1782460) and Mining Mechs (1603180) read "unverified (no HELLO)". [VERIFIED: census output this session; logs read: `gamelib.log` plus six rotated copies.]

**Recommendation:** the census reads past logs, so "census-only" proves nothing about the port. Live-relaunch both verified titles (cheap, they are the only ones that currently meet the strict bar) at the end of 96.3, each judged by a **fresh** HELLO and game-log line newer than the launch (95.3 Pitfall 12), covering both evidence paths (Avernum 6: non-Unity D-53-15/D-53-13 arm; Planet Crafter: Unity `Player.log`). Add, in the same session: Stop mid-run, quit during a run (exit within the 5 s budget, no orphan helper or wineserver), a second game concurrently (D-51-03), and the 87 owed check 56b-1 (a built-in-engine bridge launch registers its selection, runs, Stop clears it; todo `2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md`). Treat "every title" as "every title the census reports verified at gate time" and negotiate that wording explicitly with the operator; the census, not the Phase 53 candidate list, defines the set (Hell Clock and Mining Mechs are optional stretch cases, they need a reinstall and routes of `unknown-version`). Follow the offline-UAT rule if a network-off step is added, plain-language checkpoints, and `pnpm build:sidecar` plus `pnpm build-steam-bridge` before the run.

## Todos to fold (question 8)

| Todo | Decision | Reason |
|---|---|---|
| `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md` | **Fold (disposition)** | The bridge launch is exactly what it describes. Resolve as "bridged games stop with GameLib by design" (or Game class if the operator chooses), update and close it in 96.3. |
| `2026-12-05-retire-the-launch-flight-begin-and-wait-rustinvoke-channels.md` | **Fold** | 96 edits the same channel lists and the count tests (`RUST_INVOKE_CHANNELS` 250 to 248). No TS caller since 90.2-25; independent of the port. One small plan in 96.3 (`launch_flight_end` stays, 97). |
| `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge.md` | Fold **only if** the operator retires bottled Steam (then `route.rs` is touched); otherwise leave | `route.rs` is not ported in 96. |
| `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped.md` | Leave (97) | DRM-adjacent; same `route.rs` row. Revisit with the bottled-Steam decision. |
| `2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md` | Leave (97) | Names `directLaunchBridge.ts` (97) and `direct.rs` `BridgeHandoff`. |
| `2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md` | Leave | DRM-mode wine session issue, `stageDrmBottle.ts` (97), `ready: blocked`. |
| `2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md` | **Fold the 56b-1 item into the live gate** | A built-in-engine bridge launch is in 96's path. |

## Common Pitfalls

### Pitfall 1: Recording after deleting
**What goes wrong:** the TS is removed before its golden exists, leaving the Rust unconstrained. **Avoid:** each sub-phase's recorder plan precedes the port plan; the delete plan is last (95.3 Pitfall 1). The launch flow has no existing tests, so its recorder is real work, not a formality.

### Pitfall 2: A blocking op
**What goes wrong:** a launch op that waits for the game holds a worker thread for hours and trips shutdown. **Avoid:** Pattern 3.

### Pitfall 3: Exit work outside the budget
**What goes wrong:** session teardown (`wineserver -k` with TS's 15 s cap) exceeds the 3.5 s drain; the exit logs `still running at exit deadline: steambridge-session`. **Avoid:** the quit drain uses a short cap (well under 3.5 s) and abandons cleanly; the 15 s cap stays only for the deadline path. [CITED: gamelib-conventions, Rust shutdown contract]

### Pitfall 4: Dropping the TS `isBridgeHosting` seam
**What goes wrong:** `quitHandler.ts:195` reads `requireBridgeHelpers(state).hasLive()` (`bootstrap.ts:1761`); deleting the registry silently makes "game running" prompts miss bridged games. **Avoid:** re-point to a Rust query in the plan that deletes `helperRegistry.ts`.

### Pitfall 5: The census log contract
See "Native helper protocol": relay lines per helper line with the exact prefix.

### Pitfall 6: Two truths during the transition
The TS maps `bridgeLaunchBottles`, `bridgeLaunchesInFlight`, `bottleSettles`, `helpers` and the Rust registry must not both answer. Move a map when its last TS reader moves; keep the single-flight (`gameBridgeLaunchGate.ts`, quick 261108-ca6) correct at each step.

### Pitfall 7: Tests that spawn
The helper tests that really spawn use `createFakeHomeProfile()` (convention); the Rust integration test that runs the real compiled helper is macOS-only and gated on the built binary. Wine and real Steam are never run from tests.

### Pitfall 8: `bridgeRuntime.ts` is not helper code
D-02 lists it with the helper, but it only builds the DRM entitlement signer and the DRM and overlay runner-clone flights (`bridgeRuntime.ts:1-39`); importers are `drm/drmLaunchSetup.ts`, `overlay/overlayLaunch.ts`, `services/types.ts` and `bootstrap.ts`. It belongs to 97. Leave it out of 96's deletion list and flag the CONTEXT inaccuracy.

### Pitfall 9: `playHere.ts` and `otherSessionPlaying.ts`
`otherSessionPlaying.ts` also serves the "Play here" dialog action (`playHere.ts`, registered at `steamFlowRegistration.ts:109`). Porting the guard without the kick leaves `otherSessionPlaying.ts` undeletable. Port both in 96; the registration becomes a thin shim (98 deletes the registration).

### Pitfall 10: Rust `route.rs` and the monitors
The Rust route reads `host.monitors.phase` from a stub that always answers none (`steamlaunch_dispatch.rs:148-150`). Once the Rust registry exists, the stub must be replaced in the same plan as the registry, or a second Play would double-launch.

### Pitfall 11: Windows and Linux CI
The bridge is macOS-only but `gamelib-steambridge` is in three-OS CI. New modules compile on all three (runtime platform gates like `bridge_platform()`, not `cfg` holes) and the tests that need macOS skip with a stated reason.

### Pitfall 12: Stale census evidence
A live-gate judgement must use a HELLO and game-log line newer than the launch under test (95.3 Pitfall 12).

## Code Examples

### Op registration (extend, do not reinvent)
```rust
// Source: src-tauri/crates/gamelib-steambridge/src/ops.rs:76-101 (read this session)
pub fn dispatch(op: &str, ctx: Option<&BridgeCtx>, args: &[Value]) -> Result<Value, String> {
    if !OPS.contains(&op) { return Err(format!("{op}:unknown-op")); }
    let Some(ctx) = ctx else { return Err(NOT_READY.to_string()); };
    if ctx.shutdown.token().is_cancelled() { return Err(SHUTTING_DOWN.to_string()); }
    let _registrant = ctx.shutdown.register("steambridge");
    std::panic::catch_unwind(AssertUnwindSafe(|| route(op, ctx, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}
```

### Helper spawn seam
```rust
// Source: src-tauri/crates/gamelib-proc/src/spawn.rs:89-113 (read this session)
pub fn spawn_helper_tokio(
    cmd: &mut tokio::process::Command, label: &'static str,
) -> std::io::Result<(tokio::process::Child, HelperGuard)>
// Own process group / kill-on-close Job, kill_on_drop, pid in the global ChildSet.
// Move the HelperGuard into the task that owns the child so the pid unregisters when the child is gone.
```

### Deadline arm and cancel (the Rust side to extend)
```rust
// Source: src-tauri/crates/gamelib-engine/src/launch/deadline.rs:103-146 (read this session)
pub fn arm_for(ctx: &EngineCtx, key: &str, kind: DeadlineKind, delay: Duration) -> Result<(), ArmError>
// one tokio task, `engine-deadline` Registrant, ends with the shutdown token, cancelled by `cancel()`.
// DeadlineKind::Bridge today only sends the engineDeadlineFired frame: replace with a Rust-owned effect.
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|---|---|---|---|
| TS helper registry, monitors and deadline callbacks in the sidecar | Rust session registry, tokio tasks, Registrants | this phase | one truth; quit drain; route sees live sessions |
| `engineDeadlineFired` frame runs a TS callback | Rust runs the fired-deadline effects | this phase (CONTEXT, 87-54 sanction ends) | no reverse channel |
| Bridged games die with the sidecar by accident (D-15 interim) | Stop-on-exit by design with a drain | this phase | todo closed with an explicit rule |
| Shared bridge bottle | per-game `GameLibSteamBridge-<appId>` only | 95.1/95 (G-95-3) | every op takes a per-game name |

**Deprecated/outdated:** the CONTEXT line count "about 7.5k" (see Sizing) and the `bottle.ts deletedBy: 96` annotation (no row exists).

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | 60-90 plans at 95's density; four sub-phases suffice | Sizing | Under-split: a sub-phase exceeds about 30 plans; re-measure at plan time |
| A2 | The "inputs from 97 as data" launch op seam is the right 96/97 cut | Architecture Pattern 4 | A different cut (Rust Play runs non-DRM launches itself) changes 96.2 and 97 scope |
| A3 | A wineserver surviving a SIGKILL is reclaimed by existing reap/settle on the next launch | Game lifetime | A lingering "playing" claim after Force Quit |
| A4 | `gamelib-steambridge` needs new direct `gamelib-proc`/`gamelib-engine` deps (Cargo.toml showed neither) | Standard Stack | Manifest plan is a no-op or hits a feature mismatch |
| A5 | OS logout waits about 5 s (carried from conventions, itself assumed there) | Pitfall 3 | Drain cap too long on a logout |
| A6 | Only the two census-verified titles define "every title previously verified" | Live gate | Operator expects the Phase 53 list; negotiate explicitly |

## Open Questions (decisions for the operator or planner)

1. **Bottled Steam: port or retire?** (one-way; evidence above). Decide before the first planner pass: it decides whether 96.4 exists, whether the monitor has one kind or two, and whether `route.rs` is touched.
2. **Approve the four-way split** (96 / 96.1 / 96.2 / 96.3) and the ROADMAP headings for the three inserted phases (D-01 requires operator approval before execution).
3. **Game lifetime:** accept stop-on-exit (recommended, no visible change) or choose Game class (visible change, needs re-adoption design).
4. **96/97 seam:** confirm the launch op takes 97 inputs as data and that `fireBridgeWineLaunch`/`launchBridgeGame` survive as 97-tagged residue.
5. **`bridgeRuntime.ts`:** remove from D-02's 96 list (it is 97 code).
6. **Live gate wording:** "every verified title" = the census's verified set at gate time (2 today).

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / Rust toolchain | crate work, goldens | yes | workspace builds (`Finished dev profile`) | none |
| node + pnpm, jest | recorders, source gates | yes | repo toolchain (census ran) | none |
| CrossOver + per-game bottles | live gate | yes | about 40 `GameLibSteamBridge-*` bottles, plus `GameLibSteam` | none (live gate is macOS only) |
| Mac Steam signed in | helper readiness, live gate | operator-provided | not probed | live gate blocked without it |
| Built bridge helper/shims (`pnpm build-steam-bridge`) | live gate, macOS helper integration test | not probed | rebuild before the gate | skip the real-helper test with a stated reason |

**Missing with no fallback:** none for desk work. The live gate needs the operator at this Mac.

## Validation Architecture

(`workflow.nyquist_validation` is `true` in `.planning/config.json`.)

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust: `cargo test` (libtest, per-crate integration tests); TS: jest (`pnpm test`, jest.config.js) |
| Config file | `src-tauri/Cargo.toml` workspace; `jest.config.js` |
| Quick run command | `cd src-tauri && cargo test -p gamelib-steambridge --test <name> 2>&1 \| tail -40` or `pnpm exec jest --runTestsByPath <paths> 2>&1 \| tail -25` |
| Full suite command | `cd src-tauri && cargo test -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch -p gamelib-engine -p gamelib-wine -p gamelib-proc 2>&1 \| tail -40`, then `pnpm check:ipc-contract && pnpm codecheck && pnpm lint && pnpm planning-gates && pnpm find-deadcode`, plus `cd src-tauri && cargo test --bin gamelib-shell steambridge` |
| Estimated runtime | about 300 s full, about 30 s quick (95.2/95.3 measurement) |

Known pre-existing noise: `cargo test --bin gamelib-shell` has one host-dependent failure (`steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`) [CITED: 95.3-RESEARCH].

### Phase Requirements to Test Map
| Req / SC | Behavior | Test Type | Automated Command | File Exists? |
|---|---|---|---|---|
| STM-04 / SC1 | helper line parsing, readiness machine, 480 fallback, other-session, one-per-appId, two concurrent | golden replay + loopback TCP fake | `cargo test -p gamelib-steambridge --test golden_helper_ready` | Wave 0 (new, 96) |
| STM-04 / SC1 | launch flow arms, cfg write, deadline, monitor, Stop | golden replay recorded from TS | `cargo test -p gamelib-steambridge --test golden_launch_flow` and `golden_session` | Wave 0 (new, 96.2) |
| STM-04 / SC1 | bottle created, reused, removed; sibling untouched | golden replay + `sharedBridgeBottleRetired.test.ts` | `cargo test -p gamelib-steambridge --test golden_bottle_lifecycle`; `pnpm exec jest --runTestsByPath src/backend/__tests__/sharedBridgeBottleRetired.test.ts` | extend existing `bottle_remove` |
| STM-04 | quit during a session: nothing held, helper and wineserver gone inside the budget, no child | own-binary harness | `cargo test -p gamelib-steambridge --test shutdown_session` | Wave 0 (new, 96.2) |
| STM-04 | helper relay keeps `bridge helper [<id>]:` prefix and per-line shape the census reads | hygiene test + TS census classifier | `cargo test -p gamelib-steambridge --test helper_log_contract`; `pnpm exec jest --runTestsByPath meta/__tests__/bridgeCensus.test.ts` (path to confirm) | Wave 0 (new) |
| STM-04 | every golden carries a known tag; per-tag floor incl. new live-gate tags | gate | `cargo test -p gamelib-steambridge --test gate_tags` | exists, extend |
| STM-04 / SC3 | deleted files stay deleted; forbidden symbols absent; crate rules | source-text gate | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamBridgeInstallPortComplete.test.ts src/backend/__tests__/steamLaunchPortComplete.test.ts src/backend/__tests__/engineWinePortComplete.test.ts src/backend/__tests__/launchPortComplete.test.ts` | exist, lists move |
| STM-04 / SC3 | schedule rows retired or re-dated; channels retired | schedules | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts` | exist, edit |
| STM-04 | channels and contract in lockstep | contract | `pnpm check:ipc-contract`; `pnpm exec jest --runTestsByPath src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts src/backend/__tests__/dialogOptionForwarding.test.ts src/backend/__tests__/tauriShellSource.test.ts` | exist, counts move |
| STM-04 / SC2 | verified titles still verified | live, human | live-gate UAT file (`96.3-UAT.md`) after `pnpm bridge-census` | manual only (real Steam, CrossOver) |

### Sampling Rate
- **Per task commit:** the one targeted `cargo test -p gamelib-steambridge --test <name>` or `pnpm exec jest --runTestsByPath <paths>` for the files written, output filtered (`2>&1 | tail -40`).
- **Per wave merge:** the full Rust crate list plus the schedule and port-complete jest suites.
- **Phase gate (each sub-phase):** full suite green plus `pnpm find-deadcode`, `cargo test --bin gamelib-shell steambridge`, `pnpm planning-gates`, before `/gsd-verify-work`.
- Max feedback latency 300 s.

### Wave 0 Gaps
- [ ] New rigs under `src/backend/testUtils/steamBridgeOracle/` (helper, launch, bottle lifecycle, session) and their `*.oracle.test.ts`; write under `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`, then compare.
- [ ] New golden families with `MANIFEST.json`, named in `gate_tags.rs` `FAMILIES`, per-tag floors and planted-failure guards.
- [ ] `tests/golden_*.rs`, `shutdown_session.rs`, a helper log-contract test.
- [ ] Shell `steambridge_dispatch` cases (op list equals generated and TS channels; boot installs the context over a path that does not exist).
- [ ] No new framework to install.

### Live gate (D-04 shape), UAT items for `96.3-UAT.md` (shape per the `*-UAT.md` convention; plain-language explanation first)
1. `pnpm bridge-census` baseline: record the verified set (2 today). 2. Launch each verified title; fresh HELLO + clean game log newer than the launch. 3. Stop mid-run: tile settles once, helper and bottle processes gone, sibling bottles untouched. 4. Quit during a run: dialog, exit within the budget, no orphan helper or wineserver. 5. Two bridged games at once. 6. A launch deadline case only if cheaply forceable (otherwise covered by goldens). 7. 87 check 56b-1. Prereqs: `pnpm build:sidecar`, `pnpm build-steam-bridge`, `pnpm tauri:dev` (never `tauri:dev:run`).

## Security Domain

`security_enforcement` is not set to false in `.planning/config.json` (absent, so enabled).

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes (helper loopback auth) | per-spawn 256-bit secret, constant-time match in the C helper; HELLO carries it; Rust generates it from the OS RNG |
| V3 Session Management | no | none |
| V4 Access Control | yes (bottle stop/remove, one helper per app) | bottle name derived from the numeric appId, never an argument; engine guard refuses before any spawn; `sharedBridgeBottleRetired` |
| V5 Input Validation | yes | strict serde (`deny_unknown_fields`), UTF-16 length bounds, numeric appId (`/^\d+$/`), absolute paths, port range 1024..65535, LISTEN/READY appid match |
| V6 Cryptography | yes (secret generation only) | OS RNG; never hand-roll |
| V7 Logging | yes | T-28-04: no argument, path, secret or record in a log line; the helper relay logs helper lines as TS did and must never include the secret |
| V12 Files | yes | atomic same-directory cfg writes inside a resolved real parent; helper state dir 0700 |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Another local process impersonates the helper or reads the port | Spoofing / Info disclosure | loopback only, secret in env and cfg only, appid-matched announcement lines |
| Path escape through exe path or install root when writing `gamelib_bridge.cfg` | Tampering | resolve-and-relative containment, `parent_is_within_bottle` |
| Stop or removal touching a sibling bottle | Tampering | per-game name, guard re-check, golden with a sibling present |
| Orphan helper or wineserver holding an authenticated "playing" claim | Denial of service | Registrant drain, `terminate_group`, reaper; `shutdown_session` harness |
| Secret in logs or crash reports | Info disclosure | hygiene test (the install hygiene tests are the pattern) |
| Unbounded wait at boot or exit | Denial of service | every wait bounded; budgets above |

Register new threats as T-96-NN (T-96.1-NN etc.) starting from 95.2-SECURITY.md and 95.3-SECURITY.md.

## Sources

### Primary (read this session)
- `.planning/phases/96-.../96-CONTEXT.md`, `.planning/ROADMAP.md` (Phases 95-97), `.planning/phases/95.3-.../95.3-RESEARCH.md`, todos named above, `CLAUDE.md`, `Skill(gamelib-conventions)`, `Skill(spike-findings-gamelib)`
- TS: `steam/{gameBridgeLaunch,gameBridgeWineLaunch,bridgeBottleLifecycle,bottleProcessMonitor}.ts`, `bridge/{helperProcess,helperSpawn,helperRegistry,protocol,otherSessionPlaying,bridgeLaunchRoute,bridgeLaunchNotices,steamApiPin,bridgeRuntime}.ts`, `playHere.ts`, `engine/bridgeDeadline.ts`, `quitHandler.ts`, `runnerAdapter.ts`, `sidecar/bootstrap.ts`, `meta/bridgeCensus.ts`, `common/types/sidecarTransport.ts`, `SteamBridgeSetup.tsx`
- Rust: `gamelib-steambridge/{lib,ops,Cargo.toml}`, `gamelib-steamlaunch/src/{play,route,stop}.rs`, `gamelib-engine/src/launch/{deadline,watch}.rs`, `gamelib-proc/src/spawn.rs`, `gamelib-launch/src/runner/wine_command.rs`, `gamelib-log/src/format.rs`, `src/steambridge_dispatch.rs`, `src/steamlaunch_dispatch.rs`, `tests/gate_tags.rs`
- C: `native/steam-bridge/helper/bridge_helper.c` (logts, LISTEN, READY, INIT)
- Schedules and gates: the nine tests in CONTEXT canonical_refs (AST census; scripts in the session scratchpad)
- Commands run: `pnpm bridge-census`; `ls` of `~/Library/Application Support/CrossOver/Bottles` (read-only)

### Secondary / Tertiary
- None. No web source used; no external library is involved.

## Metadata

**Confidence breakdown:**
- Standard stack and crate shape: HIGH (existing crates, read)
- Sizing: MEDIUM (line counts verified; plan count scaled from 95)
- Architecture seam (97 inputs as data): MEDIUM (a judgement the operator should confirm)
- Pitfalls: HIGH for 2, 4, 5, 8, 9, 10 (each traced to a read line); MEDIUM for 3, 11
- Live gate: MEDIUM (census run; the relaunch needs the operator)

**Research date:** 2026-12-10
**Valid until:** 2026-12-24, sooner if main lands changes to `steambridge_dispatch.rs`, the schedule tests, `route.rs` or the oracle harness.
