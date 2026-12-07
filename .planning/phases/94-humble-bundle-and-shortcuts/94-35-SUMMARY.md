---
phase: 94-humble-bundle-and-shortcuts
plan: 35
subsystem: ui
tags: [humble, keys-screen, expired-session, reconnect, gap-closure]
requires:
  - phase: 94-33
    provides: "Rust pushes humbleAuthState with expired: true for a vault-only session"
provides:
  - "Keys screen expired-session warning (humbleExpiredBanner) with a Reconnect button to humbleLoginPath"
affects: [94-37]
tech-stack:
  added: []
  patterns: ["warning follows the authState flag, not the dismissible toast"]
key-files:
  created: []
  modified:
    - src/frontend/screens/Humble/Keys/index.tsx
    - src/frontend/screens/Humble/Keys/index.css
    - src/frontend/screens/Humble/Keys/__tests__/index.test.tsx
key-decisions:
  - "Account stays signed in with expired: true; the Keys screen shows a re-sign-in prompt rather than bouncing to the sign-in route, so cached keys stay readable"
  - "Sync-error banner yields to the expired warning (one message at a time)"
requirements-completed: [SVC-04]
status: complete
commits: 2
plan_head_before: 0902717458c9dd3956011f83cb252e4330076062
plan_head_after: c77c6b5660e27e767e0d9723a98aba52bbf8f96b
actuals:
  tokens: 6000
  tasks: 1
  commits: 2
completed: 2026-12-07
---

# Phase 94 Plan 35: Keys screen expired-session warning Summary

**The Humble Keys screen now shows "Your Humble Bundle sign-in expired" with a Reconnect button to the Humble sign-in route for as long as `authState.humble.expired` is set, independent of the global toast.**

## Accomplishments
- `humbleExpiredBanner` WarningMessage directly under the header, reusing `gamelib:library.signIn.expired` / `gamelib:library.signIn.reconnect` (no new translation key); Reconnect navigates to the fixed `humbleLoginPath`.
- The sync-error banner is suppressed while expired.
- CSS: `.WarningMessage.humbleExpiredBanner` keeps the default red and puts the button at the row end, using only existing theme variables.
- Three tests (expired, cleared, expired plus syncError) driven through `applyHumbleAuthState`, the push handler.

## Task Commits
1. RED tests: `2c548f953` (test)
2. Implementation, CSS, harness fix: `c77c6b566` (feat)

## Verification
- Keys suites: 2 suites, `Tests: 94 passed, 94 total` (91 at HEAD plus 3).
- prettier --check on the three paths: clean. `pnpm codecheck`: no `error TS`.
- eslint on index.tsx: 0 errors, 1 pre-existing warning (`mountedRef` deps, line 245, not from this plan).
- `git diff` on public/locales, authState.ts, HumbleExpiryToast: empty.

## Deviations from Plan

**1. [Rule 3 - Blocking] Mock api lacked `storeGet`**
- **Found during:** Task 1 GREEN
- **Issue:** `applyHumbleAuthState` calls `rearmFromCurrentState`, which reads expiry flags via `window.api.storeGet`; the suite's `mockApi` has none, and `window.api` is only installed at `mount()`.
- **Fix:** added `storeGet: jest.fn()` to `mockApi` and set `window.api = mockApi` in the new describe's `beforeEach`.
- **Files modified:** `src/frontend/screens/Humble/Keys/__tests__/index.test.tsx`
- **Commit:** `c77c6b566`

The plan's third behavior (expired plus syncError) is the third test; the "dismissed toast" case named in the artifact list needs no separate test because the banner reads only the flag.

## Known Stubs
None.

## Threat Flags
None. T-94-84 (navigate argument asserted) and T-94-85 (account name asserted absent) are covered by tests.

## Self-Check: PASSED
Files exist, commits `2c548f953` and `c77c6b566` are ancestors of HEAD.
