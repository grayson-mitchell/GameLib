---
created: 2026-12-23T00:00:00.000Z
title: "Tell the user about a leftover folder from an interrupted move"
area: library
files:
  - src-tauri/crates/gamelib-launch/src/move_record.rs
  - src-tauri/src/move_native.rs
severity: minor
platform: any
ready: live-gate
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

## Status 2026-12-30

Built in quick `261230-l01`. User decisions: a line under Location on the Install tab, no boot notice; Finish move and Delete leftover (files only
the leftover holds go back into the install first); uninstall deletes the leftover too, but keeps the save folders in it.

Owed, the live check, with a small Epic, GOG or Amazon game:

1. Move it to another disk, quit GameLib midway, start it again: the Install tab shows the line. Finish move completes it.
2. Interrupt another move, use Delete leftover: the folder is gone and the game still verifies.
3. Interrupt another move, uninstall the game: the leftover folder is gone.

## Live check passed 2026-12-30 (scripted, macOS)

The real app (debug build of `main`) in a throwaway HOME, a clone of GOG's Warbreeds with filler files, a disk image as the second disk, and the
page's own buttons clicked by script. Every file was compared by checksum.

- Crash midway, restart: the line names the folder; with the disk unplugged there is no line and the record is kept. Finish move: all files arrived.
- Delete leftover: nothing before Yes, No changes nothing. A split and an unsplit game were both whole afterwards.
- Uninstall: only the save folder stayed in the leftover; game and record gone.

Not covered: macOS's `openrsync` had removed no source file when interrupted, so the split game and the save in the leftover were made by hand, as GNU
rsync would leave them. The native Quit question was not answered (the app was ended instead). The move was started through its channel, not the folder
picker. Epic, Amazon, Windows and Linux were not run.
