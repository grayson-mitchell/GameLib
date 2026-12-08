---
phase: 95-steam-bridge-install
verified: 2026-12-09T00:00:00Z
status: passed
score: 7/7 must-haves verified
covered_files:
  - .planning/phases/95-steam-bridge-install/95-01-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-01-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-02-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-02-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-03-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-03-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-04-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-04-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-05-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-05-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-06-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-06-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-07-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-07-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-08-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-08-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-09-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-09-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-10-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-10-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-11-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-11-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-12-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-12-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-13-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-13-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-14-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-14-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-15-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-15-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-16-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-16-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-17-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-17-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-18-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-18-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-19-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-19-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-20-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-20-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-21-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-21-SUMMARY.md
  - .planning/phases/95-steam-bridge-install/95-22-PLAN.md
  - .planning/phases/95-steam-bridge-install/95-22-SUMMARY.md
  - meta/bridgeCensus.ts
  - src-tauri/crates/gamelib-steambridge-cli/src/main.rs
  - src-tauri/crates/gamelib-steambridge/src/coverage.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/originals.rs
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/walk.rs
  - src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/steamlib_dispatch.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/backend/__tests__/sharedBridgeBottleRetired.test.ts
  - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src/backend/storeManagers/steam/bridge/containedWrite.ts
  - src/backend/storeManagers/steam/bridgeBottle.ts
  - src/backend/storeManagers/steam/bridgeBottleLifecycle.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
  - src/backend/storeManagers/steam/uninstallBridge.ts
  - src/common/types/sidecarTransport.ts
covered_digest: "v4:sha256:1e544ad14463768f302036b12937beb575797532e04d07066861bcce1d563f97"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 4/4
  gaps_closed:
    - "G-95-1: shim copy and original backup/restore atomic; write path resolves the exe's parent directory inside the bottle (CR-01, CR-02, WR-05) - 95-16"
    - "G-95-2: every steambridge op holds a shutdown Registrant; both channels on LONG_RUST_CHANNELS (WR-01, WR-03) - 95-18"
    - "G-95-3: the retired shared GameLibSteamBridge bottle is dropped in Rust, TS, consumers, census and docs, with a cross-language gate - 95-17, 95-19, 95-20, 95-21, 95-22"
  gaps_remaining: []
  regressions: []
---

# Phase 95: Steam bridge install Verification Report

**Phase Goal:** The bridge crate exists and shim placement and launch-exe resolution run in Rust (first of four sub-phases; installing a game through the Steam bridge runs in Rust by the end of 95.3).
**Verified:** 2026-12-09
**Status:** passed (with warnings: see Anti-Patterns and Gaps Summary)
**Re-verification:** Yes, after gap closure (plans 95-16 to 95-22)

## Goal Achievement

