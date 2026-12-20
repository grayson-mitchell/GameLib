---
phase: quick-261220-kcm
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json
autonomous: true
requirements: [todo-2026-12-05-steam-direct-launch-spawn-that-never-started-sends-done]

must_haves:
  truths:
    - "A Mac-native launch without Steam whose spawn fails (DirectGames::start answers Err) sends no gameStatusUpdate frame and no app-runtime bus event from direct.rs. Only the direct-launch-failed notice is pushed, and the launch answers false (DirectLaunchOutcome::NotStarted)"
    - "A spawn that started is unchanged: playing when it starts, done when it ends, the needs-Steam notice on an early exit"
    - "The refusals before the spawn (binary outside the install folder, binary missing) are unchanged: they already sent no frame, and the failed spawn now matches them"
    - "The golden case dl--launch-spawn-error-failed-notice records the new behaviour: its launch step's emits holds only the steamRequestNotice frame (seq 1) and its bus is empty. Everything else in the case is the recording"
    - "direct_launch/deltas.json has a dl--launch-spawn-error-failed-notice entry naming 261220-kcm and the todo, and the existing delta test still passes"
    - "The whole direct_launch golden family passes (compared 43 floor 43), and so does the rest of the gamelib-steamlaunch suite"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlaunch/src/direct.rs"
      provides: "launch_mac_native_without_steam: the Err arm of host.games.start logs and answers false with no status send; the doc comment says a spawn that never started sends no status frame"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json"
      provides: "the amended recording: notice only, empty bus"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json"
      provides: "the delta record for the amended case"
      contains: "dl--launch-spawn-error-failed-notice"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/direct.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/direct.rs"
      via: "launch_mac_native_without_steam answering false -> launch_without_steam pushing NOTICE_FAILED and answering NotStarted (the notice is the only thing a failed spawn emits)"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/play.rs"
      to: "src-tauri/crates/gamelib-launch/src/funnel/run.rs"
      via: "Play's NotStarted -> Ran::Done(false) -> the funnel's own terminal done after the launch hook answers (the funnel, not direct.rs, closes the launching status)"
---

<objective>
Stop the Mac-native "launch without Steam" from sending a `done` status frame (with no `playing` before it) when
the game's spawn never started. After the fix a failed spawn emits only the `direct-launch-failed` notice, as the
todo asks. Then amend the golden case that recorded the old behaviour and record why in `deltas.json`.

Purpose: the TS sent this `done`, and the 90.2 port kept it as quirk 10 under the "file it, never fix it in
the port" rule (D-18), which the user has since said was a mistake. The frame says a game session ended when none
began. On a Play it duplicates the funnel's own `done`. On the refused-restart notice's one-shot it is the only
status frame, for a launch that never showed `launching`.

Output: a three-file change in `gamelib-steamlaunch` (one Rust arm plus doc comment, one golden case, one delta
entry), with the crate suite green.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-05-steam-direct-launch-spawn-that-never-started-sends-done.md

This item runs in its own git worktree. Every path in this plan is repo-relative: run each command from the
worktree root. Do not set CARGO_TARGET_DIR. Stage files by explicit path only, never `git add -A`.

Verified on main at 62c442264e (the problem still exists):

- `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` `launch_mac_native_without_steam` (around lines 1241-1382).
  `host.games.start(ctx, run, on_exit)` is matched at about line 1365. Its `Err(e)` arm (about 1375-1380) drops
  the `announced` gate guard, logs `direct launch of appId {app_id} failed: {e}`, calls `send_status` with
  `"done"`, and answers `false`. The function's doc comment (about 1231-1236) ends "(`done` is still sent for a
  failed spawn)". Its two earlier refusals (binary outside the install folder, binary missing) answer `false`
  with no frame. `launch_without_steam` (about 1428-1433) then pushes `NOTICE_FAILED` (`direct-launch-failed`)
  and answers `DirectLaunchOutcome::NotStarted`.
- A failed spawn never calls `on_exit`. `FunnelDirectGames::start` (about 1572-1578) returns the `Err` and drops
  the callback, so no later frame comes either.
