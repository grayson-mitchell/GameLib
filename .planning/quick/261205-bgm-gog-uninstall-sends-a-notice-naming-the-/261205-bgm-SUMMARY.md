---
phase: quick-261205-bgm
plan: 01
status: complete
subsystem: gog-install
tags: [gog, windows, uac, notification, uninstall, dlc, i18n]
requires:
  - quick 261205-arm (SETUP_PERMISSION_NOTICE_LEAD_MS, waitForPermissionNotice)
  - quick 261204-bjw (announceSetupElevation, D-A/D-C/D-D/D-F)
provides:
  - announceUninstallElevation and announceDlcRemovalElevation in gog/setup.ts
  - a gated notice plus the shared 3 s lead before the GOG uninstall's and each DLC uninstaller's UAC prompt
affects:
  - src/backend/storeManagers/gog/games.ts (uninstall Windows branch, update() DLC-removal loop)
tech-stack:
  added: []
  patterns:
    - one private sendPermissionNotice (try / notify / catch, text thunk inside the try) shared by all GOG permission notices
key-files:
  created:
    - .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
  modified:
    - src/backend/storeManagers/gog/setup.ts
    - src/backend/storeManagers/gog/games.ts
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
    - src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
  deleted:
    - .planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md (moved to completed/)
decisions:
  - "GOG uninstall on Windows sends a 'Windows will ask for permission' notice naming the game before its UAC prompt, only when unins000.exe exists (261205-bgm D-01)"
  - "Uninstall and DLC removal share 261205-arm's SETUP_PERMISSION_NOTICE_LEAD_MS and waitForPermissionNotice; no second mechanism; a throwing notice gets no wait (261205-bgm D-02)"
  - "Each DLC uninstaller an update launches gets its own notice and lead (261205-bgm D-04)"
metrics:
  duration: ~10 min
  completed: 2026-12-05
estimate:
  tokens: 60000
  tasks: 3
actuals:
  tokens: 10150
  tasks: 3
  commits: 5
plan_head_before: 9b7bb36fae9b3c77d662b484aab5dbb95d0b4103
plan_head_after: a3814ca02d24a4a92e4273b979c51347558b9d02
---

# Quick 261205-bgm Plan 01: GOG uninstall and DLC-removal permission notices Summary