All four roadmap success criteria from round 1 still hold, and the three UAT gaps (G-95-1, G-95-2, G-95-3) are closed in the code, each with executed tests rather than summary claims. Nothing fails a must-have. The round-1 `human_needed` items were the three UAT decisions; the user answered "fix now" to all three and 95-16..95-22 implemented them. Nothing genuinely still needs a human, so none is re-listed.

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | ROADMAP SC1: `gamelib-steambridge` and `-cli` exist, are workspace members, wired end to end through the shell dispatch | VERIFIED (regression check) | `cargo test --bin gamelib-shell steambridge`: 12 passed (11 in round 1; the new one pins `shutdown: global().clone()` in `steambridge_dispatch.rs:136`). Crate is 8,958 source lines across 13 files. |
| 2 | ROADMAP SC2: import scan and shim placement run in Rust and match the TS goldens | VERIFIED (regression check) | Golden families on disk equal their MANIFEST floors: coverage 25, launch_exe 59, originals 36, place 83, verdict 27, walk 36. `cargo test -p gamelib-steambridge -p gamelib-steaminstall -p gamelib-steamsvc`: 62 suites `ok`, 0 failures. One documented originals delta (`originals/deltas.json`, WR-06-narrowed) is the only golden that moved in the crate. |
| 3 | ROADMAP SC3: `pnpm bridge-census` runs on the new CLI | VERIFIED (regression check) | Ran it: prints the table and summary ("x86 titles needing modern SteamInternal_* ... : 3", "Scan warnings: 1"). `bridgeCensus` jest suite passes. |
| 4 | ROADMAP SC4: TS shim-generation, placement and import-scan modules deleted; files 96/97 still import are thin shims | VERIFIED (regression check) | `find src -name` for `shimGenerate`, `shimPlacement`, `shimCoverage`, `shimExports.generated`, `importParse`, `interfaceVersions`, `managedImports`: none exist. `steamBridgeInstallPortComplete.test.ts` passes (it holds the DELETED/FORBIDDEN/KEPT lists and the crate source rules). |
| 5 | G-95-1: every file the crate writes goes through one atomic write; a backup is not clobbered by a smaller-or-truncated target; writes cannot land outside the bottle through a directory symlink; one placement per bottle at a time; withhold probes every target before restoring any | VERIFIED | `originals.rs:174 write_file_atomically` (exclusive same-dir temp, `io::copy`, `sync_all`, `rename`, temp removed on error; stale temp symlink removed, never written through). `fs::copy` no longer appears in the crate `src` (only a doc comment saying so). `parent_is_within_bottle` (`originals.rs:158`) calls `gamelib_scan::contain::contained_real` in process; it is used before every write in `place.rs` (lines 557, 1180, 1320) and inside `backup_original_before_overwrite`/restore themselves (line 316 and restore). `write_file_atomically` is the write at `place.rs:1195` and `place.rs:1489`. Leaf-symlink refusal moved into backup and restore (`BackupRefusal::TargetIsSymlink`, `originals.rs:283`). `PlacementLock` held from `place.rs:759` for the whole of `place_shim`. `withhold` is two-pass (probe all at 557-558, restore at 569). Behavior-dependent, and exercised by named passing tests: `a_truncated_shim_target_never_replaces_the_backup`, `a_directory_symlink_exe_parent_outside_the_bottle_is_refused`, `a_runtime_loaded_dll_under_a_directory_symlink_out_of_the_bottle_is_refused`, `two_placements_of_one_title_never_interleave`, `a_withhold_that_cannot_restore_every_target_restores_none`, `a_withhold_with_a_symlinked_second_target_restores_none`, `write_file_atomically_leaves_the_target_untouched_on_a_failed_copy`, `a_directory_link_out_of_the_bottle_is_refused_by_backup_and_restore` (all present in `--list` and in a 0-failure run). |
| 6 | G-95-2: each steambridge op holds a `gamelib_core::shutdown::global()` Registrant for its duration; ops after shutdown refuse; writes and new PICS reads do not start once shutdown begins; both channels are on `LONG_RUST_CHANNELS` | VERIFIED | `ops.rs:74-78`: refuses with `steambridge:shutting-down` when the token is cancelled, then `ctx.shutdown.register("steambridge")` held across `route`. `steambridge_dispatch.rs:61` fills `BridgeCtx.shutdown` with `global().clone()`. `place.rs` `quitting(ctx)` checked after the placement lock and before each write batch (lines 564, 761, 1161, 1478); `launch_exe.rs:280,437` skips unstarted PICS reads and the `.bridge` write. `sidecarRpc.ts:435-436` lists `RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE` and `RUST_STEAMBRIDGE_PLACE_SHIM` in `LONG_RUST_CHANNELS`; `sidecarTransport.ts:1067` now documents resolve_launch_exe as PICS reads with a long ceiling (the "Bounded (a file-system read)" text is gone). Pinned by `dialogOptionForwarding.test.ts:369-394` (passes). Tests: `an_op_after_shutdown_began_is_refused`, `a_placement_that_starts_after_the_quit_writes_nothing`, `a_cancelled_resolve_makes_no_pics_read_and_no_write`. No reverse channel added (D-03). |
| 7 | G-95-3: nothing looks up the retired shared `GameLibSteamBridge` bottle; resolution is per-game only in Rust and TS; consumers, census and docs follow; a gate keeps it from returning | VERIFIED | Rust: `bridge_facts.rs` `find_bridge_install_bottle` returns only the per-game bottle (`holds_manifest` on `bridge_bottle_name_for`), with `the_shared_bottle_is_never_an_install_bottle`; `launch_exe.rs:779-789` asserts a shared-bottle-only manifest resolves no shared path. install_location goldens re-expected, not dropped: 43 files, floor held, both deltas recorded in `install_location/deltas.json`. TS: `bridgeBottle.ts` `findBridgeInstallBottle` per-game only; `listReadyBridgeBottleNames` matches `perGameBridgeBottlePattern()` only; `getBridgeBottleSettings` resolves via `bridgeBottleNameFor` (no fallback); `resolveBridgeBottleName` has zero mentions outside the gate test. `uninstallBridge.ts` removes only the per-game bottle. `DEFAULT_BRIDGE_BOTTLE_NAME` production uses are the two definitions, the per-game prefix, and the `crossoverBottlesRoot` dirname idiom (`bridgeBottle.ts:445`). A grep for the bare literal `GameLibSteamBridge` in production source finds only the two definitions and the prefix constant in the test-utils fixture. The gate `sharedBridgeBottleRetired.test.ts` (R1/R2/R3, planted cases, scan floor 1800 files, Rust line floor 180000, WR-08 `#[cfg(test)]` item-only cut) passes. `steamlib_bridge_uninstalled` channel retired from TS constants, zod schema, generated contract and shell arm; the crate op stays for 95.3 (`RETIRED_OPS` pins it; `steamLibChannelParity`, `tauriShellSource`, `rustInvokeSchemas` pass). |

