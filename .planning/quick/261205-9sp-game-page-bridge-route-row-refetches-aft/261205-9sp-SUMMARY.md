---
phase: quick-261205-9sp
plan: 01
status: complete
subsystem: frontend/game-page
tags: [steam, bridge-route, game-page, library-state, zustand, jsdom]
requires:
  - findLibraryGame (GamePageGate.tsx)
  - useLibraryState applyGamePushes / upsertManyByAppName (libraryState.ts)
provides:
  - The bridge-route row refetches its verdict when a library push replaces this game's entry
affects:
  - src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx
tech-stack:
  added: []
  patterns:
    - "One-key object selector ({ libraryEntry }) so useShallow compares an entry by reference"
key-files:
  created:
    - src/frontend/screens/Game/GamePage/components/__tests__/AppleWikiInfo.bridgeRouteRefetch.test.tsx
    - .planning/todos/completed/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md
  modified:
    - src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx
  deleted:
    - .planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md
decisions:
  - "The bridge-route effect is keyed on this game's library-state entry by reference, not on GameInfo fields (the forced-Windows clear pushes the entry as held) and not on the gameInfo prop's identity (GamePage replaces it after every Steam library change)"
  - "The selector returns { libraryEntry } so useShallow compares the entry by Object.is rather than field by field"
metrics:
  duration: 8m
  completed: 2026-12-05
  tasks: 3
  files: 4
actuals:
  tokens: 4700
  tasks: 3
  commits: 4
plan_head_before: 212fc1762a85829f48014cb12ddd9dc83e57456c
plan_head_after: a82f5db0b4639e4078809caf98f4736fbefc41cf
---

# Quick 261205-9sp Plan 01: Bridge-route row refetches after a library push Summary

The game page's bridge-route row now refetches `getSteamBridgeRoute` whenever a library push replaces this game's
library-state entry, including the forced-Windows clear's as-held push. It keys the effect on
`{ libraryEntry: findLibraryGame(...) }` by reference and keeps the cancel guard.

## What changed

- `AppleWikiInfo.tsx`: imports `useLibraryState` and `findLibraryGame` (from `../GamePageGate`), selects
  `const { libraryEntry } = useLibraryState((state) => ({ libraryEntry: findLibraryGame(state, gameInfo.runner, gameInfo.app_name) }))`
  above the early returns. The bridge-route effect's deps are now `[gameInfo.runner, gameInfo.app_name, libraryEntry]`.
  The `hasCapability` early return, the `bridgeRouteCancelled` guard and the fail-closed `.catch` are unchanged. The
  comment now says why the key is the entry reference. The `gamelibFix` effect is unchanged.
- New jsdom suite `AppleWikiInfo.bridgeRouteRefetch.test.tsx` (7 tests). Pushes go through the real
  `useLibraryState.getState().applyGamePushes`, and the suite counts `getSteamBridgeRoute` calls.
- Todo moved to `.planning/todos/completed/` with a `## Resolution (quick 261205-9sp, 2026-12-05)` section.

## Commits

| Task | Commit    | Message |
| ---- | --------- | ------- |
| 1 RED | 3a1eddfc2 | test(quick-261205-9sp): a library push for this game refetches the bridge route (RED) |
| 1 GREEN | 5da0ef64c | fix(quick-261205-9sp): the game page's bridge-route row refetches when a library push replaces its entry |
| 2 | 8661743a0 | test(quick-261205-9sp): pin no refetch on another game's push or an identity-only re-render, and the cancel guard |
| 3 | a82f5db0b | docs(quick-261205-9sp): close the bridge-route row refetch todo |

## TDD Gate Compliance

- Baseline at HEAD 212fc1762: `gamelibFixDisplay`, `minimumSpinCallSites`, `gamePageTabs` had 3 suites and 51 tests
  passing. No user edits had appeared since planning beyond the two known modified files and the untracked
  `.planning` dirs, and none of them was touched.
