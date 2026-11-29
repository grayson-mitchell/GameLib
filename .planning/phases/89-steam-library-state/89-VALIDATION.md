---
phase: "89"
slug: "steam-library-state"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-11-28"
validated: "2026-11-29"
---

# Phase 89 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: `89-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest 29 (Backend project) for TS; `cargo test` for Rust (`#[tokio::test(start_paused = true)]` for polls) |
| **Config file** | repo `jest.config` (project "Backend"); per-crate `Cargo.toml` |
| **Quick run command** | `npx jest src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` and `cd src-tauri && cargo test -p gamelib-steamlib -p gamelib-steampoll` |
| **Full suite command** | `pnpm test:ci`, the explicit `-p` list in `rust-test.yml` (now includes `gamelib-steamlib`), and `cargo test --bin gamelib-shell` |
| **Estimated runtime** | ~1 s for the TS quick run; Rust depends on the crate |

---

## Sampling Rate

- **After every task commit:** the touched crate's quick command plus the TS gate tests
- **After every plan wave:** `cargo test -p gamelib-steamlib -p gamelib-steampoll -p gamelib-steampoll-cli`, `npx jest src/backend/__tests__ src/backend/sidecar src/backend/storeManagers/steam`, `pnpm check:ipc-contract`, `pnpm codecheck`
- **Before `/gsd-verify-work`:** `pnpm test:ci`, `pnpm lint`, `pnpm planning-gates`, `pnpm smoke:sidecar`, the full `rust-test.yml` crate list on three OS legs, `cargo test --bin gamelib-shell`
- **Max feedback latency:** 120 seconds

The TS oracles under `src/backend/__tests__/oracle/steamLib*.oracle.test.ts` were write-once recorders. All nine were deleted by design in 89-15..89-19 once their family was ported; the goldens and MANIFESTs stay and are replayed by the Rust `golden_*.rs` tests. Do not add the oracle directory back to any sampling command.

---

## Per-Task Verification Map

Task IDs filled by the planner (2026-11-28), renumbered 2026-11-29 when 89-13 and 89-17 were each split in two (21 plans). `89-NN-Tk` = plan NN, task k. Statuses audited 2026-11-29 after execution (all 63 tasks carry an `<automated>` verify).

