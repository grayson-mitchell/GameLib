---
phase: "99"
slug: "sidecar-deletion"
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-23"
---

# Phase 99 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: 99-RESEARCH.md § Validation Architecture.

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest + ts-jest (multi-project); cargo test |
| **Config file** | `jest.config.js`, `meta/jest.config.js`, `src/common/jest.config.js` |
| **Quick run command** | `pnpm exec jest --selectProjects Meta --runTestsByPath <file> 2>&1 \| tail -40` |
| **Full suite command** | `pnpm test:ci && pnpm codecheck && pnpm find-deadcode && pnpm planning-gates && pnpm lint`; `cd src-tauri && CARGO_TARGET_DIR=../../GameLib-gate-target cargo test --workspace` |

## Sampling Rate

- **After every task commit:** the touched test files, `pnpm codecheck` for moves, scoped `npx prettier --check`
- **After every plan wave:** full suite; compare jest suite and test counts before and after moves (moved tests must not vanish)
- **Before `/gsd-verify-work`:** CI green on a pushed commit, release dry run green on three legs, UAT recorded

## Per-Task Verification Map

Filled from the PLAN.md `<verify>` blocks by `/gsd-validate-phase`. Requirement-level map:

| Requirement | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|-------------|-----------------|-----------|-------------------|-------------|--------|
| RET-03 | tree and config stay Node-free | unit | jest `meta/__tests__/nodeRetired.test.ts` | yes | green |
| RET-03 | release legs run the package inspection | unit (YAML) | jest `meta/__tests__/noNodeInPackageWorkflow.test.ts` | yes | green |
| RET-02 | inspection detects planted Node and passes a clean control | unit | jest `meta/__tests__/noNodeInPackage.test.ts` | yes | green |
| RET-02 | built packages are clean | CI | `release-tauri.yml` runs 51753097060 and 51932770899 | yes | green |
| RET-02 | macOS signature verifies | CI + manual | `codesign --verify --deep --strict` in the same runs | yes | green |
| RET-02 | update install runs the shutdown teardown first; check is bounded | Rust unit / source pin | `cargo test -p gamelib-app app_update`; `cargo test --bin gamelib-shell -- update exit` | yes | green |
| SC4 | workspace green on three OSes | CI | `rust-test.yml` run 52013020459 on `93e5102dee` | yes | green |
| SC5 | sidecar convention replaced by the shutdown contract | gate | jest `meta/__tests__/nodeRetired.test.ts` | yes | green |

Every task that is not an operator checkpoint has an `<automated>` command in its plan. Run for this audit on 2026-12-27: six Meta
suites with 209 tests, 19 `app_update` tests and 99 shell tests, all green.

## Wave 0 Requirements

- [x] `meta/testUtils/` home for relocated helpers
- [x] `meta/noNodeInPackage.cjs` and its test
- [x] `meta/__tests__/nodeRetired.test.ts`
- [x] Baseline record: jest suite and test counts per project before any move

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| 0.16.0 installed over v0.15.6 keeps credentials and settings | RET-02 | needs real installs on three OSes | UAT items (99-CONTEXT D-01, D-03) |
| 0.16.0 → 0.16.1 auto-update | RET-02 | real published feed | UAT items (D-02, D-09) |
| Live checks handed to Phase 99 | — | real OSes, titles, hardware | consolidated checklist (D-04, D-05) |

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-27

## Validation Audit 2026-12-26

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
