---
phase: 95-steam-bridge-install
plan: 17
subsystem: steam-bridge
tags: [rust, steaminstall, bridge-bottle, goldens, gap-closure]
requires:
  - phase: 95-steam-bridge-install
    provides: per-game bridge bottles (GameLibSteamBridge-<appId>)
provides:
  - find_bridge_install_bottle answers the per-game bottle only (Rust half of G-95-3)
  - install_location goldens re-expected for the retired shared bottle (43/43)
affects: [95-19, 95-20]
status: complete
gap_ids: [G-95-3]
requirements-completed: [STM-03]
commits: 3
plan_head_before: 5ecdc569da917deecb28ae5bd76dc2c0133ebb5c
plan_head_after: e92853ca0e7d233a9f37798b095797e1af46c929
actuals:
  tokens: 6500
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A retired shape is deleted at its single choke point and pinned by an inverse test, not left as a fallback"
key-files:
  created:
    - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/install_location--bridge-find-shared-bottle-manifest-is-never-found.json
  modified:
    - src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs
    - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
    - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/install_location--bridge-find-per-game-without-manifest.json
    - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/deltas.json
    - src/backend/__tests__/oracle/steamInstallLocation.oracle.test.ts
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
key-decisions:
  - "DEFAULT_BRIDGE_BOTTLE_NAME kept by name, documented as the per-game name prefix only"
  - "The launch_exe inverse test asserts the resolved exe is the per-game default path and never a shared-bottle path, because the resolver legitimately falls back to the per-game bottle's default steamapps when no install bottle is found"
---

# Phase 95 Plan 17: Drop the shared bridge bottle fallback (Rust) Summary

`find_bridge_install_bottle` now answers only the per-game bottle `GameLibSteamBridge-<appId>` when it is ready and holds the app's manifest, so every Rust caller (launch-exe, steamlaunch, steaminstall, the steambridge place guard) stops reaching the retired shared `GameLibSteamBridge` bottle with no change of its own.

## Accomplishments

- Deleted the shared-bottle branch of `find_bridge_install_bottle` (single Rust choke point); doc rewritten; `DEFAULT_BRIDGE_BOTTLE_NAME` re-documented as the per-game prefix.
- New `bridge_facts` unit tests: `the_shared_bottle_is_never_an_install_bottle`, `the_per_game_bottle_holding_the_manifest_is_found`.
- Replaced `the_legacy_shared_bottle_is_used_when_it_holds_the_manifest` in `launch_exe.rs` with its inverse.
- Re-expected the install_location goldens (renamed `bridge-find-legacy-shared` to `bridge-find-shared-bottle-manifest-is-never-found`, answer null; `bridge-find-per-game-without-manifest` answer null), both recorded in `deltas.json`; TS oracle case list updated; count and floor stay 43.
- Corrected two stale doc comments (`reconcile.rs`, `acf_copies.rs`).

## TDD

- RED (`e78040146`): the three Rust tests and two goldens failed on their target assertions (`the_shared_bottle_is_never_an_install_bottle` panicked at the assert; `golden_install_location` reported "the Rust answered GameLibSteamBridge, the recording says null" for both re-expected cases; the launch_exe test failed on the old shared path). Semantic assessment: each failure is on the planned assertion for the intended reason, not a build or load fault. The `gsd_run check tdd-red-evidence` classifier was not run: cargo test's console output is not one of its supported report formats.
- GREEN (`3a712c31b`): branch deleted; all target tests pass.
- No REFACTOR.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The planned launch_exe assertion `resolve_launch_exe(..) is None` is wrong**
- **Found during:** Task 1 (GREEN)
- **Issue:** `bridge_steamapps` in `launch_exe.rs` does `find_bridge_install_bottle(..).or_else(|| bridge_bottle_name_for(..))`, so with no install bottle the resolver answers the per-game bottle's default `steamapps` path (the first-install path; an existing test pins this). A manifest only in the shared bottle therefore resolves a per-game path, not `None`.
- **Fix:** The test asserts the exe is `<per-game default steamapps>/common/G/g.exe` and does not start under the shared bottle directory. Named `a_manifest_only_in_the_shared_bottle_resolves_no_exe_in_the_shared_bottle` (still matches the plan's name-prefix grep gate). No other launch_exe code touched, per the plan.
- **Files modified:** src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
- **Commit:** 3a712c31b

**2. [Plan note] deltas.json key order**
- The plan asked to keep keys sorted; the existing file is in insertion order, not sorted, so the two entries were appended in the file's own style.

**Total deviations:** 1 auto-fixed (1 bug in the planned test), 1 note. **Impact:** none on scope; the shared-bottle path is still never produced.

## Verification

- `cargo test -p gamelib-steaminstall -p gamelib-steambridge -p gamelib-steamlaunch`: pass; `golden_install_location` 2/2 (43 cases).
- `cargo test -p gamelib-steamlib -p gamelib-steampoll --lib`: pass.
- `cargo clippy -p gamelib-steaminstall -p gamelib-steambridge --all-targets -- -D warnings` clean; `cargo fmt --check` clean on all four crates.
- Jest `steamInstallLocation.oracle.test.ts`: 3/3; prettier check clean on it.
- Grep gates: legacy test name 0, shared-bottle lookup lines in bridge_facts.rs 0, old golden file gone, `legacy shared` in the two docs 0.

## Threat Flags

None. T-95-47 mitigated: the shared-bottle branch is deleted at the choke point and pinned by inverse unit and golden cases.

## Known Stubs

None.

## Self-Check: PASSED

- Commits e78040146, 3a712c31b, e92853ca0 are ancestors of HEAD.
- The renamed golden exists; `install_location--bridge-find-legacy-shared.json` is gone.
