---
phase: quick-261203-chw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs
  - src-tauri/crates/gamelib-steamsvc/tests/session_verdict_owner.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json
  - .planning/todos/pending/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md
  - .planning/todos/completed/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md
  - .planning/todos/pending/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md
  - .planning/todos/completed/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md
  - .planning/todos/pending/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md
  - .planning/todos/completed/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md
  - .planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md
  - .planning/todos/pending/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md
  - .planning/todos/pending/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md
autonomous: true

must_haves:
  truths:
    - "A signed-in account whose token slot is empty sends exactly one `Verdict(Expired)` and the policy writes nothing to the `steam_store/config` document itself"
    - "An open session that answers the connection check sends exactly one `Verdict(Healthy)` and the policy deletes nothing itself"
    - "A verdict is not sent when a sign-in or a sign-out moved the sign-in epoch after the call began, for the token read and for both CM calls of the connection check"
    - "A stored-token acquire that starts while a sign-out is still running is refused as `not-signed-in`: no token read, no logon, no verdict. The next sign-in ends that"
    - "A `logon-rejected` refusal with no usable detail is remembered as `{message: unknown}` with no eresult, and sends no verdict"
    - "The policy's state lock is free while the owner takes a verdict"
    - "All 28 recorded `session` cases stay byte for byte as recorded. The three that change are named in `session/deltas.json`, and the replay proves that only their named steps differ"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/session.rs"
      provides: "both verdicts under the epoch fence, the signed-out marker, and the kept failure with no detail"
      contains: "signed_out"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/session_verdict_owner.rs"
      provides: "five tests over a sink that does not write the flag, so a write by the policy shows in the document"
      contains: "sign_out_fence"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs"
      provides: "the delta table, the derived cases and the test that pins which steps differ"
      contains: "261203-chw"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json"
      provides: "the three documented differences from the recorded TypeScript"
      contains: "session--token-absent-sets-credentials-missing"
  key_links:
    - from: "SessionPolicy::acquire_inner and SessionPolicy::ensure_connected"
      to: "ShellSignInSink::changed (steamsvc_dispatch.rs)"
      via: "report_verdict, the one place a verdict is fenced and sent"
      pattern: "report_verdict\\("
    - from: "ShellSignInSink::changed"
      to: "registerSteamSignInChangedListener -> applySignInVerdict (src/backend/storeManagers/steam/session/signInFrames.ts)"
      via: "the existing ack-less steamSignInChanged frame: the owner writes the flag and publishes only when the flag moved"
      pattern: "steamSignInChanged"
---

<objective>
Close the three session-policy todos of `gamelib-steamsvc`:

1. `2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict` (medium)
2. `2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict` (minor)
3. `2026-12-02-steam-logon-rejected-without-detail-records-no-failure` (minor)

**Checked against `4c9fe3388`. All three describe the code as it is, and each needs a correction.**

| todo | what is true | what the todo leaves out |
|---|---|---|
| 1 | `acquire_inner` writes `credentialsMissing: true` itself and sends nothing | The write is not fenced either: a sign-in or sign-out that lands during the token read still gets the flag (measured). The fence the todo asks for is not enough on its own, see below |
| 2 | `ensure_connected` deletes the flag itself and sends nothing | Nothing in production calls `SessionPolicy::ensure_connected`. Only tests do, and the TypeScript callers went in 90-17. A latent trap, not a live one |
| 3 | `note_logon_rejected` returns early with no detail | "The facade always attaches the detail" is not quite so: it asks for it in a second message after the refusal, and a sign-out or another logon's success in between clears it. Both say the credential is not known to be bad, so "no verdict" is the right direction |

The TypeScript original is gone: `rustSession.ts` was deleted in 90-17 (`b6ab6264e`). Its recordings stay as parity evidence.

**Decisions.**

- **The owner writes the flag, nobody else in the session policy.** The owner is `applySignInVerdict` in the sidecar, until
  Phase 94. The path is live today for a refused credential: `SignInSink::changed`, then the `steamSignInChanged` frame, then
  `signInFrames.ts`. Keeping the direct write next to the verdict would break it: the owner compares the verdict with the
  flag, a flag that is already set answers `unchanged`, and `unchanged` publishes nothing.
