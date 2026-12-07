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
status: CLOSED
resolution: 'Live-checked on Windows 11 2026-12-05 by quick 261205-dn0 with Squirrel with a Gun: items 1-3 PASS (a non-elevated PowerShell reads an elevated program exit code); item 4 not observed live (no program returned 1638 or 3010) and left to the unit tests of quick 261203-nwx; the check found the game shown as not installed after a finished install; one follow-up todo filed'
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

## Live check result (2026-12-05)

Run in `pnpm tauri:dev` on Windows 11, with the operator answering every UAC prompt. Game: Squirrel with a Gun
(Amazon, `amzn1.adg.product.cd30d5a5-1a36-4888-be23-f87e0a488431`). Its fuel.json PostInstall runs three programs:
`dependencies\VS\vcredist_x64.exe /q /norestart` (ValidReturns [0, 5100]),
`dependencies\VS\vcredist_x86.exe /q /norestart` (ValidReturns [0, 5100]) and
`dependencies\DirectX\DXSETUP.exe /silent` (no ValidReturns, so the defaults apply); all three raised a UAC prompt.
Caravan SandWitch was tried first, but its PostInstall is empty (the log said "No PostInstall instructions"), so it
exercises nothing. Log: `%LOCALAPPDATA%\gamelib\logs\gamelib.log`. Recorded by quick 261205-dn0. Items 1-3 passed,
item 4 was not observed live, and the check found one defect outside its items (below).

1. PASS. 06:15:19 executing vcredist_x64; 06:16:09 `Setup: dependencies\VS\vcredist_x64.exe exited 0` (the install
   waited about 50 s for it); 06:16:16 vcredist_x86 exited 0; 06:16:36 DXSETUP exited 0; 06:16:36
   `Finished Installation`. This answers the open question in Problem: a non-elevated PowerShell does read an
   elevated program's exit code (three real integers came back).
2. PASS. 09:40:17 `vcredist_x64.exe exited 1602, which is not one of [0, 5100]` (vcredist self-elevates, so a
   declined prompt is exit 1602, user cancelled); 09:40:33 vcredist_x86 exited 1602; 09:40:34 `DXSETUP.exe did not
   run: This command cannot be run due to the error: The operation was canceled by the user.` (DXSETUP is
   manifest-elevated, so Start-Process threw); 09:40:34 `3 post-install program(s) did not finish, asking whether to
   retry`. The operator confirmed the `Setup didn't finish` dialog named the game. Try again re-ran all three
   (09:41:00-09:41:07, three prompts again, declined again).
3. PASS (toast and library state as the operator confirmed). 09:41:19 `Amazon setup did not finish for Squirrel with
   a Gun failedPrograms=3 so it is not marked installed; its downloaded files were left in place`, then the
   DownloadManager `Installation ... failed` line. The toast said `Installation Failed` and the game was not listed
   as installed. nile's installed.json no longer listed it; the install folder still held SquirrelGun.exe, Engine,
   dependencies and fuel.json. Install again, accepting the prompts: 09:47:12 vcredist_x64 exited 0, 09:47:17
   vcredist_x86 exited 0, 09:47:35 DXSETUP exited 0, `Finished Installation`, so setup ran again. With VC++ already
   present the vcredist re-run exited 0, not 1638, so the [0, 5100] ValidReturns produced no false failure.
4. NOT OBSERVED LIVE. No program returned 1638 or 3010; only 0 and 1602 were seen. The todo closes with no residual
   check owed: the judgement this item exercises is pure code over an integer (`postInstallActionWorked` against
   `DEFAULT_VALID_RETURNS`, `0, 1638, 1641, 3010`), unit-covered by quick 261203-nwx in
   `src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts` ("uses 0, 1638, 1641 and 3010 when the
   action lists no ValidReturns") and in the real-PowerShell case of
   `src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts` ("judges exit 3010 with no ValidReturns
   by its exit code"). Items 1 and 2 proved live that a real exit code from an elevated program reaches that
   judgement, so a live 1638 or 3010 would only re-prove list membership, and it needs a game whose program returns
   one, which none to hand does. No todo is filed for this item.

### Found during the check: the game shows as not installed after a finished install

After both Squirrel with a Gun installs that finished (`Finished Installation` at 06:16:36 and 09:47:35), the game
page / library did not show the game as installed until the operator navigated away and back (or the app
restarted). Backend state was correct both times: nile `installed.json` and `store_cache/nile_library.json` had
`is_installed: true` with the right path, `Finished Installation` was logged, and the post-install
`Refreshing library... Game list updated, got 3 games` ran. So the renderer's view was stale; the install did not
fail. The cause was not investigated. Filed as the follow-up below.

### Follow-ups

- `2026-12-05-amazon-install-shows-not-installed-until-the-game-page-is-reopened.md` (the defect above)
