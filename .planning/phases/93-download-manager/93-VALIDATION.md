---
phase: "93"
slug: "download-manager"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-17"
---

# Phase 93 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | `cargo test` (crate `gamelib-downloads`, the shell binary and the touched runner crates) and jest (`pnpm exec jest`) |
| **Config file** | `src-tauri/Cargo.toml` workspace; the repo's existing jest projects |
| **Quick run command** | `(cd src-tauri && cargo test -p gamelib-downloads)`, or `pnpm exec jest --runTestsByPath <touched test files>` |
| **Full suite command** | `.github/workflows/rust-test.yml` on the three OS legs, plus `.github/workflows/test.yml` for jest and the TypeScript gates |
| **Estimated runtime** | not measured; a cold cargo build in a fresh worktree takes minutes |

---

## Sampling Rate

- **After every task commit:** that task's own `<automated>` command (scoped cargo and jest runs, listed below)
- **After every plan wave:** the orchestrator's suite run on the merged branch
- **Before `/gsd-verify-work`:** full suite must be green, apart from reds already tracked on main
- **Max feedback latency:** no bound measured for this phase

---

## Per-Task Verification Map

Taken from each task's `<automated>` command, condensed to the test invocations: shell helpers, `fmt`/prettier checks of the
written paths and acceptance greps are left out. The plan file holds the exact command. Status is as of plan 93-20
(2026-12-17): green means the plan has a committed SUMMARY, pending means it had not finished when this map was written.

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 93-01-01 | 01 | 1 | STO-04 | T-93-01, T-93-02 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `watchdog.oracle.test.ts` | ✅ | ✅ green |
| 93-01-02 | 01 | 1 | STO-04 | T-93-01, T-93-02 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `watchdog.oracle.test.ts store.oracle.test.ts` | ✅ | ✅ green |
| 93-02-01 | 02 | 1 | STO-04 | T-93-03, T-93-04 | see the plan's threat register | unit (Rust + jest) | `cargo test -p gamelib-downloads`; jest `cargoFeatures.test.ts` | ✅ | ✅ green |
| 93-02-02 | 02 | 1 | STO-04 | T-93-03, T-93-04 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-03-01 | 03 | 1 | STO-04 | T-93-05 | see the plan's threat register | unit (Rust + jest) | `cargo test -p gamelib-i18n`; jest `i18nGolden.test.ts` | ✅ | ✅ green |
| 93-03-02 | 03 | 1 | STO-04 | T-93-05 | see the plan's threat register | unit (Rust + jest) | `cargo test -p gamelib-i18n`; jest `i18nGolden.test.ts` | ✅ | ✅ green |
| 93-03-03 | 03 | 1 | STO-04 | T-93-05 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-steaminstall` | ✅ | ✅ green |
| 93-04-01 | 04 | 1 | STO-04 | T-93-06, T-93-07 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-engine --lib install_observer`; `cargo test -p gamelib-gog --lib progress_sink` | ✅ | ✅ green |
| 93-04-02 | 04 | 1 | STO-04 | T-93-06, T-93-07 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-legendary --lib progress_sink`; `cargo test -p gamelib-nile --lib progress_sink` | ✅ | ✅ green |
| 93-04-03 | 04 | 1 | STO-04 | T-93-06, T-93-07 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-gog --lib`; `cargo test -p gamelib-nile --lib` | ✅ | ✅ green |
| 93-05-01 | 05 | 1 | STO-04 | T-93-08 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `queueClient.test.ts gogRouter.test.ts` | ✅ | ✅ green |
| 93-05-02 | 05 | 1 | STO-04 | T-93-08 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `createStoreManagers.test.ts recovery.test.ts oneWayFrames.test.ts bridgeLaunchUpdateGate.test.ts` +3 more | ✅ | ✅ green |
| 93-05-03 | 05 | 1 | STO-04 | T-93-08 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `quitHandler.test.ts quitTeardownWiring.test.ts` | ✅ | ✅ green |
| 93-06-01 | 06 | 2 | STO-04 | T-93-09 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `queue.oracle.test.ts` | ✅ | ✅ green |
| 93-06-02 | 06 | 2 | STO-04 | T-93-09 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `queue.oracle.test.ts run.oracle.test.ts` | ✅ | ✅ green |
| 93-07-01 | 07 | 2 | STO-04 | T-93-10, T-93-11 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-07-02 | 07 | 2 | STO-04 | T-93-10, T-93-11 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test golden_watchdog`; `cargo test -p gamelib-downloads --lib watchdog` | ✅ | ✅ green |
| 93-08-01 | 08 | 2 | STO-04 | T-93-12, T-93-13, T-93-14 | see the plan's threat register | unit (Rust + jest) | `pnpm codecheck`; `pnpm check:ipc-contract`; `cargo test --bin gamelib-shell downloads_`; jest `cargoFeatures.test.ts` | ✅ | ✅ green |
| 93-08-02 | 08 | 2 | STO-04 | T-93-12, T-93-13, T-93-14 | see the plan's threat register | unit (Rust + jest) | `cargo test --bin gamelib-shell downloads_`; `cargo test --bin gamelib-shell engine_dispatch`; `cargo test --bin gamelib-shell steaminstall_dispatch`; jest `tauriShellSource.test.ts sidecarShutdownFlagSource.test.ts` | ✅ | ✅ green |
| 93-08-03 | 08 | 2 | STO-04 | T-93-12, T-93-13, T-93-14 | see the plan's threat register | unit (Rust + jest) | `cargo test --bin gamelib-shell downloads_native`; `cargo test --bin gamelib-shell sideload_dispatch`; jest `installArgsNativeParity.test.ts` | ✅ | ✅ green |
| 93-09-01 | 09 | 3 | STO-04 | T-93-15, T-93-16 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test golden_run` | ✅ | ✅ green |
| 93-09-02 | 09 | 3 | STO-04 | T-93-15, T-93-16 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-10-01 | 10 | 4 | STO-04 | T-93-17, T-93-18, T-93-19 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_runners`; `cargo test -p gamelib-launch --lib call_runner` | ✅ | ✅ green |
| 93-10-02 | 10 | 4 | STO-04 | T-93-17, T-93-18, T-93-19 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_runners` | ✅ | ✅ green |
| 93-10-03 | 10 | 4 | STO-04 | T-93-17, T-93-18, T-93-19 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_host` | ✅ | ✅ green |
| 93-11-01 | 11 | 4 | STO-04 | T-93-20, T-93-21 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test golden_queue` | ✅ | ✅ green |
| 93-11-02 | 11 | 4 | STO-04 | T-93-20, T-93-21 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-11-03 | 11 | 4 | STO-04 | T-93-20, T-93-21 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test golden_store`; `cargo test -p gamelib-downloads --test golden_run` | ✅ | ✅ green |
| 93-12-01 | 12 | 5 | STO-04 | T-93-22, T-93-23, T-93-24 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_steam`; `cargo test -p gamelib-steamlaunch --lib route` | ✅ | ✅ green |
| 93-12-02 | 12 | 5 | STO-04 | T-93-22, T-93-23, T-93-24 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_steam` | ✅ | ✅ green |
| 93-12-03 | 12 | 5 | STO-04 | T-93-22, T-93-23, T-93-24 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_host` | ✅ | ✅ green |
| 93-13-01 | 13 | 5 | STO-04 | T-93-25, T-93-26 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test regressions fast_pause_resume`; `cargo test -p gamelib-downloads --test regressions stall_records_error_and_starts_next`; `cargo test -p gamelib-downloads --test regressions cancel_running_head_then_next`; `cargo test -p gamelib-downloads --test regressions pause_settle_keeps_head`; `cargo test -p gamelib-downloads --test regressions settle_never_restarts_live_head`; `cargo test -p gamelib-downloads --test golden_queue`; `cargo test -p gamelib-downloads --test golden_run` | ✅ | ✅ green |
| 93-13-02 | 13 | 5 | STO-04 | T-93-25, T-93-26 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-13-03 | 13 | 5 | STO-04 | T-93-25, T-93-26 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test regressions` | ✅ | ✅ green |
| 93-14-01 | 14 | 6 | STO-04 | T-93-27, T-93-28, T-93-29, T-93-41 | see the plan's threat register | unit (Rust + jest) | `pnpm codecheck`; `pnpm check:ipc-contract`; `cargo test --bin gamelib-shell downloads_handoff`; jest `downloadHandOff.test.ts` | ✅ | ✅ green |
| 93-14-02 | 14 | 6 | STO-04 | T-93-27, T-93-28, T-93-29, T-93-41 | see the plan's threat register | unit (Rust + jest) | `pnpm codecheck`; `cargo test --bin gamelib-shell downloads_`; jest `downloadHandOff.test.ts` | ✅ | ✅ green |
| 93-14-03 | 14 | 6 | STO-04 | T-93-27, T-93-28, T-93-29, T-93-41 | see the plan's threat register | unit (jest) | jest `steamLaunchShimSchedule.test.ts` | ✅ | ✅ green |
| 93-15-01 | 15 | 6 | STO-04 | T-93-30, T-93-31 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_runners`; `cargo test --bin gamelib-shell sideload_dispatch` | ✅ | ✅ green |
| 93-15-02 | 15 | 6 | STO-04 | T-93-30, T-93-31 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-gog --lib mac_arch`; `cargo test --bin gamelib-shell downloads_runners`; `cargo test --bin gamelib-shell gog_dispatch` | ✅ | ✅ green |
| 93-15-03 | 15 | 6 | STO-04 | T-93-30, T-93-31 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_runners` | ✅ | ✅ green |
| 93-16-01 | 16 | 6 | STO-04 | T-93-32, T-93-42 | see the plan's threat register | unit (Rust) | `pnpm codecheck`; `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-16-02 | 16 | 6 | STO-04 | T-93-32, T-93-42 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-16-03 | 16 | 6 | STO-04 | T-93-32, T-93-42 | see the plan's threat register | unit (Rust) | `cargo test -p gamelib-downloads --test regressions relaunch_offline_then_online`; `cargo test -p gamelib-downloads --test regressions relaunch_offline_steam_head_deferred`; `cargo test -p gamelib-downloads` | ✅ | ✅ green |
| 93-17-01 | 17 | 7 | STO-04 | T-93-33, T-93-34, T-93-35 | see the plan's threat register | unit (Rust + jest) | `pnpm codecheck`; `pnpm check:ipc-contract`; `cargo test --bin gamelib-shell native_router`; `cargo test --bin gamelib-shell downloads_`; jest `queueClient.test.ts installFlows.test.ts appShellFlows.test.ts stdinEofRelease.test.ts` +1 more | ✅ | ✅ green |
| 93-17-02 | 17 | 7 | STO-04 | T-93-33, T-93-34, T-93-35 | see the plan's threat register | unit (jest) | jest `bootSourceShape.test.ts tauriShellSource.test.ts quitTeardownWiring.test.ts sidecarShutdownFlagSource.test.ts` | ✅ | ✅ green |
| 93-18-01 | 18 | 8 | STO-04 | T-93-43 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell gog_dispatch`; `cargo test --bin gamelib-shell downloads_dispatch` | ✅ | ✅ green |
| 93-18-02 | 18 | 8 | STO-04 | T-93-43 | see the plan's threat register | unit (jest) | `pnpm codecheck`; `pnpm check:ipc-contract`; jest `oneWayFrames.test.ts gogShimSchedule.test.ts rendererAllowList.test.ts sidecarInternal.test.ts` | ✅ | ✅ green |
| 93-19-01 | 19 | 8 | STO-04 | T-93-36, T-93-37 | see the plan's threat register | unit (Rust) | `cargo test --bin gamelib-shell downloads_launch_gate`; `cargo test -p gamelib-downloads --lib element` | ✅ | ✅ green |
| 93-19-02 | 19 | 8 | STO-04 | T-93-36, T-93-37 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `steamRouter.test.ts installShims.test.ts installReplies.test.ts` | ✅ | ✅ green |
| 93-19-03 | 19 | 8 | STO-04 | T-93-36, T-93-37 | see the plan's threat register | unit (jest) | jest `steamLaunchShimSchedule.test.ts steamServicesShimSchedule.test.ts` | ✅ | ✅ green |
| 93-20-01 | 20 | 8 | STO-04 | T-93-38 | see the plan's threat register | gate | `pnpm planning-gates`, grep `ready: live-gate` in the live-checks todo | ✅ | ✅ green |
| 93-20-02 | 20 | 8 | STO-04 | T-93-38 | see the plan's threat register | gate | `npx prettier --check src-tauri/crates/README.md`, greps for `gamelib-downloads` and the todo pointer | ✅ | ✅ green |
| 93-21-01 | 21 | 9 | STO-04 | T-93-39, T-93-40 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `downloadPortComplete.test.ts updateElement.test.ts createStoreManagers.test.ts storeMirrorSchedule.test.ts` | ✅ | ✅ green |
| 93-21-02 | 21 | 9 | STO-04 | T-93-39, T-93-40 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `gogShimSchedule.test.ts steamServicesShimSchedule.test.ts engineWineShimSchedule.test.ts library.shims.test.ts` +4 more | ✅ | ✅ green |
| 93-21-03 | 21 | 9 | STO-04 | T-93-39, T-93-40 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `gogShimSchedule.test.ts legendaryShimSchedule.test.ts nileShimSchedule.test.ts flows.shims.test.ts` +5 more | ✅ | ✅ green |
| 93-22-01 | 22 | 10 | STO-04 | T-93-44 | see the plan's threat register | unit (Rust + jest) | `pnpm codecheck`; `pnpm check:ipc-contract`; `cargo test -p gamelib-gog --lib`; `cargo test -p gamelib-legendary --lib`; `cargo test -p gamelib-nile --lib`; `cargo test --bin gamelib-shell steaminstall_dispatch`; `cargo test --bin gamelib-shell legendary_dispatch`; jest `gogShimSchedule.test.ts legendaryShimSchedule.test.ts nileShimSchedule.test.ts engineWineShimSchedule.test.ts` +7 more | ✅ | ✅ green |
| 93-22-02 | 22 | 10 | STO-04 | T-93-44 | see the plan's threat register | unit (jest) | `pnpm codecheck`; jest `bridgeBottle.test.ts bridgeBottleLifecycle.test.ts harness.test.ts depotPortComplete.test.ts` +1 more | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements. The goldens the Rust tests replay were recorded from the TypeScript
by the phase's own early plans (93-01, 93-06) before the port, so no separate Wave 0 install or stub step was needed.

---

## Manual-Only Verifications

Phase 93 has no operator gate (D-08). Every live check is owed to the Phase 98 shell-cutover gate (D-09) and tracked in
`.planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md`, which holds the steps and pass conditions.
None has been run in this phase.

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| A paused download stays paused across a restart | STO-04 | needs a live app, a real store download and a relaunch | check 1 in `2026-12-17-phase-93-download-queue-live-checks.md` |
| Quitting mid-download resumes about 5 s after the next start, not from 0%; a Steam head shows as resumable | STO-04 | needs a live app, real downloads and a relaunch | check 2, same todo |
| A live stall trip (gogdl stopped with `SIGSTOP`) fails the download after 8 minutes and the next item starts | STO-04 | needs a real gogdl child | check 3, same todo |
| The finished list and the queue survive an upgrade | STO-04 | needs two signed builds | check 4, same todo |
| A bridge auto-update that finishes while the game is being played does not close the game | STO-04 | needs CrossOver, a bridged Steam game and a pending update | check 5, same todo |
| Install, pause/resume, quit and relaunch, and one auto-update against the Rust queue | STO-04 | no live app run was made in Phase 93 | check 6, same todo |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [ ] Feedback latency < 93s (not measured; cold cargo runs exceed it)
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** pending (`status:` is set by validate-phase). The 93-18, 93-19, 93-21 and 93-22 rows were turned green by plan 93-22 (2026-12-17) from one run of the full backend/common/meta jest suite, `cargo test --bin gamelib-shell` (four failures, all red on main before the plan) and the download, runner and engine crates' tests.

## Validation Audit 2026-12-17

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
