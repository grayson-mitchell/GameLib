---
created: 2026-12-19T00:00:00Z
title: 'Library empty after sign-in: reproduce on the next signed build with the trace, fix it, then remove the trace'
area: library
severity: major
platform: macos
ready: code
files:
  - .planning/debug/library-empty-after-sign-in.md
---

## Operator decision (2026-12-27)

Stop watching for it: not reproduced on the dev build or the signed 0.16.0 draft. What is left is to remove the 92.2-26 trace and its tests (step 4), then close this.

## Result in Phase 99 (2026-12-25)

Run on a signed 0.16.0 draft on macOS (99-UAT #18, pass, one run): GOG signed out and in, the library was read back with 10
entries without a restart; Amazon the same with 3. **Not reproduced.** The cause is still unknown and the 92.2-26 trace is still
in the source. Needs: a decision to keep watching for it, or to drop it and remove the trace (step 4 below).

## Problem

After a GOG or Amazon sign-out and sign-in, the store's games did not show until GameLib was restarted (G-92.2-5,
G-92.2-6b, seen on the signed 0.15.6 build). The cause is not found. Plan 92.2-35 did not reproduce it on the dev
build, so both gaps stay open. The 92.2-26 trace is still in the source.

## Next step

1. Reproduce on the next signed build, which carries the trace: the 92.3 gate's items 5 and 6 run this flow.
2. Read `gamelib.log` with the guide "How to read a failing run" in the debug note
   `.planning/debug/library-empty-after-sign-in.md`.
3. Fix the layer it names, with a regression test.
4. Remove the 92.2-26 trace and its tests (the list in 92.2-36-PLAN.md's Task 2). This removal is owed whether the
   fix lands in that layer or elsewhere.

## Closed 2026-12-30 (quick 261230-tdo)

The operator chose to stop watching. The 92.2-26 trace and its tests are removed (`7dad769349`). The cause was never found; reopen `.planning/debug/library-empty-after-sign-in.md` if it is seen again.
