---
created: 2026-11-29T12:00:00.000Z
title: "A spawnAsync or runWineCommand result can be too large for one sidecar reply line"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs (WIDE_WINDOW_BYTES)
  - src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs
  - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
  - src/backend/sidecar/sidecarRpc.ts (UNBOUNDED_RUST_CHANNELS, MAX_LINE_LENGTH)
severity: minor
platform: any
ready: code
---

## Problem

Narrowed at the 2026-11-30 merge. Both runners now use the byte window (quick 261128-spr), so the chunk-count half of
this todo is done. Their cap is 4 MiB per stream. A control byte serialises as six characters, so one reply can still
come to about 48 MiB, over the sidecar's 10 MiB `MAX_LINE_LENGTH`; the sidecar drops that line and answers nothing.
`launch_spawn_async` and `launch_wine_command` are both unbounded channels, so no timeout answers either. Plain text
near 4 MiB on both streams comes to about 8 MiB and fits.

## Solution

Choose a cap that fits (callRunner uses 512 KiB, `WINDOW_BYTES`) or bound the serialised reply. Update the
`result-window-byte-tail` deltas in `golden/spawn_async` and `golden/wine_launch` and `tests/window_oracle/mod.rs`, and
add the reply-size test `call_runner.rs` has.
