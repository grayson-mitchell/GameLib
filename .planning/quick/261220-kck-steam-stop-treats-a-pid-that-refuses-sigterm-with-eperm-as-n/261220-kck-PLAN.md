---
phase: quick-261220-kck
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ports.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json
  - src/backend/storeManagers/steam/session/launchReplies.ts
  - src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts
  - src/common/types/steam.ts
  - src/frontend/state/SteamRequestNotice.ts
  - src/frontend/state/__tests__/SteamRequestNotice.test.ts
  - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
  - src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx
  - public/locales/en/gamelib.json
autonomous: true
requirements: [todo-2026-12-05-steam-stop-eperm-sigterm-counts-as-no-process]

must_haves:
  truths:
    - "A Steam stop whose every listed pid refuses SIGTERM, and whose refused pids are still alive with their start stamps, answers {kind: not-permitted, folder, pids} instead of no-process"
    - "A pid whose SIGTERM was refused but which is gone (or carries another stamp) when the stop re-reads its stamp still answers no-process"
    - "A stop where at least one pid took SIGTERM keeps its recorded outcome (stop--posix-eperm-term-logged-and-skipped replays unchanged)"
    - "The after-bridge phase of a not-permitted stop pushes exactly one steamRequestNotice of kind stop-not-permitted carrying the game's library title and a notice seq"
    - "A not-permitted stop sends the done frame only when the launch watch had shown Playing, as every other non-stopped outcome does"
    - "The TS shim parses the not-permitted answer, so SteamGame.stop() does not throw on it"
    - "The renderer shows '<game> is still running. GameLib isn't allowed to stop it, so quit it from the game itself.' for that notice"
    - "The recording stop--posix-eperm-term-only-pid-no-process.json and MANIFEST.json are untouched; stop/deltas.json records the difference"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
      provides: "StopOutcome::NotPermitted, the stamp re-probe of refused pids, NOTICE_NOT_PERMITTED and its push from the after phase"
      contains: "not-permitted"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json"
      provides: "the documented delta for stop--posix-eperm-term-only-pid-no-process"
      contains: "261220-kck"
    - path: "src/backend/storeManagers/steam/session/launchReplies.ts"
      provides: "the strict stopOutcome schema admitting not-permitted"
      contains: "not-permitted"
    - path: "src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx"
      provides: "the request-slot body for stop-not-permitted"
      contains: "steam.stop.notPermitted"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
      to: "src/backend/storeManagers/steam/session/launchReplies.ts"
      via: "StopOutcome::to_json kind not-permitted with folder and pids, parsed by the strict stopOutcome discriminated union"
      pattern: "not-permitted"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
      to: "src/frontend/state/SteamRequestNotice.ts"
      via: "the steamRequestNotice frame's kind stop-not-permitted must be in the renderer's closed REQUEST_KINDS set or the notice is dropped"
      pattern: "stop-not-permitted"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/ops.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
      via: "the steamlaunch_stop op hands stop_native the direct host's notice seq (hosts.direct.notice_seq)"
      pattern: "hosts.direct.notice_seq"
    - from: "src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json"
      via: "DELTAS ids equal deltas.json keys, each reason naming its quick (the_documented_stop_deltas_are_exactly_those_this_replay_treats_differently)"
      pattern: "261220-kck"
---

<objective>
Fix the todo `2026-12-05-steam-stop-eperm-sigterm-counts-as-no-process`: a Steam Stop whose only running pid refuses
SIGTERM with EPERM logs the failure and answers `no-process`, so a game GameLib cannot signal reads as not running.
The todo's fix: answer a distinct `not-permitted` outcome the renderer can explain, and re-record the case.

Verified still present at HEAD `62c442264e`: in `stop.rs` `stop_inner`, a SIGTERM answered `Signalled::NotOurs` is only
logged, and an empty `termed` list returns `StopOutcome::NoProcess` (lines 292-301). `gamelib_proc`'s stamped signal
folds EPERM into `NotOurs` (`kill_tree.rs`, unix `signal`), and the golden world maps `termError: EPERM` to `NotOurs`.
`SteamGame.stop()` (steamRouter.ts) drops the after-bridge answer, so today nothing reaches the renderer at all.

"Re-record the case": stop recordings are never re-recorded (`steamLaunchStop.oracle.test.ts` was deleted in 90.2-25).
`stop/deltas.json` plus the `DELTAS` table and an `expected_case` derivation is how this replay records a deliberate
difference, as quicks 261205-u22 and 261205-dj5 did. This plan does it that way.

