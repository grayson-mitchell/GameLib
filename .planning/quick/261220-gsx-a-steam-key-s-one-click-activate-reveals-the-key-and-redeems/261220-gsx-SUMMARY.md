---
phase: quick-261220-gsx
plan: 01
subsystem: ui
tags: [humble, steam, copy, i18n]
status: complete
requires:
  - quick-261220-gsw (424c0a4894, same wizard file)
provides:
  - "Steam row button 'Activate on Steam' on both Steam arms"
  - "Steam confirm copy that names the Humble reveal, the signed-in Steam account, one step, key shown only on refusal, no undo"
key-files:
  modified:
    - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx
    - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx
    - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
    - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx
    - public/locales/*/gamelib.json (49)
    - public/locales/*/gamelib.mt.json (48)
    - meta/i18nCatalogPresenceBaseline.json
decisions:
  - "New body keys instead of edited defaults; activateConfirmBody and activateConfirmBodyRevealed retired from all catalogues"
  - "humbleKeys.activate stays for the wizard's confirm button only"
actuals:
  tokens: 21000
  tasks: 2
  commits: 3
commits: 3
plan_head_before: 424c0a48947c1d82fca307573b1fd80ac9f19852
plan_head_after: 4ec3376da07f934c9e25000ebfb3e429d1196506
completed: 2026-12-20
---

# Quick 261220-gsx: Say what a Steam key's Activate does

A Steam key's row button now reads "Activate on Steam", and its confirm dialog says it reveals on Humble (fresh keys
only) and adds the game to the Steam account GameLib is signed in to, with the key shown only on refusal and no undo.
Copy is the plan's pinned text, verbatim. Non-Steam rows and dialogs are unchanged.

Branch `quick/261220-gsv-frontend` (worktree `/Users/graysonmitchell/Projects/GameLib-wt-frontend-batch`), not pushed.

## Commits

| Task | Commit | Content |
| ---- | ------ | ------- |
| 1 (RED) | 351c05e461 | test: label and confirm-copy assertions |
| 1 (GREEN) | ad39107dc8 | feat: row label and confirm bodies |
| 2 | 4ec3376da0 | chore: three new keys, two retired, baseline regenerated |

## Verification

- RED: 6 failures before the source change (4 row labels, claim-mode and finish-mode confirm text).
- Catalogue, lint, churn-guard and Humble suites: 6 suites, 435 tests pass.
- `pnpm codecheck` clean; prettier clean on the four source files and the baseline (`public/locales/` is ignored).
- All grep gates at their expected values.
- Lint: 24192 to 24336 findings (+144), 0 hard failures.
- Catalogue numstat: 97 files, none over 3 lines; no catalogue or sidecar still names a retired key.

## Deviations from Plan

None. The finish-mode assertions were added to the existing line-620 test, which the plan allowed for.

## Notes

- Non-English users read the new English confirm copy until the next machine-translation fill.
- If `meta/i18nCatalogPresenceBaseline.json` conflicts when phase 98 merges, regenerate it
  (`LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`).
- Not checked in the running app; jest only.
- The todo `2026-12-07-humble-steam-key-activate-label-unclear.md` was not moved (orchestrator's job).

## Self-Check: PASSED

Commits 351c05e461, ad39107dc8 and 4ec3376da0 are ancestors of HEAD; the worktree is clean.
