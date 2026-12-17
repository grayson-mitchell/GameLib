---
phase: 93-download-manager
plan: 12
subsystem: downloads
tags: [rust, tauri, steam, cancellation, path-safety]

requires:
  - phase: 93-10
    provides: ShellRunner, ShellHost, cancel_until_settled
provides:
  - 'downloads_steam::{SteamRunner, BridgeHandOff, UnwiredHandOff, outcome_of_result}'
  - 'ShellRunner::with_steam and the steam arm of install, update, abortable, abort and stop'
  - 'gamelib_steamlaunch::route::demoted_native_orphan_probe'
  - 'steamlaunch_dispatch::run_in_process'
  - 'Steam members of ShellHost: size_text, steam_head_installed, cancel_delete'
affects: [93-14, 93-15, 93-17]

tech-stack:
  added: []
  patterns:
    - 'an in-process call into gamelib-steamlaunch is tracked by the same op registry as the steamlaunch_* ops'
    - 'timedOut is an in-process member of an InstallResult; InstallAnswer::to_json and UpdateAnswer::to_json strip it, because the TS reads results with a strict schema'

key-files:
  created:
    - src-tauri/src/downloads_steam.rs
  modified:
    - src-tauri/src/downloads_runners.rs
    - src-tauri/src/downloads_host.rs
    - src-tauri/src/steamlaunch_dispatch.rs
    - src-tauri/src/main.rs
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
    - src-tauri/crates/gamelib-steamlaunch/src/update_route.rs
    - src-tauri/crates/gamelib-steaminstall/src/errors.rs
    - src-tauri/crates/gamelib-steaminstall/src/job.rs
    - src-tauri/crates/gamelib-steaminstall/src/install.rs

key-decisions:
  - 'A CM timeout is carried as a timedOut member from the depot job (the only place that still holds the thrown isTimeout) to the adapter, because the classified copy does not say it was a timeout'
  - 'A route or update answer for the bridge that arrives after the run was cancelled is an abort and is not handed off'
  - 'A finished install with a flagged orphan is settled through the port even when the run was cancelled, as the router awaited the removal whatever the result'
  - 'Cancel-delete outcomes are mapped by the host; the two toasts stay in the actor (93-07), which already shows them for a Steam element'

requirements-completed: [STO-04]

actuals:
  tokens: 18000
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 3f37d1a9328e125db2eff0888d3136538b1e2629
plan_head_after: 3bd6d596f3400ef9772b73ede783aefdf3302f2e

coverage:
  - id: D1
    description: 'A native Steam install runs from a queue element through install_route::install, behind the orphan probe, with bridge answers and flagged orphans leaving through BridgeHandOff'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test --bin gamelib-shell downloads_steam'
        status: pass
    human_judgment: false
  - id: D2
    description: 'Steam update, cancel that settles as abort (plan build and depot download), abort arms and stop'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test --bin gamelib-shell downloads_steam'
        status: pass
    human_judgment: false
  - id: D3
    description: 'Steam host members: store size, head-installed check, cancel-delete with census and protected roots'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test --bin gamelib-shell downloads_host'
        status: pass
    human_judgment: false
  - id: D4
    description: 'A real Steam install, update and cancel from the Rust queue in the running app'
    verification: []
    human_judgment: true
    rationale: 'The adapter is dark until the cutover (93-17) and its production wiring over the installed contexts is scripted in tests; it needs a live run'

duration: 10min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 12: Steam runner adapter Summary

**Native Steam installs and updates run from the Rust download queue in process, with one port (`BridgeHandOff`) for bridge routes and orphan removal, and the Steam size, head check and cancel-delete answered by the existing Rust crates.**

## Task Commits

1. **Task 1: native install, orphan probe, hand-off port** - `c217f77d64`
2. **Task 2: update, abort arms, stop** - `f33866e78f`
3. **Task 3: Steam host members** - `7b9e77e707`
4. **Shell source-file list for the new module** - `3bd6d596f3`

## Verification

- `cargo test --bin gamelib-shell` (whole bin): 1649 passed, 4 failed. The 4 are the ones already red on main (`2026-12-17-three-shell-test-reds-left-by-97-3.md`).
- `cargo test -p gamelib-steamlaunch` and `cargo test -p gamelib-steaminstall`: pass, goldens included.
- `rustfmt --check` on the three `downloads_*` files; `cargo fmt --check` on both touched crates: clean.
- Verify blocks were run with the worktree's own target dir, not the shared `GameLib-gate-target` they name (executor brief).
- Rust only; no prettier parser for `.rs`, and this SUMMARY is prettier-ignored.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] A CM timeout had no way to reach `RunError.timed_out`**
- **Found during:** Task 1 (carry-forward from wave 3)
- **Issue:** a plan-build timeout is classified into ordinary failure copy inside `gamelib-steaminstall`, so the adapter could not tell it from any other failure.
- **Fix:** `ClassifiedError.timed_out` is set from the thrown `isTimeout`, the install result carries `timedOut`, `narrow_install_result` keeps it, and both routes' `to_json` strip it from the TS wire answer.
- **Files modified:** `gamelib-steaminstall/src/{errors,job,install}.rs`, `gamelib-steamlaunch/src/{install_route,update_route}.rs`
- **Commit:** `c217f77d64`

**2. [Rule 3 - Blocking] In-process access to the steamlaunch op registry**
- **Found during:** Task 1
- **Issue:** the context binding and the op registry are private to `steamlaunch_dispatch.rs`, which the plan's file list leaves out.
- **Fix:** added `run_in_process`, which validates the app id as the ops do and tracks the call as an op.
- **Files modified:** `src-tauri/src/steamlaunch_dispatch.rs`
- **Commit:** `c217f77d64`

**3. [Rule 3 - Blocking] New module added to the shell's source-file lists in `main.rs`**
- **Commit:** `3bd6d596f3`

**Total deviations:** 3 auto-fixed (1 missing critical, 2 blocking). No scope creep.

## Issues Encountered

`cargo fmt --check -p gamelib-shell` reports differences outside this plan: the generated `ipc_contract.rs`, the order of `mod engine_*` against `mod downloads_*` in `main.rs`, and one long test string in `main.rs`. Not touched.

## Known Stubs

- `src-tauri/src/downloads_steam.rs` `UnwiredHandOff`: every hand-off run answers an error naming the missing wiring. Intentional per the plan; 93-14 replaces it before the cutover.

## Next Phase Readiness

- **93-14:** implement `BridgeHandOff` and give it to the runner with `SteamRunner::with_hand_off` and `ShellRunner::with_steam`. `settle` can read its result with `downloads_steam::outcome_of_result`; the result may carry the in-process `timedOut` member.
- **93-17:** `ShellRunner::new()` still builds the Steam half over `UnwiredHandOff`. Also, the existing sidecar-EOF hooks (`on_sidecar_eof_cancel_installs`, `on_sidecar_eof_steamlaunch`) cancel every Steam install run and steamlaunch op when the sidecar's stdout ends, which will include runs the Rust queue started.
- `graphify update .` was not run in the worktree.

## Self-Check: PASSED

- `src-tauri/src/downloads_steam.rs` exists.
- Commits `c217f77d64`, `f33866e78f`, `7b9e77e707`, `3bd6d596f3` are ancestors of HEAD.
