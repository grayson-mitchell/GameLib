---
created: 2026-12-03T00:00:00.000Z
title: "Steam bottle provisioning runs any SteamSetup.exe already in redist, so a copy truncated by a kill or a full disk is run in the bottle on every re-provision"
area: steam
files:
  - src/backend/storeManagers/steam/provisionBottle.ts (provisionBottle, step 5: the existsSync skip in front of downloadSetupPayload)
  - src/backend/storeManagers/steam/setupDownloads.ts (downloadSetupPayload, the TypeScript downloadFile)
severity: medium
platform: any
ready: code
---

## Problem

`provisionBottle.ts` step (5) has the same existence-only skip the guided client install had (fixed in quick
261203-7fy). It downloads the CrossOver bottle's `<steam_store>/redist/SteamSetup.exe` only when `existsSync` says the
file is not there, still through the TypeScript `downloadFile`, which joins its downloaded chunks into the final path in
place. A kill or a full disk during that join leaves a truncated `SteamSetup.exe` at the final path. Every later
re-provision then runs it in the bottle, until the user deletes the file by hand.

It is not elevated: it runs inside the user's own bottle, so the cost is a failed or broken Steam install in that bottle,
not a privileged launch of a corrupt file.

## Direction

The same rule as 261203-7fy: trust only an installer this process downloaded whole. Either in `provisionBottle.ts` itself
(remember the size of the file this run finished, in memory, and download again when the file at the path is anything
else), or when the file is ported to Rust, which is what to prefer: Phase 96 owns `provisionBottle.ts` and
`setupDownloads.ts`, and `ClientSetup::fetch_payload` in `gamelib-steamsvc` is the model to copy. Do not fix it ahead of
that port unless a user hits it.
