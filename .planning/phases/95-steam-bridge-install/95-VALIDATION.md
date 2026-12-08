---
phase: "95"
slug: "steam-bridge-install"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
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
| STM-03 SC1 | Import scan, shim placement and redist install produce the same layout | golden replay (tree manifest) | `cargo test -p gamelib-steambridge --test golden_place` | ❌ W0 | ⬜ pending |
| SC1 | Orchestration order and frames (lease, dead ends, one `done`, one toast) | golden over scripted ports, recorded from TS | `cargo test -p gamelib-steambridge --test golden_install_flow` | ❌ W0 | ⬜ pending |
| SC1 | Shim tables parity | parity test | `pnpm jest src/backend/storeManagers/steam/bridge/__tests__/shimTablesRustParity.test.ts` | ✅ | ⬜ pending |
| SC1 | Hostile PE and path escapes fail closed | Rust unit | `cargo test -p gamelib-scan` | partial | ⬜ pending |
| SC1 | Redist lock order and FIFO | two-thread replay | `cargo test -p gamelib-steaminstall --test golden_redist` | partial | ⬜ pending |
| SC2 | Verified title installs and still verifies | live gate + census | `pnpm bridge-census` | ✅ (re-point) | ⬜ pending |
| SC3 | TS deleted, registrations gone | source-text gate | `pnpm jest src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` | ❌ W0 | ⬜ pending |
| SC3 | No schedule row outlives its phase | schedule tests | the three `*ShimSchedule` tests | ✅ | ⬜ pending |
| Rust shutdown | Cancelled redist install leaves no child | orphan-style harness | `cargo test -p gamelib-steambridge --test shutdown` | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

Scope note (D-05): the `golden_install_flow`, redist lock, `tests/shutdown.rs` and live-gate rows above belong to
95.1-95.3 and are planned there. Phase 95's rows are below. SC numbers are ROADMAP Phase 95's (SC1 crates and tracer,
SC2 placement goldens, SC3 census on the CLI, SC4 TS deletion and shrink).

### Per-task map (Phase 95 plans)

Every command runs with `set -o pipefail` and its output filtered to failures plus the summary line.