- RED (3a1eddfc2, test file only): Test 1 passed, and Tests 2 and 3 failed on the call count:
  `expect(received).toHaveLength(expected)`, with Expected length 2, Received length 1, Received array `["620"]`.
- GREEN (5da0ef64c): 3/3 passed. The verify line passed: 54 tests (the new 3 plus the baseline 51), eslint
  `--max-warnings=0` and prettier `--check` clean on both paths, and `pnpm -s codecheck` exit 0.
- Task 2: 7/7 passed, eslint and prettier clean, and `git diff --quiet` on `AppleWikiInfo.tsx` exit 0 after the
  mutations.

## Mutation results (Task 2)

Each mutation was applied to the committed `AppleWikiInfo.tsx`, then restored from a scratchpad copy. `git diff --quiet`
was clean after each restore.

| Mutation | Change | Result |
| -------- | ------ | ------ |
| M1 | deps back to `[runner, app_name]` | Tests 2, 3, 6 RED (expected length 2/2/3, received 1, `["620"]`) |
| M2 | `gameInfo` prop in place of `libraryEntry` | Tests 2, 3, 5, 6 RED (test 5: one extra call received) |
| M3 | success-path `if (!bridgeRouteCancelled)` deleted | Test 6 RED (row visible with the late `Bottled Steam client` verdict) |
| M4 | selector returns `state.steamLibrary` | Test 4 RED (one extra call received) |

No mutation left every test green.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Wrong import path for `findLibraryGame` in the plan**
- **Found during:** Task 1 GREEN
- **Issue:** The plan said to import from `'../../GamePageGate'`. `GamePageGate.tsx` is in `GamePage/`, one level above
  `components/`, so eslint reported `import-x/no-unresolved` and the suite failed to run.
- **Fix:** Changed the import to `'../GamePageGate'`.
- **Files modified:** `src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx`
- **Commit:** 5da0ef64c

**2. [Rule 3 - Blocking] `--max-warnings=0` lint on the i18next init pattern**
- **Found during:** Task 1 RED
- **Issue:** The `i18next.use(initReactI18next)` pattern copied from `gamePageGate.test.tsx` raises
  `import-x/no-named-as-default-member`, and aliasing it as `useI18nextPlugin` raised `react-hooks/rules-of-hooks`.
  Either one fails the plan's `--max-warnings=0`.
- **Fix:** `import { use as registerI18nextPlugin } from 'i18next'`. i18next binds its instance members, so the
  named export works the same way.
- **Commit:** 3a1eddfc2

**3. [Rule 3 - Blocking] `require-await` on test 6's resolution acts**
- **Found during:** Task 2
- **Fix:** A `settle(index, verdict)` helper resolves the call inside a sync `act` and then flushes with
  `await act(async () => {})`.
- **Commit:** 8661743a0

**4. Task 3 staging note.** The `git mv` had already staged the deletion of the pending path, so `git add` on that
path failed with a pathspec error. The completed path was staged by name and the commit holds both sides of the
rename (A/D).

## Verification

- Task 1 verify: passed (see TDD Gate Compliance).
- Task 2 verify: 7 passed, eslint and prettier clean, `AppleWikiInfo.tsx` identical to 5da0ef64c.
- Task 3 verify: `pending/` no longer holds the todo, `## Resolution (` and `ready: code` are present, and
  `pnpm -s planning-gates` reported 12/12 gates passed. The 261205-9sp commits name only the four plan paths, none of
  the user's files, and `package.json` and `pnpm-lock.yaml` are unchanged from 212fc1762.
- `graphify update .` was run (AST-only, in the background).

## Not claimed

- No live run on a Mac.
- The `gamelibFix` effect still keys on `[runner, app_name]`.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx
- FOUND: src/frontend/screens/Game/GamePage/components/__tests__/AppleWikiInfo.bridgeRouteRefetch.test.tsx
- FOUND: .planning/todos/completed/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md
- FOUND commits: 3a1eddfc2, 5da0ef64c, 8661743a0, a82f5db0b
