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
