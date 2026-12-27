---
created: 2026-12-22T00:00:00Z
title: Phase 99 Linux checks carried from the 98 family
area: verification
severity: medium
platform: linux
ready: blocked
files:
  - .planning/phases/98.2-shell-cutover-play-refresh-and-game-management/98.2-UAT.md
  - .planning/phases/98.2-shell-cutover-play-refresh-and-game-management/98.2-VERIFICATION.md
  - .planning/phases/98.4-shell-cutover-sign-in-capture-links-quit-and-boot/98.4-UAT.md
---

## Problem

The Phase 98.5 live gate runs on the Mac only (D-11). The Linux halves of the 98 family's deferred checks are not in
`98.5-UAT.md` and were never run. This is D-11's other-OS half.

## Items

- `98.2-UAT.md` #9, Linux half: the tests build and pass on Linux.
- `98.2-VERIFICATION.md` human item 10, Linux half: build and run the tests on Linux.
- `98.4-UAT.md` #18: GameLib started from a Snap shows the Snap warning once per start; a non-Snap start shows nothing.

## Fix

Run these on a Linux machine as part of Phase 99 and record each result here or in Phase 99's UAT.

## Run in 99-20 Sitting L (2026-12-25)

The tests ran on Linux (item 88, an issue with its own todo) and a normal start shows no Snap warning (89). Still not run, each
recorded in `99-UAT.md`:

- item 90, a start from a Snap: needs a GameLib Snap package;
- item 64, a running download goes on by itself after a restart: needs a large Epic, GOG or Amazon download;
- item 87, an Amazon install, play and uninstall: needs a small Amazon game;
- item 82, the Epic overlay in a game: needs an installed Epic game that ships the EOS SDK.

## Run on 2026-12-27

Items 64 and 87 passed with Caravan SandWitch (Amazon), and item 82, the Epic overlay, with Trash Goblin; see `99-UAT.md`. This todo now
keeps only item 90, a start from a Snap, which needs a GameLib Snap package.
