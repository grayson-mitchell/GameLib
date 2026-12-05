---
phase: quick-261203-nwv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs
  - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
  - src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs
  - src-tauri/crates/gamelib-steamcm/src/webauth/credentials.rs
  - src-tauri/crates/gamelib-steamcm/src/webauth/mock.rs
  - .planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md
  - .planning/todos/completed/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md
files_deleted:
  - .planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md
autonomous: true

must_haves:
  truths:
    - "A QR or credential start whose CM reply lands after a newer start (of either kind) or a sign-out has moved the attempt number installs no slot, cancels the flow its reply named (by that flow id), and answers exactly {\"status\":\"error\"}. The slot, both session states and the last-logged QR status stay exactly as the newer start or the sign-out left them"
    - "After such a late start, the newer attempt's next poll reads its own flow from the CM and answers that"
    - "The attempt check and the slot install are ONE hold of the state lock, so a start on another thread cannot land between them"
    - "In the CM, an older start of one kind whose BeginAuthSession reply lands after a newer start of that kind has inserted its flow does not drop the newer flow: the newer flow still answers its own status and still takes a guard code"
    - "A CM start replaces only the live flows of its kind that were live when it began. Two starts one after the other still replace (second_qr_start_cancels_first), and an unread done flow is still kept (a_new_qr_start_keeps_an_unread_done_flow)"
    - "A start that is still the newest when its reply lands installs its slot and answers as before: every recorded golden replays unchanged"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/signin.rs"
      provides: "install_if_newest, used by start_qr and start_credentials; the module doc bullet for quick 261203-nwv"
      contains: "fn install_if_newest"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs"
      provides: "the late successful start table (same kind, cross kind, newer start still in flight) and the late start after a sign-out"
      contains: "a_start_that_succeeds_after_a_newer_start_leaves_the_newer_attempt_alone"
    - path: "src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs"
      provides: "Flows::live_ids and the snapshot form of Flows::replace_live; qr_start takes the snapshot before its first call; the QR regression test"
      contains: "fn live_ids"
    - path: "src-tauri/crates/gamelib-steamcm/src/webauth/credentials.rs"
      provides: "credentials_start takes the snapshot before its first call; the credentials regression test"
      contains: "live_ids(FlowKind::Credentials)"
    - path: "src-tauri/crates/gamelib-steamcm/src/webauth/mock.rs"
      provides: "Mock::hold, a one-shot gate on the next request to a path (test only)"
      contains: "pub fn hold"
    - path: ".planning/todos/completed/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-12-03)"
  key_links:
    - from: "the window's start channels (steamsvc_dispatch.rs steam_start_qr ~1056, steam_start_credentials ~1199)"
      to: "SignIn::start_qr / SignIn::start_credentials"
      via: "unchanged channel and reply shape, so no renderer or dispatch change"
      pattern: "sign_in.start_qr\\(\\)"
    - from: "SignIn::start_qr and SignIn::start_credentials, after the CM reply names a usable flow"
      to: "State.attempt and State.session"
      via: "install_if_newest: the attempt comparison and the slot write in one hold of the state lock"
      pattern: "install_if_newest\\(attempt"
    - from: "WebAuth::qr_start and WebAuth::credentials_start, before their first Web API call"
      to: "Flows::replace_live at the insert"
      via: "the ids of the flows of that kind that were live when the start began"
      pattern: "live_ids\\(FlowKind::"
---

<objective>
Close `.planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md`
(severity medium), filed by quick 261203-a4k, by following its own fix notes. They name two halves, and both are needed.

