---
phase: 93-download-manager
fixed_at: 2026-12-17T00:00:00Z
review_path: .planning/phases/93-download-manager/93-REVIEW.md
iteration: 1
findings_in_scope: 10
fixed: 10
skipped: 0
status: all_fixed
---

# Phase 93: Code Review Fix Report

**Fixed at:** 2026-12-17
**Source review:** `.planning/phases/93-download-manager/93-REVIEW.md`
**Iteration:** 1

**Summary:**
- Findings in scope: 10 (CR-01..CR-04, WR-01..WR-06; Info findings excluded)
- Fixed: 10
- Skipped: 0

## Fixed Issues

### CR-01: "Update now" in the pre-launch prompt never queues the update; the game launches on the old build

**Status:** fixed
**Files modified:** `src-tauri/src/downloads_launch_gate.rs`, `src-tauri/src/downloads_dispatch.rs`
**Commit:** 58178f41ac
**Applied fix:** The launch gate passes the update element to the enqueue arm in the shape it takes. The regression test
goes through `downloads_dispatch::enqueue_in`.

### CR-02: "Delete Files" targets whatever `current` is when the command arrives, including a game that just finished installing

**Status:** fixed: requires human verification
**Files modified:** the actor, its command and tests, `downloads_dispatch.rs`, the native channel contract and its
generated files, `src/frontend/helpers/library.ts` and its test
**Commit:** e0d931f790
**Applied fix:** A cancel names its app and runner. An element that is no longer queued is left alone, a queued element
that is not running is removed with nothing deleted, and a settled run stops being `current` before it is recorded.

### CR-03: "Delete Files" on a cancelled update recursively deletes a folder inside the installed game

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/downloads_host.rs`, `src/frontend/helpers/library.ts`, the two Download Manager callers,
frontend tests
**Commit:** 6739d8a223
**Applied fix:** The host deletes nothing unless the cancelled element is positively an install, ahead of both the Steam
and the non-Steam branch (fails closed on a missing or unknown kind). The stop dialog for an update offers no Delete Files.

### CR-04: An enqueue before the startup resume starts a persisted Steam download unattended (93-18)

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/crates/gamelib-downloads/src/actor.rs`, regression tests,
`tests/fixtures/golden/queue/deltas.json`
**Commit:** 632063bd1f
**Applied fix:** The actor remembers which elements were persisted at boot and does not start one of them before the
startup resume or an explicit Resume. `quirk_enqueue_in_startup_window` is recorded as a changed delta.

### WR-01: A Pause that lands while a Steam head is being checked is overridden

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/crates/gamelib-downloads/src/actor.rs`, regression tests and fakes
**Commit:** debe142b57
**Applied fix:** A user or offline pause sets a hold that the answer to the head check respects, both when the head is not
installed and after an installed head is dropped.

### WR-02: After a watchdog trip, the old run keeps aborting any retry of the same game

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/src/downloads_runners.rs`, `src-tauri/src/downloads_steam.rs`
**Commit:** 88f42a3345
**Applied fix:** Unanswered runs are tracked per app. A cancelled run re-sends its abort only while it is its app's newest
run, for the store ops and for Steam. It takes the signalling up again once the later run is over.

**Note:** This stops the abort only. A tripped run that never unwinds still holds whatever abort-id claim its store op
took, so a retry of the same game can still be refused as already running until it does.

### WR-03: A queue removal deletes the persisted queue before it writes the new one

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-downloads/src/store.rs`
**Commit:** d0302a245e
**Applied fix:** The removal is one atomic `set`. The store's write observer still reports the delete and then the set,
both after the write, so no golden changed. Tests cover the single write and a failed write leaving the old queue.

### WR-04: A run that finishes `Done` while the queue is paused is neither recorded nor removed

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/crates/gamelib-downloads/src/actor.rs`, regression tests
**Commit:** 84f762bc54
**Applied fix:** A `Done` under a pause is announced as finished, recorded and removed, and nothing further is started. A
user pause is persisted on the new head; with nothing left queued the queue goes idle.

### WR-05: Queue removal matches on app name only, while queue identity is app name plus runner

**Status:** fixed: requires human verification
**Files modified:** `src-tauri/crates/gamelib-downloads/src/actor.rs`, regression tests, `tests/golden_queue.rs`,
`tests/fixtures/golden/queue/deltas.json`
**Commit:** e66e33283f
**Applied fix:** `settled`, `cancel` (including its DLC entries) and `head_checked` remove by app name and runner. When
only another store's element holds the name, nothing is removed and no status is sent. `removeFromDMQueue` stays name-only.
`cancel_removes_install_dlcs` is recorded as a new delta.

**Note:** Only queue removal was changed. The actor's run-generation table and the store abort registry are still keyed by
app name.

### WR-06: Queue notifications stay in the boot-time language until relaunch (93-17)

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-downloads/src/ports.rs`, `actor.rs`, `notify.rs`, `run.rs`, test fakes,
`src-tauri/src/downloads_dispatch.rs`
**Commit:** 4507dd100e
**Applied fix:** `DownloadsCtx` holds a catalogue source that reads the profile language at each use and reloads only when
the language has changed.

## Verification

All checks ran in the isolated worktree `GameLib-wt-93-fix` (branch `wt/93-fix`), with its own cargo target directory and
with main's gitignored runtime binaries copied in for the shell build.

- `cargo test -p gamelib-downloads`: all passing.
- `cargo test --bins -p gamelib-shell`: 1723 passed, 4 failed. The four are the ones already red on main, recorded in
  `.planning/todos/pending/2026-12-17-three-shell-test-reds-left-by-97-3.md`.
- `npx jest src/backend src/common meta` and `pnpm codecheck`: codecheck clean; jest 15623 passed, 1 failed in the full run,
  `helperIntegration.test.ts` "58 WR-02: a full table evicts ...", which passes 67/67 run alone (the load flake IN-03
  describes; no file it covers was changed).
- No live run of the app was made. The fixes marked "requires human verification" are state or logic changes covered by
  unit tests only.

---

_Fixed: 2026-12-17_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