On Windows, a GOG uninstall and each DLC uninstaller an update runs now send an OS notification ("Windows will ask
for permission", naming the game and saying the prompt may name Windows PowerShell), wait 261205-arm's shared 3 s
lead on the unref'd boot clock, then raise their unchanged elevated launch.

## What was built

- `setup.ts`: `announceUninstallElevation` and `announceDlcRemovalElevation` beside `announceSetupElevation`. All three
  are a single call of a private `sendPermissionNotice(deps, what, text)`, which holds the try / `notify` / catch with
  the string thunk evaluated inside the try. `announceSetupElevation`'s keys, defaults, return values and warning text
  (`Setup permission notice was not shown:`) are unchanged. The `SETUP_PERMISSION_NOTICE_LEAD_MS` doc comment says
  uninstall and DLC removal share the lead. No new timer.
- `games.ts`: `uninstall()`'s Windows branch and `update()`'s DLC loop (inside `if (isWindows)`) resolve
  `noticeTitle` with `resolveGameTitle`, then `if (announce…(this.deps, noticeTitle)) { await waitForPermissionNotice(this.deps) }`,
  then the unchanged `runElevatedSteps` call. The wine branches, guards, logging and kept-saves plan are untouched.
  `windowsElevation.ts` is untouched.
- Catalogue: `notify.gog.uninstallElevation.{title,body}` and `notify.gog.dlcRemovalElevation.{title,body}` written by
  `pnpm i18n`; `translation.json` unchanged. Presence baseline regenerated once (Task 2).

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | `a9a0166c1` | test(quick-261205-bgm): a GOG uninstall on Windows announces its permission prompt before raising it (RED) |
| 1 GREEN | `14689e1b7` | feat(quick-261205-bgm): a GOG uninstall sends a notice naming the game before its UAC prompt |
| 2 RED | `2546e5308` | test(quick-261205-bgm): removing a GOG DLC announces its permission prompt (RED) |
| 2 GREEN | `39d3a782e` | feat(quick-261205-bgm): removing a GOG DLC during an update announces each permission prompt |
| 3 | `a3814ca02` | docs(quick-261205-bgm): close the uninstall permission-notice todo and extend the Windows live check |

## Verification (all on this Windows machine)

- RED confirmed as the plan predicted: both helper cases `is not a function`; the order case got `spawn` only; the held
  case timed out on `armed`; the throwing-notice case passed vacuously. Task 2 RED: the two DLC helper cases
  `is not a function`.
- `setupFailure.test.ts`: 13 passed (9 at base).
- `uninstallSafety.test.ts`: 16 passed (13 at base); the three new `winIt` cases ran.
- All 14 files in `gog/__tests__/`: 191 passed, 3 failed. The 3 are the pre-existing Windows-local `gogImportGame.test.ts`
  `GOGGame.launch: comet on the process runner` cases, as at base.
- Seven source pins that read `gog/games.ts`: 148 passed, 1 failed, the pre-existing `runnerLaunchClass.test.ts`
  `T-88.2-29 … exactly the five launch sites name spawnClass` case, as at base.
- Grep / awk gates: each `if (announce…(this.deps, noticeTitle))` occurs once (comments stripped); both order gates
  exit 0; bare `setTimeout(` in `setup.ts` + `games.ts` = 0.
- `pnpm -s i18n --fail-on-update` exit 0 and `translation.json` unchanged; `"uninstallElevation":` and
  `"dlcRemovalElevation":` each 1 in `gamelib.json`.
- gamelib translation lint: `23520 findings, 0 hard failures` (96 hard failures at base). The baseline diff adds exactly
  six keys: this plan's four and l6w's `box.quit.gameRunningNamed` / `box.quit.gamesRunning`; the "extra keys" gate is 0.
- `pnpm -s codecheck`: only the pre-existing `AppleWikiInfo.bridgeRouteRefetch.test.tsx(262,17) TS2722` line (out of
  scope, from `8661743a0`); the other-lines count is 0.
- eslint over the touched TS files: exit 0, 0 errors. Warnings rose 40 to 44: the four new `i18next.t` calls each trip
  `import-x/no-named-as-default-member`, the same rule every existing `i18next.t` call in `setup.ts` trips (setup.ts
  went 9 to 13). No other rule changed.
- `npx prettier --check` over the four TS files and `meta/i18nCatalogPresenceBaseline.json`: pass.
  `public/locales/en/gamelib.json` and `.planning/` paths are prettier-ignored, so they were left out of the check.
- `pnpm -s find-deadcode`: PASS, 308 baselined.
- `pnpm -s planning-gates`: 12/12. The live-check todo's triage keys are bare, in order and consecutive, and it has seven
  items, including the program-location question.
- `git diff --stat 9b7bb36fa` touches exactly the plan's `files_modified` paths; `windowsElevation.ts`,
  `translation.json` and other locales are untouched. The only deletion is the pending todo's `git mv`.

## Deviations from Plan

None in behavior. Notes:

- eslint warning count is 44, not the 40 the plan measured at base. eslint exits 0, so the gate still passes. The
  increase is four `import-x/no-named-as-default-member` warnings on the new `i18next.t` calls, the existing pattern
  in `setup.ts`.
- Commit trailers use `Co-Authored-By: Claude Sonnet 5.5`, per the orchestrator's constraint, not the plan's
  `Claude Opus 5.5` line.
- Worked on `main` as the orchestrator directed (quick-task convention); the executor's protected-branch halt was not
  applied.
- The completed todo's `found_by` frontmatter line (138 columns) and the live-check todo's `title:` (137 columns, the
  plan's exact text) exceed the 120-column hand wrap. Both are single-line YAML values, left as is.

## Known Stubs

None.

## Not verified live

Whether the uninstall and DLC-removal banners are on screen before their UAC prompts, and the uninstall prompt's
program location (`powershell.exe` or `unins000.exe`). Owed by
`.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md` (items 4 to 7).

## Self-Check: PASSED

- FOUND: src/backend/storeManagers/gog/setup.ts (announceUninstallElevation, announceDlcRemovalElevation)
- FOUND: .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
- FOUND: commits a9a0166c1, 14689e1b7, 2546e5308, 39d3a782e, a3814ca02
