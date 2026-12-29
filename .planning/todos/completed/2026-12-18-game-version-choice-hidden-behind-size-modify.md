---
created: 2026-12-18
title: Game version choice is hidden behind Size > Modify, with no sign of a chosen old version
area: ui
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Game/GamePage/components/InstallTab/SizeRow.tsx
  - src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx
resolved: 2026-12-29
resolution: "Quick 261229-c3f. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Operator decision (2026-12-27)

Put the version choice and the pinned state on the Install tab's Version row.

## Problem

Operator feedback, 2026-12-18, signed 0.15.6, during the 92.2 operator gate (GOG title installed at an older build, then
updated):

1. The **Modify…** button sits on the Install tab's **Size** row, but the most useful thing in the dialog it opens is the game
   version. Nothing about "Size" suggests that is where the version lives.
2. After choosing an old version, the Install tab gives no feedback about that choice. It should show that an older version is
   selected (it is also pinned, so update checks are skipped).

## Solution

Tidy up the Install tab: give the version its own fact row (with the version, whether it is pinned, and the action to change
it), following the sketch-findings rule that each action sits next to what it changes. Needs a short design decision first.
