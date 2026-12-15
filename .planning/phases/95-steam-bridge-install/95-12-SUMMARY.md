---
phase: 95-steam-bridge-install
plan: 12
subsystem: steam-bridge
tags: [census, steambridge-cli, cli-ops, fake-home, no-objdump, replay-fixtures, rust]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 gamelib-steambridge-cli (--list, verdict_parse), 95-03 the gamelib-scan interface-version and managed readers, 95-07 the coverage module and the in-process PeScans, 95-08 the walks and originals
provides:
  - "gamelib-steambridge-cli CLI_OPS: coverage_evaluate, effective_arch, importer_pes, interface_versions, managed_partition, managed_scan, runtime_dlls, runtime_lookup, shim_exports, unreal_layout, verdict_parse, walk_root"
  - "meta/gamelibSteambridgeCli.ts: resolveSteambridgeCliPath, assertSteambridgeCliPresent, parseCliResult, runSteambridgeCliSync (fresh createFakeHomeProfile per call) and a typed op contract"
  - "meta/bridgeCensus.ts over the CLIs: no import of importParse, interfaceVersions, shimCoverage, managedImports or the bridgeScan walks; no objdump"
  - "pnpm bridge-census builds scan-cli, steamfiles-cli and steambridge-cli first"
  - "the scanner port holds the census to the no-objdump rule (exemption retired)"
affects: [95-14, 95-15, 96, 97]

actuals:
  tokens: 21700
  tasks: 3
  commits: 3
plan_head_before: 8a0ac8553658991fac7d9bdb0675a0ab58111a7b
plan_head_after: ba8361cab8df97f62ac07f23769eb9fc581f4070

tech-stack:
  added: []
  patterns:
    - "A census-side classifier takes its coverage as an injectable dependency over a CLI runner (makeCoverageDeps(run)); unit tests replay answers recorded from the real CLI and a missing recording fails"
    - "A CLI op refuses any member it does not list and answers a bad argument as one fixed word; a walk cap comes back as its reason word, never the message that names a path"
    - "A walk that only needs the PE-scan port takes the port, not the whole bridge context, so a context-free front end can run it"

key-files:
  created:
    - meta/gamelibSteambridgeCli.ts
    - meta/__tests__/gamelibSteambridgeCli.test.ts
    - meta/__tests__/fixtures/steambridgeCliReplay.ts
    - meta/__tests__/fixtures/steambridgeCliRecordings.json
  modified:
    - src-tauri/crates/gamelib-steambridge-cli/src/main.rs
    - src-tauri/crates/gamelib-steambridge-cli/tests/cli.rs
    - src-tauri/crates/gamelib-steambridge-cli/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steambridge/src/walk.rs
    - src-tauri/crates/gamelib-steambridge/src/place.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_walk.rs
    - meta/bridgeCensus.ts
    - meta/__tests__/bridgeCensus.test.ts
    - src/backend/__tests__/scannerPortComplete.test.ts
    - package.json

key-decisions:
  - "find_steam_api_importer_pes takes `&dyn PeScans` instead of `&BridgeCtx`: the walk only ever used ctx.scans, and the CLI has no store or CM to build a context from. The two place.rs call sites and the golden pass `ctx.scans.as_ref()`"
  - "The classifier's coverage dependency is three CLI questions (coverage_evaluate, managed_partition, shim_exports), and the family partition is its own op rather than part of managed_scan: the classifier partitions under the ROW arch (the launch arch for a runtime-loaded title), which can differ from the arch the scan ran for"
  - "importer_pes, managed_scan and runtime_dlls take the arguments the Rust functions use ({root, excludePath, appId, priorityPaths?}, {bottleDir, exePath, arch}, {root, extraRoots?}); bottleDir is not passed where the walk does not read it, because every op refuses an unknown member"
  - "Persisted verdicts are read by Rust's strict shape (verdict_parse): a scan record that is not a whole verdict (no shimExportSetVersion or scannedAt) reads as never scanned. The app only ever persists whole verdicts, so this tightens the census to what launch itself reads"
  - "The census's steam_api import table is scan-cli's scan_steam_api_imports, which already merges the closure and the delay table, so readDelayImports and the objdump merge are deleted rather than ported"

patterns-established:
  - "Recorded-answer replay for a classifier whose dependency is a Rust CLI: GAMELIB_RECORD_CLI=1 re-records, a call with no recording throws"

