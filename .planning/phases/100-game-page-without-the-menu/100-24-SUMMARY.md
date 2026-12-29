---
phase: 100-game-page-without-the-menu
plan: 24
subsystem: cloud-saves
tags: [rust, gog, legendary, cloud-saves, golden-deltas, react]

requires:
  - phase: 100-game-page-without-the-menu
    provides: reportRowActionFailure (GamePage/actions/rowAction.ts)
provides:
  - "getDefaultSavePath rejects for GOG when the remote config could not be read, and for Epic when the legendary run failed and stored no path"
  - "RemoteConfigUnread; get_save_sync_location answers Result<Option<Json>, RemoteConfigUnread>"
  - "Both SyncSaves sections handle a rejected lookup without writing over a set folder"
affects: [cloud-saves, settings, WR-14]

actuals:
  tokens: 12126
  tasks: 2
  commits: 2
plan_head_before: e2bd47f6c62553fc954f830f506c909db3262259
plan_head_after: 707d1efe93eaa09aa8117d74caf8d9bd71a0103e
commits: 2

tech-stack:
  added: []
  patterns:
    - "A lookup answers empty only when it found out there is nothing; 'could not find out' is the op's fixed failure word"

key-files:
  created:
    - src/frontend/screens/Settings/sections/SyncSaves/__tests__/failedLookup.test.tsx
  modified:
    - src-tauri/crates/gamelib-gog/src/library/gamesdb.rs
    - src-tauri/crates/gamelib-gog/src/library/refresh.rs
    - src-tauri/crates/gamelib-gog/src/library/install_info.rs
    - src-tauri/crates/gamelib-gog/src/saves/save_path.rs
    - src-tauri/crates/gamelib-gog/tests/golden_saves.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/saves/deltas.json
    - src-tauri/crates/gamelib-legendary/src/game/save_path.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json
    - src/frontend/screens/Settings/sections/SyncSaves/gog.tsx
    - src/frontend/screens/Settings/sections/SyncSaves/legendary.tsx

key-decisions:
  - "A library refresh and an install-info read still treat an unread remote config as no locations"
  - "A stored Epic save path is the answer whatever the run's exit was; the run's error only matters when nothing is stored"
  - "legendary.tsx uses an attempt counter plus the last served attempt, so ending a Retry never starts a second lookup"

requirements-completed: [D-03, D-12, D-18]

coverage:
  - id: D1
    description: "An unreachable GOG, or a remote config that is not JSON, is a failed saves-folder lookup"
    requirement: D-18
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-gog (golden_saves: path--darwin--remote-config-failure, a_remote_config_body_that_is_not_json_is_an_error)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A legendary run that fails and stores no path is a failed lookup"
    requirement: D-18
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-legendary (golden_flows_other: a-failing-sync-run-answers-an-empty-path)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Settings, Cloud Saves Sync stops searching on a failed lookup, offers the folder field and writes nothing over a set folder"
    requirement: D-12
    verification:
      - kind: unit
        ref: "src/frontend/screens/Settings/sections/SyncSaves/__tests__/failedLookup.test.tsx (7 tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The same behaviour in the running app with GOG unreachable or a failing legendary run"
    requirement: D-12
    verification: []
    human_judgment: true
    rationale: "No app was started; only crate and component tests ran"

duration: 11min
completed: 2026-12-29
status: complete
---

# Phase 100 Plan 24: A failed saves-folder lookup is an error Summary

**`getDefaultSavePath` now rejects when GOG's remote config cannot be read or legendary's run fails with no stored path, and ⚙ → Cloud Saves Sync handles that without touching a folder already set.**

## Performance

- **Duration:** about 11 min
- **Started:** 2026-12-29T03:28:01Z
- **Completed:** 2026-12-29T03:39Z
- **Tasks:** 2
- **Files:** 12 (11 modified, 1 new)

## Task Commits

1. **Task 1: unreachable GOG is an error, crate to settings** - `b1bd5d8213` (fix)
2. **Task 2: failed legendary run is an error, crate to settings** - `707d1efe93` (fix)

## Failing runs recorded before the fix

Task 1:

- `golden_saves`: 3 failed, 8 passed. The 500 case: `path--darwin--remote-config-failure: result: got [], recorded null`. The not-JSON case `a_remote_config_body_that_is_not_json_is_an_error` also failed.
- `failedLookup.test.tsx`: 3 failed, 1 passed. The GOG cases still showed "Trying to detect the correct save folder". Retry-then-reject: expected 0 writes, received 1 (the list being emptied). The Retry that finds a folder passed, as the plan expected.

Task 2:

- `golden_flows_other`: 1 failed, 23 passed: `flows--defaultsavepath--a-failing-sync-run-answers-an-empty-path: getDefaultSavePath(): a failed run answered ""`.
- `failedLookup.test.tsx`: the 3 Epic cases failed (searching text still on screen, no folder field), the 4 GOG cases passed.

## Verification

- `cargo test -p gamelib-gog`: 594 passed, 0 failed. `golden_library` and `golden_install` unchanged and green.
- `cargo test -p gamelib-legendary`: 457 passed, 0 failed. `idle_bound.rs` unchanged.
- `cargo test -p gamelib-shell save_path`: 8 passed.
- `cargo fmt --check` on both crates, and `cargo clippy -p gamelib-gog -p gamelib-legendary --all-targets`: clean, 0 warnings.
- `failedLookup.test.tsx`: 7 passed. i18n gates and `installTabSource`: 99 passed, 1 skipped.
- `pnpm codecheck`, `pnpm lint` (production and tests PASS), `pnpm jest-mock-ceiling` (582 calls, unchanged), scoped `prettier --check`: pass. The two `deltas.json` files are prettier-ignored.
- Fixtures changed against `e2bd47f6c6`: the two `deltas.json` files only.
- The full jest suite was not run here.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] One Epic Retry ran two lookups when nothing was set**

- **Found during:** Task 2
- **Issue:** Ending the retry state (`setRetry(false)`) re-ran the effect, which looks again when `savesPath` is empty. With the new catch, a failed Retry would have run legendary twice. The same already happened at HEAD for a Retry that answered `''`.
- **Fix:** `legendary.tsx` uses an attempt counter and remembers the last attempt served, so there is no retry state to end.
- **Files modified:** `legendary.tsx`, `failedLookup.test.tsx` (one extra case: one call per Retry)
- **Committed in:** `707d1efe93`

**Total deviations:** 1 auto-fixed.

## Issues Encountered

- The first attempt at the Task 2 commit failed on an `index.lock` in this worktree's git dir. The lock was gone moments later with no git process holding it, and the retry succeeded. Nothing was removed by hand.
- A fresh worktree needed `pnpm download-helper-binaries` and `pnpm exec vite build` before the shell tests would compile.
- `graphify update` was skipped: this worktree has no `graphify-out/`.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

The backend half of WR-14 is in place. The Cloud saves and Auto-sync rows' handling of the rejection belongs to plan 100-22 (`cloudSync.ts`), which this plan did not touch.

## Self-Check: PASSED

- `failedLookup.test.tsx` exists and is tracked.
- `b1bd5d8213` and `707d1efe93` are ancestors of HEAD.
