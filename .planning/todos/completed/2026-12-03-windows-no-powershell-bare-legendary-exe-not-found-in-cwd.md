---
created: 2026-12-03T06:30:00.000Z
title: "On Windows without PowerShell on PATH, call_runner spawns a bare legendary.exe with cwd set, which Rust std does not search (Node/libuv did)"
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (Windows branch that falls back to a bare bin name when PowerShell is absent)
  - src-tauri/crates/gamelib-proc/src/spec.rs (run_spec; 91-24 adds spawn_program, which resolves only relative paths that name a folder)
severity: medium
platform: windows
ready: code
---

## Problem

Found during the Phase 91 UAT gap G-91-1 diagnosis (`.planning/debug/phase-91-rust-test-ci-red-three-os.md`, G3 "Not verified"), and confirmed out of scope by the 91-23/91-24 planner. Not a Phase 91 regression and not verified live.

When PowerShell is not on PATH, `call_runner` on Windows spawns the bare program name `legendary.exe` with `current_dir` set to the runner's folder. Node's libuv searched the child's cwd for a bare name, so the old TS path found the bundled binary. Rust std / CreateProcessW does not, so the Rust path would fail with "file not found" unless `legendary.exe` is also on PATH.

91-24's `spawn_program` deliberately resolves only relative paths that contain a separator (`./bin`), not bare names. Adding a cwd search for bare names would bring back the binary-planting risk that Windows' safe search order exists to prevent.

## Solution

Needs a decision, not a quick fix. Options: (a) have `call_runner` emit an absolute path to the bundled `legendary.exe` in the no-PowerShell branch, so no search is needed; (b) treat PowerShell as required on Windows and fail with a clear message; (c) accept the gap as unsupported. (a) looks smallest and avoids the planting risk; check it against the runner spawns.json goldens, which pin the emitted program text. Verify on a Windows host or the Windows CI leg.

## Resolution

Option (a), chosen by the operator in 91.2 D-47: with no PowerShell on PATH, `call_runner` on Windows now spawns the
absolute path of the bundled runner (`program_to_spawn` in `gamelib-launch/src/runner/call_runner.rs`), never a bare
name, so CreateProcessW finds it and nothing is searched for by name (no binary planting). It covers every runner that
uses `call_runner` (legendary, gogdl, nile, sideload). A runner with no folder keeps the name its caller gave.

- Fix commit: `490fac639` (fix(91.2-03)), with the named golden delta `windows-no-powershell-spawns-the-absolute-runner-path`
  (4 recorded programs in 4 cases) and a unit test.
- CI: https://github.com/grayson-mitchell/GameLib/actions/runs/48390954952, Windows leg: `golden_runner` 30 passed
  (including the delta's pin and `golden_runner_replays_every_case` on a real Windows host) and no failure in
  gamelib-launch. The only red on that leg is the two D-49 carve-out tests (the Paradox launcher test in
  gamelib-steamlaunch and `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`).
