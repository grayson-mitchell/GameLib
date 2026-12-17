---
phase: 93-download-manager
plan: 10
subsystem: downloads
tags: [rust, tauri, tokio, cancellation, path-safety]

requires:
  - phase: 93-07
    provides: the Runner, Host and Emitter ports, including Runner::abortable
  - phase: 93-09
    provides: DownloadsCtx, RunError.timed_out, the element shape a runner receives
provides:
  - 'downloads_runners::ShellRunner (gog, legendary, nile, sideload), cancel_until_settled'
  - 'downloads_runners::{gog_install_args, gog_update_args, legendary_install_args, legendary_update_args, nile_install_args, nile_update_args}'
  - 'downloads_host::{ShellHost, ShellEmitter, resolve_cancel_folder}'
  - 'gamelib_launch::runner::call_runner::has_abort'
affects: [93-12, 93-15, 93-17]

tech-stack:
  added: []
  patterns:
    - 'a cancelled run is signalled at once and every 100 ms until it answers, because the abort id is registered after the run starts'
    - 'shell adapters take their store access through a small trait, so tests script the stores and production reads the installed contexts'

key-files:
  created:
    - src-tauri/src/downloads_runners.rs
    - src-tauri/src/downloads_host.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-downloads/src/ports.rs
    - src-tauri/src/gog_dispatch.rs
    - src-tauri/src/nile_dispatch.rs
    - src-tauri/src/main.rs

key-decisions:
  - 'The cancel signal for gog and legendary is call_runner::run_abort, not abort_run: abort_run also ends a tracked game registered under the same id, and the signal is repeated for as long as the run takes to answer'
  - 'A run whose token was cancelled and that did not finish is DmStatus::Abort whatever it answered; an op cut short by shutdown is Abort too'
  - 'The cancel-delete resolves the folder strictly inside its root and then deletes through gamelib_safety::remove::remove_tree under the known-installs census and the home folders, so a missing census refuses'

requirements-completed: [STO-04]

actuals:
  tokens: 22200
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 9836be86f73068635e58613994d16fa47d9971de
plan_head_after: 3cce6db50bf9bd903efecc8636025a00be831245

coverage:
  - id: D1
    description: 'A cancel that arrives before the runner registered its abort id still ends the run, and no signal is sent after the run settles'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#a_cancel_before_the_abort_id_is_registered_is_not_lost'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#the_signalling_holds_a_registrant_and_an_exit_ends_it'
        status: pass
    human_judgment: false
  - id: D2
    description: 'gog, legendary and nile installs and updates are their in-process ops, with arguments the crates decode strictly'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#each_runner_is_run_by_its_own_op'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#a_golden_legendary_install_decodes_under_the_crates_strict_args'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#a_golden_nile_install_decodes_with_the_configured_workers'
        status: pass
    human_judgment: false
  - id: D3
    description: 'A sideload element answers the router error and starts nothing'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/src/downloads_runners.rs#a_sideload_element_answers_the_routers_error_and_starts_nothing'
        status: pass
    human_judgment: false
  - id: D4
    description: 'The cancel-delete removes only a folder strictly inside its root, and refuses escapes, a missing census and a folder holding another install'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#a_folder_name_that_is_the_root_or_leaves_it_is_refused_with_the_ts_warning'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#a_cancel_delete_of_a_folder_that_holds_another_games_install_is_refused'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#a_cancel_delete_with_no_census_is_refused'
        status: pass
    human_judgment: false
  - id: D5
    description: 'Size texts, the GOG redist element, dialogs, notifications and the two renderer pushes come from the shell host and emitter'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#size_text_equals_the_goldens_for_known_and_unknown_sizes'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#a_dialog_raises_the_main_window_first_and_then_pushes_the_error_frame'
        status: pass
      - kind: unit
        ref: 'src-tauri/src/downloads_host.rs#queue_changed_sends_the_elements_and_the_state'
        status: pass
    human_judgment: false

duration: 13min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 10: Shell runners, host and emitter Summary

**In-process GOG, Epic, Amazon and sideload download runners with a cancel that is re-signalled until the run answers, plus the shell host (sizes, guarded cancel-delete, dialogs, notifications) and the two renderer pushes. All of it is dark until 93-17.**

## Performance

- **Duration:** about 13 min
- **Started:** 2026-12-17T04:09:51Z
- **Completed:** 2026-12-17T04:23Z
- **Tasks:** 3
- **Files:** 2 created, 5 modified

## Task commits

1. **Task 1 (tracer): GOG runner, `has_abort`, `cancel_until_settled`** - `6782dc56b2` (feat)
2. **Task 2: legendary, nile and sideload runners** - `d8c2c4108a` (feat)
3. **Task 3: shell host and emitter** - `8641d8a003` (feat)
4. **Source-file list for the two new modules** - `3cce6db50b` (fix)

