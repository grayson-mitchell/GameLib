---
created: 2026-12-04T23:00:00Z
title: "The GOG setup permission notice goes out the same second as the UAC prompt, so it is not seen before the desktop dims"
area: gog-install
severity: minor
platform: windows
ready: code
files:
  - src/backend/storeManagers/gog/setup.ts
found_by: 'Item 6 of the 2026-12-04 Windows live check of 2026-11-29-gog-declined-setup-retry-live-check.md, recorded by quick 261204-vo6'
---

## Problem

In the 2026-12-04 Windows live check (Balrum, GOG id 1769415595, `pnpm tauri:dev`), the `Windows will ask for
permission` notification was handed off at 21:33:40, the same second as `Running 3 elevated steps under one prompt`.
It reached Windows (the operator found it in the notification center, stamped 9:33 pm) but was not seen before the
UAC prompt dimmed the desktop. Whether a banner showed after the prompt or Focus Assist held it was not determined.
Try again raised no second notification (one at 21:45:12, none at the 21:45:25 retry), as D-B intends.

The logged time is the hand-off to Windows, not when a banner was displayed.

## Background

Quick 261204-bjw added `announceSetupElevation` (`gog/setup.ts` ~L222), called once in the elevated flush of
`runGogSetup` immediately before `runElevatedStepsWithRetry` (~L287), fire-and-forget through `notify()`. Its D-B
chose no delay before the prompt. The live check's item 6 said to file this todo if the notice was never seen before
the prompt, which reopens that part of D-B. D-A (an OS notification, because setup often runs with GameLib in the
background) is not reopened.

## Fix direction

Options for the fixer to weigh; none is decided here.

- (a) A short, bounded wait between the notice and the first elevated spawn, only before the first prompt, never
  before a Try again (the dialog is the notice there, per D-B). This code runs in the Node sidecar, so any timer must
  follow the sidecar exit contract in gamelib-conventions: `unref()` it and keep it bounded. The wait also counts
  against the install stall window of
  `2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md` (seconds against 8
  minutes).
- (b) Send the notice earlier in `runGogSetup`, when the elevated steps are first queued, so the gap comes from real
  work rather than a sleep.

No ordering helps if Focus Assist holds the notice; the retry dialog's wording stays the fallback.

## Done when

- A test pins the order: notice, then the gap, then the one elevated spawn; and no gap and no second notice on Try
  again.
- A Windows live run shows the banner on screen before the UAC prompt dims the desktop.

## Links

- The closed live check: `.planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md` (item 6)
- Quick 261204-vo6 (recorded it)
- Quick 261204-bjw (D-A, D-B)
- `.planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md`
