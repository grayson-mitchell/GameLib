---
phase: quick-261229-c3f
plan: 01
subsystem: frontend
tags: [gog, install-tab, humble, settings, i18n]
status: complete
requires: []
provides:
  - "Change version… and the pinned state on the GOG Version row"
  - "Humble texts for a refresh that never succeeded"
  - "WinePrefix FAQ as a real link"
key-files:
  created:
    - src/frontend/screens/Game/ModifyInstallModal/GOG/versionChoice.ts
    - src/frontend/screens/Game/ModifyInstallModal/GOG/useGogInstallInfo.ts
    - src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/versionChoice.test.tsx
    - src/frontend/screens/Settings/components/__tests__/WinePrefix.test.tsx
  modified:
    - src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx
    - src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx
    - src/frontend/screens/Humble/Keys/index.tsx
    - src/frontend/screens/Humble/Keys/__tests__/index.test.tsx
    - src/frontend/components/UI/HumbleRefreshFailedNotice/index.tsx
    - src/frontend/components/UI/HumbleRefreshFailedNotice/__tests__/HumbleRefreshFailedNotice.test.tsx
    - src/frontend/screens/Settings/components/WinePrefix.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - meta/i18nForkTouchedFiles.json
    - meta/i18nGateScope.json
    - meta/__tests__/genI18nGateScope.test.ts
    - .claude/skills/sketch-findings-gamelib/references/game-page.md
actuals:
  tokens: 25200
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 460a86a9e3
plan_head_after: b2f0c56537
completed: 2026-12-29
---

# Quick 261229-c3f: Three small interface fixes Summary

A GOG game's version and beta channel are chosen on the Version row, which also shows the pin. Humble no longer speaks of older data when no refresh has succeeded. The WinePrefix FAQ line is a link.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | 858d9dd632 | Version choice moved to the Version row |
| 2 | 06c55b1f0e | Pinned text, greyed Update, update badge dropped on pinning |
| 3 | b2f0c56537 | Humble no-data texts, FAQ link |

The four "Additions from the plan check" are in: an unpinned game stays unpinned, a pinned game can always be unpinned, turning the switch on keeps the installed version, and each eslint run was its own command.

## Tests

New tests were seen to fail before each fix. The others in those runs hold what already worked.

| Task | Before the fix | After |
| ---- | -------------- | ----- |
| 1 | 17 failed, 4 passed | 154/154 (five files) |
| 2 | 10 failed, 24 passed | 162/162 (four files) |
| 3 | 6 failed, 73 passed | 83/83 (four files) |

- Whole Frontend project, after the Task 3 source changes: 7639/7639.
- `hardcodedStringGate.test.ts`: 178/178.
- `genI18nGateScope` and `gamelibCatalogParity`: 225 passed, 1 skipped.
- `codecheck` exit 0. `lint-translations:gamelib` 0 hard failures. `i18n-churn-guard` clean.
- eslint: 31 warnings against a limit of 35 (Game folders), 2 against 2 (Task 3 files). No errors.
- jest mock ceiling PASS (582 calls in 149 files), no new `jest.mock`. GameInfo narrowing ceiling PASS.
- The full jest suite is the orchestrator's, after the merge.

## Count changes, for the merge with the sign-in item

Add these to whatever the other item changed.

| Count | Before | After | Change |
| ----- | ------ | ----- | ------ |
| fork-touched files (`i18nForkTouchedFiles.json`, test pins) | 506 | 509 | +3 |
| gate scope files (`i18nGateScope.json`, test pins) | 381 | 384 | +3 |
| presence baseline `totalPairs` | 28272 | 28656 | +384 (8 keys, 48 locales) |

The three files are `ModifyInstallModal/GOG/{GameVersionModal.tsx,useGogInstallInfo.ts,versionChoice.ts}`. After the merge, regenerate the baseline and `i18nForkTouchedFiles.json` rather than hand-merging them.

New keys: `gamepage.installTab.{changeVersion,noVersions,pinned,pinnedOlder,pinnedTitle,reason.pinned}`, `humbleKeys.{refreshFailedBodyNoData,syncErrorNoData}`.

## Deviations from Plan

1. **[Rule 3] Generator order.** `gen-i18n-gate-scope` diffs `baseCommit..HEAD`, so staged files are not seen. It was run after the Task 1 commit, and that commit (mine, unpushed) was amended with the result.
2. **[Rule 3] Gate scope anchor.** `ModifyInstallModal/GOG/index.tsx` is not listed in `i18nGateScope.json`, so the three files sit, in sorted order, before `ModifyInstallModal/index.tsx`.
3. **[Rule 1] Channel with no builds.** A version left over from another channel is not sent with a channel that lists none.
4. **eslint limit.** The moved code first took the warning count over 35. Fixed with `void` on unawaited calls, a module-level list helper and fuller effect dependencies.
5. **Graph.** `graphify update .` was not run: `graphify-out/` is untracked and absent from this worktree.

No file outside `files_modified` was changed.

## Behaviour to know

As the plan specifies, Apply in the version dialog aims at the chosen version, else the newest listed. So on an unpinned game that is behind, opening Change version… and pressing Apply with nothing changed queues the update to the newest.

## Known Stubs

None.

## Live checks still open

Start with `pnpm tauri:dev`. None was run.

macOS (a GOG game with more than one version, installed as a Windows or macOS build):
1. Version row: Change version…, switch on, choose an older version, Apply. The update runs; the row reads "· pinned to an older version"; Update is greyed.
2. Refresh the library and restart: still pinned, and no update shown for the game.
3. Size row, Modify…: only Language and DLC (REDmod for Cyberpunk). Changing the language keeps the version.
4. Change version…, switch off, Apply: updates to the newest and reads "· up to date".
5. The row's four buttons wrap cleanly at the narrowest window width.
6. Wine prefix help of a game using Wine (not CrossOver): the last line is underlined; click and Enter open the page.

Windows: 1 to 5.

Linux: 6, and a GOG Linux build has no Change version… button.

Any OS, if the state can be had (first Humble refresh fails): the banner reads "Couldn't refresh — no refresh has succeeded yet".

## Self-Check: PASSED

The five created files exist and the three commits are in HEAD's history.
