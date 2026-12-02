---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a poll answers done before the finalise succeeds, so the window can be told done and then error"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (poll_qr, poll_credentials, finalize_in_background)
severity: medium
platform: any
ready: code
---

## Problem

A poll marks the QR or credential state `done` before finalisation has succeeded, and answers `done` with no
username. When the finalise then fails (superseded), the background owner flips the state to `error`, so the
renderer can be told `done` and then `error`.

Recorded by the 90-05 oracle (`signin_credentials--guard-submit-overlapping-poll`, every `*-done-without-username-first`)
and copied as recorded by 90-11 (D-18).

## If it ever matters

Answer `waiting` until the finalise settles, and move the state to `done` only with the username. The window's
2 s poll interval makes the extra round trip cheap.
