---
phase: quick-261203-chz
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts
  - src-tauri/crates/gamelib-steamlib/src/session.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_session.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/deltas.json
  - .planning/todos/pending/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
  - .planning/todos/completed/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
files_deleted:
  - .planning/todos/pending/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
autonomous: true
requirements: ["quick:261203-chz"]

must_haves:
  truths:
    - "When the End of a native install is rejected once, the sidecar sends the same End again (same appId, same token), so the owner stops holding the app in flight. At HEAD nothing is sent again and the flag stays until the End of a later run of that app"
    - "The resend is bounded: an End is sent at most twice, and there is no timer, so nothing new holds the sidecar's event loop. A Begin and an Aborted are still sent once"
    - "A resent End closes only its own run. If a newer Begin for the same app went out while the first End was unanswered, the resend still carries the OLD token, and the owner keeps the newer run in flight and, when it was stopped, aborted"
    - "The once-per-boot warning means a push was lost: a Begin or Aborted that was rejected, or an End that was rejected twice. An End whose resend is answered logs nothing"
    - "`session--native-push-rejected-last-leaves-rust-in-flight.json`, the other 18 recorded cases and `MANIFEST.json` are byte-identical to HEAD. The changed expectation is one named entry in a new `golden/session/deltas.json`, and the replay fails if that case stops differing from its recording"
  artifacts:
    - path: src/backend/storeManagers/steam/gameSessionState.ts
      provides: "`TokenedInFlightMap` resends a rejected End once"
      contains: "class TokenedInFlightMap"
    - path: src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts
      provides: "The resend, its bound, its token while a newer run is in flight, and what is not resent"
    - path: src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/deltas.json
      provides: "The one case the shipped sender deliberately does not reproduce, with its reason"
      contains: "session--native-push-rejected-last-leaves-rust-in-flight"
    - path: src-tauri/crates/gamelib-steamlib/tests/golden_session.rs
      provides: "The delta-aware replay, and the pin that a late or repeated End never ends a newer run"
  key_links:
    - from: src/backend/storeManagers/steam/gameSessionState.ts
      to: src/backend/storeManagers/steam/mirror/sessionShims.ts
      via: "both sends of an End go through `steamlibSessionNative`; the shim itself stays one call per invocation (`steamLibShimSchedule` pins that shape)"
      pattern: "steamlibSessionNative\\("
    - from: src/backend/storeManagers/steam/gameSessionState.ts
      to: src-tauri/crates/gamelib-steamlib/src/session.rs
      via: "the `ended` max register makes the second End a no-op when the first did arrive, and harmless to a newer run"
      pattern: "in_flight"
---

<objective>
Close the todo `2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried` (severity medium, ready code).

`TokenedInFlightMap` sends `steamlib_session_native` fire and forget. When the End that clears an app is the push that is
lost, the Rust owner keeps the app in flight while the TS table says it is not. The only reader of that flag is the install
poll's grace window (`install_loop.rs`, `if !seen && ticks >= GRACE_TICKS && !in_flight`). With a stuck flag, a later poll of
that app that never sees a manifest does not stop after about a minute. It runs to `MAX_TICKS`, about 6 h, and the game
shows "installing" all that time.

Purpose: one lost message must not leave the two sides disagreeing until that app is installed again.
Output: a one-time resend of a rejected End in the TS sender, its tests, the golden delta, and the todo in `completed/`.

## Direction chosen: the sender resends an End once

The todo offers two fixes. What can actually reject the call was checked in the code on 2026-12-03:

| Rejection | Where | Can it lose only the End? | Would a resend get through? |
|---|---|---|---|
| `steamlib_session_native:no-owner` | `dispatch.rs` `owner_for` | No. The owner is installed once, before the sidecar is spawned, and never removed in production, so the Begin was refused too and Rust holds no flag | No, and nothing is stuck |
| `steamlib_session_native:bad-args` | `dispatch.rs` (appId shape, token range) | No. The End carries the appId and token its Begin carried | No, and nothing is stuck |
| `channel not allowed` | `sidecarRpc.ts` | No. The channel is in the allowlist | Not applicable |
| `rustInvoke timed out after 60000ms` | `sidecarRpc.ts`: the frame reached the shell as a line it could not parse (it logs it and answers nothing), the worker panicked, or the answer was lost | **Yes. This is the one that can happen** | **Yes.** The pipe and the owner are alive. If the first End did arrive and only its answer was lost, the second raises nothing |

