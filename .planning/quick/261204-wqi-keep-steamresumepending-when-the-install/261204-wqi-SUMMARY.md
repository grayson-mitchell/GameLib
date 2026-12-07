---
phase: quick-261204-wqi
plan: 01
subsystem: steam-library
status: complete
tags: [steam, gamelib-steamlib, reconcile, resume-marker, golden-delta]
requires: []
provides:
  - "The install-state diff's resumable clear: install {steamResumePending: true} over an incomplete native manifest"
  - "ReconcileFs::read_source / SourceRead (one manifest pass yields installed + incomplete appIds)"
  - "groups::write_cleared_resumable"
  - "golden delta reconcile-clear-keeps-the-resume-marker, derived from the frozen recording"
affects:
  - src-tauri/crates/gamelib-steamlib (reconcile diff, groups)
tech-stack:
  added: []
  patterns:
    - "A trait method with a default body (read_source wraps installed) so no test double changes"
    - "A golden update over frozen recordings: derive the expectation in the replay, assert exactly which cases move"
key-files:
  created:
    - .planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json
  deleted:
    - .planning/todos/pending/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
decisions:
  - "The diff's clear of an installed entry whose native manifest exists but is not fully installed writes install {steamResumePending: true}; install {} otherwise (D-01)"
  - "'A manifest exists' means a native not-fully-installed manifest only; bottle/bridge-only manifests still clear to install {} (the marker's evidence is the native scan)"
  - "Golden update via derivation from the frozen recording; only reconcile--crash-mid-update-incomplete moves (D-02)"
metrics:
  duration: "~18 min"
  completed: 2026-12-04
actuals:
  tokens: 13650
  tasks: 3
  commits: 4
plan_head_before: b4a046be894cbc2ccca6cbb58de8e0cedc0c6c4c
plan_head_after: 9cab6c55aeaae6b812a6bd484e854eed8e0b3734
---

# Quick 261204-wqi Plan 01: Keep steamResumePending when the install-state diff clears an interrupted update Summary

The Steam install-state diff now writes `is_installed: false, install: {steamResumePending: true}` when it clears an
installed entry whose native manifest exists but is not fully installed (StateFlags 1026 after a kill mid-update), so
the resume offer the boot surface has just announced keeps its Resume Install button; recorded as the golden delta
`reconcile-clear-keeps-the-resume-marker`, derived from the frozen recording.

## Commits

| Task | Commit      | Message |
| ---- | ----------- | ------- |
| 1 (RED)   | `f674bc1cb` | test(quick-261204-wqi): expect the diff's clear to keep the resume marker over an incomplete manifest (RED) |
| 1 (GREEN) | `04c683ecf` | fix(quick-261204-wqi): the install-state diff keeps the resume marker over an incomplete native manifest |
| 2         | `90d74a633` | test(quick-261204-wqi): golden update reconcile-clear-keeps-the-resume-marker, derived from the frozen recording |
| 3         | `9cab6c55a` | docs(quick-261204-wqi): close the interrupted-update resume marker todo |

## What was built

- **reconcile.rs:** `SourceRead { installed, incomplete }` and `ReconcileFs::read_source` with a default body that
  wraps `installed` (empty `incomplete`), so `ScriptedFs`, `Disk`, `ScriptedStates` and `ScriptedRoots` are unchanged
  and the uncommitted `boot_bounds.rs` was not touched. `SteampollFs::read_source` carries the loop `installed` had,
  putting a record with StateFlags and no bit 4 into `incomplete` (a record without StateFlags is in neither set);
  `installed` delegates to it. `Maps.native_incomplete` holds the native read's set; `read_maps` calls `read_source`
  through the same `run_bounded`, in the same order. The `NotInstalled` arm keeps its already-not-installed early
  return, then picks `write_cleared_resumable` for a key in `native_incomplete`, else `write_cleared`. No new task,
  timer, spawn, read or log line.
- **groups.rs:** `write_cleared_resumable` (fresh `install` holding only `steamResumePending: true`, `insert_js` so keys
  keep their place). The 2,000-round property test has a new arm `install_clear_resumable`; the comment now names both
  exceptions. Module doc amended.
- **lib.rs:** the D-10 install and resume bullets name the second clear form and the one install-group write of the
  marker.
- **golden_reconcile.rs:** the tracer `a_cleared_entry_with_an_incomplete_native_manifest_keeps_its_resume_marker`
  (four arms over real manifests: native 1026 keeps the marker in memory, in its one push and on disk; no manifest and
  bottle-only 1026 clear to `{}`; already-not-installed 4000 is untouched with no push). `CLEAR_KEEPS_MARKER_CASES`,
  `reconcile_replay::derive_step`, `Expect.library`, `Replayed.derived`; the replay asserts the derived set equals
  `CLEAR_KEEPS_MARKER_CASES`; the boot composition uses the derived focus step; the deltas test checks both
  case-naming reasons.
