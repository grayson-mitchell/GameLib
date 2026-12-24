---
created: 2026-12-20
title: Rust test CI run is red outside phase 92.2 on all three OSes
area: ci
severity: medium
platform: any
ready: code
files:
  - .github/workflows/rust-test.yml
---

## Problem

Run 50469773343 on `17ae78efd9`. These failures are outside gap G-92.2-CI-2, which plan 92.2-37 covers.
None of them is diagnosed. Whether each one is new or older than that run was not checked.

| OS | Target | Failed tests |
| --- | --- | --- |
| macos | `-p gamelib-steambridge --test golden_launch_flow` | 1 |
| ubuntu | `--bin gamelib-shell` | 1 |
| ubuntu | `-p gamelib-steambridge --lib` | 1 |
| ubuntu | `-p gamelib-steambridge --test session_reactions_rig` | 1 |
| windows | `--bin gamelib-shell` | 4 |
| windows | `-p gamelib-steambridge --lib` | 37 |

### macos: `-p gamelib-steambridge --test golden_launch_flow`

- `a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`

### ubuntu: `--bin gamelib-shell`

- `steambridge_dispatch::session_tests::steambridge_bottled_script_raiser_answers_stdout_and_fixed_words`

### ubuntu: `-p gamelib-steambridge --lib`

- `session::effects::tests::the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns`

### ubuntu: `-p gamelib-steambridge --test session_reactions_rig`

- `a_late_wrapper_settle_inside_the_grace_is_honoured`

### windows: `--bin gamelib-shell`

- `setups_for_two_apps_run_their_own_sub_steps`
- `the_drm_setup_goldens_replay_through_the_rust_setup`
- `steambridge_dispatch::session_tests::steambridge_bottled_script_raiser_answers_stdout_and_fixed_words`
- `steambridge_dispatch::tests::boot_builds_the_helper_context_over_a_path_that_does_not_exist_and_spawns_nothing`

### windows: `-p gamelib-steambridge --lib`

- `bottled::facts::tests::no_wineserver_target_for_an_engine_or_bottle_that_is_not_safe_to_name`
- `bottled::facts::tests::the_wineserver_target_is_the_crossover_engines_own_server_and_root`
- `bottled::launch::tests::a_ready_bottle_begins_the_session_and_the_monitor_before_it_spawns_steam_exe`
- `bottled::launch::tests::the_bottled_launch_leaves_the_wineserver_alone_while_another_bottled_session_is_live`
- `bottled::launch::tests::the_bottled_launch_still_spawns_the_launcher_when_the_engine_refuses_the_kill`
- `bottled::launch::tests::the_bottled_launch_stops_the_pre_flights_leftover_wineserver_before_it_spawns_the_launcher`
- `bottled::launch::tests::the_wine_log_path_needs_an_absolute_support_dir_and_a_digit_app_id`
- `clone::fs::tests::a_directory_is_abandoned_only_past_the_bound`
- `clone::fs::tests::a_stale_directory_is_aged_by_its_name_stamp_not_its_mtime`
- `drm::component::tests::a_cache_hit_holds_no_registrant`
- `drm::component::tests::a_download_that_overruns_its_bound_is_component_missing_and_leaves_nothing`
- `drm::component::tests::a_fresh_partial_of_another_writer_survives_even_on_a_cache_hit`
- `drm::component::tests::a_quit_mid_fetch_answers_aborted_holds_the_registrant_and_leaves_no_component_dir`
- `drm::component::tests::once_shutdown_has_started_a_miss_begins_no_work_but_a_cache_hit_still_answers`
- `drm::component::tests::the_next_install_removes_what_a_killed_one_left_and_only_that`
- `drm::component::tests::two_concurrent_calls_for_one_target_share_one_fetch`
- `drm::prefetch::tests::a_host_whose_steps_do_not_exist_yet_answers_not_ready_and_a_ready_one_answers_through_the_op`
- `drm::prefetch::tests::a_quit_before_the_run_answers_aborted_without_a_step`
- `drm::prefetch::tests::a_success_answers_ok_and_runs_the_four_downloads_in_order`
- `drm::prefetch::tests::each_failed_stage_answers_an_error_with_its_step_and_stops_there`
- `drm::prefetch::tests::progress_carries_only_the_two_contexts_each_once`
- `drm::setup::tests::the_first_unusable_input_member_is_named_in_the_typescripts_order`
- `head::input::tests::a_confined_input_accepts_a_crossover_global_wine_prefix_and_refuses_a_foreign_one_on_a_prefix_wine`
- `head::run::tests::the_wine_log_sits_beside_the_trace_file_with_its_stamp_and_the_lines_come_in_order`
- `drm::valve_net::tests::a_refused_connection_is_a_connect_failure`
- `install::flow::tests::placement_gets_the_apps_bottle_and_the_install_root_derived_from_the_exe`
- `install::flow::tests::the_depot_is_called_in_process_with_the_bottles_steamapps_and_the_install_args_unchanged`
- `install::flow::tests::the_game_is_flipped_installed_only_when_its_root_is_known_and_the_failed_flag_is_cleared`
- `install::root::tests::the_first_segment_under_common_is_the_root`
- `maintenance::followups::tests::the_follow_ups_run_in_the_typescript_order`
- `maintenance::remove_all::tests::the_safety_request_places_the_copy_drops_this_games_own_entry_and_floors_the_roots`
- `session::effects::tests::the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns`
- `session::monitor::tests::a_command_matches_by_its_start_and_never_by_a_sibling_or_a_steam_client`
- `session::monitor::tests::a_matched_game_pid_is_recorded_on_the_session_with_its_start_time_stamp`
- `session::monitor::tests::a_pid_that_matches_only_on_a_later_tick_is_recorded_too`
- `session::monitor::tests::the_host_prefix_is_the_install_path_with_exactly_one_separator`
- `session::monitor::tests::a_game_that_matches_in_the_tick_the_grace_ends_sends_no_waiting_frame`

## Done when

The Rust test run is green on Linux, macOS and Windows.

## Also: the Windows test step times out (run 50524640000, `ff261fa9dd`)

The multi-crate `cargo test` step hit its 60 minute limit. In `gamelib-steambridge`'s
`golden_drm_setup`, `setups_for_two_apps_run_their_own_sub_steps` and
`the_drm_setup_goldens_replay_through_the_rust_setup` failed, then
`concurrent_setups_for_one_app_share_one_flight` hung until the timeout. Test targets ordered
after it did not run on Windows. The same leg reported 37 failures in `gamelib-steambridge --lib`.
The hang's cause is not diagnosed.

## Also seen in run 50602564578 (`26050b1473`, 2026-12-20)

Three tests not listed above. None is diagnosed. Linux or macOS legs:

- `-p gamelib-steambridge --test golden_launch_flow`: `a_superseded_session_and_a_replaced_record_change_nothing_and_a_tampered_recording_of_them_fails`
- `-p gamelib-steambridge --test helper_probe_loopback`: `a_response_split_across_writes_is_reassembled`
- `-p gamelib-steambridge --test session_reactions_rig`: `a_drm_trace_is_relogged_once_at_the_stop_with_a_monitor`

The Windows step hit its 60 minute limit again, so targets after `gamelib-steambridge` did not run there.

Proved fixed 2026-12-24 on `f28bf5b26c`, Rust test run 51460277477 (success on all three systems): every named test passed on its system and `golden_drm_setup` no longer hangs. One green run does not prove that a timing-dependent case is fixed.
