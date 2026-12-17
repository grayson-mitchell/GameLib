---
phase: 93-download-manager
plan: 04
subsystem: infra
tags: [rust, install-observer, watchdog, gogdl, legendary, nile]

requires: []
provides:
  - 'gamelib_engine::install_observer (InstallObserver trait; set, progress, awaiting_user), process-wide, no-op until set'
  - 'progress taps in the gog, legendary and nile ProgressSink::send, outside the ui branch'
  - 'awaiting-user taps in the gog and nile AwaitingUser guards, outside the ui branch'
  - 'two-run GOG resume regression through the real progress sink, synthetic and on recorded gogdl output'
affects: [93-07 watchdog, 93-08 shell wiring]

actuals:
  tokens: 9700
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 4060a94edbaf9a885a83553dc5deef04557aa956
plan_head_after: 5dac6ff1703a485c8b29b4efc2006fd93c6db291

tech-stack:
  added: []
  patterns:
    - "A process-wide test recorder per crate (`progress_sink::observed`, cfg(test)), installed once; tests use distinct app names"

key-files:
  created:
    - src-tauri/crates/gamelib-engine/src/install_observer.rs
  modified:
    - src-tauri/crates/gamelib-engine/src/lib.rs
    - src-tauri/crates/gamelib-gog/src/progress_sink.rs
    - src-tauri/crates/gamelib-gog/src/setup.rs
    - src-tauri/crates/gamelib-legendary/src/progress_sink.rs
    - src-tauri/crates/gamelib-nile/src/game/progress_sink.rs
    - src-tauri/crates/gamelib-nile/src/setup.rs

key-decisions:
  - 'No percent clamp was added: on real gogdl output a resumed run opens below the paused percent because partly written files are downloaded again, and the tap reports that as it is'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'Process-wide install observer: no-op until set, first one wins, an end with no begin arrives as false'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-engine --lib install_observer (5 tests)'
        status: pass
    human_judgment: false
  - id: D2
    description: 'GOG, legendary and nile progress updates reach the observer with the frame payload, with and without a UI'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-{gog,legendary,nile} --lib progress_sink'
        status: pass
    human_judgment: false
  - id: D3
    description: 'GOG and nile awaiting-user begin and end reach the observer with and without a UI; the sidecar frames are unchanged'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-gog --lib setup::tests; cargo test -p gamelib-nile --lib setup::tests'
        status: pass
    human_judgment: false
  - id: D4
    description: 'A resumed GOG download folds its finished bytes back in through the real sink and does not restart at 0%'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'gamelib-gog progress_sink::tests::a_resumed_download_never_reports_below_the_first_runs_last_percent'
        status: pass
      - kind: unit
        ref: 'gamelib-gog progress_sink::tests::the_recorded_interrupted_and_resumed_download_resumes_at_its_finished_bytes'
        status: pass
    human_judgment: false

duration: ~15min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 04: Install observer and runner taps Summary

**A process-wide `install_observer` in gamelib-engine now receives every GOG, legendary and nile progress payload and every GOG and nile wait on the user, independent of the sidecar frames, with the GOG resume fold held by tests through the real sink.**

## Performance

- **Tasks:** 3
- **Files modified:** 7

## Task Commits

1. **Task 1: observer registry and GOG progress tap** - `19f9366a2c` (feat)
2. **Task 2: legendary and nile progress taps** - `a596c567c0` (feat)
3. **Task 3: awaiting-user taps and the two-run GOG resume regression** - `5dac6ff170` (feat)

## Verification

- `cargo test --lib`: engine 231, gog 129, legendary 123, nile 49, all passing
- `cargo fmt --check` clean for the four crates
- Both resume tests were run red with the fix reverted (baseline cleared at sink creation): `[0, 25, 100]` instead of `[40, 55, 100]`, and `0.0` instead of `18.96`
- No prettier check on the source paths: Rust only, no prettier parser for `.rs`

## Deviations from Plan

**1. [Plan truth narrowed by evidence] "Never below the first run's last percent" does not hold on real gogdl output**

- **Found during:** Task 3
- **Issue:** The must-have says a resumed run never reports a percent below the first run's last one. That holds when gogdl's resumed total excludes exactly the bytes run 1 counted (the synthetic regression: 40 -> 40, 55, 100). On the committed real recordings it does not: `install-interrupted` ends at 23.48% (108.8 MB counted), gogdl keeps only its finished files (87.8 MB), and `install-resumed` opens at 18.96%.
- **Resolution:** Both cases are pinned by tests: the named regression on the exact-resume case, and the recorded pair asserting 23.48% then 18.96% rising to 100%. No clamp was added: those bytes really are downloaded again, and this plan changes no runner behaviour.
- **Files modified:** `src-tauri/crates/gamelib-gog/src/progress_sink.rs`
- **Commit:** `5dac6ff170`

**2. [Orchestrator instruction] Verify commands run against the worktree's own target dir**

- The plan's `<verify>` blocks export `CARGO_TARGET_DIR=../GameLib-gate-target`; the executor brief requires the worktree's default target dir, which was used.

## Issues Encountered

`cargo clippy -p gamelib-nile --all-targets` prints two warnings in files this plan does not touch (errors under `-D warnings`): unused constant `ACCOUNT` at `tests/login_stub.rs:609` and `type_complexity` at `src/parse/progress.rs:241`. Not fixed (out of scope). Engine, gog and legendary are clippy clean.

## Next Phase Readiness

- 93-07: watchdog state must start fresh for each run (last percent `-1`). A resumed GOG run can open below the paused run's last percent, so a percent carried over a resume would not count its first updates as advances.
- 93-08: the shell calls `gamelib_engine::install_observer::set` once at boot. Both observer methods are called inline from runner output loops and from a guard's `drop`, so the implementation must only hand off to a channel.

## Self-Check: PASSED

- `install_observer.rs` exists; commits `19f9366a2c`, `a596c567c0`, `5dac6ff170` are ancestors of HEAD.
