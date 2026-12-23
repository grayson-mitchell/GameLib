---
phase: 99-sidecar-deletion
plan: 24
subsystem: testing
tags: [rust, windows, gamelib-steambridge, golden-tests, wine-cross-test]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-01 CI baseline (99-CI-LOG.md, which has no Windows result for this crate)
provides:
  - gamelib-steambridge lib and integration tests fixed for a Windows host, except the tests 99-14 owns
  - golden_drm_setup with a named bound on every wait
  - a local Windows proxy (x86_64-pc-windows-gnu test build run under Wine)
affects: [99-14, 99-26, 99-27]

actuals:
  tokens: 5800
  tasks: 3
  commits: 4

tech-stack:
  added: []
  patterns:
    - "A macOS path is judged absolute by Path::has_root, never is_absolute (equal on unix; Windows' is_absolute wants a drive)"
    - "A host-joined path is compared with a `/`-spelled recording by segment, or after the separator is mapped to `/`"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/src/bottled/facts.rs
    - src-tauri/crates/gamelib-steambridge/src/bottled/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/clone/fs.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/component.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/setup.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/valve_net.rs
    - src-tauri/crates/gamelib-steambridge/src/head/run.rs
    - src-tauri/crates/gamelib-steambridge/src/install/flow.rs
    - src-tauri/crates/gamelib-steambridge/src/install/root.rs
    - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
    - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/session/monitor.rs
    - src-tauri/crates/gamelib-steambridge/tests/common/drm_setup.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_drm_setup.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_helper_spawn.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_loader.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_overlay_watch.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_ports/mod.rs

key-decisions:
  - "has_root replaces is_absolute for macOS paths: the same answer on macOS, and Windows temp directories stay accepted"
  - "No test is switched off on Windows: every listed failure was class a or b"
  - "Where a path is a real host file (wine log, console log, state directory) the product keeps the host join and the test changes"

requirements-completed: [RET-02]

coverage:
  - id: D1
    description: "golden_drm_setup ends and passes on a Windows target, every wait bounded"
    requirement: RET-02
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test golden_drm_setup (macOS; and windows-gnu under Wine, 6/6)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The listed Windows failures of the crate are fixed (session::effects left to 99-14)"
    requirement: RET-02
    verification:
      - kind: other
        ref: "windows-gnu test binaries under Wine: lib 1214/1215, 88 integration binaries 217/217"
        status: pass
    human_judgment: true
    rationale: "Wine is a proxy; only the windows-latest round of 99-26 confirms it"
  - id: D3
    description: "No macOS behaviour change"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge (lib plus all targets but the four 99-14 ones): 1765 passed, 0 failed"
        status: pass
    human_judgment: false

duration: 45min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 24: Steam bridge tests on Windows Summary

**The Windows reds of `gamelib-steambridge` are fixed by judging macOS paths with `has_root`, joining two macOS strings with `/`, and correcting test-side path spelling; the 60 minute hang was test code.**

## The hang

It was test code, not production: `run_setup` refused the recorded app folder `/Users/...` (Windows `is_absolute` is false for it) and returned before the held CrossOver detection, so the test's `release` future waited for `hold.entered`, which never fired. Evidence: with only the bounds added, the Windows build under Wine failed after 10 s with `the two setups of one flight: still waiting after 10s` instead of hanging; `invalid_input` returns before `flights.share`, so the production flight was never entered.

## How this was checked, and what it is worth

- This Mac cannot link MSVC (`cargo check --target x86_64-pc-windows-msvc` stops in the `ring` and `aws-lc-sys` build scripts). It can build `x86_64-pc-windows-gnu` with mingw and run the test binaries under Wine 11.21 (private prefix, fake HOME). Before the fixes this reproduced 36 of the 37 CI lib failures.
- Real Windows evidence is **old**: the logs of runs 50469773343 (`17ae78efd9`) and 50602564578 (`26050b1473`), 2026-12-20, read with `gh run view --job --log`. No run was started.
- **Wine is not Windows.** Nothing here is confirmed on a Windows runner at HEAD. That is 99-26.

## Listed tests

Class: (a) product path code used the host's rule for a macOS path; (b) test-side. No test is (c). "Old" = the real Windows log above showed this failure; all but one also failed and then passed under Wine.

