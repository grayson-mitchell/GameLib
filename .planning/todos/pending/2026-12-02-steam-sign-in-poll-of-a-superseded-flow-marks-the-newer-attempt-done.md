---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a poll of a superseded flow marks the newer attempt's QR state done with no account behind it"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::poll_qr, finalize_in_background)
  - src/backend/storeManagers/steam/userSignIn.ts (pollQRLogin: the TS original)
severity: major
platform: any
ready: code
---

## Problem

A `poll_qr` of flow A that is in flight on its status read when a newer attempt B starts reads A's `done`, finds the
shared QR state back at `waiting` (B's start reset it), marks it `done` and starts a finalise that is superseded at
once. B's QR state is then `done` with no username and no finalise behind it: B's next poll answers `done` for an
account that was never stored.

Recorded by the 90-05 oracle (`signin_qr--superseded-poll-answers-done-for-newer`) and copied as recorded by 90-11
(D-18).

## If it ever matters

After the status read, drop the result when the slot is no longer the live one (`is_current`), answering from the
state as a poll with no slot does. The window polls on a 2 s interval and a new attempt starts on a user click, so
the race needs a click inside one status read.
