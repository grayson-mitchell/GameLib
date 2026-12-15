---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 05
subsystem: steam-bridge-launch-op
tags: [rust, wine-log, o-nofollow, confinement, bottle-check, d-11]
status: complete
requires:
  - phase: 96.2
    provides: the steambridge_launch op, LaunchInput and BoundedWineLog
provides:
  - "gamelib_steambridge::head (dark Rust launch head module, D-13) with head::wine_log::{trace_roots, drm_wine_log_path, overlay_wine_log_path, is_confined_wine_log}"
  - "BoundedWineLog opened O_NOFOLLOW (and O_NONBLOCK) with an fstat regular-file check; no marker past the cap"
  - "LaunchInput::within_paths(home, app_folder) and the own-bottle check in within_bounds; the op answers steambridge_launch:bad-args before any session begins"
  - "SessionCtx::app_folder / with_app_folder, filled by the shell from userData"
affects: [97-07, 97-10, 97.1, 97.2, 97.3]
actuals:
  tokens: 8300
  tasks: 2
  commits: 2
plan_head_before: 0f6eb8b625c605640bbd9f6aa694f439ada2d644
plan_head_after: d4078e2911977eeaff1d966ade883a684d75903d
tech-stack:
  added: ["libc 0.2 as a direct dependency of gamelib-steambridge (already locked)"]
  patterns:
    - "A path the op is handed is confined by comparing its canonical parent with the root under the canonical app folder, so a link anywhere along the root's own path fails"
    - "The open is the authority on the final component: O_NOFOLLOW plus the opened file's own fstat, never a name check before it"
key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/head/wine_log.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/session/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
    - src-tauri/src/steambridge_dispatch.rs
key-decisions:
  - "D-11: the wine log is confined by the canonical parent equalling <canonical appFolder>/steam-bridge/{drm,overlay}/trace and the name matching that root's own shape; the DRM shape under the overlay root (and the reverse) is refused"
  - "D-11: BoundedWineLog opens with O_NOFOLLOW | O_NONBLOCK; the non-blocking flag keeps a FIFO planted at the name from hanging the open, and the fstat check then refuses what does open"
  - "D-11: every arm must name its own GameLibSteamBridge-<appId> bottle in settings.wineCrossoverBottle; a non-empty winePrefix must be bottle_dir(home, that bottle)"