**Score:** 7/7 truths verified (4 roadmap success criteria + 3 UAT gap truths), 0 present but behavior-unverified.

### Deferred Items

None. The remaining slices of STM-03 (shared redistributables 95.1, the install op 95.2, update/verify/uninstall plus the live gate 95.3) are later phases in the ROADMAP, not gaps in 95.

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `gamelib-steambridge/src/originals.rs` | VERIFIED | `write_file_atomically`, `parent_is_within_bottle`, `is_plausible_pe_file`, `BackupRefusal::TargetIsSymlink`; 804 lines, wired from `place.rs` |
| `gamelib-steambridge/src/place.rs` | VERIFIED | `PlacementLock`, `quitting`, probe-all `withhold`, atomic writes; 2,184 lines |
| `gamelib-steambridge/src/ops.rs`, `ports.rs` | VERIFIED | Registrant and `BridgeCtx.shutdown` (`ports.rs` field present, filled by the shell) |
| `gamelib-steambridge/tests/fixtures/golden/originals/deltas.json` | VERIFIED | One documented delta, derived by the replay |
| `gamelib-steaminstall/src/bridge_facts.rs` | VERIFIED | Per-game-only choke point |
| `src/backend/storeManagers/steam/bridgeBottle.ts` | VERIFIED | `crossoverBottlesRoot`, per-game resolvers; `resolveBridgeBottleName` deleted |
| `src/backend/storeManagers/steam/bridge/containedWrite.ts` | VERIFIED (see warning) | WR-07 helper; used by `originalRestore.ts` and `bridgeConfig.ts` |
| `src/backend/__tests__/sharedBridgeBottleRetired.test.ts` | VERIFIED | Passes, with planted-failure and anti-vacuity proofs |
| `src/backend/sidecar/sidecarRpc.ts` | VERIFIED | Both channels on the long ceiling |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `place.rs` | `originals.rs` | `write_file_atomically`, `parent_is_within_bottle` on every write | WIRED |
| `originals.rs` | `gamelib-scan/src/contain.rs` | `gamelib_scan::contain::contained_real` in process | WIRED |
| `steambridge_dispatch.rs` | `gamelib-core` shutdown | `shutdown: global().clone()` (pinned by a shell test) | WIRED |
| `ops.rs` | `place.rs` | Registrant held across `place::place_shim` | WIRED |
| `launch_exe.rs` | `bridge_facts.rs` | `find_bridge_install_bottle` (single choke point) | WIRED |
| `bridgeBottleLifecycle.ts` | `bridgeBottle.ts` | `crossoverBottlesRoot` | WIRED |
| `sharedBridgeBottleRetired.test.ts` | `bridge_facts.rs`, `bridgeBottle.ts` | Rust and TS walks | WIRED |

