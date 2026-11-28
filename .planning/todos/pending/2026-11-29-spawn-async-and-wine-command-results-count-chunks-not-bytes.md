---
created: 2026-11-29T12:00:00.000Z
title: "spawnAsync and the launch runWineCommand still answer the last 50 chunks, not the last bytes"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs (ChunkWindow, push_raw)
  - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs (the two ChunkWindow fields)
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs (ChunkWindow, WINDOW_CHUNKS)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/cases.json (the 50-chunk boundary cases)
severity: minor
platform: any
ready: code
---

## Problem

Quick 261129-adt moved callRunner's result to a byte window (`ByteWindow`, the last 512 KiB of each stream as written),
so what a callRunner result holds no longer depends on where the pipe cut. `spawnAsync` (`spawn_async.rs`) and the launch
`runWineCommand` (`wine_command.rs`) still build their results from `ChunkWindow`, the last 50 pipe reads of each stream.
They keep the defect the runner had: a run that writes in small bursts keeps a few hundred bytes, a run that writes one
huge read keeps all of it, and the text differs between Node and Rust and between macOS and Linux.

The same window also has the size problem. 50 reads of up to 64 KiB per stream is up to 3.2 MiB a stream, and a control
byte serialises as six characters, so one reply can come to 38.4 MiB, over the sidecar's 10 MiB `MAX_LINE_LENGTH`; the
sidecar drops that line and answers nothing. Checked: `launch_spawn_async` (`RUST_LAUNCH_SPAWN_ASYNC`) and
`launch_wine_command` (`RUST_LAUNCH_WINE_COMMAND`) are both in `UNBOUNDED_RUST_CHANNELS` in
`src/backend/sidecar/sidecarRpc.ts`, as `launch_runner_call` is, so an oversized reply there is not answered by a timeout
either.

The spawnAsync goldens are built around the 50-chunk boundary:
`spawnAsync--createspawnasync-keeps-only-the-last-50-chunks`, `spawn-async-stdout-fifty`, `spawn-async-stdout-fifty-one`
and `spawn-async-stderr-over-fifty`.

## Solution

Adopt `ByteWindow` from quick 261129-adt in both runners. Record one named delta each in `golden/spawn_async/deltas.json`
and `golden/wine_launch/deltas.json`, derive the expected text on the test side (the `tests/chunk_oracle/mod.rs` shape,
which calls no production code), check every recorded stream is under the cap, and pin the counts. Edit no recorded
golden file. Add a real-pipe test for each, as `runner_real.rs` has for callRunner.

It was not done in adt because the source todo names the runner result and the runner `deltas.json`, and sibling quick
261129-adu was editing `wine_command.rs` in the same batch.
