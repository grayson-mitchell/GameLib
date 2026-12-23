---
created: 2026-12-17T12:00:00.000Z
title: "gamelib-launch move_install_real: the Windows move progress test sometimes sees a 0% chunk"
area: launch
files:
  - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
severity: minor
platform: any
ready: code
---

## Problem

`a_windows_move_progress_carries_the_bytes_and_an_eta_of_the_real_source_tree`
(`move_install_real.rs`, the assertion at line 604) is flaky on macOS. Found during the 92.2
validation audit (2026-12-17, HEAD `92572cb965`): run alone with
`cargo test -p gamelib-launch --test move_install_real`, it passed twice and failed once in three
runs, and it failed once in the full crate run. The failing message is
`{"progress":{"bytes":"0 B","eta":"","file":"pak0.bin","percent":0},"status":"moving",...}`, so the
test saw a 0% progress message where it asserts that every message is 50%.

The test dates from 91.2-20 (`fd61e77bd0`), and 92.2 never touched it. It is not a 92.2 gap.

## Solution

Find out where the 0% message comes from: either the fake robocopy emits a 0% line before its 50%
chunk and the two race, or the production mover sends an initial progress message before the
source-tree size is summed. If the 0% message is real production behaviour, assert on the last
message (or skip messages below 50%) instead of on every one. If it is the fake's timing, make the
fake's output deterministic.

## Resolution (2026-12-23, quick 261223-mnh)

The flaky assertion is gone with the derived bytes: the test now checks that every message has blank bytes and a blank ETA, and does not assert the percent, which depends on how the pipe splits the output.
