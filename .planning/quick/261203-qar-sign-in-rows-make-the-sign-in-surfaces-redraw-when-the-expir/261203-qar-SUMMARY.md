---
phase: quick-261203-qar
plan: 01
status: complete
subsystem: frontend sign-in state
tags: [sign-in, renderer, store-follower, steam, epic, gog, amazon]
requires: []
provides:
  - followSignInExpiryFlags (signInInputs.ts)
  - applySignInFlagChange and registerSignInFlagFollower (authState.ts)
affects:
  - Library sign-in row, Login tiles, Steam install dialog, store WebView (redraw on the re-published outcome map)
  - Library Steam sync notice
tech-stack:
  added: []
  patterns:
    - renderer store follower (registerLibraryStoreFollowers shape) re-publishing a zustand slice on a snapshot change
key-files:
  created:
    - src/frontend/state/__tests__/signInFlagFollower.test.ts
  modified:
    - src/frontend/helpers/signInInputs.ts
    - src/frontend/state/authState.ts
    - src/frontend/state/initStateSubscriptions.ts
    - src/frontend/screens/Library/index.tsx
    - src/frontend/screens/Library/__tests__/librarySyncNoticeSource.test.ts
    - .planning/todos/completed/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md (moved from pending/)
decisions:
  - "D-01: fix 1 (renderer follows the four flags); fix 2 (reordering the Rust relay) not used"
  - "D-02: a flag change re-publishes the outcome map as a fresh object with the same entries, then re-arms"
  - "D-03: the watcher lives in signInInputs.ts and compares booleans; registered once at boot after hydrate"
  - "D-04: the Library's Steam sync notice reads the verdict through collectSignInInputs with the subscribed outcome map"
  - "D-05: the signInInputs.ts module doc, the outcome-listener comment and the Library comment state the 85-17 order"
metrics:
  duration: ~40 min
  completed: 2026-12-03
estimate:
  tokens: 85000
  tasks: 3
actuals:
  tokens: 7692
  tasks: 3
  commits: 4
plan_head_before: 449e0d09a325fa445d8943e1cc989b6d53665b08
plan_head_after: 6f5ab15a8e61dfe5f4bd391751b053be16ae6c5c
---

# Quick 261203-qar: the sign-in surfaces redraw when an expiry flag lands after its outcome

The renderer now follows the four persisted expiry flags (`followSignInExpiryFlags` in `signInInputs.ts`). When one
changes, the auth store re-publishes `signInProbeOutcomes` as a fresh object and re-arms, so every sign-in surface, and now
the Library's Steam sync notice, redraws with the new flag, whichever push reaches the renderer first.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1 (RED) | `30060fc53` | test(quick-261203-qar): pin the sign-in redraw when an expiry flag lands after its outcome |
| 1 (GREEN) | `3b3ff3119` | fix(quick-261203-qar): the sign-in surfaces redraw when an expiry flag lands after its outcome |
| 2 | `367fd599d` | fix(quick-261203-qar): the Library's Steam sync notice redraws when the credential flag lands |
| 3 | `6f5ab15a8` | docs(quick-261203-qar): close the sign-in redraw todo |

## Decisions

- **D-01:** fix 1 from the todo. The renderer follows `legendaryConfigStore.expired`, `gogConfigStore.expired`,
  `nileConfigStore.expired` and `steamConfigStore.credentialsMissing`. Fix 2 (queue the outcome push behind store changes
  in the shell relay) is not used: the follower works in any frame order and also covers a flag that changes with no
  outcome push; fix 2 would touch the Rust stdout reader for one frame kind, and the probe owner leaves the sidecar in
  Phase 94. Humble is not followed (its flag arrives on `source` in its own push).
- **D-02:** `applySignInFlagChange` sets `signInProbeOutcomes` to a shallow copy of the map already in state (already
  sanitised, so not re-sanitised) and calls `rearmFromCurrentState`. No surface changed its subscription.
- **D-03:** `followSignInExpiryFlags` seeds the four booleans at call time, subscribes one handler through `onChange` on
  the four config stores, and calls back only when a boolean differs. `registerSignInFlagFollower()` is called once in
  `initStateSubscriptions` right after `registerLibraryStoreFollowers()`, never disposed; the disposer is for tests.
