---
phase: quick-261203-chy
plan: 01
subsystem: steam-library (gamelib-steamlib, Rust owner)
tags: [steam, persistence, resume-marker, enrichment, shutdown, golden-deltas]
requires: []
provides:
  - resume click, boot surface and enrichment reach steam_library.json on the coalescing schedule
  - boot clears a resume marker that nothing on disk backs (ResumeOp::ClearUnbacked)
  - a coalesced change after the shutdown token writes itself before its op returns
key-files:
  modified:
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/refresh.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/persist.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/tests/ (common, boot_bounds, field_groups, golden_reconcile, golden_resume, golden_refresh_apply, golden_write_sites, persist_window)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/{reconcile,enrichment}/deltas.json
  created:
    - src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume/deltas.json
    - .planning/todos/completed/2026-11-28-steam-resume-clear-pending-push-without-persist.md
    - .planning/todos/completed/2026-11-28-steam-init-resume-surface-push-without-persist.md
    - .planning/todos/completed/2026-11-28-steam-enrichment-push-without-library-persist.md
decisions:
  - Boot clears an unbacked marker before anything persists one (Task 1 lands first)
  - ReconcileFs::downloading answers an Option; None (unreadable library list) clears nothing
  - Coalesced change after the shutdown token writes in after_op, no new lock
metrics:
  completed: 2026-12-03
status: complete
commits: 10
plan_head_before: 567f9ef320a16fabb8e9ab7119d8435b04898216
plan_head_after: 103571be041a47665cdfd9dcc58d059620e01d73
actuals:
  tasks: 3
  commits: 10
---

# Phase quick-261203-chy Plan 01: the three push-without-persist todos Summary

The resume click, the boot resume surface and the store enrichment now reach `steam_library.json` on the coalescing
schedule, a boot clears a resume marker that nothing on disk backs, and a coalesced change that arrives after the
shutdown token writes itself before its op returns. Rust only; no TypeScript changed.

## Commits

| Step | Commit | Message |
| --- | --- | --- |
| T1 RED | 551daae42 | test: pin a resume marker that nothing on disk backs (RED) |
| T1 GREEN | 63bdd4725 | fix: clear a resume marker at boot when nothing on disk backs it |
| T2 harness | ff3681f47 | test: run the reconcile golden replays on Windows too |
| T2 RED | 67e7b6f30 | test: expect the resume clear and the boot surface on disk (RED) |
| T2 GREEN | e26851b22 | fix: write the resume clear and the boot surface to steam_library |
| T3 late change RED | b33d52f6b | test: pin a library change that arrives after the shutdown token (RED) |
| T3 late change GREEN | 6ef537a13 | fix: write a library change that arrives after the coalescer ended |
| T3 enrichment RED | 011ee4994 | test: expect an enriched entry on disk, within a write bound (RED) |
| T3 enrichment GREEN | 788c2aca6 | fix: write an enriched entry to steam_library on the coalescing schedule |
| T3 todos | 103571be0 | docs: close the three push-without-persist todos |

All scoped `quick-261203-chy`, all ending with the `Co-Authored-By: Claude Opus 5.5` line. Nothing pushed.

## What changed

- **Task 1.** `ReconcileFs::downloading` answers `Option<Vec<String>>`; `None` is a scan that was not answered
  (`SteampollFs` answers it for a `libraryfolders.vdf` it cannot read, via the strict `steam_libraries`). New
  `ResumeOp::ClearUnbacked` (coalesced, boot pass only, no wire form), with its predicate `marker_is_unbacked` in one
  `pub(crate)` function and re-checked inside the edit under the owner's lock. `resume_surface` ends with
  `clear_unbacked_markers`, only when every step ran and the scan was answered; it announces nothing and logs one line
  per app (id and fixed text). Named delta `boot-clears-an-unbacked-resume-marker`.
