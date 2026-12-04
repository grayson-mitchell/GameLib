---
created: 2026-12-05T12:00:00Z
title: "Live-check on Windows that the GOG setup permission notice is on screen before the UAC prompt dims the desktop"
area: gog-install
files:
  - src/backend/storeManagers/gog/setup.ts
severity: minor
platform: windows
ready: live-gate
found_by: "Owed by quick 261205-arm, 2026-12-05: unit-tested on a fake clock, never seen at a live UAC prompt"
---

## Problem

Quick 261205-arm added a 3 s lead (`SETUP_PERMISSION_NOTICE_LEAD_MS`) on the unref'd boot clock between the `Windows
will ask for permission` notice and the first elevated spawn of GOG setup, and none on Try again. The order is
unit-tested on a fake clock, but no live UAC prompt has been seen with it. The source todo is
`.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`.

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
4. If the banner is still not seen before the dim, or 3 s feels slow, record the measured gap and file a todo to
   retune `SETUP_PERMISSION_NOTICE_LEAD_MS`.

## Links

- Quick 261205-arm (added the lead; D-01 to D-05)
- Quick 261204-bjw (D-A, D-B)
- Quick 261204-vo6 (recorded the live check that found the same-second hand-off)
- `.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`
