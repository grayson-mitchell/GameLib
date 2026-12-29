---
created: 2026-12-29
title: "A Steam game's After exit script does not run when GameLib quits before the game ends"
area: steam-launch
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
  - src-tauri/crates/gamelib-steambridge/src/session/adopt.rs
---

## Problem

Found while building 261229-txd (by reading the code, not seen live). The after script a Steam game owes is held in memory only. When
GameLib quits, it ends a bridged game without running the script, and a game launched without Steam may outlive GameLib. Neither gets its
After exit script later. For other stores the launch funnel keeps the owed script and runs it at the next start (D-31).

A bridged game left open by a crash is not affected: it is picked up at the next start and owes the script again.

## Solution

Keep the owed after script on disk, as the funnel does, and settle it at the next start once the game is gone.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `0f850e7412`. Pressing Play again before the old script has run drops it. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