- **Task 2.** `ClearPending` and `Surface` moved from `Skip` to `Coalesced`. The reconcile golden replays now run on
  Windows (7 tests, 21 cases compared) through `recorded_str` / `live_str` / `sha_recorded` in `tests/common`. The expected
  library bytes of a step are built from the recording by `library_text_after` (the recorded file with `games`
  replaced, after asserting the recorded file renders to its recorded digest). Named deltas: `surface-persists-the-marker`
  (three reconcile cases: `crash-mid-install-incomplete`, `crash-mid-update-incomplete`, `init-sequence`) and the new
  `golden/resume/deltas.json` (`resume--init-surface-acf-scan-only`, `resume--interrupted-clear-pushes-without-persist`).
  `resume--init-surface-scan-unavailable` stays byte-identical.
- **Task 3.** `Owner::after_op` writes before returning when the class is `Coalesced` and the shutdown token is
  cancelled. `apply_enrichment` is `Coalesced`. `golden_refresh_apply` keeps two named lists (entry differs: 2; owner
  writes: 4) and asserts together they are exactly the keys of `golden/enrichment/deltas.json`. Docs in `persist.rs`,
  `refresh.rs` and `lib.rs` say that no op of the owner pushes without persisting any more.

## RED lines (each failed for the planned reason before its fix)

Task 1 (`resume_marker.rs`):

- `an_unbacked_marker_on_a_not_installed_entry_is_cleared_in_memory_and_on_disk`: "assertion `left == right` failed:
  the marker is cleared in memory  left: Some(Bool(true))  right: Some(Bool(false))"
- `an_unbacked_marker_on_an_installed_entry_is_cleared_and_nothing_else_moves`: "assertion `left == right` failed
  left: Some(Bool(true))  right: Some(Bool(false))"

The controls (scan lists the app, breadcrumb keys, half-written breadcrumb, in-flight, scan not answered, finished
outside) and the three real-reader tests were green before and after, as planned. The second-boot assertion is also
green at HEAD (it pins that the cleared state is stable once cleared).

Task 2:

- `golden_reconcile_replays_every_recorded_case`: "reconcile--crash-mid-install-incomplete: step 0: bytes of
  steam_library  left: 8522378666864439...  right: a852a4ccf850239a..." (left is the recorded bytes the owner still wrote,
  right the expected bytes built from the recording).
- `golden_resume_init_cases_replay_through_the_boot_surface`: "resume--init-surface-acf-scan-only: bytes of steam_library
  left: 124d66c0...  right: 86f5afa4..."
- `golden_resume_replays_the_op_cases_entry_pushes_and_bytes`: "resume--interrupted-clear-pushes-without-persist: step 0:
  bytes of steam_library  left: 9bf7d58d...  right: b21f3912..."
- `a_surfaced_marker_is_in_the_file_and_is_cleared_there_when_its_install_is_gone`: "the surfaced marker is in the file
  once the window closed  left: None  right: Some(Bool(true))"
- `the_resume_click_clear_is_in_the_file_after_the_window`: "the clear the renderer was pushed is in the file  left:
  Some(Bool(true))  right: Some(Bool(false))"
- `a_boot_that_surfaces_three_apps_makes_one_library_write`: "one write for the whole pass  left: 0  right: 1"

Task 3:

- `a_coalesced_change_after_the_shutdown_token_is_written_before_its_op_returns`: "the change is on disk when the op
  returns"
- `a_full_enrichment_pass_makes_a_bounded_number_of_library_writes`: "0 library writes for a 40900 ms pass (at most 21)"
- `games_more_than_a_window_apart_are_one_write_each`: "the ceiling is one write per enriched game  left: 0  right: 10"
- `an_enrichment_after_the_shutdown_token_is_written_before_its_op_returns`: "the enriched entry is on disk when
  the op returns"
- `an_enrichment_followed_at_once_by_the_exit_flush_lands_within_the_drain_budget`: "a restart serves the enriched
  title  left: Some("Test Game 1000")  right: Some("Enriched On Quit")"
