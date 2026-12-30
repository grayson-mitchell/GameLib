---
created: 2026-12-30
title: "The i18n fork-touched snapshot lacks ScriptsCard.tsx, so genI18nGateScope A-17 fails"
area: tests
severity: minor
platform: any
ready: code
files:
  - meta/i18nForkTouchedFiles.json
  - meta/genI18nGateScope.ts
  - meta/__tests__/genI18nGateScope.test.ts
---

## Problem

`meta/i18nForkTouchedFiles.json` has no entry for `src/frontend/screens/Settings/sections/GamesSettings/ScriptsCard.tsx`, which
the live git derivation finds. The file is from quick 261229-txd. The Meta suite fails on `A-17 ANTI-ROT`; it did so in every
full run on 2026-12-30.

## Fix

Regenerate the snapshot with `pnpm gen-i18n-gate-scope`, check that the diff is only this file, and update any count the test pins.

## Progress

Fixed on 2026-12-30 by quick 261230-iaw (`e77a0f4db7`), before this todo was picked up. Checked 2026-12-31: regenerating the snapshot
changes only its timestamp, and the `genI18nGateScope` suite passes, `A-17 ANTI-ROT` included.
