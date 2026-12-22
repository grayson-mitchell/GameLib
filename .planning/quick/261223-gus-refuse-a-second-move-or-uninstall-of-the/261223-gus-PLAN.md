---
phase: quick-261223-gus
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/src/game_in_flight.rs
  - src-tauri/src/main.rs
  - src-tauri/src/move_native.rs
  - src-tauri/src/uninstall_native.rs
autonomous: true
requirements: [todo-2026-12-23-two-moves-or-uninstalls-of-one-game-can-run-at-once]

estimate:
  tokens: 80000
  raw_tokens: 80000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "While a move of a game (runner plus app name) runs in the shell, a second move of the same game answers exactly `moveInstall:busy` and does nothing: no store op, no Steam request, no status frame, no dialog, no notification"
    - "While a move of a game runs, an uninstall of the same game answers exactly `uninstall:busy` and does nothing; while an uninstall runs, a move of the same game answers exactly `moveInstall:busy`. A second uninstall of a game that is uninstalling answers `uninstall:busy`"
    - "A move or uninstall of a different game (another app name, or the same app name under another runner) runs alongside as before"
    - "The game is free again whenever its operation ends: success, a rejected path (Err), a body that unwinds (`moveInstall: panic` / `uninstall: panic`), the shutting-down refusal, a thread that never starts, and a future dropped before its thread starts"
    - "In the running app, move and uninstall share one process-wide set (`GamesInFlight::global()`); every test rig uses its own set, so parallel tests that move or uninstall the same fixture games never see each other"
    - "The `app-move` and `app-uninstall` registrants are taken and held exactly as before; the existing registrant tests pass unchanged"
    - "Neither the refusal text nor its log line names a path or a title"
  artifacts:
    - path: "src-tauri/src/game_in_flight.rs"
      provides: "GamesInFlight (Clone, Default; one Arc<Mutex<HashSet<(&'static str, String)>>>), GamesInFlight::global(), GamesInFlight::claim(runner, app_name) -> Option<GameClaim>, #[cfg(test)] is_held, and GameClaim whose Drop removes the key; unit tests"
    - path: "src-tauri/src/main.rs"
      provides: "the `mod game_in_flight;` declaration"
      contains: "mod game_in_flight;"
    - path: "src-tauri/src/move_native.rs"
      provides: "MoveEnv.in_flight; const BUSY = moveInstall:busy; move_with claims the game first and moves the claim into the plain-thread closure beside the registrant; the two-moves-at-once, release and move/uninstall exclusion tests"
      contains: "const BUSY: &str = \"moveInstall:busy\";"
    - path: "src-tauri/src/uninstall_native.rs"
      provides: "UninstallEnv.in_flight; const BUSY = uninstall:busy; uninstall_with claims the game after the app-name check and moves the claim into the plain-thread closure; a pub(crate) test rig with a one-shot store-op hook; the two-uninstalls-at-once and release tests"
      contains: "const BUSY: &str = \"uninstall:busy\";"
  key_links:
    - from: "src-tauri/src/move_native.rs"
      to: "src-tauri/src/game_in_flight.rs"
      via: "move_with: env.in_flight.claim(request.runner, &request.app_name) before the settings barrier; `let _held = (registrant, claim);` inside the on_plain_thread closure"
    - from: "src-tauri/src/uninstall_native.rs"
      to: "src-tauri/src/game_in_flight.rs"
      via: "uninstall_with: the same claim after the BAD_APP_NAME check; `let _held = (registrant, claim);` inside the on_plain_thread closure"
    - from: "src-tauri/src/move_native.rs"
      to: "src-tauri/src/uninstall_native.rs"
      via: "MoveEnv::production and UninstallEnv::production both set in_flight to GamesInFlight::global(), so the running app's move and uninstall consult one set"
---

<objective>
Refuse a second destructive operation on one game in the shell. Move and uninstall share one in-flight set keyed
by game (runner plus app name). A move or uninstall of a game that already has one running answers a fixed `busy`
error and does nothing. The key is released by an RAII guard on every exit path.

