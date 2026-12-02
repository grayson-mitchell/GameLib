---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: an open session deletes credentialsMissing directly, so a stale sign-in row can outlive the repair"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::ensure_connected)
  - src/backend/storeManagers/steam/rustSession.ts (ensureConnected: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

`SessionPolicy::ensure_connected` deletes `credentialsMissing` through `ConfigPort` when the CM session is already
open, again without a verdict or a publish. A "sign in" row that was showing because of the flag can stay on screen
until the next publish.

Recorded by the 90-04 oracle (`session--ensure-connected-open`) and copied as recorded by 90-08 (D-18).

## If it ever matters

Send `Verdict(Healthy)` under the epoch fence and let the owner clear the flag and publish.

## Resolution (2026-12-03)

Fixed in quick 261203-chw (fix commit `0b07a9e6e`; `session.rs`). `ensure_connected` no longer deletes
`credentialsMissing`. When the open session answers the connection check it sends one `Verdict(Healthy)` through
`report_verdict`, under the epoch captured before the configure gate and the first CM call, and the owner in the sidecar
clears a stale flag. Every call sends its verdict, as `acquire` already does on every grant; a verdict that changes nothing
is the owner's to drop (`signInFrames.test.ts` pins that it records and publishes nothing), and the policy does not read
the flag to send less, because that would race an owner that is about to set it. The closed branch is unchanged: `acquire`
sends its own verdict, so one call never sends two.

Where this todo was not exact: nothing in production calls `SessionPolicy::ensure_connected`. Only tests do, and the
TypeScript callers went in 90-17. This was a latent trap and still has no live path, so what a user sees is unchanged.
The old delete was not fenced either; the verdict now is, for both CM calls of the check.

RED, before the fix: `an_open_session_sends_one_healthy_verdict_and_deletes_nothing_itself` failed with "left: [] right:
[Verdict(Healthy)]", `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent` failed on its first connection-check
row with "the policy wrote to the config document itself" (the seeded flag was gone), and the replay of
`session--ensure-connected-open` failed with "the sign-in changes were [], the recording says [Verdict(Healthy)]" and
"the owner judged the verdicts [], the recording says ["cleared"]". The result word `cleared` is named in the replay and
not borrowed: it is the owner's word for a healthy verdict over a set flag (`verdict.ts`), and no recording holds it.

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
