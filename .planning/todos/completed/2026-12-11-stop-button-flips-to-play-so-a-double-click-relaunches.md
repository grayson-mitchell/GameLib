---
created: 2026-12-11T04:10:00.000Z
title: "The game page's Stop button turns back into Play at once, so a double-click on Stop relaunches the game"
area: ui
files:
  - src/frontend/screens/Game/GamePage/components/MainButton.tsx (one button: Stop while playing, Play otherwise; onClick → handlePlay)
  - src/frontend/screens/Game/GamePage/playClickedLatch.ts (the Play-click latch; there is no Stop-side counterpart)
  - src/frontend/screens/Game/GamePage/index.tsx (playClicked / isLaunching / isPlaying wiring)
severity: minor
platform: any
ready: code
---

## Problem

Found during the 96.2 live test on 2026-12-11 (bridged game 1297900, CrossOver). The operator
double-clicked Stop on a running game: the first click stopped it, and the second click landed on
the same button after it had already turned back into Play, so a second launch started.

The dev log shows the sequence back to back with nothing in between:

```
steamlaunch_stop: answered
steambridge_session_stop: answered
steamlaunch_play: answered
```

`MainButton.tsx` renders one button that is Stop while `is.playing` and Play otherwise, both going
through `handlePlay`. Once the stop reply arrives the status leaves `playing` and the very next click
is a launch. `playClickedLatch.ts` guards the Play side (a click holds the button until the backend
reports `launching`/`playing`/`done`/`error`); nothing guards the Stop side.

Not caused by the 96.2 review fixes; it is a pre-existing UI rough edge. Low blast radius (an
unwanted relaunch the user can stop again), but on a bridged game a relaunch costs a full bottle
settle and shim placement.

## Solution

Add a Stop-side latch mirroring `playClickedLatch.ts`: a Stop click disables the button (or shows
"Stopping") until the backend status for that game reaches `done`/`error`, plus a short floor
(a few hundred ms) so a double-click's second event cannot fall through even if the status flips
fast. Cover it with a component test that fires two clicks on Stop and asserts `handlePlay` launches
nothing on the second. Applies to every store's game page, not only Steam.
