---
phase: 95-steam-bridge-install
plan: 16
subsystem: steam-bridge
tags: [rust, gamelib-steambridge, shim-placement, atomic-write, symlink-containment, concurrency]
status: complete
gap_closure: true
gap_ids: [G-95-1]

requires:
  - phase: 95-steam-bridge-install
    provides: place.rs / originals.rs ports (95-08, 95-10) and the originals and place goldens
provides:
  - write_file_atomically: the one write path of the crate (exclusive same-directory temp, sync, rename)
  - parent_is_within_bottle: real-path containment of a write's parent via gamelib_scan::contain::contained_real
  - a backup that refuses to be clobbered by a smaller or incomplete-PE target
  - backup and restore that refuse a symlinked target themselves (BackupRefusal::TargetIsSymlink)
  - a per-bottle placement lock held across place_inner and the DRM stamp
  - a withhold that probes every target before it restores any
affects: [95-17, 95-18]

actuals:
  tokens: 13900
  tasks: 3
  commits: 6
commits: 6
plan_head_before: 2e638526eeb2597b47546230a446daea0c6796e0
plan_head_after: eca5e77ab3fd2988502c0ed7d3cc336133f5913b

tech-stack:
  added: []
  patterns:
    - "every file write in gamelib-steambridge goes through write_file_atomically; fs::copy is gone from src"
    - "a write's parent is resolved through links in process (contained_real) and not through the PeScans port"
    - "a golden delta whose expectation is derived from the seed (originals/deltas.json), never typed"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/originals/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/originals.rs
    - src-tauri/crates/gamelib-steambridge/src/place.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_originals.rs

key-decisions:
  - "parent_is_within_bottle calls gamelib_scan::contain::contained_real in process, not ctx.scans.contained_real: every PeScans call is held to the TS recording by golden_place's Recorded port and the recorder's TS is deleted, so an extra port call would fail all 83 place replays; InProcessScans calls the same function"
  - "An existing non-shim .gamelib-orig is kept when the target is identical, smaller, or not a complete PE. Trade-off recorded: a genuine Steam update that ships a smaller steam_api leaves the older original as the backup, chosen over losing the only original"
  - "The placement lock has no timeout: a placement is bounded (walks capped at 512 PEs), so a waiter waits at most one placement; 95-18 adds the shutdown check after the lock is taken"
  - "A mid-batch I/O failure in withhold pass 2 can still leave a partial restore; documented on the function"

requirements-completed: [STM-03]

coverage:
  - id: D1
    description: "CR-01: the shim copy, the .gamelib-orig backup and the restore are atomic; a truncated shim prefix at the target never replaces the backup"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "gamelib-steambridge place::tests::a_truncated_shim_target_never_replaces_the_backup"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge originals::tests::write_file_atomically_leaves_the_target_untouched_on_a_failed_copy"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge originals::tests::write_file_atomically_never_writes_through_a_stale_temp_symlink"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge originals::tests::an_existing_backup_is_kept_unless_the_target_is_a_complete_pe_at_least_as_large"
        status: pass
    human_judgment: false
  - id: D2
    description: "CR-01: two placements of one title never interleave; two titles run side by side"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "gamelib-steambridge place::tests::two_placements_of_one_title_never_interleave"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge place::tests::placements_of_two_titles_run_side_by_side"
        status: pass
    human_judgment: false
  - id: D3
    description: "CR-02: no write lands outside the bottle through a directory or leaf symlink (imported, runtime-loaded, backup, restore)"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "gamelib-steambridge place::tests::a_directory_symlink_exe_parent_outside_the_bottle_is_refused"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge place::tests::a_runtime_loaded_dll_under_a_directory_symlink_out_of_the_bottle_is_refused"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge originals::tests::a_symlinked_target_is_refused_by_backup_and_restore_themselves"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge originals::tests::a_directory_link_out_of_the_bottle_is_refused_by_backup_and_restore"
        status: pass
    human_judgment: false
  - id: D4
    description: "WR-05: withhold probes every target before restoring any; one failing probe restores nothing"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "gamelib-steambridge place::tests::a_withhold_that_cannot_restore_every_target_restores_none"
        status: pass
      - kind: unit
        ref: "gamelib-steambridge place::tests::a_withhold_with_a_symlinked_second_target_restores_none"
        status: pass
    human_judgment: false
  - id: D5
    description: "Goldens: place replays 83/83 unchanged; originals replays 36 with the one documented delta, derived from the seed"
    requirement: STM-03
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test golden_place --test golden_originals"
        status: pass
    human_judgment: false
---

# Phase 95 Plan 16: Atomic writes, real-path containment and the placement lock Summary

Closes gap G-95-1 (review CR-01, CR-02, WR-05): every write in `gamelib-steambridge` is now a same-directory
exclusive temp renamed into place, a write's parent is resolved through links and must sit inside the bottle,
an existing original backup is never clobbered by a truncated target, placements of one bottle are serialised,
and a withhold restores all of its targets or none.

