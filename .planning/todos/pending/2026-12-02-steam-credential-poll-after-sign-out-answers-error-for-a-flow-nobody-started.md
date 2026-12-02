---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: after a sign-out the credential state is error while the QR state resets to waiting"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::sign_out)
severity: minor
platform: any
ready: code
---

## Problem

The sign-out resets the credential session state to `error` and the QR state to `waiting`, so a credential poll
right after a sign-out answers `error` for a flow nobody started.

Recorded by the 90-05 oracle (`signin_credentials--poll-without-start`) and the 90-04 `signout--*` goldens, and
copied as recorded by 90-11 (D-18).

## If it ever matters

Reset both to `waiting`. The credential poll has no live slot after a sign-out, so only a poll before the first
start of the next attempt can see the `error`.
