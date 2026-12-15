---
phase: 95-steam-bridge-install
plan: 07
subsystem: steam-bridge
tags: [shim-coverage, interface-versions, golden-loader, gate-tags, generated-tables, ports]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 gamelib-steambridge crate, BridgeCtx and the moved verdict twin; 95-05 the coverage, walk and originals goldens and treeSpec.ts; 95-06 the place, verdict and launch_exe goldens
provides:
  - gamelib_steambridge::coverage (evaluate_shim_coverage(_with), find/classify unservable, extract_steam_api_names, find_runner_unserved_exports, export_set_version, uncovered, is_scan_verdict_now_covered, resolve_required_interface_versions, select_interface_version_pool, family_of_interface_version, BARE_ACCESSOR_FAMILY, CORE_STARTUP_FAMILIES)
  - gamelib_steambridge::shim_tables, the one Rust home of the generated tables, now with SHIM86_NULL_OBJECT_VERSIONS
  - the crate's strict golden loader and scripted ports (tests/common/mod.rs), golden_loader.rs, golden_coverage.rs, gate_tags.rs
  - ports PeScans (prod InProcessScans) and the cm member of BridgeCtx, wired at boot
  - the win64-no-shim route answer fixed (todo 2026-12-05 closed)
affects: [95-08, 95-09, 95-10, 95-11, 95-12]

actuals:
  tokens: 33000
  tasks: 3
  commits: 3
plan_head_before: ec392ad0b3bb0f9ac3330719a38dca2836652df0
plan_head_after: e11cf7087ae2e1634fb722b0a6e19ab631ef26b8

tech-stack:
  added: []
  patterns:
    - "A golden object member order is read from the recording's own text (a serde Visitor into an ordered pair list): serde_json::Value sorts members here (preserve_order must stay off), and the order of requiredInterfaceVersions decides the order of a coverage answer"
    - "A table dump the oracle recorded in TS declaration order is compared as a sorted set; the Rust tables are sorted"
    - "A step's result is compared as a Value; an op the replay does not know panics rather than skipping, so a recorded step can never be skipped"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/coverage.rs
    - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_loader.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs (moved from gamelib-steamlaunch, regenerated)
    - src-tauri/crates/gamelib-steambridge/src/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json
    - src-tauri/src/steambridge_dispatch.rs
    - meta/gen_vtables.ts
    - meta/__tests__/gen_vtables.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/shimTablesRustParity.test.ts

key-decisions:
  - "Task 1's tracer ran the loader over the real coverage family end to end and it matched all 25 cases (including the export-set version 53858936e3f3, so the sha256 composition is byte-equal to the TS); the tracer gate passed (automated verify only), so expansion went on"
  - "coverage.rs takes ScanArch (the verdict twin's enum) rather than a string, and required interface versions as an ordered Vec<(family, version)>: a JS object keeps insertion order and the missing list follows it"
  - "The generated table file moved with git mv, and the generator regenerated it with one new const (SHIM86_NULL_OBJECT_VERSIONS); the committed-equals-generated test and a fifth parity pin hold it"
  - "Row 5 only filters (win64-no-shim); rows 6 and 7 still carry the whole stored miss list as the TS did, because the plan and the todo name row 5 alone"
  - "gate_tags.rs reads VOCABULARY from the GATE_TAGS literal of steamBridgeOracle/harness.ts at test time (no copy); the per-item floor is left to 95.3"

requirements-completed: [STM-03]

duration: ~70 min (estimated, no start timestamp was taken)
completed: 2026-12-08
---

# Phase 95 Plan 07: Coverage, the moved shim tables, the golden loader and the scan and PICS ports Summary

**Shim coverage and interface-version resolution run in Rust from one generated table source in the bridge crate and match all 25 coverage goldens (sha256 export-set version included); the route reads coverage from there and its win64-no-shim answer now lists only symbols the shim lacks; the crate has its strict golden loader, scripted ports and a six-family gate-tag test; and BridgeCtx carries the in-process PE scans and the install crate's CM port, wired at boot.**

## Accomplishments

