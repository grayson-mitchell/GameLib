---
created: 2026-12-23T00:00:00.000Z
title: "Tell the user about a leftover folder from an interrupted move"
area: library
files:
  - src-tauri/crates/gamelib-launch/src/move_record.rs
  - src-tauri/src/move_native.rs
severity: minor
platform: any
ready: human
---

## Problem

Follow-up to 261223-hqo (per-destination move records). The records now keep every unfinished move, so a leftover
folder is tracked and a repeat move into it resumes. The user is still never told one exists: nothing at boot or in the
game's settings says "a move of this game to <folder> was interrupted". Moving into an unrecorded leftover is refused
until the user removes it by hand, and the user has no way to know why or where it is. Records of a game that is later
uninstalled also stay in `moves-in-progress/`.

## Solution

Needs a UX decision first (a notice at boot, a line in the game's settings, or an offer to finish or discard the move),
then frontend and locale work. Also clear a game's records on uninstall.