- **Every call sends its verdict; the owner drops one that changes nothing.** `acquire` already does this with `Healthy` on every
  grant. `signInFrames.test.ts` pins that an unchanged verdict records nothing and publishes nothing, so there is no
  publish per call. Reading the flag in the policy to send less would race an owner that is about to set it.
- **A sign-out in progress refuses a stored-token acquire.** `sign_out` moves the epoch first, then deletes the token, and
  deletes `isLoggedIn` and the flag last. An acquire that starts in between sees `isLoggedIn`, reads an empty slot, and its
  epoch is current, so its verdict passes the fence. Until now `sign_out` deleted the flag after the policy's own write.
  With the owner in another process its write can land after that delete, and a set flag beats "signed out" in the
  renderer, so a signed-out account would show "sign in again". The policy therefore remembers that a sign-out began, under
  the same lock as the epoch. The same marker stops such an acquire from logging on with the old account's token.
- **An unknown refusal is not judged.** No detail means no evidence about the credential.

**Not fixed here, and filed by Task 3.** The owner sets the flag and then publishes. Since 85-17 the flag reaches the renderer
only after the shell has written it to disk, while the publish is relayed at once. The sign-in row can therefore
redraw with the old flag, and nothing redraws it when the flag lands. That is true today for every verdict of Epic, GOG,
Amazon and Steam, and it is renderer or shell work, not the session policy. Until it is fixed the row may still wait for
the next redraw of the Library, for example the end of a Refresh. For the same reason the general "Steam sync failed"
notice can show beside it for a moment, as it already can for a refused credential.

Also left as it is: a sign-in that completes between the epoch check and the send. It is microseconds wide, the refused-logon
path has it too, and the sign-in's own persona logon sends `Healthy` after it.

Purpose: one owner for the "Steam sign-in expired" flag, told about every change, and never by a logon of another account.

Output: `session.rs`, one new test file with five tests, three documented golden deltas, three todos closed, one filed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md
@.planning/todos/pending/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md
@.planning/todos/pending/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md
@src-tauri/crates/gamelib-steamsvc/src/session.rs
@src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs

Sibling 261203-chx edits `signin.rs` of the same crate. This plan does not touch that file, its tests or `signin_harness`, and
neither needs the other. Take the crate's test counts from Task 1's step 0, not from this plan.

Measured while planning (2026-12-03, this Windows machine, HEAD `4c9fe3388`):
- `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`: 156 passed, 0 failed. `golden_session` is 7 of them.
- The whole change was tried in a copy outside the repo. Only three golden cases moved, the three named below. No other
  family moved. The five new tests failed on the old source and passed on the new one, and the sign-out test still failed
  with the marker taken out. Pinned clippy (1.99.1) had no warning for the crate. The copy is deleted: write the code from
  this plan.
- `cargo fmt -p gamelib-steamsvc --check` is clean. Prettier has no parser for Rust and ignores `.planning/` and
  `src-tauri/crates/gamelib-steamsvc/tests/fixtures` (`npx prettier --file-info`), so no task here carries a prettier check.
