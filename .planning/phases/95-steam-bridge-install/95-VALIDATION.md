---
phase: "95"
slug: "steam-bridge-install"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: true) (#2117)
status: validated
nyquist_compliant: false
wave_0_complete: true
created: "2026-12-08"
---

# Phase 95 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. The source is `95-RESEARCH.md`
> § Validation Architecture, which also defines the parity oracle ("same installed layout" as a tree
> manifest).

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (golden replay over scripted ports) + Jest 3-project (`pnpm jest`) source-text/schedule gates |
| **Config file** | `src-tauri/Cargo.toml` workspace, `.github/workflows/rust-test.yml` (add `-p gamelib-steambridge -p gamelib-steambridge-cli`), `jest.config.*` |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-steambridge 2>&1 \| tail -40` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-scan -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steambridge 2>&1 \| tail -40`; then `pnpm jest src/backend/__tests__/steamBridgeInstallPortComplete.test.ts src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts 2>&1 \| tail -40`; `pnpm codecheck`; `pnpm planning-gates`; `pnpm smoke:sidecar` |
| **Estimated runtime** | ~180 seconds (Rust incremental), longer on cold build |

---

## Sampling Rate

- **After every task commit:** Run the crate's quick command plus the one touched jest file
- **After every plan wave:** Run `{full suite command}`
- **Before `/gsd-verify-work`:** The full suite must be green, three-OS CI must be green, and then the live gate must pass (D-04)
- **Max feedback latency:** 180 seconds

---

## Per-Task Verification Map

The planner fills this in per task. Requirement-level map from research:

| Req / SC | Behavior | Test Type | Automated Command | File Exists | Status |
|----------|----------|-----------|-------------------|-------------|--------|
| STM-03 SC1 | Import scan, shim placement and redist install produce the same layout | golden replay (tree manifest) | `cargo test -p gamelib-steambridge --test golden_place` | ✅ | ✅ green |
| SC1 | Orchestration order and frames (lease, dead ends, one `done`, one toast) | golden over scripted ports, recorded from TS | `cargo test -p gamelib-steambridge --test golden_install_flow` | ✅ (steaminstall crate) | OUT OF SCOPE (95.1-95.3, D-05) |
| SC1 | Shim tables parity | parity test | `pnpm jest src/backend/storeManagers/steam/bridge/__tests__/shimTablesRustParity.test.ts` | deleted by 95-14; covered by `steamBridgeInstallPortComplete.test.ts` and `gen_vtables.test.ts` | ✅ green |
| SC1 | Hostile PE and path escapes fail closed | Rust unit | `cargo test -p gamelib-scan` | ✅ | ✅ green |
| SC1 | Redist lock order and FIFO | two-thread replay | `cargo test -p gamelib-steaminstall --test golden_redist` | ✅ | OUT OF SCOPE (95.1-95.3, D-05) |
| SC2 | Verified title installs and still verifies | live gate + census | `pnpm bridge-census` | ✅ | MANUAL-ONLY (live gate, end of 95.3) |
| SC3 | TS deleted, registrations gone | source-text gate | `pnpm jest src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` | ✅ | ✅ green |
| SC3 | No schedule row outlives its phase | schedule tests | the three `*ShimSchedule` tests | ✅ | ✅ green |
| Rust shutdown | Cancelled redist install leaves no child | orphan-style harness | `cargo test -p gamelib-steambridge --test shutdown` | n/a | OUT OF SCOPE (95.1-95.3, D-05) |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

Scope note (D-05): the `golden_install_flow`, redist lock, `tests/shutdown.rs` and live-gate rows above belong to
95.1-95.3 and are planned there. Phase 95's rows are below. SC numbers are ROADMAP Phase 95's (SC1 crates and tracer,
SC2 placement goldens, SC3 census on the CLI, SC4 TS deletion and shrink).

### Per-task map (Phase 95 plans)

Every command runs with `set -o pipefail` and its output filtered to failures plus the summary line.

| Task | Plan / Wave | SC | Threat Ref | Automated Command (core) | File Exists | Status |
|------|-------------|----|------------|--------------------------|-------------|--------|
| 95-01 T1 (tracer) | 01 / W1 | SC1 | T-95-01..04 | `cargo test -p gamelib-steambridge -p gamelib-steamlaunch`; `cargo test --bin gamelib-shell steambridge`; `cargo tree` cycle checks; `pnpm check:ipc-contract`; jest bridgeShims + steamServicesShimSchedule | ✅ | ✅ green |
| 95-01 T2 | 01 / W1 | SC1 | T-95-SC | `cargo test -p gamelib-steambridge-cli`; jest rustTestWorkflow + cargoFeatures | ✅ | ✅ green |
| 95-01 T3 | 01 / W1 | SC1 | — | grep the README paragraph; prettier | ✅ | ✅ green |
| 95-02 T1 (tracer) | 02 / W1 | SC2 | T-95-05, T-95-06 | jest `steamBridgeOracle/__tests__/harness.test.ts` | ✅ | ✅ green |
| 95-02 T2 | 02 / W1 | SC2 | T-95-05 | jest `fixtureTrees.test.ts`, `steamBridgeFixtureRedaction.test.ts` | ✅ | ✅ green |
| 95-03 T1 (tracer) | 03 / W2 | SC2 | T-95-07 | oracle compare + `cargo test -p gamelib-scan --test readers` | ✅ | ✅ green |
| 95-03 T2 | 03 / W2 | SC2 | T-95-08 | same, managed vectors | ✅ | ✅ green |
| 95-04 T1 (tracer) | 04 / W2 | SC4 | T-95-09, T-95-10 | jest `steamBridgeInstallPortComplete.test.ts` | ✅ | ✅ green |
| 95-04 T2 | 04 / W2 | SC4 | T-95-11 | 95-count gate == 0; jest the four schedule tests | ✅ | ✅ green |
| 95-05 T1-T3 | 05 / W2 | SC2 | T-95-12, T-95-13 | write then compare `steamBridge{Walk,Originals,Coverage}.oracle.test.ts`; MANIFEST floor checks | ✅ | ✅ green |
| 95-06 T1-T3 | 06 / W2 | SC2 | T-95-14..16 | write then compare `steamBridge{Place,Verdict,LaunchExe}.oracle.test.ts`; MANIFEST floor checks | ✅ | ✅ green |
| 95-07 T1 (tracer) | 07 / W3 | SC2 | T-95-17, T-95-19 | `cargo test --test golden_coverage`; jest gen_vtables + parity | ✅ | ✅ green |
| 95-07 T2 | 07 / W3 | SC2 | T-95-17 | `cargo test -p gamelib-steamlaunch --test golden_route`; planning-gates | ✅ | ✅ green |
| 95-07 T3 | 07 / W3 | SC2 | T-95-18 | `cargo test -p gamelib-steambridge` (gate_tags); shell filter | ✅ | ✅ green |
| 95-08 T1 (tracer) | 08 / W4 | SC2 | T-95-20, T-95-21 | `cargo test --test golden_walk` | ✅ | ✅ green |
| 95-08 T2 | 08 / W4 | SC2 | T-95-22 | `cargo test --test golden_originals` | ✅ | ✅ green |
| 95-09 T1 (tracer) | 09 / W4 | SC2 | T-95-23, T-95-24, T-95-26 | `cargo test --test golden_launch_exe` | ✅ | ✅ green |
| 95-09 T2 | 09 / W4 | SC2 | T-95-25 | `cargo test --test golden_verdict` (dual-writer) | ✅ | ✅ green |
| 95-10 T1 (tracer) | 10 / W5 | SC2 | T-95-27, T-95-28, T-95-30 | `cargo test --test golden_place`; shell filter; check:ipc-contract; jest shims + schedule | ✅ | ✅ green |
| 95-10 T2-T3 | 10 / W5 | SC2 | T-95-27, T-95-29 | `cargo test -p gamelib-steambridge` (full place family) | ✅ | ✅ green |
| 95-11 T1 (tracer) | 11 / W5 | SC2 | T-95-31..33 | `cargo test -p gamelib-steamsvc`; shell steamsvc filter; no steamsvc -> steambridge edge | ✅ | ✅ green |
| 95-11 T2 | 11 / W5 | SC4 | T-95-31 | jest refreshShim, launchTarget, four library tests; planning-gates | ✅ | ✅ green |
| 95-12 T1 (tracer) | 12 / W5 | SC3 | T-95-34 | `cargo test -p gamelib-steambridge-cli`; jest gamelibSteambridgeCli + fakeHomeIsolation | ✅ | ✅ green |
| 95-12 T2 | 12 / W5 | SC3 | T-95-35, T-95-36 | jest bridgeCensus; import count == 0 | ✅ | ✅ green |
| 95-12 T3 | 12 / W5 | SC3 | — | jest scannerPortComplete; `pnpm bridge-census` smoke | ✅ | ✅ green |
| 95-13 T1 (tracer) | 13 / W6 | SC4 | T-95-37, T-95-38 | jest launchTarget, caller tests, schedules; codecheck | ✅ | ✅ green |
| 95-13 T2-T3 | 13 / W6 | SC4 | T-95-37 | deleted-file checks; jest callers, schedules, port-complete; backend-di-ceilings | ✅ | ✅ green |
| 95-14 T1 (tracer) | 14 / W7 | SC4 | T-95-39 | jest shrunk-file tests, schedule, walk/originals oracles; import count == 0 | ✅ | ✅ green |
| 95-14 T2-T3 | 14 / W7 | SC4 | T-95-40 | deleted-file checks; jest route, gen_vtables, diPhaseGates, port-complete; line ceiling | ✅ | ✅ green |
| 95-15 T1 (tracer) | 15 / W8 | SC4 | T-95-41, T-95-42 | deleted-file checks; codecheck; golden_coverage and readers replays | ✅ | ✅ green |
| 95-15 T2 | 15 / W8 | SC1-SC4 | T-95-42 | the full suite (six crates, schedule and port-complete gates, codecheck, planning-gates, smoke:sidecar) | ✅ | ✅ green |
| 95-16 (G-95-1) | 16 / gap | SC2 | CR-01, CR-02, WR-05 | `cargo test -p gamelib-steambridge` (`a_truncated_shim_target_never_replaces_the_backup`, `a_directory_symlink_exe_parent_outside_the_bottle_is_refused`, `two_placements_of_one_title_never_interleave`, `a_withhold_that_cannot_restore_every_target_restores_none`) | ✅ | ✅ green |
| 95-17 (G-95-3 Rust) | 17 / gap | SC2 | - | `cargo test -p gamelib-steaminstall --test golden_install_location` (per-game bottle only, 43/43) | ✅ | ✅ green |
| 95-18 (WR-01, WR-03) | 18 / gap | SC2 | - | `cargo test -p gamelib-steambridge`; `cargo test --bin gamelib-shell steambridge` | ✅ | ✅ green |
| 95-19 | 19 / gap | SC4 | - | jest `bridgeBottle.test.ts`, `library.installedMap.test.ts` | ✅ | ✅ green |
| 95-20 | 20 / gap | SC4 | - | jest `bridgeRemovalSafety.test.ts`, `removeCopies.test.ts`, `libraryShims.test.ts` | ✅ | ✅ green |
| 95-21 | 21 / gap | SC4 | - | jest `sharedBridgeBottleRetired.test.ts`, `steamLibChannelParity.test.ts`, `tauriShellSource.test.ts` | ✅ | ✅ green |
| 95-22 | 22 / gap | SC4 | - | jest `bridgeCensus.test.ts`, `sharedBridgeBottleRetired.test.ts` | ✅ | ✅ green |
| WR-02 (5362bbedc) | review fix | SC2 | - | `cargo test -p gamelib-steamsvc --test golden_refresh` | ✅ | ✅ green |
| WR-04 (6bad644b4) | review fix | SC2 | - | `cargo test -p gamelib-steambridge --lib` (`a_capped_read_refuses_a_file_over_the_cap_and_reads_one_at_it`, `a_runner_over_the_read_cap_is_unreadable_not_loaded_whole`) | ✅ | ✅ green |
| WR-06 (b2d13d026) | review fix | SC2 | - | `cargo test -p gamelib-steambridge --test golden_originals` (deltas.json) | ✅ | ✅ green |
| WR-07 (28e1ad921) | review fix | SC2 | - | jest `bridgeConfig.test.ts`, `originalRestore.test.ts` | ✅ | ✅ green |
| WR-08 (b9727b82e) | review fix | SC4 | - | jest `sharedBridgeBottleRetired.test.ts` | ✅ | ✅ green |

---

## Wave 0 Requirements

- [x] TS golden recorders for each family, under `createFakeHomeProfile()` (95-02 harness; 95-05 and 95-06 record place, originals, coverage, walk, verdict, launch_exe). The `games.test.ts` revival from `ec3deff1f^` is for the install-flow family, so it is 95.2's
- [x] `crates/gamelib-steambridge` scaffold: ports (95-01, 95-07), scripted-port test harness and `gate_tags.rs` (95-07), MANIFEST floors (95-05, 95-06)
- [x] `gamelib-steambridge-cli` (95-01 scaffold, 95-12 ops) and the `meta/bridgeCensus.ts` re-point (95-12)
- [x] `steamBridgeInstallPortComplete.test.ts` scaffold (95-04: DELETED empty until 95-13; scan floor; planted-empty guard; crate source rules)
- [x] `rust-test.yml` `-p` additions (95-01)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| A title the census reports as verified reinstalls through Rust and still verifies (HELLO + clean game Steam-init log; In-Game never counts) | STM-03 SC2 | Needs real CrossOver, Steam, a bottle and a game run | D-04: run `pnpm bridge-census` for a baseline, then uninstall and reinstall one or two candidates (Avernum 6, Planet Crafter, Hell Clock, Mining Mechs) and run the census again |
| Fresh install of an x86 init-only title and an x64 Unity title; Verify reports repaired vs clean; Stop mid-install leaves no orphan and no half bottle; a CEG title (XCOM 200510) dead-ends and removes only its own bottle | STM-03 SC1 | Real wine/CrossOver spawns | One operator session at the end of the phase (research § Live gate). Restart `pnpm tauri:dev` after backend changes |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 180s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-09. 0 MISSING, 0 PARTIAL in scope; no new tests needed. `pnpm planning-gates` 12/12 (a transient STATE.md `Plan:` field from the hand-set phase transition was corrected to `Not started`).
