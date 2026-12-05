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

## Resolution (2026-12-03)

Fixed in quick 261203-a4k (fix commit `b5d0b2c29`, `signin.rs`). `poll_credentials` has the check `poll_qr` has: after
the status read it takes the state lock once, and a read whose slot is no longer the live one changes nothing, starts
no finalise and answers from the current credential state. Every write that follows a settle wait or a finalise now goes
through `SignIn::record_if_live` (the shutdown arm and the four write sites of `wait_settle_loop`, plus the two arms of the
finalise owner), so the check and the write are one hold of the state lock instead of an `is_current` call followed by a
separate write.

The todo did not name a second hole: `start_credentials` reset the state to `waiting` in one lock hold and dropped the
old slot in the next, so between them the old flow was still the live one and a late error could pass the check and land
on the state that was just reset. `SignIn::begin_attempt` (it replaces `drop_previous`) does the reset and the drop in
one hold, for both families.

The shutdown arm of the settle wait has the same guard but no test of its own, because the shutdown token is
process-wide. Neither does the lock-hold atomicity have a test of its own.

Evidence (run on Windows, `gamelib-steamsvc`): before the fix the new `signin_superseded_poll` credential tests failed in
the rows the todo describes: a late `done` and a late `error cancelled` left the newer attempt's credential state at
`done` and `error` and the newer poll answered the same, the finalising poll marked it `done`, both `error cancelled`
settle rows (a start with no guard, a guard submit) and the run-out of the 200 reads wrote `error` into it. The rows
for a late `waiting`, a rejected read and a late `done` in the settle wait passed before and after, as controls. After
the fix `signin_superseded_poll` is 10 passed (3 before this task), the sign-in and sign-out goldens are unchanged, and
the full `gamelib-steamsvc` run is 149 passed, 0 failed.
