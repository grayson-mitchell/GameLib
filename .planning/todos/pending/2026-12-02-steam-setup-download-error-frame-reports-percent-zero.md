---
created: 2026-12-02T05:42:00.000Z
title: "Steam setup download: the error progress frame carries the bytes so far but percent 0, after running frames that carried a real percent"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::download_payload, the error frame)
  - src/backend/storeManagers/steam/setupDownloads.ts (downloadSetupPayload: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

When the installer download fails, the `steamSetupDownloadProgress` error frame is `{state: 'error', bytes: <last>,
percent: 0}`. The running frames before it carried a real percent, so a Downloads "Setup" row that draws the last frame
jumps from, say, 25 percent back to 0 as it turns into an error.

Recorded by the 90-06 oracle (`client_setup--guided-download-fails`: `running 1048576 25`, then `error 1048576 0`) and
copied as recorded by 90-09 (D-18).

## If it ever matters

Keep the last percent on the error frame (the same state the bytes already come from). The renderer's setup row would
need to be checked first, since it may rely on 0 to mean "no progress to show".
