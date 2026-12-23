---
phase: quick-261224-eqy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-proc/src/probe.rs
  - src-tauri/crates/gamelib-proc/src/opened_app.rs
  - src-tauri/crates/gamelib-proc/src/lib.rs
  - src-tauri/crates/gamelib-launch/src/game/registry.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/tests/stub_game.rs
  - src-tauri/crates/gamelib-sideload/src/launch/system_app.rs
  - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
  - src-tauri/crates/gamelib-sideload/src/launch/steps.rs
  - src-tauri/crates/gamelib-sideload/tests/common/mod.rs
  - src-tauri/crates/gamelib-sideload/tests/golden_launch.rs
  - src-tauri/crates/gamelib-sideload/tests/fixtures/golden/launch/deltas.json
  - src-tauri/crates/gamelib-launch/src/game/record.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/funnel/session.rs
  - src-tauri/crates/gamelib-launch/tests/readopt.rs
  - src-tauri/src/launch_dispatch.rs
  - .planning/todos/pending/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md
  - .planning/todos/completed/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md
autonomous: true
requirements:
  - TODO-2026-12-22-sideloaded-apple-system-app-ends-with-sigkill

estimate:
  tokens: 85000
  raw_tokens: 85000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A sideloaded Mac game whose program is inside an .app under /System is started with /usr/bin/open and is not killed at launch"
    - "GameLib shows that game as playing until the app itself has closed"
    - "Stop, and the quit's 'end the running games', close the app itself, also after GameLib was restarted while the app ran"
    - "A copy of the app that was already open before the launch is never ended by Stop"
    - "When macOS cannot start the app, the launch answers launched: false; an app that ran and closed answers launched: true"
    - "Every other sideloaded game launches as today: every recorded launch golden passes with no recording edited"
  artifacts:
    - path: src-tauri/crates/gamelib-proc/src/opened_app.rs
      provides: "end_opened_app: finds the app macOS started for one opener, by bundle and start stamp, and ends it"
    - path: src-tauri/crates/gamelib-sideload/src/launch/system_app.rs
      provides: "system_app_bundle (the pure rule) and the open command line"
    - path: src-tauri/crates/gamelib-launch/src/game/registry.rs
      provides: "GameEntry and AdoptedEntry kills that reach the opened app"
    - path: .planning/todos/completed/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md
      provides: "the closed todo, with the live check recorded as owed"
  key_links:
    - from: src-tauri/crates/gamelib-sideload/src/launch/mod.rs
      to: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      via: "LaunchSteps::run_game passes the bundle to call_runner_opening_app"
    - from: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      to: src-tauri/crates/gamelib-launch/src/game/registry.rs
      via: "execute_game registers the run with the bundle (register_game_opening)"
    - from: src-tauri/crates/gamelib-launch/src/game/registry.rs
      to: src-tauri/crates/gamelib-proc/src/opened_app.rs
      via: "GameEntry::kill and AdoptedEntry::kill call end_opened_app after the opener's own tree was ended"
    - from: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      to: src-tauri/crates/gamelib-launch/src/game/record.rs
      via: "LaunchRecord.opened_app is handed to register_adopted"
---

<objective>
Start a sideloaded Apple system app (Chess) through macOS instead of running its program file, so macOS no longer kills it at
launch, keep it tracked until it closes, and make Stop close the app itself.

Purpose: macOS puts a launch constraint on its own apps: one that another app execs directly gets SIGKILL. The operator decided on
2026-12-24 that such a game starts with `/usr/bin/open -W -n -a <bundle> --args ...` and stays tracked. Every other sideloaded Mac
game launches exactly as today. Rejected, so do not build them: `open` for every `.app`, and declining with a message.

Output: the rule and the `open` command in `gamelib-sideload`, the kill that reaches an app GameLib is not the parent of in
`gamelib-proc` and `gamelib-launch`, tests that start no real app, and the closed todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md

Load `Skill("gamelib-conventions")` and read "The Rust shutdown contract" before touching a spawn or a kill.

## Measured on this Mac (macOS 27.2, 2026-12-24)

With Chess, by the operator's session, and with a throwaway windowless app bundle, while this plan was written:

- `open` puts the app under launchd: parent pid 1, and the app is the leader of its own process group (pgid equals pid). It is
  not a descendant of `open`, so no group kill and no parent-chain walk from `open` finds it.