- `signInFrames.test.ts`, `verdict.test.ts` and `outcomes.test.ts`: 105 passed. They are the owner's half and do not change.
- `pnpm -s planning-gates`: 12/12 in 104 s.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An absent token is one fenced verdict for the owner, and a sign-out in progress judges nothing</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/session.rs, src-tauri/crates/gamelib-steamsvc/tests/session_verdict_owner.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json</files>
  <read_first>
    - `session.rs`: the module header, `PolicyState`, `acquire_inner`, `report_verdict`, `sign_out_fence`, `note_signed_in`.
    - `signin.rs`, read only: `sign_out` (the order: fence, CM logout, token delete, then the three config deletes) and the commit block of `run_finalize` (`isLoggedIn`, the flag, `note_signed_in`, `SignedIn`).
    - `tests/session_signout_during_token_read.rs`: a token source that moves the policy during its read. `tests/common/mod.rs`: `ScriptedCm` (`before_reply`, `finish`), `RecordingConfig::document`, `Case`, `Step`.
    - `tests/golden_signin_credentials.rs`: `Delta`, `DELTAS`, `replayed_case` and `the_documented_deltas_are_exactly_those_this_replay_treats_differently`, the form to copy. `signin_credentials/deltas.json` for the form of a reason.
    - The goldens `session--token-absent-sets-credentials-missing` and `session--logon-rejected-credential` (never edit a recorded case).
    - `src/backend/storeManagers/steam/session/signInFrames.ts` and `src/backend/signInProbe/verdict.ts`, read only: the owner.
  </read_first>
  <behavior>
    New file `tests/session_verdict_owner.rs`, every test `#[tokio::test(start_paused = true)]`. Its sink records the changes and does NOT apply them to the document, so a write by the policy itself shows. Every check also asserts that `ScriptedCm::finish` reports nothing and that the sink was never blocked (see the action).

    - `an_absent_token_sends_one_expired_verdict_and_writes_nothing_itself`. Signed in, the slot answers empty. `acquire("user-install")` is refused as `token-absent`, the changes are exactly `[Verdict(Expired)]`, and the document equals the seed.
    - `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent`. Two rows: during the token read the policy's `note_signed_in` runs, or its `sign_out_fence`. The slot answers empty. No change is sent and the document equals the seed. (Task 2 adds the rows of the connection check.)
    - `an_acquire_that_starts_while_a_sign_out_runs_reads_no_token_and_judges_nothing`. `sign_out_fence()` has run and the document still says `isLoggedIn`. With an empty slot and with a stored token: `acquire` is refused as `not-signed-in`, with no token read, no CM call, no change and an untouched document. Then `note_signed_in()` after the fence: an acquire over an empty slot is `token-absent` again with one `Verdict(Expired)`, so the marker ends with the next sign-in.

    `golden_session.rs`:

    - `session--token-absent-sets-credentials-missing` is replayed as a documented delta of step 0. The recorded config of that step does not change: the owner stand-in of the replay now writes the flag.
    - `the_documented_deltas_are_exactly_those_this_replay_treats_differently`, as in the sibling goldens.

    RED on the unfixed source: the three new tests and the replay of that case.
  </behavior>
  <action>
Step 0, the baseline before any edit, from `src-tauri`: `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`. Put the passed and
failed counts in your SUMMARY; the later runs are compared with them.

RED. Write the test file. Its module doc names the todo and says who owns the flag and why the sink here must not write it.
The rig is small: a seeded `RecordingConfig`, a `ScriptedCm`, a token source that counts its reads, answers a fixed value
and can run a callback on the policy during the read, and the sink. The sink answers one more question on every change: it
asks the policy something that takes its lock (`held_count`) from another thread and waits at most 5 s for the answer, and
counts a timeout. That is the assertion that no lock is held while the owner works, and it fails instead of hanging. Use
the synthetic values of the goldens only.

`golden_session.rs`: the table with one row (the case, `261203-chw`, step 0), `replayed_case` over the loaded cases, and the
replay calls it. Derive step 0, never by hand: its `outcomes` become those of step 0 of `session--logon-rejected-credential`,
the same account and the same verdict from a refused credential. Assert first what that rests on: the recorded outcomes of
the case are empty, the borrowed first entry is the `applySignInVerdict` call with `expired` and the result `latched`, and the two steps
recorded the same config document. Extend the module doc.

`session/deltas.json` is a new file: one key now, 2-space indentation, trailing newline. The reason names Quick 261203-chw and says:
an absent token is a verdict for the sign-in probe owner, who sets the flag and publishes; the recorded TypeScript set the
flag itself and told nobody, which is the defect the case recorded; the document after the step is the recorded one, written by
the owner; which step differs and which recording the expectation comes from; `rustSession.ts` was deleted in 90-17, so the
case is never re-recorded and this delta is its record. Do not edit a recorded case or `MANIFEST.json`.

Run both files, keep the failing assertion lines for the SUMMARY, and commit:
`test(quick-261203-chw): pin an absent Steam token as a verdict for the flag's owner`.

