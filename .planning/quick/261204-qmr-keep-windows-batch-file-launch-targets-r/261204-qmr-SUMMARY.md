---
phase: quick-261204-qmr
plan: 01
subsystem: launch
tags: [rust, windows, gamelib-launch, call_runner, batch-file, logging]
status: complete

requires: []
provides:
  - "pub fn batch_refusal_explanation(program) in gamelib-launch call_runner"
  - "Run::refuse_batch_file: the direct-path batch refusal logs an explanation to gamelib.log and the caller's writers"
affects: [launch, windows]

actuals:
  tokens: 3100   # chars/4 over the code diff (12245 chars) plus the todo Resolution (~2400 chars)
  tasks: 3
  commits: 5
plan_head_before: 2993ac756c1440a5d475d2a894ff4ddbeda75900
plan_head_after: 2d58df44a40556fbc89caff29b8bd0a5762b07d3

tech-stack:
  added: []
  patterns:
    - "A refusal that returns a pinned error text explains itself through the logs, not the result"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/tests/batch_refusal.rs
    - .planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md (moved from pending/)

key-decisions:
  - "D-01 (user, 2026-12-04): .bat/.cmd launch targets stay refused on the Windows direct path with Node's spawn EINVAL; the refusal now writes a file-name-only ERROR explanation to gamelib.log and the caller's writers"
  - "Item 2 (embedded-quote command-line bytes) needs no code change: the CRT parses both forms to the same argument"

requirements-completed: ["quick:261204-qmr"]

duration: 12min
completed: 2026-12-04
---

# Quick 261204-qmr: Keep Windows batch-file launch targets refused, and explain the refusal

**A `.bat`/`.cmd` runner bin on the Windows direct path still fails with Node's exact `spawn EINVAL` and never
spawns, but now writes one ERROR line naming the file (file name only) and the reason to gamelib.log, just before
`Error running command`, and to the game's launch log.**

## Performance

- Duration: about 12 min
- Completed: 2026-12-04
- Tasks: 3 of 3
- Files modified: 2 code files plus 1 todo rename

## Accomplishments

- `batch_refusal_explanation(program)`, placed under `is_batch_file` in `call_runner.rs`, returns the one-line text
  the plan specified. It names the file through `file_name_of`, so `D:\Users\alice\Tools\Setup.Cmd` gives
  `"Setup.Cmd"` and the line carries neither `alice` nor `Tools`.
- `Run::refuse_batch_file` writes that line as one ERROR `Entry::Line` to each of the caller's writers when there are
  any, then to the general log, then returns `classify_failure(BATCH_REFUSAL, false)` unchanged. The check calls
  `return run.refuse_batch_file();`. `BATCH_REFUSAL`, the result and `windows_quoting.rs` are untouched.
- `tests/batch_refusal.rs`: the `run_logged` and `call_logged` helpers, `mentions_batch_explanation`, and two new
  tests: the explanation in the general log (four bins, including the deep path), and the explanation as the last
  frame in the game's launch log. Three existing tests (off Windows, PowerShell form, an executable) now also assert
  that the explanation is absent. They do this with a caller's writer attached, so the frame check means something.
- The todo moved to `.planning/todos/completed/` with its frontmatter unchanged. It gained a
  `## Resolution (quick 261204-qmr, 2026-12-04)` section recording D-01, what changed and why, and that item 2 needs no
  code change.

## Task Commits

1. Task 1 (tracer) RED: `f57c2058c` test(quick-261204-qmr): a refused batch file must explain itself in the general log
2. Task 1 GREEN: `b72ea4a93` feat(quick-261204-qmr): explain a refused Windows batch-file launch target in gamelib.log
3. Task 2 RED: `4972930e8` test(quick-261204-qmr): a refused batch file must explain itself in the caller's log
4. Task 2 GREEN: `42166540f` feat(quick-261204-qmr): write the batch-file refusal's explanation to the caller's log
5. Task 3: `2d58df44a` docs(quick-261204-qmr): close the Windows batch-file todo, kept refused and now explained

## Verification (all run on this Windows host)

- Clippy baseline (Task 1 Step 0): **0** warnings for `cargo clippy -p gamelib-launch --all-targets`. After Task 2:
  **0**, which equals the baseline.
- `cargo test -p gamelib-launch --test batch_refusal`: 7 passed, 0 failed. These are the 5 original tests, the Task 1
  test and the Task 2 test.
- RED was confirmed both times. Task 1 failed to compile (`E0432 unresolved import batch_refusal_explanation`). In
  Task 2, `a_refused_batch_file_is_explained_in_the_callers_log_too` panicked while the other six passed.
- `cargo test -p gamelib-launch --test windows_quoting`: 4 passed. **The Node comparison ran and did not return
  early**: Node v24.19.0 is on PATH, and the `--nocapture` output prints `echo.bat <row>: node refused (EINVAL) |
  rust std ran, status Some(0)` for every row. So `batch_files_are_refused_by_node_and_by_the_direct_runner_path_with_one_message`
  checked `BATCH_REFUSAL` against Node's real message.
- `cargo fmt -p gamelib-launch -- --check`: clean.
- `git diff --quiet 2993ac756 -- src-tauri/crates/gamelib-launch/tests/windows_quoting.rs`: no diff. No commit since
  `2993ac756` touched it, so the planned base was used.
- Todo checks: the file is in `completed/` and absent from `pending/`. The Resolution heading and the
  `severity: minor` / `platform: windows` / `ready: human` lines each grep to 1. `pnpm -s planning-gates`: 12/12
  passed.
- Prettier was omitted as the plan specified. The `.rs` files have `inferredParser: null` and the todo is
  prettier-ignored. `cargo fmt --check` covers the Rust.

## Deviations from Plan

**1. [Rule 2 - test strength] The absence assertions run with a caller's writer attached**
- **Found during:** Task 2 RED
- **Issue:** The plan switched the three spawned-case tests to `run_logged` but left them on `call(..)`, which carries
  no `logTargets`. That makes "no frame mentions the explanation" true by construction.
- **Fix:** Those three tests use `call_logged(..)` (the same JSON plus the game launch-log target), so the frame half
  of `mentions_batch_explanation` checks real writers. Their original assertions (spawns == 1, no error) are kept as
  they were.
- **Files modified:** `src-tauri/crates/gamelib-launch/tests/batch_refusal.rs`
- **Commit:** `4972930e8`

**2. [Minor] Test shape for the file-name check**
- The Task 1 test iterates `(bin, expected file name)` pairs instead of deriving the name in the test, so the expected
  `"Setup.Cmd"` for the deep path is written out literally.

No other deviations. The unrelated working-tree changes (`boot_bounds.rs`, the SteamLogin `.tsx` test, the untracked
`.planning/` dirs) were never staged or modified.

## Known Stubs

None.

## Threat Flags

None. The only new text in the logs is the file name of the runner bin. The existing `Running command:` header
already writes that bin to the same writers, and `general` escapes CR/LF (T-261204-qmr-03, accepted).

## Self-Check: PASSED

- Files: `call_runner.rs`, `tests/batch_refusal.rs` and the todo in `completed/` exist, and the todo is gone from
  `pending/`.
- Commits: f57c2058c, b72ea4a93, 4972930e8, 42166540f, 2d58df44a are all present. `git rev-list --count
  2993ac756..HEAD` = 5, measured from the ledger.
- `graphify update .` was started after Task 3 and was still indexing when this SUMMARY was written. Its output is
  gitignored, so nothing is committed from it.
