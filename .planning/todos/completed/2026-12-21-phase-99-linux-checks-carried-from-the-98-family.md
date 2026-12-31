---
created: 2026-12-22T00:00:00Z
title: Phase 99 Linux checks carried from the 98 family
area: verification
severity: medium
platform: linux
ready: blocked
files:
  - .planning/phases/99-sidecar-deletion/99-UAT.md
  - .planning/phases/98.4-shell-cutover-sign-in-capture-links-quit-and-boot/98.4-UAT.md
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

The Phase 98.5 live gate ran on the Mac only (D-11), and the Linux halves of the 98 family's deferred checks were carried into
Phase 99. 99-20 Sitting L (2026-12-25) ran the tests on Linux (99-UAT #88, an issue with its own todo) and saw no Snap warning
on a normal start (#89).

#64, a running download that goes on by itself after a restart, was `skipped` in that sitting. 99-22 observed it on the
published 0.16.0 AppImage with a GOG download (99-UAT #93, pass, 2026-12-27), so it is closed.

## What is open

- #90, a start from a Snap shows the Snap warning once (`98.4-UAT.md` #18): needs a GameLib Snap package.

## Run on 2026-12-27

Items 64 and 87 passed with Caravan SandWitch (Amazon), and item 82, the Epic overlay, with Trash Goblin; see `99-UAT.md`. This todo now
keeps only item 90, a start from a Snap, which needs a GameLib Snap package.