- **SIGTERM to `open` leaves the app running.** SIGTERM to the app ends it in under a second, and `open -W` then exits 0.
- `open` exits 0 however the app ended (exit code 3 and SIGKILL both gave 0). `open` on a missing bundle exits 1. So a non-zero
  exit means the app did not start, and 0 says nothing about how it ended.
- The app inherits `open`'s environment (a variable set only on `open` arrived in the app; `man open` says so too). `--env` is not
  needed, and would put the values on a command line.
- The app's own stdout does not come back through `open`.
- When `open` was ended 20 ms after it started, the app still appeared, about 20 ms later. When it was ended after 5 ms, no app came.
- `proc_pidpath` gives the resolved path of a system app's program (`/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder`,
  and `/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/...` for Safari), equal to its `realpath`.
- A copy of an Apple binary (`/bin/sleep`, `/bin/sh`) at another path is itself killed with SIGKILL. **Tests must copy one of our own
  test binaries into a fake bundle, never an Apple one.**

## The design

**The rule** (pure, `system_app.rs`). Take the program that would really run, after `targetExe` and the alternative executable have
replaced the stored one, and resolve it (`canonicalize`). It is a system app when the resolved path is under `/System` by path
component, is not under `/System/Volumes/Data` (the writable volume, where a user's own apps live), and has an `.app` folder at or above
it. The bundle is the innermost such folder. A stored path that is the `.app` folder itself works the same way.

**Stop belongs in the registry, not in the sideload `stop`.** Every way GameLib ends a tracked run goes through
`TrackedRegistry::kill` in `gamelib-launch/src/game/registry.rs`:

| who | path | goes through the sideload `stop`? |
|---|---|---|
| Stop in the UI | `game_control_native.rs` `kill` -> `sideload_stop` -> `kill_tracked` | yes |
| quit, "end the running games" | `quit_native.rs` -> `launch_tracked_kill_all` -> `kill_all` | **no** |
| app update | the same quit read | **no** |
| `launch_runner_abort`, stream kill | `abort_game`, `kill_stream` | **no** |
| a run re-adopted after a restart | `AdoptedEntry::kill` | either |

So the run's registry entry remembers the bundle, and its kill ends the app. That also settles which program Stop must look for: the
entry holds what was really launched, not `install.executable`. The sideload `stop` keeps its code.

**Which process is ours.** The first process, by start stamp, that runs from inside the bundle and started after this run's tracked
leader (`open`, or the wrapper around it) did. A copy the player already had open started earlier, so it is never matched. A second
copy started later is not the first, so it is not matched either. No snapshot before the launch is needed, and the same rule works
for a re-adopted run, whose leader stamp is in its record.

**Order of a kill.** The leader's tree first (`kill_tree`, as today), then the app, both while the run's handle lock is held, so the
run cannot report the game as over before the app is gone. The leader goes first because `open` can still be about to start the app;
with `open` gone, one short bounded look (500 ms) catches an app that arrives late. When the leader's kill answers `Gone`, nothing more
is signalled: `open -W` returned because the app had closed.

**Ending the app** reuses `kill_tree::kill_game_tree(pid, stamp, grace)`: the app leads its own group, the stamp is proved again before
the signal, and it already follows descendants into other groups (Chess's `sjeng.ChessEngine`). No new signal code.

**The run.** `open` is an ordinary `SpawnClass::Game` child through `call_runner`, so the playing status, play time, the log and the
launch record work unchanged. The environment stays on `open`, which hands it on. Wrapper commands wrap `open` (the existing shift does
that), so they still run for as long as the app does; one log line says they do not act inside the app. The permission check and both
permission changes are skipped, because `/System` is read-only.

## Interfaces the tasks build on

- `gamelib_proc::probe`: `is_alive(pid)`, `start_time(pid) -> Option<u64>` (microseconds on macOS), `pgid_of(pid)`. The macOS `imp`
  module's `group_pids` shows the `proc_listpids` pattern to share. `libc::proc_pidpath` and `libc::PROC_PIDPATHINFO_MAXSIZE` exist in
  the locked libc 0.2.186; the "all pids" selector of `<sys/proc_info.h>` is 1 and libc does not export it.
- `gamelib_proc::kill_tree`: `kill_game_tree(pid, stamp, grace) -> KillOutcome`, `terminate_stamped_pids(&[StampedPid], grace, &dyn
  Fn() -> bool)`; `gamelib_proc::diag::diag(&str)` writes one line to `gamelib.log` in the app.
- `registry.rs`: `register_game(ids, started_at, cancel, handle)`, `register_adopted(ids, started_at, proof)` (one caller,
  `readopt.rs`), `KILL_GRACE` (1.5 s). `end.rs` treats a busy handle lock as "still running".
- `call_runner.rs`: `call_runner(ctx, args, host, sink)`, the private `Run` struct and `Run::execute_game`.
- `steps.rs`: `trait LaunchSteps`; its implementors are `GamelibLaunchSteps` and `ScriptedSteps` in `tests/common/mod.rs`.

## For the executor

- Run everything from the checkout root. Every Cargo command sets its own `CARGO_TARGET_DIR`, private to this task, because the shared
  one is over 100 GB and gives stale binaries across worktrees. The first build takes minutes: use the long timeout. Delete that folder
  when you are done.
- Never start Chess, `open`, or any installed app from a test or by hand. The operator does the live check.
- Only `.rs`, `.planning/` and `tests/fixtures/` files are written. `npx prettier --file-info` gives no parser for `.rs` and
  `"ignored": true` for the other two, so no task carries a prettier check. `cargo fmt --check` is the formatter check.
- No package is added and `src-tauri/Cargo.lock` does not change.
- Write the comments in the style of the file around them: what holds and why, plain sentences.
- Commit after each task. Do not commit this plan, the SUMMARY or STATE. Never `git add -A`: stage the files named in the task.
- Out of scope: the Balrum gap (`98.5-GATE-FINDINGS.md` section 1). Do not change how other games' trees are ended.

Task 3 compiles the shell crate's tests. In a fresh worktree its build script needs files that are not in git. Stubs are enough for a
compile (CI does the same for the sidecar). This block only creates what is missing; I have not compiled the shell with these stubs, so
if the build names another missing file, add it the same way:

```bash
mkdir -p build/renderer build/locales/en build/bin/x64/win32 src-tauri/binaries
for f in build/renderer/index.html build/locales/en/stub.json build/changelog.json build/bin/legendary.LICENSE \
  build/bin/x64/win32/EpicGamesLauncher.exe build/bin/x64/win32/GalaxyCommunication.exe \
  "src-tauri/binaries/gamelib-sidecar-$(rustc -vV | sed -n 's/^host: //p')"; do
  [ -e "$f" ] || { printf '{}\n' > "$f"; chmod 755 "$f"; }
done
```
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A run whose app macOS started is ended as a whole: runner call, registry, app process</name>
  <files>src-tauri/crates/gamelib-proc/src/probe.rs, src-tauri/crates/gamelib-proc/src/opened_app.rs, src-tauri/crates/gamelib-proc/src/lib.rs, src-tauri/crates/gamelib-launch/src/game/registry.rs, src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/tests/stub_game.rs</files>
  <read_first>
    `gamelib-proc/src/probe.rs` lines 1 to 45 and the macOS `imp` module (about 214 to 300); `gamelib-proc/src/kill_tree.rs` 72 to 185 and
    `kill_game_tree` (about 875); `gamelib-launch/src/game/registry.rs` 1 to 320 and `kill` (about 500 to 570);
    `call_runner.rs`: `struct Run`, `execute_game`, `call_runner`; `tests/stub_game.rs` 1 to 100, `game_call`, and 780 to 960 (the
    escaper tests are the pattern to follow).
  </read_first>
  <behavior>
    Unit tests, every OS (in `opened_app.rs`):
    - The choice is the smallest start stamp that is later than the opener's; an equal or earlier stamp is never chosen; an empty list
      gives none.
    - A bundle path that is relative, or whose last component does not end in `.app`, is refused before anything is read.
    Unit test, macOS only (in `probe.rs`): the listing for the folder of the running test binary holds this process's own pid, and the
    listing for an empty temporary folder is empty.
    Real processes, macOS only (in `tests/stub_game.rs`, names contain `opened_app`). The stand-in for `open` is `/bin/sleep 60` run
    through `call_runner_opening_app`. The app is a copy of the stub binary at `<home>/Fake.app/Contents/MacOS/Fake`, run with `idle`, which
    the TEST starts in a process group of its own, so it does not descend from the run:
    - `kill_tracked` for the run ends the leader and the app started after it; a copy of the app started BEFORE the run stays alive,
      and so does the same stub run from outside the bundle; the runner call answers `abort: true`, and not before the app is gone.
    - `kill_all` (the quit's Yes) does the same.
    - An app that appears about 50 ms after the kill began is ended too.
    - A run registered without a bundle ends as before: a process in the fake bundle is left alone.
  </behavior>
  <action>
    Implements the operator decision's second half: Stop must end the app itself.

    In `probe.rs` add `pids_running_inside(folder)`: the live pids whose program file lies strictly inside `folder`, compared by path
    component after resolving `folder`; empty off macOS and when `folder` cannot be resolved. On macOS list every pid with
    `proc_listpids` and read each program with `proc_pidpath`. Factor the buffer code out of the existing `group_pids` rather than copying
    it, and give each unsafe block a SAFETY note as the file does.

    Create `opened_app.rs` (declare it in `lib.rs` and re-export its function) with `end_opened_app(bundle, opener_stamp, grace) -> bool`.
    Module doc: why an app started by `/usr/bin/open` cannot be found through the opener, and the rule from "Which process is ours".
    Split the choice into a small pure function over (pid, stamp) pairs. Leave out this process and any pid whose stamp cannot be read.
    When nothing matches, look again every 20 ms for at most 500 ms (a named constant, with the measured reason), never past `grace`.
    End the match with `kill_tree::kill_game_tree` when the process leads its own group (`pgid_of(pid) == Some(pid)`), otherwise with
    `terminate_stamped_pids` for that one pid, giving it what is left of `grace`. Write one `diag` line either way, in fixed words with the
    pid only: ended, or nothing had started. Add no signal call of your own.

    In `registry.rs` give `GameEntry` an `opened_app: Option<PathBuf>`. Keep `register_game` as it is for its callers and let it delegate to a
    new `register_game_opening` that also takes the bundle. In `GameEntry::kill`, when the handle's kill answers `Killed` and the entry has
    both a bundle and a leader stamp, call `end_opened_app` with the rest of the grace, still under the handle lock and before the
    observer is told. A `Gone` or `NotOurs` answer signals nothing more. Say in the module doc why this lives here: the quit and the abort
    never reach a store's own stop.

    In `call_runner.rs` add `call_runner_opening_app(ctx, args, host, sink, app_bundle)` beside `call_runner`; both go through one private body
    that carries the optional bundle into `Run` and, for the game class, into `register_game_opening`. Do not put the bundle in
    `RunnerCallArgs`: that struct is decoded from a frame, and a frame must not be able to name an app for GameLib to end. Say so in the
    function's doc.

    In the tests, plant the fake bundle inside `FakeHome`, start children with `home.apply`, put every pid in `Strays` at once, and reap the
    children the test itself started. Start the "already open" copy first, so a slow first run of a fresh binary cannot upset the timing
    of the late one.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-proc --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test stub_game --test golden_runner --test runner_real 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; test "$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game opened_app 2>&1 | grep -cE "^test .*opened_app.* ok$")" -ge 4' # [HEAD=0 EXPECT>=4 @44fc51bddc]</automated>
  </verify>
  <done>On macOS a run started through `call_runner_opening_app` and killed through the registry leaves neither its leader nor the app
    it stands for, a copy that was open before it is untouched, and every existing test of the two crates passes. Committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Chess starts from GameLib, shows as playing and closes on Stop</name>
  <files>src-tauri/crates/gamelib-sideload/src/launch/system_app.rs, src-tauri/crates/gamelib-sideload/src/launch/mod.rs, src-tauri/crates/gamelib-sideload/src/launch/steps.rs, src-tauri/crates/gamelib-sideload/tests/common/mod.rs, src-tauri/crates/gamelib-sideload/tests/golden_launch.rs, src-tauri/crates/gamelib-sideload/tests/fixtures/golden/launch/deltas.json</files>
  <read_first>
    `launch/mod.rs`: the module doc, `run_ended_line`, `launch_inner` (the native arm) and `stop`; `launch/steps.rs`: `trait LaunchSteps`
    around `program_missing` and `run_game`, and their production versions; `tests/common/mod.rs`: `StepRecords`, `call_value`,
    `ScriptedSteps::{program_missing, run_game}`; `tests/golden_launch.rs` 276 to 460 and 625 to 660.
  </read_first>
  <behavior>
    Rule (unit tests in `system_app.rs`, by name only, no file read, every OS):
    - `/System/Applications/Chess.app/Contents/MacOS/Chess` and `/System/Applications/Chess.app` both give `/System/Applications/Chess.app`.
    - Safari's cryptex path from the measured list gives its `Safari.app`; a helper app nested in another app gives the inner one.
    - None for: `/Applications/Foo.app/Contents/MacOS/Foo`, `/Systems/Foo.app/x`, `/Users/a/System/Foo.app/x`,
      `/System/Volumes/Data/Applications/Foo.app/Contents/MacOS/Foo`, a program under `/System` with no `.app` above it, a relative path.
    Launch (in `golden_launch.rs`, names contain `system_app`, edited copies of `native-mac-file--darwin`, nothing is started):
    - The runner call is `/usr/bin/open` with `-W -n -a /System/Applications/Chess.app`, the scripted step is handed that bundle, the track
      key, spawn class and environment are what they are today, and no permission change is recorded.
    - With launch arguments, `--args` and then each argument follow the bundle, in today's order; with none there is no `--args`.
    - With wrappers, the first wrapper is the program and `/usr/bin/open` with its arguments follows the rest; the wrapper line is in both logs.
    - `Process exited with code 1` answers `launched: false` with "Error launching game: the run did not start" in both logs, and no line
      says the game exited with a code.
    - `Process terminated with signal SIGTERM` answers `launched: true` with the fixed lost-track line; an abort and a clean run answer true.
    - The program the rule sees is the one that would run: a system `targetExe` over an ordinary stored executable is opened.
    - The same resolved path in a Linux case is run directly, as today.
    Every recorded golden replays with the step handed no bundle.
  </behavior>
  <action>
    Implements the operator decision's first half: only a native game on macOS whose program is inside an `.app` under `/System` starts
    through `/usr/bin/open -W -n -a <bundle> --args ...`.

    Create `launch/system_app.rs` with the pure `system_app_bundle(resolved program) -> Option<PathBuf>`, the absolute path of `open` as a
    constant (never searched on PATH), the function that builds its arguments, and the three fixed log lines: macOS starts this app itself
    and GameLib follows it until it closes; the wrapper commands run around `open`, not inside the app; GameLib stopped following the app
    because `open` was ended by a signal. None names a path or an argument.

    Add `real_path(&self, path) -> Option<PathBuf>` to `LaunchSteps`: production canonicalizes; the scripted one keeps the path it was
    asked about in `StepRecords` and answers `spec.realPath` of the case when it has one, otherwise the production answer. Give `run_game` a third argument, the optional bundle: production calls
    `call_runner_opening_app` when it is there and `call_runner` when it is not; the scripted one records it in a new field of `StepRecords`,
    outside `call_value`, so the golden comparison is unchanged.

    In `launch_inner`, once `native` is known, work out the bundle for a native game on `Platform::Mac`, and only then ask for the real path.
    When there is one: log the first line at Info to the general log and the game's log, skip the executable check and both permission
    changes, and before the wrapper shift replace the arguments with `open`'s and the program with `open`. Leave the environment where it is.
    Log the wrapper line as a warning to both logs when wrappers are set. After the run, an abort still answers true; a non-zero exit is
    a run that did not start (the existing `RUN_FAILED_LINE` arm); a signal answers true with the lost-track line. Every other game keeps
    `run_ended_line` exactly as it is.

    Do not change `stop`'s code. Extend its doc with one sentence: the run's registry entry knows the app that was opened, so the tracked
    kill ends it, whatever `install.executable` says.

    Add a paragraph to the module doc and the entry `sideload-launch-opens-a-system-app-through-macos` to `deltas.json` (why macOS kills it,
    what is run instead, how the exit is read, what the log lacks), and add the name to the `known` list in
    `the_launch_deltas_are_named_and_change_only_their_case`. Edit no recording.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-sideload --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; test "$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-sideload --test golden_launch system_app 2>&1 | grep -cE "^test .*system_app.* ok$")" -ge 7' # [HEAD=0 EXPECT>=7 @44fc51bddc]</automated>
    <automated>bash -c 'test "$(grep -c "\"sideload-launch-opens-a-system-app-through-macos\"" src-tauri/crates/gamelib-sideload/tests/fixtures/golden/launch/deltas.json)" = "1"' # [HEAD=0 EXPECT==1 @44fc51bddc]</automated>
    <automated>bash -c 'changed="$(git diff --name-only "$(git merge-base main HEAD)" -- src-tauri/crates/gamelib-sideload/tests/fixtures)" || exit 1; test "$changed" = "src-tauri/crates/gamelib-sideload/tests/fixtures/golden/launch/deltas.json"'</automated>
  </verify>
  <done>A native Mac game that resolves into an `.app` under `/System` is run through `open` with its bundle handed to the run, its result is
    read by `open`'s rules, and every other launch and every recorded golden is unchanged. Committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Stop still closes the app after GameLib was restarted; close the todo</name>
  <files>src-tauri/crates/gamelib-launch/src/game/record.rs, src-tauri/crates/gamelib-launch/src/game/readopt.rs, src-tauri/crates/gamelib-launch/src/game/registry.rs, src-tauri/crates/gamelib-launch/src/funnel/session.rs, src-tauri/crates/gamelib-launch/tests/readopt.rs, src-tauri/src/launch_dispatch.rs, .planning/todos/pending/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md, .planning/todos/completed/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md</files>
  <read_first>
    `record.rs`: the module doc's version paragraph, `LaunchRecord`, `record_game_spawn`; `readopt.rs`: `adopt`; `registry.rs`: `AdoptedEntry`,
    `register_adopted`; `tests/readopt.rs`: `sample`, `running_record`, `spawn_idle_game`, `a_good_record_reads_back_exactly`,
    `a_stop_of_an_adopted_game_ends_it_through_its_proof`. The remaining `LaunchRecord` literals are in the tests of `record.rs`,
    `funnel/session.rs` and `src-tauri/src/launch_dispatch.rs` (about line 1603).
  </read_first>
  <behavior>
    In `tests/readopt.rs`, names contain `opened_app`:
    - A record with an opened app reads back with the same path; a record without one has no such key in its JSON.
    - macOS only, real processes: a record for an idle game whose `opened_app` is a fake bundle is adopted; `kill_tracked` ends the leader and
      the app copy that started after it, and leaves alone the copy that started before it.
  </behavior>
  <action>
    GameLib can close or crash while the app runs: `open` outlives it and the next start adopts the run from its launch record. Without this
    task a Stop then ends only `open`, the app stays open and GameLib says it stopped.

    Add `opened_app: Option<PathBuf>` to `LaunchRecord`, defaulted when absent and left out of the JSON when there is none, filled from the
    entry in `record_game_spawn`. Do not raise `RECORD_VERSION`: every record without an app stays byte for byte what it was, and there is
    no older release to protect. Say that beside the field. Add `opened_app: None` to the literals named above.

    Give `AdoptedEntry` the same field, passed by `register_adopted` from `adopt`. In its `kill`, after `kill_adopted_tree` answers `Killed`, call
    `end_opened_app` with the proof's leader stamp and the rest of the grace, still under the gate and before the observer. The record is only a
    claim, as its module doc says; `end_opened_app` proves the process by where its program is and when it started, and refuses a path that is
    not an absolute `.app`.

    Then move the todo with `git mv` from `pending/` to `completed/` and append `## Resolution (2026-12-24): fixed in code, live check owed`. In
    plain words: what a Play and a Stop of such an app do now; that the live check (the list at the end of this plan) is still owed and that
    a failure reopens the todo; and the limits: the app's own output is not in the game's log; GameLib cannot tell a crash of the app from a
    normal close; wrapper commands act on `open` only, and a wrapper that itself fails reads as an app that did not start; a helper program
    inside a system app's bundle opens that app, not the helper; a system app with no window of its own was not tried. Leave every other
    file in `.planning/` alone.
  </action>
  <verify>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-proc -p gamelib-launch -p gamelib-sideload --no-fail-fast 2>&1 | grep -E "FAILED|panicked|^error|[1-9][0-9]* failed" | tail -30; test "${PIPESTATUS[0]}" = "0"'</automated>
    <automated>bash -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; test "$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt opened_app 2>&1 | grep -cE "^test .*opened_app.* ok$")" -ge 2' # [HEAD=0 EXPECT>=2 @44fc51bddc]</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo test --manifest-path src-tauri/Cargo.toml --bin gamelib-shell launch_dispatch 2>&1 | grep -E "^running|^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-261224-eqy-target"; cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-proc -p gamelib-launch -p gamelib-sideload --all-targets -- -D warnings 2>&1 | grep -E "^(warning|error)|Finished|-->" | tail -20'</automated>
    <automated>bash -c 'cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-proc -p gamelib-launch -p gamelib-sideload -- --check | tail -20; test "${PIPESTATUS[0]}" = "0" && rustfmt --check --edition 2021 src-tauri/src/launch_dispatch.rs'</automated>
    <automated>bash -c 'test ! -e .planning/todos/pending/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md && test "$(grep -c "^## Resolution" .planning/todos/completed/2026-12-22-sideloaded-apple-system-app-ends-with-sigkill.md)" = "1"' # [HEAD=error:2 EXPECT==1 @44fc51bddc]</automated>
    <automated>bash -c 'python3 .planning/todos/todo-frontmatter-gate.py > /dev/null && git diff --quiet "$(git merge-base main HEAD)" -- src-tauri/Cargo.lock'</automated>
  </verify>
  <done>A run adopted after a restart is stopped together with its app, the three crates and the shell's launch tests pass, clippy and
    rustfmt are clean, and the todo is in `completed/` with the live check recorded as owed. Committed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| library entry, launch options and arguments -> `/usr/bin/open` | paths and arguments the player or a link chose become a command line |
| process table -> kill | a process GameLib did not start as its child is chosen and signalled |
| launch record on disk -> kill | a file names an app to end after a restart |
| `launch_runner_call` frame -> run | a frame from outside the crate describes a run |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-eqy-01 | Denial of service | `end_opened_app` | high | mitigate | Only a process running from inside the bundle that started after this run's leader, and only the first; the start stamp is proved again by `kill_game_tree` before the signal; pids 0, 1 and GameLib's own are never signalled. Tested with a copy that was open before the run |
| T-eqy-02 | Tampering | arguments of `open` | medium | mitigate | The bundle is a resolved absolute path, so it cannot read as an option; the game's arguments come only after `--args`, which `open` does not interpret; no shell is involved |
| T-eqy-03 | Elevation of privilege | which `open` runs | medium | mitigate | The constant `/usr/bin/open`, never a PATH search |
| T-eqy-04 | Tampering | a frame that names an app to end | medium | mitigate | The bundle is a Rust argument of `call_runner_opening_app`, not a field of the decoded `RunnerCallArgs` |
| T-eqy-05 | Tampering | `openedApp` in a launch record | medium | mitigate | The record stays 0600 and owner-checked; the path only narrows the search, and the process must also be in that bundle and younger than the proved leader; anything but an absolute `.app` is refused |
| T-eqy-06 | Spoofing | a link or `/System/Volumes/Data` path that poses as a system app | low | mitigate | The rule reads the resolved path by component and excludes the writable volume; the worst case is that macOS starts the app itself |
| T-eqy-07 | Information disclosure | new log lines | low | mitigate | Fixed words, with a pid at most; variables stay in the environment, not on a command line |
| T-eqy-08 | Denial of service | a kill that outlasts the quit | low | mitigate | One grace is shared by the leader and the app, and the late look is at most 500 ms inside it |
| T-eqy-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is added; `src-tauri/Cargo.lock` must be unchanged (checked in Task 3) |
</threat_model>

<verification>
Automated: the three crates in full, the shell's `launch_dispatch` tests, clippy with `-D warnings`, rustfmt, and the todo gate (Task 3).
No test starts Chess, `open` or any installed app.

Live check, done by the operator after the executor has finished. It does not block this plan; the SUMMARY lists it as owed. Start a
fresh dev build with `pnpm tauri:dev` first.

1. Play the sideloaded Chess. It opens and stays open, and GameLib shows it as playing.
2. Close Chess with Cmd-Q. GameLib shows it as no longer playing, with no error message.
3. Play it again and press Stop in GameLib. Chess closes within about a second.
4. Open Chess from the Finder, then Play it from GameLib (a second Chess opens) and press Stop. Only GameLib's copy closes.
5. Play it, close GameLib and choose to end the running games. Chess closes.
6. Play it, close GameLib and leave the game running. Start GameLib again: Chess shows as playing, and Stop closes it.
7. Play one ordinary sideloaded Mac game. It starts and stops as before.
</verification>

<success_criteria>
- Chess launched from GameLib is not killed, is tracked until it closes, and closes on Stop, on a quit that ends games, and on a Stop after a
  restart.
- A launch macOS refuses answers `launched: false`.
- No recorded golden is edited and no other game's launch changes.
- The todo is closed with the live check recorded as owed.
</success_criteria>

<output>
Create `.planning/quick/261224-eqy-start-a-sideloaded-apple-system-app-ches/261224-eqy-SUMMARY.md` when done. List the seven live checks as owed.
</output>
