---
phase: quick-261224-fey
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-app/src/install_follow_up.rs
  - src-tauri/crates/gamelib-app/src/lib.rs
  - src-tauri/src/steam_reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - .planning/todos/pending/2026-12-22-install-badge-only-reconciles-on-window-focus.md
  - .planning/todos/completed/2026-12-22-install-badge-only-reconciles-on-window-focus.md
autonomous: true
requirements:
  - TODO-2026-12-22-install-badge-only-reconciles-on-window-focus

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A Steam game removed after the focus pass loses its installed badge without a second window focus, whether or not Steam writes its uninstalling flag to disk"
    - "While a manifest carries the uninstalling flag the badge stays installed and is rechecked about every 3 s, for at most 180 s after the focus"
    - "Each focus writes one info line with the title count, the number changed and the appIds seen uninstalling; follow-ups write one only when something changed"
    - "A new focus takes over from a waiting run at once and always runs or inherits a pass; quitting ends a wait at once and waits for nothing"
    - "A pass that read the disk before a GameLib poll or Move wrote the same title does not overwrite what they wrote"
  artifacts:
    - path: "src-tauri/crates/gamelib-app/src/install_follow_up.rs"
      provides: "The follow-up schedule and its log lines, over a port, with no clock and no thread"
      contains: "pub fn run_focus"
    - path: "src-tauri/src/steam_reconcile.rs"
      provides: "The wait, the takeover by a newer focus, and the production pass that reports what it saw"
      contains: "run_focus"
    - path: "src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs"
      provides: "The flag report and the overtaken-pass rule, over real manifests"
    - path: ".planning/todos/completed/2026-12-22-install-badge-only-reconciles-on-window-focus.md"
      provides: "The closed todo with the owed live check"
      contains: "## Resolution"
  key_links:
    - from: "src-tauri/src/main.rs"
      to: "src-tauri/src/steam_reconcile.rs"
      via: "thread::spawn(steam_reconcile::on_window_focused), unchanged (a TypeScript source gate pins the text)"
      pattern: "steam_reconcile::on_window_focused"
    - from: "src-tauri/src/steam_reconcile.rs"
      to: "src-tauri/crates/gamelib-app/src/install_follow_up.rs"
      via: "on_window_focused calls run_focus with a port whose wait watches a child of the shutdown token"
      pattern: "run_focus"
    - from: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs"
      to: "src-tauri/src/steam_reconcile.rs"
      via: "ReconcileReply.uninstalling and ReconcileReply.upserts feed PassSeen"
      pattern: "uninstalling"
---

<objective>
A Steam game uninstalled in Steam loses its installed badge in GameLib by itself, without a second window focus.

Purpose: the install-state reconcile runs only when the window gains focus. In the 98.5 live gate that pass ran 6 s before Steam
finished removing WazHack, so it still read the title as installed, and nothing looked again until the next focus 76 s later.
Output: a bounded series of follow-up passes after each focus, a log line that says what each focus pass saw, a report of Steam's
uninstalling flag from the diff, one rule that keeps the extra passes from overwriting GameLib's own polls and Move, and the closed todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-22-install-badge-only-reconciles-on-window-focus.md
@src-tauri/src/steam_reconcile.rs
@src-tauri/crates/gamelib-app/src/install_reconcile.rs

Read `Skill("gamelib-conventions")`, section "The Rust shutdown contract", before Task 1.

## What is known and what is not

- Steam's own log shows WazHack (264160) at `Update Required,Fully Installed,Files Missing,Uninstalling` from 06:39:11 to 06:39:43. As
  bits that is 2 + 4 + 32 + 2048 = 2086. The focus was at 06:39:37.
- NOT proven: that Steam writes bit 2048 to the manifest on disk. That log shows memory. So the fix must work with the flag never on disk,
  and the flag only makes it faster. Never write that the flag is on disk as a fact, in code comments or in the todo.
- A successful pass logs nothing today, so the cause above is inferred.

## Decisions

1. The schedule lives in `gamelib-app` as a loop over a port, like `oauth_capture::run`: the crate has no clock and no thread, so it tests
   without sleeps and without building the shell. The shell owns the wait.
2. Fixed follow-ups at 5, 15, 30 and 60 s after the focus. While the flag is seen: 3 s after the previous pass, never later than 180 s
   after the focus.
