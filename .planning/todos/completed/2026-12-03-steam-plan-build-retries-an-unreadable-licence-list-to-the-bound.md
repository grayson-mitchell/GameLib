---
created: 2026-12-03T10:40:00.000Z
title: "Steam plan build retries an unreadable licence list three times though it can never change"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/plan.rs (get_owned_sets, with_plan_build_retry)
  - src/backend/storeManagers/steam/depot/plan.ts (getOwnedSets)
severity: minor
platform: any
ready: code
---

## Problem

`getOwnedSets` fails with "the Steam licence list could not be read" when the lease's acquire reply carried no licence
list. That is a fixed state of the lease, but the error carries no `eresult` and is not a timeout, so
`withPlanBuildRetry` retries it to the bound: three attempts, two extra `plan-retry` leases and 1 s of pauses, then the
same error. The next attempt still reads the outer lease's (absent) list, so the retry cannot succeed.

Recorded by the 90.1-04 oracle (`plan_build--licences-unreadable`) and copied as recorded by 90.1-12 (D-18):
`get_owned_sets` returns a retryable `PlanError`.

## Fix

Mark the unreadable-licences error non-retryable in `plan.rs` (fail fast, as a timeout does), or re-acquire and read
the retry lease's own list. Re-record the case either way. Only latency is affected: the install fails with the same
copy 1 s later.

## Resolution 2026-12-21: fixed in 90.5-01

Re-checked first (D-06): `get_owned_sets` still built the licence refusal with `PlanError::error`, which `retryable()`
answered true for. Chose the no-retry fix (fail closed): licences come from the lease's acquire reply, a second lease in
the same session rarely changes them, and failing at once is cheap. `PlanError` gained `not_retryable: bool` and the
constructor `PlanError::not_retryable(message)`; `retryable()` answers false for it; the refusal is built by
`licences_unreadable()` with the same message. Unit test `an_unreadable_licence_list_is_not_retried` pins it. The golden
case `plan_build--licences-unreadable` was hand re-recorded: one lease, one release, no `plan-retry` leases, `atMs` 1000
becomes 0, result unchanged; the first `plan_build/deltas.json` line records it.