Purpose: Stop tells the truth when GameLib may not end a game, and the user is told why it is still running.
Output: the `not-permitted` outcome (Rust, wire, TS parser), its in-app notice (Rust push, renderer kind and copy),
and the documented golden delta.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-05-steam-stop-eperm-sigterm-counts-as-no-process.md
@src-tauri/crates/gamelib-steamlaunch/src/stop.rs
@src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs
@src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/stop--posix-eperm-term-only-pid-no-process.json
@src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json

Read only the named ranges of these, not the whole file:
- `src-tauri/crates/gamelib-steamlaunch/src/ports.rs` lines 389-405 (`Signalled`, `StampedKill`)
- `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` lines 82-92 (`STEAM_REQUEST_NOTICE`), 372-410 (`NoticeSeq`),
  1141-1153 (`push_notice`, the pattern to mirror; do NOT edit direct.rs, it is batch-mate 261220-kcm's file)
- `src-tauri/crates/gamelib-steamlaunch/src/ops.rs` lines 524-536 (the `Request::Stop` arm)
- `src-tauri/crates/gamelib-steamlaunch/src/ctx.rs` lines 6-14 (the host sharing table)
- `src-tauri/crates/gamelib-steamlaunch/tests/common/mod.rs` lines 142-160 (`GoldenStep`), 800-842 (owner and poll fakes)
- `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/stop--cascade-watch-shown-no-process-sends-done.json`
  (`seed.bridge.cascade`, step 0 `result.terminals`, `emits`, `bus`)
- `src/backend/storeManagers/steam/session/launchReplies.ts` lines 44-77
- `src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx` lines 57-95 and 750-865
- `public/locales/en/gamelib.json` lines 1280-1290 (`steam.status`, `steam.uninstall`)

Working copy: this batch runs one git worktree per item. Run every command from the worktree root, with repo-relative
paths and no `CARGO_TARGET_DIR`. The first cargo command in a fresh worktree is a cold build (about 6 minutes for this
crate's tests in quick 261205-u22): start long cargo runs with `run_in_background` or a 600000 ms timeout. Stage only
the paths in `files_modified`; never `git add -A`.

Merge notes (read-only checks made at plan time):
- Phase 98 (`.claude/worktrees/phase-98`) also edits `launchReplies.ts` (hunks at lines 1-8, 33-40, 90-125, 163-205,
  none in the Stop block at 44-77), `launchReplies.test.ts` (hunks at 62 and 191+, not the `parseStopAnswer` table at
  124-151), `src/common/types/steam.ts` (around line 378, not the `SteamRequestNoticePayload` union at 219-244) and
  `public/locales/en/gamelib.json` (around line 577, not `steam.*` at 991+). Keep these edits inside the named blocks.
- Phase 98 rewrites much of `src-tauri/src/steamlaunch_dispatch.rs`. This plan does not touch it: the notice seq is
  handed to `stop_native` as a parameter rather than added to `StopHost`, so none of the seven `StopHost` struct
  literals change (two of them are in batch-mate files `watch.rs` and `golden_launch_watch.rs` for 261220-kcl, one in
  `golden_direct_launch.rs` for 261220-kcm).
- `launch_handoff.rs` gets two one-line call changes. If 261220-kcl or 261220-kcm also declares it, the batch's file
  partition puts them in separate waves.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): the not-permitted answer, from the Rust stop to the TS reply parser</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/stop.rs, src-tauri/crates/gamelib-steamlaunch/src/ports.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json, src/backend/storeManagers/steam/session/launchReplies.ts, src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts</files>
  <behavior>
    - Replaying `stop--posix-eperm-term-only-pid-no-process` as its delta: outcome `{kind: "not-permitted", folder: <the recorded folder>, pids: [23175]}`; `probes` 1 (recorded 0, plus one stamp read per refused pid); the SIGTERM kill record, both log entries, the `kill-tracked` hand-off, `atMs` 0, empty emits and bus are the recorded ones.
    - Derived from that recording with pid 23175 seeded `alive: false` (SIGTERM refused, then gone by the stamp re-read): outcome is the recorded `no-process`, probes 1, nothing else changes.
    - `stop--posix-eperm-term-logged-and-skipped` (one pid refused, the other took SIGTERM) replays exactly as recorded: `stopped`, probes 1, the done frame. No re-read happens when anything was termed.
    - Every other recorded stop case replays as before; `golden stop: compared 35 floor 35`.
    - `parseStopAnswer` accepts `{outcome: {kind: 'not-permitted', folder: '/g', pids: [23175]}, doneSent: false}` unchanged, and rejects a not-permitted outcome with no `pids` and one with a negative pid.
  </behavior>
  <action>
RED first. In `golden_stop.rs`: add a `DELTAS` entry with id `stop--posix-eperm-term-only-pid-no-process` and quick
`261220-kck`, and an `expected_case` match arm for it that derives the expected step from the recording only, in the
style of the 261205-u22 arm: assert one step; assert the recorded outcome kind is `no-process`; collect the refused
pids from `result.signalErrors` entries whose `signal` is `SIGTERM` and assert there is at least one; assert
`step.emits` and `step.bus` are empty (no launch watch is seeded, so no done frame is owed); set the outcome to
`{kind: not-permitted, folder: <the recorded outcome's folder>, pids: <those pids as numbers>}`; set `probes` to the
recorded probes plus the number of refused pids. Add the matching key to `deltas.json` between the
`stop--posix-eperm-probe-counts-alive-then-kill-fails` and `stop--posix-grace-rescan-empty-no-kill` keys, keeping the
file's two-space indent and trailing newline, with a reason in the house style of the existing three: it opens
"Quick 261220-kck.", says the recorded TypeScript's SIGTERM to pid 23175 failed with EPERM, it logged that and answered
no-process, so a game GameLib could not signal read as not running; that only step 0's outcome and probes differ (the
outcome is not-permitted with the recorded folder and pids [23175], the pids taken from the recorded signalErrors
entries for SIGTERM and never by hand; probes are 1, not 0, for the one stamp read that confirms the refused pid is
still alive with its stamp); that the SIGTERM, the listing, the log lines and the hand-off are the recorded ones and no
done is owed; and that the case is never re-recorded, so this delta is its record. Add a named test
`stop__posix_eperm_term_only_pid_answers_not_permitted` that calls `one(...)` on the case, and a derived test
`a_refused_pid_gone_by_the_stamp_reread_answers_no_process` that loads the recording at `ORACLE_HOME`
(`at_oracle_home(&stop_case(..))`), sets `seed.bridge.world.procs["23175"].alive` to false, sets step 0's
`result.probes` to 1, leaves everything else as recorded, and asserts `replay_case` reports no problems. Extend the
module doc's "Cases replayed as documented deltas" paragraph with one sentence for the new case. Run the golden test
and see the two new tests fail on the outcome (`no-process` answered).

