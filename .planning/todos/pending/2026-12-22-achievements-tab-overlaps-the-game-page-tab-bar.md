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
