---
created: 2026-11-29T21:00:00.000Z
title: "A legendary progress value cut by a pipe read boundary is lost: nothing is buffered across chunks"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:379-487 (each regex runs on the chunk alone)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (ProgressState::on_chunk, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--install-capture-title--split-mid-line.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11, Pitfall 1). The parser reads the chunk the runner
delivered, with no carry of a partial line. Every `split-mid-line` case emits 0 updates, for both real transcripts that
otherwise emit 8. A pipe is free to cut a line anywhere, so on a busy machine some progress lines are never read; the
next report repeats the figures, so the loss shows as a gap in the progress bar rather than a wrong number.

## Solution

Not part of the port: it replays at the recorded boundaries because that is what the TS does. A Rust parser can
buffer the unterminated tail of each pipe and parse whole lines, once the goldens are re-recorded as a deliberate delta.

## Resolution 2026-12-10

Fixed in a53a784d7d (91.2-17, D-48 A). Each pipe's unterminated tail is held and the parser reads whole lines; delta key legendary-progress-whole-lines.
