---
created: 2026-12-22T00:00:00Z
title: Phase 99 Windows checks not run - runtime box, Epic overlay, Amazon, installer signature, EA or Ubisoft title
area: verification
severity: medium
platform: windows
ready: human
files:
  - .planning/phases/99-sidecar-deletion/99-UAT.md
  - .planning/phases/98.4-shell-cutover-sign-in-capture-links-quit-and-boot/98.4-UAT.md
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

The Phase 98.5 live gate ran on the Mac only (D-11), and the Windows halves of the 98 family's deferred checks were carried
into Phase 99. 99-20 Sitting W (2026-12-25) ran most of them: shortcuts and the Steam shortcut (99-UAT #34, #35), the
locked-file move (#37), the link over the named pipe (#38) and the Visual C++ case with the runtime (#39) pass. The GOG icon
(#36) has its own todo. The test failures of #52 were closed by quick 261227-d5n with a run on Windows.

Five checks were not run. Each is `skipped` in `99-UAT.md`.

## What is open

- #40, the Visual C++ box on a machine without the runtime (`98.4-UAT.md` #17): needs Windows Sandbox or a fresh virtual
  machine.
- #44, the Epic overlay in a game: needs an installed Epic game built with Epic Online Services.
- #48, an Amazon install, play and uninstall: needs time to download the only uninstalled Amazon game.
- #50, the installer signature check: needs PowerShell 7 at `C:\Program Files\PowerShell\7\pwsh.exe`.
- #51, an EA or Ubisoft title and its launcher: needs an owned Epic game that installs through one of them.