| Req / Criterion | Behavior | Test Type | Automated Command | Task IDs | File Exists | Status |
|-----------------|----------|-----------|-------------------|----------|-------------|--------|
| STM-01 / SC1 | owner holds library, install, session and updates; mirror serves sync readers; badges pulled from the Rust-owned cache (D-31) | golden replay + unit | `cargo test -p gamelib-steamlib` ; `pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/mirror/__tests__/SteamLibraryMirror.test.ts src/backend/storeManagers/steam/mirror/__tests__/updateShims.test.ts src/backend/storeManagers/steam/mirror/__tests__/libraryShims.test.ts src/backend/storeManagers/steam/mirror/__tests__/libraryShims.refresh.test.ts src/backend/storeManagers/steam/mirror/__tests__/sessionShims.test.ts src/backend/storeManagers/steam/mirror/__tests__/oneWayFrames.test.ts` | 89-07-T1..T3, 89-08-T1..T3, 89-09-T1..T3, 89-10-T1..T3, 89-11-T1..T3, 89-13-T1, 89-15-T1..T2, 89-19-T1, 89-20-T1..T2 | ✅ | ✅ green |
| SC2 / SC4 | handler, outbox/ack/seq, `polls=ts` and the event-path TS poll remnants gone; poll-control survivors scheduled for 90 (D-30) | source-text gate | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamPollsPortComplete.test.ts` | 89-14-T1..T3, 89-15-T3, 89-16-T3, 89-17-T3, 89-18-T3, 89-19-T3, 89-21-T1 | ✅ | ✅ green |
| SC3 | install/update/launch state with no stale write-back | field-group property tests + goldens | `cargo test -p gamelib-steamlib --test field_groups --test golden_refresh_apply` | 89-04-T1..T3 (goldens), 89-08-T1..T3, 89-11-T2, 89-17-T1 | ✅ | ✅ green |
| D-17 / D-25 | goldens recorded from the TS before porting, then replayed by the Rust owner | Rust golden replay (TS recorders retired by design) | `cargo test -p gamelib-steamlib` (the `golden_*.rs` "compared N floor N" lines) ; `pnpm exec jest --runTestsByPath src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts src/backend/__tests__/steamLibPortComplete.test.ts` | 89-01-T1..T2, 89-04-T1..T3, 89-05-T1..T3, 89-06-T1..T3 | ✅ (goldens + Rust replays; TS oracles deleted 89-15..89-19) | ✅ green |
| D-24 / D-28 | ownership table and mirror schedule agree | schedule test | `pnpm exec jest --runTestsByPath src/backend/__tests__/storeMirrorSchedule.test.ts` | 89-20-T3 | ✅ | ✅ green |
| D-01 / D-26 / D-27 / D-30 | mirror, shims, join-handle tables, one-way frames and poll-control survivors are scheduled rows | schedule test | `pnpm exec jest --runTestsByPath src/backend/__tests__/steamLibShimSchedule.test.ts` | 89-15-T3, 89-16-T1..T2, 89-17-T1..T2, 89-18-T1..T2, 89-19-T1..T2, 89-20-T1, 89-21-T1 | ✅ | ✅ green |
| D-19 | IPC contract and snapshot regenerated | contract check | `pnpm check:ipc-contract` | 89-12-T1, 89-12-T3, 89-14-T3, 89-15-T1..T3, 89-18-T1 | ✅ | ✅ green |
| D-07 / D-09 | A-WR-01/02 closed with added cases; Info findings filed | cargo test + planning gate | `cargo test -p gamelib-steampoll --test acf_copies_security --test running` ; `pnpm planning-gates` | 89-02-T1..T2 | ✅ | ✅ green (24 + 28 on macOS; 89-02-T1's "≥29" threshold is host-wrong, the Linux-only case is compiled out) |
| D-12 | `steam_library.json` bytes equal TS bytes after flush; breadcrumb on disk without flush | Rust golden | `cargo test -p gamelib-steamlib --test golden_persist --test persist_window` | 89-05-T1..T2 (goldens), 89-07-T2, 89-08-T3 | ✅ | ✅ green |
| D-13 | boot serves the store first; snapshot and reconcile bounds | Rust test + jest | `cargo test -p gamelib-steamlib --test boot_bounds` ; the `hydrateSteamLibraryMirror (the boot pull, D-13)` block in `src/backend/storeManagers/steam/mirror/__tests__/SteamLibraryMirror.test.ts` | 89-09-T2, 89-15-T2, 89-17-T2 | ✅ | ✅ green |
| D-11 / D-26 | tokens order statuses; in-flight flags converge in any order | Rust golden + unit | `cargo test -p gamelib-steamlib --test golden_session --test run_ledger` | 89-10-T1..T2, 89-18-T1 | ✅ | ✅ green |
| D-21 | owner holds a Registrant; exit flush fits the budget | Rust unit + shell source gates | `cargo test --bin gamelib-shell` | 89-07-T2, 89-13-T1..T2 | ✅ | ✅ green |
| D-14 / D-23 | no live gate; three-OS CI | full gate + cross-target clippy | 89-21-T3 verify block | 89-21-T3 | ✅ | ✅ green (host + windows-gnu + linux-gnu clippy per 89-21; three-OS CI not re-run locally) |
| A11 window | no live run or shipped build between 89-13 and 89-20, recorded and then closed | planning record | the Blockers/Concerns-scoped `grep -c 'No-live-run window (A11)'` over `.planning/STATE.md` (1 after 89-13, 0 after 89-20) | 89-13-T3, 89-20-T3 | ✅ | ✅ green (0) |
| D-30 / D-31 | ROADMAP Phase 89 SC1 and SC4 name D-31 and D-30 | scoped text check | the two `awk '/^### Phase 89:/,/^### Phase 90:/'` checks in 89-21-T2's verify block | 89-21-T2 | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] `src/backend/testUtils/steamLibOracle/harness.ts` and recorder tests for the ten golden families
- [x] `src-tauri/crates/gamelib-steamlib` skeleton, Cargo entry, `-p` in `rust-test.yml`, lockfile name list
- [x] `src/backend/__tests__/steamLibPortComplete.test.ts`, `steamLibShimSchedule.test.ts`
- [x] Missing A-WR-01 test cases, and the NFC/NFD (IN-04) todo
- [x] A Rust micro-benchmark of one persist at 546 KB (`persist_546kb_timing`: 513 KB, median ~22–23 ms)
- [x] A TS test helper replacing `library.set` seeding for the ~67 tests (`steamLibraryTestHandle`)

---

## Manual-Only Verifications

D-14 put all live proof in the Phase 90 gate. The automated half of every criterion is covered above; these live checks are handed off in `89-21-SUMMARY.md` § Phase 90 handoff.

| Behavior | Source | Why manual | Test instructions |
|----------|--------|------------|-------------------|
| An interrupted update's `steamResumePending` marker is cleared by the boot install-state diff right after the notification | 89-09 | needs a real crash mid-update; product decision pending (todo `steam-interrupted-update-resume-marker-lost-by-the-diff`, `ready: human`) | decide the intended behaviour, then crash GameLib during a Steam update and relaunch |
| Per-bridge-root reconcile grouping and the boot diff with two per-game bridge bottles | 89-17 | unit-tested with scripted roots only | on a Mac with two bridge titles in different bottles, relaunch and focus; both stay installed |
| A native install start, stop and finish | 89-18 | live Steam depot download | start a native install, cancel, restart, let it finish; badge and in-flight state track each step |
| Mirror-miss window before the boot pull and the owner's READY frame | 89-20 (D5) | timing only observable live | cold-launch with a populated library; a read before hydrate logs the `{}` sentinel once per appId and the UI fills on hydrate |
| Live-UI half of SC1 (updates live in the UI) and SC3 (install, update, launch on a real game) | ROADMAP SC1 / SC3 | no live gate in 89 | covered by the Phase 90 live gate |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 120s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-11-29 (validate-phase State A audit: 19 covered, 0 partial, 0 missing, 5 manual-only handed to Phase 90)

## Validation Audit 2026-11-29

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
