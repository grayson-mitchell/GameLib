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

## Seen on Windows (99-20 Sitting W, item 37, 2026-12-25)

A move of Bloody Hell that failed on a locked file (`robocopy exited with code 9`, after about 20 s) left a partial copy of 234
of 235 files in the destination, with no word to the user. Moving again to the same folder completed over it. Nothing was lost,
but a user who picks another folder after the failure leaves about 450 MB behind without knowing.