- Why removing the frame cannot leave the UI stuck at `launching`:
  - On a Play, `gamelib-launch` `funnel/run.rs` sends `launching` before the Steam launch hook (about lines 490
    and 714). After the hook answers, it always sends its own terminal `done` (about line 927; the only early
    return, about 810, is the quit-kill branch, which sends `done` first).
  - `GamePage`'s play latch is also released by the launch IPC's `finally`
    (`src/frontend/screens/Game/GamePage/index.tsx` about line 852).
  - The refused-restart notice's one-shot (`SteamEngineLaunchNotice` about line 879,
    `window.api.steamLaunchWithoutSteamOnce`) is fire-and-forget and sets no status.
- The golden case `tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json` records, in
  `steps[0]`: `emits` = [the `gameStatusUpdate` frame `{appName 900500, runner steam, status done}`, then the
  `steamRequestNotice` frame `{appId 900500, title "Oracle Game 900500", kind direct-launch-failed, seq 1}`].
  `bus` = [the matching `gameStatusUpdate` done event]. It is the only fixture in the crate with a spawn error
  (`grep -rl '"spawn": "error"'` over `tests/fixtures` finds just this one).
- The recorder was deleted in 90.2-25. Amended recordings since then edit the case JSON by hand and add a
  `deltas.json` entry naming the plan and the todo. 90.4-04 did this in c2eb020c03 (case
  `dl--host-unsupported-linux`), and 90.2-34 did it for the early-exit cases. The test
  `the_documented_bridge_hand_off_deltas_are_exactly_those_this_replay_treats_differently`
  (`tests/golden_direct_launch.rs` about lines 492-531) filters `deltas.json` on one plan id and requires exactly
  the two `DELTAS` cases to match it. The new entry's text must therefore name no plan id except 261220-kcm (and
  the todo slug). Read that filter (about line 500) before writing the entry.
- Phase 98's worktree (`.claude/worktrees/phase-98`) changes only `gamelib-steamlaunch/src/prod.rs` in this
  crate, so none of the three files this plan edits overlap with it. No merge risk.
- Sibling items 261220-kck (`stop.rs`) and 261220-kcl (`watch.rs`) touch none of these three files.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A failed spawn sends only the notice, proved through the golden replay</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json, src-tauri/crates/gamelib-steamlaunch/src/direct.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs lines 1231-1434 (the launch and its caller)
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs lines 489-531 (the delta-key filter) and 620-642 (the family test and its GOLDEN_CASE filter)
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json (the whole case; it is short)
  </read_first>
  <behavior>
    - The replay of dl--launch-spawn-error-failed-notice answers false. Its spawns entry, its run record (cwd, track steam-direct/900500, no timeout, resolveOn exit), its anon-pics terminals, its rust reads (ACF, notice seq) and its created verdict file are all the recording's.
    - Its emits are exactly one steamRequestNotice frame: appId 900500, title "Oracle Game 900500", kind direct-launch-failed, seq 1. Its bus is empty.
    - Every other direct_launch case is unchanged, including the started-then-exited cases that send playing then done.
  </behavior>
  <action>
RED: amend the recording first.

1. In `dl--launch-spawn-error-failed-notice.json`, `steps[0].emits`: delete the first element (the
   `gameStatusUpdate` frame whose status is done). Leave the `steamRequestNotice` element exactly as recorded.
   Set `steps[0].bus` to an empty array, spelled `"bus": []` as the 37 other cases in this family spell it.
   Change nothing else in the file: seed, input, result, rust, spawns, kills, files and atMs stay byte for byte.
   Keep the file's existing 2-space indentation. The file is prettier-ignored, so match the neighbouring cases'
   layout by hand.