The other direction, the owner timing a flag out "when the run's token has no poll behind it", is wrong. A native download
normally has no install poll behind it: `gameInstallDepot.ts` starts the poll after the depot download has finished, hours
later for a big game. A run token is also not linked to any poll (the run ledger is separate, D-29). So the owner has no
signal that tells a lost End from a long download. Clearing a live flag would bring back the fault the flag exists to
prevent: the grace window stopping a poll while a native download is still running.

The resend is immediate, with no timer. The realistic rejection has already waited 60 s, and the refusals that come back at
once are permanent, so a delay would add a handle to `unref()` and gain nothing.

## What the todo says that is not quite right

- "until the next push for that app": with the D-26 registers it is until the End of a LATER run of that app. A later Begin
  raises `begun` and leaves the app in flight.
- "Record a golden case first": it already exists (89-06). It records the old `MirroredInFlightMap` and its
  `steampoll_native_in_flight` push, which 89-18 deleted along with the oracle, so it cannot be re-recorded and must not be
  edited. The current sender has the same fault.
- `session.rs` needs no behaviour change. The max registers already make a late or repeated End harmless. The file gets a
  doc section and the tests pin the property.
- Phase 90 did not move this code. `nativeInstallsInFlight` and `steamlibSessionNative` are scheduled to Phase 95
  (`steamLibShimSchedule.test.ts`), so the TS sender is the right place.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
@src/backend/storeManagers/steam/gameSessionState.ts
@src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts
@src/backend/storeManagers/steam/mirror/sessionShims.ts
@src/backend/testUtils/steamLibShimFake.ts
@src-tauri/crates/gamelib-steamlib/src/session.rs
@src-tauri/crates/gamelib-steamlib/tests/golden_session.rs

<interfaces>
Sender (TS), `gameSessionState.ts`, the class being changed:
- `private send(appId: string, token: number, op: SessionNativeOp): void` is called synchronously by `set`, `delete`, `clear`
  and `markAborted`, and must stay synchronous up to its first await (the C-WR-06 tests send an End while the Begin is
  unanswered)
- `steamlibSessionNative(deps: RustInvokeDeps, input: { appId: string; token: number; op: SessionNativeOp }): Promise<void>`
- `failureLogged` gates one `logWarning([text, error], LogPrefix.Steam)` per instance

Fake transport: `createSteamLibShimFake()` gives `requestRustInvoke`, `reply(channel, fn)` (a throw or a rejected promise is
a Rust failure) and `callsOn(channel)`. The suite's `pushes(fake)`, `entry()` and `flush()` helpers already exist.

Receiver (Rust), unchanged: `SessionFlags::apply(app_id, token, op)`, `SessionFlags::flags(app_id) -> (in_flight, aborted)`,
`Owner::session_native(app_id, token, op) -> SessionReply { rev, in_flight, aborted, .. }`.

