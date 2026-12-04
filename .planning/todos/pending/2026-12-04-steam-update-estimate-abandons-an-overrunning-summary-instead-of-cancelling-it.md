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
