---
created: 2026-12-05T12:00:00Z
title: "Live-check on Windows that the GOG setup and uninstall permission notices are on screen before their UAC prompts dim the desktop"
area: gog-install
files:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/games.ts
  - src/backend/downloadmanager/installStallWatchdog.ts
severity: minor
platform: windows
ready: live-gate
found_by: "Owed by quick 261205-arm, 2026-12-05: unit-tested on a fake clock, never seen at a live UAC prompt"
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261205-arm added a 3 s lead (`SETUP_PERMISSION_NOTICE_LEAD_MS`) on the unref'd boot clock between the `Windows
will ask for permission` notice and the first elevated spawn of GOG setup, and none on Try again. The order is
unit-tested on a fake clock, but no live UAC prompt has been seen with it. The source todo is
`.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`.

Quick 261205-bgm added the same notice and lead before the GOG uninstall's UAC prompt, and before each DLC uninstaller
an update runs. The order is unit-tested, but no live prompt has been seen with it; the source todo is
`.planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`.

## What to check

Run in `pnpm tauri:dev` on Windows, installing a GOG game whose setup elevates (Balrum, GOG id 1769415595, was used
before).

1. The banner appears and is readable before the UAC prompt dims the desktop. In
   `%LOCALAPPDATA%\GameLib\logs\gamelib.log`, the `notify(): "Windows will ask for permission"` line is about 3 s before
   `Running N elevated steps under one prompt`.
2. Decline the prompt and choose Try again. There is no second notification, and the prompt returns without the 3 s
   pause.
3. Note whether Focus Assist or Do Not Disturb was on. No ordering can beat a held banner, and the retry dialog's
   wording is the fallback.
4. Uninstall the same game from GameLib.
   - The `Windows will ask for permission` banner appears and is readable before the UAC prompt dims the desktop. Its
     body names the game and says the prompt may name Windows PowerShell.
   - In `%LOCALAPPDATA%\GameLib\logs\gamelib.log`, the `notify(): "Windows will ask for permission"` line is about 3 s
     before the `Running elevated` line for `unins000.exe`.
5. On that uninstall prompt, choose Show more details and record the program location: `powershell.exe` or
   `unins000.exe`. This is the source todo's open question. Either way the notice's "may name Windows PowerShell" stays
   true, so record the answer, not a pass or fail.
6. If a GOG game with an installed DLC is at hand, open Modify Install, deselect the DLC and apply.
   - Each DLC uninstaller prompt gets its own banner about 3 s before it.
   - If no such game is at hand, write that the item was not checked. It is the same single-step elevation as item 4,
     so item 4's result stands for it.
7. If any banner in this list (setup, uninstall or DLC removal) is still not seen before the dim, or 3 s feels slow,
   record the measured gap and file a todo to retune `SETUP_PERMISSION_NOTICE_LEAD_MS`, which all three share.
8. In the same Balrum install, decline the UAC prompt and leave `Setup didn't finish` open for more than 8 minutes,
   then choose Try again and accept the prompt (quick 261205-cdu).
   - `gamelib.log` shows `Stall watchdog paused for 1769415595: the install is waiting on the user` before the notice,
     and `Stall watchdog re-armed for 1769415595 after Ns waiting on the user` with N above 480.
   - There is no `Stall watchdog tripped` and no `install stalled` line.
   - One `Installation Finished` notification, no failure notification, and the game is shown installed.
   - If a second game is queued, it does not start until the dialog is answered.

## Links

- Quick 261205-arm (added the lead; D-01 to D-05)
- Quick 261204-bjw (D-A, D-B)
- Quick 261204-vo6 (recorded the live check that found the same-second hand-off)
- `.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`
- Quick 261205-bgm (uninstall and DLC-removal notices; D-01 to D-06)
- `.planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`
- Quick 261205-cdu (the stall watchdog pauses while setup waits on the user)