- **deltas.json:** new `reconcile-clear-keeps-the-resume-marker` (1,747 chars; names only
  `reconcile--crash-mid-update-incomplete`); `surface-persists-the-marker` and `boot-runs-install-diff` amended.

## Tests

| Binary | Baseline (b4a046be8) | Task 1 window (04c683ecf) | Final (90d74a633) |
| ------ | -------------------- | ------------------------- | ----------------- |
| lib (unittests) | 40 ok | groups filter: 5 ok | 40 ok |
| boot_bounds | 7 ok | - | 7 ok |
| dispatch | 20 ok | - | 20 ok |
| field_groups | 5 ok | - | 5 ok |
| golden_mac_arch | 10 ok | - | 10 ok |
| golden_persist | 1 ok | - | 1 ok |
| golden_poll_events | 11 ok | - | 11 ok |
| golden_reconcile | 7 ok | 6 ok, 2 failed (expected) | 8 ok |
| golden_refresh_apply | 3 ok | - | 3 ok |
| golden_resume | 5 ok | - | 5 ok |
| golden_session | 3 ok | - | 3 ok |
| golden_updates | 3 ok | - | 3 ok |
| golden_write_sites | 6 ok | - | 6 ok |
| mirror | 11 ok | - | 11 ok |
| persist_window | 15 ok | - | 15 ok |
| read_only | 2 ok | - | 2 ok |
| resume_marker | 15 ok | - | 15 ok |
| run_ledger | 12 ok | - | 12 ok |
| **Total** | **176 passed, 0 failed** | | **177 passed, 0 failed** |

The baseline was taken with the uncommitted `boot_bounds.rs` in the tree; it was green before and after, so nothing
needed attributing to it.

- **RED evidence (`f674bc1cb`):** the tracer failed at entry 1000: `left: Some(Obj(Obj({})))`,
  `right: Some(Obj(Obj({"steamResumePending": Bool(true)})))`.
- **Expected red window after `04c683ecf`:** exactly `golden_reconcile_replays_every_recorded_case`
  (`reconcile--crash-mid-update-incomplete: step 1: pushes, statuses and notifications in order`) and
  `boot_is_the_surface_then_the_diff_the_goldens_compose` (`reconcile--crash-mid-update-incomplete: boot leaves what
  the focus after the TS boot left`). No other test was red. Task 2 closed both.
- **Final:** `golden reconcile: compared 21 floor 21`; `cargo +1.99.1 clippy -p gamelib-steamlib --lib --test
  golden_reconcile -- -D warnings` clean; `rustfmt --check --edition 2021` clean over lib.rs (covers reconcile.rs and
  groups.rs) and golden_reconcile.rs; the fixture diff against `b4a046be8` lists only `deltas.json`;
  `npx prettier --file-info` on deltas.json reports `"ignored": true`; `pnpm -s planning-gates` 12/12 passed.

## Moved-case set and the init-sequence correction

The derivation moves exactly one case, `reconcile--crash-mid-update-incomplete` (step 1 and its composed boot), and the
replay asserts that. As the plan predicted, `reconcile--init-sequence` did not move, contrary to the todo's Fix
paragraph: its third game (3000) is already `is_installed: false` with the surface's marker at both steps, so the
diff's "only a flip changes anything" guard never reaches it; the entry its focus step flips (2000) has no manifest and
stays `install: {}`.

## Deviations from Plan

None in substance. One mechanical addition: the `maps()` helper in reconcile.rs's unit-test module builds a `Maps`
literal and needed `native_incomplete: HashSet::new()` to compile (inside the planned file, same commit `04c683ecf`).
The lib.rs install bullet also now lists "the reconcile diff" among the install-group writers, which it already was
(it called `write_cleared` directly) but the bullet did not say.

## Observations (no action taken)

- `src/backend/safety/knownInstalls.ts`' in-progress fallback reads a `steamResumePending` entry's `install_path`.
  Neither the old clear (`{}`) nor the new one (`{steamResumePending: true}`) carries one, so this change does not
  alter what that guard sees; an interrupted update's folder was not in the known-installs list before either. Noted in
  the todo's Resolution; not logged as a defect.

## Known Stubs

None.

## Threat Flags

None. No new surface beyond the threat model: the incomplete set comes out of the existing bounded scan (T-02), and no
log line was added (T-03).

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steamlib/src/reconcile.rs (contains `native_incomplete`, `read_source`)
- FOUND: src-tauri/crates/gamelib-steamlib/src/groups.rs (contains `write_cleared_resumable`)
- FOUND: src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs (contains `CLEAR_KEEPS_MARKER_CASES`)
- FOUND: deltas.json (contains `reconcile-clear-keeps-the-resume-marker`)
- FOUND: .planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md (Resolution heading); pending/ copy gone
- FOUND commits: f674bc1cb, 04c683ecf, 90d74a633, 9cab6c55a
