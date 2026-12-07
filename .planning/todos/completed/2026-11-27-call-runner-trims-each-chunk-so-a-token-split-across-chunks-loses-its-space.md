---
created: 2026-11-27T09:00:00.000Z
title: "callRunner trims every output chunk before joining, so a space at a chunk boundary inside a token is lost"
area: launch
files:
  - src/backend/commandRunner.ts:513 (onChunk pushes data.trim(); stdout joins with "", stderr with a newline)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected/runner-transcript-nile-json-split/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-01 `runner` golden (D-20: kept as recorded, not fixed there).
`callRunner` keeps each stdout and stderr chunk through `data.trim()` and joins the stdout chunks with `''`.
A store CLI reply that a pipe splits inside a string, at a space, loses that space: the
`runner-transcript-nile-json-split` case feeds `"Alpha ` and `Game"` as two chunks and the result holds
`"AlphaGame"`. The chunk text handed to `onOutput` and written to the log is untouched, so only the
`ExecResult` that callers parse is altered. A line-oriented reply is unaffected, and a chunk usually ends at
a newline, which is why it has not shown.

## Solution

Not part of the port. The Rust runner replays the golden as it is. After that, decide whether the result
should join the raw chunks and trim once, in one deliberate change recorded in `deltas.json`.

## Resolution (2026-11-29)

Fixed in quick 261129-adr. `src/backend/commandRunner.ts:513` was already deleted by 88.2-24 (`686537757`), so the TS side
needed no change; the Rust runner replayed the golden as recorded (D-20), so the defect lived on in `call_runner`'s chunk
window, which trimmed each chunk as it was pushed.

A correction to the Problem: "a line-oriented reply is unaffected" was wrong for stdout. A per-chunk trim takes off the
newline that ends each read, and the join with nothing glued the lines together. `runner_real.rs` pinned `o1o2` from a
real two-read child, and the recorded `runner-transcript-gog-download-interleaved` result reads
`progress 1/30progress 2/30...`. On stderr the same cut went the other way: a token split at a space became two lines,
because stderr was joined with a newline.

The fix. The window keeps every chunk as the pipe delivered it. `ExecResult.stdout` and `ExecResult.stderr` are each the
window joined with nothing and trimmed once, at the two ends, by the JavaScript trim set (`ChunkWindow::trimmed_text`).
The error handler is given the raw stdout window text followed by the stderr one: its Legendary traceback rule is
line-scoped (the TS regex `legendary.*\.py` cannot cross a line terminator), and the raw text carries the child's own
line ends, which is the input that rule was written for. What `onOutput` and the log writers receive, and the 50-chunk
window, are unchanged. How the window counts (chunks, not bytes) is 261129-adt's.

Callers checked. The TS consumers of a `callRunner` result either `JSON.parse` stdout (nile/library.ts, gog/library.ts,
gog/user.ts, legendary/library.ts, signInProbe/classify.ts) or substring-match stderr (gog/library.ts, legendary/games.ts).
A restored space or line break helps each of them, and none splits a runner result by line.

The tests. The replay compares under the named delta `result-trimmed-once` (in `golden/runner/deltas.json`), with a
test-side oracle (`tests/chunk_oracle/mod.rs`) that derives the expected strings from each case's recorded chunks without
calling the production window: 5 result strings (4 cases) and 11 error-handler texts (10 cases) change, each count pinned
by `the_trim_once_delta_moves_the_recorded_results`. The 66.1 MH-4 characterization case, which recorded the old join
(`ab` and `x\ny`), is moved on purpose. Before the production change the replay failed (`golden_runner_replays_every_case`:
"10 of 93 cases differ from the TS golden", the first being `runner-tracer-legendary-list`, whose error text was
`[...][cli] INFO: fetching` where `[...]\n[cli] INFO: fetching\n` was wanted). `runner_real.rs` has real-pipe tests for the
token split on both streams and the restored line break; they are unix-only and run in CI, not on the Windows machine
this was done on. No recorded golden file was edited.

Fix commits, by subject because this branch may be rebased on merge: "fix(quick-261129-adr): a token a pipe cuts across
two reads keeps its space in the runner result" and "test(quick-261129-adr): real-pipe children keep a token's space
across two reads and the line break between stdout reads".

Nothing was verified in a live app run.