Purpose: 98.2 review IN-01 (`.planning/phases/98.2-shell-cutover-play-refresh-and-game-management/98.2-REVIEW.md`).
Today only the renderer stops a second operation. A second move of the same game to the same folder passes
`gamelib-launch`'s CR-01 occupied-destination check, which reads it as that game's own unfinished move, so two
copies of one tree run side by side. A move beside an uninstall can corrupt the install the same way.

Output: one new shell module (`game_in_flight.rs`) plus its `mod` line in `main.rs`, the claim in `move_with` and
`uninstall_with`, and tests. Two tasks, one commit each.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-23-two-moves-or-uninstalls-of-one-game-can-run-at-once.md

Every path in this plan is repo-root-relative. Run every command from the repository root. The one path outside
the repo is the cargo target directory, `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`,
which is a fresh target that keeps test builds fast; do not use `src-tauri/target`.

Off-limits: `src-tauri/src/downloads_host.rs`, everything under `src-tauri/crates/gamelib-downloads/`, and every
`.planning/` file outside `.planning/quick/261223-gus-refuse-a-second-move-or-uninstall-of-the/`. They hold someone
else's uncommitted work, as do `src-tauri/crates/gamelib-steaminstall/` and several phase-99 PLAN files. Stage files
by explicit path only, never `git add -A` or `git commit -a`. Do not move the todo file; the orchestrator does that.
Do not edit `src-tauri/crates/gamelib-launch/src/move_install.rs`: CR-01 stays as it is, and the shell claim stops
the concurrent case before CR-01 is reached.

Verified on main at 011f92cc84:

- `src-tauri/src/move_native.rs` (1032 lines). `const REGISTRANT: &str = "app-move";` is at line 44, and the error
  consts `NOT_READY`, `SHUTTING_DOWN` and `NO_CENSUS` are at 46-53. `MoveEnv` (81-102) has every field `pub(crate)`,
  and `MoveEnv::production` is at 106-122. `move_with` (323-342) awaits `settings_barrier`, takes
  `env.shutdown.register(REGISTRANT)`, refuses with `SHUTTING_DOWN` if the token is cancelled, then runs
  `on_plain_thread("moveInstall", move || { let _held = registrant; move_game(...) })`. The test module begins at
  501 (`#[cfg(test)] mod tests`). `TestShell` is at 548-691, and its `run_store_op` is at 621-631: it checks the
  destination is under the root, then `*self.held.lock().unwrap() = self.shutdown.drain(Duration::ZERO);`, then
  records. **`drain` cancels the rig's shutdown token**, so after any store op has run, a later
  `move_with(rig.env(), ...)` answers `SHUTTING_DOWN`. `Rig` is at 694-835, with `env()` at 754-767, `request()` at
  769 and `run()` at 778. The fixture games are Gog `g1`, Nile `n1` and Legendary `l1`, and moves go to
  `rig.root().join("moved")`.
  `move_native_a_rejected_path_shows_the_dialog_and_runs_no_op` (934) shows a rejected path answering
  `Err("moveInstall: rejected path (not absolute)")` with no store op.
- `src-tauri/src/uninstall_native.rs` (1444 lines). `const REGISTRANT: &str = "app-uninstall";` is at line 53, and
  `NOT_READY`, `BAD_APP_NAME` and `SHUTTING_DOWN` are at 56-62. `UninstallEnv` (115-136) has every field
  `pub(crate)`, and `UninstallEnv::production` is at 140-156. `uninstall_with` (555-582) checks the app name
  (`BAD_APP_NAME`), then the barrier, then the registrant and the shutting-down check, then
  `on_plain_thread("uninstall", move || { let _held = registrant; gamelib_app::uninstall::uninstall(...); })`.
  The test module is `#[cfg(test)] mod tests` at 772-773. `TestShell` is at 827-948, and its `run_store_op` (873-889)
  records, then drains (it also cancels the token), then runs the real sideload crate for `sideload_uninstall`.
  `Rig` is at 951-1107, with `env()` at 1013-1029, `run()` at 1031 (it `expect`s Ok) and `statuses()` at 1079. Two
  uninstalls are proven to run clean on `Rig::new()`: Legendary `l1` with `(false, false)` (test at 1319) and
  Sideload `s1` with `(false, false)` (test at 1133).
