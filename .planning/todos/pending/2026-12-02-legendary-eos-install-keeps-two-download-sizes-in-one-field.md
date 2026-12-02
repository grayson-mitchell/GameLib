---
created: 2026-12-02T06:10:00.000Z
title: "The EOS overlay install stores the probe's size in bytes and the install run's own MiB figure in one `current_download_size`, so the percent maths mixes the two"
area: legendary
files:
  - src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts:107-166 (install)
  - src/backend/storeManagers/legendary/games.ts:388-420 (setCurrentDownloadSize, onInstallOrUpdateOutput)
  - src-tauri/crates/gamelib-legendary/src/eos.rs (install)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (set_current_download_size)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--install--macos-fresh.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-10 eos golden (D-20 candidate 3), copied by 91-17 (D-15). `install` runs the size probe, converts its MiB figure to bytes (`247.00 MiB` is `258998272`) and sets that as the overlay's current download size. The `-y` run's own `Download size: 247.00 MiB` line then overwrites it with the MiB figure (`247`) inside the progress parser, and the percent is `(downloaded + (total - current)) / total` over a total in bytes rounded to MiB, so the two units meet in one sum. The golden's `currentDownloadSize` ends at `247` after a `258998272` was set.

## Solution

Not part of the port. Keep one unit: either set the probe's size in MiB (the parser's unit) or stop overwriting it from the `-y` run's line. Update `golden/eos` (every install case's `overlayGame` and progress payloads) and the replay together.
