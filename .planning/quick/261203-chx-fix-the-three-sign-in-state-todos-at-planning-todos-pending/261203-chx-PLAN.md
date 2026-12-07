---
phase: quick-261203-chx
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs
  - src-tauri/crates/gamelib-steamsvc/tests/signin_finalise_settles.rs
  - src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs
  - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
  - src-tauri/crates/gamelib-steamsvc/tests/signin_token_store_failure.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/deltas.json
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signout/deltas.json
  - src-tauri/src/steamsvc_dispatch.rs
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/frontend/screens/Login/components/SteamLogin/index.tsx
  - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
  - .planning/todos/pending/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md
  - .planning/todos/completed/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md
  - .planning/todos/pending/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md
  - .planning/todos/completed/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md
  - .planning/todos/pending/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md
  - .planning/todos/completed/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md
  - .planning/todos/pending/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md
  - .planning/todos/pending/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md
autonomous: true

must_haves:
  truths:
    - "A QR or credential poll answers `done` only once the sign-in is committed and its finalise has settled, and always with a username that is not empty. The window is never told `done` and then `error`"
    - "While the finalise runs a poll answers `waiting` with `approved: true`, and the session state stays `waiting`. A poll before the approval answers a plain `waiting`"
    - "On `approved` the window does what it did on a `done` without a username: it shows that the sign-in is being completed, keeps polling, and the 110 s QR refresh does not restart the flow"
    - "A token store that never answers the write ends the sign-in after a fixed bound: the poll (or the guard submit) is told it failed, the user gets the existing not-saved dialog, and a write that lands later is deleted again"
    - "After a sign-out both session states are `waiting`, so a credential poll before any start answers `waiting`"
    - "A failed start whose reply names a flow cancels that flow: a credential start with an unusable status, and a QR start without a challenge"
    - "What 261203-7fx, 261203-a4k and 261203-a4l fixed still holds: a superseded flow writes nothing, a failed start leaves `error`, an unconfirmed token is not a sign-in"
    - "No recorded golden case and no MANIFEST.json changes. Every difference is a key in a deltas.json and its expected steps are derived from the recordings"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/signin.rs"
      provides: "approved replies, the bounded token write, the sign-out reset and the cancel of a failed start's flow"
      contains: "TOKEN_WRITE_BOUND_MS"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/signin_finalise_settles.rs"
      provides: "the poll while the finalise runs, the store that never answers, the empty persona name"
      contains: "approved"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signout/deltas.json"
      provides: "the documented difference of the six sign-out recordings"
      contains: "261203-chx"
    - path: "src/frontend/screens/Login/components/SteamLogin/index.tsx"
      provides: "the window's two polls reading `approved`"
      contains: "poll.approved"
  key_links:
    - from: "SignIn::poll_qr and SignIn::poll_credentials"
      to: "SteamLogin startQRFlow and startCredPoll"
      via: "QrReply::to_wire / CredentialReply::to_wire -> steamPollQR / steamPollCredential -> poll.approved"
      pattern: "poll\\.approved"
    - from: "SteamLogin, the QR poll"
      to: "qrRefreshTimerRef"
      via: "clearQrRefreshTimer on `approved`: without it the 110 s refresh starts a newer flow and supersedes the sign-in that is finishing"
      pattern: "clearQrRefreshTimer\\(\\)"
    - from: "SignIn::run_finalize"
      to: "finalize_in_background and wait_settle_loop"
      via: "the memo settles with an error when the store does not answer, so both existing readers record and answer `error` unchanged"
      pattern: "TOKEN_WRITE_BOUND_MS"
---

<objective>
Close the three sign-in state todos of `gamelib-steamsvc`, all in `signin.rs`:

1. `2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md` (medium)
2. `2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md` (minor)
3. `2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md` (minor)

All three are live at `4c9fe3388`. What was found while checking them against the code and the window:

**Todo 1 is right about the defect, and its fix note alone would break sign-in.** It says: answer `waiting` until the finalise
settles. The window (`SteamLogin/index.tsx`) uses the early `done` without a username as its only sign that the user approved:

