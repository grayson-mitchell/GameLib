---
created: 2026-12-30
title: "Bridged games cannot open steam:// links: the bottle has no handler for them"
area: steambridge
severity: medium
platform: macos
ready: code
files:
  - .planning/todos/pending/2026-12-30-live-checks-of-batch-261230-tdo.md
---

## Problem

Seen in All Will Fall (2706020) in the live check of quick 261230-tdo, 2026-12-30, engine Wine-Staging 11.20. Clicking the game's
Workshop button does nothing. The game's `Steam.dll` holds `steam://openurl/https://steamcommunity.com/app/2706020/workshop/` and
uses `OpenURL`; no Steam API call reached the bridge helper. The bottle's `system.reg` has `Software\Classes\http` and
`Software\Classes\https` with `winebrowser.exe` as their open command, and no `Software\Classes\steam`. Short-lived Wine processes
appeared in the log in the minute of the clicks.

The missing handler as the cause is read from the registry and the game's strings. It was not tested by adding one.

## Fix direction

Register `steam` as a URL protocol in the bridge bottles, new and existing, so the link reaches Mac Steam. Check first whether
`winebrowser.exe` passes a `steam://` link on to macOS on both engines (CrossOver and Wine-Staging). Consider which `steam://`
actions a game may trigger: `openurl` is what this game needs.

## Progress

2026-12-30, quick 261230-tzd (`b697d26666`): cause confirmed and fixed. Both engines pass a `steam://` link on to Mac Steam once
the bottle has the handler, and every bridge launch now adds it when it is missing. Live check passed
in All Will Fall: the launch registered the handler and the Workshop button opened the page in Mac Steam.