requirements-completed: []

duration: 85 min
completed: 2026-12-08
---

# Phase 95 Plan 12: The census over the Rust bridge CLI Summary

**`pnpm bridge-census` now builds and runs on `gamelib-steambridge-cli` (with scan-cli and steamfiles-cli): the census reads interface versions, the walks, the effective arch, the managed scan, coverage and persisted verdicts through the CLI, spawns no objdump, and imports none of the TS bridge modules 95 deletes.**

## Accomplishments

- **CLI ops.** Twelve sorted ops in `gamelib-steambridge-cli`. Each takes one JSON object, refuses unknown members, answers a bad argument as `<op>:bad-args` on stderr (exit 2), reads no environment and logs nothing. A walk cap is answered as `importer-pe-cap` or `managed-cap`, never as `WalkWarning::message` (which names a path); a test asserts the root path is absent from the answer. `coverage_evaluate` selects the version pool, resolves the required versions and evaluates the shim coverage in one answer; `required` is a list of `[family, version]` pairs because the order decides a coverage answer. `tests/cli.rs` has 18 tests: every op on a tempdir fixture (shims, Unreal layout, il2cpp/mono/none, a 513-file importer cap, UTF-16 managed constants), the golden-recorded coverage case, and a refusal sweep that adds an unknown member, drops every member, and swaps each member for a number, per op.
- **Meta helper.** `meta/gamelibSteambridgeCli.ts` copies the scan-cli helper: `CARGO_TARGET_DIR` honoured, a presence assert that names `cargo build -p gamelib-steambridge-cli`, `runSteambridgeCliSync` under a fresh `createFakeHomeProfile()` disposed after the call. Its test replays every step of `coverage--eval-unserved-required-version` through the built binary and compares the recorded answer.
- **Census.** `classifyCensusTitle`'s coverage is `CensusCoverageDeps` (`coverageEvaluate`, `partitionManagedImports`, `x64ShimBuilt`), default `makeCoverageDeps(runSteambridgeCliSync)`. Classification and evidence rules are untouched, strict verified criterion included. The driver's walks, effective arch, managed scan, importer scan, interface-version reads, runtime-lookup test and persisted-verdict reads are CLI calls (`bridgeCli`: a transport failure is logged, counted in the footer's scan warnings and answered with a fallback, never read as evidence; a missing binary aborts up front). `runObjdump`, the objdump constant, `readDelayImports`, `scanImportsSync` and `scanDeps` are gone, as are `runCensus`/`main`'s async wrappers (nothing awaits any more).
- **Docblock.** The two-profile paragraph is rewritten: every spawn is a Rust CLI under its own fresh fake HOME with explicit paths; the census's read-only reads of the operator's real bottles, install trees, backups, logs and `steam_metadata.json` are the declared real-profile arm.
- **Tests.** The classifier tests run over answers recorded from the CLI (`fixtures/steambridgeCliReplay.ts` + `steambridgeCliRecordings.json`): no binary, and a question nobody recorded throws. 148 census cases pass. The persisted-verdict cases were rewritten for the strict Rust shape.
- **Scanner port.** The meta walk no longer skips the census; "keeps the census objdump arm" is replaced by a no-objdump check on the census source plus a planted case proving the needle fires and a comment does not.
- **Live smoke.** `pnpm bridge-census` built all three CLIs and ran read-only over the operator's real bottles: 38 titles, exit 0, no CLI failure on stderr, "Scan warnings: 1" (a walk cap, counted by reason word). No before/after diff against the old TS census output was taken, so row-for-row parity of the live table is not claimed; the 95.3 live-gate step (D-04) is where that table is read.

## Task Commits

1. **Task 1 (tracer): the CLI ops, the walk-port signature, the meta helper and its test** - `d42e84f01`
2. **Task 2: the census over the CLIs, no objdump** - `bfe2b0c9a`
3. **Task 3: bridge-census builds the CLI; scanner exemption retired** - `ba8361cab`

Tracer gate (auto/end-of-phase, automated-only verify): the full task-1 verify (cargo build, test, clippy `-D warnings`, fmt, jest incl. `fakeHomeIsolation`, codecheck, prettier) was green before the commit; tracer verified end-to-end, expanded.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `find_steam_api_importer_pes` took a whole `BridgeCtx`**
- **Found during:** Task 1
- **Issue:** the importer walk is the one op the CLI needs that was typed over `&BridgeCtx`; a context needs a store and an `InstallCm`, which a context-free CLI must not build.
- **Fix:** the first parameter is `&dyn PeScans` (it only ever read `ctx.scans`); `place.rs` (2 sites) and `golden_walk.rs` pass `ctx.scans.as_ref()`. All steambridge crate tests and goldens still pass.
- **Files modified:** `walk.rs`, `place.rs`, `tests/golden_walk.rs`
- **Commit:** `d42e84f01`

**2. [Rule 3 - Blocking] Three ops beyond the plan's list: `managed_partition`, `runtime_lookup`, `shim_exports`**
- **Found during:** Task 2
- **Issue:** the classifier partitions managed imports under the row arch, decides whether to read an exe's version strings with `usesRuntimeInterfaceLookup`, and needs the x64 and x86 export tables (`win64-no-shim`, the x86 modern-or-flat count). Each was a TS module the census must not import, and none fit inside the plan's op list. The plan's "managed_scan (with the family partition)" cannot carry the partition because the scan arch and the row arch differ for a runtime-loaded title.
- **Fix:** three small pure ops; `shim_exports` answers a count plus which of the asked symbols are exported, so no export table is shipped to a test fixture.
- **Commit:** `d42e84f01`

**3. [Rule 3 - Blocking] Argument shapes follow the Rust functions, not the plan prose**
- `importer_pes {root, excludePath, appId, priorityPaths?}` (the plan listed `bottleDir`, which the walk never reads and an op refusing unknown members cannot take; the exclude path and Unreal Shipping exes are what the walk needs), `managed_scan {bottleDir, exePath, arch}` (`exePath`, not `root`), `runtime_dlls {root, extraRoots?}` (no bottle; the Unreal Steamworks folder is `extraRoots`), `interface_versions {path, managed?}`, as the plan.
- **Commit:** `d42e84f01`

**4. [Rule 3 - Blocking] `gamelib-scan` added to the CLI's dependencies** for `interface_versions` with `managed` (`read_managed_interface_version_strings`). A path dependency already behind `gamelib-steambridge`; `Cargo.lock` gains the one edge, no new package.

**5. [Plan edge] Test infrastructure the plan did not name:** `fixtures/steambridgeCliReplay.ts` and `steambridgeCliRecordings.json` (1100 lines, prettier-formatted; two cases pass the full export-name list). This is the "answers recorded from the CLI" the plan asks for, made mechanical so a stale recording is a one-command re-record.

**6. [Plan wording vs behavior] Zero titles.** The plan calls zero titles a pass for the smoke; the census's own `assertCensusInputs` (Phase 82 D-05) fails on zero titles by design. It was not exercised: this machine has 38 real bottle titles, so the run was a full census and exited 0.

## Known Stubs

None.

## Issues Encountered

None blocking. Pre-existing failures named in the dispatch (the macOS `steamlaunch_dispatch` shell test, the `observe_live_url` clippy `dead_code`, the generated `ipc_contract.rs` fmt diff) were not touched and not run into.

## Threat Surface

No new endpoint or auth path. The CLI ops read the paths an argument names, write nothing and print no path (T-95-34, T-95-35); the classifier's evidence rules are unchanged (T-95-36).

The STM-03 edge-coverage row stays unclassified and unresolved, as the plan flagged; this plan's explicit edges are the CLI's bad-argument refusals and unreadable-path answers (`null`/empty), not a claimed verified edge.

## Self-Check: PASSED

- Files found: `meta/gamelibSteambridgeCli.ts`, `meta/__tests__/gamelibSteambridgeCli.test.ts`, `meta/__tests__/fixtures/steambridgeCliReplay.ts`, `meta/__tests__/fixtures/steambridgeCliRecordings.json`, the CLI `main.rs`.
- Commits found in HEAD: `d42e84f01`, `bfe2b0c9a`, `ba8361cab`.
- Acceptance: `grep -c '"coverage_evaluate"'` in the CLI main.rs >= 1; `createFakeHomeProfile` in the meta helper >= 1; non-comment imports of the five TS bridge modules in the census == 0; `runSteambridgeCliSync` in the census = 5 (>= 3); `steambridge-cli:build` in package.json = 2; the `bridgeCensus.ts'` skip entry in scannerPortComplete == 0.