GREEN in `stop.rs`. Add `StopOutcome::NotPermitted { folder: String, pids: Vec<u32> }`, documented as: every pid the
scan found refused the close request (posix EPERM) and those listed are still alive with their start stamps, so the
game is running and GameLib may not stop it. `to_json` answers `{kind: "not-permitted", folder, pids}`. In
`stop_inner`'s posix branch, keep the existing SIGTERM call and its warn line exactly, and additionally collect each
target whose SIGTERM answered `Ok(Signalled::NotOurs)` into a refused list. Where `termed` is empty today, first
re-read each refused target with the existing `alive` helper (one stamp read, no signal): if any are alive with their
stamps, return `NotPermitted` with those pids in scan order; otherwise return `NoProcess` as now. Re-read only when
nothing was termed, so a stop that termed something keeps its recorded probe count and outcome (the mixed case stays
`stopped`, see Decision 1). The win32 branch is untouched: its close request is `taskkill`, which never answers
`NotOurs`, and a refused `TerminateProcess` already ends the stop as `failed`. Add no new signal call. In
`after_bridge`, give `NotPermitted` its own log detail (`not-permitted: pids [<list>] refused SIGTERM`, reusing
`list`); the done-frame rule is unchanged: a non-stopped outcome sends `done` only when the watch had shown Playing
(Decision 2). In the module doc, change "Two deliberate divergences" to three and add this one: a stop whose every pid
refused SIGTERM, with the refused pids still alive with their stamps, answers `not-permitted` where the TS answered
`no-process` (quick 261220-kck, `stop/deltas.json`); say the stamp re-read is what tells an OS refusal from a pid
recycled between the scan and the signal, because `gamelib_proc`'s stamped signal answers `NotOurs` for both.