- **Coverage in Rust (Task 1, the tracer).** `evaluate_shim_coverage_with` keeps the TS order (symbols the arch does not export, then unserved versions, then the version problems verbatim) and both null-object fallbacks: x64 through runtime lookup and not for a bare-accessor family, x86 only for a version in `SHIM86_NULL_OBJECT_VERSIONS`. `find_unservable_interface_versions` / `classify_unservable_interface_versions` (core-startup families and a NULL answer block, the rest are non-core), `extract_steam_api_names` (greedy, non-overlapping, bytes as Latin-1), `find_runner_unserved_exports` (an empty original set keeps nothing), `export_set_version` (sha256 over the same payload, first 12 hex), `uncovered` and `is_scan_verdict_now_covered`, `family_of_interface_version` (the macro shape never falls through to CamelCase), `select_interface_version_pool` and `resolve_required_interface_versions` (pool order, ambiguous sorted).
- **One table source.** `shim_tables.rs` moved from `gamelib-steamlaunch` to `gamelib-steambridge` (`git mv`); `meta/gen_vtables.ts` writes it there and emits `SHIM86_NULL_OBJECT_VERSIONS`; `shimTablesRustParity.test.ts` reads the new path and pins the fifth const both directions. `route.rs` imports `is_scan_verdict_now_covered` and `uncovered` from `gamelib_steambridge::coverage`; steamlaunch no longer has a `shim_tables` module.
- **The loader.** `tests/common/mod.rs` copies the steaminstall loader's model and makes it strict: an unknown member at the case, `seed`, step, `files`, `rust`, `spawns`, `emits`, `bus` or MANIFEST level fails the load, as does a missing required member, a case in the wrong family directory and a wrong-shaped list; `tree` is the one added optional step member. `Scripted` implements `BridgeStore` (an in-memory `steam_metadata`), `PeScans` and `InstallCm` over one ordered queue, and `finish` fails on a missing, extra or mismatched call. `golden_loader.rs` plants a case for each failure; `golden_coverage.rs` replays the 25 cases and fails on an op it does not know.
- **The win64 todo (Task 2).** Row 5 filters the stored miss list through `uncovered` for the scanned arch; `route--row5-x64-scan-miss-carries-symbols` replays as a documented delta (`route/deltas.json`, quick id `95-07`), derived from the recording by passing its list through `uncovered` and asserting the recording holds both a covered and an uncovered symbol. The todo moved to `completed/` with a resolution note.
- **Ports and gate tags (Task 3).** `PeScans` (five methods answering the `scan_*` JSON) with `InProcessScans` over `gamelib_scan::dispatch` (no rustInvoke hop; a non-UTF-8 path answers a fixed word), `BridgeCtx { scans, cm }`, and `steambridge_dispatch` wiring `InProcessScans` and `ServicesInstallCm` at boot with nothing opened at build. `gate_tags.rs`: FAMILIES must equal the family directories, each needs a MANIFEST.json, every tag must be in the `GATE_TAGS` read from the oracle harness; prints `gate tag <tag>: <n>` (none 262, verified-reinstall 3, ceg-dead-end 1, the rest 0) and carries planted guards.

## Task Commits

1. Task 1 (tracer): coverage, moved tables, loader, golden_coverage: `54b3c457b`
2. Task 2: win64-no-shim answer lists only uncovered symbols: `a4c41d11d`
3. Task 3: scan and PICS ports, boot wiring, gate tags: `e11cf7087`

## Verification

