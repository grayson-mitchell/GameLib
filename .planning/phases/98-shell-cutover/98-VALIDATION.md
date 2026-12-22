---
phase: "98"
slug: "shell-cutover"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: validated
nyquist_compliant: false
wave_0_complete: true
created: "2026-12-17"
---

# Phase 98 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.
> The full requirement-to-test map is in `98-RESEARCH.md` § "Validation Architecture".

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | `cargo test` (domain crates + `--bin gamelib-shell`); jest projects Backend, Common, Frontend, Preload, Meta |
| **Config file** | `src-tauri/Cargo.toml`; `jest.config.js`; `.github/workflows/rust-test.yml`, `.github/workflows/test.yml` |
| **Quick run command** | `cd src-tauri && cargo test -p <crate> 2>&1 \| tail -40` or `pnpm exec jest --selectProjects Backend --runTestsByPath <file> 2>&1 \| tail -40` |
| **Full suite command** | `pnpm test:ci 2>&1 \| tail -60` and `cd src-tauri && cargo test --workspace 2>&1 \| tail -60`, plus `pnpm check:ipc-contract`, `pnpm planning-gates`, `pnpm smoke:sidecar` |
| **Estimated runtime** | not measured |

---

## Sampling Rate

- **After every task commit:** the scoped `cargo test` filter or single jest file for the touched family, plus scoped prettier
- **After every plan wave:** `cargo test --bin gamelib-shell`, touched crates' `cargo test -p`, `pnpm exec jest --selectProjects Backend Meta`, `pnpm check:ipc-contract`
- **At each sub-phase close:** full suite + three-OS CI green (no live smoke before the end, D-11)
- **Before `/gsd-verify-work`:** full suite must be green

---

## Per-Task Verification Map

Filled per plan. Requirement-level targets:

| Requirement | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|-------------|-----------------|-----------|-------------------|-------------|--------|
| RET-01 / SC1 | altExe containment, gog arg dropping, dismissal = "Don't launch" | unit + TS goldens | `cargo test -p gamelib-app links` | ✅ | ✅ green |
| RET-01 / SC1 | Second launch focuses and delivers its link | integration, per-OS in CI | `cargo test --bin gamelib-shell single_instance` | ✅ | ✅ green |
| RET-01 / SC2 | Failed reads ask; queue marked quitting before any kill | unit + TS goldens | `cargo test -p gamelib-app quit` | ✅ | ✅ green |
| RET-01 / SC4 | No renderer channel is served by the sidecar | unit on generated contract | `cargo test --bin gamelib-shell every_renderer_channel_is_native` | ✅ | ✅ green |
| RET-04 / SC3 | Vault file is 0600, symlink refused | unit (`cfg(dev)`) | `cargo test --bin gamelib-shell vault` | ✅ | ✅ green |
| RET-04 / SC3 | Vault code absent from release binary | binary check on packaged build | `grep -a -c gamelib-dev-secret-vault <built binary>` prints 0 | manual | ⚠️ manual-only |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] Golden recordings from the real TS before each port (cannot be recorded after deletion)
- [x] New crate(s) added to the explicit `-p` list in `.github/workflows/rust-test.yml`
- [x] A no-sidecar test fixture for the shell crate (managed state without `SidecarState`)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| No Keychain prompt on repeated dev launches | RET-04 | OS prompt | Launch `pnpm tauri:dev` twice or more at the final gate |
| Links warm and cold, incl. `--no-gui` | RET-01 | OS URL handler + windowing | Final operator gate, Mac (D-11) |
| Quit from each trigger, incl. during a download and with a game running | RET-01 | Native dialogs and real processes | Final operator gate, Mac (D-11) |
| Vault code absent from release binary | RET-04 | Needs a packaged release build | `grep -a -c gamelib-dev-secret-vault <built binary>` prints 0, at the final gate |
| Phase 93 download-queue checks 1, 2, 3, 5, 6 + "Also check" | RET-01 | Real downloads | Final operator gate (D-12) |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-23 (partial: 1 manual-only; `nyquist_compliant` stays false)

## Validation Audit 2026-12-22

| Metric | Count |
|---|---|
| Gaps found | 1 |
| Resolved | 0 |
| Escalated | 1 |
