---
created: 2026-12-03T12:00:00Z
title: "Live-check that an Amazon install waits for its post-install programs and offers Try again on a failure"
area: windows
files:
  - src/backend/storeManagers/nile/windowsPostInstall.ts
  - src/backend/storeManagers/nile/setup.ts
  - src/backend/storeManagers/nile/games.ts
severity: medium
platform: windows
ready: live-gate
found_by: "Owed by quick 261203-nwx, 2026-12-03: unit-tested with real PowerShell, never seen on a live Amazon install"
---

## Problem

Quick 261203-nwx made nile's Windows setup wait for each fuel.json post-install program, judge its exit code against
`ValidReturns` (or 0, 1638, 1641, 3010), and ask `Setup didn't finish` with Try again / Install anyway / Cancel when one
did not start or reported an error. Cancel fails the install and withdraws the game, keeping its files. The win32 cases
ran on real PowerShell with unelevated copies of node; no live Amazon install and no program that asks for elevation was
run, so whether a non-elevated PowerShell can read an elevated program's exit code is unmeasured. The source todo is
`.planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md`.

## What to check

Run in `pnpm tauri:dev` on Windows.

1. Install an Amazon game whose post-install program asks for elevation. Accept the prompt. The install finishes only
   after the program has exited, and the nile log shows its exit code (`Setup: ... exited N`).
2. Repeat and decline the prompt. The `Setup didn't finish` dialog names the game. Choose Try again: the prompt appears
   again.
3. Repeat and choose Cancel. The toast says `Installation Failed`, the game is not listed as installed, and its files
   are still in the install folder. Install again runs the setup again.
4. Install a game whose redistributable returns 1638 (already installed) or 3010 (restart required). The install
   finishes as done with no dialog.