## Verification

- `cargo test --bin gamelib-shell`: 1623 passed, 4 failed, 2 ignored. All `downloads_runners` (19) and `downloads_host` (24) tests pass. The four failures are pre-existing, see Issues.
- `cargo test -p gamelib-launch --lib call_runner`: 35 passed.
- `cargo test -p gamelib-downloads`: all targets pass.
- `rustfmt --edition 2021 --check` on both new files and `cargo fmt --check -p gamelib-launch -p gamelib-downloads`: clean. Only Rust sources and this file were written, so there is no prettier check.
- The plan's acceptance greps hold, including zero `remove_dir_all` in `downloads_host.rs`.

## Deviations from Plan

### Auto-fixed issues

**1. [Rule 1 - Bug] The repeated cancel signal uses `run_abort`, not `abort_run`**
- **Found during:** Task 1
- **Issue:** `abort_run` also ends entries of the Game registry under the same id. Re-issued every 100 ms while a cancelled run unwinds, it could end a running game.
- **Fix:** gog and legendary signal through `call_runner::run_abort`; nile through `gamelib_nile::game::install::stop`, which is the same table.
- **Commits:** `6782dc56b2`, `d8c2c4108a`

**2. [Rule 3 - Blocking] `ports.rs` re-exports `CancellationToken`; two mirror waits are crate-visible**
- **Found during:** Tasks 1 and 2
- **Issue:** the shell has no direct `tokio-util` dependency and cannot name the token in a `Runner` impl; `wait_for_mirror_frames` was private in `gog_dispatch` and `nile_dispatch`.
- **Fix:** `pub use` of the token in `ports.rs`; `pub(crate)` on both functions.
- **Commits:** `6782dc56b2`, `d8c2c4108a`

**3. [Rule 2 - Missing critical] The cancel-delete runs under the known-installs census**
- **Found during:** Task 3
- **Issue:** the TS deleted after path checks alone. The folder name and path come from persisted data (T-93-17).
- **Fix:** after `resolve_cancel_folder`, the delete goes through `gamelib_safety::remove::remove_tree` with the census and the protected home folders. A refusal or an unlistable census deletes nothing and answers `CancelDelete::Refused`. A failed delete is retried 5 times, 200 ms apart, as the TS `rm` was.
- **Commit:** `8641d8a003`

**4. [Rule 3 - Blocking] The two new modules are named in `SHELL_SOURCE_FILES`**
- **Found during:** full shell test run after Task 3
- **Issue:** `shell_source_files_names_every_shell_module_file` fails for an unlisted module file.
- **Fix:** added both to the list and to the `include_str!` set.
- **Commit:** `3cce6db50b`

---

**Total deviations:** 4 auto-fixed. No scope change.

## Issues

- Four shell tests fail, the same four 93-08 recorded as failing on an unmodified base: `legendary_dispatch_the_mirror_is_fed_by_the_shells_real_sidecar_sink_and_the_ready_line_resends`, `steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload`, `steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops`, `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`. This plan changed none of the files they read or test. Not touched.
- The recorded goldens say `osx` for every runner's platform; the legendary install op accepts `Mac`, `Windows` and `Win32`. The legendary decode test substitutes `Mac` into the recording.

## Known Stubs

Intended by the plan, filled by 93-12:

- `downloads_runners.rs`, `Store::of`: `steam` has no arm and answers `no download runner for 'steam'`.
- `downloads_host.rs`, `ShellHost::size_text`: `steam` answers an error.
- `downloads_host.rs`, `ShellHost::steam_head_installed`: always `false`.
- `downloads_host.rs`, `ShellHost::delete_cancelled`: `steam` answers `CancelDelete::Refused`.

Both new files carry `#![allow(dead_code)]` because nothing constructs the adapters until 93-17.

## Next plan readiness

- 93-12 adds the Steam arm to `ShellRunner` and fills the three Steam members of `ShellHost`.
- 93-15 hangs its post-run work off `downloads_runners.rs`.
- 93-17 builds the `DownloadsCtx` from `ShellRunner::new()`, `ShellHost::installed()` and `ShellEmitter::installed()` (the last two are `None` before the launch context exists), and removes the two `allow(dead_code)`.
- 93-17 should check what the actor does with an `Abort` caused by app exit: the runner answers `Abort` for an op that shutdown cut short, which must not be recorded as a user cancel that drops the element from the queue.

## Self-Check: PASSED

Both created files exist; commits `6782dc56b2`, `d8c2c4108a`, `8641d8a003` and `3cce6db50b` are ancestors of HEAD.
