---
phase: "90"
slug: "steam-services-and-typescript-depot-path"
status: validated
nyquist_compliant: true
wave_0_complete: true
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

Filled at the Phase 90 close-out (90-20). Each golden family is recorded from the TypeScript, replayed by its
`golden_<family>.rs` in `gamelib-steamsvc`, and tagged with the 90.2 gate item it localises (the table in the crate
doc of `gamelib-steamsvc/src/lib.rs` names the case ids).

| Family (cases) | Port plan | Rust replay | 90.2 gate item (D-12) | Automated command |
| -------------- | --------- | ----------- | --------------------- | ----------------- |
| token (27) | 90-01, 90-07 | `golden_token.rs`, `token_source.rs` | 5 sign-in | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_token --test token_source` |
| trigger (40) | 90-01, 90-07 | `golden_trigger.rs` | 1 Refresh mid-install (29 cases), 5 sign-in (11) | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_trigger` |
| probe (9) | 90-01, 90-07 | `golden_probe.rs` | 3 crash survival (7), 5 sign-in (2) | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_probe` |
| session (28) | 90-04, 90-08 | `golden_session.rs` | 3 crash survival (4), 5 sign-in (24) | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_session` |
| signout (6) | 90-04, 90-11 | `golden_signout.rs` | 5 sign-in | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_signout` |
| redeem (23) | 90-04, 90-12 | `golden_redeem.rs` | 6 redeem errors | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_redeem` |
| signin_qr (21) | 90-05, 90-11 | `golden_signin_qr.rs` | 5 sign-in | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_signin_qr` |
| signin_credentials (26) | 90-05, 90-11 | `golden_signin_credentials.rs` | 5 sign-in | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_signin_credentials` |
| refresh (42) | 90-06, 90-13 | `golden_refresh.rs`, `refresh_inputs.rs` | 1 Refresh mid-install (2), 2 update badge (3), 3 crash survival (1) | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_refresh --test refresh_inputs` |
| client_setup (23) | 90-06, 90-09 | `golden_client_setup.rs` | 1 Refresh mid-install (22) | `cd src-tauri && cargo test -p gamelib-steamsvc --test golden_client_setup` |

The deletion is pinned by `src/backend/__tests__/steamServicesPortComplete.test.ts` (SC3) and the shim schedule by
`steamServicesShimSchedule.test.ts`; the ten TypeScript oracles under `src/backend/__tests__/oracle/` run in compare mode.

## Wave 0 Requirements

- [x] `src/backend/testUtils/steamServicesOracle/harness.ts` and ten TS golden recorders
- [x] `src-tauri/crates/gamelib-steamsvc/` scaffold, `golden_*.rs`, fixtures, `MANIFEST.json`
- [x] nested-runtime probe and `StoreHost` compare-and-set check
- [x] shim schedule table and amended `steamLibShimSchedule.test.ts`, `storeMirrorSchedule.test.ts`
- [x] `cargoFeatures.test.ts` list and `rust-test.yml` `-p gamelib-steamsvc`

## Manual-Only Verifications

All phase behaviors have automated verification (live proof is deferred to 90.2's gate, D-03).

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-03; all ten golden families have a green automated replay (cargo 443 passed, jest gates 144 passed).

## Validation Audit 2026-12-03

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