2. In `deltas.json`, add a comma after the last entry (`dl--launch-bridge-handoff`). Then append a new entry
   keyed `dl--launch-spawn-error-failed-notice` with this text: "261220-kcm (todo
   2026-12-05-steam-direct-launch-spawn-that-never-started-sends-done). A spawn that never started now sends no
   status frame, only the direct-launch-failed notice: the launch step's emits keep the notice alone and its bus
   is empty. The recorded TypeScript sent done, with no playing before it, then the notice (90.2-03 quirk 10,
   kept by 90.2-27 under D-18). The answer, the run, the spawn, the reads and the cache are the recorded ones."
   This text deliberately names no other plan id. The delta test from read_first filters on one, and the text
   must not match that filter.
3. Run the RED command and confirm it fails: `cd src-tauri && GOLDEN_CASE=dl--launch-spawn-error-failed-notice
   cargo test -p gamelib-steamlaunch --test golden_direct_launch 2>&1 | grep -E "^test result|FAILED|panicked|emits|bus" | tail -20`.
   Expect `every_direct_launch_case_does_what_the_typescript_did` to fail on the emits/bus comparison for this
   case (the Rust still sends done). The other three tests in the file must still pass. If the delta test fails,
   the step 2 text matched its filter: reword it.
4. Commit RED: `test(quick-261220-kcm): record that a spawn that never started sends only the notice`, staging
   the two fixture files by path.

GREEN: the one Rust change.

5. In `direct.rs` `launch_mac_native_without_steam`, in the `Err(e)` arm of the `host.games.start` match: delete
   the status send that sends done. Keep `drop(announced)`, the `log::warn!` line and the `false` answer as they
   are. Do not touch the `Ok` arm, the exit callback, the two refusals above, or `send_status` itself; the
   started path still uses it.
6. Update the doc comment above `launch_mac_native_without_steam`. Replace "(`done` is still sent for a failed
   spawn)" with wording that says a launch that never started (a refusal or a failed spawn) sends no status
   frame; its caller pushes the `direct-launch-failed` notice, and on a Play the funnel's own terminal `done`
   closes the `launching` status. Also update the `NotStarted` variant's doc (about line 1115) to say no status
   frame is sent. Keep both comments to the file's existing style: plain prose, no TS-parity hedging.
7. Re-run the RED command. It must pass. Then run the whole file (the verify command below).
8. Commit GREEN: `fix(quick-261220-kcm): a Steam direct launch whose spawn never started sends no done frame`,
   staging `direct.rs` by path.

Fixes the todo's quirk outright rather than preserving it, per the user's later ruling that the "keep TS quirks"
rule (D-18) was a mistake.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch --test golden_direct_launch 2>&1 | grep -E "^test result|FAILED|panicked|golden direct_launch" | tail -20 && cd .. && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/direct.rs | grep -c 'send_status(ctx, app_id, "done")')" = 0 && test "$(grep -v '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/direct.rs | grep -c 'send_status(ctx, app_id, "playing")')" = 1 && test "$(grep -c '"status": "done"' src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json)" = 0 && test "$(grep -c '"kind": "direct-launch-failed"' src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json)" = 1 && test "$(grep -c '"dl--launch-spawn-error-failed-notice"' src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json)" = 1 && python3 -I -c "import json,sys; json.load(open(sys.argv[1])); json.load(open(sys.argv[2]))" src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json  # cargo [HEAD="test result: ok. 4 passed; 0 failed" + "golden direct_launch: compared 43 floor 43", derived statically (4 #[test] fns in golden_direct_launch.rs, MANIFEST count 43), not run at plan time: the shared gate target dir failed to build gamelib-engine on a stale gamelib_i18n artifact (LiveCatalog exists at HEAD), which the worktree's own target dir does not share. EXPECT the same after GREEN; at the RED step "FAILED. 3 passed; 1 failed"]; done-send [HEAD=1 EXPECT=0]; playing-send [HEAD=1 EXPECT=1]; fixture done [HEAD=2 EXPECT=0]; fixture notice [HEAD=1 EXPECT=1]; delta key [HEAD=0 EXPECT=1]. Prettier omitted: direct.rs has no prettier parser (--file-info inferredParser null) and both JSON fixtures are prettier-ignored (--file-info ignored true).</automated>
  </verify>
  <done>The four tests in golden_direct_launch.rs pass and report "golden direct_launch: compared 43 floor 43". The
  amended case holds the notice alone with an empty bus. deltas.json parses and has the new entry. direct.rs has no
  done send in the failed-spawn arm, and the started path's playing send is still there. RED and GREEN are separate
  commits.</done>
