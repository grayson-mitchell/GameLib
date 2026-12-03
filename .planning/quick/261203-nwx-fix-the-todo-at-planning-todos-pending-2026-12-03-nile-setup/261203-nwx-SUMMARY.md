---
phase: quick-261203-nwx
plan: 01
status: complete
subsystem: nile (Amazon) Windows setup
tags: [nile, windows, powershell, post-install, setup, install-failure, i18n]
requires: [quick-261203-a4o literals in backend/utils/powershellLiteral.ts]
provides:
  - waiting post-install statement with a parseable result (nile/windowsPostInstall.ts)
  - ValidReturns judge, in-order runner, retry loop
  - setup() resolving NileSetupResult; askNileSetupRetry (Try again / Install anyway / Cancel)
  - withdrawNileInstallAfterSetupFailure in nile/games.ts
affects: [nile install(), storeManagers/index.ts prepareLaunch hook (awaits and ignores the result, unchanged)]
tech-stack:
  added: []
  patterns: [GOG 261129-21q retry/withdrawal model, frozen NO_FAILURES result constant, exported marker constants shared by builder and parser]
key-files:
  created:
    - src/backend/storeManagers/nile/__tests__/setupFailure.test.ts
    - .planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md
  modified:
    - src/backend/storeManagers/nile/windowsPostInstall.ts
    - src/backend/storeManagers/nile/setup.ts
    - src/backend/storeManagers/nile/games.ts
    - src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts
    - src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts
    - src/common/types/nile.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md (moved from pending/)
decisions:
  - "nile post-install waits on the program's own process (-PassThru + WaitForExit), not Start-Process -Wait: measured -Wait 21.5 s vs WaitForExit 0.7 s with a left-behind 20 s child"
  - "A program that did not start fails whatever ValidReturns lists; exit codes are judged against the publisher's integers, else 0/1638/1641/3010"
  - "AlwaysRun is read nowhere on purpose (setup runs every action after every install; no public definition)"
  - "A failed nile setup round asks Try again / Install anyway / Cancel (cancelId 2); Cancel withdraws the install and keeps the files"
metrics:
  duration: ~75 min
  completed: 2026-12-03
actuals:
  tokens: 20000
  tasks: 3
  commits: 5
plan_head_before: a4b46f797b64af5329e7c13679a219e7a938893c
plan_head_after: ec3e8dca9baa28ee0d8b8a82a6eb2a146809e61c
---

# Quick 261203-nwx: nile setup waits for its post-install programs and fails on a failed start — Summary

On Windows, each Amazon fuel.json post-install program now runs in turn and is waited for: the statement waits on the
program's own process, not on the background processes it leaves running. Each program's exit code is checked against
`ValidReturns`, or against 0/1638/1641/3010 when the action lists none. A program that does not start always counts as
a failure. Any failure opens a Try again / Install anyway / Cancel dialog. Cancel fails the install: the game is
withdrawn from nile's installed record and its downloaded files are kept.

## Commits

| Task | Commit | Type | What |
|------|--------|------|------|
| 1 RED | 14040d9b3 | test | any-OS builder/parser/judge/runner cases; win32 real-PowerShell wait, order, exit codes, missing program, left-behind child, install() withdrawal |
| 1 GREEN | 52894f3d4 | fix | waiting statement, `parsePostInstallResult`, `postInstallActionWorked`, `runPostInstallActions`, `NileSetupResult`, `withdrawNileInstallAfterSetupFailure`, shortcuts after setup |
| 2 RED | cfe0d0e92 | test | retry loop, three-button dialog, setup() with no PostInstall (`setupFailure.test.ts`) |
| 2 GREEN | d518de163 | feat | `runPostInstallActionsWithRetry`, `askNileSetupRetry`, four `box.nile.setupFailed.*` keys, presence baseline |
| 3 | ec3e8dca9 | docs | fuel.json field docs, todo moved to completed/ with Resolution, live-check todo filed |

## Hand-measured wait (Task 1, not a test)

Host: Windows 11, Windows PowerShell 5.1.26100. The probe program leaves a detached node child behind that sleeps 20 s,
then exits 0 at once.

| Statement | Run 1 | Run 2 | Left-behind child's late file when it returned |
|-----------|-------|-------|-----------------------------------------------|
| `Start-Process ... -Wait` | 21559 ms | 21524 ms | written (it waited for the child) |
| `Start-Process ... -PassThru; $p.Handle; $p.WaitForExit()` | 692 ms | 715 ms | not written (child still running) |

These numbers are also recorded in the `windowsPostInstall.ts` header.

## RED against the untouched source

**Task 1** (HEAD a4b46f797): 62 cases, 34 failed and 28 passed.

| Case(s) | Failed how |
|---------|------------|
| four-argv builder, no-args builder, no-`-Wait`/`-PassThru` case, try/catch case, `-WindowStyle Hidden` case | old statement text (bare `Start-Process ...`) |
| 9 `parsePostInstallResult`, 6 `postInstallActionWorked`, 5 `runPostInstallActions` | exports did not exist (`is not a function`) |
| win32: 1.5 s program's file exists when setup() resolves | `false`: setup() did not wait |
| win32: two actions run in order | ENOENT on `second.json`: setup() resolved before the second program wrote it |
| win32: exit 7/[0], 7/[0,7], 3010/none, 5/none; missing program; left-behind child | `undefined` instead of `{ blockingFailures }` |
| win32: install() with exit 7 under `ValidReturns: [0]` | resolved `done` instead of `error` |