- `golden_enrichment_replays_every_recorded_case`: "enrichment--delisted: an enriched entry waits for a write, and
  nothing else does  left: false  right: true"

## Verification

Run on Windows, `src-tauri`:

- `cargo test -p gamelib-steamlib --no-fail-fast`: 155 passed, 0 failed across 19 test binaries (`golden_reconcile` runs
  7 tests and prints `golden reconcile: compared 21 floor 21`; `resume_marker` 15; `persist_window` 15).
- `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-steamlib --check`:
  clean. `cargo check -p gamelib-steamsvc`: clean.
- Under `tests/fixtures`, only the three `deltas.json` files differ from `4c9fe3388` (no recorded case, no `MANIFEST.json`).
- `pnpm exec jest src/backend/__tests__/steamLibPortComplete.test.ts`: 62 passed. `pnpm -s planning-gates`: 12/12.
- The 409-game pass (100 ms apart, paused time) made 20 library writes in 41 s (ceiling 21); 10 games 1 s apart made
  exactly 10.
- Task 1 is `type="tracer"`: its verify (the six test binaries and `cargo fmt --check`) was re-run green before Task 2
  started and again at the end; nothing was expanded on a red foundation.

## The two blocked enrichment todos

`2026-11-29-steam-enrichment-creates-an-entry-for-an-absent-app` and
`2026-11-29-steam-enrichment-reverts-install-moved-during-fetch` were already closed (`cef5a597d`), and the files were left
alone. The goldens now prove both on the bytes on disk: `enrichment--absent-entry` keeps the recorded digest (nothing
written, no entry created) and `enrichment--install-moved-during-fetch` writes a file whose entry holds the LIVE install
group.

## Deviations from Plan

**1. [Rule 1 - minor] The 409-game pass measured 20 writes, the plan 21.** The ceiling (21) and the `refresh.rs` doc
("20 to 21 library writes in 41 s") are unchanged in substance; the test pins at most 21.

**2. [Tooling] Two clippy fixes landed in the GREEN commit of Task 3, not in the RED commits that introduced the test
code.** `std::slice::from_ref` in three `resume_marker.rs` calls and a needless `as u64` in `persist_window.rs`. Test
semantics unchanged; the RED commits were not clippy-clean on their own.

**3. [Tooling] Line endings.** An early scripted edit left four files CRLF in the working copy; they were normalised back
to LF before the first commit (the repo is `eol=lf`), so no commit carries an EOL change. `boot_bounds.rs` and
`golden_write_sites.rs` show as modified in `git status` only through a stale stat entry (`git diff` is empty).

No Rule 4 stops. No product decision was needed.

## Known Stubs

None.

## Owed, not run

- Nothing here was run in the live app: no real interrupted install, no window reload or restart on a Mac, no real quit
  during an enrichment pass. The exit drain itself is unchanged and has its own tests in
  `src-tauri/src/steamlib_dispatch.rs`, which were not run here.
- The shell crate was not built; `gamelib-steamsvc` was checked, and nothing outside `gamelib-steamlib` implements
  `ReconcileFs` or matches on `ResumeOp`.
- Limits left as they were: a partial install removed outside GameLib while GameLib runs keeps its marker until the next
  boot; a library drive that is not mounted at boot reads as "no manifest", so its marker is cleared and set again at
  the first boot with the drive; finding WR-07 of `89-REVIEW.md` stays open.
- `graphify update .` was started at the end and was still running when this was written (its output is gitignored;
  nothing was staged from it).

## Self-Check: PASSED

- Files: `tests/resume_marker.rs`, `tests/fixtures/golden/resume/deltas.json`, the three completed todos and the three
  deleted pending todos exist/are gone as stated.
- Commits: all ten hashes above are in `git log 567f9ef32..HEAD`.
