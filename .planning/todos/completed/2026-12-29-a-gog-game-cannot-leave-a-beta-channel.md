---
created: 2026-12-29
title: "A GOG game cannot leave a beta channel: choosing Disabled keeps the old channel"
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/game/update.rs
  - src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx
resolved: 2026-12-29
resolution: "The dialog sends an empty channel for Disabled; the update then names no channel to gogdl and drops the channel from the record when it ends well. An update that names none stays on the installed channel. Not run live."
---

## Problem

In a GOG game's Change version dialog, a game on a beta channel can be set to "Disabled". Apply then starts an update with no channel in it, and
`update.rs:297` reads "no channel" as "the one the game is installed on" (`overwritten_branch.or(stored_branch)`). The update therefore stays on the
beta, and the record keeps the channel (`update.rs:423`). Found by reading the code during quick 261229-c3f; the old dialog had the same fault. Not run live.

## Solution

Tell "not named" apart from "leave the channel" in the update's arguments, send the second from the dialog, and drop `branch` from the record when
that update ends well. An ordinary update must keep the installed channel (`gog-update-keeps-the-installed-branch`). Test both.