In `ports.rs`, correct the `Signalled::NotOurs` doc so it says what production answers: alive with another start
stamp (a recycled pid), or the OS refused the signal (EPERM, access denied). Doc only.

TS: in `launchReplies.ts` add a `z.strictObject` member to the `stopOutcome` discriminated union with
`kind: z.literal('not-permitted')`, `folder: z.string()` and `pids` as an array of non-negative integers (the same
element schema `termed` uses). In `launchReplies.test.ts`, add to the `parseStopAnswer` table the accepted reply above
and two rejected ones: a not-permitted outcome without `pids` (doneSent false), and one with `pids: [-1]` (doneSent
true).

Commit RED (`test(quick-261220-kck): ...`) and GREEN (`fix(quick-261220-kck): ...`) separately.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --test golden_stop 2>&1 | grep -E "^test result|FAILED|panicked|golden stop:" | tail -20   # [HEAD="test result: ok. 7 passed" (7 #[test] fns counted in source) EXPECT="test result: ok. 9 passed; 0 failed" and "golden stop: compared 35 floor 35"]. RED run before stop.rs changes: the two new tests fail on the outcome</automated>
    <automated>python3 -I -c "import json;p='src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json';d=json.load(open(p));k='stop--posix-eperm-term-only-pid-no-process';assert len(d)==4,len(d);assert '261220-kck' in d[k];assert open(p).read().endswith('}\n')"   # [HEAD=3 keys, KeyError, exit 1 EXPECT exit 0]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/stop--posix-eperm-term-only-pid-no-process.json src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/MANIFEST.json   # [HEAD exit 0 EXPECT exit 0]: the recording and the manifest are untouched</automated>
    <automated>test "$(grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/stop.rs | grep -c '"not-permitted"')" -ge 1 && test "$(grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/stop.rs | grep -o 'ctx\.kill\.signal(' | wc -l | tr -d ' ')" = 2   # [HEAD not-permitted=0 EXPECT>=1; HEAD signal calls=2 EXPECT==2, no new signal]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts 2>&1 | grep -E "^(Tests|Test Suites):|✕|FAIL"   # [HEAD="Tests: 106 passed" EXPECT="Tests: 109 passed", 0 failed]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/session/launchReplies.ts src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts   # EXPECT exit 0. deltas.json is prettier-ignored (--file-info: ignored true, parser null) and the .rs files have no prettier parser (inferredParser null), so they are not passed here; cargo fmt below covers the Rust</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD exit 0 EXPECT exit 0]</automated>
    <automated>npx eslint src/backend/storeManagers/steam/session/launchReplies.ts src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts 2>&1 | tail -3   # [HEAD=no output, 0 problems EXPECT no output]</automated>
  </verify>
  <done>The delta case answers not-permitted with pids [23175] and 1 probe; the refused-then-gone derivation answers no-process; the mixed case and every other recording replay unchanged; deltas.json documents the case; the strict TS parser admits the new answer; RED and GREEN commits exist.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: the after phase pushes an in-app stop-not-permitted notice</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/stop.rs, src-tauri/crates/gamelib-steamlaunch/src/ops.rs, src-tauri/crates/gamelib-steamlaunch/src/ctx.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs, src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json</files>
  <behavior>
    - The delta case additionally makes one poll call `steampoll_next_notice_seq` (args `[]`, scripted reply 1) after its ACF read, and emits one `steamRequestNotice` frame whose one arg is `{appId: "900400", title: "", kind: "stop-not-permitted", seq: 1}`. Bus stays empty; no done frame (no watch).
    - Derived from the delta case with `seed.bridge.cascade` set to `{watch: {shown: true}}`: terminals gain `{name: "watch-cancel", args: {appId: "900400"}}` after `kill-tracked`; emits are the done frame then the notice; bus is the one done event.
    - No other stop case makes the seq call or emits a notice (`every_stop_case_does_what_the_typescript_did` still passes).
    - The two launch_handoff stops (stopped outcomes) still send one done and draw no seq.
  </behavior>
  <action>
