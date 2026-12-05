---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: an absent token writes credentialsMissing straight to the config, with no verdict, so the sign-in row is not told"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::acquire_inner, the token-absent branch)
  - src/backend/storeManagers/steam/rustSession.ts (acquireSession: the TS original)
severity: medium
platform: any
ready: code
---

## Problem

When `isLoggedIn` is true but the Keychain slot is empty, `SessionPolicy::acquire` refuses `token-absent` and sets
`credentialsMissing: true` directly through `ConfigPort`. It sends no `SignInChange::Verdict(Expired)`, so the sign-in
probe owner never records or publishes it, and the renderer's sign-in row is not told until something else
publishes. The credential-refusal path (`session--logon-rejected-credential`) goes through the verdict and does
publish.

Recorded by the 90-04 oracle (`session--token-absent-sets-credentials-missing`: the config holds the flag, the
outcomes list is empty) and copied as recorded by 90-08 (D-18): the port must not change behaviour inside a golden
diff.

## If it ever matters

Send `Verdict(Expired)` under the epoch fence instead of writing the key, and let the owner latch it (the owner
already latches `expired` into `credentialsMissing`). The golden's config comparison would then need the replay's
owner stand-in to do the write, which it already does for the rejected-logon cases.

## Resolution (2026-12-03)

Fixed in quick 261203-chw (fix commit `7230ccf72`; `session.rs`). The token-absent branch of `acquire_inner` no longer
writes `credentialsMissing`. It sends one `Verdict(Expired)` through `report_verdict`, under the epoch captured before the
token read, and the owner in the sidecar (`applySignInVerdict`) sets the flag, records and publishes. The warning line and
the `token-absent` refusal are unchanged. The write was removed and not kept beside the verdict: the owner compares the
verdict with the flag, a flag that is already set answers `unchanged`, and `unchanged` publishes nothing, so a policy that
wrote it first would have silenced the very path this todo asks for.

Where this todo was not exact: the old write was not fenced either. A sign-in or a sign-out that landed during the token
read still got the flag (measured), so the fence the todo asks for was not enough on its own. A sign-out in progress also
beat the fence: the sign-out moves the epoch first, deletes the token next and deletes `isLoggedIn` and the flag last, so an
acquire that starts in between sees `isLoggedIn`, reads an empty slot, and has a current epoch. With the owner in another
process its write could land after the sign-out's delete, and a set flag beats "signed out" in the renderer, so a signed-out
account would have shown "sign in again". The policy now remembers that a sign-out began (`signed_out`, set by
`sign_out_fence`, cleared by `note_signed_in`, under the same lock as the epoch) and refuses a stored-token acquire as
`not-signed-in` while it is set: no token read, no logon, no verdict. The same marker stops such an acquire from logging on
with the old account's token. A token passed in by the caller (the sign-in's own persona logon) is not refused.

What a user can still see: the renderer's row can wait for a redraw after the owner sets the flag, because the outcome push
can reach the renderer before the flag does. That is not the session policy's; it is filed as
`2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md`.

RED, before the fix: `an_absent_token_sends_one_expired_verdict_and_writes_nothing_itself` failed with "left: [] right:
[Verdict(Expired)]", `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent` failed with "the policy wrote to the
config document itself" (the flag was in the document), `an_acquire_that_starts_while_a_sign_out_runs_reads_no_token_and_judges_nothing`
failed with "left: Refused(TokenAbsent) right: Refused(NotSignedIn)", and the replay of
`session--token-absent-sets-credentials-missing` failed with "the sign-in changes were [], the recording says
[Verdict(Expired)]" and "the owner judged the verdicts [], the recording says ["latched"]".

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
