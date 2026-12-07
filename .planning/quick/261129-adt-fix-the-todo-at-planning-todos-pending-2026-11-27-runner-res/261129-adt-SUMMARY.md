---
phase: quick-261129-adt
plan: 01
subsystem: launch
tags: [runner, call_runner, byte-window, golden-replay]
requires: [261129-adr]
provides:
  - "ByteWindow: callRunner's result holds the last 512 KiB of each stream as written, whatever the pipe's reads"
  - "named delta result-window-bytes in golden/runner/deltas.json, count pinned"
affects: [261129-adq]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/stream.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/src/runner/mod.rs
    - src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs
    - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
    - src-tauri/crates/gamelib-launch/tests/runner_real.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
decisions:
  - "Bytes, not lines; 512 KiB per stream so two windows of control bytes (6 JSON chars each) fit the sidecar's 10 MiB line cap"
  - "Tail starts at a UTF-8 character boundary; no per-read separator; trim stays adr's JS trim once"
  - "Scope is callRunner only; spawnAsync and runWineCommand keep ChunkWindow, tracked by a new pending todo"
status: complete
commits: 3
plan_head_before: 37d5c3ee0b656cf7dba0e50811ae047bb8ff7b76
plan_head_after: 049ed3ae5309ac71acabe6d1d9be7204867bca06
actuals:
  tokens: 15500
  tasks: 3
  commits: 3
completed: 2026-11-29
---

# Phase quick-261129-adt Plan 01: callRunner result window counts bytes, not chunks Summary

callRunner's result now holds the last 512 KiB of each stream exactly as the child wrote it (`ByteWindow`, cut at a UTF-8 character boundary, no separator between reads), so it no longer depends on where the pipe cut and a reply can never pass the sidecar's 10 MiB line cap.

## Commits

- `a1a7dd97b` fix(quick-261129-adt): a callRunner result holds the last 512 KiB of each stream, whatever the pipe's reads (Task 1)
- `7b1a3cb47` test(quick-261129-adt): real pipes keep 60 reads whole and a run past the byte window keeps exactly its last bytes (Task 2)
- `049ed3ae5` docs(todo): close the runner result-window todo and file the spawnAsync and runWineCommand follow-up (Task 3)

## adr's landed shape (read first)

- (a) T: each stream's text is trimmed once at both ends by the JS trim set (`is_js_space`); the error handler's text is the raw stdout then the raw stderr, not trimmed.
- (b) stderr is NOT joined with `"\n"` any more (adr removed it), so the pinned count is the 2-string branch, not 4.
- (c) adr's replay is shape A: the WANT is derived from the case script by `tests/chunk_oracle/mod.rs` (recorded form vs new form, `rewrite` by lookup in the case's own steps).

## What changed

