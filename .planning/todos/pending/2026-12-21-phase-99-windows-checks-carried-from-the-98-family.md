---
created: 2026-12-22T00:00:00Z
title: Phase 99 Windows checks carried from the 98 family
area: verification
severity: medium
platform: windows
ready: blocked
files:
  - .planning/phases/98.1-shell-cutover-settings-and-global-config/98.1-UAT.md
  - .planning/phases/98.2-shell-cutover-play-refresh-and-game-management/98.2-UAT.md
  - .planning/phases/98.2-shell-cutover-play-refresh-and-game-management/98.2-VERIFICATION.md
  - .planning/phases/98.4-shell-cutover-sign-in-capture-links-quit-and-boot/98.4-UAT.md
---

## Problem

The Phase 98.5 live gate runs on the Mac only (D-11). The Windows halves of the 98 family's deferred checks are not in
`98.5-UAT.md` and were never run. This is D-11's other-OS half.

## Items

- `98.1-UAT.md` #9, Windows parts: desktop and start-menu shortcuts, Steam shortcut and the GOG icon are created and removed.
- `98.2-UAT.md` #9, Windows half: the tests build and pass; a move with a real robocopy and a locked file ends quickly and the
  old folder is deleted only after a complete copy.
- `98.2-VERIFICATION.md` human item 10 (the robocopy item): the same move check, plus building and running the tests on
  Windows (review WR-02, requires human verification).
- `98.4-UAT.md` #16: a second `GameLib.exe "gamelib://launch/<installed game>"` hands the link over the named pipe to the
  running instance, launches the game, and `gamelib.log` names the source "windows pipe".
- `98.4-UAT.md` #17: without the Visual C++ runtime the start shows the download prompt; with it, nothing.

## Fix

Run these on the Windows machine as part of Phase 99 and record each result here or in Phase 99's UAT.
