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

## Resolution (2026-12-04)

Fixed in quick 261204-5kx (fix commits `5de9bff43`, spawnAsync, and `650988bff`, runWineCommand; docs commit
`19372ae00`, the channel docs). The serialised reply is bounded; the window is not shrunk to 512 KiB.

Why not the smaller window: the callers were checked first. `processListing`
(`src/backend/storeManagers/steam/processListing.ts`) returns the whole stdout of `ps -axo pid=,command=`, and
`bottleProcessMonitor.ts` scans every line of it. macOS `ps` uses unlimited columns off a terminal, so every full command
line is in the listing, and the window drops the front of a stream, so a cut listing silently loses processes. The same
listing on the other runner path already gets a 4 MiB `maxBuffer` (`bridge/drm/bottleProcesses.ts`). Every parsed
`runWineCommand` stdout is a targeted `reg query` (`sharedRedistInstall.ts`), which is tiny, and the other `spawnAsync`
readers are a few lines each. A 512 KiB window would have cut a large listing for no gain.

The rule: each stream answers the longest tail of what it wrote, starting on a UTF-8 character boundary, whose JSON string
form (serde_json's escaping, without the quotes) is at most 4 MiB (`ByteWindow::reply_text` in `stream.rs`, used by
`spawn_async` and `Shared::answer`, both wine arms). `"` and `\` cost two, as do backspace, tab, LF, form feed and CR;
every other control character costs six; everything else costs its UTF-8 length. Two full windows of control bytes now
answer 699,050 characters per stream, about 8 MiB in the `{ id, ok, result }` envelope, against about 48 MiB before. Text
with nothing to escape keeps its last 4 MiB exactly as before; text with LFs or quotes keeps slightly less only once its
escaped form passes 4 MiB (a `ps` listing of 100-byte lines loses about 1% of its 4 MiB, from the front). callRunner is
unchanged (512 KiB `WINDOW_BYTES`, `trimmed_text`, its own reply-size test).

The oracle (`tests/window_oracle/mod.rs`) restates `tail` as the escaped-length rule, measures with `serde_json` itself
(no hand-written escape table) and calls no production code; it self-checks fit and maximality with whole-string
serde_json calls. Its `trimmed` and `recorded_trimmed` had no caller and were removed. Both `result-window-byte-tail`
deltas name quick 261204-5kx and the rule; the pinned delta counts stay 4 (spawn_async) and 1 (wine_launch).

Evidence (Windows, `-j 2`). RED, Task 1: `an_escape_heavy_run_answers_the_oracle_tail_in_one_sidecar_reply` failed at
`golden_spawn_async.rs:474`, `left: 4194304, right: 699050` (Run A's stderr, raw 4 MiB against the oracle's tail), with
the other 5 golden tests passing. RED, Task 2: `a_wine_answer_of_two_full_windows_of_control_bytes_fits_one_sidecar_reply`
failed at `wine_command.rs:665`, `left: 4194304, right: 699050`. After: the `runner::stream`, `runner::spawn_async` and
`runner::wine_command` lib tests are 18 passed, 0 failed (14 before); `golden_spawn_async` 6 passed (5 before);
`golden_wine_launch` 15 passed (15 before); the whole crate 424 passed, 0 failed (419 before). `cargo fmt --check` exits
0, pinned clippy (1.99.1) shows no warning in `gamelib-launch`, and the scoped prettier check over `spawnAsync.ts` and
`runner.ts` passes, with only JSDoc lines changed there.
