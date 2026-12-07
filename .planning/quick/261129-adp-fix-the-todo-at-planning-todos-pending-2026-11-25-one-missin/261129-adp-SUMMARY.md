---
phase: quick-261129-adp
plan: 01
subsystem: gamelib-info sysinfo probes
tags: [rust, sysinfo, golden, fallback]
status: complete
requirements: ["quick:261129-adp"]
key-files:
  modified:
    - src-tauri/crates/gamelib-info/src/sysinfo/memory.rs
    - src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
    - src-tauri/crates/gamelib-info/src/sysinfo/mod.rs
    - src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs
    - src-tauri/crates/gamelib-info/tests/sysinfo_host.rs
    - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json
    - src-tauri/src/info_dispatch.rs
  moved:
    - .planning/todos/completed/2026-11-25-one-missing-probe-binary-fails-the-whole-system-information-read.md
actuals:
  tasks: 3
  commits: 4
commits: 4
plan_head_before: d4db04823f469c34ee9cd082f1fdf760d7a75682
plan_head_after: 4f96de5fda2d3821d4646ec4eb4bcdf165cab501
completed: 2026-11-29
---

# Phase quick-261129-adp Plan 01: One missing probe binary no longer fails System Information

A probe binary that cannot start (`free`, `sysctl`, `vm_stat`, the Windows OS PowerShell query) now reaches the fallback a timeout already reached, plus one fixed warning line, so the System Information read answers on every OS.

## What changed

- `memory.rs`: `free` that cannot start gives zero memory (`Could not read memory: free missing or failed`). `sysctl` that cannot start gives the 4096-byte default and `vm_stat` still runs (`Could not read the page size: sysctl missing or failed`). `vm_stat` that cannot start gives zero used memory (`Could not read memory: vm_stat missing or failed`). `get_memory_info` returns `MemoryInfo`, not a `Result`.
- `os_info.rs`: the Windows OS query that cannot start gives `Unknown Windows Version` (version from `os.release()`), with `Could not read the Windows version: powershell missing or failed`. `get_os_info` returns `OsDetail`.
- `mod.rs`: `probe_parts` has no error propagation for memory or OS. Module docs and the `ProbeError::Spawn` doc say that the read fails only for a host with no CPU or a cancelled read.
- `golden_sysinfo.rs`: new delta kind `spawn-failure-falls-back` (scripts only probes the TS recorded as `null`, appends their spawns, gives the Rust read), and the test `a_vm_stat_that_cannot_start_falls_back_to_zero_used_memory_with_one_warning`.
- `deltas.json`: the three rejected-read `replace` entries became three `spawn-failure-falls-back` entries plus three `events.json` `replace` entries. No file under `expected/` and no line of `cases.json` changed.
- `info_dispatch.rs`: the no-runner read test now asserts the fallbacks (zero memory, no GPU, twice). The copy test reaches its failed-read branch through a cancelled shutdown token.
- The todo moved to `completed/` with a `## Resolution (2026-11-29)`.

## Commits

- `179a4b192` fix: a free that cannot start gives zero memory, not a failed system-information read (Task 1, tracer)
- `f7842d8fe` fix: a sysctl or vm_stat that cannot start falls back instead of failing the read (Task 2)
- `e15698c75` fix: a Windows OS query that cannot start falls back instead of failing the read (Task 3)
- `4f96de5fd` docs(todo): close the one-missing-probe-binary todo

## Verification

- `cargo test -p gamelib-info` (whole crate): all green, including `golden_sysinfo` (4 passed) and `sysinfo_host`.
- `cargo test --bin gamelib-shell a_system_information_read_with_no_runner` and `the_copy_without_a_context`: pass.
- `cargo fmt -p gamelib-info --check` and `rustfmt --check --edition 2021 src/info_dispatch.rs`: clean. `cargo clippy -p gamelib-info --all-targets`: no warning in the touched files.
- `pnpm planning-gates`: 12/12 pass. `expected/` and `cases.json` unmodified.
- No prettier check: every path written is a `.rs` file, the prettier-ignored `deltas.json`, or a `.planning/` file.

## Deviations from Plan

None. The plan executed as written. The Task 1 tracer gate was verified end to end by the golden replay (the first harness run passed with the delta marked used), so expansion proceeded.

## Owed

- CI (ubuntu): `cargo test -p gamelib-info` and the shell tests were run on Windows only. The golden replays the macOS and Windows scenarios on every host, so they are covered. The shell tests build the gamelib-shell test binary, which CI runs.
- No live-app run: a System Information read with a real missing `free`/`sysctl`/`powershell` was not exercised.
- `graphify update .` was started at the end; if it did not finish it is owed.

## Known Stubs

None.

## Threat Flags

None. Each new note is a fixed literal (T-adp-01); the harness asserts that a delta only scripts probes the TS recorded as `null` (T-adp-02).

## Self-Check: PASSED

Files and the four commits exist (checked with `git log`).
