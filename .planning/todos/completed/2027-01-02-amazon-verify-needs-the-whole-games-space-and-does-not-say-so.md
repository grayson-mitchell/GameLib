---
created: 2027-01-02T08:10:00.000Z
title: An Amazon Verify needs free space for the whole game, and its message does not say that space is the cause
area: nile
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-app/src/repair.rs
  - src-tauri/crates/gamelib-nile/src/game/install.rs
  - src/frontend/components/UI/ActionOutcomeNotice/index.tsx
---

## Problem

Seen on Windows on 2027-01-02 in live check H2 (`verify-windows-amazon-full.jsonl` in spike 100), with Squirrel with a Gun
(3.3 GB) and one damaged file of 24 MB. Two things:

1. With 1 GB free, Verify repaired nothing. nile 1.2.0 compares the free space with the size of every file of the game
   (`total_size` in `nile/downloading/manager.py`), not with what is damaged, and stops with "Not enough space available".
   With enough space it wrote only 23 MB.
2. The app and the notification say "Verify failed. Details are in the log." Only the log gives the cause, "there is not
   enough free disk space" (`amazon_reason` in `repair.rs`), and nothing says how much space is needed.

The game stays installed and nothing else is lost. Verify works once there is room for the whole game.

## Solution

Not decided. Smallest: when nile gives this reason, say that the disk is too full to verify, and how much space the game
needs (the sizes in its manifest, which GameLib reads before the run). The first point is nile's own check, so it needs a
change there.

## Done 2027-01-02 (`fb9a96e1b6`)

Quick 270102-i7p: the app and the notification say that space is the cause and how much the store needs. nile still asks for
the size of the whole game: that check is its own. Live check H10 in `LIVE-CHECKS.md` is owed.
