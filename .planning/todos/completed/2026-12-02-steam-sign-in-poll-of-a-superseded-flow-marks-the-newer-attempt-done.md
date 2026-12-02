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

## Resolution (2026-12-03)

Fixed in quick 261203-7fx (fix commit `6f0ce9b51`, `SignIn::poll_qr` in `signin.rs`). A status read that lands after
its flow stopped being the live one is dropped: the poll changes no QR state, no last-logged status and nothing of the
newer slot, starts no finalise, and answers from the current QR state, as a poll with no slot does. The liveness check
and the writes it guards are one hold of the state lock, and the finalise starts after the lock is released.

The todo named only a late `done`. The check sits above every branch, so it also covers a late `error` (the CM answers
`cancelled` for the flow a newer start dropped, which made the newer attempt's next poll answer `error`), a rotated
challenge URL, a failed read, a flow that was already finalising, and a sign-out during the read. The race also did
not need a click: the window starts a new attempt itself 110 s after the last one (`SteamLogin/index.tsx`,
`qrRefreshTimerRef`), nominally on the same tick as its 55th poll.

The recorded golden `signin_qr--superseded-poll-answers-done-for-newer` is kept as the TypeScript wrote it. The one
deliberate difference is named in `signin_qr/deltas.json`, and the replay derives its expected steps 2 and 3 from
recordings. `src/backend/storeManagers/steam/userSignIn.ts` was already deleted (90-17), so only the Rust was changed.

Evidence (run on Windows, `gamelib-steamsvc`): before the fix, `signin_superseded_poll` (3 tests) and the delta replay
failed. The late `done` answered `{"status":"done"}` and left the newer attempt's QR state at `done`, the late `error
cancelled` left it at `error`, a rotated challenge answered the dead URL, and a rejected read moved the last-logged
status. After the fix `signin_superseded_poll` is 3 passed, `golden_signin_qr` 4 passed, the credential and sign-out
goldens are unchanged, and pinned clippy (1.99.1) has 0 warnings. `golden_client_setup` fails on this machine both
before and after (Windows temp paths against recorded `<HOME>` paths), which this change does not touch.

The credential half has the same missing check and is filed separately:
`2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state`.