Delta mechanism, `tests/common/mod.rs`: `delta_ids(slice) -> BTreeSet<String>` reads `golden/<slice>/deltas.json` (an object
of case id to reason, tab-indented, trailing newline) and returns an empty set when there is none. `slice_cases` skips
`deltas.json`. See `golden_enrichment`'s `deltas.json` for the file shape and `golden_persist.rs` for the guards: every
named id is a real case, every named case is replayed as a delta, and a delta must really differ from the recording.
</interfaces>
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: A rejected End is sent once more, with its own token</name>
  <files>src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts, src/backend/storeManagers/steam/gameSessionState.ts</files>
  <read_first>
    - src/backend/storeManagers/steam/gameSessionState.ts lines 83 to 156 (`TokenedInFlightMap`)
    - src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts (all of it, 105 lines)
  </read_first>
  <behavior>
    New cases in the existing `native in-flight table` describe. In each, the fake's reply for `steamlib_session_native` reads the push from `args[0]` and decides.
    - 1 (RED at HEAD). The first End is rejected and everything else is answered: `set('1')`, `delete('1')`, flush. The pushes are begin, end, end. Both Ends equal `{ appId: '1', token: <the Begin's token>, op: 'end' }`, and `logWarning` was not called.
    - 2 (RED at HEAD). Every End is rejected and the Begin is answered: exactly two Ends are sent, then no more after a second flush. `logWarning` was called once, its text holds `steamlib_session_native, end, appId 1`, and nothing is thrown.
    - 3 (RED at HEAD). A newer run starts while the first End is unanswered. The first End's reply is a promise the test rejects by hand. `set('1')`, `delete('1')`, flush, `set('1')` again, flush, then reject the first End and flush. The pushes in order are begin T1, end T1, begin T2, end T1, with T2 not equal to T1. No End with T2 was sent, and `isNativeInstallInFlight('1')` is still true. Then `delete('1')` sends end T2.
    - 4 (RED at HEAD). `clear()` with two held apps whose first Ends are both rejected: each app's End is sent twice, each with its own Begin's token.
    - 5 (passes at HEAD, a pin). A rejected Begin and a rejected Aborted are each sent exactly once: `set('1')`, `markAborted('1')`, with both ops rejected.
  </behavior>
  <action>
    Baseline first. Run the five suites of the verify command below and record the counts. On 2026-12-03 on this Windows host they were 5 suites and 136 tests, all passing. Also run the neighbour suites in the plan's `verification` section once at HEAD. They were 8 suites, 863 passed and 116 skipped.

    RED: add the five cases, run the suite, and record in the SUMMARY which fail and with what message. Cases 1 to 4 must fail on the missing second End, and case 5 must pass. Commit the tests alone: `test(quick-261203-chz): a native in-flight End that is rejected is never sent again (RED)`.

    GREEN, in `TokenedInFlightMap`. Add one private async method (for example `deliver`) that takes the transport and the push object `{ appId, token, op }`, awaits `steamlibSessionNative`, and on a rejection rethrows unless the op is `'end'`. For an End it awaits `steamlibSessionNative` once more with the SAME push object and lets a second rejection propagate. `send` builds the push object once, calls the new method with `void` and keeps its existing `.catch` with the same warning text and the same once-per-boot gate. The warning therefore fires only for a push that is finally lost.

    Rules for the change:
    - The resend uses the push object already built. Never re-read `this.tokens` for it: by then the app may hold a newer run's token, and an End with that token would clear a live download.
    - Do not skip the resend because a newer run exists. The owner's `ended` register handles the old token correctly, and the old run's End is still owed if the newer Begin is itself lost.
    - Do not make `send` async and do not await anything before the first `steamlibSessionNative` call. The push must leave in the same synchronous turn as the register.
    - Add no timer, no loop and no retry of a Begin or an Aborted. The transport's own 60 s timer is already unref'd (`sidecarRpc.ts`), so half 1 of the sidecar exit contract holds, and two calls at most is the bound half 2 asks for.
    - Do not touch `mirror/sessionShims.ts`. `steamLibShimSchedule.test.ts` pins it as a push shim that makes exactly one call.

    Extend the class doc comment, in the file's own style and width (about 120 columns), with what the code cannot show. A rejected End is sent once more with the token of the run it closes, because a lost End would leave the owner holding the app in flight until a later run ends (quick 261203-chz, golden/session delta). The owner's max registers make a repeated or late End harmless to a newer run. There is no delay because the rejection that loses a message is the transport's 60 s timeout. The owner does not time a flag out because a native download has no install poll behind it.

    Commit: `fix(quick-261203-chz): send a rejected native in-flight End once more`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib && S=src/backend/storeManagers/steam && npx jest --selectProjects=Backend --runTestsByPath $S/__tests__/pollsRustBranch.status.test.ts $S/__tests__/gameSessionState.test.ts $S/mirror/__tests__/sessionShims.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts src/backend/__tests__/steamLibPortComplete.test.ts && npx prettier --check $S/gameSessionState.ts $S/__tests__/pollsRustBranch.status.test.ts && npx eslint $S/gameSessionState.ts $S/__tests__/pollsRustBranch.status.test.ts && pnpm -s codecheck</automated>
  </verify>
  <done>Cases 1 to 4 were seen failing at HEAD and all five now pass. The five suites give 141 passed (136 plus the five new cases) with no existing assertion changed. Two commits, RED then fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The golden delta, the pin that a late End never ends a newer run, and the session.rs record</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/deltas.json, src-tauri/crates/gamelib-steamlib/tests/golden_session.rs, src-tauri/crates/gamelib-steamlib/src/session.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_session.rs (all of it)
    - src-tauri/crates/gamelib-steamlib/tests/golden_persist.rs lines 168 to 206 (the delta guards to copy)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/deltas.json (the file shape)
  </read_first>
  <behavior>
    - The replay of `session--native-push-rejected-last-leaves-rust-in-flight` delivers the End, and the owner ends with the app NOT in flight. The expectation comes from the case's own `flagsAfter.nativeInFlight` (what the TS table held), an independent reference already in the recording.
    - A named delta whose expected flags equal its recorded `rustView` in every step fails the test.
    - Every id in `deltas.json` is a recorded case, every one is replayed as a delta, and each reason is longer than 100 characters.
    - The other 18 cases still match their recorded `rustView` exactly, `native-push-rejected-chain-continues` (a rejected Begin) among them.
    - New test: run 1's End is lost, run 2 begins, run 1's End arrives on the resend. The app stays in flight and `rev` does not move. Run 2's End then clears it. Run 1's End arriving yet again changes nothing and moves no `rev`.
    - Same test, every delivery order: Begin 1, End 1, End 1 again, Begin 2 and Aborted 2 converge on in flight and aborted in all 120 orders.
  </behavior>
  <action>
    Order of work. First create `deltas.json` and make the replay expect it (the changed expectation, the guards), with the translation still dropping the rejected End. Run the test and record the failure: the app is in flight and the delta expects that it is not. Then change the translation and see it pass. The owner's code does not change, so this RED shows the old sender's model failing the new expectation. Say so in the SUMMARY and do not call it a Rust fix.

    `deltas.json`: one key, `session--native-push-rejected-last-leaves-rust-in-flight`, in the enrichment file's shape. Its reason says, in plain words: quick 261203-chz; the recorded `MirroredInFlightMap` logged a rejected push and never sent it again, so Rust kept the app in flight; the sender now sends a rejected End once more with the token of the run it closes; the oracle scripted one rejection, so the second send is delivered and the app is not in flight; the reference is the TS table's own flags after the step. Do not edit any recorded case or `MANIFEST.json` (count 19, floor 19), and record nothing again. The oracle that made them was deleted in Phase 89.

    `golden_session.rs`:
    - In `plan_of`, a rejected Begin is still not delivered. A rejected End is delivered once, after the step's other calls, because the resend leaves when the rejection comes back. Apply this to every case, not only the delta: the translation models the sender, and the delta list is where its effect is allowed to differ from the recording.
    - `replay_case` and `replay_in_order` take whether the case is a delta. For a delta, an app's expected flag is whether the TS table held it at the end of the step (`ts_in_flight`), and at least one app in one step must differ from the recorded `rust_view`. For any other case the comparison is unchanged. The tracer test passes false.
    - The main test reads `delta_ids("session")` and applies the guards listed in the behaviour.
    - Raise `PERMUTATION_FLOOR` to the number the run reports. Expect 799: it was 798 and the delta case goes from one delivery to two. Never lower it.
    - Add the new test, for example `a_lost_end_that_is_sent_again_never_ends_a_newer_run`. Drive an `Owner` from `Fixture` for the in-order part, and reuse `replay_every_order` for the 120 orders. It passes without any change to `session.rs`, because the max registers already give the property (D-26). Say that in its doc comment: it is the pin the sender's resend depends on.
    - Update the module header, which says a rejected push "is not delivered".

    `session.rs`: documentation only, no code. Add a short section after "Why three max registers" on an op that never arrives. The registers make the ORDER of delivery irrelevant and cannot recover a message that is lost. The TS sender sends a rejected `End` once more with its own token (`TokenedInFlightMap`), which `max` makes a no-op if the first did arrive and harmless to a newer run. The owner does not time a flag out, because a native download runs with no install poll behind it and a token is linked to no poll run (D-29), so nothing here tells a lost `End` from a long download. Do not edit `lib.rs`: sibling item 261203-chy is changing other files of this crate, and the record belongs next to the registers.

    `deltas.json` is prettier-ignored (`--file-info` reports `ignored: true`) and prettier has no parser for `.rs`, so there is no prettier check for this task. `cargo fmt --check` is the formatter for the two Rust files.

    Commit: `test(quick-261203-chz): the session goldens name the resent End as a delta`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -p gamelib-steamlib --test golden_session && cargo test -p gamelib-steamlib --test dispatch --test mirror && cargo clippy -p gamelib-steamlib --test golden_session -- -D warnings && cargo fmt -p gamelib-steamlib --check && cd .. && G=src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session && git add -N $G/deltas.json && test "$(git diff --name-only 4c9fe3388 -- $G)" = "$G/deltas.json"</automated>
  </verify>
  <done>`golden session: compared 19 floor 19` and `delivery orders replayed 799` (or the higher reported number the floor now holds) are printed and all three tests pass. `deltas.json` is the only path under `golden/session` that differs from 4c9fe3388, and `git diff` shows only `//!` lines changed in `session.rs`.</done>
