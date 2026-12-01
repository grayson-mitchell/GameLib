---
phase: "90"
slug: "steam-services-and-typescript-depot-path"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-02"
---

# Phase 90 — Validation Strategy

> Per-phase validation contract. The full detail is in `90-RESEARCH.md` § Validation Architecture.

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | jest 29 (Backend project) for TS; `cargo test` for Rust |
| **Config file** | repo `jest.config`; per-crate `Cargo.toml` |
| **Quick run command** | `npx jest src/backend/__tests__/steamServicesPortComplete.test.ts src/backend/__tests__/steamServicesShimSchedule.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` and `cd src-tauri && cargo test -p gamelib-steamsvc -p gamelib-steamcm` |
| **Full suite command** | `pnpm test:ci`; the `-p` list in `.github/workflows/rust-test.yml`; `cargo test --bin gamelib-shell`; `pnpm check:ipc-contract`; `pnpm codecheck`; `pnpm lint`; `pnpm planning-gates`; `pnpm smoke:sidecar` |

## Sampling Rate

- **After every task commit:** touched crate's quick command plus the two TS gate tests
- **After every plan wave:** `cargo test -p gamelib-steamsvc -p gamelib-steamcm -p gamelib-steamlib -p gamelib-steampoll`, backend jest, `pnpm check:ipc-contract`, `pnpm codecheck`
- **Before `/gsd-verify-work`:** full suite green on three OS legs

## Per-Task Verification Map

Filled by the planner from `90-RESEARCH.md` § Phase Requirements → Test Map.

## Wave 0 Requirements

- [ ] `src/backend/testUtils/steamServicesOracle/harness.ts` and ten TS golden recorders
- [ ] `src-tauri/crates/gamelib-steamsvc/` scaffold, `golden_*.rs`, fixtures, `MANIFEST.json`
- [ ] nested-runtime probe and `StoreHost` compare-and-set check
- [ ] shim schedule table and amended `steamLibShimSchedule.test.ts`, `storeMirrorSchedule.test.ts`
- [ ] `cargoFeatures.test.ts` list and `rust-test.yml` `-p gamelib-steamsvc`

## Manual-Only Verifications

All phase behaviors have automated verification (live proof is deferred to 90.2's gate, D-03).

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
