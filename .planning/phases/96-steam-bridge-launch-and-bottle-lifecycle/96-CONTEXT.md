# Phase 96: Steam bridge launch and bottle lifecycle - Context

**Gathered:** 2026-12-10
**Status:** Ready for planning

<domain>
## Phase Boundary

Launching a bridged Steam game, and managing its per-game bottle, run in Rust (STM-04). Concretely:

- **The launch:** the per-appId native bridge helper spawn and its LISTEN/READY readiness, the
  other-session-playing guard, the wine launch of the game inside its `GameLibSteamBridge-<appid>`
  bottle, the 180 s launch deadline, the session monitor, Stop, and the end-of-session kill.
- **The bottle lifecycle:** create and reuse (provisioning, relocated unchanged in 95.2 and marked
  `deletedBy: 96`), stop, and removal. Removal is already Rust (95.1, D-02) and is reused here.
- **The deletion:** every TS file and row scheduled `deletedBy: 96`, and its sidecar registration.
  This includes the `src/backend/enginewine/` bottle, decision, deadline and fallback shims that
  exist only for the bridge.

Success criteria (ROADMAP):
1. A bridged game launches, runs and stops cleanly, and its bottle is created, reused and removed
   without touching a sibling.
2. Every title previously bridge-verified (HELLO plus a clean game Steam-init log) is still
   verified after the port.
3. The bridge launch and bottle TypeScript and their sidecar registrations are deleted.

Out of scope:
- Phase 97: DRM mode, the overlay, known fixes, and the bridge arm of the verdict.
- Phase 98: shell cutover.
- Phase 101: the running poll.

</domain>

<decisions>
## Implementation Decisions

### Scope and split
- **D-01 (split):** The planner measures first, then splits. The first planner pass sizes the
  phase. If it comes to more than about 15 plans, the planner proposes a 96 family (96, 96.1, ...)
  that runs in strict sequence and shares this CONTEXT.md, and the operator approves the split
  before execution. This is the Phase 95 D-05 precedent. That phase was 8,178 TS lines, measured
  about 39 plans, and was split four ways. Phase 96 is about 7.5k TS lines scheduled
  `deletedBy: 96`, plus about 1.8k for the helper under D-02. Retired rows carry the sub-phase that
  deletes them as their `deletedBy` value, which is legal once the ROADMAP heading exists (91.1
  precedent).
- **D-02 (native helper in scope):** The native-helper TypeScript ports to Rust in 96, although it
  has no `deletedBy` row today. The files are:
  - `src/backend/storeManagers/steam/bridge/helperProcess.ts`
  - `helperSpawn.ts`
  - `helperRegistry.ts`
  - `protocol.ts`
  - `otherSessionPlaying.ts`
  - `bridgeRuntime.ts`

  Every bridge launch goes through them. The planner adds their schedule rows, and deletes them in
  96 unless a 97 caller still needs a shim (D-03). In Rust the helper is a `gamelib-proc` spawn that
  holds a `shutdown::global()` Registrant (the Rust shutdown convention). Keep D-51-01 and D-51-03
  semantics: one helper per appId, and two bridge games may run at once with no lock. The
  LISTEN/READY line formats are byte-exact with `bridge_helper.c`.
- **D-03 (shared files):** Code that a later phase still calls becomes thin `rustInvoke` shims
  tagged with that later phase's `deletedBy` (the 90.1, 90.2 and 95 pattern). Phase 96 never pulls
  in 97 or 98 caller code (95 D-06). The files with mixed 96/97/98 rows include:
  - `gameBridgeLaunch.ts`
  - `gameBridgeWineLaunch.ts`
  - `directLaunchBridge.ts`
  - `bridgeLaunchNotices.ts`
  - `bridgeInstallDriver.ts`
  - `enginewine/bottles.ts`, `decision.ts`, `state.ts` and `twin.ts`

  Run the raw importer pass and the row census before each deletion plan.

### Carried forward (locked in earlier phases; not re-asked)
- Bottle removal is the Rust shared removal core in `gamelib-engine` (95 D-02, 95.1 OD-1): a guard
  check, the wineserver stop, a capped `cxbottle --delete --force`, a guard re-check, then a guarded
  `remove_tree`. Phase 96 reuses it for stop and the sweep (`removeAllSteamInstallCopies`).
- Only per-game `GameLibSteamBridge-<appid>` bottles exist. The shared bridge bottle is retired, and
  `sharedBridgeBottleRetired.test.ts` (rules R1–R3) gates TS and Rust. Every new op takes a per-game
  bottle name only.
