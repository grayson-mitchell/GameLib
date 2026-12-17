---
phase: quick-261217-uns
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs
  - src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs
  - src-tauri/crates/gamelib-engine/src/bottles/remove_per_game.rs
  - src-tauri/crates/gamelib-engine/src/bottles/paths.rs
  - src-tauri/crates/gamelib-engine/tests/bridge_bottle_removal.rs
  - src-tauri/crates/gamelib-engine/tests/bottle_removal.rs
  - src-tauri/crates/gamelib-engine/tests/golden_bridge_bottle_remove.rs
  - src-tauri/crates/gamelib-steambridge/src/redist/run.rs
  - src-tauri/crates/gamelib-steambridge/src/redist/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs
  - src-tauri/crates/gamelib-steambridge/tests/redist_ledger.rs
  - src-tauri/crates/gamelib-steambridge/tests/redist_rig/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/redist_user_cancel.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown.rs
  - .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md
autonomous: true
requirements:
  - "95.1-REVIEW WR-02"
  - "95.1-REVIEW WR-03"
  - "95.1-REVIEW WR-04"
  - "95.1-REVIEW IN-01"
  - "95.1-REVIEW IN-02"
  - "95.1-REVIEW IN-03"
  - "95.1-REVIEW IN-04"
  - "95.1-REVIEW IN-05"
  - "95.1-REVIEW IN-06"
  - "95.1-REVIEW IN-07"

estimate:
  tokens: 95000
  raw_tokens: 95000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "WR-02: a bottle removal holds the `engine-bottle-remove` shutdown registrant from the guard's first allow through the guarded delete and the final existence check, and the delete runs on tokio's blocking pool, not on the thread polling the removal"
    - "WR-04: the per-game bridge removal no longer compares its built name against the shared Steam bottle's default name; `GameLibSteam` (padded or not) still names no bridge bottle (`bad-app-id`, nothing touched) and a name in the caller's `protectedNames` is still refused (`protected-name`)"
    - "WR-03: an installscript entry whose HasRunKey is the empty string runs no `reg query` or `reg add` against an empty key, owes no mark, and lets the pass settle; an owed mark already recorded for such an entry is dropped, so that ledger settles too. The ledger key keeps the raw value (`|<name>`)"
    - "IN-04: on a non-CrossOver wine, `steambridge_redist_install` refuses (`bad-args`, nothing spawned, nothing written) bottle settings whose non-empty `winePrefix` is not the game's own bottle folder; CrossOver settings with any prefix, a wine engine whose prefix is the bottle folder, and a payload with no prefix still run"
    - "IN-05: a ledger write never creates a bottle folder. Once the bottle is gone the write is refused (`bottle_gone`), the pass stops, makes no further wine step (no second installer, no display restore), and the folder stays gone"
    - "IN-02 and IN-07: `PassOutcome.failed` is documented as ledger keys; the two real-child cancel tests use a per-process marker and an end-anchored pattern, so they find only their own installer"
    - "IN-01 and IN-03 need no code change: the stale constant doc was retired in 96.4-06 (52d8c559f6), and the unvalidated log token was fixed in 96.1 (4d6e92b454) before the adapter was deleted in 96.2-17 (0b25f0911c)"
    - "95.1-REVIEW-DISPOSITION.md records ten rows as fixed with their commits and IN-06 as skipped with the user's reason, `open: 0`, titles byte-identical. It is left uncommitted for the orchestrator"
  artifacts:
    - path: src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs
      provides: "remove_bottle_dir with the registrant across the delete and the delete on the blocking pool"
      contains: "spawn_blocking"
    - path: src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs
      provides: "LedgerWriteError::BottleGone; write_ledger refuses a missing bottle"
      contains: "BottleGone"
    - path: src-tauri/crates/gamelib-steambridge/src/redist/mod.rs
      provides: "RedistInstallArgs::prefix_is_own_bottle, checked in install_op_with_runner"
      contains: "prefix_is_own_bottle"
    - path: src-tauri/crates/gamelib-steambridge/tests/redist_rig/mod.rs
      provides: "per-process sleep marker and an end-anchored find_child pattern"
      contains: "process::id()"
  key_links:
    - from: src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs
      to: src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs
      via: "remove_bridge_bottle_with hands an Arc<dyn RemovalGuard> to remove_bottle_dir"
    - from: src-tauri/crates/gamelib-engine/src/bottles/remove_per_game.rs
      to: src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs
      via: "remove_per_game_bottle_with hands an Arc<dyn RemovalGuard> to remove_bottle_dir"
    - from: src-tauri/crates/gamelib-steambridge/src/redist/run.rs
      to: src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs
      via: "Pass::write, restore_display and the stale-settled clear all go through write_ledger, which refuses a missing bottle"
