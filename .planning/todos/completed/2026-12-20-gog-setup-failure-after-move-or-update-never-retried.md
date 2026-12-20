---
created: 2026-12-20
title: GOG setup that fails after a move or update is never run again
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/game/move_install.rs:247
  - src-tauri/crates/gamelib-gog/src/game/update.rs:459
---

## Problem

Source: 92.2 code review WR-30. Move and update answer `done` and only log when `setup` fails.
The game stays in the bottle's `installed_games`, so the next Play does not run setup again.
After a move the registry entries still name the old folder; after an update a new setup step is
skipped. The user is not told.

## Solution

For an error where `SetupError::retry_can_cure` is true, remove the game from `installed_games`
so the next Play runs setup under the launch hook's one-retry bound. If the skip is meant to be
permanent, notify the user instead.