| on `done` with no username | if it became a plain `waiting` |
|---|---|
| QR: clears the 110 s refresh timer | the refresh restarts the flow during the finalise. A newer start supersedes the older one, so the token is deleted, or (after the commit) the username never reaches the window |
| QR: shows "QR scanned. Completing sign-in..." | the spent code stays on screen |
| credentials: shows "Approved. Completing sign-in..." | the code form stays. A code typed there goes to a flow the CM has already dropped, and the window says the sign-in expired while it succeeds |

So the poll answers `waiting` **with `approved: true`** while the finalise runs. `done` then has one meaning: signed in, with
the username. It is one added optional field on the two poll replies; nothing else on the wire changes.

**The window keeps polling until the finalise settles** (`setInterval`, stopped by `done`, `error`, a tab change or closing).
It needs a username that is not empty: on an empty one it waits for ever. `resolve_profile` can produce one, because the CM
client reads Steam's persona name with protobuf's empty default (`gamelib-steamcm/src/vent.rs`).

**The finalise is not bounded today.** After the commit every step is (configure 10 s, logon 35 s, persona 5 s). The token write
is not: reads of the Keychain have a 45 s bound, writes have none (`info_secrets.rs`, `keyring_write_account`). A store that
never answers leaves the window on "Completing sign-in..." for ever. The bound goes into `run_finalize`, where the failed
write of 261203-a4l already has its answer, its log line and its dialog.

**Todo 2: reset both to `waiting`, as it says.** No window can be polling a credential attempt across a sign-out: the one
caller of `logoutSteam` is the Login tile, which is behind the modal sign-in dialog.

**Todo 3 is correct but not reachable from today's CM client,** whose credential start answers `guardRequired` or `waiting` only
(`CredStarted`). The same gap in `start_qr` is reachable: a reply with a flow id and an empty challenge URL (the protobuf
default again) fails the start and leaves the flow polling Steam for 120 s. Same line, same fix, so both are closed here.

Purpose: the window is told "signed in" once, when it is true, and no sign-in state or flow is left over.

Output: the poll contract on both sides of the wire, a bounded token write, two small state fixes, documented golden deltas,
three todos closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md
@.planning/todos/pending/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md
@.planning/todos/pending/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md
@.planning/quick/261203-a4k-fix-the-two-sign-in-state-todos-at-planning-todos-pending-20/261203-a4k-SUMMARY.md
@.planning/quick/261203-a4l-fix-the-two-token-store-todos-that-share-one-root-at-plannin/261203-a4l-SUMMARY.md
@src-tauri/crates/gamelib-steamsvc/src/signin.rs

This plan names functions, not lines. Sibling 261203-chw edits `session.rs` of the same crate and may have run first; nothing
here depends on it.

Measured while planning (2026-12-03, this Windows machine, HEAD `4c9fe3388`):
- `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`: 156 passed, 0 failed (`signin_superseded_poll` 10,
  `signin_token_store_failure` 7, `golden_signin_qr` 4, `golden_signin_credentials` 5, `golden_signout` 6). Build with `-j 2`:
  parallel rustc runs out of memory here. If 261203-chw landed first, take your own baseline.
- `steamLoginPollLifecycle.test.tsx` is 23 passed with `--testTimeout=60000` and took 167 s with other work running. With jest's
  default 5 s it went red on time alone: one slow case hit the limit and 13 more fell with it. Always pass the flag and give
  the command a 600000 ms timeout. The other three test files of that folder: 40 passed.
- `pnpm -s check:ipc-contract` is clean. The IPC snapshot is generated by `pnpm gen:ipc-contract` from `nativeChannels.json`.
- prettier sees `native.ts`, `nativeChannels.json`, the window and its test (`"ignored": false`). It ignores `deltas.json`,
  `ipcSchemaSnapshot.json` and `.planning/`, and has no Rust parser.
- `cargo fmt -p gamelib-shell --check` is not clean at baseline (a generated file), so `steamsvc_dispatch.rs` is checked with
  `rustfmt` by path.

