---
phase: quick-261207-hqh
plan: 01
subsystem: frontend/game-page
tags: [amazon, nile, game-page, library-refetch, GAP-17]
status: complete
requirements: [QUICK-261207-hqh]
key-files:
  modified:
    - src/frontend/screens/Game/GamePage/index.tsx
  created:
    - src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
    - .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md
decisions:
  - "Test mounts the real GamePage default export and covers all four store libraries, so the next store added cannot be missed the way Amazon was"
actuals:
  tokens: 6500
  tasks: 3
  commits: 1
plan_head_before: d0c3b9733f87bea75bd45b44c73984373fd32524
plan_head_after: c0ceb999654d19782fb5d0ffa922b87e7edf7261
completed: 2026-12-07
---

# Quick 261207-hqh: Amazon game page refetches on Amazon library change

`GamePageContent` now subscribes with `useAmazonAccount()` and lists `amazon.library` in both the `updateGameInfo` and `updateConfig` effect dependency arrays, so an open Amazon (`nile`) game page refetches `getGameInfo` when the post-install library refresh lands and flips from Install to Play.

## Tasks

1. Test (red proof): `gamePageLibraryRefetch.test.tsx` mounts the real `GamePage` with a `nile` game and a four-row table (legendary/epicLibrary, gog/gogLibrary, nile/amazonLibrary, steam/steamLibrary). On the unfixed source: 1 failed (the `nile` row), 4 passed.
2. Fix: import and call `useAmazonAccount()`, add `amazon.library` to both dependency arrays, extend the GAP-17 comment with the Amazon reason. After: new test 5 passed, `gamePageGate.test.tsx` passed (20 tests across the two suites), prettier clean on both paths.
3. Todo closed: moved (plain `mv`, untracked) to `.planning/todos/completed/` with `status: CLOSED`, `closed`, `closed_by` and a `## Resolution 2026-12-07` section.

Tasks 1 and 2 were committed together as `c0ceb9996`. The todo move is uncommitted, for the orchestrator's docs commit.

## Deviations from Plan

None. Plan executed as written. One cosmetic note: the first line of the GAP-17 comment now runs past 80 columns (prettier does not reflow comments).

## Owed

- Live check on Windows: install an Amazon game with its page open and watch it flip from Install to Play.
- Still open (not done, out of scope): refresh the library before the `done` status is sent.

## Known Stubs

None.

## Self-Check: PASSED

- c0ceb9996 exists on main; both source paths present.
- Completed todo present, pending copy gone, sibling pending todo untouched.
- Unrelated modifications (`boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`) left unstaged.
