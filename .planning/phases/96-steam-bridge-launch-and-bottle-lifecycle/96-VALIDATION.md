---
phase: "96"
slug: "steam-bridge-launch-and-bottle-lifecycle"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-10"
---

# Phase 96 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Phase 96 is the first of
> five sub-phases (D-05): the native helper plus the recorders. 96.1 to 96.4 each seed their own
> VALIDATION.md from the shared `96-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (libtest, per-crate integration tests); TS jest |
| **Config file** | `src-tauri/Cargo.toml` workspace; `jest.config.js` |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-steambridge --test <name> 2>&1 \| tail -40` or `pnpm exec jest --runTestsByPath <paths> 2>&1 \| tail -25` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch -p gamelib-engine -p gamelib-proc 2>&1 \| grep -E "test result\|FAILED\|panicked" \| tail -40`, then `pnpm check:ipc-contract && pnpm codecheck && pnpm lint && pnpm planning-gates && pnpm find-deadcode`, plus `cd src-tauri && cargo test --bin gamelib-shell steambridge 2>&1 \| tail -20` |
| **Estimated runtime** | about 30 s quick, about 300 s full |

Known pre-existing noise: `cargo test --bin gamelib-shell` has one host-dependent failure
(`steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`).

---

## Sampling Rate

- **After every task commit:** the one targeted cargo test or jest path set for the files written, filtered to failures plus the summary line
- **After every plan wave:** the full Rust crate list plus the schedule and port-complete jest suites
- **Before `/gsd-verify-work`:** full suite green, plus `pnpm find-deadcode` and `pnpm planning-gates`
- **Max feedback latency:** 300 seconds

---

## Per-Task Verification Map

Filled by the planner per task (each task's `<verify><automated>` plus `<fails_when>`). Phase 96
requirement-to-test map (from research):

| Req / SC | Behavior | Test Type | Automated Command | File Exists | Status |
|----------|----------|-----------|-------------------|-------------|--------|
| STM-04 / SC1 | helper line parsing, readiness machine, 480 fallback, other-session guard, one helper per appId, two concurrent | golden replay + loopback TCP fake | `cargo test -p gamelib-steambridge --test golden_helper_ready` | ❌ W0 | ⬜ pending |
| STM-04 / SC2 | helper relay keeps the `bridge helper [<appId>]: <line>` prefix the census reads; no secret in any line | hygiene / contract | `cargo test -p gamelib-steambridge --test helper_log_contract` | ❌ W0 | ⬜ pending |
| STM-04 | quit while a helper runs: Registrant drained, helper gone inside `ExitBudget::DEFAULT` | own-binary harness | `cargo test -p gamelib-steambridge --test shutdown_helper` | ❌ W0 | ⬜ pending |
| STM-04 / SC3 | `isBridgeHosting` answered by Rust | shell dispatch + jest | `cargo test --bin gamelib-shell steambridge`; quit-handler jest | partial | ⬜ pending |
| STM-04 | every golden carries a known tag; per-tag floors | gate | `cargo test -p gamelib-steambridge --test gate_tags` | ✅ extend | ⬜ pending |
| STM-04 / SC4 | helper TS deleted or shimmed; schedule rows added and dated | schedules / port-complete | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamLaunchPortComplete.test.ts` | ✅ edit | ⬜ pending |
| STM-04 | channels and contract in lockstep | contract | `pnpm check:ipc-contract` | ✅ | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] Helper recorder rig under `src/backend/testUtils/steamBridgeOracle/` and its `*.oracle.test.ts` (write under `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`, then compare)
- [ ] New golden family with `MANIFEST.json`, named in `gate_tags.rs` `FAMILIES`, per-tag floors and a planted-failure guard
- [ ] `tests/golden_helper_ready.rs`, `tests/helper_log_contract.rs`, `tests/shutdown_helper.rs`
- [ ] Shell `steambridge_dispatch` cases for the new helper ops
- [ ] No framework install needed

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Verified titles still verified (live gate) | STM-04 / ROADMAP SC2 | needs real Steam + CrossOver; runs once at the end of 96.4 (D-08), not in 96 | `pnpm bridge-census`, then relaunch each verified title; see `96-RESEARCH.md` § Live gate |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 300s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