If a stray edit needs undoing, use `git show HEAD:<path>` redirected to the path, not `git checkout -- <path>`: the husky
post-checkout hook runs `pnpm install`. Do not touch STATE.md, ROADMAP.md or BATCH.json, and do not push.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A poll says done only when the sign-in has settled, from the state machine to the window</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/signin.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_finalise_settles.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_token_store_failure.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/deltas.json, src-tauri/src/steamsvc_dispatch.rs, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/Login/components/SteamLogin/index.tsx, src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx</files>
  <read_first>
    - `signin.rs`: the module header, `QrReply`, `CredentialReply`, `State`, `record_if_live`, `read_flow_status`, `finalize`, `finalize_in_background`, `wait_settle_loop`, `poll_qr`, `poll_credentials`.
    - `golden_signin_qr.rs` and `golden_signin_credentials.rs`: the `Delta` table, `replayed_case`, the test that `deltas.json` and the replay name the same cases, and the test that replays `signin_qr--start-poll-done` on its own.
    - `signin_harness/mod.rs`: `Harness`, `OrderedToken::hold_write`, `compare_step`. `signin_token_store_failure.rs`: the entry builders, the model for the new test file.
    - `SteamLogin/index.tsx`: `startCredPoll`, `startQRFlow`, `clearQrRefreshTimer`, the two "Completing sign-in" renders. `authState.ts`: `steamLogin`.
    - `steamLoginPollLifecycle.test.tsx`: the cases that mock a `done` without a username.
  </read_first>
  <behavior>
    New file `tests/signin_finalise_settles.rs`, `#[tokio::test(start_paused = true)]`:

    - `a_poll_answers_done_only_once_the_sign_in_has_settled`, rows QR poll and credential poll (a guard-required start, approved on the phone). Status read `waiting`: the poll answers exactly `{"status":"waiting"}`. Status read `done` with the token write held: the poll answers exactly `{"status":"waiting","approved":true}`, the family's state in `view()` is `waiting`, the slot is finalising. A second poll answers the same and makes no call at all. No `isLoggedIn` yet. After the write lands: `{"status":"done","username":<persona>}`, and one `isLoggedIn`.

    Existing Rust tests whose expectation changes, and only this one value in each: a poll that used to answer `{"status":"done"}` with no username now answers `{"status":"waiting","approved":true}`. `signin_superseded_poll.rs`: the two "finalising" tests (QR, credentials). `signin_token_store_failure.rs`: the rows check of the superseded finalise, the first replies of the QR and credential poll rows in `a_sign_in_whose_token_write_fails_is_not_signed_in`, and the first reply in `a_second_attempt_whose_write_lands_signs_in`.

    Goldens, one rule for both families, derived from the recording: in the reply of a poll step (also the two-poll array) a `{"status":"done"}` with no username becomes `{"status":"waiting","approved":true}`; in a step's recorded `qr` and `cred` state a `{"status":"done"}` with no username becomes `{"status":"waiting"}`. Nothing else moves; `qrLastLogged` keeps its recorded `done`. Computed from the fixtures, the steps that differ are:

    | signin_qr case | steps | signin_credentials case | steps |
    |---|---|---|---|
    | done-clears-credentials-missing | 1 | guard-required-approve-only | 2 |
    | done-without-account-name-or-steam-id | 1 | guard-submit-overlapping-poll | 1 |
    | done-without-username-first | 1, 2 | overlapping-polls-finalise-once | 1 |
    | newer-attempt-after-commit-keeps-account | 1 | persona-timeout-fallback | 1, 2 |
    | overlapping-polls-finalise-once | 1 | poll-done-without-username-first | 1, 2 |
    | persona-acquire-refused | 1 | signout-before-userdata | 1 |
    | persona-timeout-fallback | 1, 2 | | |
    | signout-before-token-write-lands | 1 | | |
    | signout-during-finalise | 1 | | |
    | start-poll-done | 3 | | |
    | superseded-by-newer | 1 | | |
    | token-write-fails-still-signs-in | 1 (its a4l steps 1, 2, 3 stay) | | |
    | two-read-failures-then-recover | 7 | | |

    `superseded-poll-answers-done-for-newer` keeps its 7fx steps 2 and 3 and needs no new rule.

    Window, `steamLoginPollLifecycle.test.tsx`:

    - The three cases that mock a bare `done` mock `{ status: 'waiting', approved: true }` instead and keep their assertions: the auto-refresh does not restart an approved flow, the approved state stays until the username, approving from the approval view shows the approved state.
    - New: a QR sign-in that fails after the approval shows the completing text first, then starts a fresh code, and `steamLogin` is never called.
    - New: a credential sign-in that fails after the approval shows the approved text first, then returns to the form with `SIGN_IN_ENDED_MESSAGE`, and `steamLogin` is never called.

    RED on the unfixed source: the new Rust test, the updated expectations, both golden replays, and the five window cases.
  </behavior>
  <action>
