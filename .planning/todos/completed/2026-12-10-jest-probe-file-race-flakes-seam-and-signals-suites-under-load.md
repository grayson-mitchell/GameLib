---
created: 2026-12-10T08:30:00.000Z
title: "Full-suite jest flakes: runTsSignals writes meta/runTs.__probe__.cjs that nativeSeamPortComplete lists then fails to open (ENOENT)"
area: tooling
files:
  - meta/__tests__/runTsSignals.test.ts
  - src/backend/__tests__/nativeSeamPortComplete.test.ts (line ~175, the tree scan)
  - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
severity: minor
platform: any
ready: code
---

## Problem

Seen repeatedly in Phase 95.3's post-wave `pnpm test` gates (2026-12-09/10); every suite passes when run alone.

- `nativeSeamPortComplete.test.ts` "slice …: no rollback flag text survives" fails with
  `ENOENT: no such file or directory, open '<root>/meta/runTs.__probe__.cjs'`: it lists the
  tree while `runTsSignals.test.ts` has its transient probe file on disk, then opens it after
  that test deleted it. A cross-test race, not a product defect.
- `runTsSignals.test.ts` T8 (SIGTERM inside a widened post-mkdtempSync window) also fails
  intermittently under full-suite load (timing).
- `steamLoginPollLifecycle.test.tsx` (16 tests) fails only under full-suite load (~16 s run);
  25/25 alone.

Update 96-26 (2026-12-10): the same race also failed `loggerPortComplete.test.ts` ("no GAMELIB_LOGGER rollback flag
text survives", ENOENT on `meta/runTs.__probe__.cjs`) in the phase-96 closing `pnpm exec jest src/backend meta` run,
and is the likely cause of the `fakeHomeIsolation.test.ts` and `phase70PassthroughCensus.test.ts` one-off failures
seen in the phase-96 full runs (both walk `meta/`). 96-26 gave those four scans (logger, nativeSeam, fakeHomeIsolation,
phase70PassthroughCensus) the `.__probe__.` skip that nine other scans already carry. The root cause stays: any other
suite that walks `meta/` without the skip can still hit it.

## Fix

- Have runTsSignals write its probe into a temp dir (not `meta/`), or have the seam scan skip
  `*.__probe__.*` / tolerate ENOENT on files that vanish between list and read.
- Give runTsSignals T8 and the login poll suite more headroom under load (fake timers or a
  longer bound), or mark them for a serial project.

## Resolution (2026-12-24)

Fixed in `3af2269b62` and `60ff89599d` (quick 261224-fja). No timeout was raised and no assertion was dropped.

- The probe is written to a temp folder laid out like the repo, so the last three scan skips are gone.
- T8 sends its signal only after the wrapper says it is inside the window, and each test has its own temp dir. T7 no longer waits
  20 s for its orphan.
- The Steam login suite already used fake timers. The slow part was the async way of advancing them, which waits about a real
  millisecond for every timer fired.

T8 and the login suite were made to fail before the fix, by background priority and by a 2.5 s limit. Both pass after it.