RED first in `golden_stop.rs`: `replay_case` builds one `NoticeSeq::new()` (import it from
`gamelib_steamlaunch::direct`) and `drive` passes it to both `stop::stop_native` calls in the new parameter position
below. Extend the 261220-kck `expected_case` arm: assert `case.seed.library` is null (so the title is empty), then
append to step 0's `rust` one call with channel `steampoll_next_notice_seq`, args `[]`, reply `1`, and to its `emits`
one emit on `steamRequestNotice` whose args are a one-element array holding `{appId: <step input appId>, title: "",
kind: stop::NOTICE_NOT_PERMITTED, seq: 1}`. Build both through serde from `json!` values so the shapes are the
`common` types'. Add a derived test `a_not_permitted_stop_under_a_shown_watch_sends_done_then_the_notice`: take the
delta recording at `ORACLE_HOME`, set `seed.bridge.cascade` to `{watch: {shown: true}}`, run it through
`expected_case`, then push the `watch-cancel` terminal for appId 900400 onto `result.terminals`, put the done emit
before the notice emit and set the bus to the done event. Clone the done emit and bus event from step 0 of the
recording `stop--cascade-watch-shown-no-process-sends-done` (same appId 900400), asserting they say `done`, rather than
writing them by hand. Assert `replay_case` reports no problems. Extend the `deltas.json` reason for this case with one
sentence: the stop also takes one notice seq from the poll crate and sends one steamRequestNotice of kind
stop-not-permitted with the library title (empty here, no library is seeded), so the user is told the game is still
running. See the new tests fail (no seq call, no emit, then a compile error until the signature lands).

GREEN in `stop.rs`: add `pub const NOTICE_NOT_PERMITTED: &str = "stop-not-permitted";` documented as the closed notice
kind the renderer maps to `steam.stop.notPermitted`. Give `stop_native` a `notices: &NoticeSeq` parameter right after
`host`, documented as the direct host's notice seq (the one adoption shares), read only by the after phase; pass it to
`after_bridge`. In `after_bridge`, after the existing done-frame branch and before the final warn line, when the
outcome is `NotPermitted`, push the notice: the title is the owner entry's `title` string or empty (as
`direct::push_notice` reads it), the seq is `notices.next(ctx, app_id)`, and the frame is
`ctx.frontend.emit(STEAM_REQUEST_NOTICE, [{appId, title, kind: NOTICE_NOT_PERMITTED, seq}])`; then
`log::info!` that the stop-not-permitted notice was pushed for the appId (surface in-app). Use
`crate::direct::{NoticeSeq, STEAM_REQUEST_NOTICE}`. Do not call or edit `direct::push_notice`: it takes a whole
`DirectHost`, logs launch-without-Steam wording, and direct.rs is batch-mate 261220-kcm's file. The notice is
best-effort and never fails the stop (`NoticeSeq::next` never fails; `emit` returns nothing). Done frame and outcome are
unchanged by this task. Update the `StopHost` doc or `stop_native` doc so it says the notice seq is not a `StopHost`
field on purpose: it is the direct host's, handed in by the op.

`ops.rs`: the `Request::Stop` arm passes `&hosts.direct.notice_seq`. `ctx.rs`: in the module doc's host table, the
`DirectHost` row's "Shared with" becomes adoption and stop (the notice seq; stop's through the `steamlaunch_stop` op),
play. `launch_handoff.rs`: both `stop::stop_native` calls (the follow tests near lines 920 and 1044) pass
`&NoticeSeq::new()`; they end `stopped`, so they never draw a seq. No other caller exists (grep confirmed at plan time:
ops.rs, golden_stop.rs, launch_handoff.rs).