### Data-Flow Trace (Level 4)

Unchanged from round 1 for `steambridge_resolve_launch_exe` (real `.bridge.launchTarget` or PICS) and `steambridge_place_shim` (real file reads and writes). Both FLOWING. The new write helpers operate on real files in the tests (temp dirs with real symlinks).

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Crates | `cargo test -p gamelib-steambridge -p gamelib-steaminstall -p gamelib-steamsvc` (filtered) | 62 `test result: ok`, 0 failed | PASS |
| Shell dispatch | `cargo test --bin gamelib-shell steambridge` | 12 passed, 0 failed | PASS |
| Gap-closure and regression-gate jest suites | `pnpm exec jest` over 25 patterns (sharedBridgeBottleRetired, dialogOptionForwarding, both ShimSchedule tests, bridgeBottle, library.installedMap and four sibling library suites, bridgeRemovalSafety, removeCopies, bridgeWineTools, originalRestore, bridgeConfig, steamLibChannelParity, tauriShellSource, rustInvokeSchemas, steamBridgeInstallPortComplete, bridgeCensus, steamInstallLocation oracle, the three drm suites, refreshShim, libraryShims) | 35 suites, 1530 tests passed | PASS |
| Schedule floor / usedBy fixes (05058cc2b) | included above (`steamServicesShimSchedule`, `steamBridgeInstallPortComplete`) | pass | PASS |
| Census | `pnpm bridge-census` | table and summary printed | PASS |
| Dead-code gate | `pnpm find-deadcode` | exit 1, 9 findings (see below) | FAIL (warning) |

I did not re-run the full jest suite; I relied on the orchestrator's run plus the two fixed suites re-run above.

### Probe Execution

No probe scripts declared or found for this phase. SKIPPED.

### Requirements Coverage

There is no `.planning/REQUIREMENTS.md` in this repo. STM-03 is accounted for against the ROADMAP's Phase 95 entry (and the milestone file `REQUIREMENTS-v0.11.md`).

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| STM-03 | 95-01 to 95-22 (all 22 carry `requirements: [STM-03]`) | Bridge install (import scan, shim placement, shared redistributables) runs in Rust | PARTIAL BY DESIGN (95 slice SATISFIED) | Import scan and shim placement run in Rust, replay the TS goldens, and now carry atomic-write, containment, lock and shutdown guarantees. Shared redistributables (95.1), the install op (95.2) and update/verify/uninstall plus the live gate (95.3) remain, scheduled in the ROADMAP. STM-03 must stay `[ ]` until 95.3. No orphaned IDs: STM-03 is the only requirement mapped to Phase 95. |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `src/backend/storeManagers/steam/bridge/containedWrite.ts` | 39, 48 | Two unused exports (`ATOMIC_TEMP_SUFFIX`, `parentIsWithinBottle`), new knip `exports` findings | Warning | Introduced by the round-2 fix WR-07 (commit 5362bbedc). Not in the orchestrator's list of 7. Un-export both (they are used only inside the file). |
| `meta/gamelibSteambridgeCli.ts` (x4), `src/backend/scanners/scanTypes.ts`, `src/backend/storeManagers/steam/session/anonPics.ts`, `src/backend/testUtils/steamBridgeOracle/treeSpec.ts` | - | 7 knip `types` findings (pre-existing, from earlier Phase 95 plans) | Warning | Logged in `deferred-items.md`; a quick task is queued. |
| (gate) | - | `pnpm find-deadcode` exits 1 with **9** findings, not 7 | Warning | It is a CI gate (`.github/workflows/lint.yml:39`) and a pre-push hook step (`.husky/pre-push:6`), so it blocks pushes until cleared. Fold the two `containedWrite.ts` exports into the queued quick task. |
| `src/backend/storeManagers/steam/bridgeBottleLifecycle.ts` | 573-575 | Doc comment on `provisionBridgeBottle` still says "Creates the dedicated, SHARED bridge bottle (D-03)" | Info | Wording only; the same comment's last paragraph says no caller provisions a shared bottle, and `bottleName` is required with no default. Review IN-05 (still open) covers this class. |
| crate sources, dispatch | - | `TBD`/`FIXME`/`XXX` | none | None found in files this phase touched (round 1 grep; gap-closure files are covered by the same crate rule test). |