Step 0, baseline: run the crate tests and
`cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short` from `src-tauri`, and the window tests as in
the verify block. Put the counts in your SUMMARY.

RED, tests only:

(a) `signin_harness/mod.rs`: move the `Delta` struct and the body of "the documented deltas are exactly those this replay treats
differently" there as one function (family, delta table, a closure that derives the replayed case), because `golden_signout`
needs a third copy in Task 3. `Delta` names a list of quick tasks instead of one, and the check wants each of them in the
reason. Put the derivation rule of the behavior block next to it as a function from a case to a case.

(b) The two golden replays apply that rule as the last step of `replayed_case`, after the existing derivations, which assert on the
raw recording. The test that replays `signin_qr--start-poll-done` on its own must replay the derived case too. Add the rows of
the table (quick 261203-chx; `token-write-fails-still-signs-in` names 261203-a4l and 261203-chx). Update both module docs.

(c) Both `deltas.json`: one key per new row, keys sorted, 2-space, trailing newline. Each reason says: quick 261203-chx; a poll
answers `done` only with the username, once the finalise has settled, and until then `waiting` with `approved` true while the state
stays `waiting`; the recorded TypeScript answered `done` with no username before the finalise had succeeded, so a failed one was
heard as `done` and then `error`; which steps differ; that they are derived from the recording by the rule and never by hand;
and that `userSignIn.ts` was deleted in 90-17, so this delta is the record. Append the chx part to the existing reason of
`token-write-fails-still-signs-in` and correct its sentence that step 1 keeps its reply. Leave every other existing reason as it
is. Do not edit a recorded case or `MANIFEST.json`.

(d) The new test file, the changed expectations and the window tests. The new file's module doc cites the todo by file name and
says what `waiting` with `approved` means. Use the synthetic values of the goldens only.

Run them, keep the failing assertion lines for the SUMMARY, commit:
`test(quick-261203-chx): pin that a Steam sign-in poll says done only once the sign-in has settled`.

GREEN, `signin.rs`:

- `QrReply` and `CredentialReply` get a public `approved: bool`. `to_wire` writes `"approved": true` when it is set and no key
  otherwise, so every other reply keeps its bytes. Doc on the field: Steam has accepted the sign-in and GameLib is finishing it;
  only ever set with `waiting`.
- `poll_qr` and `poll_credentials`, the branch for a `done` or already finalising flow, still inside the one hold of the state lock:
  when the family's state is `waiting`, leave it `waiting`, remember that the finalise has to be started, and answer `waiting` with
  `approved`. When it is not (an overlapping poll's finalise has settled), answer from the state as today. The state moves to
  `done`, with the username, only through `record_if_live` after the finalise. The finalise is still started after the lock is
  released, and the superseded-flow check above this branch does not change.
- `finalize` also answers whether there was no finalise on the slot before this call, read in the same hold of the slot lock that
  stores the memo, and `finalize_in_background` uses that instead of its own look before the call. Until now the state flip under
  the state lock kept two polls from both starting it; that flip is gone. `wait_settle_loop` ignores the answer.
- `qr_last_logged` keeps recording the flow's own word: for an approved poll that is `done`, as recorded. Say so at the field and
  where it is written, and say that the finalise's own log line reports how it ended.
- Module header: the paragraph on background work (a poll that reads `done` answers at once), a bullet for this fence marked as a
  documented delta from the recorded TypeScript, and the sentence that the renderer payloads are the TypeScript's unchanged (one
  optional field was added). Doc comments of `poll_qr`, `poll_credentials` and `SessionState`.

The wire and the window:

- `steamsvc_dispatch.rs`: the doc comments of `steam_poll_qr` and `steam_poll_credential` name the field. No code change.
- `native.ts`: `approved?: true` on the results of `steamPollQR` and `steamPollCredential`, with a doc comment: the user approved and
  the sign-in is being finished; keep polling; `done` follows with the username, or `error`. Correct the sentence above them that a
  `done` may come before the username. `nativeChannels.json`: the two `returns` strings. Then `pnpm gen:ipc-contract`; only the
  snapshot may change, never edit it by hand.
