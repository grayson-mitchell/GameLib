---
created: 2026-11-27T09:55:00Z
title: "Declined GOG setup UAC prompt still reports the install as successful"
area: gog-install
severity: medium
platform: windows
ready: code
files:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/games.ts
---

## Problem

Found in the 2026-11-27 live check of GOG Windows elevation (see the closed
`2026-11-20-gog-windows-elevation-live-check.md`, item 2). Reinstalling Balrum at 22:27:12 and
declining the single UAC prompt logged `Running 3 elevated steps under one prompt`, then
`[WARNING] Elevated step exited with code 1 stderrLength=476`, and no further prompts. GameLib then
showed an "installed" toast, and the store lists Balrum as installed with no unins000.exe and no
setup applied (no redists, no uninstaller).

The cause in code: `runElevatedSteps` returns `{ spawns, failed }`, and `runGogSetup` (setup.ts
~198) awaits it and ignores `failed`. Severity is medium: the game is marked installed without its
redists or its uninstaller, but reinstalling and accepting the prompt works around it.

## What to decide/do

A setup failure (`failed > 0`) should reach the install result, so the install is reported failed or
needs-setup with a retry, never "installed". Unit-testable with a spawnAsync stub that resolves with
code 1, which `windowsElevation.test.ts` already does for the steps. Confirm live by declining once.

## Resolution (quick 261129-21q, 2026-11-29)

**Cause.** `runGogSetup` awaited `runElevatedSteps` and dropped its `failed` count. `GOGGame.install()` had
already written the installed record before setup ran, and wrapped `setup()` in a try/catch that only logs, so it
returned `{ status: 'done' }` and the queue sent `Installation Finished`.

**Change.** `setup()` now resolves `{ failedElevatedSteps }` (0 on every path that elevates nothing or whose
launches all exit 0). The elevated flush in `runGogSetup` goes through the new `runElevatedStepsWithRetry`. When a
launch fails, `askSetupElevationRetry` shows a warning dialog naming the game with `Try again` and `Cancel`; Try again
re-runs the same queued steps under one more prompt. If the user cancels, `install()` returns `{ status: 'error' }`
and `withdrawInstallAfterSetupFailure` takes the installed record back out (store entry, `is_installed`, `install`,
`refreshInstalled`, `pushGameToLibrary`). The new strings are `gamelib:box.gog.setupElevationDeclined.*`, and the
`gamelib` presence baseline was regenerated for them.

**Decisions.**
- D-A: retry in place. The injected question keeps `windowsElevation.ts` free of UI and i18n. A retry re-runs every
  step, because the batch reports no per-step result and GOG's silent installers are re-runnable.
- D-B: both outcomes the todo offered are used, retry first, then fail. Cancel fails the install and withdraws the
  record, and no file is deleted: that is the state a failed gogdl download leaves, and Install again re-runs the
  download and the setup. Keeping the record would say installed while the toast says failed; deleting files would
  destroy a finished download.
- D-C: scope is the install result. `moveInstall`, `update` and the launch-time hook keep what they return (their
  files really did move or update); they only gain the dialog through the shared `runGogSetup`. A `setup()` that
  throws keeps the log-and-continue path.
- D-D: strings are under the `gamelib:` namespace with English defaults, the title is interpolated with
  `escapeValue: false` for the plain-text native dialog, and Cancel reuses `gamelib:box.cancel`.

**Verified.** Commit `120633869` (install fails and withdraws): `setupFailure`, `setupElevation.win32` and
`setup.engine` pass 16 of 16. Commit `c2ff44092` (retry): `windowsElevation.test.ts` 22 passed (16 before) and the
setup and uninstall suites 33 passed. The win32 cases ran on this Windows machine; CI is ubuntu and skips them, so
the cross-platform guard is `setupFailure.test.ts` and `windowsElevation.test.ts`. `pnpm i18n --fail-on-update`,
`find-deadcode` and `codecheck` exit 0, and the `gamelib` translation lint reports 0 hard failures.

**Not verified live.** The todo asks to confirm by declining once, which needs the operator at a Windows UAC prompt.
Filed as `.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md`. The sibling
`2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md` is a separate todo and is not closed here.
