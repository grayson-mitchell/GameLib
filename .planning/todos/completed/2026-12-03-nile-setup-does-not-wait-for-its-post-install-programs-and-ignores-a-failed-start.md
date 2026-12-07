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

## Resolution (2026-12-03)

Closed by quick 261203-nwx (commits 14040d9b3, 52894f3d4, cfe0d0e92, d518de163, and the docs commit that moved this file).

- PD-01 wait for the program, not what it leaves behind: `-PassThru` and `$p.WaitForExit()`, never Start-Process's own
  `-Wait`. Measured by hand on this host (Windows PowerShell 5.1.26100, a program that leaves a detached child sleeping
  20 s and exits at once): `-Wait` returned after 21559 ms and 21524 ms, with the child finished; `-PassThru` with
  `WaitForExit()` returned after 692 ms and 715 ms, with the child still running. Actions run one after another.
- PD-02 three outcomes: an exit code (a marker line on stdout), no process to wait for (logged, not counted), or a
  failure (Start-Process or the wait threw; the message goes to stderr and powershell.exe exits 1). A failure fails
  whatever ValidReturns says.
- PD-03 ValidReturns: the publisher's integers as written when it holds at least one, else 0, 1638, 1641, 3010.
- PD-04 AlwaysRun is read nowhere, on purpose; the reason is written on the type in `common/types/nile.ts`.
- PD-05 `HideWindow === true` adds `-WindowStyle Hidden`; powershell.exe is spawned with `windowsHide: true`.
- PD-06 any failure asks one dialog, Try again / Install anyway / Cancel (`cancelId: 2`); Try again re-runs only the
  failed actions with byte-identical argv.
- PD-07 Cancel fails the install: `withdrawNileInstallAfterSetupFailure` removes the installed.json entry, re-reads the
  installed map, drops the cached install info, sends `refreshLibrary`, keeps the files, and `install()` resolves
  `status: 'error'`. Shortcuts are added only after the setup check.
- RED at HEAD a4b46f797 (Task 1): 62 cases across `windowsPostInstall.test.ts` and `setupPostInstall.win32.test.ts`,
  34 failed and 28 passed. The changed builder cases failed on the old statement text; the parser, judge and runner
  cases failed because the exports did not exist; on real PowerShell, the 1.5 s program's file was not there when
  `setup()` resolved, the second action's file did not exist yet (ENOENT), every exit-code case and the missing-program
  case got `undefined` instead of `{ blockingFailures }`, and `install()` resolved `done` for a program exiting 7 under
  `ValidReturns: [0]`. Task 2 RED: 16 cases in `setupFailure.test.ts`, 14 failed (`runPostInstallActionsWithRetry` and
  `askNileSetupRetry` were not functions); the withdrawal case and the no-PostInstall case passed, as both had landed
  with Task 1.
- GREEN: the three nile suites 79 passed (42 any-OS builder/parser/runner, 16 any-OS retry/dialog/withdrawal, 21 win32
  real-PowerShell, of which the 11 a4o cases are unchanged in intent); with `setup.engine`, `storeLaunchHooks` and
  `fakeHomeIsolation`, 108 passed, 0 failed, 0 skipped. `powershellLiteral`, the GOG `windowsElevation`,
  `setupElevation.win32` and `setupFailure` suites passed. No `gl-nwx-*` or `gl-a4o-*` folder and no probe process was
  left.
- Not run: no live Amazon install and no program that asks for elevation, so whether a non-elevated PowerShell can read
  an elevated program's exit code is unmeasured. CI jest is ubuntu-only, so it runs only the any-OS cases. Filed as
  `2026-12-03-nile-post-install-wait-and-retry-live-check`.
