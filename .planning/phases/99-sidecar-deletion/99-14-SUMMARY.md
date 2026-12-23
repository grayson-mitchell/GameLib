---
phase: 99-sidecar-deletion
plan: 14
subsystem: testing
tags: [rust, tokio, flaky-tests, windows, clippy, cargo-deny, steambridge]

requires:
  - phase: 99-sidecar-deletion
    provides: CI Round 1 results (99-CI-LOG.md), plans 99-01, 99-06, 99-07, 99-24
provides:
  - macOS workspace tests, clippy ratchet and cargo-deny green locally
  - Steam bridge session tests that wait on released registrants instead of yield counts
  - "Shutdown::held(), a non-cancelling snapshot of the registered names"
  - A fix for a real Windows bug where a `~` inside a Wine prefix path was replaced by the home folder
affects: [99-15, 99-19, 99-26, 99-27]

tech-stack:
  added: []
  patterns:
    - "A test waiting for a session effect waits for its registrant to drop, bounded and naming what it waited for"

key-files:
  created:
    - src-tauri/test-fixtures/print-argv.sh
  modified:
    - src-tauri/crates/gamelib-engine/src/config.rs
    - src-tauri/crates/gamelib-core/src/shutdown.rs
    - src-tauri/src/engine_dispatch.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_launch_flow.rs
    - src-tauri/crates/gamelib-steambridge/tests/session_rig/mod.rs
    - src-tauri/Cargo.lock
    - .github/workflows/rust-test.yml

key-decisions:
  - "Only a leading ~ in a Wine prefix means the home folder"
  - "Session tests wait on released registrants; Shutdown::held() was added so they can look without cancelling"
  - "The launch deadline is not a tokio timer, so the paused clock was not the fix; the wait was"

requirements-completed: [RET-02]

duration: 70min
completed: 2026-12-24
status: complete
commits: 2
plan_head_before: 9668240b90b0e68d9100a6f5940f6981efe94531
plan_head_after: bf2c96b03f0a8d3b58009c4aa6b447de4650cf08
actuals:
  tokens: 22489
  tasks: 2
  commits: 2
---

# Phase 99 Plan 14: Rust Reds and Session Test Flakes Summary

**On macOS the workspace tests, clippy ratchet and cargo-deny are green, and the Steam bridge session tests wait on events instead of counting yields. The Windows and Ubuntu fixes are not proved until 99-26's CI round, and `pnpm-audit` is still red.**

## Task commits

1. **Task 1: shell suite, CI Round 1 reds, supply chain** - `8973634bc3` (fix)
2. **Task 2: session tests stop racing the clock** - `bf2c96b03f` (test)

## Test, cause, what was wrong, fix

"Proof" is `mac` when the fix was run here, and `99-26` when only the next CI round can prove it. No Windows or Linux test was run.