- `index.tsx`: in both polls `done` finishes the sign-in with `poll.username` (no separate branch for a missing one), and
  `waiting` with `poll.approved` does what the bare `done` branch did: QR clears the refresh timer and goes to `qr-confirmed`,
  credentials go to `credentials-confirmed`, and both keep polling. Rewrite the comments of those branches: why the refresh timer must be
  cleared stays, the claim that the connect always resolves within 15 s goes (it is not true of the Rust logon). Change no text, no
  layout and no other branch.

Commit: `fix(quick-261203-chx): a Steam sign-in poll answers done only with the signed-in account`. Rust and window in one commit: with
only one of them the sign-in window is broken.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test signin_finalise_settles --test signin_superseded_poll --test signin_token_store_failure --test golden_signin_qr --test golden_signin_credentials --test golden_signout   # EXPECT 0 failed; signin_finalise_settles 1 passed, the others with the step 0 counts</automated>
    <automated>pnpm exec jest --testTimeout=60000 --runTestsByPath src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginQrRotation.test.ts src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginWindowChrome.test.ts src/frontend/screens/Login/components/SteamLogin/__tests__/steamCreateAccountLink.test.tsx   # EXPECT 65 passed, 0 failed (63 at baseline). Run with a 600000 ms timeout</automated>
    <automated>pnpm -s check:ipc-contract && pnpm codecheck   # EXPECT exit 0</automated>
    <automated>npx prettier --check src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/Login/components/SteamLogin/index.tsx src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx   # EXPECT exit 0. These four are the paths of this task prettier formats (measured)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check && rustfmt --check --edition 2021 src/steamsvc_dispatch.rs   # EXPECT exit 0</automated>
    <automated>pnpm exec eslint --ext .ts,.tsx src/frontend/screens/Login/components/SteamLogin src/common/types/ipc/native.ts   # EXPECT 0 errors and the 4 warnings of the baseline, no more</automated>
  </verify>
  <done>A sign-in that fails after the approval is heard as `waiting` with `approved`, then `error`, never `done`. One that succeeds is heard as `done` once, with the username. The window shows the completing text and holds the QR refresh on `approved`. The RED assertions are quoted in the SUMMARY. Two commits.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The finalise always settles, and always with a username</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/signin.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_finalise_settles.rs</files>
  <read_first>
    - `signin.rs`: `run_finalize`, `resolve_profile`, `spawn_detached`, `FinalizeError`, and what `finalize_in_background`, `wait_settle_loop` and `submit_guard` do with an `Err`.
    - `token.rs`: `CachedToken::write` and `clear`. `ports.rs`: `TokenFailure::Timeout`, `TokenNotice`.
    - `src-tauri/src/info_secrets.rs`: `keyring_write_account` (no bound). `src-tauri/src/keyring_dispatch.rs`: the doc of `KEYRING_READ_TIMEOUT` (the 291 s measurement, and that a timed-out call is abandoned, not cancelled). Read only.
    - `tests/common/mod.rs`: `ScriptedTokenSource::take`: a keyring entry's `atMs` must be the paused time of the call.
  </read_first>
  <behavior>
    Two more tests in `tests/signin_finalise_settles.rs` (3 in the file after this task):

    - `a_token_write_that_never_answers_ends_the_sign_in`, rows QR poll, credential poll and guard submit, the token write held. One millisecond before `TOKEN_WRITE_BOUND_MS` the polls still answer `waiting` with `approved` and the guard submit is still pending. At the bound the polls answer `{"status":"error"}` and the submit `{"status":"error","reason":"expired"}`; the notices are exactly `[NotSaved]`; no `isLoggedIn`, no `SignedIn`, no CM call after the status read. Then the write lands: exactly one `keyring_delete` follows, `view()` does not change, and no further notice is sent. No captured log line holds the token or the account name.
    - `a_persona_without_a_name_signs_in_with_the_account_name`. The persona reply names the account with an empty `player_name`: the poll answers `done` with the flow's account name, and `userData.username` is that name.

    RED on the unfixed source: both. The first still answers `waiting` with `approved` at the bound, the second answers `done` with an empty username.
  </behavior>
  <action>
