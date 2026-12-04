## Deferred Items

- `steamLibPortComplete.test.ts` fails 2 tests at the 90.2-16 base (`41f05c2c8`), before any 90.2-16 change
  status: resolved (`0de3364b2`, 2026-12-05)
  **What:** "D-30: each of the three surviving poll controls ..." expects a poll-control row `deletedBy: 90.2` and
  receives `101`; "every schedule row in a census survivor file is named by its census row" finds an unlisted
  `isDelegatedInstallPolling`. Both follow from 90.2-14's ruling-7 re-schedule (the router's repair and moveInstall reach
  Phase 101), which the steamLib census in that test was not updated for.
  **Found by:** 90.2-16's broad sweep; reproduced in a detached worktree at `41f05c2c8`. Not touched by 90.2-16
  (scope boundary).
  **Resolved:** `0de3364b2` (`fix(90.2-14)`). The schedule was right and the census test was stale: `moveNative.ts`
  imports `readRunningAppId` (101) and `gamedetails/dispatch.ts` imports `isDelegatedInstallPolling` (98). The census
  now lists both `installPolling.ts` rows, and `D30_POLL_CONTROLS` is keyed by row, pinning four controls in three
  files (90.2, 98, 101, 95). It also checks that every row in a poll-control file is pinned. 62/62 pass, and 871/871
  across the census, the four schedule suites, launchPortComplete and engineWinePortComplete.