### Human Verification Required

None new. The three round-1 human items were the UAT decisions and are closed by 95-16..95-22. For the judgment-tier prohibitions, the user reviewed the list in UAT and reported only one actionable defect (the legacy bottle), which G-95-3 now enforces mechanically with `sharedBridgeBottleRetired.test.ts` (the "no back-compat for retired keys" prohibition is no longer judgment-only). The other seven stay judgment-tier and carry my round-1 non-authoritative read; nothing in 95-16..95-22 contradicts them (no Rust-to-TS channel was added; `steamlib_bridge_uninstalled` was retired, not widened; spawn and kill rules are unchanged and still enforced by the crate source gate).

### Round-2 Review Findings Weighed Against Must-Haves

10 fixed, 7 Info open (IN-01..IN-07). I confirmed in code the ones that overlap the gap-closure truths: CR-01, CR-02, WR-05 (originals.rs / place.rs as above), WR-01, WR-03 (ops.rs, sidecarRpc.ts), WR-06 (the `target_len < meta.len()` clause is gone; `is_plausible_pe_file` is the only test, with the delta documented), WR-07 (`containedWrite.ts` exists and its tests pass; the placement-lock half was knowingly not done in TS, per REVIEW-FIX), WR-08 (gate now cuts only the `#[cfg(test)]` item; the Rust line floor of 180,000 proves the walk reads real code), WR-02 and WR-04 (their named tests pass in the crate and `gamelib-steamsvc` runs). None of the 7 open Info items contradicts a success criterion: IN-04 (a quit between two runtime-loaded dlls leaves the batch half placed and reports an error) and IN-06 (`PlacementLock::acquire` has no timeout and does not see a quit) are the two with runtime weight, and both are bounded: each write is atomic, so a half-placed batch is a set of complete files and the next placement finishes it.

### Gaps Summary

No gaps against the Phase 95 must-haves. G-95-1, G-95-2 and G-95-3 are each closed with passing tests that exercise the behavior (atomicity, symlink refusal, lock, shutdown, per-game-only resolution), not just symbol presence. The phase is `passed` with these warnings to act on, none of which fails a truth:

1. `pnpm find-deadcode` is red with 9 findings, not the 7 recorded: two come from this phase's own round-2 fix (`containedWrite.ts` exports). It is a CI and pre-push gate, so clear it (un-export or tag `@public`) before opening the PR.
2. The stale "SHARED bridge bottle" doc comment at `bridgeBottleLifecycle.ts:573` (IN-05 family).
3. Live bottle placement is still not claimed verified: D-05 puts the live gate at the end of 95.3. Three-OS CI execution of the new tests cannot be observed from here; the workflow wiring is verified, the CI run is not.

---

_Verified: 2026-12-09_
_Verifier: Claude (gsd-verifier)_