## Accomplishments

- **Atomic writes (CR-01).** `originals::write_file_atomically` creates `<dst>.gamelib-tmp` with `create_new`
  (a stale entry there, a link included, is removed first, never its referent), copies, `sync_all`s and renames.
  On any error the temp is removed and the target is untouched. The four `fs::copy` calls (two in originals.rs,
  two in place.rs) are gone.
- **A backup that cannot be clobbered (CR-01).** `is_plausible_pe_file` checks `MZ`, `e_lfanew`, `PE\0\0`, the
  section table and every section's raw data against the file length. `backup_original_before_overwrite`
  keeps an existing regular non-shim backup when the target is byte-identical, smaller, or not a complete PE,
  and re-runs the shim check just before the write.
- **Real-path containment (CR-02).** `parent_is_within_bottle` (in-process `contained_real`) runs before the
  imported-branch write, in the runtime-loaded copy loop, and inside backup, restore and withhold.
  `backup_original_before_overwrite` and `restore_original_if_backed_up` refuse a symlinked target themselves
  (`BackupRefusal::TargetIsSymlink`, `Error: target is a symbolic link`). `probe_original_backup` is unchanged.
- **Per-bottle placement lock (CR-01, concurrent route).** `PlacementLock` (a `HashSet<PathBuf>` plus a
  `Condvar` behind a `OnceLock`, poison-tolerant) is taken after the guards and held to the end of the DRM stamp.
- **All-or-nothing withhold (WR-05).** Pass 1 probes every target (leaf symlink, real parent, restorable
  backup); pass 2 restores.
- **Golden delta.** `originals/deltas.json` documents the one changed case,
  `originals--backup-existing-differing-backup-overwritten`. The replay derives the `.gamelib-orig` row's size
  and sha1 from `seed.config.tree`; a test proves only that row changes and that `deltas.json` names exactly
  `DELTAS`. Floor stays 36.

## TDD record

Each task was committed as a RED test commit then a GREEN feature commit (6 commits). Rust `#[test]` modules
live in the source file, so the RED commit carries tests that compile against the pre-change code and fail on
their planned assertion:

| Task | RED commit | RED failure (the planned assertion) | GREEN commit |
|------|-----------|-------------------------------------|--------------|
| 1 | f34bb569f | backup held `MZ ` (the truncated prefix) instead of the PE; the exe under a directory link was placed (`Placed`, not `Error`) | 6a8e4324d |
| 2 | 755907d50 | first target was restored before the second failed (two variants); runtime-loaded refusal text was the backup refusal, not `Runtime-loaded dll path is outside the bridge bottle` | 7f129760d |
| 3 | 69542be8c | the second placement scanned while the first was parked (entries 2, expected 1) | eca5e77ab |

The originals.rs unit tests need the new functions to compile, so they landed in the Task 1 GREEN commit (not
RED-first). The `gsd_run check tdd-red-evidence` classifier does not parse `cargo test` output; the semantic
assessment was done by reading the failing assertion of each target test. The plan is `type: execute`, so the
plan-level TDD gate is not enforced.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] Withhold also refuses a parent that resolves outside the bottle in pass 1**
- Found during: Task 2. Already in the plan text for pass 1; recorded here because `restore_original_if_backed_up`
  now also refuses a bad parent itself, so a restore that reaches pass 2 is double-guarded.

**2. [Plan wording] `ctx.scans.contained_real` not used**
- The plan itself names this as the deviation (UAT text suggests the port); `parent_is_within_bottle` calls
  `gamelib_scan::contain::contained_real` directly. Reason in the key-decisions above and the doc comment.

**3. [Test shape] The runtime-loaded test's RED asserts the error text**
- After Task 1, the backup's own parent check already blocked the outside write on the runtime-loaded branch
  (with the backup-refusal text). Task 2's RED therefore failed on the planned text, not on a write; the write
  was already refused by Task 1's work. No code change needed beyond the plan.

**Total deviations:** 0 behavioural; 2 notes. **Impact:** none on scope. WR-02, WR-04 and IN-01..03 left open as planned.

## Verification

- `cargo test -p gamelib-steambridge`: all green (80 lib tests; golden_place "compared 83 floor 83"; golden_originals 36 plus the delta tests).
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-steambridge --check`: clean.
- `fs::copy(` in `gamelib-steambridge/src` outside comments: 0.
- Rust has no prettier parser and `originals/deltas.json` is prettier-ignored (`--file-info`: `ignored: true`), so no prettier check applies.

## Known Stubs

None.

## Threat Flags

None. T-95-43..46 are mitigated by the tests named above; no new endpoint, auth path or trust-boundary file access.

## Self-Check: PASSED

- FOUND: originals/deltas.json, originals.rs, place.rs, golden_originals.rs
- FOUND commits: f34bb569f, 6a8e4324d, 755907d50, 7f129760d, 69542be8c, eca5e77ab
