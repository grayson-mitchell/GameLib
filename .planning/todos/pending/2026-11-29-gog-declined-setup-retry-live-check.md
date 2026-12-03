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
