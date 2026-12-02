---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a rejected start (a timeout) answers error but leaves the session state at waiting"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::start_credentials, start_qr)
  - src/backend/storeManagers/steam/userSignIn.ts (startCredentialLogin, startQRLogin: the TS originals)
severity: medium
platform: any
ready: code
---

## Problem

A rejected `signin_credentials_start` (a timeout) answers `error` but leaves the credential state at `waiting`, so a
later `poll_credentials` answers `waiting` for ever; the other failure shapes (no flow, an unknown status) set
`error`. The QR state is likewise left at `waiting` after a rejected `signin_qr_start`.

Recorded by the 90-05 oracle (`signin_credentials--start-error`, fourth step; `signin_qr--start-rejects`) and
copied as recorded by 90-11 (D-18).

## If it ever matters

Set the state to `error` on the rejected path too. Nothing polls without a session today (a failed start clears
the slot), so the window never reaches the stale `waiting`.

## Resolution (2026-12-03)

Fixed in quick 261203-a4k (fix commit `d811fea11`, `signin.rs`). A failed start leaves its family's state at `error` in
all four shapes: a rejected QR start, a QR start with no flow, a rejected credential start, and a credential start with
no usable flow. A poll after it answers `error` and the next start begins from `waiting`.

The todo named a timeout as the rejected shape. Today the CM answers a timeout, a network failure or an EResult as a
reply (`{"ok": false, "kind": ...}`), and the rejected-call arm is reached only when the CM task itself dies. For
credentials that reply already set `error`. For QR it did not: the "no flow" arm of `start_qr` also left the state at
`waiting`, and it is the arm a real timeout takes, which the todo took for already correct. A late failure writes
nothing once a newer start or a sign-out has moved the attempt number (`State.attempt`, `SignIn::fail_attempt`); a
start has no slot to compare, and the newer start may be in flight too, so the check is a number, in the same lock hold
as the write.

The three recorded cases (`signin_credentials--start-error`, `signin_qr--start-rejects`, `signin_qr--start-no-flow`) are
kept as the TypeScript wrote them; the differences are in `signin_credentials/deltas.json` and `signin_qr/deltas.json`
and the replay derives its expected steps from the recordings. `userSignIn.ts` was already deleted (90-17).

Evidence (run on Windows, `gamelib-steamsvc`): before the fix the three new `signin_superseded_poll` tests had RED rows
(the poll after each failed start answered `waiting`, and a credential start failing with `{"ok": false}` after a newer
start wrote `error` over it), and the two golden replays failed on the three cases above. After the fix
`signin_superseded_poll` is 10 passed, `golden_signin_qr` 4, `golden_signin_credentials` 5, the full crate run is 149
passed, 0 failed, and pinned clippy (1.99.1) has 0 warnings.