**steamsvc half (`gamelib-steamsvc/src/signin.rs`), live at HEAD `2a8385417` (read while planning).** `start_qr` ends with
`self.st().session = Some(Slot::new(..))` (~1123) and `start_credentials` with `self.st().session = Some(Arc::clone(&slot))`
(~1271). Neither asks whether the start is still the newest, and neither cancels the slot it writes over. `State.attempt`
(quick 261203-a4k) already answers that question: `begin_attempt` moves it for every start and `sign_out` moves it too
(~1452). `fail_attempt` (~660) uses it for a failed start. A start that succeeds gets the same check, in the same hold
as the write. When the start is no longer the newest it cancels the flow it brought, by id, and answers `error`.

**CM half (`gamelib-steamcm/src/webauth`).** `qr_start` (mod.rs ~385) and `credentials_start` (credentials.rs ~119)
call `Flows::replace_live` (mod.rs ~312) when their reply lands, and it removes every live flow of the kind. Take two
overlapping starts of one kind where the newer one's reply lands first. The older reply then removes the newer flow,
and the window's attempt is told `unknownFlow` by the CM. The steamsvc check alone cannot fix that. The fix: a start
takes the ids of the live flows of its kind before its first Web API call, and at the insert it replaces only those. A
flow inserted while the start was in flight came from a start made later, so it is kept. steamsvc cancels the older
start's own flow by id (first half). This rule does not depend on the order in which the two starts first run on the
CM runtime. The rejected alternative, a start-sequence number that the CM compares, does: `asyncapi::on_runtime`
spawns each start onto a multi-thread runtime, so two starts made close together can be numbered in reverse.

The one case left open: a newer start whose whole HTTPS round trip finishes before the older start's spawned task is
first polled. Then the older start still replaces it, as it does today. That needs a runtime that stays starved for a
full Web API round trip. Record it in the SUMMARY under "Owed / not tested". Do not build anything for it.

**No renderer or dispatch change.** The window already drops the answer of a start that its own generation counter
superseded (`SteamLogin/index.tsx` `startQRFlow`, `handleCredentialSubmit`), and the reply shape stays the same.

Purpose: a sign-in attempt that is over, or that a sign-out ended, cannot take the flow slot of the attempt the user
is in, and the CM keeps that attempt's flow alive.

Output: `install_if_newest` and its two call sites, the snapshot form of `replace_live`, a one-shot request gate in
the test mock, four regression tests (two per crate), and the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md
@.planning/quick/261203-a4k-fix-the-two-sign-in-state-todos-at-planning-todos-pending-20/261203-a4k-SUMMARY.md
@src-tauri/crates/gamelib-steamsvc/src/signin.rs
@src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
@src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs
@src-tauri/crates/gamelib-steamcm/src/webauth/mock.rs

Facts measured while planning (2026-12-03, this Windows machine, HEAD `2a8385417`):
- No cargo command was run while planning (five planners share this checkout). Task 1 step 0 takes the test and
  clippy baselines. Every cargo command carries `-j 2`, because parallel rustc processes ran out of memory here in
  261203-7fx. Start long cargo runs with `run_in_background` and wait for them.