GREEN, in `session.rs` only:
- The absent branch of `acquire_inner` sends `Outcome::Expired` through `report_verdict` with the epoch captured before the token read, in
  place of its config write. The warning line and the `token-absent` refusal stay. The `Json` import goes when nothing uses it.
- `PolicyState` gets `signed_out: bool`: a sign-out began and no sign-in has completed since. `sign_out_fence` sets it and
  `note_signed_in` clears it, each in the same lock as its epoch bump.
- `acquire_inner` checks it inside the lock that captures the epoch and the generation, for a stored-token acquire only, and
  answers `NotSignedIn`. A check before that lock would let a fence in between hand the acquire a fresh epoch.
  `acquire_with_token` does not check it: the sign-in that calls it holds its own token.
- Comments. The module header says that the policy sends verdicts and the owner alone writes `credentialsMissing`, and why not both (a
  flag already set makes the owner's verdict `unchanged`, which publishes nothing). It lists the marker in the state
  paragraph, and says the epoch is captured when an acquire starts, not only a logon. The field's doc says why `isLoggedIn`
  is not enough: the sign-out deletes it only after the token is gone.

Nothing here adds a task, a timer or a spawn. Do not touch `signin.rs`, `ports.rs`, the shell or anything under `src/`.

Run the tests, then commit:
`fix(quick-261203-chw): an absent Steam token is a verdict, and a running sign-out judges nothing`.
If a stray edit needs undoing, use `git show HEAD:<path> > <path>`, not `git checkout -- <path>`: the husky post-checkout hook
runs `pnpm install`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test session_verdict_owner --test golden_session --test golden_signout --test golden_refresh --test session_signout_during_token_read --test signin_token_store_failure   # EXPECT 0 failed; session_verdict_owner 3 passed, golden_session one more than in step 0, the others as in step 0</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/session/__tests__/signInFrames.test.ts src/backend/signInProbe/__tests__/verdict.test.ts   # EXPECT 0 failed: the owner latches, records and publishes an expired verdict once and does nothing for a repeat. Unchanged files: this is the far end of the path</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser and ignores deltas.json (both measured)</automated>
  </verify>
  <done>The policy reports an absent token through `report_verdict` and writes nothing. A sign-in or a sign-out during the read drops the verdict, and an acquire during a sign-out neither reads the token nor judges it. The RED lines are quoted in the SUMMARY. Two commits.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The open session sends a healthy verdict, and a refusal without a detail is remembered</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/session.rs, src-tauri/crates/gamelib-steamsvc/tests/session_verdict_owner.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json</files>
  <read_first>
    - `session.rs` as Task 1 left it: `ensure_connected`, `note_logon_rejected`, `LogonFailure`, `is_credential_refusal`.
    - `refresh.rs`, read only: `Run::refused`, the one reader of `logon_failure()`.
    - The goldens `session--ensure-connected-open`, `session--ensure-connected-closed-acquires` and `session--logon-rejected-without-detail`.
  </read_first>
  <behavior>
    More tests in `tests/session_verdict_owner.rs` (5 in the file after this task), with the same checks:

    - `an_open_session_sends_one_healthy_verdict_and_deletes_nothing_itself`. The seed holds `credentialsMissing: true`, and both CM calls answer connected. `ensure_connected()` is true, the changes are exactly `[Verdict(Healthy)]`, the document equals the seed, and the token slot was not read.
    - `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent` gets four more rows: `note_signed_in` or `sign_out_fence` runs while `steamcm_session_status` is in flight, or while `steamcm_session_ensure_connected` is (`ScriptedCm::before_reply`). `ensure_connected()` is still true, nothing is sent and the document equals the seed.
    - `a_refused_logon_without_a_detail_is_remembered_as_unknown_and_judged_as_nothing`. Rows for the CM's `{ok: false, refusal: "logon-rejected"}` with no `logonFailure` member, with `null`, with a text instead of an object, and with an empty object (the control: it passes today). Each is refused as `logon-rejected`, `logon_failure()` is `{message: "unknown", eresult: None}`, no change is sent and the document equals the seed.

    `golden_session.rs`: two more rows in the table, `session--ensure-connected-open` (step 0) and `session--logon-rejected-without-detail` (step 1).

    RED on the source Task 1 leaves: the open-session test, the new rows of the overtaken test, the first three rows of the refusal test, and the replay of the two cases.
  </behavior>
  <action>
Two pairs of commits, one behaviour each. Keep the failing lines of both RED runs for the SUMMARY.

First the open session (todo 2).

RED: the open-session test, the four rows, and the delta of `session--ensure-connected-open`. Derive step 0 from step 0 of
`session--ensure-connected-closed-acquires`: the same `ensureConnected` that ended connected, whose one outcome is the
`applySignInVerdict` call with `healthy` and the result `unchanged`, because that seed holds no flag. Assert that, that this case's
recorded outcomes are empty, that its seed does hold the flag, and that both steps recorded the same config document. Then take the
outcomes with the result word `cleared`, the owner's word for a healthy verdict over a set flag (`verdict.ts`). No recording
holds that word, so say in the module doc that this one label is named and not borrowed. Add the key to `deltas.json` in sorted order.
The reason says what Task 1's says, for this direction, and that nothing in production calls this method today. Commit:
`test(quick-261203-chw): pin an open Steam session as a healthy verdict for the flag's owner`.

GREEN, in `ensure_connected`: capture the epoch before the configure gate and the first CM call, and on a connected answer send
`Outcome::Healthy` through `report_verdict` in place of the config delete. The closed branch stays: `acquire` sends its own verdict,
so one call never sends two. The doc comment says the owner clears a stale flag, that a verdict which changes nothing is the owner's to
drop (as after every grant), and that the method has no production caller today. Commit:
`fix(quick-261203-chw): an open Steam session sends a healthy verdict instead of deleting the flag`.

Then the refusal without a detail (todo 3).

RED: the refusal test and the delta of `session--logon-rejected-without-detail`. Assert that step 1 recorded a null failure. The
expected failure is an object with the message `unknown` and no eresult. No recording holds it: it is the word
`note_logon_rejected` already uses for a detail with no kind, and the reason in `deltas.json` says so. Step 0 does not change: the
reply is the same and no verdict is sent. Commit:
`test(quick-261203-chw): pin a refused Steam logon that carries no detail`.

GREEN, in `note_logon_rejected`: no early return. A detail that is missing, null or not an object reads as the message `unknown` with no
eresult, which `is_credential_refusal` already answers with no. The doc comment says when a detail can be missing (the facade
asks for it after the refusal, and a sign-out or another logon's success in between clears it) and why that is not
judged: neither says the credential is bad. Commit:
`fix(quick-261203-chw): a refused Steam logon with no detail is remembered as unknown`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT the step 0 passed count plus 6 (5 in session_verdict_owner, 1 in golden_session), 0 failed</automated>
    <automated>! (grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamsvc/src/session.rs | grep -nE 'config[[:space:]]*\.(set|delete)\(')   # EXPECT exit 0 and no output: the session policy writes no config key</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser and ignores deltas.json (both measured)</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short   # EXPECT no warning line that names gamelib-steamsvc</automated>
    <automated>cd src-tauri && cargo test -j 2 --bin gamelib-shell steamsvc_dispatch   # EXPECT 0 failed. The shell takes long to build: start it with run_in_background and wait for it</automated>
    <automated>out=$(git log --format= --name-only --grep='quick-261203-chw' -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden) && test "$(printf '%s\n' "$out" | sort -u)" = src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json   # EXPECT exit 0 after the commits: no recorded case and no MANIFEST.json</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcSession.oracle.test.ts src/backend/storeManagers/steam/session/__tests__/signInFrames.test.ts   # EXPECT 0 failed: the manifest check accepts the new deltas.json, and a healthy verdict with no flag set publishes nothing</automated>
  </verify>
  <done>The session policy writes no config key. Both directions of the flag go to the owner as fenced verdicts, and a caller told `logon-rejected` can always ask why. `session/deltas.json` has three keys, and the replay proves that only their named steps differ. The RED lines are quoted in the SUMMARY. Four commits.</done>
</task>

<task type="auto">
  <name>Task 3: Close the three todos and file the push-order finding</name>
  <files>.planning/todos/pending/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md, .planning/todos/completed/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md, .planning/todos/pending/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md, .planning/todos/completed/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md, .planning/todos/pending/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md, .planning/todos/completed/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md, .planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md</files>
  <read_first>
    - `.planning/todos/completed/2026-12-02-steam-token-failed-clear-and-write-are-silent.md`: the form of the Resolution section.
    - `Skill("gamelib-conventions")`, the todo frontmatter section.
    - For the new todo, check each claim before you write it: `src-tauri/src/sidecar.rs` (the `frontendMessage` arm and the store-frame arm of the stdout reader), `src-tauri/src/store_native.rs` (`install_renderer_push`), `src-tauri/src/engine_dispatch.rs` (`AFTER_STORE_CHANGES`), `src/common/signInState.ts` (`resolveSignInState`), `src/frontend/helpers/signInInputs.ts` (the module doc) and `src/frontend/state/libraryState.ts` (`registerLibraryStoreFollowers`).
  </read_first>
  <action>
Move the three todos with `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/`, same file names, frontmatter and body
unchanged, and append to each a section headed `## Resolution (2026-12-03)`. Plain sentences, and only what was run.

- Absent token: quick 261203-chw and its Task 1 fix commit. The policy sends the verdict, and the owner in the sidecar sets the flag,
  records and publishes. Where the todo was not exact: the old write was not fenced either, and the fence alone was not
  enough, because an acquire that starts while a sign-out runs has a current epoch and finds an empty slot. Say how the
  marker closes it, and that it also stops such an acquire from logging on with the old token. Say that the renderer's row can still
  wait for a redraw, and name the new todo.
- Open session: the same quick task and its fix commit. Nothing in production called the method, so this was a latent trap and
  still has no live path; what a user sees is unchanged.
- Refusal without a detail: the same quick task and its fix commit. When the detail can be missing, and why it is not judged.

All three: the recorded cases are kept as the TypeScript wrote them and the differences are in `session/deltas.json`; the evidence
(RED lines, counts after); and what is owed because it was not run: an empty Keychain slot on a signed-in account in the
running app, on any OS.

File `.planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md`. Frontmatter: `created`, `title`,
`area: ui`, `files`, then `severity: medium`, `platform: any`, `ready: code`, in that order, bare and lowercase. Write only what the
code confirms when you read it, and say that it was read and not seen in the running app:
- the owner sets the flag and publishes the outcome map straight after it. The shell relays the outcome push from its stdout
  reader at once. The flag goes to the store worker, is written to disk with a sync, and is pushed to the renderer after that
  (85-17), so the outcome push normally arrives first;
- the Library sign-in row, the Login tiles and the Steam install dialog redraw on the outcome map and read the flag from the
  renderer's store copy. An `expired` outcome without the flag reads as `unknown` and shows nothing. A `healthy` outcome with the
  flag still set keeps the row. Nothing redraws them when the flag lands; only the library arrays follow their stores;
- it concerns Epic, GOG, Amazon and Steam (Humble's flag travels in its own push), and the module doc of `signInInputs.ts` still says
  the flag is there before the outcome;
- the Library's "Steam sync failed" notice has the same gap: it is hidden for an expired sign-in by the flag alone;
- two ways to fix it, both with a pattern in the code: follow the four flags as `registerLibraryStoreFollowers` follows the library
  stores, or queue this push behind the store changes as `AFTER_STORE_CHANGES` does for `wineVersionsUpdated`.
If reading the code shows a claim is wrong, leave it out. If the whole finding falls, file nothing and say so in the SUMMARY.

Do not touch the other pending Steam todos. Commit:
`docs(quick-261203-chw): close the three Steam session policy todos and file the push-order finding`.
After it run `graphify update .` (CLAUDE.md, after code changes) and report its result. Do not push, and do not write STATE.md,
ROADMAP.md or BATCH.json.
  </action>
  <verify>
    <automated>for t in 2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict 2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict 2026-12-02-steam-logon-rejected-without-detail-records-no-failure; do test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" || { echo "not closed: $t"; exit 1; }; done   # EXPECT exit 0 and no output</automated>
    <automated>python .planning/todos/todo-frontmatter-gate.py   # EXPECT a line starting with OK, under a second</automated>
    <automated>pnpm -s planning-gates   # EXPECT "12/12 planning gates passed."; run with a 300000 ms timeout (104 s measured). Every path this task writes is under .planning/, which prettier ignores (measured), so it carries no prettier check</automated>
  </verify>
  <done>The three todos are in `completed/` with a Resolution that names what was run and what is owed, the push-order finding is in `pending/` with its three triage keys (or the SUMMARY says why it was not filed), planning-gates is 12/12, and the commit is made.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| OS password store -> session policy | an empty slot, at any time, including while another account signs in or out |
| Steam CM client -> session policy | a refusal may come with no account of why |
| shell -> sidecar (`steamSignInChanged`) | an ack-less frame: a label and an outcome word, checked by a strict schema on arrival |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-chw-01 | Spoofing | a verdict about one account reaching another | medium | mitigate | `report_verdict` is the only sender. The epoch is captured before the first await of each call. Six rows of `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent` |
| T-chw-02 | Elevation of privilege | an acquire during a sign-out logs on with the old token, or marks the signed-out account expired | medium | mitigate | the `signed_out` marker, checked in the lock that captures the epoch, and its test with an empty slot and with a stored token |
| T-chw-03 | Denial of service | the state lock held while the frame is written, so the owner's next call into the policy waits | low | mitigate | the lock is released before the send. The sink of the new tests calls the policy from another thread within a bound |
| T-chw-04 | Information disclosure | a token in a verdict, a kept failure or a log line | low | mitigate | a verdict is one of three words, and a failure with no usable detail holds the fixed word `unknown`, never the value that came. No log line gains an argument |
| T-chw-05 | Repudiation | a frame lost because no sidecar runs, so the flag is not set | low | accept | it costs a status push, never a state: the boot probe and the next acquire read the same empty slot and send the verdict again. A refused credential already relies on this |
| T-chw-SC | Tampering | package installs | low | accept | nothing is installed: no manifest and no lockfile changes |
</threat_model>

<verification>
- The whole crate is at the step 0 count plus 6, with no failure, and every golden family other than `session` is untouched.
- `session/deltas.json` is the only path under `tests/fixtures/golden` in this task's commits.
- The session policy has no config write left. The flag has one writer for verdicts, the owner, and the sign-in and the sign-out of
  `signin.rs` still delete it as recorded.
- The owner's jest suites pass with no change to them.
- Each behaviour has a failing test committed before its fix.
</verification>

<success_criteria>
- A signed-in account with an empty token slot reaches the sign-in probe owner as one `expired` verdict, and the owner sets the flag
  and publishes.
- No verdict about an older sign-in reaches the owner, and a sign-out in progress cannot leave the flag on a signed-out account.
- After a `logon-rejected` refusal `logon_failure()` answers until the next acquire or sign-out, with or without a detail from the CM.
- Three todos are in `completed/` with their Resolutions, and the push-order finding has its own todo.
</success_criteria>

<output>
Create `.planning/quick/261203-chw-fix-the-three-session-policy-todos-at-planning-todos-pending/261203-chw-SUMMARY.md` when done.
</output>
</content>
</invoke>
<invoke name="Bash">
<parameter name="command">cd /c/Users/grays/Projects/GameLib; P=.planning/quick/261203-chw-fix-the-three-session-policy-todos-at-planning-todos-pending/261203-chw-PLAN.md; R=$(ls ~/.claude/gsd-core/bin/*.cjs | head); echo "$R"; node ~/.claude/gsd-core/bin/gsd-tools.cjs query frontmatter.validate "$P" --schema plan 2>&1 | head -20; node ~/.claude/gsd-core/bin/gsd-tools.cjs query verify.plan-structure "$P" 2>&1 | head -40; ! (grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamsvc/src/session.rs | grep -nE 'config[[:space:]]*\.(set|delete)\('); echo "gate on unfixed exit $?"; git status --short | head