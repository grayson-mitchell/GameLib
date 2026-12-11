---
phase: "92"
slug: "gog-amazon-and-sideloaded-runners"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-03"
---

# Phase 92 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.
> Source: `92-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest (projects `src/backend`, `src/common`, `src/frontend`, `src/preload`, `meta`, `relay`) and `cargo test` |
| **Config file** | `jest.config.js`; `src-tauri/Cargo.toml` workspace; `.github/workflows/rust-test.yml` |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-gog` and `npx jest src/backend/testUtils/gogOracle` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch && cargo test --bin gamelib-shell`, then `pnpm codecheck && npx jest src/backend src/common meta && pnpm planning-gates` |
| **Estimated runtime** | ~300 seconds (full); ~30 seconds (quick) |

---

## Sampling Rate

- **After every task commit:** the crate's affected `--test golden_*` plus the jest file the task touched, plus `npx prettier --check <exact non-ignored paths>`
- **After every plan wave:** `cargo test -p gamelib-gog -p gamelib-launch`, `cargo test --bin gamelib-shell`, `pnpm codecheck`, all schedule tests, `pnpm planning-gates`
- **Before `/gsd-verify-work`:** full suite green on the three-OS CI matrix; no signed build in 92 (D-02)
- **Max feedback latency:** 300 seconds

---

## Per-Task Verification Map

Filled in by the planner/executor per task. Requirement → test map from research:

| Req ID | Behavior | Test Type | Automated Command | File Exists | Status |
|--------|----------|-----------|-------------------|-------------|--------|
| STO-02 | gogdl output parsers match real captures | unit/golden | `cargo test -p gamelib-gog --test golden_parsers` | ❌ W0 | ⬜ pending |
| STO-02 | runner argv/env/redacted line/stream per command | golden | `cargo test -p gamelib-gog --test golden_runner` | ❌ W0 | ⬜ pending |
| STO-02 | sign-in, credentials TTL + single-flight, probe verdict, sign-out order | golden | `cargo test -p gamelib-gog --test golden_auth` | ❌ W0 | ⬜ pending |
| STO-02 | library refresh, overlay, D-09 reconcile delta | golden | `cargo test -p gamelib-gog --test golden_library` | ❌ W0 | ⬜ pending |
| STO-02 | install/update/repair/move/import/uninstall | golden | `cargo test -p gamelib-gog --test golden_install` | ❌ W0 | ⬜ pending |
| STO-02 | Windows elevation statements, batching, retry; quoting vectors | unit | `cargo test -p gamelib-gog elevation` | ❌ W0 | ⬜ pending |
| STO-02 | launch argv, wine flags, comet start/skip/kill, REDmod, known-fix precedence | golden | `cargo test -p gamelib-gog --test golden_launch` | ❌ W0 | ⬜ pending |
| STO-02 | save-path resolution and save-sync loop | golden | `cargo test -p gamelib-gog --test golden_saves` | ❌ W0 | ⬜ pending |
| STO-02 | presence keep-alive / quit DELETE; playtime post and queue drain | unit | `cargo test -p gamelib-gog presence playtime` | ❌ W0 | ⬜ pending |
| STO-02 | composite ManagerHooks routes gog to Rust | unit | `cargo test --bin gamelib-shell hooks` | ❌ W0 | ⬜ pending |
| STO-02 | native GOG-only channels, router keys equal `nativeChannels.json` | unit | `cargo test --bin gamelib-shell native_router` + `pnpm -s check:ipc-contract` | ✅ extend | ⬜ pending |
| STO-02 | D-10 sanitizer at any depth | golden | `cargo test -p gamelib-launch --test golden_redaction` | ✅ add delta | ⬜ pending |
| STO-02 | fixtures carry no capture-machine identifier | unit | `npx jest src/backend/__tests__/gogFixtureRedaction.test.ts` | ❌ W0 | ⬜ pending |
| STO-02 (SC3) | gog TS, `save_sync`, GOG-only registrations deleted | gate | `npx jest src/backend/__tests__/gogPortComplete.test.ts` | ❌ W0 | ⬜ pending |
| STO-02 | survivors scheduled with valid `deletedBy` (incl. 92.1) | gate | schedule tests (see research) | ✅ amend + ❌ new | ⬜ pending |
| SC2 | Discord client dependency or toggle cannot return | gate | `npx jest src/backend/__tests__/discordPresenceAbsent.test.ts` | ❌ W0 | ⬜ pending |
| CI | new crate in the multi-crate step | gate | `npx jest meta/__tests__/rustTestWorkflow.test.ts` | ✅ amend | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` — eight items, written before any code (D-02, D-20)
- [ ] Re-schedule table for the 51 `deletedBy: 92` rows + 92.1 support in three tests
- [ ] `82-STATE-OWNERSHIP.md` amendment + `storeMirrorSchedule.test.ts`
- [ ] `src/backend/testUtils/gogOracle/harness.ts` and the D-05 capture arm with redaction + identifier-leak test
- [ ] `src-tauri/crates/gamelib-gog` (+cli) skeleton, `rust-test.yml` entry, `rustTestWorkflow.test.ts` literal
- [ ] Shared `gamelib-launch` additions if 91 has not landed: public `powershell_literal`, `wine_flags`, composite hooks helper, save-path module
- [ ] `discordPresenceAbsent.test.ts` with a planted-violation self-test

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Operator round trip: sign in, library, install/update/repair/move/uninstall, launch, cloud saves | STO-02 | Live GOG account + signed build; the live proof is the 92.2 gate (D-02, D-20) | `92.2-HUMAN-UAT.md` items 1-5, 8 |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 300s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
