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

---

## Wave 0 Requirements

- [ ] TS golden recorders for each family, under `createFakeHomeProfile()`. Revive the bridge install cases from `games.test.ts` at `ec3deff1f^`
- [ ] `crates/gamelib-steambridge` scaffold: ports, scripted-port test harness, `gate_tags.rs`, MANIFEST floors
- [ ] `gamelib-steambridge-cli` and the `meta/bridgeCensus.ts` re-point
- [ ] `steamBridgeInstallPortComplete.test.ts` scaffold (DELETED list empty until the deletion plan; scan floor; planted-empty guard)
- [ ] `rust-test.yml` `-p` additions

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