- `cargo test -p gamelib-steambridge -p gamelib-steamlaunch`: all pass (golden coverage compared 25 floor 25; steambridge lib 27, loader 15, gate_tags 8, coverage 7); `cargo test --bin gamelib-shell steambridge`: 7 pass.
- `cargo clippy -p gamelib-steambridge -p gamelib-steamlaunch --all-targets -- -D warnings` and `cargo fmt ... --check`: clean. (The shell bin has a pre-existing clippy `dead_code` on `observe_live_url` and a pre-existing fmt diff in `ipc_contract.rs`; neither is touched.)
- `jest gen_vtables.test.ts shimTablesRustParity.test.ts` (406 tests), `steamBridgeFixtureRedaction` and `steamBridgeInstallPortComplete`: pass. `pnpm codecheck`, `npx prettier --check` over the three TS files, `pnpm planning-gates` (12/12): pass.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] BridgeCtx constructors in two unit-test modules and the shell test**
- **Found during:** Task 3
- **Issue:** Adding `scans` and `cm` to `BridgeCtx` broke the three constructors in `ops.rs` tests, `launch_exe.rs` tests and `steambridge_dispatch.rs` tests, none in the plan's file list for this task.
- **Fix:** each test ctx now carries `InProcessScans` and `ServicesInstallCm` (production ports, never called by those tests).
- **Files modified:** `src-tauri/crates/gamelib-steambridge/src/ops.rs`, `src-tauri/crates/gamelib-steambridge/src/launch_exe.rs`, `src-tauri/src/steambridge_dispatch.rs`
- **Commit:** `e11cf7087`

**2. [Rule 1 - Bug] The loader lost object member order**
- **Found during:** Task 1 (the first golden_coverage run)
- **Issue:** `serde_json::Value` sorts object members here (`preserve_order` must stay off, `gamelib-store/Cargo.toml`), but `requiredInterfaceVersions` order decides the order of `missingSymbols` and of the classify lists; two goldens failed on it.
- **Fix:** `Case` keeps the recorded text (`Case.text`), and the coverage replay reads the input and the result `required` order from it through a serde `Visitor`; a planted pair of reversed inputs proves the order is honoured. The coverage API takes ordered `Vec<(String, String)>`.
- **Files modified:** `tests/common/mod.rs`, `tests/golden_coverage.rs`
- **Commit:** `54b3c457b`

**3. [Rule 3 - Blocking] The PeScans trait and BridgeCtx fields landed in Task 3, not Task 1**
- **Issue:** the plan puts the Scripted `PeScans` impl in Task 1's loader but the trait in Task 3. I kept the plan's task split: Task 1's `Scripted` implements `BridgeStore` and `InstallCm`, and Task 3 adds the `PeScans` trait, the impl, `build_ctx` and the `gamelib-scan` dependency.
- **Commit:** `e11cf7087`

### Flagged assumption (spec-less)

The STM-03 edge-coverage row is unclassified and unresolved (PROHIB_ABSENT spec-less fallback). This plan's explicit edges are the coverage goldens' refusal cases: a bare accessor refused the null object, an unknown version on x86, and an x86 miss of an x64-only symbol never clearing. It is not claimed as a verified edge.

## Notes for later plans

- Build a context in a test with `common::build_ctx(&scripted, &home)`; the built shim paths are `<HOME>/built/steam_api{,64}.dll`. Seed the `.bridge` record through `seed.stores.steam_metadata`; read a write back with `Scripted::metadata_entry`.
- `Case.text` is the recorded text; use it (not `Case.value`) when an object member order matters. A step's `tree` is `Step::tree()`; the seeded tree spec is `Case::seed_tree()` (building it, `treeSpec.ts` in Rust, is the walk plan's job).
- `coverage::uncovered(arch, missing)` is the one "still missing" filter; rows 6 and 7 of the route still carry the whole stored list, as the TS did, if a later plan wants them filtered too.
- `ops.rs`'s argument-bound doc comment still says zod `.length` counts UTF-16 units (95-06's finding); the app id bound is digits-only in practice so it is harmless, and I left the comment alone.

## Known Stubs

None.

## Threat Flags

None. The scans are `gamelib-scan` called in process (file reads only); `ServicesInstallCm` is wired but no op in this crate calls a logon, so T-95-18 holds by construction. The generator test, the five-pin parity test and the loader's strictness cover T-95-17 and T-95-19; no new package was added (`sha2 0.10` was already locked, `gamelib-scan` is in-repo), so T-95-SC holds.

## Self-Check: PASSED

- FOUND: coverage.rs, shim_tables.rs (steambridge), tests/common/mod.rs, golden_loader.rs, golden_coverage.rs, gate_tags.rs; steamlaunch `src/shim_tables.rs` absent
- FOUND commits: 54b3c457b, a4c41d11d, e11cf7087