Then run the whole crate, clippy and fmt. If any other test fails, read the failure before touching code. Commit RED
and GREEN separately.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --test golden_stop 2>&1 | grep -E "^test result|FAILED|panicked|golden stop:" | tail -20   # [after Task 1 "9 passed" EXPECT="test result: ok. 10 passed; 0 failed" and "golden stop: compared 35 floor 35"]</automated>
    <automated>test "$(grep -o 'hosts\.direct\.notice_seq' src-tauri/crates/gamelib-steamlaunch/src/ops.rs | wc -l | tr -d ' ')" = 1 && test "$(grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/stop.rs | grep -o 'stop-not-permitted' | wc -l | tr -d ' ')" = 1   # matches via grep -o, not lines [HEAD ops=0 EXPECT==1; HEAD stop.rs kind literal=0 EXPECT==1, the const]</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40   # [HEAD not measured at plan time (cold build; 120 passed in 14 result lines on 2026-12-05): record the HEAD figure in the worktree before the first edit. EXPECT HEAD plus 3 passed, 0 failed, same number of result lines]. Run in the background</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlaunch --all-targets --message-format=short 2>&1 | grep -E "gamelib-steamlaunch/.*(warning|error)" | head -20   # [HEAD no output on 2026-12-05 (quick 261205-u22); re-measure before the first edit EXPECT no output]. 1.99.1 is meta/clippyRatchet.cjs CLIPPY_TOOLCHAIN</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD exit 0 EXPECT exit 0]. No prettier check: this task writes only .rs files (no prettier parser) and deltas.json (prettier-ignored, --file-info ignored true)</automated>
  </verify>
  <done>A not-permitted after phase sends one stop-not-permitted steamRequestNotice with the library title and a poll-crate seq, after the done frame when the watch had shown; no other stop sends one; the crate's tests, clippy and fmt are clean.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: the renderer explains stop-not-permitted</name>
  <files>src/common/types/steam.ts, src/frontend/state/SteamRequestNotice.ts, src/frontend/state/__tests__/SteamRequestNotice.test.ts, src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx, src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx, public/locales/en/gamelib.json</files>
  <behavior>
    - `handleSteamRequestNoticeSignal` accepts a payload of kind `stop-not-permitted` and sets it as latest.
    - The request slot renders `{kind: 'stop-not-permitted', title: 'Avernum 6'}` as the text `Avernum 6 Avernum 6 is still running. GameLib isn't allowed to stop it, so quit it from the game itself.` (title, then body, as the existing rows read).
    - It uses the default request icon and shows no action button.
  </behavior>
  <action>
RED first: add `['stop-not-permitted', undefined]` to the "accepts kind %s" table in `SteamRequestNotice.test.ts`, and
a row to the "renders refusal notice %j" table in `SteamEngineLaunchNotice.test.tsx` with `{ kind:
'stop-not-permitted', title: 'Avernum 6' }` and the text above. Run both suites and see the two rows fail.

GREEN: add `'stop-not-permitted'` to the `SteamRequestNoticePayload.kind` union in `src/common/types/steam.ts`, after
`'direct-launch-needs-steam'`, with a one-line doc comment (quick 261220-kck: a Stop GameLib was not allowed to make;
the game is still running). Add it to `REQUEST_KINDS` in `SteamRequestNotice.ts` (after `direct-launch-needs-steam`).
In `SteamEngineLaunchNotice/index.tsx` add it to the `RequestKind` union and the `REQUEST_KINDS` array in the same
position, and a `requestBody` case returning `t('steam.stop.notPermitted', "{{game}} is still running. GameLib isn't
allowed to stop it, so quit it from the game itself.", { game })`. Leave the icon expression alone, so the notice takes
the default request icon like `uninstall-refused-running` (Decision 3). Add the catalogue entry to
`public/locales/en/gamelib.json`: a `"stop"` object holding `"notPermitted"` with the same English text, placed between
the `steam.status` and `steam.uninstall` objects (alphabetical, as the surrounding keys are), hand-matching the file's
indentation since prettier ignores it. English only, as quick 261120-8hb did for `steam.directLaunch.needsSteam`; no
other locale file and no `.mt.json` list changes.
  </action>
  <verify>
    <automated>npx jest --selectProjects Frontend --runTestsByPath src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx 2>&1 | grep -E "^(Tests|Test Suites):|✕|FAIL"   # [HEAD="Test Suites: 2 passed", "Tests: 95 passed" EXPECT 2 suites, "Tests: 97 passed", 0 failed]</automated>
    <automated>for f in src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/state/SteamRequestNotice.ts src/common/types/steam.ts; do printf '%s ' "$(grep -o "'stop-not-permitted'" $f | wc -l | tr -d ' ')"; done; grep -o '"notPermitted"' public/locales/en/gamelib.json | wc -l | tr -d ' '   # matches via grep -o, not lines [HEAD "0 0 0 0" EXPECT "3 1 1 1": union, array and case in index.tsx; one each elsewhere]</automated>
    <automated>python3 -I -c "import json;d=json.load(open('public/locales/en/gamelib.json'));print(d['steam']['stop']['notPermitted'])"   # [HEAD KeyError exit 1 EXPECT the English text, exit 0]</automated>
    <automated>pnpm -s lint-translations:gamelib 2>&1 | tail -1; pnpm -s i18n-churn-guard 2>&1 | tail -1   # [HEAD "24480 findings, 0 hard failures" and "clean" EXPECT "0 hard failures" and "clean"]</automated>
    <automated>pnpm -s codecheck 2>&1 | tail -5   # EXPECT exit 0, no output</automated>
    <automated>npx eslint src/common/types/steam.ts src/frontend/state/SteamRequestNotice.ts src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx 2>&1 | tail -3   # [HEAD "4 problems (0 errors, 4 warnings)" EXPECT 0 errors, at most 4 warnings]</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/frontend/state/SteamRequestNotice.ts src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx   # EXPECT exit 0. public/locales/en/gamelib.json is prettier-ignored (--file-info: ignored true, parser null), so it is not passed here</automated>
  </verify>
  <done>The renderer accepts the stop-not-permitted notice and shows the English explanation with the game title; type, lint, translation and formatter checks are clean.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| OS process table to the stop | pids and start stamps come from a scan; a pid can exit or be recycled between scan, signal and re-read |