3. A title being uninstalled keeps its installed badge until its manifest stops saying fully installed. Unchanged.
4. `refresh_install_state`, `InstallReconcilePort` and the `install_reconcile` goldens are not changed. The new line is logged outside them.

## Why extra passes are safe (checked in the code)

- A follow-up does exactly what a focus does today, so it creates no state a focus could not. GameLib's own uninstall poll still sends its
  `done` status and notice when a pass cleared the badge first (`uninstall_absent` does not depend on the badge). Apps with an install poll
  are already skipped by the 32-bit check.
- One real hazard: a pass reads the disk, then writes. If a poll or the Move's own reconcile writes the same title in between, the older
  reading overwrites the newer one. This exists today but more passes make it likelier. Task 3 closes it.
- Accepted: a half-written `libraryfolders.vdf` or manifest reads as "not installed" (as today). The next follow-up corrects it, which today
  only another focus does.

<interfaces>
New in `src-tauri/crates/gamelib-app/src/install_follow_up.rs` (Task 2 adds the `uninstalling` member and its rules):

```rust
pub struct PassSeen { pub titles: usize, pub changed: usize, pub uninstalling: Vec<String>, pub complete: bool }
pub enum Wait { Due, Over }                      // Over: a newer focus took over, or exit has begun
pub trait FocusPort {
    fn since_focus(&self) -> Duration;           // since the focus that started this run
    fn wait_until(&self, after_focus: Duration) -> Wait;
    fn pass(&self) -> Option<PassSeen>;          // None: another pass was running, exit began, or it failed (already logged)
    fn log(&self, message: &str);
}
pub fn run_focus(port: &impl FocusPort);
```

Existing, used as they are:

```rust
gamelib_core::shutdown::Shutdown::{token() -> CancellationToken, register(&'static str) -> Registrant, held() -> Vec<&'static str>}
gamelib_launch::CancellationToken                // the re-export the shell already uses; do not add tokio-util to the shell
Owner::{runtime_handle(), reconcile(ReconcileInput), snapshot(), get(app_id), replace_entries(Vec<Json>, PersistClass)}
gamelib_steamsvc::refresh::reconcile_inputs(kind, &RefreshRoots, &[String], FnOnce() -> Vec<String>, is_mac) -> Vec<ReconcileInput>
gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams}   // used by steamlib tests/resume_marker.rs `real_roots`
gamelib_steampoll::runtime::handle()             // the runtime shell tests open an Owner on (safety_dispatch.rs, near line 592)
```
</interfaces>

<worktree_prep>
`gamelib-app`, `gamelib-steamlib` and `gamelib-steamsvc` need no preparation. The shell crate does not compile in a fresh worktree: its build
script needs files that are not in git. From the checkout root, once:

1. `pnpm install --frozen-lockfile`
2. `pnpm exec vite build 2>&1 | tail -5`
3. `pnpm build:sidecar-sea 2>&1 | tail -5`. If it fails, an executable `#!/bin/sh` / `exit 0` file at
   `src-tauri/binaries/gamelib-sidecar-<host triple>` is enough for `cargo test`. Skip this step if `src-tauri/tauri.conf.json` no longer has
   `externalBin`.
4. `mkdir -p build/bin/x64/win32`, then a one-line placeholder for each of `build/bin/x64/win32/EpicGamesLauncher.exe` and
   `build/bin/x64/win32/GalaxyCommunication.exe` that does not exist (the last two quick tasks needed this).

All of it is git-ignored. If the build names another missing file, add it the same way and say so in the SUMMARY.
</worktree_prep>

## For the executor

- Every Cargo command sets this task's own `CARGO_TARGET_DIR`. The repo's `src-tauri/target` is over 100 GB and `GameLib-gate-target` belongs
  to another gate: use neither. The first shell build takes minutes, so use the long timeout. Delete the folder when done.
- Only `.rs` and `.planning/` files are written. `npx prettier --file-info` gives `"inferredParser": null` for `.rs` and `"ignored": true` for
  `.planning/`, so no task carries a prettier check. `cargo fmt --check` is the formatter check.