---

<objective>
Fix the open 95.1 code-review findings WR-02, WR-03, WR-04, IN-02, IN-04, IN-05 and IN-07. Record IN-01 and IN-03, which are already gone from the code, and record IN-06 as skipped by user decision (2026-12-17: not worth a standalone refactor). IN-06 gets no code change. Then update the disposition ledger.

Purpose: `95.1-REVIEW.md` says `status: issues_found` because ten findings are still `open` in the ledger. After this plan every row has a recorded disposition.

Output: seven atomic `fix`/`refactor`/`test` commits (one per code finding), a SUMMARY, and an uncommitted ledger edit for the orchestrator.

Verified against HEAD `81a5fb3380` (95.2, 95.3, 96.x and 97.x landed after the review):
- WR-02: still present. The registrant is inside the not-a-link block (`remove_core.rs:228-230`) and the delete is inline at `:303`.
- WR-03: still present (`run.rs:884-905`, `:928`, `:1028`).
- WR-04: still present (`remove_bridge.rs:150`). The constant now comes from `paths.rs` (96.3-06) and is no longer a local.
- IN-02: only the Rust doc at `run.rs:111` remains. The TS `bridgeReplies.ts` doc went with the retired channel.
- IN-04: still present (`mod.rs:141-149`, `install_op_with_runner` at `:290-325`).
- IN-05: still present (`ledger.rs:484-488`).
- IN-07: still present (`redist_user_cancel.rs:33`, `shutdown.rs:34`, `redist_rig/mod.rs:94-109`).
- IN-01: obsolete. `RUST_STEAMBRIDGE_REDIST_INSTALL` and its doc were removed in 96.4-06 (52d8c559f6).
- IN-03: obsolete. 96.1 IN-03 (4d6e92b454) filtered the token, and 96.2-17 (0b25f0911c) deleted `installBridgeSharedRedists`.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW.md
@.planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md

Project rules that bind this plan (read `Skill("gamelib-conventions")`, section "The Rust shutdown contract"):
- Rule 2: in-flight work holds a `Shutdown` registrant for exactly as long as it is in flight. WR-02 implements this.
- T-28-04: no log line or refusal carries a path. Every new message is an app id, a bottle name or a fixed reason word.
- Token economy: filter every cargo/jest run to failures plus the summary line, as the verify commands below do.
- Formatter check: `npx prettier --file-info` on a `.rs` path reports `{ "ignored": false, "inferredParser": null }` (measured on this tree). prettier has no Rust parser, so `--check` cannot check those files, and the formatter gate for them is `cargo fmt --check`, scoped to the touched crate. The ledger `.md` reports `{ "ignored": true, ... }`, so it gets no prettier check.
- Memory "Disposition gate drops `accepted` rows": use only `open`, `fixed`, `skipped`, `deferred`. Memory "Fixer re-titles break the ledger": never change a finding title.
- Memory "Parity-quirk todo rule regretted": fixing a TS-parity quirk in the port is wanted. IN-05 drops the TS `mkdir` parity deliberately.
- Cargo: run with `CARGO_TARGET_DIR=../GameLib-gate-target` (the default target is bloated and slow). Every command below assumes the checkout root as cwd.