- The working tree has unrelated uncommitted edits in `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
  `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs` and
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Never stage, format,
  revert or check out those files. Stage only the paths each task names, by name: no `git add -A`, `git add .` or
  `git commit -a`. Never run a workspace-wide `cargo fmt`; scope it with `-p`.
- `ScriptedCm` (`tests/common/mod.rs` ~336-399) takes a call's script entry at CALL time and then waits on a hold.
  `hold(channel)` is one-shot per channel, so one channel can be held twice in a row. Script order is call order.
  `cancel_flow` goes through `spawn_detached`, which polls the call once in the caller's turn, so the cancel is taken
  from the script before the caller's next call.
- `Harness::new(&case, &["steamcm_anon_close"])` (via the file's `harness` fn) leaves `anon_close` unscripted. The a4k
  sign-out test scripts a sign-out as `logout()` plus keyring `keyring_delete()`.
- The helpers this plan reuses already exist in `signin_superseded_poll.rs`: `qr_start`, `status`, `cancel`, `logout`,
  `keyring_delete`, `waiting`, `harness`, `keyring_calls`, `cred_args`, `cred_start_guard`, `cred_start_waiting`,
  `Kind`, `poll`. `signin_superseded_poll` has 10 tests at HEAD (261203-chx summary).
- No recorded golden overlaps two starts, or a start and a sign-out: the overlap cases in `signin_qr/` and
  `signin_credentials/` overlap polls only. No golden should move. If one does, stop and report it. Do not edit a
  golden or `deltas.json`.
- `webauth/mock.rs` takes the queued reply off its queue when a request ARRIVES (`serve`, inside the script lock). A
  request held after that keeps the reply it was given. `Reply` is built with struct literals in mod.rs tests, so the
  gate must not be a new `Reply` field. `tokio` in `gamelib-steamcm` has the `sync` feature (`Notify` is available).
- `WebAuth` is `Clone` (mod.rs ~68), so a test can move a clone into a spawned task. The `fast()` timing in both test
  modules gives a flow a 1 s deadline, so each new CM test must finish its assertions well inside 1 s.
- Formatter: `npx prettier --file-info` reports `{ "ignored": false, "inferredParser": null }` for `signin.rs` and
  `webauth/mod.rs`, because prettier has no Rust parser, and `{ "ignored": true, "inferredParser": null }` for
  `.planning/todos/completed/*.md`. Prettier formats no path this plan writes, so no `<verify>` carries a prettier
  check. `cargo fmt -p <crate> --check` is the formatter for the Rust files.
- Clippy toolchain is pinned at 1.99.1 (`meta/clippyRatchet.cjs`, `.github/workflows/rust-test.yml`), and the ratchet
  is an equality ceiling. The total after must equal the step 0 total.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A sign-in start answered after a newer start or a sign-out installs nothing, cancels its flow and answers error</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/signin.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs</files>
  <read_first>
    - `signin.rs`: the module header (~1-67, the bullets at ~28-39 are the ones to extend); `State` and `is_live` (~440-472); `fail_attempt` and `record_if_live` (~656-685); `cancel_flow` and `begin_attempt` (~736-770); `start_qr` (~1097-1130); `start_credentials` (~1234-1307); the slot reset in `sign_out` (~1448-1466).
    - `tests/signin_superseded_poll.rs` in full. The two late-failed-start tests (~746-851) are the model: they hold a start's channel, land a newer start or a sign-out, then open the hold.
    - `tests/common/mod.rs` `ScriptedCm::hold`, `take`, `call`, `finish` (~336-421).
    - `tests/signin_harness/mod.rs`: `settle`, `Harness::finish`.
  </read_first>
  <behavior>
    Two new tests in `tests/signin_superseded_poll.rs`, under a new section header for quick 261203-nwv, both `#[tokio::test(start_paused = true)]`. Rows of the table run and report (collect `problems`, assert once at the end), as in the a4k tables.

    - `a_start_that_succeeds_after_a_newer_start_leaves_the_newer_attempt_alone`. Each row names A's kind and successful reply, B's kind and reply, and the release order. Rows:
      1. QR A (`qr_start("flow-qr-a", URL_A)`) after QR B (`qr_start("flow-qr-b", URL_B)`). B is answered first.
      2. credential A (`cred_start_guard("flow-cred-a")`) after credential B (`cred_start_guard("flow-cred-b")`). B is answered first.
      3. credential A answering `waiting` with no approval (`cred_start_waiting("flow-cred-a")`, the reply that enters the settle wait) after credential B (`cred_start_guard("flow-cred-b")`). B is answered first.
      4. QR A after credential B (the todo's own example: the window's opening QR start, then a credential submit). B is answered first.
      5. credential A (guard required) after QR B. B is answered first.
      6. QR A after QR B, where B is itself still in flight when A's reply lands. A is released first, then B.
      Script per row, in call order: A's start entry, B's start entry, `cancel(<A's flow>)`, `status(<B's flow>, waiting())`. Steps: hold A's channel, spawn A's start, `settle()`. For rows 1-5, run B's start to completion (unheld) and take `view()`. For row 6, hold B's channel, spawn B, `settle()`, take `view()`. Open A's hold, await A, `settle()`. For row 6, then open B's hold, await B, `settle()`. Expected for every row:
      - A answers exactly `{"status":"error"}`.
      - The `view()` taken after A answered equals the one taken before A's hold was opened.
      - In row 6, B then answers without `error`, and `view().session` names B's flow.
      - B's own poll (`poll(&h, <B's kind>)`) answers `{"status":"waiting"}` and made a status read for B's flow.
      - No keyring call was made, and `h.finish(name, &mut problems)` reports nothing. That includes the scripted `cancel` of A's flow having been made.
    - `a_start_that_succeeds_after_a_sign_out_leaves_the_reset_state_alone`. The a4k sign-out test (~824) with a successful start. `harness(vec![qr_start("flow-qr-a", URL_A), logout(), cancel("flow-qr-a")], vec![keyring_delete()])`. Hold the QR start, spawn it, `settle()`, `sign_out()`, `settle()`, take `view()` (session `None`, `qr` waiting, `sign_out_count` 1). Open the hold and await the start. It answers `{"status":"error"}`, `view()` equals the post-sign-out view, and `finish` reports nothing.

    RED on the unfixed source, every row and the sign-out test: A answers `done` with a challenge or `guard_required` (row 3 may answer `error` after a failed settle wait, and is RED by its view and script), `view().session` names A's flow, the scripted cancel of A's flow is never made, and B's poll reads A's flow.
  </behavior>
  <action>
Step 0, baseline before any edit. From `src-tauri`, run each of these with `run_in_background` and wait for it:
`cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`, `cargo test -j 2 -p gamelib-steamcm --no-fail-fast`,
`cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short` and
`cargo +1.99.1 clippy -j 2 -p gamelib-steamcm --all-targets --message-format=short`. Put the pass and fail counts and
the warning counts in the SUMMARY. Tasks 1 and 2 compare their results with these.

RED. Add the two tests in the behavior block to `tests/signin_superseded_poll.rs`. Give each table row a name, A's
kind, A's start entry and flow id, B's kind, B's start entry and flow id, and a `b_in_flight` flag for row 6. Use a
small row struct or a tuple, whichever reads better, and reuse the existing builders. Add one bullet to the module doc
for quick 261203-nwv. Name the todo by file name and say what the tests hold: the start of the older attempt is in
flight, the newer start or a sign-out lands, and then the older start's reply opens with a flow. Use the file's
synthetic values only. Run the file and keep the failing lines for the SUMMARY. Commit only these paths:
`test(quick-261203-nwv): pin a sign-in start that succeeds after a newer start or a sign-out`.

GREEN, in `signin.rs`:
- Add `SignIn::install_if_newest(&self, attempt: u64, slot: Arc<Slot>) -> bool`, beside `fail_attempt`. Take the state
  lock once. If `st.attempt != attempt`, write nothing and return false. Otherwise set `st.session = Some(slot)` and
  return true. Its doc says why it is the attempt number and not the slot check of `record_if_live`: a start has no
  slot to compare, and the newer start may have none yet either (row 6). It says the check and the write are one hold.
  It says it takes the lock itself, so it must never be called while the state guard is held.
- `start_qr`: build the slot from the flow id and the challenge URL. Keep a clone of the flow id. Then call
  `install_if_newest(attempt, slot)`. When it returns false, log one fixed-text `log::info!` line saying the QR start
  was answered after a newer sign-in attempt or a sign-out and its flow was cancelled (no flow id, nothing from the
  reply). Then call `self.cancel_flow(flow_id)` and return `QrReply::bare(ReplyStatus::Error)`. Do NOT call
  `fail_attempt`: the newer attempt owns the state, and the call would be a no-op anyway. When it returns true, answer
  as today.
- `start_credentials`: the same, straight after the usable-flow check and BEFORE the guard-required log line, the
  approve-only branch and the settle wait. A refused start never enters `wait_settle`. Use the same kind of fixed-text
  info line, for the credential start.
- The module header: add a bullet after the failed-start bullet (~34-39). A start that succeeds after a newer start or
  a sign-out has moved the attempt number installs no slot, cancels the flow its reply named by id, and answers
  `error` ([`SignIn::install_if_newest`], quick 261203-nwv). For two starts of one kind this needs the CM too: the CM
  replaces only the flows that were live when a start began (`gamelib-steamcm` `Flows::replace_live`), so the newer
  attempt's flow is still there. Extend the `State.attempt` doc so that it names both readers (`fail_attempt`,
  `install_if_newest`).
- Touch nothing else: not `begin_attempt`, `fail_attempt`, `record_if_live`, the polls, the finalise or `sign_out`.

Run the tests in `<verify>`. Then `cargo fmt -p gamelib-steamsvc` (scoped) if `--check` fails. Commit only `signin.rs`:
`fix(quick-261203-nwv): a sign-in start answered after a newer attempt cancels its flow instead of taking the slot`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test signin_superseded_poll --test golden_signin_qr --test golden_signin_credentials --test golden_signout --test signin_finalise_settles   # EXPECT 0 failed; signin_superseded_poll 12 passed (10 at HEAD + 2 new); the golden files and signin_finalise_settles at their step 0 counts</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT no failing test that was not failing at the step 0 baseline, and the total passed = step 0 + 2</automated>
    <automated>grep -vE '^\s*//' src-tauri/crates/gamelib-steamsvc/src/signin.rs | grep -c 'install_if_newest(attempt'   # EXPECT 2 (start_qr and start_credentials; comment lines filtered out)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser (file-info measured "inferredParser": null)</automated>
    <automated>cd src-tauri && out=$(cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short 2>&1) && ! printf '%s\n' "$out" | grep -E '(^|: )(warning|error)(\[|:)' | grep 'signin'   # EXPECT exit 0: clippy ran and no warning names a sign-in file; the total equals the step 0 count</automated>
  </verify>
  <done>Every row of the late successful start table and the sign-out test passes. Their RED lines on the unfixed source are quoted in the SUMMARY. The rest of the crate is at its baseline plus the two new tests, no golden moved, formatting is clean and clippy is at its baseline. Two commits, each staging only this task's paths.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The CM keeps the newer flow when an older start of the same kind is answered late</name>
  <files>src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs, src-tauri/crates/gamelib-steamcm/src/webauth/credentials.rs, src-tauri/crates/gamelib-steamcm/src/webauth/mock.rs</files>
  <read_first>
    - `webauth/mod.rs`: `FlowState`, `Flows`, `lock`, `replace_live`, `is_terminal` (~245-348); `qr_start` (~381-439); `status`, `cancel`, `cancel_all` (~509-563); the tests `fast`, `begin_reply`, `pending`, `sleep_ms`, `is_unknown`, `second_qr_start_cancels_first` (~995) and `a_new_qr_start_keeps_an_unread_done_flow` (~1091).
    - `webauth/credentials.rs`: `credentials_start` (~117-237); the tests `fast`, `priv_key`, `rsa_reply`, `begin_reply`, `pending`, `start` (~308-395); the GUARD reply of `email_code_is_uppercased_and_typed_email` (~660-671).
    - `webauth/mock.rs` in full (230 lines): `Script`, `Mock`, `serve`.
  </read_first>
  <behavior>
    - mod.rs test `an_older_qr_start_answered_late_keeps_the_newer_flow`. Queue three BEGIN replies (URLs `https://s.team/q/1`, `/q/2`, `/q/3`) and a POLL default of `pending()`. Hold BEGIN. Spawn start A on a clone of `wa`. Wait (a bounded loop of short sleeps, failing after about 1 s) until `mock.count(BEGIN) == 1`. Run start B to completion, open the hold and await A. Expected: A's challenge is `/q/1` and B's is `/q/2`; `wa.status(&b.flow_id)` is `Waiting` (RED on the unfixed source: `unknownFlow`); `wa.status(&a.flow_id)` is `Waiting` (the CM keeps it; steamsvc cancels it by id). Then, as a control, start C (`/q/3`) runs to completion after both: A and B both read `unknownFlow` (both were live when C began) and C reads `Waiting`. End with `wa.cancel_all()`.
    - credentials.rs test `an_older_credentials_start_answered_late_keeps_the_newer_flow`. Queue two RSA replies, two BEGIN replies with `[G::k_EAuthSessionGuardType_EmailCode]` and a POLL default. Hold BEGIN, which A's BEGIN request takes after its RSA call. Spawn A and wait until `mock.count(BEGIN) == 1`. Run B to completion, open the hold and await A. Both are `CredStarted::GuardRequired`. Expected: `wa.status(&b_flow)` is `GuardRequired` (RED: `unknownFlow`). With `Reply::ok(Vec::new())` queued on GUARD, `wa.guard_submit(&b_flow, "ABCDE")` is `Ok(GuardOutcome::Accepted)` (RED: `Ok(GuardOutcome::UnknownFlow)`). End with `wa.cancel_all()`.
    - Controls, unchanged and still passing: `second_qr_start_cancels_first`, `a_new_qr_start_keeps_an_unread_done_flow`, and every other webauth test.
  </behavior>
  <action>
RED. In `mock.rs`, add `holds: HashMap<String, Arc<tokio::sync::Notify>>` to `Script`. Add
`Mock::hold(&self, path: &str) -> Arc<tokio::sync::Notify>`: a one-shot gate on the NEXT request to `path`. Document it
like `ScriptedCm::hold`. In `serve`, take the gate for the path (`remove`) in the same script-lock hold that records
the request and pops the reply. After that lock is released and before the response is written, await the gate's
`notified()` if there is one. Never hold the std mutex across that await. Add the two tests in the behavior block, one
in each test module, with the existing builders. Run them, keep the failing lines for the SUMMARY, and commit only the
three paths: `test(quick-261203-nwv): pin a late older sign-in start dropping the newer flow in the CM`.

GREEN:
- In mod.rs `Flows`, add `pub(crate) fn live_ids(&self, kind: FlowKind) -> Vec<String>`. In one lock hold it returns
  the ids of the flows of `kind` that are not terminal (`is_terminal`).
- Change `Flows::replace_live` to `replace_live(m: &mut HashMap<String, FlowState>, kind: FlowKind, previous: &[String])`.
  For each id in `previous` that is still in the map, of `kind` and not terminal, remove it and abort its handle, as
  today. Leave every other flow alone. Rewrite its doc. A start replaces the flows of its kind that were live when it
  began (userSignIn.ts parity for one start after another). A flow inserted while the start was in flight came from a
  start made later. Keep it, so an older start whose reply lands late cannot drop the newer attempt's flow (quick
  261203-nwv). The older start's own flow is the caller's to cancel; steamsvc `SignIn` does it by id. An ended flow is
  kept, as today.
