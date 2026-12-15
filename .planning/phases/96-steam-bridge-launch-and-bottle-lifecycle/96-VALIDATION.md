---
phase: "96"
slug: "steam-bridge-launch-and-bottle-lifecycle"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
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

Audited 2026-12-10 (Nyquist, State A). Counts are tests measured green in that audit. The TS helper
files were deleted in 96-21 and 96-24; their behaviour is covered by the Rust golden replays below.

| Req / SC | Behavior | Test Type | Automated Command | File Exists | Status |
|----------|----------|-----------|-------------------|-------------|--------|
| STM-04 / SC1 | helper line parsing, readiness machine, 480 fallback, other-session guard, one helper per appId, two concurrent | golden replay + loopback TCP fake | `cargo test -p gamelib-steambridge --test golden_helper_protocol --test golden_helper_spawn --test golden_helper_ready --test golden_other_session --test helper_probe_loopback` (5 + 7 + 8 + 7 + 11) | ✅ | ✅ green |
| STM-04 / SC1 | the real C helper binary on the wire | real-binary integration | `cargo test -p gamelib-steambridge --test helper_real` (1) | ✅ | ✅ green |
| STM-04 / SC2 | helper relay keeps the `bridge helper [<appId>]: <line>` prefix the census reads; no secret in any line | hygiene / contract | `cargo test -p gamelib-steambridge --test helper_log_contract` (7) | ✅ | ✅ green |
| STM-04 | quit while a helper runs: Registrant drained, helper gone inside `ExitBudget::DEFAULT` | own-binary harness | `cargo test -p gamelib-steambridge --test shutdown_helper` (1) | ✅ | ✅ green |
| STM-04 / SC3 | `isBridgeHosting` answered by Rust | shell dispatch + jest | `cargo test --bin gamelib-shell steambridge` (47); `pnpm exec jest --runTestsByPath src/backend/__tests__/quitHandler.test.ts src/backend/__tests__/quitTeardownWiring.test.ts src/backend/__tests__/tauriShellSource.test.ts` | ✅ | ✅ green |
| STM-04 | every golden carries a known tag; per-tag floors (20 families) | gate | `cargo test -p gamelib-steambridge --test gate_tags` (13), `--test golden_coverage` (7) | ✅ | ✅ green |
| STM-04 | per-game bridge bottle lifecycle and reap (bottle_lifecycle: recorder + TS compare; Rust replay owned by 96.2-96.4) | oracle + unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts src/backend/storeManagers/steam/__tests__/bridgeBottleLifecycle.test.ts src/backend/storeManagers/steam/__tests__/bridgeBottleReap.test.ts src/backend/__tests__/sharedBridgeBottleRetired.test.ts` | ✅ | ✅ green |
| STM-04 | bridged Play's launch body and wine launch, exited-before-start (launch_flow: recorder + TS compare; Rust replay owned by 96.2-96.4) | oracle + unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts` | ✅ | ✅ green |
| STM-04 | process monitor, headless watch, launch deadline and Stop (session_monitor: recorder + TS compare; Rust replay owned by 96.2-96.4) | oracle + unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts src/backend/storeManagers/steam/__tests__/bridgeDeadline.test.ts src/backend/enginewine/__tests__/deadline.test.ts` | ✅ | ✅ green |
| STM-04 | launch gate settle | unit | `pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/gameBridgeLaunchGate.settle.test.ts src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts` | ✅ | ✅ green |
| STM-04 / SC4 | helper TS deleted (96-21, 96-24); schedule rows added and re-dated to 96.4 (106 rows, 96-26) | schedules / port-complete | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/__tests__/steamLaunchPortComplete.test.ts src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` | ✅ | ✅ green |
| STM-04 | channels and contract in lockstep | contract | `pnpm check:ipc-contract` | ✅ | not re-run in this audit; green in 96-26's battery |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] Helper recorder rig under `src/backend/testUtils/steamBridgeOracle/` and its `*.oracle.test.ts` (write under `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`, then compare)
- [x] New golden family with `MANIFEST.json`, named in `gate_tags.rs` `FAMILIES`, per-tag floors and a planted-failure guard
- [x] `tests/golden_helper_ready.rs`, `tests/helper_log_contract.rs`, `tests/shutdown_helper.rs`
- [x] Shell `steambridge_dispatch` cases for the new helper ops
- [x] No framework install needed

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Verified titles still verified (live gate) | STM-04 / ROADMAP SC2 | needs real Steam + CrossOver; runs once at the end of 96.4 (D-08), not in 96 | `pnpm bridge-census`, then relaunch each verified title; see `96-RESEARCH.md` § Live gate |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 300s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-10

## Validation Audit 2026-12-10

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