Interfaces the executor needs (current signatures):
- `remove_core::remove_bottle_dir(ctx: &EngineCtx, plan: &RemovalPlan, guard: <borrowed trait object>) -> CoreOutcome` (async). `RemovalGuard: Send + Sync` has `check`, `remove`, and `terminator() -> Arc<dyn Terminator>`. `RemovalPlan` derives `Clone`, so `plan.request: gamelib_safety::wire::Request` is cloneable.
- Precedent for the WR-02 shape: `reap::reap_bottle_survivors` (`reap.rs:478-486`), in the same removal path, already runs its blocking terminator through `tokio::task::spawn_blocking` over an owned `Arc<dyn Terminator>` and `.await`s it.
- `gamelib_core::shutdown::Shutdown` is `Clone`. `register(&'static str) -> Registrant`. `drain(budget) -> Vec<&'static str>` cancels the token and returns the names still held. Each engine test ctx (`tests/common/mod.rs:219` `ctx_with`) builds its own `Shutdown::new()`.
- `redist::run::Pass::write(&self) -> bool` (`run.rs:656`). `restore_window(&mut self)` (`:709`). `settle(mut self, ..)`. The write sites outside `Pass` are `restore_display` (`:391`) and the stale-settled clear (`:466`).
- `redist::ledger::LedgerWriteError { Newer, OutsideBottle, Io(io::ErrorKind) }` with `reason() -> &'static str`. `write_ledger(bottle_dir, ledger)` (`:485`). `write_ledger_at(bottle_dir, path, ledger)` (`:468`).
- `redist::RedistInstallArgs { app_id, bottle_settings: Value, allow_logon, runner_bin_dir, .. }`, `per_game_bottle() -> Option<String>`. `install_op_with_runner(ctx: &RedistCtx, args, runner)` swaps in a registered runner's settings and then checks `per_game_bottle()`. `RedistCtx.user_home: PathBuf`. `bottle_dir(home, name)` is already imported in `redist/mod.rs`.
- `gamelib-steambridge/src/session/launch.rs:319` `prefix_confined`: the launch's own prefix rule. On a `crossover` wine the prefix is inert. On any other wine, the prefix must be `bottle_dir(home, <per-game name>)`, compared lexically.
- `pure::shared_redist_ledger_key(Option<&str>, name, depot_id)`. `Some("")` gives `|<name>`, and the golden `redist_pure/pure--ledger-key.json` pins that shape, so the ledger key must keep the raw `Option`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Engine bottle removal: registrant spans the guarded delete, delete off the async thread (WR-02); drop the impossible default-name comparison (WR-04)</name>
  <files>src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs, src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs, src-tauri/crates/gamelib-engine/src/bottles/remove_per_game.rs, src-tauri/crates/gamelib-engine/src/bottles/paths.rs, src-tauri/crates/gamelib-engine/tests/bridge_bottle_removal.rs, src-tauri/crates/gamelib-engine/tests/bottle_removal.rs, src-tauri/crates/gamelib-engine/tests/golden_bridge_bottle_remove.rs</files>
  <behavior>
    - New test in `tests/bridge_bottle_removal.rs` (WR-02, RED at HEAD on both assertions): a `ProbeGuard` holding a clone of the test ctx's own `Shutdown`. Its `check` delegates to `SafetyGuard.check`. Its `remove` records the names `shutdown.drain(Duration::ZERO)` reports and `std::thread::current().id()`, then delegates to `SafetyGuard.remove`. Drain cancels this ctx's token, which nothing after the delete reads. Drive `remove_bridge_bottle_with` over `World::new()` with `crossover_runner(TARGET)` and `ctx_over(.., true)`, the same setup as the neighbouring tests. Record the test thread's id at the start of the `#[tokio::test]` body. Expect `RemoveBridgeOutcome::Removed`, the recorded names to contain `engine-bottle-remove`, the delete thread to differ from the test thread, and the bottle gone.
    - All existing tests in `bottle_removal`, `bridge_bottle_removal`, `golden_bridge_bottle_remove` and the crate's lib tests stay green, the golden replay's step order included.
    - WR-04: the existing `the_shared_steam_bottle_name_padded_or_not_names_no_bridge_bottle_and_touches_nothing`, the `protected-name` cases in `names_that_are_not_a_bridge_bottle_are_invalid_and_touch_nothing`, and the unit test in `remove_bridge.rs` stay green with no assertion changed. Together they prove the shared name stays unreachable (96.3-06 Pitfall 7 holds by construction).
  </behavior>
  <action>
    WR-02. Implement first, then commit on its own.
    1. Write the probe test above and run it RED.
    2. In `remove_core.rs`, `remove_bottle_dir` now takes the guard as an owned `Arc<dyn RemovalGuard>`. Do not use `tokio::task::block_in_place`: it panics on a current_thread runtime, and every `#[tokio::test]` in this crate is one. Use `tokio::task::spawn_blocking`, which needs owned data. That is the reap's own pattern (`reap.rs:478-486`).
    3. Move the `engine-bottle-remove` registration out of the not-a-link block. Put it right after the absent answer (after the first guard check allows), so it spans the wineserver stop, the reap, `cxbottle`, the WR-09 re-check, the existence probe, the guarded delete and the final existence check. For a link it spans the unlink.
    4. Replace the inline delete with `spawn_blocking` over a clone of the Arc and a clone of `plan.request`, then `.await` it. A join error (the guard panicked) answers `CoreOutcome::Failed { reason: "delete-failed" }` with one warn line naming only the bottle. Reuse that existing word: `src/backend/__tests__/safetyWireParity.test.ts` reads every `reason: "<word>"` literal in `remove_per_game.rs`, `remove_bridge.rs` and `remove_core.rs`, so no new word may appear.
    5. `remove_bridge_bottle_with` and `remove_per_game_bottle_with` take the guard as `Arc<dyn RemovalGuard>`. `remove_bridge_bottle` and `remove_per_game_bottle` pass `Arc::new(SafetyGuard)`. `engine_dispatch.rs` and `lib.rs` call only the non-`_with` functions, so the shell is untouched.
    6. Update the eight test call sites in the three engine test files to pass an `Arc` (`Arc::new(SafetyGuard)`, `Arc::new(LyingGuard)`). Where a test reads guard counters afterwards, build `Arc::new(ScriptedGuard::..)` / `Arc::new(ReplayGuard::..)` and pass a clone. Change no assertion.
    7. Rewrite the module doc bullet (`remove_core.rs:5-14`) to say the registrant spans every step from the guard's allow through the guarded delete and the final existence check, and that the delete runs on the blocking pool.
    8. Run the Task 1 verify commands, then commit `remove_core.rs`, `remove_bridge.rs`, `remove_per_game.rs` and the three test files as `fix(quick-261217-uns): WR-02 hold the removal registrant through the guarded delete and run it on the blocking pool`.

    WR-04. After the WR-02 commit, commit this on its own.
    1. In `remove_bridge.rs` `target()`, drop the half of the protected-name condition that compares the built name with the shared Steam bottle's default-name constant. Keep the trimmed `protected_names` check and the `is_clean_bottle_name` guard (a cheap invariant guard, as the review agrees). Leave a one-line comment recording the invariant: the name is the bridge prefix plus ASCII digits, so it always ends in `-<digits>` and can never be the shared Steam bottle's name.
    2. Remove that constant from the module's top-level `crate::bottles::paths` import, or non-test builds warn about an unused import. The `#[cfg(test)]` module imports it for itself.
    3. Reword these docs so none claims a by-name refusal:
       - the module doc bullet (`remove_bridge.rs:6-11`): the protected set is the caller's `protectedNames`, and the shared `GameLibSteam` bottle is never a target because no appId produces it;
       - the `protected_names` field doc (`:55-58`);
       - the unit test's doc (`:213-215`): the look-alike is made unreachable by the name rule;
       - `paths.rs:14-18`: `gamelib-steambridge`'s `bottle::guard` refuses it by name, and `remove_bridge_bottle` can never build it.
    4. Do not touch `gamelib-steambridge/src/bottle/guard.rs`. It has the same shape, but it is outside this finding (see SUMMARY note).
    5. Commit `remove_bridge.rs` and `paths.rs` as `refactor(quick-261217-uns): WR-04 drop the bridge removal's unreachable default-name comparison`.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-engine --lib --test bridge_bottle_removal --test bottle_removal --test golden_bridge_bottle_remove 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>npx jest src/backend/__tests__/safetyWireParity.test.ts 2>&1 | tail -15</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-engine -- --check 2>&1 | tail -20</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs | grep -c 'name == STEAM_BOTTLE_DEFAULT_NAME' # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs | grep -c 'spawn_blocking' # [HEAD=0 EXPECT>=1]</automated>
    <automated>cat src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs src-tauri/crates/gamelib-engine/src/bottles/remove_per_game.rs | grep -v '^\s*//' | grep -c 'guard: &dyn RemovalGuard' # [HEAD=3 EXPECT==0]</automated>
  </verify>
  <done>The probe test passes: the registrant is held at the delete and the delete ran on another thread. Every engine removal test, the golden replay and `safetyWireParity` are green, and `cargo fmt --check` is clean. Two commits exist (WR-02, WR-04), and no assertion of an existing test changed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Shared-redist runner: empty HasRunKey is no key (WR-03), prefix bound on a non-CrossOver wine (IN-04), no ledger write recreates a removed bottle (IN-05), PassOutcome doc (IN-02)</name>
  <files>src-tauri/crates/gamelib-steambridge/src/redist/run.rs, src-tauri/crates/gamelib-steambridge/src/redist/mod.rs, src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs, src-tauri/crates/gamelib-steambridge/tests/redist_ledger.rs</files>
  <behavior>
    - WR-03, new `run.rs` unit test(s) mirroring `cancelled_pass` (tempdir profile, bottle folder created, `SessionEngine`, `Nothing`). A download fake answers one `kind: "other"` depot (depotId `1001`, gid `gid-1001`, label `other 1`, installDirHost `/cache/steamapps/common/Steamworks Shared`). Its one entry is `name: "setup"`, `hasRunKey: ""`, `minimumHasRunValue: 1`, `processes: [{ process: "%INSTALLDIR%\\_CommonRedist\\Other\\1.0\\setup.exe", command: "/quiet" }]`, `requirementOs: null`. A wine fake records each full argv and answers: a `reg` step whose third word is empty with code 1 (reg cannot address an empty key), any other `reg query` with 1, any other `reg` with 0, and the installer with 0.
      - Case A (fresh bottle): status `Settled`. No recorded `reg` step has an empty third word. `ledger.done` holds `shared_redist_ledger_key(Some(""), "setup", "1001")`, and `ledger.mark_pending` is empty. RED at HEAD: HEAD queries and marks the empty key, and the failed mark leaves the pass unsettled.
      - Case B (bottle seeded with `done` and `mark_pending` for that key): no `reg add` with an empty key, `mark_pending` ends empty, status `Settled`. RED at HEAD: the owed mark is retried and fails forever.
    - IN-04, new `redist/mod.rs` unit tests using `ctx_with_rig`, `args_with`, `bottle_of` and `seed_ledger` with `settled_at(&[])`, so an allowed payload answers on the settled fast path:
      - (a) `wineVersion.type: "wine"` with `winePrefix` set to another folder under the profile answers `Err("steambridge_redist_install:bad-args")`. The rig records no call, and no ledger file appears in the bottle (RED at HEAD).
      - (b) a `wine` engine whose `winePrefix` is `bottle_of(home, id)`, (c) a `crossover` wine with an unrelated `winePrefix`, and (d) a `wine` engine with no `winePrefix` each answer `Ok` (`settled`).
    - IN-05, ledger level (`tests/redist_ledger.rs`): `write_ledger` on a bottle folder that does not exist answers `Err(LedgerWriteError::BottleGone)`, and the folder still does not exist afterwards (RED at HEAD: HEAD creates it). `a_written_ledger_reads_back_and_leaves_no_temp` creates its bottle folder first. Its "created when missing, as the TypeScript's mkdir did" comment goes: that parity is dropped deliberately.
    - IN-05, pass level (new `run.rs` unit test): use the two-entry vcredist download (`TwoEntries`, no HasRunKey) and a wine fake that answers `reg query` 1 and other `reg` 0. On the installer it deletes the bottle folder and answers 0. Expect the recorded steps to be exactly `reg query`, `reg add`, `installer` (no second installer, no display-restore steps), exactly one `engine_bottle_kill_wineserver` (the window's own, before the installer), status not `Settled`, and the bottle folder still absent after the pass (RED at HEAD: HEAD recreates it holding only the ledger).
    - Unchanged: `golden_redist_run` replays every recorded step. Its 6 recorded `wine`-engine steps carry no `winePrefix`, and every case seeds the bottle's `cxbottle.conf`. `golden_redist_pure`, `redist_log_hygiene` (its prefix is on a `crossover` wine), and the real-child `redist_user_cancel` and `shutdown` (the rig creates the bottle on a `crossover` wine) also stay green.
  </behavior>
  <action>
    Implement and commit each finding in turn: WR-03, then IN-04, then IN-05, then IN-02. `run.rs` is shared between them and interactive staging is unavailable, so never stage with `-p`.

    WR-03
    1. In `Pass::run_entry` (`run.rs:879`), keep `key` built from the raw `entry.has_run_key`. Then bind one local: the HasRunKey filtered to non-empty. Use it in the three gates: the owed-mark retry in the `done` branch, the HasRunKey `reg query`, and the post-install mark.
    2. In the `done` branch: when `mark_pending` holds the key and the filtered HasRunKey is absent, remove the owed mark (nothing can be written for no key) and write the ledger, setting `any_failed` on a failed write as the neighbouring branches do.
    3. Comment the bind: an empty HasRunKey is no key, as the TypeScript's truthiness read it (WR-03); the ledger key keeps the raw value.
    4. Commit `fix(quick-261217-uns): WR-03 an empty HasRunKey is no key in the redist runner`.

    IN-04
    1. Add `RedistInstallArgs::prefix_is_own_bottle(&self, user_home: &Path, name: &str) -> bool` in `redist/mod.rs`:
       - true when `bottle_settings.wineVersion.type` is `crossover` (`CX_BOTTLE` selects the bottle, as `session::launch::prefix_confined` reads it);
       - true when `winePrefix` is absent, null or the empty string. This is deliberately looser than `prefix_confined`. The six recorded `redist_run` steps on a `wine` engine carry no prefix and the golden replay must keep replaying them, and production's fallback (`gamelib_engine::tool_settings::build_fallback_game_settings`) always sets the bottle's own folder;
       - for a string, lexical equality of `Path::new(prefix)` with `bottle_dir(user_home, name)`;
       - false for any other JSON type.
    2. In `install_op_with_runner`, call it right after the `per_game_bottle()` refusal. That is after the runner swap, so a registered runner's own settings are what is checked, and before the shutdown, platform, `track_op` and single-flight steps. On false, answer `bad_args()`. Log nothing, or one line naming only the app id.
    3. Update the module doc's per-game rule (`mod.rs:19` area, the T-95.1-12 claim): the rule binds the bottle name and, on a non-CrossOver wine, the prefix.
    4. Commit `fix(quick-261217-uns): IN-04 bind winePrefix to the per-game bottle on a non-CrossOver wine`.

    IN-05
    1. In `ledger.rs`, add `LedgerWriteError::BottleGone` with reason word `bottle_gone`.
    2. `write_ledger` no longer creates the bottle folder. When `bottle_dir.is_dir()` is false (a missing folder or a dangling link), it logs `steam shared redist ledger: write refused, bottle_gone` and answers `BottleGone`. Otherwise it calls `write_ledger_at` as before. Rewrite its doc and the module doc's "Writing" paragraph to match.
    3. Production never needs the creation. The TS install driver's `provisionBridgeBottleForInstall` runs before the Rust install op, the launch writes its cfg into the bottle before its redist step (`session/launch.rs` steps 4 and 6), and every recorded `redist_run` case seeds the bottle. If you find a production caller that runs a pass before its bottle exists, stop and report it instead of working around it.
    4. In `run.rs`, `Pass::write` takes `&mut self`. On `BottleGone` it sets `self.stop = true`, so no further entry runs and the pass cannot settle.
    5. `restore_window` takes `window_prior` and returns without restoring when the bottle folder no longer exists. Nothing is left to restore, and a wine step on a non-CrossOver engine would recreate the prefix.
    6. `restore_display` and the stale-settled clear already log the reason word on a refused write and need no other change.
    7. Fix the struct literal in the existing `a_marker_that_cannot_be_written_switches_nothing` test only if a signature change forces it.
    8. Any other test that writes a ledger into a bottle folder it never created gets a `create_dir_all` in its setup. Change only setups, never an assertion, except the one pinned-creation comment named in the behaviour block.
    9. Commit `fix(quick-261217-uns): IN-05 a ledger write never recreates a removed bridge bottle`.

    IN-02
    1. Reword `PassOutcome`'s doc (`run.rs:111`) to say `failed` carries the ledger keys of the entries that failed (`<hasRunKey>|<name>`, or `|<depot>|<name>` for an entry with no key), matching the field doc at `:632`.
    2. Commit `docs(quick-261217-uns): IN-02 PassOutcome.failed carries ledger keys`.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --lib redist 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --test redist_ledger --test golden_redist_run --test golden_redist_pure --test redist_log_hygiene --test redist_user_cancel --test shutdown 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check 2>&1 | tail -20</automated>
    <automated>grep -c 'the depot ids that failed' src-tauri/crates/gamelib-steambridge/src/redist/run.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs | grep -c 'create_dir_all(bottle_dir)' # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs | grep -c 'BottleGone' # [HEAD=0 EXPECT>=2]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steambridge/src/redist/mod.rs | grep -c 'fn prefix_is_own_bottle' # [HEAD=0 EXPECT==1]</automated>
  </verify>
  <done>The WR-03, IN-04 and IN-05 tests pass, and each was seen RED before its fix. The golden redist replays, log hygiene, the ledger contract and both real-child cancel tests are green, and `cargo fmt --check` is clean. Four commits exist (WR-03, IN-04, IN-05, IN-02).</done>
</task>

<task type="auto">
  <name>Task 3: Real-child cancel tests find only their own installer (IN-07); record every disposition in the ledger (uncommitted)</name>
  <files>src-tauri/crates/gamelib-steambridge/tests/redist_rig/mod.rs, src-tauri/crates/gamelib-steambridge/tests/redist_user_cancel.rs, src-tauri/crates/gamelib-steambridge/tests/shutdown.rs, .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md</files>
  <action>
    IN-07 (test-only).
    1. In `redist_rig/mod.rs`, add `pub fn marker(base: &str) -> String` returning `base` followed by `std::process::id()`. For example, `61.7394` becomes `61.7394<pid>`, which is still a valid sleep of about 61.74 s for macOS and GNU `sleep`.
    2. Make `find_child`'s `pgrep -f` pattern end-anchored, with the marker's dots escaped (`sleep 61\.7394<pid>$`). Then another process whose pid merely extends this one's digits cannot match.
    3. In `redist_user_cancel.rs` and `shutdown.rs`, replace each file's compile-time marker constant with a `let marker = redist_rig::marker("61.7394")` (`"61.7391"` in `shutdown.rs`). Pass `&marker` to `rig` and to every `find_child` call. Rewrite the doc comment that claimed no other process uses the length.
    4. Update the rig's module doc (`mod.rs:7-8`): the marker carries the test process's pid, so a concurrent run from a sibling worktree, or a `sleep` left by an earlier failed run, is never matched.
    5. Commit `test(quick-261217-uns): IN-07 the real-child cancel tests find only their own installer`.

    Ledger, last step. Do not commit this: the orchestrator commits the planning docs.
    1. Edit `95.1-REVIEW-DISPOSITION.md` in both places, frontmatter and table:
       - WR-02, WR-03, WR-04, IN-02, IN-04, IN-05, IN-07 become `fixed`, Source `quick 261217-uns (<short hash of that finding's commit>)`;
       - IN-01 becomes `fixed`, Source `resolved by removal: 96.4-06 retired the channel and its doc (52d8c559f6)`;
       - IN-03 becomes `fixed`, Source `96.1 IN-03 (4d6e92b454); the adapter was deleted in 96.2-17 (0b25f0911c)`;
       - IN-06 becomes `skipped`, Source `user decision 2026-12-17: not worth a standalone refactor`.
    2. Set `open: 0`, keep `total: 11`, and set `recorded:` to the edit's UTC instant in the existing format. Keep every `title:` byte-identical and put no `|` in a Source cell.
    3. Leave `95.1-REVIEW.md` untouched. It has a single writer (gsd-code-reviewer), and the disposition ledger is the record per gsd-core's `code-review-disposition` step.
    4. Run `graphify update .` (the output is gitignored).
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --test redist_user_cancel --test shutdown 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check 2>&1 | tail -20</automated>
    <automated>cat src-tauri/crates/gamelib-steambridge/tests/redist_user_cancel.rs src-tauri/crates/gamelib-steambridge/tests/shutdown.rs | grep -v '^\s*//' | grep -c 'const MARKER' # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steambridge/tests/redist_rig/mod.rs | grep -c 'process::id()' # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'disposition: open' .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md # [HEAD=10 EXPECT==0]</automated>
    <automated>grep -c '^open: 0$' .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'disposition: skipped' .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c '| fixed | quick 261217-uns (' .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md # [HEAD=0 EXPECT==7]</automated>
    <automated>grep -cE '^\| (WR|IN)-0[0-9] \|' .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md # [HEAD=11 EXPECT==11 @81a5fb3380 GUARD MUTATION: dropping or renaming any finding row of the table]</automated>
    <automated>d=$(git diff HEAD -- .planning/phases/95.1-shared-redistributable-runner-and-per-game-bridge-bottle-rem/95.1-REVIEW-DISPOSITION.md) && printf '%s\n' "$d" | grep -c '^-.*title:' # [HEAD=0 EXPECT==0 @81a5fb3380 GUARD MUTATION: editing any finding's title line in the frontmatter]</automated>
  </verify>
  <done>Both real-child cancel tests are green and use a per-process, end-anchored marker. The IN-07 commit exists. The ledger shows ten `fixed` rows with sources, IN-06 `skipped` with the user's reason, and `open: 0`, with titles unchanged and the file uncommitted.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar or in-process caller → `steambridge_redist_install` | `bottleSettings` comes from the caller and decides where wine registry and installer steps run |
| app exit → in-flight engine removal | the exit path waits only for work that holds a `Shutdown` registrant |
| bottle removal ↔ running redist pass | two operations in one process race on the same per-game bottle folder |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-uns-01 | Tampering | `install_op_with_runner` / `prefix_is_own_bottle` (IN-04) | medium | mitigate | On a non-CrossOver wine, a non-empty `winePrefix` other than the per-game bottle folder is refused `bad-args` before any spawn or write. Proven by test (a). An absent or empty prefix is accepted, as recorded payloads carry none and the production fallback always sets the bottle folder. This is noted as a residual in the SUMMARY |
| T-uns-02 | Denial of service | `remove_bottle_dir` (WR-02) | medium | mitigate | The registrant spans the guarded delete, so exit drains wait for it within the 5 s budget instead of tearing down mid-`remove_tree`. The delete runs on the blocking pool. Proven by the probe test |
| T-uns-03 | Tampering | `write_ledger` / `Pass::write` (IN-05) | low | mitigate | A missing bottle is refused `bottle_gone` and never recreated. The pass stops and skips the display restore. Proven by the ledger-level and pass-level tests |
| T-uns-04 | Information disclosure | new log lines and refusals | low | mitigate | Only the app id, the bottle name and the fixed words `bottle_gone` and `delete-failed` are logged, never a path (T-28-04). `redist_log_hygiene` stays green |
| T-uns-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package |
</threat_model>

<verification>
- Once, before close-out (memory: full suite once), run `CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-engine -p gamelib-steambridge 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -60`. Everything must be green.
- `CARGO_TARGET_DIR=../GameLib-gate-target cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-engine -p gamelib-steambridge --all-targets 2>&1 | grep -E -- "--> .*(bottles/(remove_|paths\.rs)|redist/|redist_rig|redist_user_cancel|tests/shutdown\.rs|bottle_removal|golden_bridge_bottle_remove|redist_ledger)" | head -20` must print nothing, meaning no clippy diagnostic names a touched file.
- `git log --oneline 81a5fb3380..HEAD` must show the seven code commits (WR-02, WR-04, WR-03, IN-04, IN-05, IN-02, IN-07), and `git status --short` must show only the uncommitted ledger edit, the SUMMARY, and the pre-existing untracked `.planning/debug/922-nile-sideload-windows-tests.md` (untouched).
</verification>

<success_criteria>
- Every finding of 95.1-REVIEW.md has a non-`open` disposition. Ten are `fixed`: seven by this plan's commits, IN-01 and IN-03 by earlier removals. IN-06 is `skipped` by user decision.
- Each behavioural fix (WR-02, WR-03, IN-04, IN-05) has a regression test that was RED at HEAD and is GREEN after. IN-07's fix is exercised by the two real-child tests themselves.
- No golden replay, recorded fixture or source-pinning test (`safetyWireParity.test.ts`) changed or went red.
- SUMMARY records these notes:
  - IN-01 and IN-03 were obsolete.
  - WR-02 uses `spawn_blocking` with an `Arc` guard, not `block_in_place`.
  - IN-04 accepts an absent or empty prefix (residual).
  - IN-05 drops the TS `mkdir` parity.
  - `gamelib-steambridge/src/bottle/guard.rs:104` carries the same unreachable default-name comparison as WR-04 and is out of this plan's scope.
</success_criteria>

<output>
Create `.planning/quick/261217-uns-fix-open-95-1-review-findings/261217-uns-SUMMARY.md` when done. Do not commit it or the ledger edit: the orchestrator commits planning docs.
</output>