| Rust shell to renderer | the `steamRequestNotice` frame crosses into the renderer, which accepts only a closed set of kinds |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-kck-01 | Elevation of privilege | stop.rs `stop_inner` | high | mitigate | No new signal is sent: the refused-pid check is a stamp read through the existing `alive` helper; the gate keeps the non-comment signal-call count at 2. Steam's helpers stay excluded by the scan and no group is signalled |
| T-kck-02 | Repudiation (false claim) | `StopOutcome` | medium | mitigate | A refused pid is reported only while it is alive with the stamp the scan found; a recycled or exited pid falls back to `no-process` (derived golden test) |
| T-kck-03 | Information disclosure | steamRequestNotice payload | low | mitigate | The frame carries only appId, library title, kind and seq, the same fields the direct-launch notices send; pids and the folder stay in the op answer and the log |
| T-kck-04 | Tampering | renderer notice handling | low | mitigate | The kind is added to the closed `REQUEST_KINDS` set; unknown kinds are still dropped by `handleSteamRequestNoticeSignal` |
| T-kck-05 | Denial of service | stop re-read | low | accept | At most one stamp read per refused pid, only when nothing was termed; no wait is added |
| T-kck-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan |
</threat_model>

<verification>
- `golden_stop`: 10 passed, compared 35 floor 35; the recording and MANIFEST.json untouched; deltas.json has 4 keys.
- The whole `gamelib-steamlaunch` crate passes (HEAD plus 3), clippy on 1.99.1 and fmt clean.
- Backend `launchReplies` suite 109 passed; Frontend notice suites 97 passed; codecheck, eslint (0 errors),
  lint-translations (0 hard failures), i18n-churn-guard (clean) and scoped prettier clean.
- No file outside `files_modified` changed (`git diff --name-only` against the plan base).
</verification>

<success_criteria>
A Steam Stop that the OS refuses for every running pid answers `not-permitted` (not `no-process`), the user sees an
in-app notice that the game is still running and GameLib is not allowed to stop it, and the golden replay documents
the deliberate difference from the TypeScript recording.
</success_criteria>

## Decision for user

1. **Only an all-refused stop is not-permitted.** When some pids take SIGTERM and one refuses
   (`stop--posix-eperm-term-logged-and-skipped`), the stop still answers `stopped` and sends done, as recorded. The
   refused pid is only logged. Tell me if a refused helper there should fail the stop too.
2. **Done frame unchanged.** A not-permitted stop sends `done` only when the launch watch had shown Playing, like
   every other non-stopped outcome. Stop cancels the watch first, so without that frame the game page would stay on
   Playing for good. The notice says the game is still running.
3. **Copy and icon.** "{{game}} is still running. GameLib isn't allowed to stop it, so quit it from the game itself."
   English only, with the default request icon (the one `uninstall-refused-running` uses), not the warning triangle.
4. **Detection.** The stop re-reads a refused pid's start stamp to tell an OS refusal from a recycled pid. It does not
   change `gamelib_proc`, which still folds EPERM into `NotOurs`. Posix only: on Windows the close request is
   `taskkill`, and a refused `TerminateProcess` already fails the stop.
5. **Notice seq as a parameter.** `stop_native` takes the direct host's `NoticeSeq` as an argument instead of a new
   `StopHost` field. That keeps this item out of seven `StopHost` literals, three of them in batch-mates' files.

<output>
Create `.planning/quick/261220-kck-steam-stop-treats-a-pid-that-refuses-sigterm-with-eperm-as-n/261220-kck-SUMMARY.md` when done
</output>
