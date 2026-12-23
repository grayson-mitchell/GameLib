---
phase: quick-261223-qn6
plan: 01
status: complete
completed: 2026-12-23
commits: [64ac2a0e0e, 14aff53170]
---

# Quick 261223-qn6: the open 92.2 and 96.4 review findings

24 fixed, 3 skipped with a reason (92.2 IN-08, IN-24, IN-26), 1 deferred to its existing todo (92.2 IN-29). The ledgers
name the change for each.

## What changes for the player
- Amazon and GOG: a harmless warning in a failed run's output no longer hides the "didn't start" dialog (IN-27).
- Bottled Steam: Play stops a leftover wineserver only in the Steam bottle it checked (WR-03), and a quit during that check
  no longer waits for it (WR-04).
- `gamelib.log` gets one line per sign-in check: store, outcome, verdict, duration. No account data (IN-18).

## Ledger and UAT
- 96.4-UAT.md was still `partial` with 17 tests passed and 2 skipped with a recorded reason. It now reads `complete`.

## Not verified
- Nothing was tried in the running app. Linux and Windows were not run.
