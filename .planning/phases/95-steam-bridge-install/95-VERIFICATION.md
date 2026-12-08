---
phase: 95-steam-bridge-install
verified: 2026-12-08T12:00:00Z
status: human_needed
score: 4/4 must-haves verified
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
  - meta/bridgeCensus.ts
  - src-tauri/crates/gamelib-steambridge-cli/src/main.rs
  - src-tauri/crates/gamelib-steambridge/src/coverage.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/originals.rs
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/walk.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
covered_digest: "v4:sha256:d446049e17a03ca71b648c6bdd182f387d43f1d393d368e8c45e65ff01aaded7"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Decide the disposition of review findings CR-01 and CR-02 (both open) before 95.1 starts: fix in the port now, or accept as behavior inherited from the TS and schedule them."
    expected: "Either the shim copy and the original backup/restore are atomic and the write path resolves the exe's parent directory (not only the leaf) inside the bottle, or each finding is recorded 'skipped: accepted' with a scheduled phase."
    why_human: "Both are real in the code (place.rs:1063/1341 and originals.rs:156/195 use a plain fs::copy; every containment check is lexical and symlink checks look at the leaf only). The deleted TS had the same shape (copyFileSync, lexical isContainedWithin), so they are not regressions and do not fail a Phase 95 truth. They do leave the plan's T-95-27 'mitigate' row only partly mitigated, and the project's own memory says parity quirks should be fixed as you go. Whether to fix now is a scope decision."
  - test: "Decide WR-01 and WR-03 (shutdown Registrant on steambridge_* ops; resolve_launch_exe / place_shim missing from LONG_RUST_CHANNELS)."
    expected: "Each op holds a gamelib_core::shutdown::global() Registrant; RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in LONG_RUST_CHANNELS."
    why_human: "Both confirmed in code: steambridge_dispatch.rs run_op holds no Registrant (steamlaunch_dispatch.rs does), and sidecarRpc.ts LONG_RUST_CHANNELS has no steambridge entry, so the generic 60 s ceiling applies to an op that can make two 25 s PICS reads. WR-03 is a user-visible Play-failure risk on a degraded network that the TS path did not have. Small, mechanical fixes, but a decision on timing."
  - test: "Judgment-tier prohibitions (8, all 'unresolved, descriptor-less' in every plan): review the 'unverified-prohibition' flags below."
    expected: "No Rust-to-TS channel (D-03); only the .bridge sub-record is written (Pitfall 5); no compat alias; no bare spawn or hand-rolled kill in the crate; In-Game never counts as bridge-verified; no known-bad reroute to bottled Steam; no back-compat for retired keys; no test touches the real profile."
    why_human: "Plans carry these as spec-less fallback prohibitions with no enforcement descriptor. My LLM-judge read (non-authoritative): D-03 holds (no channel from the crate to the sidecar); Pitfall 5 holds (ports.rs/prod.rs write only the .bridge member via a sub-key setter; verdict.rs says so); no Command::new/remove_dir_all in the crate source (also enforced by the CRATE_FORBIDDEN walk in steamBridgeInstallPortComplete.test.ts); the oracle recorder runs on createFakeHomeProfile. The In-Game, known-bad and back-compat prohibitions are not exercised by anything in Phase 95's slice (verdict/route parity only). Flagged for human review, not silently passed."
---

# Phase 95: Steam bridge install Verification Report

**Phase Goal:** The bridge crate exists and shim placement and launch-exe resolution run in Rust (first of four sub-phases; installing a game through the Steam bridge runs in Rust by the end of 95.3).
**Verified:** 2026-12-08
**Status:** human_needed
**Re-verification:** No, initial verification

## Goal Achievement

