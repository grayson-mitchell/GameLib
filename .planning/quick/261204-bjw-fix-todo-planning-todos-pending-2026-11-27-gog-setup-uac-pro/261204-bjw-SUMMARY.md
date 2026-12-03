---
phase: quick-261204-bjw
plan: 01
status: complete
subsystem: gog-install
tags: [gog, windows, uac, notification, i18n]
requires: []
provides:
  - announceSetupElevation (best-effort OS notice before GOG setup's Windows permission prompt)
  - gamelib keys notify.gog.setupElevation.{title,body}
affects:
  - src/backend/storeManagers/gog/setup.ts runGogSetup elevated flush
tech-stack:
  added: []
  patterns:
    - best-effort side call inside a finally, caught and logged so it cannot skip the flush
    - plain-text OS notification text passes interpolation.escapeValue false
key-files:
  created:
    - .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
  modified:
    - src/backend/storeManagers/gog/setup.ts
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
    - src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md
  deleted:
    - .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
decisions:
  - "D-A: the notice is an OS notification via notify(), not an in-app toast (setup often runs with GameLib in the background)"
  - "D-B: one notice per setup flush, worded 'setting up', not repeated on Try again, no delay added"
  - "D-C: announceSetupElevation catches and logs any throw, so the elevated flush and failedElevatedSteps are unchanged"
  - "D-E: GOG uninstall unchanged (single-step Start-Process of the uninstaller); the live check records what its prompt names"
metrics:
  duration: ~25min
  completed: 2026-12-04
actuals:
  tokens: 6000
  tasks: 2
  commits: 2
plan_head_before: 1c23436bf6061375beb3446fb0a0d6d743b8d071
plan_head_after: efe0213f91aa6d845a694317d763cecc18393553
---

# Phase quick-261204-bjw Plan 01: GOG setup permission notice Summary

GameLib now sends one Windows notification, "Windows will ask for permission", just before GOG setup's batched UAC
prompt. It names the game (unescaped) and says the prompt may name Windows PowerShell. The notice is best effort and
never alters the elevation.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (tracer, TDD) | A notification names the game before GOG setup's Windows permission prompt | b44e7f5ab | setup.ts, setupFailure.test.ts, setupElevation.win32.test.ts, gamelib.json, i18nCatalogPresenceBaseline.json |
| 2 | Close the todo and extend the Windows live check | efe0213f9 | todo moved to completed/ with Resolution; live check title, Problem sentence, items 6 and 7 |

RED was observed before GREEN: with the tests written and no helper, 7 cases failed (`announceSetupElevation is not a
function` for the two helper tests, and the missing notice for the batched, single-step, declined, Try again and
install cases). The "nothing elevated" case passed at RED, as it should. RED and GREEN landed in one commit, as the plan
directed. Tracer gate: every `<verify>` line was re-run green before Task 2 began.

## Verification (measured 2026-12-04, this Windows machine, base 1c23436bf)

| Check | Baseline at 1c23436bf | After |
| ----- | --------------------- | ----- |
| setupFailure + setupElevation.win32 + setup.engine + windowsElevation | 4 suites, 44 passed | 4 suites, 48 passed, 0 failed |
| setupFailure.test.ts alone (cross-platform guard) | 5 passed | 7 passed |
| setupElevation.win32.test.ts | 5 passed | 7 passed (win32 only; ubuntu CI skips) |
| uninstallSafety.test.ts (D-E) | 13 passed | 13 passed |
| plainTextInterpolationCensus.test.ts (sibling bjt) | 44 passed | 44 passed (gog/setup.ts is excluded from its census by design) |
| `announceSetupElevation(deps, gameInfo.title)` non-comment count | 0 | 1 |
| `escapeValue: false` non-comment count in setup.ts | 1 | 3 |
| `pnpm -s i18n --fail-on-update` and translation.json unchanged | exit 0 | exit 0 |
| `"setupElevation":` in gamelib.json | 0 | 1 |
| gamelib lint-translations (Git Bash, direct node) | 23136 findings, 0 hard failures | 23232 findings, 0 hard failures (baseline regenerated, +96 = 48 locales x 2 keys) |
| `pnpm -s find-deadcode` | PASS, 308 baselined | PASS, 308 baselined |
| `pnpm -s codecheck` | — | exit 0 |
| eslint on the three TS files | — | exit 0, 0 errors (11 warnings, 2 of them new: `import-x/no-named-as-default-member` on the two new `i18next.t` calls, the same pattern as the file's existing calls) |
| `pnpm lint:src` / `pnpm lint:tests` ceilings | — | production: PASS (743 warnings vs ceiling 1130); tests: PASS |
| prettier --check (setup.ts, both tests, baseline JSON; all `ignored: false`) | — | All matched files use Prettier code style |
| Task 2 greps / awk triage-key check | — | Resolution heading 1; live-check reference 1; `261204-bjw` in live check 3; items 6 and 7 present (2); triage keys bare and consecutive (exit 0) |
| `pnpm -s planning-gates` | — | 12/12 planning gates passed |

`public/locales/en/gamelib.json` and every `.planning/` path are prettier-ignored, so they were left out of the
prettier check.

## Deviations from Plan

**1. [Rule 3 - Blocking] Staging the moved todo's deletion.** `git mv` had already staged the pending path's deletion,
so naming that path in `git add` failed with "pathspec did not match" (no commit was made). I staged the completed
path and the live-check path by name instead. The deletion was already in the index, and the commit contains exactly
A completed / D pending / M live-check. No other effect.

Otherwise the plan executed as written. No CLAUDE.md-driven adjustments were needed.

## Known Stubs

None.

## Not verified live

Whether the notification is on screen before the UAC secure desktop dims everything, and what the GOG uninstall prompt
names, need the operator at a Windows prompt. Both are items 6 and 7 of
`.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md`.

## Self-Check: PASSED

- FOUND: src/backend/storeManagers/gog/setup.ts (contains announceSetupElevation)
- FOUND: .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
- MISSING (intended): .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
- FOUND: commit b44e7f5ab, commit efe0213f9
