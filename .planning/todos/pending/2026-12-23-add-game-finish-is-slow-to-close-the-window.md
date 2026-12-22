---
created: 2026-12-23T00:00:00Z
title: Add Game (sideload) Finish takes a long time to close the window
area: library
severity: minor
platform: any
ready: live-gate
files:
  - src/frontend/screens/Library/components/InstallModal/SideloadDialog/index.tsx
---

## Problem

Phase 98.5 third re-check, launch 1 (dev): the operator added the sideload title "gate missing program" through Add Game,
pressed Finish, and noticed a long wait before the window closed.

Facts from `gamelib.log` of that launch (fixed lines only):

- `[dev-secret-vault] read key=steamGridDbApiKey` at 08:30:07, while the operator was naming the title.
- `[refreshLibrary] runner=sideload origin=sideload-add-app` at 08:30:31.

The operator pressed Finish and the window closed only after a long wait; the log lines above are the nearest evidence, and no
line marks the moment Finish was pressed or the moment the window closed.

## Cause

Not measured. A guess, not a finding: the artwork lookup (the SteamGridDB key read at 08:30:07 suggests the dialog looks up
artwork while naming) may run on Finish and block the close. The library refresh logged at 08:30:31 is another candidate.

## Solution

Time it first. Log the Finish press, the artwork lookup start and end, the refresh start and end, and the window close, then
see which step holds the close. Only after that decide what to move off the close path. Nothing was fixed in 98.5-38.
