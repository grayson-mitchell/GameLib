---
created: 2026-12-03T00:00:00.000Z
title: "Steam bottle provisioning runs any SteamSetup.exe already in redist, so a copy truncated by a kill or a full disk is run in the bottle on every re-provision"
area: steam
files:
  - src/backend/storeManagers/steam/provisionBottle.ts (provisionBottle, step 5: the existsSync skip in front of downloadSetupPayload)
  - src/backend/storeManagers/steam/setupDownloads.ts (downloadSetupPayload, the TypeScript downloadFile)
  - src/backend/storeManagers/steam/setupPayloadMemory.ts (createSetupPayloadMemory, fetchWhole)
  - src/backend/storeManagers/steam/steamLaunchRuntime.ts (setupPayload)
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

## Resolution (2026-12-03)

Fixed 2026-12-03 by quick 261203-nww (commits `d115ad108` and `44bbc9111`), ahead of the Phase 96 port this todo
preferred, because the operator scheduled it in this batch. When Phase 96 ports `provisionBottle.ts` and
`setupDownloads.ts` to Rust, it copies `ClientSetup::fetch_payload` and deletes `setupPayloadMemory.ts`.

The rule is the one 261203-7fy gave the guided install. `createSetupPayloadMemory().fetchWhole(dest, download)` keeps, in
memory, the size of the `SteamSetup.exe` this boot downloaded whole. Calls run one at a time on a promise chain held for
the whole download. Only that file, while it still has that size, is run without a new download. Anything else at the
path (cut by a kill or a full disk while `downloadFile` joined its chunks in place, or left by an older build) is
downloaded again and replaced first. The size is forgotten before each download starts, so a failed re-download that
happens to leave the remembered number of bytes is still not trusted. A rejected download rejects the call, remembers
nothing and does not block the next one. `provisionBottle` step (5) goes through it in place of the `existsSync` skip, and
its catch, log line and `Failed to download SteamSetup.exe: ...` error are unchanged, so nothing runs in the bottle when
the download fails. `downloadSetupPayload` now documents the contract this relies on: a resolved call means the file is
whole, and a rejected or killed one can leave a cut file at `dest`.

Where the memory lives: in a `create*()` closure on the boot's one `SteamLaunchRuntime` (`setupPayload`), built in the
`steam-launch-runtime` boot step. The module-state census forbids a top-level mutable binding in `src/backend`, and
`managerDeps()` is rebuilt on every IPC call, so neither a module `let` nor a deps-level object would last a boot. It is
its own small module, not part of `setupDownloads.ts`, because that file imports `backend/utils` and `testServices` builds
a launch runtime for every backend suite. It arms no timer and holds no handle (sidecar exit contract).

The cost: one re-download of `SteamSetup.exe` per app run when the bottle is not yet ready, the same trade 261203-7fy
accepted. A ready bottle returns at step (3), before any download.

Counts, from this host (Windows): `provisionBottle.test.ts` 20 of 22 passing before, 23 of 25 after.
`steamLaunchRuntime.test.ts` 9 of 9 (one new assertion), `setupDownloads.test.ts` 4 of 4 and `moduleStateCensus.test.ts`
7 of 7 before and after. The new `setupPayloadMemory.test.ts` has 9 of 9, on a real temp directory. RED: the three new
`provisionBottle` tests were seen to fail on the old step (5), the cut-file test (no download, `toHaveBeenCalledTimes(1)`
got 0), the failed-download test (`done`, not `error`, the cut file was run) and the three-provision test (at its first
provision already, since the old code skips whenever a file is there). Mutations: with `fetchWhole` not waiting on the
chain, only the overlap test failed; with the size forgotten after the download instead of before, only the same-size
rejected re-download test failed (2 downloads expected, 1 seen). The module was restored with an empty diff both times.

Accepted residue: no hash or signature check of Valve's file. Two overlapping provisions still launch two installer
windows, but they now share one download. The two `GAP-17-CEF-RECREATE-RUNNING` provisionBottle tests stay red on
Windows hosts only (a path separator in the win32-recreate branch, not this change; CI is ubuntu and runs them green).
The live provisioning on a Mac with CrossOver was not run.
