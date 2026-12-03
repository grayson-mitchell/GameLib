---
created: 2026-12-02T06:40:00.000Z
title: "Steam redeem: every acquire refusal answers the same not-connected, so a credential refusal reads like a transient one"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/redeem.rs (redeem_once)
  - src/backend/storeManagers/steam/userRedeem.ts (redeemOnce: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

`redeem` answers `{ outcome: 'error', message: 'not-connected' }` for every refused acquire: signed out, token absent,
token unreadable, logon rejected and shutting down alike. The renderer shows the same connectivity copy for a stored
credential the CM refused (the user must sign in again) as for a Keychain read that timed out (the user should retry).

Recorded by the 90-04 oracle (`redeem--not-connected`, which pins the signed-out refusal) and copied as recorded by 90-12
(D-18): the Rust takes the refusal's `AcquireRefusal` and drops it.

## If it ever matters

`redeem_once` has the `AcquireRefusal` in hand. A distinct `message` for `logon-rejected` and `token-absent` (a sign-in
prompt) versus the transient ones (a retry prompt) needs a renderer copy change in step, so it is a decision for the
phase that touches the redeem dialog, not a silent change to the recorded answer.

## Resolution (2026-12-03)

Fixed in quick 261203-nwy (fix commits `49ca95c90` for the crate and the copy, `6163d98f4` for the two consumers and the
English catalogue; the RED tests are `c0ebf42b0`). `redeem_once` now passes the refusal through `refusal_message`, one
exhaustive `match` with no wildcard arm, and the refused-lease log line names the refusal word only. Three words, chosen by
what ends the refusal:

- `not-signed-in` still answers `not-connected`, the recorded answer of `golden/redeem--not-connected`, so that recording
  and the shell's signed-out test did not change.
- `token-absent` and `logon-rejected` answer `sign-in-expired`. Both already send the `expired` verdict, and
  `gamelib-steamcm` reports `logon-rejected` only when `is_credential_refusal` holds; every other logon failure arrives as
  `client-not-ready`.
- `shutting-down`, `token-unreadable` and `client-not-ready` answer `session-unavailable`, a new word, because
  `not-connected` now means signed out.

The renderer change was made in step. `RedeemKeyResult.message` is typed by a new union, `RedeemErrorMessage`, and
`redeemOutcomeCopy` takes it as a fourth argument: `not-connected` gives a not-signed-in prompt (`redeemKey.notSignedIn`),
`sign-in-expired` an expired sign-in prompt (`redeemKey.signInExpired`), and every other cause the existing retry copy.
Both new bodies say the key was not redeemed, which is true: a refused lease never reaches `redeem_key`. Both consumers
pass it, `RedeemSteamKeyDialog` and the Humble claim wizard's key hand-off banner. The verified-ambiguous path keeps
`redeem-failed` for its refused second lease, because there the request had already gone out.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`). Before the fix: the new `a_refused_lease_answers_the_cause_and_never_the_key`,
which drives step 0 of four session recordings (`token-absent-sets-credentials-missing`, `logon-rejected-credential`,
`token-unreadable-timeout`, `acquire-rejects-client-not-ready`) through a real `SessionPolicy`, failed on all four with
"the answer was {...not-connected...}"; the unit test did not compile; four copy tests and two of three new wizard tests
failed. After: `golden_redeem` 6 passed (5 before), `redeem::` unit tests 2 passed (1 before), the copy suite 27 passed
(21 before), the wizard, copy and dialog stylesheet suites 65 passed (62 before), `lintTranslations.test.ts` and
`i18nParserConfig.test.ts` 38 passed, `pnpm i18n --fail-on-update` exits 0, and `pnpm codecheck` exits 0.

Owed, not run: a real lapsed Steam sign-in or an empty token slot in the running app, on any OS, and the look of the two
new bodies in the redeem dialog and the Humble banner.
