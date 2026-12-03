---
status: partial
phase: 91-epic-legendary-runner
source: [91-VERIFICATION.md]
started: 2026-12-03T04:10:00Z
updated: 2026-12-03T05:18:41Z
---

## Current Test

[testing paused — 3 items outstanding]

## Tests

### 1. Run the live macOS gate 91-HUMAN-UAT.md items 1-6 on the signed 91.1 build (upgrade survival, install/launch/uninstall through the queue, update/repair/move/import, sign-out/in + EOS overlay lifecycle, network-down capture, capture-title confirmation)
expected: Every item reads pass; no Keychain prompt; installed state and per-game settings survive; EOS overlay installs, update-checks and removes live on macOS
result: blocked
blocked_by: prior-phase
reason: 91-HUMAN-UAT.md is run by the last plan of Phase 91.1 on the signed 91.1 build (D-21 split); that build does not exist yet and nothing in the gate file has run

### 2. Run `pnpm exec jest src/backend/__tests__/legendaryFixtureRedaction.test.ts` on the capture machine with the display-name / email / account-id literals supplied in the environment
expected: The literal-scan arm runs (files > 0) and finds nothing
result: pass

### 3. Push the branch and confirm the three-OS CI legs of rust-test.yml (gamelib-legendary and gamelib-legendary-cli are in the cargo test line) are green
expected: macOS, Linux and Windows all green, including the Windows path-rewrite and robocopy replays
result: issue — rust-test.yml run 47034003952 (workflow_dispatch on 7c38b308d) failed on all three legs
reported: "CI red on macOS, Linux and Windows. macOS/Linux: 1 failure, gamelib-legendary parse::progress::tests::a_stray_class_shorthand_does_not_compile (progress.rs:389, assertion Regex::new(r\"\\d\").is_err() — \\d compiles in the regex crate). Windows: 9 targets, 26 tests — gamelib-launch move_install (Done install_path \"/new\\app\" vs \"/new/app\"), gamelib-legendary eos_stub/flows_stub/runner_stub/shutdown_stub/shutdown_install_stub (\"timed out waiting for the stub to start\" / \"the stub never started\"), golden_move, and gamelib-shortcuts golden_windows (a_real_powershell_run_writes_a_lnk_holding_the_launch_url)."
severity: major

### 4. Confirm or overturn the overnight decisions D-21..D-32 (notably the 91 / 91.1 split that moves SC1-sign-in, SC2-launch and SC4 out of this phase)
expected: Operator accepts the split, or re-scopes
result: pass — operator accepted the D-21 91 / 91.1 split (2026-12-03); D-22..D-32 stand as written, no objections

### 5. Windows host check of the Rust install/update/move/EOS paths (robocopy move, Windows registry per-game overlay toggle, Windows Game Job kill) against real legendary
expected: Matches the goldens
result: blocked
blocked_by: prior-phase
reason: Windows CI leg of test 3 already fails on the same move_install and stub-runner paths; re-run on a Windows host once that gap is closed

## Summary

total: 5
passed: 2
issues: 1
pending: 0
skipped: 0
blocked: 2

## Gaps

- truth: "rust-test.yml is green on macOS, Linux and Windows, including the Windows path-rewrite and robocopy replays"
  status: failed
  reason: "User reported: CI run 47034003952 red on all three legs — 1 lib test on macOS/Linux (progress.rs:389 regex assertion), 9 targets / 26 tests on Windows (path separator in move Done, stub-start timeouts, golden_move, shortcuts golden_windows)"
  severity: major
  test: 3
  root_cause: ""
  artifacts: []
  missing: []
  debug_session: ""
