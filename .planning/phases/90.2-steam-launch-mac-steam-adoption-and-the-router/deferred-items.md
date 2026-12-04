## Deferred Items

- `steamLibPortComplete.test.ts` fails 2 tests at the 90.2-16 base (`41f05c2c8`), before any 90.2-16 change
  status: open
  **What:** "D-30: each of the three surviving poll controls ..." expects a poll-control row `deletedBy: 90.2` and
  receives `101`; "every schedule row in a census survivor file is named by its census row" finds an unlisted
  `isDelegatedInstallPolling`. Both follow from 90.2-14's ruling-7 re-schedule (the router's repair and moveInstall reach
  Phase 101), which the steamLib census in that test was not updated for.
  **Found by:** 90.2-16's broad sweep; reproduced in a detached worktree at `41f05c2c8`. Not touched by 90.2-16
  (scope boundary).