| OS | Test or check | Cause | Wrong | Fix | Proof |
| --- | --- | --- | --- | --- | --- |
| Windows | `a_boot_on_a_fresh_profile_writes_both_documents_and_says_so` | Every `~` in a Wine prefix was replaced by the home folder, including the one in `RUNNER~1` | code | Expand only a leading `~` (`config.rs`), with a new test | mac (new test), 99-26 |
| Windows | `uninstall_native_*`: per_game_bottle, unreadable_census, another_install, gog_census, prefix_requests | Same `~` bug on the temp path | code | Same fix | 99-26 |
| Windows | `uninstall_native_shortcut_inputs_*` | Expected path written with `/` | test | Join part by part | 99-26 |
| Windows | `app_management_status_is_granted_at_the_exact_probe_path` | Expected path written with `/` | test | `Path::join` | 99-26 |
| Windows | `steam_refresh_facts_roots_reproduce_every_recorded_case` | Home path substituted into JSON text, so `\` made invalid escapes | test | Replace per JSON string, normalise separators | 99-26 |
| Windows | `golden_protected_roots::every_recorded_case_replays` | Recorded `setting` inputs kept `/` | test | Convert to the host separator | 99-26 |
| Windows, Ubuntu | `steambridge_bottled_script_raiser_answers_stdout_and_fixed_words` | Ran the real `osascript`, which only macOS has | test | A committed stand-in script; process arms unix only | mac, 99-26 |
| Windows | `boot_builds_the_helper_context_over_a_path_that_does_not_exist_and_spawns_nothing` | Unix paths are not absolute on Windows | test | Host-absolute paths | 99-26 |
| Windows | `a_sideload_title_runs_from_its_executables_folder_or_not_at_all` | Same | test | Host-absolute paths | 99-26 |
| Windows | paradox launcher test (`steamlaunch/src/direct.rs`) | Path written with `/` | test | Join part by part | 99-26 |
| Windows | clippy `dead_code` 34, `unused_imports` 13, `unused_mut` 1 | Items used only by unix callers were compiled on Windows | code | `cfg` each item to its callers | gnu cross-check: only the 5 baseline `dead_code` left; 99-26 |
| Ubuntu | both `kill_tree` escaper tests | `/bin/sh` is dash, where `set -m` does nothing without a terminal | test | `/bin/bash` | 99-26 |
| Ubuntu (not yet run in CI) | `stub_game` escaper | Same | test | `/bin/bash` | 99-26 |
| macOS (found here) | `launch_handoff`, three tests | The clock was read after `on_exit` had started | test | Read the time before the call | mac, 0 of 100 |
| all | cargo-deny RUSTSEC-2026-0649, -0650, -0659 | `serde_json` 1.0.151 | dependency | 1.0.157; no other package moved | mac |
| macOS | `golden_launch_flow`: the deadline, superseded-session and replayed-cases tests | 64 yields did not cover work on plain threads (ledger mark, server reap) | test | Wait for the effect's registrant to drop | mac |
| macOS | `a_response_split_across_writes_is_reassembled` | 5 ms sleeps between bytes overran the probe's 250 ms bound on a slow host | test | Split by size: an answer three times the probe's read buffer | mac; mutation check below |
| found here | `an_appid_that_is_a_prefix_of_another_never_crosses_with_it` | The paused clock moved while a launch waited on a thread; the monitor polled before a listing was set and got a future that never woke | test rig | The rig's listing waits until one is set | mac |
| found here | `a_finish_owed_after_a_quit_began_is_settled_at_once` (lib) | The record leaves the table before `done` is sent, and the test waited only for the table | test | Wait for the registrant, which drops after the send | mac |
| Ubuntu (older todo) | `the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns` | 8 yields did not cover the ledger thread | test | Wait until no name is held | 99-26 (not reproduced here) |
| Ubuntu (older todo) | `a_late_wrapper_settle_inside_the_grace_is_honoured` | Same pattern (read from the code, not reproduced) | test | The rig waits for effect registrants | 99-26 |
| latent | the reject-arm test in `launch.rs` | Same pattern | test | Wait until no name is held | not reproduced |

The plan's other listed reds (`with_ui`, `facts`, the `OPS` channels, the delete route, `wake_lock`) were already green when this plan started, so `legendary_dispatch.rs` and `steamlaunch_dispatch.rs` were not changed.

## Flake rate

A "round" is one run each of the lib tests and four test targets (`golden_launch_flow`, `session_reactions_rig`, `two_sessions`, `helper_probe_loopback`), on a 30-CPU Mac.

| Load | Before | After |
| --- | --- | --- |
| none | 2 of 10 rounds red | 30 of 30 green (the plan's verify) |
| 60 busy processes | 6 of 10 red | not measured |
| 90 busy processes | 43 of 60 red | 0 of 60 red |

The first attempt at the 30-run verify went red in run 29 on the owed-finish test. It was fixed and the loop restarted from run 1. That fix came after the 90-process "after" run, which had not hit this test.

Mutation check: with the probe changed to drop a truncated frame, the rewritten split-response test fails; restored, it passes.

## Verification

- `cargo test --workspace --no-fail-fast` (after Task 2): 11587 passed, 0 failed, 11 ignored.
- `clippyRatchet.cjs` with toolchain 1.99.1: `PASS (darwin)`.
- Windows gnu cross clippy of `gamelib-steambridge` and `gamelib-core` after Task 2: clean. This compiles only.
- `cargo deny check advisories`: `advisories ok`. Yanked-crate warnings remain.
- `cargo fmt --all -- --check`: clean.
- jest tests that read the workflows: 7 suites, 271 passed. `prettier --check` on `rust-test.yml`: passed. `.rs` files and `.planning` are not covered by prettier.
- `git diff 9668240b90..HEAD -- src-tauri/crates/gamelib-steambridge/tests` adds no `sleep` and no retry loop.
- No clippy ceiling was raised and no advisory ignored.

## Deviations from Plan

1. **[Rule 1 - Bug] Wine prefix `~` expansion** - a production bug, not a test problem (`8973634bc3`).
2. **[Rule 1 - Bug] Test defects outside the listed files** - `kill_tree`, `stub_game`, `launch_handoff`, `golden_protected_roots`, `two_sessions`' rig and the owed-finish test.
3. **[Rule 3 - Blocking] `Shutdown::held()` added in `gamelib-core`** - `drain` cancels the token, so a test could not see what was registered. It has its own unit test.
4. **Deadline not driven by the paused clock** - the plan asked for this. The launch deadline is the `SessionDeadline` port, which the engine owns; the replay already runs on a paused clock and fires it by hand. The race was in the wait.
5. **No production race** - the deadline's registrant is dropped when its task ends, and `on_deadline` ends in a synchronous dialog call, so nothing in `session/` production code changed.
6. **No separate RED commit for Task 2** - the failing evidence is the "before" column above.
7. An existing `#[allow(clippy::too_many_arguments)]` on `build_ctx` was removed by grouping the directories in `EngineDirs`.

## Open items

1. **`rust-test.yml`: three steps still lack `if: ${{ !cancelled() }}`** (safety, proc and multi-crate). `meta/__tests__/rustTestWorkflow.test.ts` requires those steps to have no `if:` at all, and `meta/` belonged to 99-13 while this ran. `--no-fail-fast` is on every `cargo test` command, and the linkage and shell steps have the `if:`. To finish: add the line to the three steps, and in `hasScanCrateStep`, `hasSafetyCrateStep` and `hasProcCrateStep` strip exactly `^\s*if: \$\{\{ !cancelled\(\) \}\}\s*$` before testing for `if:`. 99-27 edits both files.
2. **`pnpm-audit` is still red** (4 high, 8 moderate in CI Round 1, run 51280648661; not re-run here). No plan owns it; `package.json` belonged to 99-13. The must-have "the supply-chain audit passes" is met for cargo-deny only.
3. **Windows and Ubuntu are unproved** until 99-26. CI Round 1 never ran 43 crates on those two, so unknown reds may be there.
4. **Not covered:** `gamelib-steambridge` lib failures on Windows (99-24), and the todo about `steambridge_quit_wineserver_runs_every_bottle_at_once`.
5. The todo `2026-12-13-golden-launch-flow-deadline-fires-before-first-match-is-flaky.md` looks ready to close; it was left in place.

## Known Stubs

None.

## Self-Check: PASSED

Commits `8973634bc3` and `bf2c96b03f` are ancestors of HEAD, `src-tauri/test-fixtures/print-argv.sh` exists and is executable, and the test diff adds no `sleep` or retry line.