The Phase 95 slice of STM-03 is delivered. The crate pair exists and is wired end to end, the golden families replay green against the TS-recorded answers, the census runs on the new CLI, and the TS modules are gone. Nothing fails a must-have. Status is `human_needed` rather than `passed` because two critical review findings and three warnings are open, and all ten review rows are `open` in 95-REVIEW-DISPOSITION.md. The decision on whether they are fixed now is a human call (see the frontmatter).

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `gamelib-steambridge` and `-cli` exist, are workspace members and in three-OS CI, and one op runs end to end from a TS shim through the shell dispatch | VERIFIED | `src-tauri/Cargo.toml:539-540` members; `rust-test.yml:143` multi-crate `cargo test` includes both; crate is 8.6k lines across 12 source files (not a stub). Chain: `session/bridgeShims.ts` (`steambridgePlaceShim`, `steambridgeResolveLaunchExe`, one `requestRustInvoke` each) to `rust_dispatch.rs:215-216` to `steambridge_dispatch.rs` `run_op` to `gamelib_steambridge::ops::dispatch` (OPS lists both ops); `install_steambridge` called at `main.rs:2035`. `cargo test --bin gamelib-shell steambridge`: 11 passed. Three-OS execution itself cannot be observed from here; the workflow wiring is verified, the CI run is not. |
| 2 | Import scan and shim placement run in Rust and produce the same placed layout as the TS goldens (place, originals, coverage, walk, verdict, launch_exe) | VERIFIED | Six golden families on disk with MANIFEST floors equal to counts: coverage 25, launch_exe 59, originals 36, place 83, verdict 27, walk 36. `golden_place.rs` replays each step through `place::place_shim` and holds four things to the recording (answer, game-folder tree manifest with sha1 for shim/orig files, files created/removed, scan-call multiset); an unknown op fails the replay, and the test carries its own floor (`PLACE_FLOOR = 83`). `cargo test -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-scan`: every suite ok (103 + 66 + 18 + family suites), 0 failed. Behavior-dependent (state transitions in place/restore/withhold) and exercised by those replayed tests, so not presence-only. |
| 3 | `pnpm bridge-census` runs on the new CLI | VERIFIED | Ran it: builds `gamelib-steambridge-cli`, exits with the full table and summary ("37 of 38 routed to the bridge; 19 of 38 symbols covered by the shim"). `meta/bridgeCensus.ts` states it spawns no objdump. `package.json:95` chains `steambridge-cli:build`. Jest `bridgeCensus` and `gamelibSteambridgeCli` suites pass. |
| 4 | TS shim-generation, placement and import-scan modules are deleted; files 96/97 still import shrink to thin `rustInvoke` shims with `deletedBy` 96/97 | VERIFIED | Absent on disk: `shimGenerate.ts`, `shimPlacement.ts`, `shimCoverage.ts`, `shimExports.generated.ts`, `importParse.ts`, `interfaceVersions.ts`, `managedImports.ts`. Shrunk: `bridgeScan.ts` 209 lines, `shimOriginals.ts` 77, `importScan.ts` 77, `launchTarget.ts` 91 (working-dir read only), `shimDrmWrapper.ts` 89. No remaining import of a deleted module. Callers (`gameInstallBridge.ts:542,566`, `bridgeUpdateFollowUps.ts:89,106`, `directLaunchBridge.ts:131`) go through the two shims. `steamBridgeInstallPortComplete.test.ts` (DELETED/FORBIDDEN/KEPT lists, scan floor, crate source rules) and the four schedule tests pass. |

**Score:** 4/4 truths verified, 0 present but behavior-unverified.

PLAN-level truths spot-checked beyond the roadmap contract: A1 (`gamelib-steamlaunch` depends on `gamelib-steambridge`; `route.rs` keeps no copy of the verdict types; golden_route still green via the crate test run), the dual-writer verdict cases (verdict family, 27 recorded), the `.bridge`-only write (Pitfall 5, `prod.rs`/`verdict.rs`), and the crate source rules (no bare spawn, kill or `remove_dir_all`: grep of the crate source finds none, and the gate test enforces it).

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `gamelib-steambridge/src/{ops,place,launch_exe,walk,originals,coverage,verdict,drm_stamp,shim_tables,ports,prod}.rs` | VERIFIED | Substantive and wired; shim_tables.rs is generated (`meta/gen_vtables.ts`) |
| `gamelib-steambridge-cli/src/main.rs` | VERIFIED | 488 lines, used by the census |
| `src-tauri/src/steambridge_dispatch.rs` | VERIFIED | Two `rpc_*` fns plus `install_steambridge`, wired in `main.rs` and `rust_dispatch.rs` |
| `session/bridgeShims.ts`, `bridgeReplies.ts` | VERIFIED | One-call shims plus fail-closed narrowers |
| `gamelib-scan` interface-version and managed readers | VERIFIED | Replayed by `tests/readers.rs` (passes) |
| `steamBridgeOracle` recorder, redaction gate | VERIFIED | Jest `steamBridgeFixtureRedaction` and harness suites pass |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `steambridge_resolve_launch_exe` | `{ exe }` | `OwnerBridgeStore` over the real `steam_metadata` `.bridge.launchTarget`, or anonymous PICS | Yes (golden family 59 cases covers every arm) | FLOWING |
| `steambridge_place_shim` | `PlaceShimResult` | real file reads and writes under the bottle; built shim paths from the shell's `BridgePaths` | Yes | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Crate, CLI, scan readers | `cargo test -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-scan` (filtered) | all `test result: ok`, 0 failed | PASS |
| Shell dispatch | `cargo test --bin gamelib-shell steambridge` | 11 passed | PASS |
| TS gates and shims | `pnpm exec jest` over 20 named patterns (port-complete, 3 schedule tests, bridgeShims, census, CLI replay, rust workflow, redaction, oracle, bridgeScan, importScan, bridgeRoute, follow-ups, tauriShellSource, cargoFeatures, rustInvokeSchemas) | 28 suites, 1364 tests passed | PASS |
| Census | `pnpm bridge-census` | table and summary printed | PASS |