- `gamelib-app` and `gamelib-steamlib` declare Rust 1.77.2: no let-chains and no newer std methods.
- No package is added and `src-tauri/Cargo.lock` does not change. `src-tauri/src/main.rs` is not edited.
- One commit per task, staging only the files the task names. Do not commit this plan, the SUMMARY or STATE. No push.
- Do not start Steam, GameLib or an uninstall. The live check is the operator's.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One focus is followed by bounded passes, so a later removal flips the badge by itself</name>
  <files>src-tauri/crates/gamelib-app/src/install_follow_up.rs, src-tauri/crates/gamelib-app/src/lib.rs, src-tauri/src/steam_reconcile.rs</files>
  <precondition>For the shell half: the worktree prep has run (`build/renderer/index.html`, `build/locales` and `build/bin/x64/win32/GalaxyCommunication.exe` exist). The `gamelib-app` half needs nothing.</precondition>
  <read_first>
    `src-tauri/src/steam_reconcile.rs` in full; `src-tauri/src/move_native.rs` lines 290 to 325 (a child of the shutdown token waited on from a
    plain thread); `src-tauri/crates/gamelib-app/src/lib.rs` lines 1 to 60; `src-tauri/src/safety_dispatch.rs` lines 484 to 502 and 588 to 612
    (an Owner in a shell test); `src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs` lines 380 to 435 (a real library with one manifest).
  </read_first>
  <behavior>
    In `install_follow_up.rs`, over a fake port with its own clock and a simulated manifest (no sleep, no thread):
    - The manifest goes 6 s after the focus: passes run at 0, 5, 15, 30 and 60 s, the one at 15 s reports the change, and no new focus is
      needed. Then the run ends.
    - A pass that took 12 s is followed by the 15 s one, not by the missed 5 s one.
    - A first pass that did not run (`None`) is still followed by the whole schedule.
    - A wait that answers `Over` ends the run: no further pass and no further line.
    - A library with no titles gets one pass, no line and no follow-ups.
    - The first pass logs one line; a follow-up that changed nothing logs none; one that changed something logs one.
    In `steam_reconcile.rs`:
    - End to end over a real Owner and a real manifest in a `FakeHome`: the focus pass leaves the entry installed; the injected wait deletes the
      manifest file; the next pass leaves the entry not installed and pushes `pushGameToLibrary` for it once. During every wait
      `shutdown.held()` is empty; during every pass it holds `steam-focus-reconcile`.
    - On a paused clock (`#[tokio::test(start_paused = true)]`): a wait nobody interrupts comes due after exactly its time; one whose shutdown
      token is cancelled answers `Over` with no time passed.
    - Taking over cancels the earlier run's token, so its wait answers `Over` with no time passed, and leaves the shutdown token alone.
    The three existing tests keep passing unchanged.
  </behavior>
  <action>
    `gamelib-app`: add `install_follow_up` with the types in the interfaces block, without `uninstalling` for now (Task 2 adds it), register the
    module in `lib.rs` and add its one line to the crate's module list. `run_focus` makes the first pass at once, then repeats: take the first
    fixed offset later than `since_focus()`, `wait_until` it, make a pass. It ends when no offset is left or a wait answers `Over`. Log text:
    the first pass writes `Steam: focus reconcile: N titles, N changed`; a follow-up writes `Steam: focus reconcile +S s: N titles, N changed`,
    where S is the whole seconds since the focus when that pass began. A pass that is not `complete` adds ` (incomplete)`. Module doc: what it
    fixes, why it does not rest on Steam's flag, and that the crate still has no clock, thread or timer.

    Shell: split the owner's part of `ProdPorts::reconcile` into a function over an Owner, its `RefreshRoots` and the in-flight list that returns
    the flipped appIds and a `PassSeen`: `titles` is the number of ids handed to `reconcile_inputs`, `changed` the sum of `upserts` over the
    calls, `complete` true only when every call was complete and none was skipped. `ProdPorts` keeps the last `PassSeen` in a `RefCell`, so
    `InstallReconcilePort` does not change. `refresh_install_state_in_process` keeps its signature (the Move calls it) and logs no new line.

    `focus_with` returns `Option` of what its closure returns, `None` when the pass did not run. `on_window_focused` stays a plain function with
    no arguments. It first takes over: under a mutex holding the current run's token it stores a new child of the shutdown token and cancels
    the one it replaces. Then it calls `run_focus` with a port whose pass goes through `focus_with` and whose wait is one `select!`, biased to
    the token, between that token and a sleep to the focus time plus the offset, driven by `tauri::async_runtime::block_on` on this plain
    thread. The pass and the wait are injectable for the tests. The registrant stays inside `focus_with`, so a waiting run holds none.
    A focus that finds a pass running skips its own first pass as today but still gets the follow-ups, so it is never lost.

    Rewrite the module header where it says that a dropped focus waits for the next one and that there is no timer: say what waits, what ends
    it, that no registrant is held while waiting, and that nothing starts at boot except what the first focus starts.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-app --lib --test golden_install_reconcile 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell steam_reconcile 2>&1 | grep -E "^running|^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'test "$(grep -cE "#\[(tokio::)?test" src-tauri/src/steam_reconcile.rs)" -ge 7' # [HEAD=3 EXPECT>=7 @2f9e4e7020]</automated>
    <automated>bash -c 'test "$(grep -v "//" src-tauri/src/steam_reconcile.rs | grep -c "run_focus")" -ge 2' # [HEAD=0 EXPECT>=2 @2f9e4e7020]</automated>
  </verify>
  <done>With the uninstalling flag nowhere in the code, a manifest that goes after the focus pass flips the badge within the next follow-up. The
  wait ends at once on a new focus or on exit and holds no registrant. The `install_reconcile` goldens pass unedited. One commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The pass reports Steam's uninstalling flag, logs it, and rechecks every 3 s while it is there</name>
  <files>src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs, src-tauri/crates/gamelib-app/src/install_follow_up.rs, src-tauri/src/steam_reconcile.rs, src-tauri/src/steamsvc_dispatch.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs</files>
  <read_first>
    `reconcile.rs`: `ReconcileReply`, `SourceRead`, `SteampollFs::read_source`, `struct Maps`, the target loop of `reconcile_with`, `read_maps`,
    and the `maps` helper of its unit tests. `tests/common/mod.rs`: `Fixture`, `Timeline`, `game`, `parse_text`. The two `ReconcileReply`
    literals in `steamsvc_dispatch.rs` (near 255 and 1426) and the one in `golden_refresh.rs` (near 597).
  </read_first>
  <behavior>
    In `tests/focus_diff.rs`, a focus pass over real manifests in a temporary library:
    - StateFlags 2086, entry installed: the reply names the appId in `uninstalling`, `upserts` is empty, the entry stays installed and `rev`
      does not move.
    - StateFlags 4: `uninstalling` is empty.
    - A manifest with the flag for an app the library does not hold is not named.
    - The manifest then deleted: the next pass changes one entry and `uninstalling` is empty.
    In `install_follow_up.rs`:
    - Flag present until the manifest goes at 37 s: passes run every 3 s and the one at 39 s reports the change; after it only the 60 s
      fixed pass is left.
    - Flag that never clears: the last pass is no later than 180 s after the focus and the run ends.
    - A pass that did not run (`None`) keeps the set seen before it, one that was not `complete` only adds to it, and a complete one replaces it.
    - Ten rechecks that see the same flag and change nothing write no line; the first sight of a flag, a change of the set and a changed entry
      each write one.
  </behavior>
  <action>
    `reconcile.rs`: add `uninstalling`, a set of decimal appIds, to `SourceRead`. `read_source` fills it for every record with
    `STATE_UNINSTALLING`, before and apart from the fully-installed test, so `installed` and `incomplete` stay exactly as they are. `Maps` holds
    the union over the roots read. `ReconcileReply` gets `uninstalling: Vec<String>`: the titles this pass looked at whose manifest carries the
    flag, in library order, each as its decimal key and never as the stored `app_name`, so the value is safe to log. It is a report only:
    `decide` and every write stay as they are. State in the doc comment that whether Steam writes the bit to disk is not proven. Add the
    member, empty, to the three literals outside the crate; do not touch any golden file.

    `install_follow_up.rs`: add `uninstalling` to `PassSeen`. While the last known set is not empty and 3 s from now is within 180 s of the
    focus, that is the next pass; otherwise the next fixed offset. Every line ends with `, uninstalling: ` and either `none` or the appIds joined
    with `, ` (before ` (incomplete)` when that applies). A follow-up writes its line when it changed an entry or when its set differs from the
    last one written.

    `steam_reconcile.rs`: join `uninstalling` over the calls into `PassSeen`. `reconcile_inputs` puts each title in one call only, so nothing
    needs deduplicating.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --lib --test focus_diff --test golden_reconcile --test resume_marker --test boot_bounds 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-app --lib install_follow_up 2>&1 | grep -E "^running|^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamsvc --test golden_refresh --test services 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'test "$(grep -c "pub uninstalling: " src-tauri/crates/gamelib-steamlib/src/reconcile.rs)" = "2"' # [HEAD=0 EXPECT==2 @2f9e4e7020]</automated>
  </verify>
  <done>The focus line names the appIds seen uninstalling. If the flag is on disk the badge follows the removal within about 3 s; if it is not,
  Task 1's schedule still flips it. A flag that never clears stops being rechecked at 180 s. No golden file changed. One commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: A pass never overwrites what a poll or the Move wrote while it read the disk; close the todo</name>
  <files>src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs, .planning/todos/pending/2026-12-22-install-badge-only-reconciles-on-window-focus.md, .planning/todos/completed/2026-12-22-install-badge-only-reconciles-on-window-focus.md</files>
  <read_first>
    `reconcile.rs`: from `let entries = self.snapshot().games;` to the end of the target loop, and `uninstall_observe_with`. `owner.rs`:
    `edit_existing_when`. `.planning/todos/completed/2026-12-18-deliberate-quick-quit-reads-as-a-failed-start.md` for how a closed todo reads.
  </read_first>
  <behavior>
    In `tests/focus_diff.rs`, with a scripted `ReconcileFs` that holds an owner clone and writes through it while the native root is being read:
    - The uninstall poll clears the title during the read (`uninstall_observe_with` on a manifest that is absent) and the read still answers
      "installed": the entry stays not installed and `upserts` is empty. This fails before the change.
    - The title gets a new install path during the read (`replace_entries`, as a finished Move leaves it) and the read still answers the old path:
      the new path stays. This fails before the change.
    - Only the title text changes during the read: the entry is still corrected from the disk.
    - The next pass, with an up-to-date read, corrects the entry as usual.
  </behavior>
  <action>
    `reconcile.rs`: the pass already takes its list of entries before it reads the roots and then ignores the entries it took. Use them: inside the
    edit, before the verdict is applied, leave the entry alone when its `is_installed` or its `install` is no longer what the list holds.
    Something else wrote it after this pass began, so it knows more than this reading; a later pass decides. Compare those two members only, so
    a changed playtime or artwork does not hold a badge back. Say so in one short comment and in the module header.

    Then run the checks below over all touched crates and fix what they find.

    Close the todo: `git mv` it from `pending/` to `completed/`, leave its frontmatter and problem text, and append
    `## Resolution (2026-12-24, quick 261224-fey)` with these parts, in plain words:
    - Cause: inferred from Steam's log and the focus times, not observed.
    - What changed: the follow-ups at 5, 15, 30 and 60 s, the 3 s recheck while the flag is seen (limit 180 s), the log line, the overtaken-pass rule.
    - Limits: with the flag not on disk, a removal that ends more than 60 s after the last focus still needs a new focus; with it on disk the
      limit is 180 s. The badge says installed until Steam removes the manifest.
    - **Not proven live**, with this check for a person:
      1. Restart `pnpm tauri:dev`. Pick an installed Steam game of several GB, so the removal takes long enough.
      2. Start the uninstall in Steam. While Steam is still removing it, click into GameLib once. Do not click away or back.
      3. The installed badge should go by itself: within seconds, or at the latest at the next of the 5, 15, 30 and 60 s checks after Steam finishes.
      4. Read the lines containing `focus reconcile` in the log (macOS: `~/Library/Logs/GameLib/gamelib.log`). If the line written while Steam was removing the game shows its appId after
         `uninstalling:`, Steam does write the flag to disk. If it says `none`, it does not, and the timed checks did the work. Note which it was.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib -p gamelib-app --no-fail-fast 2>&1 | grep -E "FAILED|panicked|^error|[1-9][0-9]* failed" | tail -30; test "${PIPESTATUS[0]}" = "0"'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell -- steam_reconcile move_native steamsvc_dispatch shell_source shell_production cut_test_modules 2>&1 | grep -E "^running|^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-fey-target"; cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-app -p gamelib-steamlib -p gamelib-steamsvc -p gamelib-shell --all-targets -- -D warnings 2>&1 | grep -E "^(warning|error)|Finished|-->" | tail -20'</automated>
    <automated>bash -c 'cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-app -p gamelib-steamlib -p gamelib-steamsvc -p gamelib-shell -- --check | tail -20; test "${PIPESTATUS[0]}" = "0"'</automated>
    <automated>bash -c 'set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/tauriShellSource.test.ts 2>&1 | grep -E "●|✕|^Tests:|^Test Suites:" | tail -20'</automated>
    <automated>bash -c 'test ! -e .planning/todos/pending/2026-12-22-install-badge-only-reconciles-on-window-focus.md && test "$(grep -c "^## Resolution" .planning/todos/completed/2026-12-22-install-badge-only-reconciles-on-window-focus.md)" = "1"' # [HEAD=error:2 EXPECT==1 @2f9e4e7020]</automated>
    <automated>bash -c 'python3 .planning/todos/todo-frontmatter-gate.py > /dev/null && git diff --quiet "$(git merge-base main HEAD)" -- src-tauri/Cargo.lock src-tauri/src/main.rs src-tauri/crates/gamelib-app/tests/fixtures src-tauri/crates/gamelib-steamlib/tests/fixtures src-tauri/crates/gamelib-steamsvc/tests/fixtures'</automated>
    <human-check>The live check written into the todo (steps 1 to 4), by the operator after the merge. It does not hold up this plan.</human-check>
  </verify>
  <done>Both overtaken-pass tests fail without the change and pass with it. The steamlib and app crates pass in full, with the shell's reconcile,
  Move and source-gate tests, clippy and the formatter. No golden, `main.rs` or lockfile change. The todo is in `completed/` and says it is not
  proven live. Two commits: the code, then the todo.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's files -> GameLib | Manifests and the library list are written by another program, possibly mid-write or left in a stuck state |