- The only constructors of `MoveEnv` and `UninstallEnv` are the two `production()` fns and the two rigs' `env()`.
  Every caller goes through `move_with` / `uninstall_with`: the `moveInstall` and `uninstall` routes in
  `native_router.rs` (965, 971), and `mac32_offers.rs:331` (`uninstall_in_process`, which handles `Err` as any
  failed uninstall).
- `gamelib_app::uninstall::Runner` derives `Debug, Clone, Copy, PartialEq, Eq` but **not `Hash`**. It has
  `pub fn as_str(self) -> &'static str`. So key the set on `(runner.as_str(), app_name.to_string())`. Do not add a
  derive to the gamelib-app crate.
- `on_plain_thread` (`src-tauri/src/native_router.rs:180`) wraps the work in `catch_unwind` and answers
  `Err("{name}: panic")`, so a body that unwinds drops its closure's locals. If the thread cannot start, the
  closure is dropped unrun.
- Naming precedent: the bridge's per-app flight table (`src-tauri/crates/gamelib-steambridge/src/flight.rs`)
  answers `<op>:busy`. Hence `moveInstall:busy` and `uninstall:busy`. Note that
  `src-tauri/src/uninstall_native.rs:1299` already contains the substring `steambridge_uninstall:busy` (a scripted
  bridge reply), so every gate below matches the whole const line, not the bare word.
- The rust toolchain floor is 1.77.2 (`src-tauri/Cargo.toml`). `LazyLock` is not available there, so use
  `std::sync::OnceLock`, as `move_native.rs:345` does. The test and dev profiles unwind; nothing sets `panic = "abort"`.
