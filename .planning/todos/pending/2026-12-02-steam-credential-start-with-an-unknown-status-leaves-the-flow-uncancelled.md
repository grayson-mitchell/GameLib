---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a credential start reply with a flow id but an unknown status opens a flow that is never cancelled"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::start_credentials)
severity: minor
platform: any
ready: code
---

## Problem

A `signin_credentials_start` reply with a `flowId` but a status that is neither `guardRequired` nor `waiting` (such
as `denied`) is treated as a failure with no flow cancel, so the flow it opened is left to its own deadline.

Recorded by the 90-05 oracle (`signin_credentials--start-error`) and copied as recorded by 90-11 (D-18).

## If it ever matters

Fire the flow cancel on that path. The CM drops an unattended flow at its own deadline (120 s / 180 s), so the cost
is a flow that lingers, not a leak.