| Test | Class | Windows behaviour that failed it | Fix | Evidence |
| --- | --- | --- | --- | --- |
| `bottled::facts::no_wineserver_target_for_an_engine_or_bottle_that_is_not_safe_to_name` | a | `is_absolute` false for `/cx/bin/wine` | `has_root` | old + Wine |
| `bottled::facts::the_wineserver_target_is_the_crossover_engines_own_server_and_root` | a | same; `join` would also add `\` | `has_root`, `/` join | old + Wine |
| `bottled::launch::a_ready_bottle_begins_the_session_and_the_monitor_before_it_spawns_steam_exe` | b | expectation held `/` where the product joins `\` | expectation joined per segment | old + Wine |
| `bottled::launch::the_bottled_launch_leaves_the_wineserver_alone_while_another_bottled_session_is_live` | a | no wineserver target, so no kill | via `facts` | old + Wine |
| `bottled::launch::the_bottled_launch_still_spawns_the_launcher_when_the_engine_refuses_the_kill` | a | same | via `facts` | old + Wine |
| `bottled::launch::the_bottled_launch_stops_the_pre_flights_leftover_wineserver_before_it_spawns_the_launcher` | a | same | via `facts` | old + Wine |
| `bottled::launch::the_wine_log_path_needs_an_absolute_support_dir_and_a_digit_app_id` | a | `is_absolute` false for `/support` | `has_root` | old + Wine |
| `clone::fs::a_directory_is_abandoned_only_past_the_bound` | b | `File::open` on a directory: access denied | `backdate` opens with backup semantics on Windows | old + Wine |
| `clone::fs::a_stale_directory_is_aged_by_its_name_stamp_not_its_mtime` | b | same | same | old + Wine |
| `drm::component::a_cache_hit_holds_no_registrant` | b | helper: `build_drm_paths` refuses a `C:\` temp dir | layout built under the temp dir | old + Wine |
| `drm::component::a_download_that_overruns_its_bound_is_component_missing_and_leaves_nothing` | b | same | same | old + Wine |
| `drm::component::a_fresh_partial_of_another_writer_survives_even_on_a_cache_hit` | b | same | same | old + Wine |
| `drm::component::a_quit_mid_fetch_answers_aborted_holds_the_registrant_and_leaves_no_component_dir` | b | same | same | old + Wine |
| `drm::component::once_shutdown_has_started_a_miss_begins_no_work_but_a_cache_hit_still_answers` | b | same | same | old + Wine |
| `drm::component::the_next_install_removes_what_a_killed_one_left_and_only_that` | b | same, then `backdate` | same | old + Wine |
| `drm::component::two_concurrent_calls_for_one_target_share_one_fetch` | b | same | same | old + Wine |
| `drm::prefetch::a_host_whose_steps_do_not_exist_yet_answers_not_ready_and_a_ready_one_answers_through_the_op` | a | `ensure_downloads` refused `/h/GameLib` | `has_root` (`setup.rs`) | old + Wine |
| `drm::prefetch::a_quit_before_the_run_answers_aborted_without_a_step` | a | same | same | old + Wine |
| `drm::prefetch::a_success_answers_ok_and_runs_the_four_downloads_in_order` | a | same | same | old + Wine |
| `drm::prefetch::each_failed_stage_answers_an_error_with_its_step_and_stops_there` | a | same | same | old + Wine |
| `drm::prefetch::progress_carries_only_the_two_contexts_each_once` | a | same | same | old + Wine |
| `drm::setup::the_first_unusable_input_member_is_named_in_the_typescripts_order` | a | `invalid_input` refused a `/` app folder | `has_root` | old + Wine |
| `drm::valve_net::a_refused_connection_is_a_connect_failure` | b | refusal takes about 2 s; the 400 ms test bound answers `Timeout` | this test's bound 20 s | **old only**: Wine refuses at once |
| `head::input::a_confined_input_accepts_a_crossover_global_wine_prefix_and_refuses_a_foreign_one_on_a_prefix_wine` | a | `prefix_confined`: `home.is_absolute()` false | `has_root` (`session/launch.rs`) | old + Wine |
| `head::run::the_wine_log_sits_beside_the_trace_file_with_its_stamp_and_the_lines_come_in_order` | b | `\` join compared with `/` text | expectation joined per segment | old + Wine |
| `install::flow::placement_gets_the_apps_bottle_and_the_install_root_derived_from_the_exe` | a, b | no install root; `str::ends_with` with `/` | `root.rs`; compare by segment | old + Wine |
| `install::flow::the_depot_is_called_in_process_with_the_bottles_steamapps_and_the_install_args_unchanged` | b | `str::ends_with` with `/` | compare by segment | old + Wine |
| `install::flow::the_game_is_flipped_installed_only_when_its_root_is_known_and_the_failed_flag_is_cleared` | a, b | no install root | `root.rs`; compare by segment | old + Wine |
| `install::root::the_first_segment_under_common_is_the_root` | a | `is_absolute` false for the exe | `has_root` | old + Wine |
| `maintenance::followups::the_follow_ups_run_in_the_typescript_order` | a | no install root | via `root.rs` | old + Wine |
| `maintenance::remove_all::the_safety_request_places_the_copy_drops_this_games_own_entry_and_floors_the_roots` | b | product and `gamelib-safety` join home folders with `\` | expectation uses the host join | old + Wine |
| `session::monitor::a_command_matches_by_its_start_and_never_by_a_sibling_or_a_steam_client` | a | host prefix ended in `\`, `ps` prints `/` | prefix ends in `/` | old + Wine |
| `session::monitor::a_matched_game_pid_is_recorded_on_the_session_with_its_start_time_stamp` | a | same | same | old + Wine |
| `session::monitor::a_pid_that_matches_only_on_a_later_tick_is_recorded_too` | a | same | same | old + Wine (needs `sleep`, see below) |
| `session::monitor::the_host_prefix_is_the_install_path_with_exactly_one_separator` | a | same | same | old + Wine |
| `session::monitor::a_game_that_matches_in_the_tick_the_grace_ends_sends_no_waiting_frame` | a | same | same | old + Wine |
| `session::effects::the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns` | 99-14 | not touched | none | still red under Wine |
| `golden_drm_setup::the_drm_setup_goldens_replay_through_the_rust_setup` | a | 88 differences, all from the app folder refusal | `has_root` | old + Wine |
| `golden_drm_setup::setups_for_two_apps_run_their_own_sub_steps` | a | same | `has_root` | old + Wine |
| `golden_drm_setup::concurrent_setups_for_one_app_share_one_flight` | test hang | see above | bounds, then `has_root` | old + Wine |

## Also fixed: four targets no Windows run had reached (Wine only)

The hang stopped the CI step before them. Eleven tests failed under Wine, all class (b), all separators:

| Target | Failed | Fix |
| --- | --- | --- |
| `golden_helper_ready` | 4 | `helper_ports` maps the spawn cwd to `/` |
| `golden_helper_spawn` | 4 | the same in its `norm` |
| `golden_loader` | 2 | planted paths spelled as `<HOME>/...` expands |
| `golden_overlay_watch` | 1 | console log path mapped to `/` before comparing |

## Verification

| Check | Result |
| --- | --- |
| macOS lib tests | 1276 passed before, 1276 after |
| macOS plan verify (lib plus all targets but the four of 99-14, one lib case skipped) | 85 binaries, 1765 passed, 0 failed, 1 ignored |
| clippy `--all-targets` warnings (macOS) | 0 before, 0 after |
| `cargo fmt --check` | clean |
| Wine lib | 1214 passed, 1 failed (`session::effects`, 99-14) in the last two of three runs |
| Wine integration | 88 binaries, 217 passed, 0 failed |

## Task Commits

1. Task 1: golden setup ends on Windows - `c05fceb002` (fix)
2. Task 2: path and file-system groups - `8a238d74a9` (fix)
3. Task 3: DRM component and network groups - `700cdece62` (test)
4. Deviation: four further targets - `94cb6eb53d` (test)

## Deviations from Plan

**1. [Rule 3 - Blocking] Four further test targets fixed** (`94cb6eb53d`), above. Without them the crate stays red on Windows.

**2. [Rule 1] Files outside `files_modified`:** `session/launch.rs` (the cause of the `head::input` row; `head/input.rs` itself needed no change), `tests/common/drm_setup.rs` (the bound on the replay's waits), and the four test files of deviation 1.

**3. A `cfg(windows)` sits inside one shared test helper, `clone::fs::backdate`.** The acceptance criterion forbids a new `cfg` on such a helper, meant against switching tests off. This one switches nothing off: it is how Windows opens a directory. There is no way to set a directory's mtime there without it and without a new crate.

**4. `graphify update .` not run:** the worktree has no `graphify-out/`. Run it on the main checkout after the merge.

**5. Task 1's first commit added a path helper; Task 2 replaced it with `has_root`.**

## Issues Encountered

- `golden_launch_flow` (99-14, excluded from the verify) fails 1 or 2 of its 15 tests on this Mac in each of 7 runs, with the messages of the 2026-12-17 todo. The product edits here compile to the same behaviour on unix (`has_root` is `is_absolute` there; `MAIN_SEPARATOR` is `/`). `session_reactions_rig`, `two_sessions`, `helper_probe_loopback` and the skipped lib case passed once.
- Under Wine only: `a_wine_launcher_that_cannot_start_...` failed intermittently and `runtime_settles_due_at_the_same_instant_...` once; both passed in the old Windows log. `StandIn` spawns `sleep`, which Wine lacks; a stand-in `sleep.exe` was compiled in the scratchpad. The old log shows the runner gets past that spawn.
- The `drm::component` tests have never run past their first helper on real Windows. Wine passes them, and the install path holds no open handle across its renames (read), but 99-26 is their first real run.

## Next Phase Readiness

- 99-26 reads the Windows result. `session::effects` stays red there until 99-14 lands, so 99-27's `cargo test --workspace` needs both.
- Windows build warnings in this crate (`provision.rs:43`, `head/prod.rs:71`, `clone/build.rs:750`, test files) are unchanged and belong to 99-14's clippy ratchet.

## Self-Check: PASSED

The 18 modified files exist, commits `c05fceb002`, `8a238d74a9`, `700cdece62` and `94cb6eb53d` are ancestors of HEAD, and no file was deleted or moved.
