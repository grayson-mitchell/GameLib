---
created: 2026-12-22T00:00:00Z
title: The Achievements tab content overlaps the game page tab bar
area: ui
severity: minor
platform: any
ready: live-gate
files:
  - src/frontend/screens/Game/GamePage/components/Achievements.tsx
---

## Problem

Phase 98.5 live gate, item 35, launch 13: on a game's Achievements tab the content overlaps the tab bar, so the operator could not
click a tab to leave it. Noticed during item 35; which game and which window size were not asked.

## Fix direction

Reproduce on the operator's Mac with a game that has many achievements and at a short window height, then give the tab content its
own scroll region below the tab bar (the game page's other tabs already do this). Note the game and the window size in the
reproduction before changing the layout.

Source: the `test: 35` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).

## Fixed 2026-12-30 in da6f187ad7, live check passed

Cause: `.extraInfoTabs` has `overflow-x: auto`, so its automatic minimum height is 0 and tall tab content shrank it. Measured in
headless Chrome with the real stylesheet and simplified markup, 50 achievements, 1280x600 window: the bar was 5.7px high, and is
56px with `flex: none`. The panel already had its own scroll region.

- [x] In the app, open a game with many achievements (GOG), make the window short, and open the Achievements tab. The list scrolls
      under the tab bar and the other tabs can be clicked.

## Closed 2026-12-30: the live check passed on macOS (operator)