RED. Add only the constant to `signin.rs`, with nothing reading it yet, so the test fails on its assertions:
`TOKEN_WRITE_BOUND_MS: u64 = 300_000`. Its doc says what it bounds and why this number: a write can wait on a person at a Keychain or
keyring prompt, the slowest Keychain call this repo has measured took 291 s (`keyring_dispatch.rs`), and everything after the write
has a bound of its own (configure 10 s, logon 35 s, persona 5 s). Write the tests, run them, commit:
`test(quick-261203-chx): pin a Steam sign-in whose token store never answers`.

GREEN, `run_finalize`:
- Hold the write as an owned boxed future (an `Arc` of the token cache and a copy of the token), and await it by mutable reference under
  `tokio::time::timeout` with the bound.
- When the bound passes, the outcome of the write is `Err(TokenFailure::Timeout)`, and the existing code below does the rest without a
  change: the superseded check, then the error line, `TokenNotice::NotSaved` and `FinalizeError::TokenNotSaved`. The readers of the memo
  already turn that into `error` and `expired`.
- The write itself is never dropped, because the OS call behind it cannot be cancelled and may still store the token. Hand the future
  to `spawn_detached` under the finalise registrant: when it lands confirmed, the token is deleted again. Leaving it would put this
  account's token under whatever account the config document names.
- The delete after a superseded write that landed and this one are the same step: take the existing block (the delete, the warning on a
  refused delete, `NotRemoved` only when the sign-out count moved) into one method and use it in both places.
- Comment at the hand-over: if a newer attempt has signed in meanwhile, this delete takes that attempt's token too. That is the safe side: the
  late write may have replaced it, and an account without a token is asked to sign in again, while an account with another
  account's token would log on as the wrong one.
- `spawn_detached` already holds a `gamelib_core::shutdown::global()` registrant and stops on the shutdown token, and the timer lives
  inside the finalise, so the Rust shutdown contract has nothing new to register. Do not add a wait to the exit path.

GREEN, `resolve_profile`: an empty `player_name` is no name, so the account name (or `FALLBACK_USERNAME`) stays. Comment: the CM client
reads the name with protobuf's empty default, and the window takes the username of a `done` as the signed-in account's name.

Module header: one bullet for the bound and what happens to a write that lands after it. Commit:
`fix(quick-261203-chx): a Steam sign-in does not wait for ever on the token store`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test signin_finalise_settles --test signin_token_store_failure --test signin_superseded_poll --test golden_signin_qr --test golden_signin_credentials   # EXPECT 0 failed; signin_finalise_settles 3 passed, the others as after Task 1</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser</automated>
  </verify>
  <done>Whatever the token store does, a poll stops answering `waiting` within a fixed time, and a token that lands after the sign-in was given up does not stay in the store. A `done` never carries an empty username. The RED assertions are quoted in the SUMMARY. Two commits.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Reset both states on sign-out, cancel the flow of a failed start, close the three todos</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/signin.rs, src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/deltas.json, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signout/deltas.json, .planning/todos/pending/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md, .planning/todos/completed/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md, .planning/todos/pending/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md, .planning/todos/completed/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md, .planning/todos/pending/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md, .planning/todos/completed/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md</files>
  <read_first>
    - `signin.rs`: `start_qr`, `start_credentials`, `cancel_flow`, `fail_attempt`, `sign_out`.
    - `golden_signout.rs`: `replay`, its two callers, `state_view`, the module doc.
    - The goldens `signin_credentials--start-error`, `signin_qr--start-no-flow`, `start-twice-cancels-previous` of both families, and `signout--already-signed-out` (read only).
    - `.planning/todos/completed/2026-12-02-steam-sign-in-token-write-failure-still-signs-in.md`: the form of a Resolution section.
  </read_first>
  <behavior>
    The recorded cases are the tests. Two rules, each derived from recordings:

    - After a sign-out the credential state is `waiting`. From a `logout` step on, until a start step, a recorded `cred` state `{"status":"error"}` becomes `{"status":"waiting"}`, and so does the reply of a `pollCredentialLogin` that answered that state. In the `signout` family the same holds for `signIn.cred` in a logout's `after`, and in the `before` of a second logout. Steps that differ: `signin_qr--signout-before-token-write-lands` and `signin_qr--signout-during-finalise` 2, 3, 4 (with Task 1: 1 to 4); `signin_credentials--signout-before-userdata` 2, 3, 4 (with Task 1: 1 to 4); `signin_credentials--poll-without-start` 1, 2; `signout--already-signed-out` 0, 1; `signout--clears-credentials-missing` 0; `signout--clear-token-fails`, `--rust-logout-rejects`, `--signed-in-with-lease` and `--then-acquire-refused` 1 each.
    - A failed start whose reply names a flow cancels it. `signin_credentials--start-error` step 2 (`flow-cred-a`, status `denied`) and `signin_qr--start-no-flow` step 1 (`flow-qr-a`, no challenge) each get one `steamcm_signin_cancel` after the start, in the order and in the CM calls. The entry is the one `start-twice-cancels-previous` of the same family recorded for that flow id. `start-error` differs in steps 2 and 3 now, `start-no-flow` in the same 0 to 3 as before.

    RED on the unfixed source: the three golden replays on exactly these cases.
  </behavior>
  <action>
