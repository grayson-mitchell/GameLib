---
created: 2026-12-13T12:00:00.000Z
title: "GOG's change-install-path has no Rust op, so the thin router's changeGameInstallPath records nothing"
area: gog
files:
  - src/backend/storeManagers/gog/router/gogRouterLibrary.ts (changeGameInstallPath warns and does nothing)
  - src/backend/storeManagers/gog/library.ts:1092 (the TS body: the installed.json record and the in-memory entry)
  - src/backend/gamedetails/dispatch.ts:315 (the cross-runner `changeInstallPath` caller)
  - src-tauri/crates/gamelib-gog/src/game (no op records a changed install path; a move records its own)
severity: medium
platform: any
ready: code
resolved: '2026-12-27, quick 261227-hqf: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

Found during 92.1-07. `LibraryManager.changeGameInstallPath(appName, newPath)` is a required member, and the cross-runner
`changeInstallPath` channel calls it for every runner. The Epic router has a Rust channel for it (`legendary_change_install_path`).
GOG has none among the 28 `RUST_GOG_*` channels: `gog_move_install` records the path of a move it ran itself, but nothing records the
path of a game the user moved by hand and then pointed GameLib at.

So once 92.1-10 constructs the router, `GogRouterLibrary.changeGameInstallPath` logs "changeGameInstallPath is not routed to Rust
for GOG" and changes nothing: the game page's "change install path" for a GOG game silently does not stick. The TS body
(`library.ts:1092`) set `install_path` on the `installed.json` entry and on the in-memory entry, and added `folder_name` for a Mac
bundle whose picked folder was the parent.

## Solution

Add a `gog_change_install_path` op to `gamelib-gog` (the `installed.json` record plus the mirror frame, with the Mac `folder_name`
rule and the 92-23 removal census not needed since nothing is deleted), give it a channel and a shim in `gogrust/libraryShims.ts`
with a schedule row, and make the router member one shim call. Do it before 92.1-10 constructs the router, or accept the gap
for that window.
