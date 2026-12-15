---
phase: quick-261212-9us
plan: 01
subsystem: frontend-notices
tags: [notice-stack, humble, cleanup, i18n]
requires: []
provides:
  - AppNoticeStack without the Humble session-expired toast
affects:
  - src/frontend/components/UI/NoticeStack
  - src/frontend/dev/noticePreview.ts
  - public/locales/en/translation.json
key-files:
  deleted:
    - src/frontend/components/UI/HumbleExpiryToast/index.tsx
    - src/frontend/components/UI/HumbleExpiryToast/index.scss
    - src/frontend/components/UI/HumbleExpiryToast/__tests__/humbleExpiryToastSuppression.test.tsx
  modified:
    - src/frontend/components/UI/NoticeStack/index.tsx
    - src/frontend/components/UI/NoticeStack/__tests__/NoticeStackTwoToast.test.tsx
    - src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts
    - src/frontend/dev/noticePreview.ts
    - meta/__tests__/genI18nGateScope.test.ts
key-decisions:
  - "Library signed-out banner (LibrarySignInNotice) and authState humble.expired are untouched: the single expiry surface."
  - "Two-toast jsdom test retargeted to Steam plus read-only stores; the store-reset leave test was dropped (read-only notice has no store-driven retraction, D-15)."
status: complete
commits: 3
plan_head_before: b151aaee8487cb2dcc251e29c1a7d1594b0bdcf7
plan_head_after: 58c749faeb985cbafde00e78057fcd8aff8b7825
actuals:
  tokens: 60000
  tasks: 3
  commits: 3
duration: ~50min (about 20 of it waiting on the Meta suites)
completed: 2026-12-12
---

# Quick 261212-9us: Remove the Humble session-expired toast Summary

The redundant Humble Bundle "session expired" toast is gone from the bottom-right notice stack. The Library's signed-out banner is now the only expiry surface for Humble.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | c605838f4f | Deleted the component dir; AppNoticeStack renders four children; retargeted the two-toast test, stylesheet gate and theme-token test; removed the entry from the i18n gate scope, fork-touched list and DI ceilings shard |
| 2 | d9b94d1e16 | Dropped `humble()` from the dev notice preview (`both()` is now Steam then read-only); deleted `login.humble_expired_title`, `humble_expired_body`, `humble_reconnect_short` from the en catalogue |
| 3 | 58c749faeb | Reworded comments in 16 files that pointed at the deleted component (comment-only, plus two JSX-comment lines in App.tsx) |

`plan_head_before..HEAD` counts 5 commits because two unrelated 92-06 commits (`c3a39cc846`, `9b98b59358`) landed on main from another session during the run. This quick task made 3.

## Deviations from Plan

**1. [Rule 3 - Blocking] Pinned counts in `meta/__tests__/genI18nGateScope.test.ts`**
- **Found during:** Task 1, running the Meta suites.
- **Issue:** The test pins the snapshot sizes (scope 358, fork-touched 484). Removing the deleted file's entry from both lists made A0, A3 and A4 fail (the A2 title also names the counts).
- **Fix:** Updated the pins to 357 and 483 and added a dated history paragraph, the same pattern quick 261128-tpe used. The file was not in the plan's `files_modified`.
- **Files modified:** `meta/__tests__/genI18nGateScope.test.ts`
- **Commit:** c605838f4f

**2. Verify-ordering note (not a code deviation).** The plan's Task 2 verify runs `pnpm i18n-churn-guard` before the commit. That guard is a git-diff check on `public/locales/`, so it always fails while the hand-edited `translation.json` is uncommitted. After the commit, `pnpm i18n` left `public/locales` unchanged and the guard reported clean. The A-17 anti-rot test in `genI18nGateScope.test.ts` likewise only passes once the fork-touched edit is committed (it diffs against HEAD).

## Verification

- Six Task 1 frontend suites passed (62 tests), including `librarySignInRows` and `signInStateParity` (banner side untouched).
- Meta suites passed: `genI18nGateScope` (after the pin update and commit), `hardcodedStringGate` (178), `backendDiCeilings`.
- Task 2 RED confirmed (2 failures before the preview change), then `noticePreview` and two-toast suites passed (15 tests).
- Task 3: seven touched suites passed (189 tests).
- `pnpm codecheck`, scoped eslint and scoped prettier were clean after each task.
- `git grep` for the component name in `src`/`meta` gives 0; the three removed keys give 0 across `src meta public src-tauri`; `login.humble_reconnect` remains.
- `node meta/backendDiCeilings.cjs` prints 0 lines naming the component and exactly 1 FAIL, the pre-existing one.

## Open item (pre-existing, out of scope)

`node meta/backendDiCeilings.cjs` prints one FAIL at HEAD: `src/backend/storeManagers/steam/bridge/__tests__/bridgeSessionEnd.test.ts has 3 (jestMock) and no baseline entry` (from quick 261211-9uv). Not fixed here.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Commits c605838f4f, d9b94d1e16 and 58c749faeb exist on main; `src/frontend/components/UI/HumbleExpiryToast` is absent.
