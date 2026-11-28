---
created: 2026-11-27T11:00:00.000Z
title: "The runner result keeps the last 50 chunks, not the last bytes, so what a result holds depends on where the pipe cut"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs (ChunkWindow, WINDOW_CHUNKS)
  - src/backend/commandRunner.ts:100 (memoryLog counts messages, not lines or bytes)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json (chunk-boundaries)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-07 port (D-20: kept as recorded, not fixed there). `callRunner` builds a result from
the last 50 chunks of each stream, and a chunk is whatever one pipe read returned, up to 64 KiB. A run that
writes in small bursts keeps the last 50 reads (a few hundred bytes, possibly less than one line of a long
JSON reply), and a run that writes one huge read keeps all of it. Which text the caller parses therefore
depends on where the operating system happened to cut the pipe, which differs between Node and Rust and
between macOS and Linux (`golden/runner/deltas.json`, `chunk-boundaries`).

## Solution

Not part of the port. After it, decide on a window counted in bytes (or in lines) that does not depend on
read boundaries, record it as one deliberate change in `deltas.json`, and re-record the goldens with it.

## Resolution (2026-11-28, quick 261128-spr)

Fixed. The runner's result window now counts bytes, not reads.

What changed:
- `ChunkWindow` and `WINDOW_CHUNKS` are gone. `ByteWindow` (`runner/stream.rs`) keeps each stream raw as it
  arrives and answers its last `WINDOW_BYTES` = 4 MiB, cut forward to a UTF-8 character boundary. A push never
  copies the window: it appends the read and drops whole front reads once the reads behind them hold the cap,
  so memory stays at the cap plus one read.
- `callRunner` trims the whole tail once with the JavaScript whitespace set (it used to trim every read), so
  whitespace inside the text survives (`Alpha` then ` Game` is `Alpha Game`, not `AlphaGame`). Its stderr is the
  raw stderr tail trimmed once, no longer the trimmed reads joined with a newline. The error handler is given the
  trimmed stdout followed by the trimmed stderr.
- `spawnAsync` and the launch wine command answer the raw tail of each stream, untrimmed, as before.
- The cap is 4 MiB because the old worst case was 50 reads of 64 KiB (about 3.2 MiB): a large legendary or gogdl
  JSON reply that the old window held whole is still held whole.
- A unit test in `stream.rs` feeds one stream, cut many ways, and gets one answer; a cap test crosses 4 MiB with
  the raw cut inside a multi-byte character. `runner_real.rs` and `spawn_async_real.rs` check real pipes.

How the goldens compare it: "re-record the goldens" could not be done literally, because the TS recorders were
deleted in 88.2-24. The recorded files stay as the TS wrote them (no `expected/`, `cases.json` or `MANIFEST.json`
changed). The replays derive the expected text with `tests/window_oracle/mod.rs`, which calls no production
code, after proving that each recorded window text is exactly the 50-read rule's text of the recorded chunks.
The change is one delta, `result-window-byte-tail`, in `golden/runner`, `golden/spawn_async` and
`golden/wine_launch` `deltas.json`, and the count of changed texts is pinned: 4 runner results and 4
error-handler texts in 4 cases, 4 spawn_async answers, 1 wine_launch response.

The TS file this todo listed, `src/backend/commandRunner.ts`, no longer exists (deleted in 88.2-24); no live TS
code reproduces or depends on the 50-read window. The TS doc comments that still described it in words
(`src/backend/spawnAsync.ts`, `src/backend/launchrust/runner.ts` twice, `src/common/types/sidecarTransport.ts`)
were updated to the new contract in the same quick task.
