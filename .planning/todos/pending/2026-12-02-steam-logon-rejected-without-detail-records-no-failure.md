---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: a logon-rejected refusal with no failure detail records no failure and no verdict"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::note_logon_rejected)
  - src/backend/storeManagers/steam/rustSession.ts (acquireSession: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

When the CM facade answers `{ok:false, refusal:"logon-rejected"}` with no `logonFailure`, the policy still reports
`logon-rejected` to the caller but records nothing: `logon_failure()` is `None` and no verdict is sent. A caller told
"rejected" cannot ask why.

Recorded by the 90-04 oracle (`session--logon-rejected-without-detail`) and copied as recorded by 90-08 (D-18).

## If it ever matters

Record a `LogonFailure` with message `unknown` and no eresult, and judge it as not a credential refusal (no verdict).
The facade always attaches the detail today (`facade.rs`, `session_acquire`), so this is a latent trap, not a live one.
