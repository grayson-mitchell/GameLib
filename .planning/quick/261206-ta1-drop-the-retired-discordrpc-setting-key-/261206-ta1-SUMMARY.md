---
phase: quick-261206-ta1
plan: 01
subsystem: settings
tags: [settings, schema, gamelib-store, corpus, cleanup]
status: complete
requires: [quick-261128-tpe]
provides:
  - "discordRPC no longer declared in AppSettings, appSettingsShape, schemas.json, ipcSchemaSnapshot.json or the parity fixture"
affects: [gamelib-store v1 -> v2 settings strip]
key-files:
  modified:
    - src/common/types.ts
    - src/common/types/ipc/settingsSchema.ts
    - src/backend/sidecar/__tests__/ipcSchemas/settingsParity.test.ts
    - src-tauri/crates/gamelib-store/src/schemas.json
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src-tauri/crates/gamelib-store/tests/fixtures/corpus-expected/backups/config.v0.20261108T091637899Z.bak.json
    - src-tauri/crates/gamelib-store/tests/fixtures/corpus-expected/backups/config.v1.20261114T064824887Z.bak.json
    - src-tauri/crates/gamelib-store/tests/fixtures/corpus-expected/backups/config.v1.from-phase68.20261109.json
    - src-tauri/crates/gamelib-store/tests/corpus.rs
decisions:
  - "Option (b): drop the key and update the corpus-expected fixtures; no per-version frozen schema"
metrics:
  tasks: 1
  commits: 1
  duration: ~15m
completed: 2026-12-06
commits: 1
plan_head_before: ab0f51fa3
plan_head_after: 2844255e8
actuals:
  tokens: 2000
  tasks: 1
  commits: 1
---

# Quick 261206-ta1: Drop the retired discordRPC setting key

Removed the retired `discordRPC` key from the settings type, zod schema and parity fixture, regenerated both derived artifacts from their writers, and updated the three corpus-expected backups that the v1 -> v2 strip now changes.

## What changed (commit 2844255e8)

- `types.ts` and `settingsSchema.ts`: key plus the two "retired" comment blocks deleted.
- `settingsParity.test.ts`: `discordRPC: false` deleted from `validValues`.
- `schemas.json` (0/4) and `ipcSchemaSnapshot.json` (0/4) regenerated; `ipc_contract.rs` unchanged.
- Three corpus-expected backups each lost the one `"discordRPC": false,` line (0/1 each).
- `corpus.rs`: two-line module doc note recording the hand edit.

## Verification

All pass: negative key grep, retired-marker grep, preservation diff guard (corpus inputs, launch goldens, golden_launch.rs, ipc_contract.rs), `genStoreSchemas.ts --check`, `check:ipc-contract`, jest parity + schemaDescriptor (130 passing, one fewer than HEAD as predicted), `pnpm codecheck`, `cargo test -p gamelib-store --test corpus` (8 passed, including `older_versions_match_ts_oracle`), `cargo test -p gamelib-store --lib` (149 passed), prettier on the 4 non-ignored paths, `rustfmt --check corpus.rs`. Extra: `gamelib-shell store_boot` tests (18 passed), which compile fine despite other sessions' edits.

## Deviations from Plan

None - plan executed as written. (The `corpus.rs` note was trimmed to two lines to meet the "at most two lines" bound; lines are at or under 102 columns, matching neighbouring lines.)

## Known Stubs

None.

## Self-Check: PASSED

Commit 2844255e8 contains exactly the 9 planned paths.
