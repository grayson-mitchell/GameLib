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

## Resolution (first machine, quick 261128)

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

## Resolution (second machine, quick 261129)

Fixed in quick 261129-adt, in two commits.

**Where the window is now.** `commandRunner.ts` and its `memoryLog` were deleted in 88.2-24 (`686537757`). The window was
`ChunkWindow` in `gamelib-launch/src/runner/stream.rs`, used by three runners: callRunner, spawnAsync and runWineCommand.
This fix is callRunner's result, which is what the todo names.

**The decision.** A byte window, not a line window: a line window still cuts a pretty-printed JSON reply that has many
lines, and is unbounded on one huge line. `ByteWindow` keeps the last 512 KiB (`WINDOW_BYTES = 524_288`) of each stream
exactly as the child wrote it, starting at the first UTF-8 character boundary at or after `len - 512 KiB`. It does not
snap to a line start, so the same text always gives the same window, whatever the reads.

512 KiB because the result goes back to the sidecar as one JSON line on `launch_runner_call`, an unbounded channel
(`UNBOUNDED_RUST_CHANNELS` in `sidecarRpc.ts`). The sidecar drops a line over `MAX_LINE_LENGTH` (10 MiB), and
`answerOversizedFrame` answers only an `invoke` frame, so an oversized reply would leave the call waiting forever. A
control byte serialises as six characters, so two windows of 512 KiB come to at most 6 MiB and fit; the old 50 reads of
64 KiB per stream could come to 38.4 MiB and did not.

No separator is inserted between reads. Quick 261129-adr, which landed first, had already removed the `"\n"` join of
stderr, so this change adds no further result difference for stderr: both streams answer the stream as written, trimmed
once, and the error handler gets the raw stdout then the raw stderr text.

**The goldens.** Re-derived the house way, because the TS recorders were deleted and no recorded JSON is edited. The
named delta `result-window-bytes` in `golden/runner/deltas.json` records the change. `tests/chunk_oracle/mod.rs` answers
the whole printed stream per pipe from each case's chunks (it calls no `gamelib_launch` function). Every recorded
stream is checked to be under a test-local 512 KiB, so the oracle needs no cut of its own (the largest is 4,878 bytes).
`the_byte_window_delta_changes_the_recorded_results` pins what it changes beyond `result-trimmed-once`: 1 result string
and 1 error-handler text, both in `runner-transcript-legendary-install-progress` (60 stdout reads, which the 50-chunk
window had cut to the last 50). `expected/`, `cases.json` and `MANIFEST.json` are untouched.

**The tests.**

- `stream.rs` unit tests: the same text through one push, one character, seven characters and one line at a time gives
  one window; 60 progress lines under the cap are all kept; a cut inside a character drops the whole character; memory
  stays at most twice the cap after every push; an empty push changes nothing; the cap is pinned at 524,288.
- `two_full_windows_of_control_bytes_fit_one_sidecar_reply` in `call_runner.rs`: two full windows of control bytes with
  a 4 KiB `fullCommand` serialise under 10 MiB, and the old 50 x 64 KiB form serialises over it.
- Two real-pipe tests in `tests/runner_real.rs`: `a_sixty_read_transcript_keeps_every_line_whatever_the_reads` and
  `a_run_past_the_byte_window_keeps_its_last_bytes_whatever_the_reads` (567,000 bytes in many writes, the result is the
  last 524,288 bytes trimmed). They are `#![cfg(unix)]`, so they run on the macOS and ubuntu CI legs only; on Windows
  they compile (checked by lifting the cfg for a type-check and clippy) and cannot run for want of `/bin/sh`.
- RED: with the oracle on the whole stream and the production window unchanged, `golden_runner_replays_every_case`
  failed, "1 of 93 cases differ from the TS golden", naming `runner-transcript-legendary-install-progress` (result
  stdout began at `Progress: 18.33% (11/60)`, the want at `1.67% (1/60)`).
- Guard mutation: `WINDOW_BYTES` set to 4096 failed `golden_runner_replays_every_case` on the same case, and failed
  `the_byte_window_cap_is_512_kib` (left 4096, right 524288). Restored.

**What is unchanged.** spawnAsync and the launch runWineCommand keep the 50-chunk `ChunkWindow`, and `golden_spawn_async`
and `golden_wine_launch` are as before. They are tracked by
`.planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md`.

**The fix commits, by subject:** "fix(quick-261129-adt): a callRunner result holds the last 512 KiB of each stream,
whatever the pipe's reads" and "test(quick-261129-adt): real pipes keep 60 reads whole and a run past the byte window
keeps exactly its last bytes".

No live-app run was made.

## Merge of the two fixes (2026-11-30)

Both machines closed this separately. `ByteWindow` is quick 261129-adt's. callRunner keeps 512 KiB per stream (so a reply fits one 10 MiB sidecar line); spawnAsync and runWineCommand keep quick 261128-spr's 4 MiB (`WIDE_WINDOW_BYTES`). The golden/runner delta is adt's; the spawn_async and wine_launch deltas are spr's.