| Focus thread -> exit path | A thread that waits up to 180 s must not hold up a quit |
| Reconcile -> library owner | Several writers (polls, Move, Refresh, passes) change one entry |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fey-01 | Denial of service | flag stuck in a manifest | medium | mitigate | Rechecks stop 180 s after the focus; one run at a time, a new focus replaces it (Tasks 1 and 2 tests) |
| T-fey-02 | Denial of service | exit waits for a sleeping run | medium | mitigate | The wait watches a child of the shutdown token and holds no registrant; tested with `held()` and a paused clock (Task 1) |
| T-fey-03 | Tampering | an older disk reading overwrites a poll's or the Move's write | medium | mitigate | The edit is skipped when the install state changed since the pass began (Task 3) |
| T-fey-04 | Information disclosure / log injection | the new log line | low | mitigate | Fixed words, counts and decimal appIds parsed from the manifest key; never a path, a title or the stored `app_name` (Task 2) |
| T-fey-05 | Tampering | half-written `libraryfolders.vdf` or manifest read as "not installed" | low | accept | As today; the next follow-up corrects it, where today only another focus did |
| T-fey-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is added; `src-tauri/Cargo.lock` must be unchanged (Task 3); `pnpm install --frozen-lockfile` only |
</threat_model>

<verification>
Automated: Task 3 runs the two crates in full, the shell's reconcile, Move and source-gate tests, the TypeScript gate that pins the focus
handler, clippy with `-D warnings`, the formatter and the todo gate.

Not covered here: a real uninstall in Steam, whether Steam writes the flag to disk, and Windows and Linux (CI runs the suites there).
</verification>

<success_criteria>
- A title whose manifest goes after the focus pass is shown as not installed without another focus, with or without the flag on disk.
- The first line after a focus says how many titles were looked at, how many changed and which appIds were uninstalling.
- A new focus or a quit ends a waiting run at once, and a quit waits for nothing new.
- All existing goldens pass unedited.
- The todo is closed with its limits and the owed live check.
</success_criteria>

<output>
Create `.planning/quick/261224-fey-steam-install-badge-updates-after-an-uni/261224-fey-SUMMARY.md` when done. State what was not tested, and that
`graphify update .` is left for the main checkout after the merge (a worktree has no graph).
</output>