| Task | Plan / Wave | SC | Threat Ref | Automated Command (core) | File Exists | Status |
|------|-------------|----|------------|--------------------------|-------------|--------|
| 95-01 T1 (tracer) | 01 / W1 | SC1 | T-95-01..04 | `cargo test -p gamelib-steambridge -p gamelib-steamlaunch`; `cargo test --bin gamelib-shell steambridge`; `cargo tree` cycle checks; `pnpm check:ipc-contract`; jest bridgeShims + steamServicesShimSchedule | ❌ W1 | ⬜ pending |
| 95-01 T2 | 01 / W1 | SC1 | T-95-SC | `cargo test -p gamelib-steambridge-cli`; jest rustTestWorkflow + cargoFeatures | ❌ W1 | ⬜ pending |
| 95-01 T3 | 01 / W1 | SC1 | — | grep the README paragraph; prettier | ✅ | ⬜ pending |
| 95-02 T1 (tracer) | 02 / W1 | SC2 | T-95-05, T-95-06 | jest `steamBridgeOracle/__tests__/harness.test.ts` | ❌ W1 | ⬜ pending |
| 95-02 T2 | 02 / W1 | SC2 | T-95-05 | jest `fixtureTrees.test.ts`, `steamBridgeFixtureRedaction.test.ts` | ❌ W1 | ⬜ pending |
| 95-03 T1 (tracer) | 03 / W2 | SC2 | T-95-07 | oracle compare + `cargo test -p gamelib-scan --test readers` | ❌ W2 | ⬜ pending |
| 95-03 T2 | 03 / W2 | SC2 | T-95-08 | same, managed vectors | ❌ W2 | ⬜ pending |
| 95-04 T1 (tracer) | 04 / W2 | SC4 | T-95-09, T-95-10 | jest `steamBridgeInstallPortComplete.test.ts` | ❌ W2 | ⬜ pending |
| 95-04 T2 | 04 / W2 | SC4 | T-95-11 | 95-count gate == 0; jest the four schedule tests | ✅ | ⬜ pending |
| 95-05 T1-T3 | 05 / W2 | SC2 | T-95-12, T-95-13 | write then compare `steamBridge{Walk,Originals,Coverage}.oracle.test.ts`; MANIFEST floor checks | ❌ W2 | ⬜ pending |
| 95-06 T1-T3 | 06 / W2 | SC2 | T-95-14..16 | write then compare `steamBridge{Place,Verdict,LaunchExe}.oracle.test.ts`; MANIFEST floor checks | ❌ W2 | ⬜ pending |
| 95-07 T1 (tracer) | 07 / W3 | SC2 | T-95-17, T-95-19 | `cargo test --test golden_coverage`; jest gen_vtables + parity | ❌ W3 | ⬜ pending |
| 95-07 T2 | 07 / W3 | SC2 | T-95-17 | `cargo test -p gamelib-steamlaunch --test golden_route`; planning-gates | ✅ | ⬜ pending |
| 95-07 T3 | 07 / W3 | SC2 | T-95-18 | `cargo test -p gamelib-steambridge` (gate_tags); shell filter | ❌ W3 | ⬜ pending |
| 95-08 T1 (tracer) | 08 / W4 | SC2 | T-95-20, T-95-21 | `cargo test --test golden_walk` | ❌ W4 | ⬜ pending |
| 95-08 T2 | 08 / W4 | SC2 | T-95-22 | `cargo test --test golden_originals` | ❌ W4 | ⬜ pending |
| 95-09 T1 (tracer) | 09 / W4 | SC2 | T-95-23, T-95-24, T-95-26 | `cargo test --test golden_launch_exe` | ❌ W4 | ⬜ pending |
| 95-09 T2 | 09 / W4 | SC2 | T-95-25 | `cargo test --test golden_verdict` (dual-writer) | ❌ W4 | ⬜ pending |
| 95-10 T1 (tracer) | 10 / W5 | SC2 | T-95-27, T-95-28, T-95-30 | `cargo test --test golden_place`; shell filter; check:ipc-contract; jest shims + schedule | ❌ W5 | ⬜ pending |
| 95-10 T2-T3 | 10 / W5 | SC2 | T-95-27, T-95-29 | `cargo test -p gamelib-steambridge` (full place family) | ❌ W5 | ⬜ pending |
| 95-11 T1 (tracer) | 11 / W5 | SC2 | T-95-31..33 | `cargo test -p gamelib-steamsvc`; shell steamsvc filter; no steamsvc -> steambridge edge | ✅ | ⬜ pending |
| 95-11 T2 | 11 / W5 | SC4 | T-95-31 | jest refreshShim, launchTarget, four library tests; planning-gates | ✅ | ⬜ pending |
| 95-12 T1 (tracer) | 12 / W5 | SC3 | T-95-34 | `cargo test -p gamelib-steambridge-cli`; jest gamelibSteambridgeCli + fakeHomeIsolation | ❌ W5 | ⬜ pending |
| 95-12 T2 | 12 / W5 | SC3 | T-95-35, T-95-36 | jest bridgeCensus; import count == 0 | ✅ | ⬜ pending |
| 95-12 T3 | 12 / W5 | SC3 | — | jest scannerPortComplete; `pnpm bridge-census` smoke | ✅ | ⬜ pending |
| 95-13 T1 (tracer) | 13 / W6 | SC4 | T-95-37, T-95-38 | jest launchTarget, caller tests, schedules; codecheck | ✅ | ⬜ pending |
| 95-13 T2-T3 | 13 / W6 | SC4 | T-95-37 | deleted-file checks; jest callers, schedules, port-complete; backend-di-ceilings | ✅ | ⬜ pending |
| 95-14 T1 (tracer) | 14 / W7 | SC4 | T-95-39 | jest shrunk-file tests, schedule, walk/originals oracles; import count == 0 | ✅ | ⬜ pending |
| 95-14 T2-T3 | 14 / W7 | SC4 | T-95-40 | deleted-file checks; jest route, gen_vtables, diPhaseGates, port-complete; line ceiling | ✅ | ⬜ pending |
| 95-15 T1 (tracer) | 15 / W8 | SC4 | T-95-41, T-95-42 | deleted-file checks; codecheck; golden_coverage and readers replays | ✅ | ⬜ pending |
| 95-15 T2 | 15 / W8 | SC1-SC4 | T-95-42 | the full suite (six crates, schedule and port-complete gates, codecheck, planning-gates, smoke:sidecar) | ✅ | ⬜ pending |

---

## Wave 0 Requirements

- [ ] TS golden recorders for each family, under `createFakeHomeProfile()` (95-02 harness; 95-05 and 95-06 record place, originals, coverage, walk, verdict, launch_exe). The `games.test.ts` revival from `ec3deff1f^` is for the install-flow family, so it is 95.2's
- [ ] `crates/gamelib-steambridge` scaffold: ports (95-01, 95-07), scripted-port test harness and `gate_tags.rs` (95-07), MANIFEST floors (95-05, 95-06)
- [ ] `gamelib-steambridge-cli` (95-01 scaffold, 95-12 ops) and the `meta/bridgeCensus.ts` re-point (95-12)
- [ ] `steamBridgeInstallPortComplete.test.ts` scaffold (95-04: DELETED empty until 95-13; scan floor; planted-empty guard; crate source rules)
- [ ] `rust-test.yml` `-p` additions (95-01)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| A title the census reports as verified reinstalls through Rust and still verifies (HELLO + clean game Steam-init log; In-Game never counts) | STM-03 SC2 | Needs real CrossOver, Steam, a bottle and a game run | D-04: run `pnpm bridge-census` for a baseline, then uninstall and reinstall one or two candidates (Avernum 6, Planet Crafter, Hell Clock, Mining Mechs) and run the census again |
| Fresh install of an x86 init-only title and an x64 Unity title; Verify reports repaired vs clean; Stop mid-install leaves no orphan and no half bottle; a CEG title (XCOM 200510) dead-ends and removes only its own bottle | STM-03 SC1 | Real wine/CrossOver spawns | One operator session at the end of the phase (research § Live gate). Restart `pnpm tauri:dev` after backend changes |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 180s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
