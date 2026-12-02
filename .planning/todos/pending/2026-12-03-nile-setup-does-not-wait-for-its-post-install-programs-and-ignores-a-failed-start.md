---
created: 2026-12-03T12:00:00.000Z
title: "nile setup does not wait for its post-install programs and ignores a failed start"
area: windows
severity: medium
platform: windows
ready: code
files:
  - src/backend/storeManagers/nile/setup.ts (runNileSetup, Windows branch)
  - src/backend/storeManagers/nile/windowsPostInstall.ts
  - src/backend/storeManagers/nile/games.ts (install)
---

## Problem

Found while fixing quick 261203-a4o. On Windows, `runNileSetup` spawns `powershell Start-Process ...` with no `-Wait`, so
the `redist` status ends and the install reports done while the post-install programs may still be running, and several
may run at once. Windows Installer runs one install at a time, so a second MSI-based redistributable may fail; that is an
assumption, not measured. The Wine branch passes `wait: true`.

The result of `spawnAsync` is dropped. A declined UAC prompt and a missing program are both exit code 1, `setup()`
resolves, and `NileGame.install()` reports `done` with nothing logged.

The fuel.json fields `ValidReturns`, `AlwaysRun` and `HideWindow` are declared in `common/types/nile.ts` and never read.

This matters more since quick 261203-a4o: actions with two or more Args never started before, and they start now, so a
program that asks for elevation shows its own UAC prompt that nobody waits for.

## Solution

The GOG side is the model (`runElevatedStepsWithRetry`, quick 261129-21q): wait, count failures, offer Try again, fail the
install. Weigh first that `Start-Process -Wait` also waits for the processes the program leaves behind, so a program that
starts a background service would hold the install open. Decide what a failed start and a non-zero exit mean for each of
`ValidReturns` and `AlwaysRun` before wiring them.