- Rust never calls TS (95 D-03). The bridge deadline's callback map (`bridgeDeadlines`, TS module
  state sanctioned until 96 by 87-54) goes away. The fired deadline's effects (stop the bottle, the
  helper and the monitor, then the dialog) become Rust's.
- Writes into a bottle use a same-directory temp file and a rename, inside a resolved real parent
  (`originals.rs` `write_file_atomically`, `parent_is_within_bottle`).
- Ops follow the `src-tauri/src/steambridge_dispatch.rs` pattern: each op holds a Registrant and
  refuses new work once shutdown starts.
- Standing rules:
  - Fix quirks during the port; do not copy them and file a todo.
  - No back-compat or migration code (there are no users yet).
  - Bottled Steam is a narrow fallback. Do not reroute known-bad titles to it.
  - The bridge-verified criterion is strict: HELLO plus a clean game Steam-init log, and In-Game
    never counts.

### Claude's Discretion
The operator did not discuss these. The researcher and planner decide them, starting from the
defaults below, and flag any default that research contradicts.

- **Bottled Steam (`steam/bottle.ts`, the Phase 17 `GameLibSteam` bottle, `deletedBy: 96`; also
  `uninstallBottle.ts` and `bottleInstallRoute.ts`):**
  - The default is to port what is scheduled, with no widening of the path.
  - If research finds the bottled-Steam path has no live caller, or that it could be retired
    instead of ported, put that to the operator as a decision. Do not assume it either way. It is
    one-way: a retired path cannot be restored without re-porting it. Standing rule: the goal is to
    eliminate the bottled-Steam path.
- **Live gate (success criterion 2):** The default follows 95 D-04:
  - one operator live gate at the end of the phase, or of the last sub-phase, on this Mac;
  - `pnpm bridge-census` first;
  - then a live launch, run and stop of the titles the census reports as verified, each
    re-verified under the strict criterion;
  - Phase 53 candidates: Avernum 6 (206060), The Planet Crafter (1284190), Hell Clock (1782460),
    Mining Mechs (1603180).

  The planner states how many of the verified titles get a live relaunch versus census-only proof,
  and why. The roadmap's "every title" wording is the bar to meet or to explicitly negotiate.
- **Game lifetime when GameLib exits:** whether a running bridged game is `SpawnClass::Game`
  (survives GameLib) or is stopped with its helper and wineserver inside the 5 s `ExitBudget`. The
  default is to research the current TS behaviour and the todo
  `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`, then propose. The helper is
  `SpawnClass::Helper` either way. Treat the choice as a checkpoint decision if it changes what the
  player sees.
- **Crate shape:** extend `gamelib-steambridge` (it already has `flight.rs`, `ops.rs` and
  `maintenance/`) and `gamelib-engine` (`bottles/`, `launch/deadline.rs`, `launch/watch.rs`), or add
  a launch module. The research default is the starting point.
- **Todos:** fold in the open todos that land on ported code (standing rule). The candidates are in
  `<deferred>` below.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Phase scope and prior decisions
- `.planning/ROADMAP.md` § "Phase 96: Steam bridge launch and bottle lifecycle": goal, STM-04, and
  the success criteria.
- `.planning/phases/95-steam-bridge-install/95-CONTEXT.md`: D-02 (bottle removal), D-03 (Rust never
  calls TS), D-04 (live gate shape), D-05 (split precedent), D-06 (rows follow their last caller).
- `.planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-CONTEXT.md`:
  OD-1 (shared removal core), OD-2 (`WineHost` bound), and the retirement of the shared bridge
  bottle.
- `.planning/research/STEAM-STACK.md`: Steam stack decision record (read when touching launch
  plumbing).

### Schedules and gates (the deletion contract)
- `src/backend/__tests__/steamLaunchShimSchedule.test.ts`
- `src/backend/__tests__/steamLaunchPortComplete.test.ts`
- `src/backend/__tests__/steamServicesShimSchedule.test.ts`
- `src/backend/__tests__/engineWineShimSchedule.test.ts`
- `src/backend/__tests__/engineWinePortComplete.test.ts`
- `src/backend/__tests__/steamLibShimSchedule.test.ts`
- `src/backend/__tests__/steamLibPortComplete.test.ts`
- `src/backend/__tests__/launchPortComplete.test.ts`
- `src/backend/__tests__/sharedBridgeBottleRetired.test.ts`

