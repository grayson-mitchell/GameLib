---
phase: quick-261206-cqj
plan: 01
subsystem: steam-bridge-launch
tags: [steam, bridge, notice, bottleProcessMonitor, i18n]
status: complete
requirements: ["quick:261206-cqj"]
key-files:
  modified:
    - src/backend/storeManagers/steam/bottleProcessMonitor.ts
    - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
    - src/backend/storeManagers/steam/gameEngineDialogs.ts
    - src/backend/__tests__/plainTextInterpolationCensus.test.ts
    - src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts
    - src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md
  created:
    - src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts
commits: 3
plan_head_before: 79a973870648cf7b1ca468cde2cc656d25e47be7
plan_head_after: 743873fc0fade59ae7f95c3ab935f0ae6a79675b
actuals:
  tokens: 28000
  tasks: 3
  commits: 3
---

# Quick 261206-cqj: Steam bridge fast-exit notice

A Steam bridge launch whose wine process exits on its own before any game process matched now shows
`Game didn't start` / "<title> exited before it started. Check the launch log (Settings > Logs)." instead of a silent
Launching -> Play flip.

## What changed

- `bottleProcessMonitor.ts`: exported `BottleMonitorStopReason` (`game-gone`, `launcher-exited-before-match`,
  `ps-unavailable`). `onStopped` receives the reason of the one terminal path that fired. Supersede, stop and stopAll
  still fire nothing. Stale doc comment rewritten.
- `gameBridgeWineLaunch.ts`: `reportExitedBeforeStartIfDue` gates the notice on reason, self-exit, no deadline, no
  direct-launch notice and `wrapperCode !== 0` (undefined counts as abnormal). Every decision writes one info line.
  The notify call is try/caught.
- `gameEngineDialogs.ts`: `exitedBeforeStartText` (pure, plain text) and `notifyExitedBeforeStart` via `showEngineDialog`,
  tag `exited-before-start`, title shared with the launch deadline.
- `en/gamelib.json` gained `steam.engine.exitedBeforeStart`. The presence baseline records it missing in 48 locales
  (only that entry plus `generatedAt` and `totalPairs` moved).
- Todo item 3 marked RESOLVED, item 2 open, triage keys intact.

Commits: `ace985bfd` (Task 1), `75819723a` (Task 2), `743873fc0` (Task 3).

## Deviations from Plan

**1. [Rule 3 - Blocking] Census count assertion**
- `plainTextInterpolationCensus.test.ts` has a hard count assertion (`plain: 25`). Adding the key to the CENSUS list
  required bumping it to 26 (and its title). Committed with Task 1.

**2. [Test shape] Plan test-count expectation**
- The plan expected >=9 tests in `bridgeExitedBeforeStart.test.ts`; its own `<behavior>` enumerates 8 (1 tracer,
  1 signal case, 6 silent cases). All 8 are present and pass.
- `notifications.show` takes a second callbacks argument and `sendFrontendMessage` takes positional args
  (`'showDialog', title, message, type, ...`), so the tracer asserts `show.mock.calls[0][0]` and the positional type.

## Verification

- bottleProcessMonitor 57 passed (was 51), bridgeExitedBeforeStart 8, engineDialogPlainText 5, census 38,
  steamLaunchShimSchedule 33, gamesModuleSurface 3, engineWineShimSchedule 35, bridgeUserGameEnv 3.
- `pnpm codecheck`, `steam-line-ceiling`, eslint (0 errors), scoped prettier, `lint-translations:gamelib`
  (0 hard failures) and `planning-gates` (12/12) pass. No `bridge/` file or `bottledSteam.ts` changed.
- `pnpm build:sidecar` run (`build/main/sidecar.js` contains `exited-before-start`); `graphify update .` run.
- Not live-checked: no current fast-exit repro exists (recorded in the todo).

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Commits `ace985bfd`, `75819723a`, `743873fc0` are ancestors of HEAD; the created test file and SUMMARY exist.
