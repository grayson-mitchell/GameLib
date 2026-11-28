---
phase: "89"
slug: "steam-library-state"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-11-28"
---

# Phase 89 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: `89-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest 29 (Backend project) for TS; `cargo test` for Rust (`#[tokio::test(start_paused = true)]` for polls) |
| **Config file** | repo `jest.config` (project "Backend"); per-crate `Cargo.toml` |
| **Quick run command** | `npx jest src/backend/__tests__/steamPollsPortComplete.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` and `cd src-tauri && cargo test -p gamelib-steamlib -p gamelib-steampoll` |
| **Full suite command** | `pnpm test:ci`, the explicit `-p` list in `rust-test.yml`, and `cargo test --bin gamelib-shell` |
| **Estimated runtime** | ~1 s for the TS quick run; Rust depends on the crate |

---

## Sampling Rate

- **After every task commit:** the touched crate's quick command plus the two TS gate tests
- **After every plan wave:** `cargo test -p gamelib-steamlib -p gamelib-steampoll -p gamelib-steampoll-cli`, `npx jest src/backend/__tests__ src/backend/sidecar src/backend/storeManagers/steam`, `pnpm check:ipc-contract`, `pnpm codecheck`
- **Before `/gsd-verify-work`:** `pnpm test:ci`, `pnpm lint`, `pnpm planning-gates`, `pnpm smoke:sidecar`, the full `rust-test.yml` crate list on three OS legs, `cargo test --bin gamelib-shell`
- **Max feedback latency:** 120 seconds

---

## Per-Task Verification Map

The planner fills in task IDs. The requirement/criterion rows the plans must cover are:

| Req / Criterion | Behavior | Test Type | Automated Command | File Exists | Status |
|-----------------|----------|-----------|-------------------|-------------|--------|
| STM-01 / SC1 | owner holds library, install, session and updates; mirror serves sync readers | golden replay + unit | `cargo test -p gamelib-steamlib` ; jest mirror tests | ❌ W0 | ⬜ pending |
| SC2 / SC4 | handler, outbox/ack/seq, `polls=ts` and TS poll remnants gone | source-text gate | `npx jest src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamPollsPortComplete.test.ts` | ❌ W0 / ✅ | ⬜ pending |
| SC3 | install/update/launch state with no stale write-back | field-group property tests + goldens | `cargo test -p gamelib-steamlib golden_` | ❌ W0 | ⬜ pending |
| D-24 / D-28 | ownership table and mirror schedule agree | schedule test | `npx jest src/backend/__tests__/storeMirrorSchedule.test.ts` | ✅ (amend) | ⬜ pending |
| D-01 / D-26 / D-27 | mirror, shims, join-handle tables and one-way frames are scheduled rows | schedule test | `npx jest src/backend/__tests__/steamLibShimSchedule.test.ts` | ❌ W0 | ⬜ pending |
| D-19 | IPC contract and snapshot regenerated | contract check | `pnpm check:ipc-contract` | ✅ | ⬜ pending |
| D-07 | A-WR-01/02 closed with added cases | cargo test | `cargo test -p gamelib-steampoll --test acf_copies_security --test running` | ✅ (add cases) | ⬜ pending |
| D-12 | `steam_library.json` bytes equal TS bytes after flush; breadcrumb on disk without flush | Rust golden | `cargo test -p gamelib-steamlib golden_persist` | ❌ W0 | ⬜ pending |
| D-13 | boot serves the store first; snapshot and reconcile bounds | Rust test | `cargo test -p gamelib-steamlib boot_` | ❌ W0 | ⬜ pending |
| D-21 | owner holds a Registrant; exit flush fits the budget | Rust unit + shell source gates | `cargo test --bin gamelib-shell` | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] `src/backend/testUtils/steamLibOracle/harness.ts` and recorder tests for the ten golden families
- [ ] `src-tauri/crates/gamelib-steamlib` skeleton, Cargo entry, `-p` in `rust-test.yml`, lockfile name list
- [ ] `src/backend/__tests__/steamLibPortComplete.test.ts`, `steamLibShimSchedule.test.ts`
- [ ] Missing A-WR-01 test cases, and the NFC/NFD (IN-04) todo
- [ ] A Rust micro-benchmark of one persist at 546 KB
- [ ] A TS test helper replacing `library.set` seeding for the ~67 tests

---

## Manual-Only Verifications

None in Phase 89. D-14 moved all live proof to the Phase 90.2 gate.

*All phase behaviors have automated verification.*

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 120s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
