---
created: 2026-12-22T00:00:00Z
title: Epic's alternative (code) sign-in form fails on every try with a locale error
area: auth
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Login/components/Runner/index.tsx
  - src-tauri/crates/gamelib-legendary/tests/golden_login.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3e. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Operator decision (2026-12-27)

Remove the code form. Sign-in through the login window stays.

## Problem

Phase 98.5 live gate, item 49, launch 25: three attempts with Epic's code form (14:10:51, 14:11:16, 14:12:05) each logged
`Failed to login with Legendary: [Core] WARNING: Getting locale failed: ValueError('not enough values to unpack (expected 2, got 1)')`.
The operator says the code form has not worked as expected for a long time. The login-window path works.

## Fix direction

A decision first: fix the code form or remove it. Removing it follows the "drop retired surface outright" rule (Phase 98 D-09, no
users yet, no back-compat). To fix it, reproduce the locale failure (Legendary reads a locale such as `en` with no region, and
splits it into two parts) under a controlled `LANG`/`LC_ALL` and pass a full locale to the Legendary call.

Source: the `test: 49` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
