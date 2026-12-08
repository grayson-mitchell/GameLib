---
phase: 95-steam-bridge-install
plan: 08
subsystem: steam-bridge
tags: [walks, containment, originals, golden-replay, tree-manifest, sha1]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-03 gamelib_scan::managed and interface_versions readers; 95-05 the walk and originals goldens and treeSpec.ts; 95-07 the strict golden loader, Scripted ports, PeScans and the shim tables
provides:
  - gamelib_steambridge::walk (is_contained_within, lexical_resolve, resolve_walk_root, find_runtime_loaded_steam_api_dlls, find_unreal_layout, find_steam_api_importer_pes, read_file_effective_arch, scan_managed_steam_api, served_families_for, partition_managed_imports, WalkWarning)
  - gamelib_steambridge::originals (ORIGINAL_BACKUP_SUFFIX, is_gamelib_shim_bytes, is_gamelib_shim_file, backup_path_for, backup_original_before_overwrite, probe_original_backup, restore_original_if_backed_up, collect_original_fingerprints, backup_fingerprint_changed, is_byte_identical, read_versions_or_empty)
  - tests/common/tree.rs, the shared game-tree seeding (declarative treeSpec plus Rust ports of the two synthetic PE builders), tree manifests and the created/removed file diff
  - golden_walk.rs (36 cases) and golden_originals.rs (36 cases)
affects: [95-09, 95-10, 95-11, 95-12]

actuals:
  tokens: 25200
  tasks: 2
  commits: 2
plan_head_before: ad538af309aab954d8e9fe917572655d231d3f1a
plan_head_after: 4be47c8021cd09957f1475ae172d2dd28ce77d0a

tech-stack:
  added: [sha1 0.11 (already locked via gamelib-depot; a first dependency of this crate)]
  patterns:
    - "Containment is lexical resolve-and-relative compared segment by segment; a symlink inside the bottle reads as contained and the walks, not containment, refuse to follow it"
    - "A walk reads a folder in name order, so results and the scripted scan order never depend on the filesystem's own order"
    - "A cap warning is returned as data (WalkWarning): message() is the TS text (names a path, for goldens), reason() the fixed word a log line may carry"
    - "Files are streamed (shim-marker search with chunk overlap, sha1, byte identity), never held whole"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/walk.rs
    - src-tauri/crates/gamelib-steambridge/src/originals.rs
    - src-tauri/crates/gamelib-steambridge/tests/common/tree.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_walk.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_originals.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs

key-decisions:
  - "walk.rs uses a lexical resolve (not canonicalize): the goldens record that a symlink inside the bottle reads as contained, and the plan's 'canonical resolve' would have refused it; the walks skip links by entry type and an lstat re-check"
  - "Directories are walked in name order, and the importer replay's scripted scan queue is in that order too (the recorded order is name order); no recorded quirk of the TypeScript was reproduced, so no deltas.json was written for walk or originals"
  - "BackupRefusal, OriginalProbe and RestoreOutcome are enums; the TS 'Error: ...' strings and errno words live in the golden test's mapping, never in the library"
  - "The Rust drops the TS appId parameter from the originals fns: diagnostics name a reason only (T-28-04), so nothing used it"
  - "backup_original_before_overwrite also requires the target (not only its backup path) inside the bottle: stricter than the TS on a target spelled with a trailing .., identical on every golden"

requirements-completed: []

duration: ~55 min (estimated, no start timestamp was taken)
completed: 2026-12-08
---

# Phase 95 Plan 08: The import walks and the original-file rules in Rust Summary

**`bridgeScan.ts` and `shimOriginals.ts` run in Rust as `gamelib_steambridge::walk` and `::originals` and reproduce every recorded walk (36) and originals (36) golden, hostile paths and the shim-bytes backup refusal included.**

## Accomplishments

