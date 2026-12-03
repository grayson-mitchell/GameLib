---
phase: "91"
slug: "epic-legendary-runner"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-11-28"
---

# Phase 91 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Derived from
> `91-RESEARCH.md` § Validation Architecture. Phase 91.1 shares this strategy (D-21); rows marked
> (91.1) land there.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` per crate (tokio test-util for time); TS Jest 29.7 (`pnpm exec jest`), oracle tests under `src/backend/__tests__/oracle/` |
| **Config file** | `jest.config.js`; crate `Cargo.toml` (`testing`/`harness` features) |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-legendary --lib` plus `pnpm exec jest --runTestsByPath <touched test>` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-safety -p gamelib-testutil && cargo test -p gamelib-proc && cargo test -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-launch -p gamelib-engine --no-fail-fast && cargo test --bin gamelib-shell`; then `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm planning-gates`, and the schedule/gate Jest tests |
| **Estimated runtime** | ~600 seconds (full); ~60 seconds (quick) |

---

## Sampling Rate

- **After every task commit:** the quick run command plus the single golden/Jest file the task touched
- **After every plan wave:** the full suite command (macOS locally; three-OS CI is owed, D-32b — nothing is pushed overnight)
- **Before `/gsd-verify-work`:** full suite green, `pnpm lint`, `pnpm find-deadcode` ratchet
- **Max feedback latency:** 120 seconds per task

---

## Per-Task Verification Map

| Behavior | Plan | Requirement | Test Type | Automated Command | File Exists | Status |
|----------|------|-------------|-----------|-------------------|-------------|--------|
| Parsers pass real redacted transcripts at three fragmentations (+ CRLF) | 91-06, 91-07, 91-11 | STO-01 / SC3 | unit + golden | `cargo test -p gamelib-legendary --features harness --test transcripts --test golden_progress --test golden_classify` | ✅ | ✅ green |
| Committed fixtures carry no identifier/token/email/home path (pattern and hash arms; the literal arm is manual) | 91-03 | STO-01 / SC3 | unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` | ✅ | ✅ green |
| argv builder equals TS `commandToArgsArray` | 91-06, 91-11 | STO-01 | golden | `cargo test -p gamelib-legendary --features harness --test golden_argv` | ✅ | ✅ green |
| Library readers equal TS output | 91-08, 91-12, 91-13 | STO-01 | golden | `cargo test -p gamelib-legendary --features harness --test golden_library --test golden_library_runner` | ✅ | ✅ green |
| install/update/repair/uninstall/move/import/sync-saves flows | 91-09, 91-14, 91-15, 91-16 | STO-01 / SC1 | golden over scripted runner + stub binary | `cargo test -p gamelib-legendary --features harness --test golden_flows_install --test golden_flows_other --test golden_move --test flows_stub` plus `cargo test -p gamelib-launch --test move_install_real` | ✅ | ✅ green |
| Eight EOS ops + Windows/Linux enable/disable goldens | 91-10, 91-17 | STO-01 / SC2 / D-06 / D-28 | golden | `cargo test -p gamelib-legendary --features harness --test golden_eos --test eos_stub` | ✅ | ✅ green |
| Extra info / overrides / SDL replay | 91-10, 91-18 | STO-01 | golden over Replay fetch | `cargo test -p gamelib-legendary --features harness --test golden_extra` | ✅ | ✅ green |
| Epic status `major_outage` delta | 91-05 | STO-01 / D-27 | golden + `deltas.json` | `cargo test -p gamelib-launch --test utils_pieces every_golden_epic_status_case_replays` | ✅ | ✅ green |
| Watcher / in-flight work holds a Registrant, exits in budget | 91-13, 91-14 | STO-01 / D-17 | unit + proc harness | `cargo test -p gamelib-legendary --features harness --test shutdown_stub --test shutdown_install_stub` and `cargo test -p gamelib-proc` | ✅ | ✅ green |
| Shim / mirror / native-channel schedule rows | 91-19, 91-20 | STO-01 / D-12 | Jest + shell unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryShimSchedule.test.ts src/backend/legendaryrust/__tests__/flows.shims.test.ts src/backend/__tests__/legendaryChannelParity.test.ts src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts` and `cargo test --bin gamelib-shell legendary` | ✅ | ✅ green |
| IPC contract and snapshot | 91-19, 91-20 | STO-01 | gate | `pnpm check:ipc-contract` | ✅ | ✅ green |
| Sign-out sequence golden (91.1) | 91.1 | STO-01 / D-10 | golden | `cargo test -p gamelib-legendary --test golden_logout` | ❌ W0 | ⬜ pending |
| Launch argv/env matrix (91.1) | 91.1 | STO-01 / SC2 | golden | `cargo test -p gamelib-legendary --test golden_launch` | ❌ W0 | ⬜ pending |
| `game_settings` merge equals `GameConfig.getSettings()` (91.1) | 91.1 | STO-01 / D-24 | golden | `cargo test -p gamelib-engine --test golden_game_settings` | ❌ W0 | ⬜ pending |
| Hook router overrides every `ManagerHooks` op (91.1) | 91.1 | STO-01 | unit | `cargo test --bin gamelib-shell legendary_hooks` | ❌ W0 | ⬜ pending |
| TS and registrations deleted; survivors exist (91.1) | 91.1 | STO-01 / SC4 | Jest gate | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryPortComplete.test.ts` | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] `src-tauri/crates/gamelib-legendary/` and `gamelib-legendary-cli/` scaffold (dispatch, OPS, stub binary under `harness`): `gamelib-legendary/src/lib.rs`, `gamelib-legendary-cli/src/main.rs`, `src/bin/legendary_stub.rs` exist (`test -e`, 91-22)
- [x] Transcript fixtures with `meta.json`, the redaction tool, and the `fixture_leak` test: `tests/fixtures/transcripts`, `meta/legendaryRedact.ts`, `legendaryFixtureRedaction.test.ts` exist (`test -e`, 91-22)
- [x] TS oracle harness for legendary (argv, library, flows, eos, extra-info; user/launch in 91.1) with `MANIFEST.json` floors and vacuous-pass guards, recorded under `createFakeHomeProfile()` (named real-profile arm for captures only): `src/backend/testUtils/legendaryOracle/harness.ts` exists (`test -e`, 91-22); the user and launch arms are 91.1
- [x] `91-HUMAN-UAT.md` with the Structural Reachability Review: exists (`test -e`, 91-22)
- [ ] `legendaryPortComplete.test.ts` (91.1)
- [ ] Rust `game_settings` golden (91.1)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Sign in, library, install/update/repair/move/uninstall on a signed build | STO-01 / SC1 | Real Epic account + signed app | `91-HUMAN-UAT.md` (run end of 91.1) |
| EOS overlay install, update check, remove on macOS | STO-01 / SC2 | Live overlay | `91-HUMAN-UAT.md` |
| Network-off capture and the title pick | STO-01 / SC3 | Operator network toggle | `91-HUMAN-UAT.md` (off → act → on → report) |
| Three-OS CI legs green | STO-01 | Nothing pushed overnight (D-32b) | Push branch, watch CI |
| Redaction literal arm (display name, email, account id) | STO-01 / SC3 | The identifiers exist only on the capture machine; without them the test runs only the pattern and hash arms | On the capture machine, run `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` with the literals supplied in the environment; the literal arm must scan files > 0 and find nothing |
| Windows host check: robocopy move, registry per-game overlay toggle, Game Job kill | STO-01 / D-05 / D-19 | Windows output and process-tree behaviour are replayed from Mac captures with rewritten paths (D-05) | Phase 99: run the Rust move, EOS overlay enable/disable and kill paths against real legendary on a Windows host and compare with the goldens |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies (91-01..91-22: each PLAN's task count equals its `<automated>` count, 91-22)
- [x] Sampling continuity: no 3 consecutive tasks without automated verify (follows from the box above)
- [x] Wave 0 covers all MISSING references (every Phase 91 row's targets ran green in 91-22)
- [x] No watch-mode flags (0 across 91-01..91-22 PLANs, 91-22)
- [x] Feedback latency < 120s (quick command 0.13 s warm, 91-22)
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-03 for the Phase 91 rows (91-22, results in 91-22-SUMMARY.md); the (91.1) rows and Manual-Only rows are outside this approval

## Validation Audit 2026-12-03

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
