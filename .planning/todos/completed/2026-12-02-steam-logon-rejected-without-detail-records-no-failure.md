---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: a logon-rejected refusal with no failure detail records no failure and no verdict"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::note_logon_rejected)
  - src/backend/storeManagers/steam/rustSession.ts (acquireSession: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

When the CM facade answers `{ok:false, refusal:"logon-rejected"}` with no `logonFailure`, the policy still reports
`logon-rejected` to the caller but records nothing: `logon_failure()` is `None` and no verdict is sent. A caller told
"rejected" cannot ask why.

Recorded by the 90-04 oracle (`session--logon-rejected-without-detail`) and copied as recorded by 90-08 (D-18).

## If it ever matters

Record a `LogonFailure` with message `unknown` and no eresult, and judge it as not a credential refusal (no verdict).
The facade always attaches the detail today (`facade.rs`, `session_acquire`), so this is a latent trap, not a live one.

## Resolution (2026-12-03)

Fixed in quick 261203-chw (fix commit `8820d0f21`; `session.rs`). `note_logon_rejected` has no early return: a detail that
is missing, null or not an object is kept as the failure `unknown` with no eresult, so `getLogonFailure` answers
`{message: "unknown"}` after any `logon-rejected` refusal, and still sends no verdict (`is_credential_refusal` answers no
for `unknown` with no number).

Where this todo was not exact: "the facade always attaches the detail" is not quite so. The facade asks for it in a second
message after the refusal, and a sign-out or another logon's success in between clears it, so the detail can be missing.
Both say the credential is not known to be bad, so no verdict is the right direction, and the caller told `logon-rejected`
can now always ask why. Only step 1 of `session--logon-rejected-without-detail` differs from the recording (the recorded
`failure: null`); step 0, the reply and the document are as recorded.

RED, before the fix: `a_refused_logon_without_a_detail_is_remembered_as_unknown_and_judged_as_nothing` failed with "no
logonFailure member: the kept failure, left: None right: Some(("unknown", None))", and the replay failed with "step 1
(getLogonFailure): the result was {"failure":null}, the recording says {"failure":{"message":"unknown"}}". The
empty-object row is a control and passed before the fix, as planned.

All three: the recorded cases are kept exactly as the TypeScript wrote them (`rustSession.ts` was deleted in 90-17, so a
case is never re-recorded). The three differences are named in `session/deltas.json`, and
`the_documented_deltas_are_exactly_those_this_replay_treats_differently` proves that only their named steps differ. The
other 25 recorded `session` cases and every other golden family are untouched.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`). Before any edit the whole crate was 156 passed, 0 failed. After
the three fixes it is 162 passed, 0 failed (5 new tests in `session_verdict_owner`, one new test in `golden_session`).
`signInFrames.test.ts` and `verdict.test.ts` (the owner's half, unchanged): 84 passed. `steamSvcSession.oracle.test.ts`
and `signInFrames.test.ts`: 23 passed. The shell's `steamsvc_dispatch` tests: 49 passed. Pinned clippy (1.99.1) has no
warning for the crate, `cargo fmt --check` is clean, and the session policy has no `config.set` or `config.delete` left.

Owed, not run: an empty Keychain slot on a signed-in account in the running app, on any OS. Every empty slot in the tests
is scripted.