</task>

<task type="auto">
  <name>Task 3: Move the todo to completed with its Resolution</name>
  <files>.planning/todos/pending/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md, .planning/todos/completed/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md</files>
  <action>
    `git mv` the todo from `pending/` to `completed/` under the same file name. Keep its frontmatter and body as they are and append a `## Resolution (2026-12-03)` section: closed by quick 261203-chz with the commit hashes; the direction chosen (the sender resends an End once) and why the owner does not time a flag out; the correction that the flag stayed until the END of a later run of that app, not until "the next push"; that `session.rs` changed in documentation only; that the golden case is untouched and its changed expectation is in `golden/session/deltas.json`.

    State what remains, so nobody reads more into the fix: an End lost twice is logged (once per boot) and still leaves the flag until a later run of that app ends, or until GameLib restarts. A lost Begin or Aborted is still not resent.

    Both paths are under `.planning`, which prettier ignores, so there is no prettier check here. Match the wrap and tone of the other completed todos by hand.

    Commit with exactly these two paths staged: `docs(quick-261203-chz): close the rejected native in-flight push todo`. The executor does not touch `STATE.md`, `ROADMAP.md` or `BATCH.json`. The untracked `.planning/debug/`, `.planning/quick-batches/` and `.planning/quick/261114-2gg-*` paths belong to other work and are never staged.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib && F=2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md && test ! -e .planning/todos/pending/$F && grep -q '^## Resolution (2026-12-03)' .planning/todos/completed/$F && pnpm -s planning-gates</automated>
  </verify>
  <done>The todo is in `completed/` with its Resolution, `pending/` no longer holds it, and 12 of 12 planning gates pass.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar -> shell over the stdio pipe | the push carries an appId, a run token and an op; the shell validates all three (`numeric_app_id`, `MAX_TOKEN`, the op enum) and this plan changes none of that |

