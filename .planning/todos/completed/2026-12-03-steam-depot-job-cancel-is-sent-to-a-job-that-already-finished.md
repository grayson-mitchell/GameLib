---
created: 2026-12-03T11:00:00.000Z
title: "Steam depot job cancel is sent to a job that already finished when an abort races the job's end"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/job.rs (run_depot_job, map_outcome)
  - src/backend/storeManagers/steam/depotRust/rustDepot.ts (runDepotJob)
severity: minor
platform: any
ready: code
---

## Problem

When an abort lands while a depot job is finishing, the abort listener sends `depot_job_cancel` for the job id even
though the job's run is about to return (or has returned in the depot crate). The cancel is harmless (`cancelled: true`
from the script, `false` from the real registry), but it goes to a finished job, and the outcome is then reported as
`cancelled` although the files are complete (D-UAT-09).

Recorded by the 90.1-04 oracle (`install_job--abort-raced-finished-job`) and copied as recorded by 90.1-12 (D-18):
`run_depot_job` keeps its cancel listener for the whole `JobRunner::run`, and `map_outcome` reports `cancelled` for an
aborted run whose job did not.

## Fix

Decide whether a completed job raced by an abort should report `done` (as a committed update already does) or
`cancelled`. If `done`, drop the second abort branch in `map_outcome` and re-record the case; the cancel to the finished
job then only costs a no-op registry lookup.

## Resolution 2026-12-08: fixed in 90.4-05 (c1-lib, ruled by the operator 2026-12-08)

The cancel stays: it is sent only while the run is in progress, and the registry answers a finished job with a no-op.
The reporting question was ruled c1-lib. An abort that raced a depot job which had already Completed (nothing
committed) keeps reporting `cancelled` (D-UAT-09, the user's cancel intent), and `map_outcome` now also writes the
library entry's `steamlib_resume` `markIncomplete`, the same owner op `install_native` uses after a cancel, so the entry
reads incomplete and resumable on the bridge download path too. The ACF is not rewritten (a later scan may read it
installed again, which is true). An aborted `Error` stays `cancelled` with no mark; an aborted committed update stays
`done`. `DepotOutcome.marked_incomplete` (not serialized) tells `install_native` the mark is already written, so the
native path does not write it twice. Golden `install_job--abort-raced-finished-job` keeps `{"status":"cancelled"}` and
records the owner op, with a line in the new `install_job/deltas.json`.