- **The walks (Task 1, the tracer).** `walk.rs` ports containment, the walk root, the runtime-loaded `steam_api(64).dll` walk (depth 4, exact names, `.gamelib-orig` never a candidate, symlinks skipped by entry type and `lstat`, extra roots de-duplicated by resolved path), the Unreal layout (real folders by `lstat` at every segment, contained, at most 8 Shipping exes), the importer-PE walk through `ctx.scans.steam_api_imports` (priority paths first and outside the 512-file cap, one cap warning), the Mono managed scan over `gamelib_scan::managed` and `interface_versions` (256-assembly cap), the AnyCPU-aware arch read, and the per-arch family partition over the shim tables (Pitfall 9). The replay passed on its first full run; I proved it can fail by setting the depth to 5 (the importer and runtime cases failed, naming the scan that differed) and restoring it.
- **The originals (Task 2).** `originals.rs` ports the `.gamelib-orig` backup (a symlink or folder at the backup path refused, a path outside the bottle refused, an unreadable target refused, an existing regular backup overwritten as recorded), streamed size-plus-sha1 fingerprints (the shim's restorable backup, never a shim-bytes one), the changed check, streamed byte identity, the restorable probe and the restore (backup kept). Mutating the probe to ignore shim bytes failed exactly the four shim-bytes goldens; restored.
- **Shared tree seeding.** `tests/common/tree.rs` rebuilds a case's `seed.config.tree` (text, base64, symlink, dir, template, import PE, managed PE with a UTF-16 tail) from the golden alone, with Rust ports of `buildImportPe` and `buildManagedPe`, and recomputes each step's tree manifest (sha1 for `steam_api*.dll` and `*.gamelib-orig`) and its `files.created`/`files.removed`. 95-10's place replay reuses it.
- **Platform scope.** `walk.rs`, `originals.rs` and `tree.rs` compile and carry unit tests on all three legs; the two golden replays are `#![cfg(unix)]` (the recordings are darwin, `/`-separated, and seed symlinks), as `golden_uninstall.rs` in gamelib-steaminstall already is.

## Task Commits

1. Task 1 (tracer): walks, tree seeding, golden_walk: `2077d5d65`
2. Task 2: original-file rules, golden_originals: `4be47c802`

## Verification

- `cargo test -p gamelib-steambridge`: all pass (lib 37, loader 15, coverage 7, gate_tags 8, golden_walk 5 with `golden walk: compared 36 floor 36`, golden_originals 5 with `golden originals: compared 36 floor 36`).
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` and `cargo fmt -p gamelib-steambridge --check`: clean.
- Acceptance: `pub fn is_contained_within` present; no `to_string_lossy|to_str ... .starts_with` text-prefix containment in `walk.rs` (0); `pub fn backup_original_before_overwrite` present; `sha1 = "0.11"` in the crate manifest.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `originals.rs`, `sha1` and `tests/common/tree.rs` landed in Task 1, not Task 2 or the plan's file list**
- **Found during:** Task 1
- **Issue:** the runtime-loaded walk needs the shim-bytes test (`isShimBytes` in the TS) and the tracer's tree manifest needs sha1; the plan files them under Task 2 and names no tree-seeding file (the plan's read_first said 95-07's loader had "tree seeding"; it has only `Case::seed_tree()`).
- **Fix:** Task 1 adds the marker test and backup suffix to `originals.rs` (Task 2 completes it), the `sha1 = "0.11"` dependency (already in the lock via gamelib-depot; `Cargo.lock` gains only the edge), and `tests/common/tree.rs`.
- **Files modified:** `src/originals.rs`, `Cargo.toml`, `Cargo.lock`, `tests/common/mod.rs`, `tests/common/tree.rs`
- **Commit:** `2077d5d65`

**2. [Rule 2 - Missing critical functionality] The shim-marker test and the fingerprints stream instead of reading whole files**
- **Found during:** Task 1 and 2
- **Issue:** the TS reads a whole `steam_api.dll` into memory to test it; a hostile huge file under that name would be read whole (T-95-21).
- **Fix:** `is_gamelib_shim_file` searches in 64 KiB chunks with the marker-length overlap (a unit test splits a marker across a chunk boundary); fingerprints and byte identity stream too.
- **Commit:** `2077d5d65`, `4be47c802`

**3. [Rule 2 - Missing critical functionality] The managed-cap warning names a path**
- **Found during:** Task 1
- **Issue:** the TS warning text carries the `Managed` folder path; the crate's rule is that a log line never carries a path (T-28-04).
- **Fix:** warnings are returned as `WalkWarning`; `message()` is the TS text for the recording, `reason()` a fixed word for a log.
- **Commit:** `2077d5d65`

### Flagged assumption (spec-less)

The STM-03 edge-coverage row is unclassified and unresolved (PROHIB_ABSENT spec-less fallback). This plan's explicit edges are the walk family's hostile-path cases (sibling-name prefix, `..`, a symlink out, the 512-file cap) replayed in Rust and named in `golden_walk.rs`; they are not claimed as a verified edge. `requirements-completed` is left empty and STM-03 is not marked (no `REQUIREMENTS.md` in this worktree).

## Notes for later plans

- `tests/common/tree.rs`: `SeededTree::seed(case, &home)` builds the bottle, the game tree and the file baseline; `check_step(&home, step, at, &mut problems)` compares the step's `tree` and `files` diff; `tree_manifest`, `list_files`, `build_tree`, `seed_bridge_bottle` and the two PE builders are public for 95-10.
- `find_steam_api_importer_pes` takes `&BridgeCtx` and a `&mut dyn FnMut(WalkWarning)`; `scan_managed_steam_api` takes the same sink. A production sink should log `warning.reason()`, never `message()` for the managed cap.
- `served_families_for(arch)` returns the families as the tables spell them (mixed case); `partition_managed_imports` lowercases the served side itself.
- `collect_original_fingerprints` returns `Option<BTreeMap<String, verdict::Fingerprint>>` (size is the verdict's `f64`); the golden test casts to an integer to compare with the recording.
- `backup_original_before_overwrite` overwrites an existing regular backup whatever it holds (the recorded behaviour); only `probe_original_backup`/`restore_original_if_backed_up` refuse a shim-bytes backup.
- The walk replays record a result order the oracle sorted by path; the Rust walks in name order and the replay compares sorted, except the importer walk with priority paths, which is compared as recorded (Shipping exes first).

## Known Stubs

None.

## Threat Flags

None. The walks and originals only read (the one write is the `.gamelib-orig` copy and the restore copy, both contained in the bottle first); no new endpoint, auth path or schema.

## Self-Check: PASSED

- FOUND: walk.rs, originals.rs, tests/common/tree.rs, golden_walk.rs, golden_originals.rs
- FOUND commits: 2077d5d65, 4be47c802