</task>

<task type="auto">
  <name>Task 2: The rest of the crate stays green, formatted and lint-clean</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/direct.rs</files>
  <read_first>
    - none beyond Task 1's files; this task only runs the crate gates and fixes what they flag inside the three files above
  </read_first>
  <action>
Run the crate-wide gates with `run_in_background` and wait for the notification; the suite takes minutes. Two
suites are most likely to notice a changed status sequence: `launch_handoff.rs`, whose `statuses()` assertions
cover started launches, and `golden_launch.rs`, which scripts the direct outcome. Neither should change, because
neither drives a real failed spawn through `direct.rs`. If any test outside `golden_direct_launch.rs` fails, read
only that test (re-run it alone, unfiltered) before changing anything. Fix the cause inside the three files of this
plan. Do not edit other fixtures or tests to fit. If the cause lies outside these files, stop and report it in the
SUMMARY instead.
`cargo fmt` may reflow the Err arm once its line is gone. If it does, apply `cargo fmt -p gamelib-steamlaunch`.
Commit any change as `style(quick-261220-kcm): ...`, staging `direct.rs` by path.

Do not run `graphify update .` in this worktree: graphify-out is gitignored and lives in the main checkout. The
coordinator runs it after the merge.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40 && cargo fmt -p gamelib-steamlaunch --check && cargo clippy -p gamelib-steamlaunch --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | tail -20  # EXPECT every "test result" line ok with 0 failed and no FAILED/panicked lines; fmt prints nothing; clippy ends "Finished" with no error/warning lines. Prettier omitted: the only path is a .rs file with no prettier parser.</automated>
  </verify>
  <done>Every gamelib-steamlaunch test target reports ok with 0 failed. `cargo fmt --check` is clean. Clippy with
  `-D warnings` finishes with no warning. No file outside the three in files_modified is changed or staged.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Rust backend -> renderer | gameStatusUpdate frames and steamRequestNotice frames cross the IPC to the frontend |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220-kcm-01 | Denial of service | GamePage / library status after a failed direct spawn | low | mitigate | The dropped frame cannot strand the UI at `launching`: on a Play the funnel's terminal `done` (funnel/run.rs, after the hook answers) still closes it, and the play latch is released by the launch IPC's `finally`. Task 2's full-crate suite keeps the started path's playing -> done sequence pinned (launch_handoff.rs `statuses()` assertions). |
| T-261220-kcm-02 | Information disclosure | the direct-launch-failed notice | low | accept | Unchanged: the notice is a closed kind with the library title and a seq. No free text, spawn error or path is added to any frame. The spawn error stays in the log line only. |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-steamlaunch --test golden_direct_launch` passes, compared 43 floor 43.
- The full `gamelib-steamlaunch` suite, `cargo fmt --check` and clippy `-D warnings` are clean.
- `git diff --stat` against the item's base shows exactly the three files in files_modified.
</verification>

<success_criteria>
A launch without Steam whose game process fails to spawn shows the user the direct-launch-failed notice and sends
no status frame from direct.rs. A launch that started still goes playing -> done. The amended golden case and its
delta entry record the change, and the crate is green.
</success_criteria>

## Decision for user

None needed. The todo fixes the behaviour: no status frame, only the notice. For the record, on a Play the
library status still leaves `launching` because the launch funnel sends its own `done` after the Steam hook
answers false. The notice's one-shot "Launch without Steam" never set a status, so it now sends none.

<output>
Create `.planning/quick/261220-kcm-steam-direct-launch-sends-done-with-no-playing-when-the-spaw/261220-kcm-SUMMARY.md`
when done. Name the RED, GREEN and any style commit hashes. Note that the coordinator should run `graphify update .`
on main after the merge.
</output>
