---
phase: 91-epic-legendary-runner
plan: 23
subsystem: testing
tags: [gap-closure, g-91-1, legendary, move-install, win32, regex, golden-replay, d-13, d-15]
status: complete

requires:
  - phase: 91-21
    provides: the phase branch with a clean find-deadcode baseline
provides:
  - "a Windows (robocopy) move answers, records and tells legendary the win32 destination on every host; mac and linux moves answer the posix join"
  - "golden_move replays all 18 cases, the six windows cases in win32 form under the documented move-windows-destination-is-win32 delta, case JSON unchanged"
  - "join_path(true, ..) keeps a UNC root as Node's path.win32.join does"
  - "a progress-pattern guard that reads the source, so it holds whichever regex features cargo unifies"
  - "the G4 PowerShell flake as a gate-clean todo"
affects: [91-24, phase-91-verification]

actuals:
  tokens: 7300
  tasks: 3
  commits: 3
plan_head_before: 4e703f5d9010118cc456df9313f8ca24a3a8da94
plan_head_after: af14c94913a2d897cb732b1d05121bbebfedd11e

tech-stack:
  added: []
  patterns:
    - "a move's paths are built for the platform it moves on (join_path(windows, ..), dirname(windows, ..)), never the host's"
    - "a replay difference between the oracle's POSIX host and Windows is a deltas.json entry plus a whole-string rewrite with a per-kind vacuity guard, never an edit to the case JSON"
    - "a build-graph property (no Unicode regex tables) is guarded by a source scan with a self-test, not a compile-failure assertion"

key-files:
  created:
    - .planning/todos/pending/2026-12-03-shortcuts-golden-windows-powershell-timeout-flakes-on-ci.md
  modified:
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/Cargo.toml
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/src/parse/progress.rs
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/crates/gamelib-legendary/tests/golden_move.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json

key-decisions:
  - "The six windows golden cases stay as the TS recorded them (D-13); the replay rewrites the recorded destination and parent to their win32 form by whole-string equality and fails when a case that moved something rewrote none of a kind."
  - "dirname takes a leading windows flag and passes ctx.platform == Windows; the posix arm answers `.` for a path with no slash, as Node does."
  - "expected_logs scrubs both the mover-form destination and the recorded posix form, because a windows case's golden log text holds the posix form."

requirements-completed: [STO-01]

duration: 40 min
completed: 2026-12-08
---

# Phase 91 Plan 23: Target-platform move paths, a feature-independent progress guard and the G4 todo Summary

**A move's destination and legendary's `--skip-move` folder are built with the target platform's path rules on every host (win32 for robocopy, UNC root kept), the six windows golden cases replay against that form through a documented delta, and the progress-pattern guard reads source instead of asserting a build-graph property.**

## Performance

- **Duration:** 40 min
- **Tasks:** 3 of 3
- **Files modified:** 9 (8 modified, 1 created)

## Accomplishments

- G2: `destination_of(windows, base, install)` joins with `join_path` over a platform-aware `folder_name`; `library::dirname(windows, ..)` has Node posix and win32 rules. A Windows move answers `\new\app` for base `/new` on every host.
- `join_path(true, ..)` keeps a `\\server\share` root (T-91-53), so robocopy `/MOVE /MIR` is never pointed at a root-relative path on the current drive. The runner goldens are byte-identical.
- golden_move: 18 of 18 cases replay on macOS. Two planted-mismatch rows (robocopy destination, legendary parent) and `a_windows_case_records_the_win32_destination` show the windows rewrite can fail and that the form does not come from the host.
- G1: `no_progress_pattern_uses_a_class_shorthand` scans the code above `#[cfg(test)]`, and `the_shorthand_scan_flags_code_and_skips_comments` proves it flags a planted shorthand. The compile-failure test is gone. The four false comments (progress.rs, both Cargo.toml, move_install.rs) now say the build does not reject a shorthand.
- G4: filed as a todo (`severity: minor`, `platform: windows`, `ready: code`); no code outside phase 91 touched.

## Task Commits

1. **Task 1: tracer, win32 destination end to end** - `81785297f`
2. **Task 2: UNC root, edge cases, non-vacuity proof** - `4e2b4a003`
3. **Task 3: source-scan guard, comments, G4 todo** - `af14c9491`

## Verification (result lines)

- `cargo test -p gamelib-legendary --features testing --test golden_move`: `golden move: compared 18 floor 18`, `10 passed; 0 failed`
- `cargo test -p gamelib-launch --lib`: `185 passed; 0 failed` (move_install: 13 passed)
- `cargo test -p gamelib-launch --test golden_runner`: `10 passed; 0 failed`
- `cargo test -p gamelib-legendary --lib library::`: `4 passed; 0 failed`
- `cargo test -p gamelib-legendary -p gamelib-humble --lib parse::progress`: `5 passed; 0 failed` (legendary lib; fails at 87e6d574e)
- `cargo clippy -p gamelib-launch -p gamelib-legendary --all-targets --features gamelib-legendary/testing -- -D warnings`: finished, no warnings
- `cargo fmt --check -p gamelib-launch -p gamelib-legendary`: clean
- `pnpm planning-gates`: `12/12 planning gates passed`
- `jest cargoFeatures.test.ts`: `12 passed`
- Case JSON and MANIFEST.json (`git diff --quiet 87e6d574e`): identical. Runner golden fixtures: identical.
- prettier `--file-info`: every written path reports no parser (probe counts 4, 3, 5), so no `--check` was run; `cargo fmt` covers the Rust.

**The Windows leg is owed.** Nothing was pushed (D-32b). It is confirmed by the single operator-authorised dispatch in 91-24 Tasks 2-3: `gh workflow run rust-test.yml --ref phase/91-epic-legendary-runner`, whose windows-latest job runs gamelib-launch `--lib` and golden_move natively.

## Deviations from Plan

None - plan executed as written. Minor choices inside the plan's latitude: the clippy `filter_next` lint required `.rfind(..)` over `.filter(..).next_back()` in `folder_name`; the posix `dirname` test gained a fifth assertion (`Games` answers `.`) beyond the four unchanged ones; `expected_logs` scrubs the recorded posix destination as well as the mover-form one (identical for mac and linux).

## Known Stubs

None.

## Threat Flags

None. T-91-53 (UNC root), T-91-54 (windows rewrite) and T-91-55 (progress guard) are mitigated as the plan's threat model describes.

## Self-Check: PASSED

- FOUND: the todo, the SUMMARY's key files, and `join_path_keeps_a_unc_root`, `a_windows_case_records_the_win32_destination`, `no_progress_pattern_uses_a_class_shorthand`
- FOUND commits: 81785297f, 4e2b4a003, af14c9491
