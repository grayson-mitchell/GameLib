---
phase: 93-download-manager
plan: 08
subsystem: infra
tags: [rust, download-manager, tauri-shell, rust-invoke, install-observer, zod-parity]

requires:
  - phase: 93-02
    provides: "`gamelib-downloads` crate: `DownloadsHandle`, `Command`, `QueueSnapshot`"
  - phase: 93-04
    provides: "`gamelib_engine::install_observer` (process-wide trait slot and taps)"
provides:
  - "`downloads_dispatch`: the handle slot, `install(handle)`, `on_frontend_ready`, `on_online_changed`, `mark_quitting`, `ShellInstallObserver`"
  - "rustInvoke ops `downloads_enqueue`, `downloads_info`, `downloads_is_running`, `downloads_mark_quitting`"
  - "`downloads_native`: `valid_install_args`, `valid_update_args`, `valid_queue_element`"
  - "shared case file `installArgsCases.json`, run by zod (jest) and the shell test"
affects: [93-17 cutover, 93-07 watchdog]

actuals:
  tokens: 67300
  tasks: 3
  commits: 3
commits: 3
plan_head_before: fbd06dfdc09ae1a01d9e86a17d32b02bfe7ab9d3
plan_head_after: 3ff9c0852f02e950e4bdae4e063c8c36ab32ac70

tech-stack:
  added: []
  patterns:
    - "A process-wide `OnceLock` hook is written over a slot argument, so tests run on slots of their own"

key-files:
  created:
    - src-tauri/src/downloads_dispatch.rs
    - src-tauri/src/downloads_native.rs
    - src/common/__fixtures__/installArgsCases.json
    - src/backend/__tests__/installArgsNativeParity.test.ts
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/src/main.rs
    - src-tauri/src/relay_commands.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/engine_dispatch.rs
    - src-tauri/src/steaminstall_dispatch.rs
    - src-tauri/src/sideload_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts

key-decisions:
  - "`downloads_enqueue` waits at most 2 s for room in the command channel and answers `:busy` after it, `:closed` when the actor is gone"
  - "The install observer is registered in shell setup by this plan (carry-forward from wave 1); it drops every call until the handle is set"
  - "The validators follow zod where the plan's wording could read otherwise: a relative `path` and a `runner` / `gameInfo.runner` mismatch are both accepted"

requirements-completed: []

coverage:
  - id: D1
    description: "First frontendReady starts one 5 s wait that sends Command::Startup; a cancelled token sends nothing; the registrant is held only for the wait"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_dispatch (paused clock)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Both connectivity edges and the exit mark reach the handle; the quitting flag is set with a full channel; handle_exit marks before the drains"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_dispatch"
        status: pass
    human_judgment: false
  - id: D3
    description: "Steam bus progress and awaiting-user events reach the install observer"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell steaminstall_dispatch"
        status: pass
    human_judgment: false
  - id: D4
    description: "The four downloads_* ops answer not-ready with no handle"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_dispatch"
        status: pass
    human_judgment: false
  - id: D5
    description: "Native install and updateGame validators give zod's verdict on 100 shared cases"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_native; src/backend/__tests__/installArgsNativeParity.test.ts"
        status: pass
    human_judgment: false

completed: 2026-12-17
status: complete
---

# Phase 93 Plan 08: Shell hooks for the Rust download queue Summary

**Every shell hook the Rust download queue needs, wired dark: handle slot, 5 s startup trigger, both connectivity edges, exit mark, install observer with the Steam bus tap, four rustInvoke ops and zod-equal install argument validators.**

## Task Commits

1. **Task 1: handle slot, four ops, startup trigger** - `5ef1d93710`
2. **Task 2: connectivity edges, exit mark, observer, Steam progress tap** - `f44fe44753`
3. **Task 3: native validators and shared case file** - `3ff9c0852f`

The carry-forward item is done: `downloads_dispatch::register_install_observer()` calls `gamelib_engine::install_observer::set` once in shell setup.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The shared string bound counted UTF-16 units, zod 4.6 counts code points**
- **Found during:** Task 3 (the parity test failed on a surrogate-pair case)
- **Fix:** `sideload_dispatch::text_within` counts `chars()`. This also changes the existing `addNewApp` validator, which claimed to mirror zod and was stricter than it for astral-plane text. So the plan's "no behaviour change" for the sideload helpers holds except for this.
- **Commit:** `3ff9c0852f`

**2. [Rule 3 - Blocking] Shell source gates needed the new ops and files**
- Dispatch-arm and channel counts 293 to 297 in `tauriShellSource.test.ts` and `rustInvokeSchemas.test.ts`; the two new modules added to `SHELL_SOURCE_FILES` / `SHELL_SOURCE_PARTS` in main.rs.
- **Commits:** `5ef1d93710`, `3ff9c0852f`

**3. Plan wording against zod**
- The plan lists "a non-absolute or relative path" and "a runner mismatch" among the cases, and T-93-12 names "runner match". The zod tuples check neither (path is a bounded string; `runner` is not compared with `gameInfo.runner`), and equality with zod is the plan's must-have, so both are recorded as accepted cases. No schema was tightened.

## Issues Encountered

- Four shell tests fail identically on the unmodified base commit `fbd06dfdc0` (run from a clean `git archive`), and were not touched: `legendary_dispatch_the_mirror_is_fed_by_the_shells_real_sidecar_sink_and_the_ready_line_resends`, `steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload`, `steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops`, `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`. All other shell bin tests pass (1580).
- `appRootResolution.test.ts` fails in this worktree because the gitignored runner binaries under `public/bin` are not all present.
- Building the shell crate in the fresh worktree needed `vite build`, `build:sidecar-sea`, and the two gitignored win32 resource exes copied into `build/bin/x64/win32`.
- Cargo ran in the worktree's own target dir, as the executor brief says, not the `GameLib-gate-target` the plan's verify lines export.

## For the cutover (93-17)

- Call `downloads_dispatch::install(handle)` to make every hook live, before the renderer's `frontendReady` plus 5 s.
- `valid_install_args`, `valid_update_args` and `valid_queue_element` have no caller. Route them, and log a rejection by channel name only (T-93-12). `downloads_enqueue` checks only that its argument is one object until then.
- The observer drops an event when the command channel is full, including `AwaitingUser { value: false }`, and a connectivity edge is dropped the same way. Size the channel and drain it promptly.
- Remove the `#[allow(dead_code)]` on `handle`, `install` and on `downloads_native` once they have callers.

## Known Stubs

None. The unrouted validators and the empty handle slot are the plan's intended dark state.

## Self-Check: PASSED

- The four created files exist and commits `5ef1d93710`, `f44fe44753`, `3ff9c0852f` are ancestors of HEAD.
