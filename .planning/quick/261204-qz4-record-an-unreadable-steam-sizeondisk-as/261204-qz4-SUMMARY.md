---
phase: quick-261204-qz4
plan: 01
subsystem: steam-library
status: complete
tags: [steam, rust, gamelib-steamlib, gamelib-steamsvc, gamelib-steamcm, goldens, sizeondisk]
requires: []
provides:
  - "one rule for an unreadable Steam SizeOnDisk (D-01): install_size absent, never 0 B, at every Rust reader"
  - "a Refresh no longer fails on one manifest whose SizeOnDisk is not a number"
affects:
  - src-tauri/crates/gamelib-steamlib (install_object, so every owner install write)
  - src-tauri/crates/gamelib-steamsvc (Refresh inputs)
  - src-tauri/crates/gamelib-steamcm (Refresh assembler)
tech-stack:
  added: []
  patterns:
    - "golden delta derived from the recording with a key removed, asserted non-vacuous first"
key-files:
  created:
    - .planning/todos/completed/2026-11-29-steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes.md
    - .planning/todos/completed/2026-11-29-steam-refresh-install-state-aborts-on-a-non-numeric-size.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json
    - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
    - src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
    - src-tauri/crates/gamelib-steamcm/src/refresh/assemble.rs
    - src/backend/storeManagers/steam/library/uninstallPolling.ts
decisions:
  - "D-01: an empty, non-numeric, non-finite or negative SizeOnDisk (after trimming whitespace and U+FEFF) leaves install_size absent; a real 0 is 0 B; install state still moves (D-08)"
  - "The sibling refreshInstallState todo is closed (user decision via the coordinator), not left pending with a note"
metrics:
  duration: "about 16 min (2026-12-04T06:42:45Z to 06:58:24Z)"
  completed: 2026-12-04
estimate:
  tokens: 110000
  tasks: 3
actuals:
  tokens: 16800   # chars/4 over the realized diff ce0dcd908..8a57c15c7 (67231 chars)
  tasks: 3
  commits: 4
plan_head_before: ce0dcd90816e1c42ebc98432f0d9f3a5dd77abb4
plan_head_after: 8a57c15c7802cf5d73f658204dca9f7f59309861
---

# Phase quick-261204-qz4 Plan 01: Record an unreadable Steam SizeOnDisk as absent Summary

An empty or non-numeric Steam `SizeOnDisk` now leaves `install_size` absent (never `0 B`) at all four Rust readers.
Those are `install_object` (install poll, uninstall survivor on both the event and the tick, `Owner::reconcile`, the
dispatch install ops) and the Refresh inputs builder with its assembler, which no longer fails the whole Refresh.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | `4782b0f09` | test(quick-261204-qz4): an unreadable SizeOnDisk must leave no install_size at the three owner sites |
| 1 GREEN | `74a5a8b80` | feat(quick-261204-qz4): withhold an unreadable Steam SizeOnDisk instead of recording 0 B |
| 2 | `5c50a3daf` | fix(quick-261204-qz4): a Refresh withholds an unreadable SizeOnDisk instead of failing |
| 3 | `8a57c15c7` | docs(quick-261204-qz4): close the unreadable SizeOnDisk todo, one rule at every Rust reader |

Each commit was checked with `git show --name-only`, and each holds only this task's paths. No commit touched
`tests/boot_bounds.rs`, the SteamLogin `.tsx` test, the untracked `.planning/` dirs or `gamelib-launch`.

## Step 0 baselines and after values