- `shell_log(&str)` is the crate-root log fn both files already call through `use super::*;`.
- Rust shutdown contract (Skill("gamelib-conventions")): this change adds no spawn, task, timer or exit work. The
  claim is in-memory bookkeeping, not a `Registrant`. It is taken before the registrant, so a refused operation
  never registers, and it is released synchronously on drop.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One shared in-flight set; a second move of a moving game is refused, end to end</name>
  <files>src-tauri/src/game_in_flight.rs, src-tauri/src/main.rs, src-tauri/src/move_native.rs</files>
  <read_first>
    - src-tauri/src/move_native.rs lines 1-130 (imports, consts, MoveEnv, production), 316-358 (move_with, NATIVE, move_in_process) and 501-835 (the test module's TestShell and Rig)
    - src-tauri/src/move_native.rs lines 871-1020 (the existing tests the new ones sit beside)
    - src-tauri/src/main.rs lines 134-140 (where the `mod` list is alphabetical)
  </read_first>
  <behavior>
    - game_in_flight unit tests: a claimed game refuses a second claim, from the same handle and from a clone, until the first claim drops, then it is claimable again. The same app name under another runner, and another app name under the same runner, are each claimable while the first is held. A claim dropped by an unwind (std::panic::catch_unwind around a closure that claims and panics) frees the game. `GamesInFlight::global()` returns one set: a claim through one call refuses a claim through a second call. That test uses the unique app name `game-in-flight-global-probe`, so no other test can collide with it.
    - move_native_a_second_move_of_the_same_game_is_refused_while_the_first_runs: while the first Gog `g1` move is inside its store op, a second `g1` move answers exactly `Err(BUSY)`, and a Nile `n1` move answers `Ok`. Afterwards `gog_move_install` was called once and `nile_move_install` once. The `g1` status frames are exactly `["moving", "done"]`, and so are the `n1` ones, filtered by `appName`. No dialog is pushed. `g1` is no longer held, and a third `g1` move answers `Ok`, so `gog_move_install` was called twice.
    - move_native_a_move_that_ends_in_error_or_unwinds_frees_the_game: a rejected-path `g1` move answers `Err("moveInstall: rejected path (not absolute)")`, leaves `g1` unheld, and a valid `g1` move then answers `Ok`. In a second rig a store op that panics makes the move answer `Err("moveInstall: panic")`, leaves `g1` unheld, and a valid `g1` move then answers `Ok`.
    - move_native_nothing_starts_once_exit_has_begun (existing): it also asserts that `g1` is not held after the `SHUTTING_DOWN` answer.
  </behavior>
  <action>
1. Create `src-tauri/src/game_in_flight.rs`. Start it with a `//!` doc stating what it is: the shell's one per-game
   set of destructive operations in flight (98.2 review IN-01), shared by move and uninstall. The key is the runner
   plus the app name. A second claim of a held game is refused. A claim releases its game when dropped, on every
   path: answer, error, unwind, an unstarted thread, a dropped future. No thread, timer or exit work, and the lock
   is held only for one insert or remove. Contents:
   - `#[derive(Clone, Default)] pub(crate) struct GamesInFlight(Arc<Mutex<HashSet<(&'static str, String)>>>)`. A
     clone shares the set.
   - `pub(crate) fn global() -> GamesInFlight` is a clone of one process-wide set in a function-local
     `static GLOBAL: OnceLock<GamesInFlight>`. Doc it: the running app's move and uninstall use it, and tests never
     do.
   - `#[must_use] pub(crate) fn claim(&self, runner: Runner, app_name: &str) -> Option<GameClaim>` inserts
     `(runner.as_str(), app_name.to_string())`. It answers `Some(GameClaim)` when the key was absent and `None`
     when it was held. Lock with `.lock().unwrap_or_else(PoisonError::into_inner)`, never `unwrap()`.
   - `#[cfg(test)] pub(crate) fn is_held(&self, runner: Runner, app_name: &str) -> bool`.
   - `#[must_use] pub(crate) struct GameClaim { set: GamesInFlight, key: (&'static str, String) }` with
     `impl Drop` removing the key. It uses the same poison-tolerant lock and must never panic.
   - Import `Runner` from `gamelib_app::uninstall::Runner`. Add a `#[cfg(test)] mod tests` with the four
     behaviours above, named with a `game_in_flight_` prefix.
2. In `src-tauri/src/main.rs`, add `mod game_in_flight;` between `mod game_control_native;` and
   `mod game_native;`. Change nothing else in main.rs.
3. In `src-tauri/src/move_native.rs`:
   - Import `crate::game_in_flight::GamesInFlight`.
   - Add `const BUSY: &str = "moveInstall:busy";` beside the other error consts. Its doc comment says: what a
     move answers while another move or uninstall of the same game runs; it does not start, and the text names
     no path and no title.
   - Add a `pub(crate) in_flight: GamesInFlight` field to `MoveEnv`, documented as the games with a move or
     uninstall running, `GamesInFlight::global()` in the app and shared with the uninstall. Set it to
     `GamesInFlight::global()` in `production()`.
   - In `move_with`, make the claim the first statement, before the settings barrier. If
     `env.in_flight.claim(request.runner, &request.app_name)` is `None`, call
     `shell_log("move: refused, the game has a move or uninstall running")` and return `Err(BUSY.to_string())`.
     Otherwise bind the guard as `claim`. Keep the barrier, `let registrant = env.shutdown.register(REGISTRANT);`
     and the `SHUTTING_DOWN` check exactly as they are. Inside the `on_plain_thread` closure, replace
     `let _held = registrant;` with `let _held = (registrant, claim);`. The claim then lives as long as the body
     does on its thread, even if the awaiting future is dropped. An early return before that point drops it, and
     that is correct because nothing has started.
   - Update `move_with`'s doc comment and the `//!` module doc's second paragraph to say that the move first
     claims its game in the shell's in-flight set, shared with the uninstall, and answers `BUSY` if the game is
     taken. The claim is held with the registrant until the body returns.
4. In the move test module:
   - Give `TestShell` a one-shot hook. Add `type Hook = Box<dyn FnOnce() + Send>;` and a field
     `mid_op: Mutex<Option<Hook>>`, initialised to `None` in `Rig::new()`. Make the hook the FIRST statement of
     `run_store_op`, before `under_root` and the drain:
     `let hook = self.mid_op.lock().unwrap().take(); if let Some(hook) = hook { hook(); }`. Take it into a local
     first so the mutex is not held while the hook runs. A nested store op then finds `None`.
   - Give `Rig` a field `in_flight: GamesInFlight` (`GamesInFlight::default()` in `new()`, never `global()`) and
     set `in_flight: self.in_flight.clone()` in `env()`. Add `fn fresh_env(&self) -> MoveEnv`, which is `env()`
     with `shutdown: Shutdown::new()`. Every run after a store op has drained the rig's token uses it, and so does
     every run made from inside a hook. Add `fn on_store_op(&self, hook: impl FnOnce() + Send + 'static)`, which
     sets `mid_op`.
   - Write the two new tests from `<behavior>` and extend `move_native_nothing_starts_once_exit_has_begun`. Inside
     a hook, run a nested move with `tauri::async_runtime::block_on(move_with(env, request))`; the hook runs on the
     first move's plain thread, which carries no runtime context. Carry each nested answer out through an
     `Arc<Mutex<Vec<Result<(), String>>>>` the test keeps. For the unwind case, set the hook to a closure that
     panics. Filter status frames by `appName` from `rig.pushed("gameStatusUpdate")`.
   - Order: write the module (green on its own), then the field, rig changes and new move tests, and run them
     before step 3's claim. Expect RED: the second `g1` move answers `Ok` and `gog_move_install` is called twice.
     Then add the claim and run GREEN.
5. Commit: `fix(quick-261223-gus): refuse a second move of a game that is already moving (98.2 IN-01)`, staging
   the three files by path.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell -- game_in_flight move_native 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && rustfmt --check --edition 2021 src-tauri/src/game_in_flight.rs src-tauri/src/move_native.rs src-tauri/src/main.rs && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-shell --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|^\s+--> " | tail -20 && test "$(grep -c '^mod game_in_flight;' src-tauri/src/main.rs)" = 1 && test "$(grep -v '^\s*//' src-tauri/src/move_native.rs | grep -c 'const BUSY: &str = "moveInstall:busy";')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/move_native.rs | grep -c 'GamesInFlight::global()')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/move_native.rs | grep -c 'let _held = (registrant, claim);')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/move_native.rs | grep -c 'const REGISTRANT: &str = "app-move";')" = 1  # tests [HEAD: the move_native tests pass (move_native+uninstall_native together ran 24, all ok, at plan time), game_in_flight has none; EXPECT "test result: ok" with 0 failed, and the 4 game_in_flight_ and 2 new move_native_ tests among those run]; rustfmt [HEAD clean, exit 0 — note it follows main.rs's mod tree into every shell module: if it flags a file outside this plan's four, report it and do not reformat it]; clippy [HEAD: fails on two pre-existing lint errors outside this plan, measured at plan time: "function `wake_lock_start` is never used" --> src/wake_lock.rs:203 (bin) and "this operation will always return zero" --> src/single_instance/macos_launch_url.rs:200 (test). EXPECT exactly those two and no error or warning whose --> line names game_in_flight.rs, move_native.rs, uninstall_native.rs or main.rs; do not fix the two pre-existing ones]; mod line [HEAD=0 EXPECT=1]; BUSY const [HEAD=0 EXPECT=1]; global() [HEAD=0 EXPECT=1]; held tuple [HEAD=0 EXPECT=1]; registrant const [HEAD=1 EXPECT=1]. Prettier omitted: .rs files have no prettier parser.</automated>
  </verify>
  <done>`game_in_flight.rs` exists with the set, the claim guard and four passing unit tests. `move_with` refuses a
  held game with `moveInstall:busy` before anything runs, and holds the claim with the registrant on the plain
  thread. The new move tests and every existing `move_native_` test pass. rustfmt is clean and clippy adds nothing beyond its two pre-existing errors. One commit
  with three files.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The uninstall shares the set; a move and an uninstall of one game exclude each other</name>
  <files>src-tauri/src/uninstall_native.rs, src-tauri/src/move_native.rs</files>
  <read_first>
    - src-tauri/src/uninstall_native.rs lines 21-63 (imports and consts), 112-156 (UninstallEnv and production), 548-602 (uninstall_with and uninstall_in_process) and 772-1107 (the test module's TestShell and Rig)
    - src-tauri/src/uninstall_native.rs lines 1318-1345 (the registrant and shutting-down tests)
  </read_first>
  <behavior>
    - uninstall_native_a_second_uninstall_of_the_same_game_is_refused_while_the_first_runs: while a Legendary `l1` uninstall `(false, false)` is inside its store op, a second `l1` uninstall answers exactly `Err(BUSY)`, and a Sideload `s1` uninstall `(false, false)` answers `Ok`. Afterwards `legendary_uninstall` was called once and `sideload_uninstall` once. The `l1` status frames, filtered by `appName`, equal those of a lone `l1 (false, false)` uninstall run in a second rig, so the refused one pushed nothing. `l1` is no longer held, and a third `l1` uninstall answers `Ok`.
    - uninstall_native_an_uninstall_that_unwinds_frees_the_game: a store op that panics makes the uninstall answer `Err("uninstall: panic")` and leaves `l1` unheld. A following `l1` uninstall then answers `Ok`.
    - uninstall_native_nothing_starts_once_exit_has_begun (existing): it also asserts that `l1` is not held after the `SHUTTING_DOWN` answer.
    - move_native_a_move_and_an_uninstall_of_the_same_game_exclude_each_other (in the move test module): the move rig and an uninstall rig share one set. While a Gog `g1` move is inside its store op, a Gog `g1` uninstall `(false, false)` answers exactly `Err("uninstall:busy")`, and the uninstall rig shows no status frame. While a Legendary `l1` uninstall `(false, false)` is inside its store op, a Legendary `l1` move answers exactly `Err("moveInstall:busy")`, and the move rig shows no `legendary_move_install` call and no `l1` status frame. Both outer operations answer `Ok`, and neither game is held afterwards.
  </behavior>
  <action>
1. In `src-tauri/src/uninstall_native.rs`:
   - Import `crate::game_in_flight::GamesInFlight`.
   - Add `const BUSY: &str = "uninstall:busy";` beside the other error consts. Its doc comment matches the move's:
     another move or uninstall of the same game runs, nothing destructive starts, and the text names no path and
     no title.
   - Add `pub(crate) in_flight: GamesInFlight` to `UninstallEnv`, with the same doc as the move's field, and set it
     to `GamesInFlight::global()` in `production()`.
   - In `uninstall_with`, claim right after the `BAD_APP_NAME` check, before the settings barrier, so a malformed
     name still answers `BAD_APP_NAME` and claims nothing. If the claim is `None`, call
     `shell_log("uninstall: refused, the game has a move or uninstall running")` and return
     `Err(BUSY.to_string())`. In the `on_plain_thread` closure, replace `let _held = registrant;` with
     `let _held = (registrant, claim);`. Keep the registrant and `SHUTTING_DOWN` lines as they are.
   - Update `uninstall_with`'s doc comment and the `//!` module doc's second paragraph the same way as the move's.
2. In the uninstall test module:
   - Change `mod tests` to `pub(crate) mod tests`, keeping `#[cfg(test)]`. `legendary_dispatch::tests` and
     `safety_dispatch::tests` are precedents.
   - Mirror Task 1's test plumbing. Add the `Hook` alias and `mid_op: Mutex<Option<Hook>>` on `TestShell`, taken
     into a local and run as the FIRST statement of `run_store_op`, before the record and the drain. Add
     `in_flight: GamesInFlight` on `Rig` (`default()`) wired into `env()`, plus `fresh_env()` and `on_store_op()`.
   - Make `Rig`, `Rig::new`, `Rig::env`, `Rig::fresh_env`, `Rig::statuses` and `Rig::on_store_op` `pub(crate)` so
     the move tests can drive a real uninstall. Leave the fields and `TestShell` private.
   - Write the two new uninstall tests from `<behavior>` and extend
     `uninstall_native_nothing_starts_once_exit_has_begun`. Nested calls use
     `tauri::async_runtime::block_on(uninstall_with(rig.fresh_env(), request))` to capture the `Result`, because
     `Rig::run` `expect`s Ok.
3. In the move test module (`src-tauri/src/move_native.rs`), add
   `move_native_a_move_and_an_uninstall_of_the_same_game_exclude_each_other` from `<behavior>`:
   - Build the move rig, and the uninstall rig with `crate::uninstall_native::tests::Rig::new()`.
   - Share the set by giving each uninstall env `in_flight = move_rig.in_flight.clone()` (env fields are
     `pub(crate)`), and use `move_rig.fresh_env()` for the move nested in the uninstall's hook.
   - Compare against the literal fixed texts `"uninstall:busy"` and `"moveInstall:busy"`; the texts are the
     contract.
   - Import `crate::uninstall_native::uninstall_with` and `gamelib_app::uninstall::UninstallRequest` in the test
     module.
4. Order: write the tests and plumbing first. Run them before step 1's claim and expect RED: the nested `l1`
   uninstall answers `Ok`, and the cross test's uninstall answers `Ok`. Then add the claim and run GREEN.
5. Commit: `fix(quick-261223-gus): a move and an uninstall of one game exclude each other in the shell (98.2 IN-01)`,
   staging the two files by path. If working in the main checkout, run `graphify update .` after the commit. In a
   worktree, skip it, because graphify-out lives in the main checkout.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell -- game_in_flight move_native uninstall_native 2>&1 | grep -E "^test result|FAILED|panicked|^error|running [0-9]+ tests" | tail -40 && rustfmt --check --edition 2021 src-tauri/src/uninstall_native.rs src-tauri/src/move_native.rs src-tauri/src/game_in_flight.rs && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-shell --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|^\s+--> " | tail -20 && test "$(grep -v '^\s*//' src-tauri/src/uninstall_native.rs | grep -c 'const BUSY: &str = "uninstall:busy";')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/uninstall_native.rs | grep -c 'GamesInFlight::global()')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/uninstall_native.rs | grep -c 'let _held = (registrant, claim);')" = 1 && test "$(grep -v '^\s*//' src-tauri/src/uninstall_native.rs | grep -c 'const REGISTRANT: &str = "app-uninstall";')" = 1 && test "$(grep -c '^pub(crate) mod tests {' src-tauri/src/uninstall_native.rs)" = 1 && git log --name-only --format= --grep='quick-261223-gus' 011f92cc84..HEAD  # tests [HEAD: "running 24 tests ... ok. 24 passed; 0 failed; 2099 filtered out" for move_native+uninstall_native, measured at plan time on this target (about 76 s including the incremental build); EXPECT ok with 0 failed and 24 + 4 game_in_flight_ + 2 move + 1 cross + 2 uninstall = 33 run]; rustfmt [HEAD clean]; clippy [HEAD: fails on two pre-existing lint errors outside this plan, measured at plan time: "function `wake_lock_start` is never used" --> src/wake_lock.rs:203 (bin) and "this operation will always return zero" --> src/single_instance/macos_launch_url.rs:200 (test). EXPECT exactly those two and no error or warning whose --> line names game_in_flight.rs, move_native.rs, uninstall_native.rs or main.rs; do not fix the two pre-existing ones]; uninstall BUSY const [HEAD=0 EXPECT=1; the bare word also matches the existing "steambridge_uninstall:busy" at line 1299, hence the whole-line match]; global() [HEAD=0 EXPECT=1]; held tuple [HEAD=0 EXPECT=1]; registrant const [HEAD=1 EXPECT=1]; pub(crate) tests [HEAD=0 EXPECT=1]; the git log lists the files of this task's commits (selected by the quick-261223-gus subject tag from the plan-time base 011f92cc84, so other sessions' commits on main are excluded; move_native.rs appears once per commit): EXPECT only src-tauri/src/game_in_flight.rs, src-tauri/src/main.rs, src-tauri/src/move_native.rs, src-tauri/src/uninstall_native.rs. Prettier omitted: .rs files have no prettier parser.</automated>
  </verify>
  <done>`uninstall_with` refuses a held game with `uninstall:busy` after the app-name check and holds the claim with
  its registrant. Both `production()` envs use `GamesInFlight::global()`. The cross test proves a real move and a
  real uninstall of one game refuse each other in both directions. Every `game_in_flight_`, `move_native_` and
  `uninstall_native_` test passes, and rustfmt is clean and clippy adds nothing beyond its two pre-existing errors. This plan's commits together touch exactly the
  four files in files_modified.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> shell (`moveInstall`, `uninstall`) | the renderer can send a second destructive request for a game that already has one running |
