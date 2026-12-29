---
created: 2026-12-23
title: Amazon still reads signed in when nile's token file is missing
area: amazon
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-nile/src/auth/probe.rs
  - src-tauri/crates/gamelib-nile/src/library/refresh.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3e. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Found while testing quick 261223-ne2, on a throwaway config with nile 1.2.0. With `current_user.json` present and its
`<md5>.enc` token file gone, `nile library sync` exits 1 with `AttributeError: 'NoneType' object has no attribute 'encode'`.
That is not the unreadable-token crash GameLib recognises, so the outcome is `unknown` and Amazon should go on reading as
signed in. Not run in the app. Signing out and in again is the way out.

## Solution

Answer `expired` when the account file names a user and that user's token file does not exist (a check on disk, before or
after the run), rather than matching another nile message.