| Crate | Before (Step 0) | After |
| ----- | --------------- | ----- |
| gamelib-steamlib (whole crate, no-fail-fast; includes the user's uncommitted boot_bounds.rs) | 175 passed, 0 failed; `compared 62 floor 62` | 176 passed, 0 failed; `compared 62 floor 62` |
| gamelib-steamsvc (no-fail-fast) | 173 passed, 0 failed | 173 passed, 0 failed |
| gamelib-steamcm --lib | 306 passed, 3 ignored | 307 passed, 3 ignored |
| clippy warnings, gamelib-steamlib --all-targets | 0 | 0 |
| clippy warnings, gamelib-steamsvc + gamelib-steamcm --all-targets | 0 | 0 |

Scoped `rustfmt --check --edition 2021` is clean over all nine `.rs` files touched. I ran rustfmt on them once to apply
its own wrapping, and both checks then passed. The baseline had no failures, so there was nothing to attribute to the
user's `boot_bounds.rs` edit.

## RED failure list (Task 1, step 7)

As planned: exactly three failures, all on install size, and both delta-documentation tests passed.

- `golden_poll_events_replay_through_the_state_sink`, at `poll_events--edge-02-...`, step 0: entry. The owner still
  wrote `install_size: "0 B"`.
- `golden_write_sites_uninstall_cases_replay_entry_pushes_notifications_and_bytes`, at the size case: the entry had
  `install_size: "0 B"` where none was expected.
- `an_unreadable_size_is_withheld_and_does_not_stop_the_pass`: `size("1000")` was `Some("0 B")`, expected `None`.

## Task 2 notes

- **golden_refresh:** it needed nothing beyond the injected variant. `InputsError::SizeOnDisk` became
  `InputsError::Allowlist`, with a one-line comment saying any `InputsError` stands in for the scripted scan
  rejection. Every refresh golden replays unchanged, including `INPUTS_FAIL_ONCE`, and no recording or comparison was
  touched.
- **Measured `filesize(0, true)`:** `"0 B"`. It is asserted as `native[&12].install_size.as_deref() == Some("0 B")` and
  as the serialized `installSize` of app 12.
- **Missing key:** `installed_entry` still reads a missing `SizeOnDisk` key as `"0"`, as before.

## Task 3: changed mid-run by the coordinator (user decision)

The plan said to append a `## Note` to the refresh todo and leave it pending. The coordinator relayed the user's
decision to **close** it instead. Both todos were `git mv`'d to `.planning/todos/completed/` with their frontmatter
byte-for-byte unchanged (diffed against `42166540f`), and each gained a `## Resolution (quick 261204-qz4, 2026-12-04)`.
The refresh todo's Resolution covers four points:

- The TS abort is gone: `refresh.ts` was deleted in `7fcd36862` (90-18), and `refreshInstallState` calls
  `steamlibReconcile`, a call introduced in `224b89398` (89-17), found with `git log -S`.
- The Rust copy of the throw is removed in `5c50a3daf`.
- One rule now holds at every site.
- The delta it named has been renamed.

Task 2 completed, so the coordinator's fallback (append the note instead) did not apply.

`pnpm -s planning-gates`: 12/12 passed. `npx prettier --check` on `uninstallPolling.ts` passed; its `--file-info` shows
`"ignored": false, "inferredParser": "typescript"`. The two todo paths are prettier-ignored, so I matched their
120-column wrap by hand, and every appended line is within 120. `git diff --quiet HEAD -- src/frontend src/common`
exits 0. `graphify update .` was started; its output is gitignored.

## Deviations from Plan

**1. [Coordinator instruction] Closed the sibling refresh todo instead of appending a note.** See Task 3 above. The
commit holds both renames, so `pending/…refresh…` shows in that commit as a rename (R051).

**2. [Rule 3 - Blocking, transient] Windows linker error on one re-run.** The post-format re-run of the steamsvc tests
hit `link.exe` exit code 1318 twice; the code was unchanged, and it looks like a transient file lock. The Task 2
commit had already been made at that point, after the earlier green run. Formatting was the only change since that
run. A full `cargo test -p gamelib-steamsvc --no-fail-fast` rerun on the committed tree then passed (173 passed, rc 0).

**3. Commit trailer.** The plan text says `Claude Opus 5.5`; per the orchestrator's constraints, every commit carries
`Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.

Otherwise the plan was executed as written.

## Known Stubs

None.

## Residuals (recorded in the closed todo, not fixed)

- A missing SizeOnDisk key is still read as `"0"` by all three ACF readers (gamelib-steampoll `acf_state.rs`, the
  reconcile installed map, the steamsvc builder).
- `bridge_installed` still writes `install_size: ''` before any ACF exists; the renderer treats `''` and absent alike.

## Self-Check: PASSED

- Files: both completed todos exist and both pending paths are gone; all 13 modified files are present.
- Commits found in `git log`: `4782b0f09`, `74a5a8b80`, `5c50a3daf`, `8a57c15c7`.
- Commit ledger: `git rev-list --count ce0dcd908..HEAD` = 4.