- `stream.rs`: `WINDOW_BYTES = 512 * 1024` and `ByteWindow` (`new`, `with_cap`, `push`, `text`, `is_empty`, plus `trimmed_text`, which keeps `settle` a one-line call as adr's `ChunkWindow::trimmed_text` was). `push` drains the front once the buffer passes 2 x cap, so memory is at most 2 x cap and the drain is amortised. Seven unit tests. `ChunkWindow` and `WINDOW_CHUNKS` are unchanged for spawnAsync and runWineCommand; docs reworded.
- `call_runner.rs`: `Run`, `chunk_callback` and the unit tests moved to `ByteWindow`; `settle` answers `trimmed_text()`; both error-handler joins use `text()`; docs reworded; new `two_full_windows_of_control_bytes_fit_one_sidecar_reply`.
- `chunk_oracle/mod.rs`: adr's `new_forms` (last 50 chunks, trim once) is renamed `chunk_window_forms`; `new_forms` is now the whole printed stream per pipe, trimmed once, the error text the raw stdout then raw stderr. adr's own pin (`the_trim_once_delta_moves_the_recorded_results`) still measures from `chunk_window_forms`, so its 5/11 counts are unchanged.
- `golden_runner.rs`: `byte_window_steps`, `printed_stream`, a test-local `ORACLE_CAP` and `check_under_the_oracle_cap` (run at the top of `replay`, names the case), the replay's helper arms on the byte-window forms, `result-window-bytes` in the delta-name test, and the pin test `the_byte_window_delta_changes_the_recorded_results`.
- `deltas.json`: new `result-window-bytes`; `chunk-boundaries` last sentence amended. No file under `expected/`, `cases.json` or `MANIFEST.json` was edited (git status gate 0).
- `runner_real.rs` (unix only): `a_sixty_read_transcript_keeps_every_line_whatever_the_reads` replaces the last-fifty test; new `a_run_past_the_byte_window_keeps_its_last_bytes_whatever_the_reads`; the join test renamed `each_stream_answers_its_text_as_written`; docs updated.
- `mod.rs`: module doc names the two window kinds.
- Todo `2026-11-27-runner-result-window-counts-chunks-not-bytes` moved to `completed/` with a Resolution; follow-up `2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes` filed (`severity: minor`, `platform: any`, `ready: code`). Both channels it mentions (`launch_spawn_async`, `launch_wine_command`) were checked and are in `UNBOUNDED_RUST_CHANNELS`.

## Evidence

- Baselines after adr landed (HEAD 37d5c3ee0): `--lib runner::` 68 passed; `golden_runner` 25; `golden_spawn_async` 4; `golden_wine_launch` 14. (Plan's recorded 3 + 21 and 19 were stale, as the plan allowed.)
- RED (oracle on whole stream, production window unchanged): `golden_runner_replays_every_case` failed, "1 of 93 cases differ from the TS golden", `runner-transcript-legendary-install-progress: result 0` with stdout beginning at `Progress: 18.33% (11/60)` against the want beginning at `Progress: 1.67% (1/60)`.
- Pinned count `BYTE_WINDOW_RESULT_STRINGS = 1` and `BYTE_WINDOW_ERROR_TEXTS = 1`, both in `runner-transcript-legendary-install-progress` (2 strings, the plan's expected branch for no stderr separator). It passed on first run, so the measured number matched the expectation.
- Guard mutation, `WINDOW_BYTES = 4096`: `golden_runner_replays_every_case` failed naming `runner-transcript-legendary-install-progress` ("1 of 93 cases differ"), and `the_byte_window_cap_is_512_kib` failed (left 4096, right 524288). Restored; `git diff` shows the 512 * 1024 value.
- After the change: `--lib runner::` 76 passed (68 + 7 stream + 1 frame); `golden_runner` 26; `golden_spawn_async` 4 and `golden_wine_launch` 14 unchanged.
- Whole crate `cargo test -p gamelib-launch --no-fail-fast`: every binary ok, 0 failed (lib 193 passed). adr's deferred `the_prepare_op_answers_the_reply_with_its_log_over_a_context_with_no_tools` now passes (sibling adp has since landed); it was not touched here.
- Consumers: `cargo test --bin gamelib-shell launch_dispatch`: 66 passed, 0 failed.
- `cargo fmt -p gamelib-launch --check` exit 0; `cargo +1.99.1 clippy -p gamelib-launch --all-targets` 0 warnings.
- `runner_real.rs` type-check and clippy: temporarily lifted `#![cfg(unix)]` (restored, `git diff` shows it back) and ran clippy with `--test runner_real`: 0 warnings. Its tests then fail on Windows only for `spawn /bin/sh: The system cannot find the path` (the other 6 spawn tests fail identically), so they could not run here. The script itself was run under Git Bash: it writes exactly 567,000 bytes.
- `pnpm -s planning-gates`: 12/12.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The oracle's one `new_forms` had two meanings**
- **Found during:** Task 1
- **Issue:** The plan's "chunk-window form vs byte-window form" pin needs adr's last-50 form to survive, but adr's `new_forms` was both its pin's subject and the replay's WANT.
- **Fix:** Renamed adr's to `chunk_window_forms` (adr's pin and `trim_once_steps` use it) and made `new_forms` the byte-window form (`byte_window_steps`, the replay).
- **Files modified:** `tests/chunk_oracle/mod.rs`, `tests/golden_runner.rs`
- **Commit:** a1a7dd97b

**2. [Rule 2 - Missing] `ByteWindow::trimmed_text`**
- **Issue:** The plan's API list has `text` only; `settle` would otherwise inline the JS trim. Added `trimmed_text` (and a unit test) so the trim stays one named call, as adr left it for `ChunkWindow`.
- **Commit:** a1a7dd97b

`mod.rs` (the doc reword) was assigned to Task 2 by the plan and landed there, as planned.

## Known Stubs

None.

## Threat Flags

None. T-261129-adt-01 and -02 are mitigated by the frame test and the memory-bound test; -04 by the whole-stream oracle with a test-local cap and the guard mutation.

## Owed to CI / live checks

- `runner_real.rs` is `#![cfg(unix)]`: its two byte-window tests (and the rest of the file) run only on the macOS and ubuntu legs of `rust-test.yml`. They type-check and lint clean here, but have not run. No CI run had happened when this was written.
- The macOS leg's clippy equality ceiling sees cfg(unix) code that this machine linted only through the lifted-cfg trick.
- No live-app run was made.

## Self-Check: PASSED

- stream.rs `pub struct ByteWindow`, golden_runner.rs `the_byte_window_delta_changes_the_recorded_results`, deltas.json `result-window-bytes`, the completed todo `## Resolution (2026-11-29)` and the pending follow-up todo exist.
- Commits a1a7dd97b, 7b1a3cb47, 049ed3ae5 are in `git log`; `git rev-list --count` from the ledger base is 3.