| shell -> filesystem | a move copies and deletes an install tree, and an uninstall removes it; two at once over one tree corrupt it |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261223-gus-01 | Tampering | `move_with` / `uninstall_with` over one install tree | high | mitigate | The shell claims `(runner, appName)` in one process-wide set before anything runs. A second move or uninstall of a claimed game answers `busy` with no op, status or dialog. The cross test proves it both ways over the real bodies. |
| T-261223-gus-02 | Denial of service | `GameClaim` (a leaked claim would block a game's move and uninstall until restart) | medium | mitigate | RAII release in `Drop`, held inside the plain-thread closure beside the registrant. The lock is poison-tolerant and `Drop` never panics. Tests cover release after success, a rejected path, an unwinding body and the shutting-down refusal. |
| T-261223-gus-03 | Information disclosure | the `busy` answer and its log line | low | mitigate | Both are fixed texts (`moveInstall:busy`, `uninstall:busy`, and the two `shell_log` lines). They carry no path, title or app name. |
| T-261223-gus-04 | Denial of service | parallel tests sharing a global set | low | mitigate | Rigs use `GamesInFlight::default()`. Only `production()` uses `global()`, and its unit test uses a unique app name. |
| T-261223-gus-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package and adds no dependency. Everything used is in std or already in the crate. |
</threat_model>

<verification>
- `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell -- game_in_flight move_native uninstall_native 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40` reports ok with 0 failed.
- `rustfmt --check --edition 2021 src-tauri/src/game_in_flight.rs src-tauri/src/move_native.rs src-tauri/src/uninstall_native.rs src-tauri/src/main.rs` is clean.
- Clippy over `gamelib-shell --all-targets -D warnings` reports only the two pre-existing errors (src/wake_lock.rs:203, src/single_instance/macos_launch_url.rs:200) and nothing in this plan's four files.
- `git log --name-only --format= --grep='quick-261223-gus' 011f92cc84..HEAD` lists only the four files in files_modified (move_native.rs appears once per commit).
</verification>

<success_criteria>
- A second move or uninstall of a game that already has one running is refused in the shell with a fixed
  `busy` text and does nothing. A different game is unaffected.
- The claim is released on every exit path, which the tests prove for success, error, unwind and the
  shutting-down refusal.
- Move and uninstall share one set in the running app, while tests stay isolated.
- The registrants, CR-01 and every other caller behave as before.
</success_criteria>

<output>
Create `.planning/quick/261223-gus-refuse-a-second-move-or-uninstall-of-the/261223-gus-SUMMARY.md` when done.
</output>
