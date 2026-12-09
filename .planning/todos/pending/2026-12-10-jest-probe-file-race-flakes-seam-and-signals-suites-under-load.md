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

## Fix

- Have runTsSignals write its probe into a temp dir (not `meta/`), or have the seam scan skip
  `*.__probe__.*` / tolerate ENOENT on files that vanish between list and read.
- Give runTsSignals T8 and the login poll suite more headroom under load (fake timers or a
  longer bound), or mark them for a serial project.
