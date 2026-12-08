---
status: complete
phase: 95-steam-bridge-install
source: [95-VERIFICATION.md]
started: 2026-12-08T00:00:00Z
updated: 2026-12-08T09:02:38.313Z
---

## Current Test

[testing complete]

## Tests

### 1. Decide the disposition of review findings CR-01 and CR-02 before 95.1 starts (fix in the port now, or accept as inherited from the TS and schedule)
expected: Either the shim copy and the original backup/restore are atomic and the write path resolves the exe's parent directory (not only the leaf) inside the bottle, or each finding is recorded 'skipped: accepted' with a scheduled phase.
result: issue
reported: "fix now"
severity: major

### 2. Decide WR-01 and WR-03 (shutdown Registrant on steambridge_* ops; resolve_launch_exe / place_shim missing from LONG_RUST_CHANNELS)
expected: Each steambridge op holds a gamelib_core::shutdown::global() Registrant; RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in LONG_RUST_CHANNELS.
result: issue
reported: "fix now"
severity: major

### 3. Review the 8 judgment-tier prohibitions flagged unverified in 95-VERIFICATION.md
expected: No Rust-to-TS channel (D-03); only the .bridge sub-record is written (Pitfall 5); no compat alias; no bare spawn or hand-rolled kill in the crate; In-Game never counts as bridge-verified; no known-bad reroute to bottled Steam; no back-compat for retired keys; no test touches the real profile.
result: issue
reported: "drop the legacy bottle"
severity: major

## Summary

total: 3
passed: 0
issues: 3
pending: 0
skipped: 0
blocked: 0

## Gaps

- gap_id: G-95-1
  truth: "The shim copy and the original backup/restore are atomic, and the write path resolves the exe's parent directory (not only the leaf) inside the bottle (review CR-01, CR-02)"
  status: failed
  reason: "User reported: fix now (decision: fix CR-01 and CR-02 in the port now, not accept/schedule)"
  severity: major
  test: 1
  artifacts: []
  missing: []

- gap_id: G-95-2
  truth: "Each steambridge op holds a gamelib_core::shutdown::global() Registrant; RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in LONG_RUST_CHANNELS (review WR-01, WR-03)"
  status: failed
  reason: "User reported: fix now (decision: fix WR-01 and WR-03 in the port now, not accept/schedule)"
  severity: major
  test: 2
  artifacts: []
  missing: []

- gap_id: G-95-3
  truth: "No back-compat for retired shapes: launch-exe resolution uses only the per-game bridge bottle (GameLibSteamBridge-<appid>), never the retired shared GameLibSteamBridge bottle"
  status: failed
  reason: "User reported: drop the legacy bottle"
  severity: major
  test: 3
  artifacts: []
  missing: []
