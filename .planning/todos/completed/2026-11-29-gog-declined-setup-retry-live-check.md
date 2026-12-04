---
created: 2026-11-29T09:00:00Z
title: "Live-check GOG setup elevation on Windows: the notice before the prompt, Try again after a decline, and Cancel failing the install"
area: gog-install
files:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/games.ts
severity: medium
platform: windows
ready: live-gate
status: CLOSED
resolution: 'Live-checked on Windows 11 2026-12-04 by quick 261204-vo6: items 1-4 PASS, 5 skipped (no update available), 6 notice not seen before the prompt, 7 uninstall prompt names Windows PowerShell; the check also found the stall watchdog failing the install while the retry dialog waits; three follow-up todos filed'
found_by: "Owed by quick 261129-21q, 2026-11-29: the source todo asked to confirm live by declining once"
---

## Problem

Quick 261129-21q made a failed elevated GOG setup launch reach the install result: a `Setup didn't finish` dialog
offers `Try again` / `Cancel`, and Cancel fails the install and withdraws its installed record. The fix is
unit-tested, with the win32 cases run locally, but no live decline has been observed. The source todo is
`.planning/todos/completed/2026-11-27-gog-declined-setup-uac-reports-install-success.md`.

Quick 261204-bjw closed the sibling `2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md` (now in
completed/): a Windows notification now goes out just before the setup prompt. Items 6 and 7 check it.

## What to check

Run in `pnpm tauri:dev` on Windows.

1. Install a GOG Windows game with setup steps (Balrum was the original case). Decline the UAC prompt. The
   `Setup didn't finish` dialog names the game.
2. Choose Try again and accept the prompt. Setup runs, `unins000.exe` exists, and the install toast says finished.
3. Repeat, but choose Cancel. The toast says `Installation Failed`, the game is not listed as installed, and the
   files are still in the install folder.
4. Press Install again into the same folder, accept the prompt, and the game installs normally.
5. Optionally, decline during a GOG update. The dialog appears, and the update still reports finished (D-C).
6. During item 1's install, just before the UAC prompt, a Windows notification titled `Windows will ask for
   permission` names the game and says the prompt may name Windows PowerShell (quick 261204-bjw). Record whether it
   was on screen before the prompt dimmed the desktop, whether it showed only after the prompt, or whether Focus
   Assist held it. Also check that Try again (item 2) raised no second notification. If the notification is never
   seen before the prompt, file a todo for a short wait before the elevated launch.
7. Uninstall a GOG game and note what the UAC prompt names (quick 261204-bjw D-E). If it names Windows PowerShell,
   or nothing a user would connect with the game, file a todo for an uninstall notice.

## Live check result (2026-12-04)

Run in `pnpm tauri:dev` on Windows 11 with Balrum (GOG id 1769415595) installed into
`C:\Users\grays\Games\GameLib\Balrum`. Log: `%LOCALAPPDATA%\GameLib\logs\gamelib.log`. Recorded by quick 261204-vo6.
Items 1-4 passed, item 5 was skipped, items 6 and 7 produced follow-up todos, and the check found one defect outside
its items (below).

1. PASS. The UAC prompt was declined and the `Setup didn't finish` dialog named Balrum (operator confirmed). The log
   at 21:33:40 shows `Running 3 elevated steps under one prompt` (scriptinterpreter.exe, vcredist_x86,
   vcredist_x64); at 21:33:47 `Elevated step exited with code 1`, then `Elevated steps failed, asking whether to
   retry`. This first run's dialog was left unanswered, which is where the stall-watchdog defect below appeared, so
   item 2's pass comes from a second run.
2. PASS (second run, answered promptly). 21:45:18 declined, dialog shown; 21:45:25 Try again re-ran the same 3 steps
   under one prompt, which was accepted; 21:45:42 `Finished Installation of 1769415595`. `unins000.exe` is present
   and `installed.json` lists 1769415595.
3. PASS (toast and library state as the operator reported). 21:50:44 decline; 21:50:45 Cancel. The log shows `GOG
   setup did not run for Balrum failedLaunches=1 so it is not marked installed; its downloaded files were left in
   place` and DownloadManager `Installation of 1769415595 failed with: GOG setup did not run (the elevated launch
   failed or its Windows permission prompt was declined)`. The install folder kept its files.
4. PASS. 21:51:27 Install again into the same folder, prompt accepted; 21:52:35 `Finished Installation`;
   `installed.json` lists it.
5. SKIPPED. The item is optional and no GOG update was available.
6. NOT SEEN BEFORE THE PROMPT. The `Windows will ask for permission` notification was handed off at 21:33:40, the
   same second as the batched elevated launch. It reached Windows (the operator found it in the notification center,
   stamped 9:33 pm) but was not seen before the UAC prompt dimmed the desktop. Whether a banner showed after the
   prompt or Focus Assist held it was not determined. Try again raised no second notification (one at 21:45:12, none
   at the 21:45:25 retry), which is what quick 261204-bjw D-B intends, so that half passes.
7. The GOG uninstall UAC prompt names `Windows PowerShell` (operator). The uninstall itself worked: at 21:48:21 it
   ran `unins000.exe /VERYSILENT ... /KEEPSAVES`, kept `files\saves`, and logged `Finished uninstalling`. Quick
   261204-bjw D-E expected the prompt to name the uninstaller, because the uninstall elevates one step directly.

### Found during the check: the stall watchdog fails the install while the retry dialog waits

On item 1's first run the dialog opened at 21:33:47 and was left unanswered. At 21:41:38, with the dialog still
open, the log shows `Stall watchdog tripped for 1769415595 but no abort controller is registered — nothing could be
signalled`, `Installation of 1769415595 failed with: install stalled — no progress observed for 480s (no-progress
bound 8m)`, `No in-flight download to abort ...`, `Installation of 1769415595 failed!`, and a Balrum failure
notification. The operator pressed Cancel at 21:43:34 (setup not marked installed, files left in place). Cause: the
GOG setup and its retry dialog run inside the `withStallTimeout`-wrapped `.install()` at
`src/backend/downloadmanager/utils.ts` ~L262, so time spent on the UAC prompt or the dialog counts as no download
progress against the 8-minute `INSTALL_NO_PROGRESS_TIMEOUT_MS`. Filed as the first follow-up below.

### Follow-ups

- `2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md` (the defect above)
- `2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md` (item 6)
- `2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md` (item 7)
