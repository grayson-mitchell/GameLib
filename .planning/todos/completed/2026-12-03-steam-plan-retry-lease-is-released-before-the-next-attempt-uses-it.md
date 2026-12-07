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

## Resolution 2026-12-08: closed in 90.4-08, no code (option-a, ruled 2026-12-08)

The operator ruled option-a on 2026-12-08: close the todo with no change. The acquire between plan-build attempts is the reconnect wait. The signed-in session rebuilds a dropped CM connection behind an `acquire`, so taking the `plan-retry` lease is what waits a reconnect out before the next attempt, and `with_plan_build_retry`'s doc comment already says so. The lease is released at once because the wait is all it is for; the next attempt runs over the caller's lease. Neither alternative was chosen: option-b (a new `InstallCm` wait method and a lease-free `gamelib-steamsvc` entry point) and option-c (handing the fresh lease to the next attempt). The five retry goldens (`plan_build--retry-*`) are unchanged.
