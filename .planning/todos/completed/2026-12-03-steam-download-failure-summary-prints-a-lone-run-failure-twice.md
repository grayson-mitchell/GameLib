---
created: 2026-12-03T09:57:00.000Z
title: "Steam download-failed log line prints a lone run-level stall twice (first: and run:)"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs (format_download_failure_summary)
  - src/backend/storeManagers/steam/depot/outcome.ts (formatDownloadFailureSummary: the TS original)
severity: minor
platform: any
ready: code
status: "CLOSED 2026-12-06 as accepted trivia: the failure summary repeats a lone run failure in its log line; log text only, no behavior effect. Reopen if it ever causes a real problem."
---

## Problem

When the only failure is the run-scoped stall, the summary reads
`0 file failure(s), classified as steam.download.error.stalled; first: file="" <stall text>; run: <stall text>`. The
`first:` record is the run failure (a run failure wins the primary pick), and the `run:` fragment prints it again. It
is a log line only, so the cost is a longer, repetitive line in `gamelib.log`.

Recorded by the 90.1-06 oracle (`errors--format-download-failure-summary`, step 4) and copied as recorded by 90.1-11
(D-18).

## If it ever matters

Leave out the `run:` fragment when the primary record is the run failure, and change the golden in a separate,
recorded step.