The cases that passed at HEAD were the unchanged a4o quoting cases, the restated hostile-separator guard and the
install() `done` case. All are kept as guards.

**Task 2:** 16 cases in `setupFailure.test.ts`, 14 failed with `runPostInstallActionsWithRetry` / `askNileSetupRetry`
`is not a function`. 2 passed: the withdrawal case and the no-PostInstall `setup()` case, because both had landed with
Task 1.

## Tests actually run (this win32 host)

- Task 1 GREEN: `windowsPostInstall.test.ts` + `setupPostInstall.win32.test.ts` + `setupFailure.test.ts`: 64 passed.
- Regression suites: `powershellLiteral`, GOG `windowsElevation`, `setupElevation.win32`, `setupFailure`,
  `setup.engine`, `storeLaunchHooks`, `fakeHomeIsolation`: 69 passed, 0 failed.
- Task 2 GREEN: `setupFailure` (16), `windowsPostInstall` (42), `setupPostInstall.win32` (21: 11 a4o + 10 nwx),
  `setup.engine`, `storeLaunchHooks`, `fakeHomeIsolation`: 108 passed, 0 failed, 0 skipped.
- `pnpm codecheck`, `pnpm boundaries`, `pnpm backend-di-ceilings`, `pnpm find-deadcode` (308 baselined findings, none
  new), `pnpm lint` (production PASS, tests PASS), `pnpm planning-gates` 12/12: all pass.
- `pnpm i18n --fail-on-update` exit 0; `public/locales/en/translation.json` untouched; the gamelib translation lint
  exits 0 after the baseline regeneration.
- eslint: 0 errors over every `.ts` file written. The new warnings are one `import-x/no-named-as-default-member` on
  `i18next.init` in `setupFailure.test.ts`, the same pattern as the GOG test. `npx prettier --check` is clean over the
  `.ts` files and `meta/i18nCatalogPresenceBaseline.json`.
- After the runs, no `gl-nwx-*` or `gl-a4o-*` folder is left in `%TEMP%` and no `tool.exe` probe process is running.
  The win32 suite's `afterAll` asserts both.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The withdrawal case moved from Task 2 into Task 1's GREEN commit**
- **Found during:** Task 1 verify (`pnpm find-deadcode`)
- **Issue:** knip counts only test and source importers. `withdrawNileInstallAfterSetupFailure` is called only from
  `games.ts`, so its export was a new finding, and Task 1's verify requires find-deadcode green.
- **Fix:** created `setupFailure.test.ts` in Task 1 with the plan's Task 2 withdrawal case (stubs called in order, status
  `error`, files kept). This case therefore has no RED of its own: it passed in Task 2's RED run.
- **Commit:** 52894f3d4

**2. [Rule 3 - Blocking] The marker constants are used by the tests**
- **Issue:** knip also flagged `POST_INSTALL_EXIT_MARKER` / `POST_INSTALL_NONE_MARKER`, which only the module itself used.
- **Fix:** the parser tests import them, and one case pins their text.
- **Commit:** 52894f3d4

**3. [Plan miscount] Four new catalogue keys, not three**
- The plan's texts name four keys: `box.nile.setupFailed.title`, `.message`, `.retry` and `.keep`. `box.cancel` is
  reused. The baseline diff adds exactly those four keys to `missing` (48 locales each), so `totalPairs` goes from
  22848 to 23040 (+192), and `generatedAt` changes. Nothing else changed.

**4. [Lint] `import { t } from 'i18next'` in `nile/setup.ts`**
- `i18next.t(...)` (the GOG spelling) added five `import-x/no-named-as-default-member` warnings, so `setup.ts` uses the
  named `t`, as `nile/games.ts` already does. The real-i18next dialog cases pass with it.

**5. [Test strength] The win32 missing-program case asserts `dialogCalls === 1` once Task 2 asks**
- In Task 1 it asserted at most one call. Task 2 tightened it to exactly one.

### Execution host

The plan says "a quick-batch worktree". This item ran inline on the primary checkout on `main`, as the batch
orchestrator directed. The three unrelated modified files were never staged or touched. `git status` shows only them as
modified.

## Owed live checks

`.planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md` (severity medium, platform windows,
ready live-gate) covers what has not been run:
- a live Amazon install whose program asks for elevation: accept, decline then Try again, and Cancel;
- whether a non-elevated PowerShell reads an elevated program's exit code (unmeasured);
- a real redistributable returning 1638 or 3010 finishing as done.

CI jest is ubuntu-only, so it runs only the any-OS cases (`windowsPostInstall.test.ts`, `setupFailure.test.ts`).

## Threat Flags

None beyond the plan's register. No fuel.json value enters the statement outside an a4o literal: the restated separator
guard and the four a4o injection round trips pass. `HideWindow` only selects a constant switch, and `ValidReturns` never
enters the statement. `package.json`, `pnpm-lock.yaml` and `Cargo.lock` are unchanged (T-261203-nwx-SC).

## Known Stubs

None.

## Self-Check: PASSED

- Files: `windowsPostInstall.ts`, `setup.ts`, `games.ts`, the three nile test files, `common/types/nile.ts`, the completed
  todo and the live-check todo all exist. The old pending todo path is gone.
- Commits: 14040d9b3, 52894f3d4, cfe0d0e92, d518de163 and ec3e8dca9 are all in `git log`.
