---
phase: quick-261220-gsu
plan: 01
subsystem: frontend-settings
tags: [eos-overlay, settings, bugfix]
status: complete
key-files:
  created:
    - src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx
  modified:
    - src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx
decisions:
  - "Installed is still decided by the install run's answer; the fix only adds the version re-read"
actuals:
  tokens: 3024
  tasks: 2
  commits: 1
plan_head_before: 1de3062bbab88d70eea2b72bd4d650b8bfae196d
plan_head_after: 9c1e0e41f037787ccae97e00a04b4f3550440d1f
completed: 2026-12-20
---

# Quick 261220-gsu: EOS overlay panel after a fresh install Summary

A fresh EOS overlay install now re-reads the installed version before the update check, so the panel offers Check for
updates instead of Update when that version is already the latest.

## What changed

- `EosOverlay.tsx`: new `refreshEosOverlayVersion()`, holding the status read moved out of `updateEosOverlay()`.
  `installEosOverlay()` calls it before `checkForEosOverlayUpdates()` and stops there if the status read declines.
- `eosOverlayFreshInstall.test.tsx`: five cases, (a) to (e) from the plan.

Commit: `9c1e0e41f0` (fix). Task 2 needed no commit of its own.

## Verification

- RED, before the fix: (a), (b) and (d) failed; (c) and (e) passed, as the plan expected.
- After: the four EOS suites pass, 29/29.
- EOS `window.api` call sites: 11. `refreshEosOverlayVersion` appears 3 times outside comments.
- Prettier clean on both files. `pnpm codecheck` exits 0.
- ESLint: 0 errors. The six warnings in `EosOverlay.tsx` are on code this change did not write.
- Not run: a live fresh install in the app. The behaviour is proven by the renderer test only.

## Deviations from Plan

None in behaviour. The first codecheck run rejected the test's typed `showDialogModal` mock; it was retyped to
`unknown` and cast on read, before the commit.

## Note

`installEosOverlay()` still sets the installed flag before the status re-read, as the plan specified, so the Update
button can render for the length of that one call before the version arrives.

## Self-Check: PASSED

Both files exist and commit `9c1e0e41f0` is in HEAD's history.
