---
created: 2026-12-05T10:00:00Z
title: "After an Amazon install finishes, the game page and library show the game as not installed until you navigate away and back"
area: library-ui
files: []
severity: medium
platform: windows
ready: live-gate
found_by: 'The 2026-12-05 Windows live check of 2026-12-03-nile-post-install-wait-and-retry-live-check.md, recorded by quick 261205-dn0: seen after both Squirrel with a Gun installs that finished'
---

## Problem

After an Amazon (nile) install finishes successfully, the game page / library does not show the game as installed
until the operator navigates away and back, or restarts the app. Seen twice on 2026-12-05 on Windows 11 in
`pnpm tauri:dev`, both times with Squirrel with a Gun (`amzn1.adg.product.cd30d5a5-1a36-4888-be23-f87e0a488431`),
after the installs whose `Finished Installation` was logged at 06:16:36 and 09:47:35. Workaround: navigate away and
back.

## What the backend held

Both times nile `installed.json` and `store_cache/nile_library.json` had `is_installed: true` with the right install
path, `Finished Installation` was logged, and the post-install `Refreshing library... Game list updated, got 3 games`
ran. So the install did not fail and the backend state was right; the renderer's view was stale. Log:
`%LOCALAPPDATA%\gamelib\logs\gamelib.log`.

## Not established

The cause was not investigated, and this todo names no source file for that reason (`files: []`). Also unknown:
whether it happens on macOS or Linux, whether it happens for Epic, GOG or Steam installs, whether it happens for an
Amazon game with no PostInstall programs, and which renderer view stayed stale (it was observed as "the game page /
library"). Nothing observed supports a suspected cause or component, or any link to the quick 261203-nwx setup
change.

## Done when

- The cause is found and recorded in this todo.
- A test pins the fix's mechanism.
- A live Windows Amazon install that finishes shows the game as installed on the game page and in the library
  without navigating away or restarting.

## Links

- `.planning/todos/completed/2026-12-03-nile-post-install-wait-and-retry-live-check.md` (the closed live check, where
  it was found)
- Quick 261205-dn0 (recorded it)
