---
created: 2026-12-03T09:50:00.000Z
title: "Steam depot progress: every event in the first emit's millisecond bypasses the throttle, and bytes that go backwards drop the percent"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/progress.rs (ProgressMapper::on_progress, the throttle test)
  - src/backend/storeManagers/steam/depotRust/progressBridge.ts (createProgressBridge: the TS original)
severity: minor
platform: any
ready: code
status: "CLOSED 2026-12-06 as accepted trivia: progress-throttle rough edges at the first millisecond and on backwards bytes; no user-visible effect. Reopen if it ever causes a real problem."
---

## Problem

Two rough edges in the progress throttle:

- The throttle skips an event only when `t != tStart`. Every progress event that lands in the same millisecond as the
  first one goes out, however small its change, so a burst at the start sends one payload per event (and one bus
  frame each).
- `doneBytes` is taken as given. If it goes backwards (15% to 1% in the recording), the percent drops, the disk rate
  reads 0 and the ETA rises. The depot job should never report fewer done bytes, so this needs a job-side bug first.

Recorded by the 90.1-06 oracle (`progress--first-ms-and-bytes-backwards`) and copied as recorded by 90.1-11 (D-18).

## If it ever matters

Throttle by time since the last emit only (drop the `tStart` bypass after the first emit), and hold the high-water
mark of `doneBytes` for the percent. Change the golden in a separate, recorded step.
