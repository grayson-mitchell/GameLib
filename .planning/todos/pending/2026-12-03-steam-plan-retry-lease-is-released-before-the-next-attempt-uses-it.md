---
created: 2026-12-03T10:40:00.000Z
title: "Steam plan-build retry takes a plan-retry lease and releases it before the next attempt"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/plan.rs (with_plan_build_retry)
  - src/backend/storeManagers/steam/depot/plan.ts (withPlanBuildRetry)
severity: minor
platform: any
ready: code
---

## Problem

Between attempts `withPlanBuildRetry` acquires a `plan-retry` lease and releases it at once, before the pause. The next
attempt still goes over the caller's lease (`leaseId` 1 in every retry golden), so the re-acquire only waits out a
reconnect behind the session policy; it never changes the session the call uses, and the session log shows a lease that
did nothing.

Recorded by the 90.1-04 oracle (`plan_build--retry-attempt-1-fails` and every retry case) and copied as recorded by
90.1-12 (D-18).

## Fix

Decide what the re-acquire is for. If it is only a reconnect wait, a session-policy call that waits for the connection
without minting a lease says so; if the retry should use a fresh lease, pass its id to the next attempt. Re-record the
retry cases.
