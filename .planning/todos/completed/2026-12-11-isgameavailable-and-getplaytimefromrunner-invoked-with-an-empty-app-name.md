---
created: 2026-12-11T08:20:00.000Z
title: "isGameAvailable and getPlaytimeFromRunner are invoked with an empty app name at boot, leaving unhandled rejections"
area: frontend
files:
  - src/frontend/hooks/constants.ts:125-130 (handleNonAvailableGames calls isGameAvailable with the appName it is given)
  - src/common/types/ipc/sidecarInternal.ts (the appName schema that rejects the empty string)
severity: medium
platform: any
ready: live-gate
---

## Problem

Seen in the 91.2-26 live gate on the signed v0.15.5 build (2026-12-11). Every boot logs 4x
`[sidecarRpc] IPC_INVALID_ARGS kind=invoke channel=isGameAvailable paths=0.appName codes=too_small` and 4 frontend
`unhandled-rejection IpcValidationError` lines (launch 2 at 20:38:35, launch 3 at 20:44:54). Launch 3 also logged
`channel=getPlaytimeFromRunner paths=1 codes=too_small` 2x at 20:45:13 and 2x at 20:46:13 (beside `legendary info Rosemallow`),
and once `kind=send channel=storeMirrorEvent paths=0.key codes=too_small` at 20:45:13. The dev build of the same session
showed the same 4 isGameAvailable lines; v0.15.3 and v0.15.4 (no Epic titles loaded) did not, so the caller is likely an Epic
library entry whose app name reaches the renderer empty.

## Fix

Find which entries carry an empty app name (Epic library or third-party entries from the Rust mirror), stop the calls at the
caller, and catch the rejection so a bad entry cannot leave an unhandled rejection.

## Code landed (2026-12-24, debug/epic-at-boot, `4a291fca6e`); live check owed

Cause: for a held title whose library entry could not be read, `getGameInfo` answered a stub with an empty `app_name`, which the card and
game page adopted. It now answers null, both calls skip an empty name, and a rejection is caught and logged. Close this when a signed-in
`pnpm tauri:dev` boot, with an installed Epic game's page opened, leaves none of these in `gamelib.log`: `too_small`,
`isGameAvailable failed`, `getPlaytimeFromRunner failed`, `Could not get game info`.

## Resolution (2026-12-24): live check passed

Dev build of `9d0e5487b4`, online boot at 10:31 with an installed Epic game page opened (`legendary info` ran at 10:32:21): none of
the four lines above appear in `gamelib.log`.
