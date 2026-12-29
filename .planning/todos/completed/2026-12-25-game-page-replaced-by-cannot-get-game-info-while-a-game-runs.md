---
created: 2026-12-25
title: The whole window turns into "Error: Cannot get game info" while a GOG game runs
area: ui
severity: medium
platform: any
ready: human
files: []
---

## Problem

99-20 Sitting W, item 29, Balrum (GOG) on 0.16.0. Four seconds after Play, with the game starting, the window went blank and
showed only "Error: Cannot get game info". Log:

```
08:46:04 [ERROR] [Gog]: stdout = false and res.abort = false in getInstallInfo
08:46:04 [ERROR] [Frontend]: Error: Cannot get game info
```

"Refresh library" on that error page did not clear it (five more of the same error). Navigating away and back restored the game
page; Stop then worked. A second launch a few minutes later did not show it.

## Fix

A failed install-info fetch on a running game must not replace the window with an error page; keep the page and show the
failure where install info is used. Find why `getInstallInfo` returned nothing right after a launch (gogdl busy with the
launch?). The untracked todo `2026-12-07-game-page-install-info-failure-shows-generic-error.md` on the Windows machine covers
the same message from another cause; merge them at triage.

## Status after quick 261227-hqh (2026-12-27)

The page now stays and offers Retry where the install details would be. Not known: why gogdl gave no answer right after Play. Needed to
close: gamelib.log from the Windows machine, 2026-12-25 around 08:46 (Balrum).

2026-12-30: `ready:` set to `human`, since only that log can move it.

## Closed 2026-12-30: fixed for the user, the first cause cannot be found any more

The log is gone: GameLib keeps `gamelib.log` and one `.old`, and both on the Windows machine are from 2026-12-29 or later (read on 2026-12-30).

- The page stays and offers Retry (quick 261227-hqh).
- The old log had no "Error running command" line. That fits a gogdl that failed while PowerShell reported exit code 0, the fault fixed by
  `7046f72367` (quick 261229-do8). This is a guess from the code, not proven.
- Since that fix a failed run logs its exit code, so a repeat will say more. Open a new todo with that log if it happens.
