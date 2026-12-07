---
phase: 90-steam-services-and-typescript-depot-path
plan: 05
subsystem: testing
tags: [oracle, golden, sign-in, qr, credentials, steamguard, steam, jest, rust-port]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-01 steamServicesOracle harness (scripted rustInvoke, recordStep, manifest floors, fake HOME, pinned clock)
provides:
  - golden/signin_qr (21 cases) recorded from startQRLogin and pollQRLogin over the real token store, config store, sign-in state and SteamUser
  - golden/signin_credentials (26 cases) recorded from startCredentialLogin, pollCredentialLogin and submitSteamGuardCode, with the 1 s settle wait driven by a faked clock
affects: [90-11, 90.2]

actuals:
  tokens: 91010
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A sign-in step records `result: { reply, order, state }`: the renderer reply, one merged call order (every Rust channel, keyring call, config write and outcome call) and the sign-in session state after the step"
    - "Only setTimeout is faked inside a case (re-installed from the harness's pinned date), so the 1 s wait loop and the 5 s persona bound run under `jest.advanceTimersByTimeAsync` and each step's atMs is the recorded time"
    - "A held-in-flight call is a `gate()` promise a case opens by hand (token write, persona read, status read), so a sign-out or a newer attempt lands exactly mid-finalise"
    - "A scan test walks every golden string and fails when the password appears anywhere except the start step's input and the steamcm_signin_credentials_start argument"

key-files:
  created:
    - src/backend/__tests__/oracle/steamSvcSignInQr.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcSignInCredentials.oracle.test.ts
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/
  modified: []

key-decisions:
  - "Floors are the recorded counts: SIGNIN_QR_FLOOR 21 and SIGNIN_CREDENTIALS_FLOOR 26, each equal to its MANIFEST floor (the plan asked for at least 11 and 16); Task 1 carried SIGNIN_QR_FLOOR 1 and Task 2 raised it"
  - "The deps are the real ones (slot token store over SidecarKeyringTokenStore, real config store, createSteamSignInState with the boot's fire-and-forget cancel, a real SteamUser for the persona logon), so the persona logon is recorded as the four real Rust channels, not a stub"
  - "A sign-out is driven through the real SteamUser.logout(), so a sign-out during finalise records the whole production sign-out order"

patterns-established:
  - "Sign-in cases are all tagged sign-in (D-12)"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "golden/signin_qr pins the token write before the persona logon (one recorded order), one finalise under overlapping polls, the done poll answering without a username first, three consecutive status-read failures cancelling the flow, a newer attempt superseding an older one (its finalise clears the stored token), and a sign-out before or during finalise leaving isLoggedIn unset and userData unwritten"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcSignInQr.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/signin_credentials pins guard_required (email, device, approve-only, unknown type), the guard submit outcomes wrongCode (65 and 88), failed, expired, unknownFlow and done, the code normalised by trim().toUpperCase(), the 200-read 1 s settle wait with atMs, the persona fallbacks and userData written only while not signed out"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcSignInCredentials.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "The password and guard codes reach no log line (asserted per step with a captured logger) and no golden string except the start step's input and the steamcm_signin_credentials_start argument"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcSignInCredentials.oracle.test.ts#never records the password outside the start call and its step input"
        status: pass
    human_judgment: false

duration: 10min
completed: 2026-12-02
status: complete
plan_head_before: 2ea7f9786638761b698eac686ce44b77e8837772
plan_head_after: 495a3cfa984756e0f5c6766f309a208fcfaa0099
commits: 3
---

# Phase 90 Plan 05: Sign-in goldens (QR and credentials) Summary

**47 goldens recorded from the TypeScript sign-in state machine (21 QR, 26 credentials), so the Rust port in 90-11 replays recorded renderer replies, call orders, fences and 1 s wait timing instead of hand-typed expectations.**

## Performance

- **Duration:** 10 min (2026-12-02T04:07:13Z to about 04:17Z, plus SUMMARY)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 51 changed (2 TypeScript oracle tests, 49 golden fixtures)

## Accomplishments