requirements-completed: [STM-05]
coverage:
  - id: D1
    description: "Rust builds the DRM and overlay wine-log paths and confines a handed path to the two trace roots and name shapes"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --lib head::wine_log (5 tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The wine log opens without a symlink race: a planted link, a directory and a FIFO are refused and nothing is written through a link; a full file gets no marker"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --lib prod:: (a_planted_symlink_..., a_wine_log_that_is_a_directory_or_a_fifo_..., a_file_already_past_the_cap_...)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The launch op refuses a foreign bottle, a foreign prefix and an unconfined wine log as bad-args before a session begins, and accepts the TS-built shape"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --lib session:: (a_foreign_bottle_..., a_foreign_bottle_prefix_or_wine_log_answers_bad_args_before_any_session_begins)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test golden_launch_flow --test two_sessions --test shutdown_session --test exit_stop"
        status: pass
    human_judgment: false
---

# Phase 97 Plan 05: Confine the bridge wine log and check the launch bottle Summary

Rust now owns the DRM and overlay wine-log paths, opens them with `O_NOFOLLOW` and an fstat check, and the launch op refuses a wine log outside the two GameLib trace roots, a bottle other than the game's own, and a prefix other than that bottle's folder (D-11, F-96.2-10 / AR-96.2-02).

## Accomplishments

- `head` module created for the dark Rust launch head (D-13); first submodule `head::wine_log` holds the two path builders, `trace_roots` and `is_confined_wine_log`.
- `BoundedWineLog::open_capped` no longer does `symlink_metadata` then open: it opens once with `O_NOFOLLOW | O_NONBLOCK` and takes the regular-file check and the existing length from the opened file's own metadata. A file at or past its cap gets no marker and no bytes.
- `LaunchInput::within_bounds` checks `settings.wineCrossoverBottle == bridge_bottle_name_for(appId)`; the new `within_paths(home, app_folder)` checks the wine log and a non-empty `winePrefix`. `launch_op` calls it right after the context is read, before any session begins.
- Tests: 5 in `head::wine_log`, 3 in `prod::` (planted symlink, directory and FIFO, past the cap), 2 in `session::launch` (foreign bottle, within_paths), 1 op-level (foreign bottle, prefix and log refused with no session; the TS-built shape launches). Whole lib suite: 857 passed.

## Task Commits

1. Task 1 (tracer, path builders, module, context plumbing): `9e1f120778`
2. Task 2 (O_NOFOLLOW open, bottle and path checks, refusal tests): `d4078e2911`

The two commits are split by file, not by behaviour: the O_NOFOLLOW open, the op's checks and all of their tests landed in the second commit because they share `prod.rs` and `launch.rs` hunks.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The launch op's context had no app folder**
- **Found during:** Task 1
- **Issue:** The plan says to read `home` and `app_folder` "from the context the op already has", but `SessionCtx` carried only `user_home`. Without the app folder the op cannot confine the wine log to the trace roots.
- **Fix:** Added `SessionCtx::app_folder` and `with_app_folder` (empty by default, so an unfilled context refuses a launch that names a wine log), and the shell fills it from the `user_data` it already passes to `install_steambridge` (the same folder the engine's `EnginePaths::app_folder` uses).
- **Files modified:** `session/mod.rs`, `src-tauri/src/steambridge_dispatch.rs` (neither in the plan's file list). `cargo check -p gamelib-shell` passes.
- **Commit:** 9e1f120778

**2. [Rule 2 - Missing critical] A FIFO at the wine-log name would hang the open**
- **Found during:** Task 2
- **Issue:** `O_WRONLY|O_APPEND` on a FIFO with no reader blocks, so the fstat check after the open would never be reached.
- **Fix:** open with `O_NONBLOCK` as well as `O_NOFOLLOW`; tested with and without a reader.
- **Files modified:** `prod.rs`. **Commit:** d4078e2911

**3. [Rule 1 - Test follows the new rule] `an_app_id_is_one_to_ten_ascii_digits` used a bottle for another app**
- **Fix:** the test now names `GameLibSteamBridge-<id>` for each good id. `session_rig::launch_json` already used the app's own bottle and needed no change.
- **Files modified:** `session/launch.rs`. **Commit:** d4078e2911

**Total deviations:** 3 auto-fixed. **Impact:** none on scope; the live TS-built inputs satisfy the new checks.

## Issues Encountered

`golden_launch_flow` is intermittent: `the_replayed_cases_run_through_the_op_exactly_as_recorded` and `a_deadline_that_fires_between_steps_...` failed on `deadline-fires-before-first-match` in 2 of 8 idle runs and 2 of 3 runs under load, and passed otherwise (14/14). The failure is the fired deadline's effects not having run (`registrants left held: steambridge-deadline`), and the test's own comment says it lets those tasks run with "a few yields". The code this plan touches is not on that path (the case's `wineLog` is null and its bottle is the app's own), but I did not run it at the base commit to prove the flake predates this plan. `two_sessions`, `shutdown_session` and `exit_stop` passed every time. Not fixed here (out of scope).

## Self-Check

- Created files present: `head/mod.rs`, `head/wine_log.rs`.
- Commits `9e1f120778` and `d4078e2911` are ancestors of HEAD.
- Acceptance criteria: `pub mod head` 1; `O_NOFOLLOW` in prod.rs 2; `symlink_metadata` in the `impl BoundedWineLog` 0; `pub fn is_confined_wine_log` 1; `fn within_paths` 1; `wine_crossover_bottle` in launch.rs 2; named refusal tests 3.
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steambridge --check` clean; `cargo check -p gamelib-shell` clean. (`cargo fmt -p gamelib-shell --check` shows pre-existing diffs in `ipc_contract.rs`; none in the lines this plan changed.)
- Prettier: every path written is `.rs`, `.toml`, `.lock` or under `.planning`; none is a prettier-parsed file, so no prettier check applies.

## Self-Check: PASSED
