---
created: 2026-12-04T16:12:00.000Z
title: "Steam update estimate abandons an overrunning manifest summary instead of cancelling it"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/estimate.rs (wait_for_summary)
severity: minor
platform: any
ready: code
---

## Problem

When the `depot_manifest_summary` job outlasts `ESTIMATE_TIMEOUT_MS` (60 s), the estimate answers the timeout,
releases the signed-in lease and stops waiting, but the summary keeps running on its thread: it still fetches manifests
from the CDN until it ends on its own, and its later request-code asks fail against the released lease. Nothing
cancels it, because no summary cancel exists in the depot crate. A user who clicks "compute size" repeatedly on a slow
network stacks one stray summary per click.

The TypeScript `estimateBridgeUpdate` did the same (`update_estimate--estimate-timeout`, recorded by the 90.1-07
oracle; its comment says the abandoned summary "keeps running"). 90.1-17 copied it (D-18).

## Fix

Give `depot_manifest_summary` a cancel (the job id is already `summary-<appId>-<id>`) and call `JobRunner::cancel` for
it on timeout, cancel and quit. Re-record `update_estimate--estimate-timeout` with the `depot_job_cancel` call and pin
it in `golden_update_estimate.rs`.

## Resolution 2026-12-21: fixed in 90.5-04

Re-checked first (D-06): the summary arm still did not register, `summarize` still made its own token, and
`wait_for_summary` still never cancelled. All three parts were needed and are fixed:

1. `gamelib-depot` `depot_manifest_summary` now registers under `req.host_job_id()` (`summary-<appId>-<id>`, never an
   install job's id) for exactly as long as it runs, so `depot_job_cancel` and quit's `cancel_all` reach it.
2. `manifest::summarize` takes the caller's `CancellationToken` (the registry guard's) instead of building its own; a
   cancelled summary answers a `manifest_unavailable` "cancelled" failure. The 45 s deadline is unchanged.
3. `estimate.rs` `wait_for_summary` calls `cancel_summary` (`ctx.jobs.cancel(<jobId>)`) on the 60 s timeout, a caller
   cancel and a quit; it only flips a token, so the quit path gains no wait.

`update_estimate--estimate-timeout` was re-recorded with the `depot_job_cancel` call (delta reason extended in
`deltas.json`). Depot test `cancel_reaches_a_registered_summary` (tests/manifest.rs) proves a cancel reaches a running
summary and that the id is free afterwards.