- `qr_start`: the first statement, before the `BeginAuthSessionViaQR` call, is
  `let previous = self.flows.live_ids(FlowKind::Qr);`. Pass `&previous` at the insert. Update its doc line ("Cancels
  any live QR flow first") and the parity comment at the insert so they describe the snapshot.
- `credentials_start`: the first statement, before the `GetPasswordRSAPublicKey` call, is
  `let previous = self.flows.live_ids(FlowKind::Credentials);`. Pass `&previous` at the insert and update the parity
  comment.
- No new error variant, no facade or wire change, no new task, timer or spawn (the Rust shutdown contract is
  untouched). `replace_live` has exactly these two callers (grep measured).

Run the tests in `<verify>`, then the steamsvc crate again, because it builds against this crate. Run
`cargo fmt -p gamelib-steamcm` (scoped) if `--check` fails. Commit only `mod.rs` and `credentials.rs`:
`fix(quick-261203-nwv): a late older sign-in start no longer drops the newer flow in the CM`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamcm --lib webauth   # EXPECT 0 failed, including an_older_qr_start_answered_late_keeps_the_newer_flow, an_older_credentials_start_answered_late_keeps_the_newer_flow, second_qr_start_cancels_first and a_new_qr_start_keeps_an_unread_done_flow</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamcm --no-fail-fast   # EXPECT no failing test that was not failing at the step 0 baseline, and the total passed = step 0 + 2</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT the same counts as at the end of Task 1</automated>
    <automated>for f in mod.rs credentials.rs; do printf '%s:' "$f"; grep -vE '^\s*//' "src-tauri/crates/gamelib-steamcm/src/webauth/$f" | grep -c 'live_ids(FlowKind::'; done   # EXPECT mod.rs:1 and credentials.rs:1 (the two starts; comment lines filtered out)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamcm --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser (file-info measured "inferredParser": null)</automated>
    <automated>cd src-tauri && out=$(cargo +1.99.1 clippy -j 2 -p gamelib-steamcm --all-targets --message-format=short 2>&1) && ! printf '%s\n' "$out" | grep -E '(^|: )(warning|error)(\[|:)' | grep 'webauth'   # EXPECT exit 0: clippy ran and no warning names a webauth file; the total equals the step 0 count</automated>
  </verify>
  <done>Both new CM tests pass. Their RED lines (`unknownFlow` for the newer flow, `UnknownFlow` for its guard submit) are quoted in the SUMMARY. The two existing replacement tests still pass, both crates are at their baselines plus their new tests, formatting is clean and clippy is at its baseline. Two commits, each staging only this task's paths.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo</name>
  <files>.planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md, .planning/todos/completed/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md</files>
  <read_first>
    - `.planning/todos/completed/2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state.md`: the form of a `## Resolution (2026-12-03)` section.
  </read_first>
  <action>
Move the todo with `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/`, with the same file name.
Leave its frontmatter and body unchanged. Append a section headed `## Resolution (2026-12-03)`, in plain sentences,
saying only what was run:
- Quick 261203-nwv, with the Task 1 and Task 2 fix commit hashes.
- steamsvc: `install_if_newest` checks the attempt number in the same lock hold as the slot install. A late start, of
  either kind, after a newer start or a sign-out cancels its flow by id and answers `error`.
- CM: a start replaces only the flows of its kind that were live when it began, so the newer flow survives an older
  reply that lands late.
- Evidence: the RED rows and the after counts of both crates.
- The one case left open (a newer start's whole round trip finishing before the older start's task first runs) and
  why nothing was built for it.

If the tree showed anything in the todo to be wrong, write what is true. Touch no other todo. Commit only the two
paths: `docs(quick-261203-nwv): close the late successful sign-in start todo`. After it, run `graphify update .`
(CLAUDE.md: after code changes) and report its result. Do not push. Do not write STATE.md, ROADMAP.md or the batch's
BATCH.json: the quick-batch coordinator owns them.
  </action>
  <verify>
    <automated>t=2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot; test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" && grep -qE '^ready: code$' ".planning/todos/completed/$t.md"   # EXPECT exit 0: moved, frontmatter kept, Resolution appended</automated>
    <automated>pnpm -s planning-gates   # EXPECT "12/12 planning gates passed."; run with a 300000 ms timeout. Every path this task writes is under .planning/, which prettier ignores (file-info measured "ignored": true), so it carries no prettier check</automated>
  </verify>
  <done>The todo is in `completed/` with its frontmatter unchanged and a Resolution appended. `pending/` no longer holds it, planning-gates is 12/12, the commit is made and `graphify update .` has run.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam CM client -> sign-in state | a start's reply arrives asynchronously (up to the 15 s call timeout) and may belong to an attempt that a newer start or a sign-out has ended |
| Steam Web API -> CM flow registry | a BeginAuthSession reply lands when the network delivers it, not in the order the starts were made |
| renderer -> native `steamStartQR`, `steamStartCredentials` | the caller cannot name an attempt, so the sign-in must decide itself which attempt a reply belongs to |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nwv-01 | Spoofing | `start_qr` / `start_credentials` slot install | high | mitigate | `install_if_newest` compares `State.attempt` in the same lock hold as the slot write. A late start cannot redirect the newer attempt's polls or guard code to an older flow, which might be a different account typed earlier. The table covers same kind, cross kind and a newer start still in flight, and a separate test covers a sign-out |
| T-nwv-02 | Denial of service | `Flows::replace_live` in the CM | medium | mitigate | the snapshot of live ids taken before the first Web API call means an older reply landing late cannot drop the newer flow (the window's attempt would read `unknownFlow`). Both kinds have a regression test, and the two existing replacement tests stay green as controls |
| T-nwv-03 | Information disclosure | the refused start's own flow, which may later hold a refresh token | medium | mitigate | the refused start cancels its flow by id at once (`cancel_flow`, fire-and-forget under a shutdown registrant). `WebAuth::cancel` drops an ended flow and its token immediately. The scripted cancel is asserted in every row |
| T-nwv-04 | Information disclosure | the new log lines | low | mitigate | fixed text only: no flow id, nothing from a reply or an argument (T-28-04 hygiene, as the a4k lines) |
| T-nwv-05 | Denial of service | two live flows of one kind briefly side by side in the CM | low | accept | between the older reply's insert and steamsvc's cancel, or until its own deadline (120 s QR, 180 s credentials) for a caller that never cancels. Each is bounded by its deadline and the terminal TTL |
| T-nwv-06 | Tampering | the open case: a newer start's whole round trip finishes before the older start's CM task is first polled | low | accept | the older reply then replaces the newer flow, exactly as before this fix. It needs a runtime starved for a full HTTPS round trip. Recorded in the SUMMARY under Owed |

No package is installed and no dependency changes (no `Cargo.toml` edit), so there is no supply-chain row.
</threat_model>

<verification>
- `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` and `cargo test -j 2 -p gamelib-steamcm --no-fail-fast`: nothing fails that did not fail at step 0. There are 2 new tests in `signin_superseded_poll` and 2 new webauth unit tests.
- `cargo fmt --check` is clean for both crates (scoped with `-p`), and pinned clippy is at its step 0 count for both.
- `git status --short` shows the three pre-existing unrelated edits still unstaged and untouched, and nothing else uncommitted from this plan.
- `pnpm -s planning-gates`: 12/12.
- Nothing is platform-gated: neither crate's touched code nor its tests have a `cfg(target_os)` arm, so everything runs on this machine. The lock-hold atomicity of `install_if_newest` has no test of its own, and the SUMMARY says so.
</verification>

<success_criteria>
- A sign-in start that is answered after a newer start (either kind) or a sign-out takes no slot, cancels its flow and answers `error`. The newer attempt's state and slot are untouched, and its next poll reads its own flow.
- In the CM, an older start answered late keeps the newer flow of its kind alive. Sequential starts still replace, and an unread `done` is still kept.
- Every recorded golden replays unchanged, and no renderer, dispatch, facade or wire shape changed.
- The todo is closed with a Resolution, the residual race is recorded, and nothing is pushed.
</success_criteria>

<output>
Create `.planning/quick/261203-nwv-fix-the-todo-at-planning-todos-pending-2026-12-03-steam-sign/261203-nwv-SUMMARY.md` when done.
</output>
