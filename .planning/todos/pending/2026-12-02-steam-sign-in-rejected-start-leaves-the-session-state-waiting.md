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