RED. Put the sign-out rule in `signin_harness` next to Task 1's rule and apply it in the three replays. Put the cancel rule in the two
existing derivations of the failed-start cases, after their current steps; assert first that the recorded start reply names the flow and that the
borrowed cancel entry is for the same flow id. `golden_signout.rs` gets a delta table, the shared check of Task 1 and a module doc entry, and both callers of `replay`
replay the derived case. The three `deltas.json`: new keys for `signin_credentials--poll-without-start` and for the six `signout`
cases (a new file, same form), and the chx reasons of the three sign-out cases of Task 1 and of the two failed-start cases extended. Each
reason says what changed, which steps, where the expected values come from, and that the TypeScript is deleted so this is the record. Do not edit a
recorded case or `MANIFEST.json`; the loader and the TS manifest check skip `deltas.json`.

Run the three replays, keep the failing lines, commit:
`test(quick-261203-chx): pin the credential state after a sign-out and the cancel of a failed start's flow`.

GREEN, `signin.rs`:
- `sign_out`: both states reset to `waiting`. The comment says why that is enough: the live flow is gone, a poll before the next start belongs to no attempt,
  and the sign-in window cannot be open across a sign-out (the Login tile that signs out is behind the modal dialog).
- `start_credentials`: take the flow id of the reply first. When the status is not one of the two usable ones and there is a flow id, cancel
  that flow with `cancel_flow` before answering the failure. `start_qr`: the same when there is a flow id and no challenge. The cancel goes by flow id, so it is right
  whether or not a newer start has taken over, and `fail_attempt` stays as it is.
- Module header: the sentence on a failed start, and the sign-out reset.

Run the whole crate, clippy and the shell tests, commit:
`fix(quick-261203-chx): a Steam sign-out resets both states and a failed start cancels its flow`.

Then move the three todos with `git mv` from `pending/` to `completed/`, same file names, frontmatter and body unchanged, and append to each a section
`## Resolution (2026-12-03)`. Plain sentences, only what was run:
- Poll: quick 261203-chx and its two fix commits. `done` only after the finalise, with the username. Say where the todo's fix note was not enough: the window used the early
  `done` to stop its 110 s refresh and to show that the sign-in is being completed, so the poll says `approved` with `waiting`. The token write had no bound and has one now.
- Sign-out: both reset to `waiting`, as the todo says, and why no window can be polling across a sign-out.
- Unknown status: the flow is cancelled. Say that today's CM client never answers such a status, and that the QR start had the same gap (a flow id without a challenge),
  which is reachable and is fixed with it.
- All three: the evidence (RED assertions, counts after) and what is owed because it was not run: a real sign-in in the running app, by QR and by phone approval, on any OS,
  and a real Keychain, Credential Manager or Secret Service that does not answer.

Do not touch any other pending todo. Commit: `docs(quick-261203-chx): close the three Steam sign-in state todos`. After it run `graphify update .` and report its result.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT 0 failed; the step 0 count plus 4 (three tests in signin_finalise_settles, one delta check in golden_signout). Run with a 600000 ms timeout</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short   # EXPECT exit 0 and the warning count of the step 0 baseline (0 after 261203-a4k)</automated>
    <automated>cd src-tauri && cargo test -j 2 --bin gamelib-shell steamsvc_dispatch   # EXPECT 0 failed (49 passed after 261203-a4l). The shell takes long to build: start it with run_in_background and wait</automated>
    <automated>G=src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden; out=$(git log --format= --name-only --grep='quick-261203-chx' -- "$G") && test "$(printf '%s