These are the rows scheduled `deletedBy: 96` and the gates that must be final.

### Project skills
- `Skill("gamelib-conventions")`: the Rust shutdown contract (gamelib-proc, Registrant,
  `ExitBudget::DEFAULT`), fake-HOME isolation, and the `<verify>` prettier rule.
- `Skill("spike-findings-gamelib")`: macOS native Steam bridge, bridge engines, the overlay (97
  boundary), and runtime signals.

</canonical_refs>

<code_context>
## Existing Code Insights

### TS to port (largest first; see the schedule tests for the full row list)
- `src/backend/storeManagers/steam/gameBridgeWineLaunch.ts` (866), `gameBridgeLaunch.ts` (687):
  the launch cluster.
- `src/backend/storeManagers/steam/bridgeBottleLifecycle.ts` (812): provision, stop, end-of-session
  kill, remove, discard.
- `src/backend/storeManagers/steam/bridge/helperProcess.ts` (822), `helperSpawn.ts` (343),
  `helperRegistry.ts` (186), `protocol.ts` (439), `otherSessionPlaying.ts` (360) and
  `bridgeRuntime.ts`: the native helper (D-02).
- `src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts` (573),
  `directLaunchBridge.ts` (270), `bridgeLaunchRoute.ts`, `bridgeLaunchUpdateGate.ts`,
  `bridgeStopProbe.ts`, `launchTarget.ts`, `bottleGameSettings.ts` and `bridgeInstallForm.ts`.
- `src/backend/storeManagers/steam/bottle.ts` (476), `uninstallBottle.ts` (536) and
  `bottleInstallRoute.ts` (300): the bottled-Steam half (see Claude's Discretion).
- `src/backend/enginewine/deadline.ts`, `fallback.ts`, `bottles.ts`, `decision.ts`, `state.ts` and
  `twin.ts`: shims over the Rust engine, kept for the bridge until 96.

### Reusable Rust
- `gamelib-engine/src/bottles/`: `remove_core.rs`, `remove_bridge.rs`, `per_game.rs`,
  `lifecycle.rs`, `ledger.rs`, `reap.rs`, `registry.rs`.
- `gamelib-engine/src/launch/`: `deadline.rs`, `watch.rs`, `step.rs`, `dialogs.rs`.
- `gamelib-steambridge`: `flight.rs`, `ops.rs`, `launch_exe.rs`, `verdict.rs`, `place.rs`,
  `maintenance/`, `redist/`; the CLI is `gamelib-steambridge-cli`.
- `gamelib-proc`: `SpawnClass::Helper` and `SpawnClass::Game`. `gamelib-wine`: the `WineHost`
  bound (95.1 OD-2).
- The TS recorder harness in `src/backend/testUtils/steamBridgeOracle/` (including
  `maintenanceRig.ts`) and the golden families with MANIFEST floors: the record, port, delete
  pattern of 95 to 95.3.

### Integration points
- `src-tauri/src/steambridge_dispatch.rs`: op dispatch with a Registrant per op.
- The `engineDeadlineFired {key, reason}` frame and the `RUST_ENGINE_DEADLINE_*`,
  `RUST_ENGINE_BOTTLE_*` and `RUST_ENGINE_LEDGER_MARK_*` channels: retired as their last TS caller
  goes.
- `meta/bridgeCensus.ts` (`pnpm bridge-census`), already re-pointed at the Rust CLI in 95.

</code_context>

<specifics>
## Specific Ideas

No specific requirements beyond the decisions above. Follow the 95 family's record, port, delete
rhythm, with goldens recorded from the real TS before each port.

</specifics>

<deferred>
## Deferred Ideas

None came up in discussion.

### Reviewed Todos (not folded; the researcher decides under the fold-in standing rule)
- `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`: bears on the game-lifetime
  discretion item. Fold it in if the bridge launch is what it describes.
- `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge.md`: in
  `route.rs`. Fold it in if 96 touches the route answer.
- `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped.md`: DRM-adjacent, likely
  97.
- `2026-12-05-steam-bridge-verdict-install-path-is-the-bottle-common-folder.md`: the todo itself
  names 97.
- `2026-12-05-retire-the-launch-flight-begin-and-wait-rustinvoke-channels.md`: launch IPC cleanup.
  Fold it in if 96 touches those channel lists.
- `2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md`: a DRM-mode wine session issue, not
  the port.

</deferred>

---

*Phase: 96-steam-bridge-launch-and-bottle-lifecycle*