The two full-suite jest failures the orchestrator reported (`steamLoginPollLifecycle`, `nativeSeamPortComplete`) were not re-run by me; `nativeSeamPortComplete` is not in my 28-suite selection. Accepted as load flakes on the orchestrator's evidence (both pass alone).

### Probe Execution

No probe scripts declared or found for this phase. SKIPPED.

### Requirements Coverage

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| STM-03 | 95-01 to 95-15 (all 15 carry `requirements: [STM-03]`) | Bridge install (import scan, shim placement, shared redistributables) runs in Rust | PARTIAL BY DESIGN (95 slice SATISFIED) | Import scan and shim placement are in Rust and replay the TS goldens. Shared redistributables (95.1), the install op (95.2) and update/verify/uninstall plus live gate (95.3) are the remaining slices, scheduled in ROADMAP. `REQUIREMENTS-v0.11.md` correctly still shows STM-03 `[ ]` / "Pending"; do not mark it complete until 95.3. No orphaned IDs: the only requirement mapped to Phase 95 is STM-03. |

### Anti-Patterns Found

| File | Pattern | Severity | Impact |
|------|---------|----------|--------|
| crate sources, dispatch | `TBD`/`FIXME`/`XXX` | none | grep found none |
| `meta/gamelibSteambridgeCli.ts`, `scanTypes.ts`, `anonPics.ts`, `treeSpec.ts` | 7 knip `types` findings, `pnpm find-deadcode` fails | Warning | Logged in deferred-items.md; identical at the 95-14 head. Un-export or tag `@public`. Verify it is not a CI gate before 95.1. |
| `steamlaunch_dispatch` shell test `..._delete_route_reads_the_root_...` | fails on the operator's Mac | Warning | Logged as pre-existing in deferred-items.md; its own entry admits "pre-existing" was not confirmed with a second build. A real Linux-only/`cfg!` path, untouched by 95. |

### Code Review Findings Weighed Against Must-Haves

| Finding | Confirmed in code | Defeats a must-have? |
|---------|-------------------|----------------------|
| CR-01 non-atomic shim copy can destroy `.gamelib-orig` | Yes: `place.rs:1063,1341`, `originals.rs:156,195` plain `fs::copy`; backup overwrite is unconditional on a regular file | No. The deleted TS used `copyFileSync` the same way; SC2 asks for parity with TS goldens, which holds. Real data-loss path under ENOSPC or quit mid-copy, made reachable by WR-01. |
| CR-02 leaf-only symlink containment | Yes: `place.rs:456` checks the leaf; containment is lexical (`is_contained_within(lexical_resolve(..))`); the exe's parent directory is never resolved | No must-have fails. 95-08's "does not follow a symlink out of the bottle" truth is about the walk (symlinks skipped by entry type and lstat), which holds. T-95-27 'mitigate' is only partly met for the write path; inherited from the TS. |
| WR-01 no shutdown Registrant | Yes: `steambridge_dispatch.rs` has none, `steamlaunch_dispatch.rs` does | Violates the Rust spawn/exit convention in CLAUDE.md, not a phase must-have. |
| WR-03 60 s generic ceiling | Yes: no `STEAMBRIDGE` entry in `LONG_RUST_CHANNELS` | A user-visible risk, not a failed truth; goldens do not model the transport timeout. |
| WR-02, WR-04, WR-05, IN-01..03 | Not individually re-verified | Read as hardening items; none contradicts a success criterion. |

### Gaps Summary

No gaps against the Phase 95 must-haves. Four of four roadmap success criteria hold with executed evidence, not summary claims. The remaining decision is the disposition of the open review findings, chiefly CR-01 and CR-02, which are faithful ports of weak TS behavior on a write path that can lose a game's original `steam_api.dll`. Recommend fixing CR-01, WR-01 and WR-03 (small and mechanical) before 95.2 builds the install op on the same placement path, and deciding CR-02 deliberately. The live bottle placement is not claimed verified: D-05 puts the live gate at the end of 95.3.

---

_Verified: 2026-12-08_
_Verifier: Claude (gsd-verifier)_