' "$out" | sort -u)" = "$(printf '%s
' "$G/signin_credentials/deltas.json" "$G/signin_qr/deltas.json" "$G/signout/deltas.json")"   # EXPECT exit 0 after the commits: exactly the three deltas.json, no recorded case and no MANIFEST.json</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcSignInQr.oracle.test.ts src/backend/__tests__/oracle/steamSvcSignInCredentials.oracle.test.ts src/backend/__tests__/oracle/steamSvcSignout.oracle.test.ts   # EXPECT 0 failed: the manifest checks accept the new signout/deltas.json</automated>
    <automated>for t in 2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds 2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started 2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled; do test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" || { echo "not closed: $t"; exit 1; }; done   # EXPECT exit 0 and no output</automated>
    <automated>pnpm -s planning-gates   # EXPECT "12/12 planning gates passed."; run with a 300000 ms timeout. Prettier sees no path this task writes (Rust, deltas.json and .planning/ are ignored or have no parser, measured), so it carries no prettier check</automated>
  </verify>
  <done>A credential poll after a sign-out and before any start answers `waiting`. No failed start leaves a flow open that its reply named. The three todos are in `completed/` with a Resolution that names what was run and what is owed. The RED assertions are quoted in the SUMMARY. Three commits.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam CM client -> sign-in state machine | a `done` flow hands over a live refresh token that is a sign-in only once it is stored and committed |
| OS password store -> finalise | the store can refuse, wait on a person, or never answer, and a late answer can still store a token |
| shell -> renderer (poll replies) | the window acts on the status word, so a word that is not true yet misleads the user |

## STRIDE Threat Register

ASVS level 1, block on high. No threat of high severity is left open.

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-chx-01 | Spoofing | `run_finalize`, a write that lands after the bound | high | mitigate | Task 2: the write is never dropped; when it lands its token is deleted, so one account's token cannot stay under another account's document. Asserted by the late-landing half of `a_token_write_that_never_answers_ends_the_sign_in` |
| T-chx-02 | Spoofing | `poll_qr`, `poll_credentials` | medium | mitigate | Task 1: `done` only from the state `record_if_live` wrote after the commit, with the username |
| T-chx-03 | Denial of service | the token write | medium | mitigate | Task 2: `TOKEN_WRITE_BOUND_MS`; the polls, the settle wait and the guard submit all read the same memo |
| T-chx-04 | Denial of service | the 110 s QR refresh during a finalise | medium | mitigate | Task 1: `approved` clears the refresh timer; asserted by the existing auto-refresh case of the window test |
| T-chx-05 | Information disclosure | new log lines, the new reply field | medium | mitigate | fixed words only; the field is a constant `true`; the log capture in the new test file finds neither token nor account name |
| T-chx-06 | Information disclosure | a flow left open after a failed start | low | mitigate | Task 3: the flow is cancelled, so an approval that still lands does not leave a refresh token in the CM client's flow table |
| T-chx-07 | Denial of service | the delete of a late token after a newer sign-in | low | accept | it can take the newer attempt's token, and the user is then asked to sign in again. The other way round would be a logon as the wrong account. It takes a write that hangs for five minutes and a second sign-in that stores at once |
| T-chx-SC | Tampering | npm/pip/cargo installs | low | accept | no package is added |
</threat_model>

<verification>
- The whole crate is green at the step 0 count plus 4, and the shell's `steamsvc_dispatch` tests are green.
- The four sign-in window test files are green with `--testTimeout=60000`.
- `git log --grep quick-261203-chx` shows seven commits: test and fix for each task, and the docs commit. The only golden files in them are three `deltas.json`.
- Not verifiable here and owed: a real sign-in in the running app by QR and by phone approval, and a real password store that does not answer.
</verification>

<success_criteria>
- The window is told `done` only when the sign-in is committed, with a username it can show, and is told `error` within a fixed time when it will not be.
- The three behaviours the three quicks of today fixed still hold, shown by their own unchanged tests apart from the one reply value Task 1 names.
- The three todos are closed, each with what was found to differ from its text.
</success_criteria>

<output>
Create `.planning/quick/261203-chx-fix-the-three-sign-in-state-todos-at-planning-todos-pending/261203-chx-SUMMARY.md` when done. Do not commit PLAN.md or SUMMARY.md unless the batch workflow asks for it.
</output>
