---
created: 2026-12-23T00:00:00Z
title: Add Game (sideload) Finish takes a long time to close the window
area: library
severity: minor
platform: any
ready: live-gate
files:
  - src/frontend/screens/Library/components/InstallModal/SideloadDialog/index.tsx
  - src/frontend/state/libraryState.ts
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

Finish waited for a library refresh that asked for a game update check (`checkForUpdates: true`). That check is not scoped to
sideload: it asks GOG, Epic, Amazon and Steam in turn. In `gamelib.log` of 2026-12-30 the same check, run at boot, took from
20:21:08 to 20:21:19, about 11 seconds. The Finish press itself was not timed. The artwork lookup is not on the Finish path.

## Fixed 2026-12-30

- Finish no longer asks for an update check; a sideloaded game has no updates.
- The sideload list now follows its store, as the other stores' lists do. `addNewApp` is a send, so the quicker refresh could
  otherwise read the list before the new game was stored, and the game would be missing.

A test covers each half, and both fail without the fix.

## Live check

- [x] Add a game through Add Game and press Finish. The window closes at once and the game is in the library.

Closed 2026-12-30: the live check passed on macOS (dev build).