- **golden/signin_qr (21):** the tracer (`start-poll-done`: start, two waiting polls, a done poll that answers `{status:'done'}` with no username, a 1 s wait, a poll that answers the username). Its merged order is `steamcm_signin_status, keyring_set, config.set:isLoggedIn, config.delete:credentialsMissing, noteSignInSucceeded, steamcm_session_acquire, steamcm_licenses, steamcm_personas, steamcm_session_release, config.set:userData`, and a test asserts the token write precedes the acquire that carries it. Start outcomes (`start-no-flow` with three malformed replies, `start-rejects`, `start-twice-cancels-previous`, `poll-without-start`); the challenge (`challenge-rotation-reported-once`); read failures (`three-read-failures-cancel`: the cancel is sent on the third and the error is sticky, `two-read-failures-then-recover`: one good read resets the count, `flow-error-status`); the fences (`superseded-by-newer`: A's late token write is cleared by a `keyring_delete`, `superseded-poll-answers-done-for-newer`, `signout-during-finalise`, `signout-before-token-write-lands`: two `keyring_delete` calls and no `isLoggedIn`, `newer-attempt-after-commit-keeps-account`: userData is still written, `overlapping-polls-finalise-once`: one `keyring_set` and one `noteSignInSucceeded`); the username (`done-without-username-first`, `persona-timeout-fallback`: nothing at +4999 ms, the account name at +5000 ms, `persona-acquire-refused`, `done-without-account-name-or-steam-id`: `'Steam User'` with the SteamID from the logon, `done-clears-credentials-missing`, `token-write-fails-still-signs-in`).
- **golden/signin_credentials (26):** start outcomes (`start-error`: four failure shapes, `guard-required-email`, `-device`, `-unknown-type`, `-approve-only`, `start-twice-cancels-previous`); the settle wait (`no-guard-waiting-then-settle`: reads at 0, 1000 and 2000 ms, answered at `atMs` 2000; `settle-timeout`: 200 status reads and `atMs` 200 000 then `error`; `settle-flow-error`; `settle-three-read-failures-cancel`); the guard submit (`guard-wrong-code-65` then accepted, `guard-wrong-code-88` twice, `guard-failed`: four shapes all answering `failed`, `guard-expired`, `guard-unknown-flow`: no session answers `expired` with no Rust call, `guard-done-finalises`, `guard-code-normalised`: `' ab12c '` reaches `steamcm_signin_guard_submit` as `AB12C`, `guard-submit-overlapping-poll`: a poll during the submit's finalise reads `finalizing`, makes no status call and answers done without a username); polling (`poll-without-start`, `poll-error-status`, `poll-three-read-failures-cancel`, `overlapping-polls-finalise-once`, `poll-done-without-username-first`); the profile (`persona-fallback-steam-user`, `persona-timeout-fallback`, `signout-before-userdata`).
- Every step records `result.order` and `result.state`, so the supersede, sign-out and read-failure fences are visible as a recorded sequence and a recorded counter, not only as a final config.

## Task Commits

1. **Task 1 (tracer): the first QR sign-in recorded into golden/signin_qr** - `b8d0901f5`
2. **Task 2: the rest of golden/signin_qr** - `d8a69bef6`
3. **Task 3: golden/signin_credentials** - `495a3cfa9`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed in compare mode before expansion.

## Verification

- `pnpm exec jest --runTestsByPath` over both new oracle tests, compare mode (`GAMELIB_WRITE_STEAMSVC_GOLDEN` unset): 2 suites, 60 tests, passing. Over every `steamSvc*` oracle: 8 suites, 208 tests, passing.
- Manifests with `count == floor`: signin_qr 21/21, signin_credentials 26/26.
- `npx prettier --check` over both TypeScript files (the fixture folders are prettier-ignored, confirmed with `--file-info`); `npx eslint` clean; `tsc --noEmit` reports nothing in the new files.
- Acceptance: the tracer's keyring `set` precedes `steamcm_session_acquire` and its final config holds `isLoggedIn: true` and `userData`; `signin_qr--overlapping-polls-finalise-once` records one keyring `set` and one `noteSignInSucceeded`; `signin_qr--signout-during-finalise` and `--signout-before-token-write-lands` end with no `isLoggedIn` and no `userData`; `signin_credentials--guard-code-normalised` records code `AB12C`; `signin_credentials--settle-timeout`'s last step has `atMs` 200 000 and 200 status reads.
- One acceptance line is met in spirit, not by the literal wording. The plan says the password appears "only as the `steamcm_signin_credentials_start` argument"; it also appears as the start step's `input` (the Rust loader needs the input to replay the call, as 90-04's redeem key does). The scan test allows exactly those two places and fails on any other, and no captured log line holds it.

## Decisions Made

See `key-decisions` above. All goldens were recorded by the TypeScript under `GAMELIB_WRITE_STEAMSVC_GOLDEN=1`; nothing is hand-typed and nothing is recorded from Rust.

## D-18 candidates

Wrong-looking behaviours recorded as they are. The Rust plan that copies each one files the todo.

| Case | What looks wrong | Suggested severity |
| ---- | ---------------- | ------------------ |
| `signin_qr--superseded-poll-answers-done-for-newer` | A poll of flow A that is in flight when a newer attempt B starts reads A's `done`, finds the shared QR state back at `waiting` (B reset it), marks it `done` and starts a finalise that is superseded at once. B's QR state is then `done` with no username and no finalise behind it: B's next poll answers `done` for an account that was never stored. | high |
| `signin_credentials--start-error` (fourth step), `signin_qr--start-rejects` | A rejected `steamcm_signin_credentials_start` (a timeout) answers `error` but leaves the credential state at `waiting`, so a later poll answers `waiting` for ever; the other failure shapes set `error`. The QR state is likewise left at `waiting` after a rejected start. | medium |
| `signin_qr--token-write-fails-still-signs-in` | `setToken` swallows a failed keyring write, so the sign-in goes on: `isLoggedIn: true`, `noteSignInSucceeded`, a username, with no token stored. The next boot finds a signed-in account with no token and latches `credentialsMissing`. (Same root as `token--failed-write-leaves-invalidated` from 90-01.) | medium |
| `signin_credentials--guard-submit-overlapping-poll`, every `*-done-without-username-first` | A poll marks the credential or QR state `done` before finalisation has succeeded, and answers `done` with no username. When the finalise then fails (superseded), the owner flips the state to `error` later, so the renderer can be told `done` and then `error`. | medium |
| `signin_credentials--poll-without-start` | After a sign-out the credential state is `error` while the QR state resets to `waiting`, so a credential poll right after sign-out answers `error` for a flow nobody started. (Same root as the 90-04 `signout--*` note.) | minor |
| `signin_credentials--start-error` | A reply with a `flowId` but a status that is neither `guardRequired` nor `waiting` (`denied`) is treated as a failure with no flow cancel, so the Rust flow it opened is left to its own deadline. | minor |

## Notes for 90-11 (the Rust sign-in port)

- `steps[].result` is `{ reply, order, state }`. `reply` is what the renderer receives; `order` is the merged sequence for the step (Rust channels by name, `config.set:<key>`, `config.delete:<key>`, `noteSignInSucceeded`, `noteSignedOut`, `resetSignInState`); `state` is `{ session: { flowId, (lastChallengeUrl), readFailures, finalising } | null, qr, (qrLastLogged), cred, signOutCount }`. A QR case also records `lastChallengeUrl` and `qrLastLogged`; a credentials case does not.
- Time: a `wait` step is `{ ms }` and moves the clock; the settle wait is driven one 1000 ms advance per parked read, so a `startCredentialLogin` step's `atMs` is the time it returned (2000 for three reads, 200 000 for the bound). Replay under paused tokio time.
- A step whose op is `pollQRLogin x2 (concurrent)` or `pollCredentialLogin x2 (concurrent)` issued two polls without awaiting the first; its `reply` is the pair. A `... lands` / `across a newer start` step closes a gate the case held open, and its order holds what ran after.
- `seed.config` is `null` for every credentials case and for every QR case except `done-clears-credentials-missing`, which seeds `{ credentialsMissing: true }`.
- No `deltas.json` exists for either family yet.

## Deviations from Plan

None - plan executed exactly as written. Additions inside the plan's scope: more cases than the floors the plan named (21 and 26 against 11 and 16), because the supersede-before-token-write path, the committed-then-newer-attempt path, the token-write failure, the guard-submit overlap and the poll-side read-failure counter were each worth pinning for the port; a harness-free `gate()` helper and a `drive()` loop in the oracle files (the harness is not edited, as the plan says); and in-test assertions for each acceptance line, so the acceptance does not depend on reading fixtures.

## Issues Encountered

- A first draft of an in-test assertion read `config.isLoggedIn` on a golden whose config file never existed (`null`); the helper now reads `config ?? {}`. No fixture content changed.
- The plan's Task 1 `<verify>` and Task 2 `<verify>` commands pass `GAMELIB_WRITE_STEAMSVC_GOLDEN=` (empty), which is compare mode by the harness's `=== '1'` test; they were run exactly as written.

## Known Stubs

None.

## Threat Flags

None. The only new surface is test-only code and fixtures; every secret in a golden is the synthetic `fake-refresh-token-0001` or `fake-password-0001` and paths are rewritten to `<HOME>`. Threat register: T-90-12 (no captured log line holds the password, a guard code, the token or the account name, asserted per step with the logger captured, plus a scan for the password in every golden) is mitigated; T-90-13 (`superseded-by-newer`, `signout-during-finalise` and `signout-before-token-write-lands` pin `keyring_delete` and no `isLoggedIn`) is mitigated; T-90-14 (`settle-timeout` pins the 200-read bound at `atMs` 200 000) is mitigated; T-90-SC: no package was installed.

## Next Phase Readiness

90-11 can port the sign-in state machine and replay both families through the 90-02 loader. 90.2's live gate item 5 (sign-in) can be localised to a case by its `sign-in` tag.

## Self-Check: PASSED

- Created files exist: the two oracle tests and the two MANIFEST.json files.
- Commits exist on HEAD: `b8d0901f5`, `d8a69bef6`, `495a3cfa9`.