## STRIDE Threat Register (ASVS level 1, block on high)

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261203-chz-01 | Tampering | a resent End closes a newer live run, so the install poll stops during a native download | medium | mitigate | The resend reuses the push object with the old token and never re-reads `this.tokens`. TS case 3 pins the token, and the Rust test pins the registers in every delivery order |
| T-261203-chz-02 | Denial of service | an owner that refuses every call is sent pushes without end, or the resend holds the sidecar open at exit | low | mitigate | At most two sends per End, with no timer and no loop. TS case 2 counts them. The transport's timer is already unref'd |
| T-261203-chz-03 | Repudiation | an End that is lost twice leaves no trace | low | mitigate | The existing once-per-boot warning still fires for it and names the op and appId. One that follows an earlier warning in the same boot is not logged, as before |
| T-261203-chz-04 | Information disclosure | the warning text | low | accept | Channel, op and appId only, and the text is unchanged |
| T-261203-chz-SC | Tampering | npm/pip/cargo installs | high | mitigate | Nothing is installed. `package.json`, `pnpm-lock.yaml` and `Cargo.lock` do not change |
</threat_model>

<verification>
- The neighbour suites that drive the same table give the same counts as their baseline (8 suites, 863 passed and 116
  skipped on this host on 2026-12-03). Run from the repo root:
  `S=src/backend/storeManagers/steam; npx jest --selectProjects=Backend --runTestsByPath $S/__tests__/games.test.ts $S/__tests__/library.test.ts $S/__tests__/updateBridge.test.ts $S/__tests__/updateLaunchPrompt.test.ts $S/__tests__/verifyBridge.test.ts $S/mirror/__tests__/libraryShims.refresh.test.ts $S/session/__tests__/refreshShim.test.ts src/backend/__tests__/diPhaseGates.test.ts`.
- Write `--selectProjects=Backend` with the equals sign. Written with a space it swallows the paths and runs the whole
  backend project, where about 57 suites are already red on Windows.
- The whole crate passes once at the end: `cargo test -p gamelib-steamlib` from `src-tauri`.
- `git diff --stat` over this plan's commits lists only the `files_modified` paths. Four commits, each staged by explicit
  path. To undo a file use `git show HEAD:path > path`, not `git checkout -- path`, which triggers `pnpm install` here.
- `graphify update .` is run after the last code commit. Its output is gitignored.
- Not claimed: no live run. The rejection that matters is a lost pipe frame, which cannot be produced on demand.
</verification>

<success_criteria>
- One lost End no longer leaves the Rust owner holding an app in flight.
- A resent End never clears a newer run of the same app.
- No timer and no unbounded work is added to the sidecar.
- The recorded goldens are byte-identical, and the one changed expectation is a named delta with its reason.
- The todo is in `completed/` with its Resolution.
</success_criteria>

<output>
Create `.planning/quick/261203-chz-fix-the-todo-at-planning-todos-pending-2026-11-29-steam-nati/261203-chz-SUMMARY.md` when done.
Record the baseline counts, the RED failure of TS cases 1 to 4 and of the delta, the reported number of delivery orders, the
statement that `session.rs` changed in documentation only, and the commit hashes.
</output>
