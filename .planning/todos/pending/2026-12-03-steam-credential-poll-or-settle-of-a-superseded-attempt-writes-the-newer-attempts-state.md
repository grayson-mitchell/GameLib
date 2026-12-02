---
created: 2026-12-03T00:00:00.000Z
title: "Steam sign-in: a credential poll or settle wait of a superseded attempt writes the newer attempt's credential state"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::poll_credentials, wait_settle, wait_settle_loop)
severity: medium
platform: any
ready: code
---

## Problem

The credential half has the same missing check that `poll_qr` had (fixed in quick 261203-7fx). `poll_credentials`
writes `done` (and starts a finalise that `run_finalize` refuses at once) or `error` into the shared credential state
after its status read, and `wait_settle_loop` writes `error` when its flow errors or its reads run out, without
asking whether the flow is still the live one.

A newer `startCredentialLogin` resets that state to `waiting` and cancels the old flow, and the CM then answers
`cancelled` for it. The newer attempt is then told `done` with no username, or `error`, which the window shows as
"This Steam sign-in expired or was declined". No golden records it.

## If it ever matters

The check `poll_qr` has since quick 261203-7fx: after the status read, take the state lock once, drop the answer when
the slot is not the live one (`State::is_live`) and answer from the state, with the write in the same lock hold. Start
any finalise after the lock is released (`finalize_in_background` takes the same lock). In `wait_settle_loop` the
`error` write needs the same guard, and the loop-head `is_current` check does not cover a read that lands late.