- **D-04:** `Library/index.tsx` passes
  `collectSignInInputs({ steamUsername: steam?.username }, signInProbeOutcomes).steam.expiredFlag`, with
  `signInProbeOutcomes` from `useAuthState`. `steamConfigStore` is no longer imported there. A grep of `src/frontend`
  (tests excluded) finds the four flag keys read only in `signInInputs.ts`.
- **D-05:** the module doc of `signInInputs.ts`, the comment over `handleSignInProbeOutcomes` in `registerAuthListeners`
  (49-07 D-08 and T-49-20 kept), and the Library comment were rewritten to state the 85-17 order.

## Test counts (Windows, local)

| Run | Step 0 | Final |
|-----|--------|-------|
| Set A: `signInFlagFollower` + `libraryStoreFollowers`, `authState`, `signInInputs`, `signInIdentityResync`, `steamInstallSignIn` | 5 suites, 72 passed, 0 failed (new suite absent) | 6 suites, 81 passed, 0 failed (`signInFlagFollower` 9/9) |
| Set B: `GlobalStateSignInMount`, `initStateSubscriptions`, `steamSyncStatusWiring`, `GlobalStateFocusRowHydration`, `GlobalStateSavedZoomWiring`, `GlobalStateRefreshLibraryOrigin` | 6 suites, 121 passed, 0 failed | 6 suites, 121 passed, 0 failed |
| `src/frontend/screens/Library/__tests__` | 23 suites, 478 passed, 0 failed (`librarySyncNoticeSource` 12) | 23 suites, 480 passed, 0 failed (`librarySyncNoticeSource` 14) |

No suite was red at baseline.

Other checks: `pnpm -s codecheck` exit 0; `pnpm -s find-deadcode` exit 0 (PASS, 308 baselined findings);
`pnpm -s planning-gates` 12/12 passed; eslint 0 errors, warnings unchanged (authState.ts 4, Library/index.tsx 18, as at
step 0; the other touched files 0); `npx prettier --check` over all six source paths: all formatted. The `grep` for a
code-line `registerSignInFlagFollower()` in `initStateSubscriptions.ts` exits 0.

### RED lines

- Task 1 (`30060fc53`): control case passed; the eight other cases failed with
  `TypeError: (0 , authState_1.registerSignInFlagFollower) is not a function`.
- Task 2 (before the Library edit): G6, "all gates together" and RED 5 failed; G6 with
  `G6 FAILED: steamCredentialsMissing is not read as collectSignInInputs({...}, signInProbeOutcomes).steam.expiredFlag`.

### Tracer gate

Task 1 is a tracer. Its `<verify>` was re-run end-to-end after the fix commit (both jest sets, grep, codecheck,
find-deadcode, eslint, prettier) and passed before Task 2 started.

## Deviations from Plan

**1. [Rule 3 - Blocking] Optional access in the new test for codecheck**
- **Found during:** Task 1 GREEN (`pnpm -s codecheck`)
- **Issue:** `commits[0].map` / `commits[0].states` failed `TS2532` under `noUncheckedIndexedAccess`.
- **Fix:** `commits[0]?.…` on the four lines. The test file therefore appears in the fix commit as well as the RED commit.
- **Commit:** `3b3ff3119`

The RED test also adds a `watchOutcomeCommits` helper that records the resolved states at each commit, so "resolves
`expired` at that commit" is checked at the commit itself rather than after it.

## graphify

`graphify update .` ran after the last commit and exited 0 ("Code graph updated"; graph.json, graph.html and
GRAPH_REPORT.md updated in graphify-out).

## Owed, not run

The live check, on any OS: let a Steam credential expire (or empty its Keychain slot on a signed-in account) and watch the
Library sign-in row appear at once, without a Refresh. An Epic, GOG or Amazon expiry is the same check.

## Self-Check: PASSED

- Files exist: `signInFlagFollower.test.ts`, the completed todo; the pending todo is gone.
- Commits `30060fc53`, `3b3ff3119`, `367fd599d`, `6f5ab15a8` exist on `main`.
