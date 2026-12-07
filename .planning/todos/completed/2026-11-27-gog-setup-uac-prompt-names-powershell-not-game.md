---
created: 2026-11-27T09:55:00Z
title: "GOG setup's single UAC prompt names Windows PowerShell, not the game"
area: gog-install
severity: minor
platform: windows
ready: code
files:
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/setup.ts
---

## Problem

Found in the 2026-11-27 live check of GOG Windows elevation. The single setup UAC prompt names
"Windows PowerShell", which the operator found "bit unclear that is the game install". This is the
trade-off recorded in the closed `2026-11-20-gog-windows-elevation-live-check.md`: batching the
steps under one prompt shows PowerShell with an encoded command instead of each installer's own
name.

## Idea

Show a GameLib notice just before the prompt, such as "Windows will ask for permission to finish
installing <game>", through the existing notice or toast path, with the string in the gamelib locale
namespace. Consider the same for the uninstall prompt. Note that `public/locales/` is
prettier-ignored shipped source.

## Resolution (quick 261204-bjw, 2026-12-04)

**Cause.** Quick 261120-uzn batched setup's elevated steps (script interpreter, support executables, redists) under
one UAC prompt, and PowerShell runs that batch, so the prompt names "Windows PowerShell". Nothing in GameLib said the
prompt was coming or what it was for.

**Change.** `announceSetupElevation` in `src/backend/storeManagers/gog/setup.ts` sends one OS notification through
`notify()` (`backend/dialog/dialog`). `runGogSetup` calls it once in its elevated flush, after the redist status update
and immediately before `runElevatedStepsWithRetry`. The title is `Windows will ask for permission` and the body is
`GameLib needs it to finish setting up {{title}}. The prompt may name Windows PowerShell, which runs the setup.` The
keys are `gamelib:notify.gog.setupElevation.title` and `gamelib:notify.gog.setupElevation.body`, written by
`pnpm i18n`, and the `gamelib` presence baseline was regenerated (23136 to 23232 pairs). The single prompt is kept.

**Decisions.**
- D-A: an OS notification, not an in-app toast. Setup runs at the end of a download, often with GameLib in the
  background, and the UAC prompt reaches the user wherever they are; an in-app toast shows only inside GameLib's
  window. It is the path the same install's `Installation Finished` / `Installation Failed` toasts already take, and
  an in-app notice would need a new message channel, IPC schema, preload hook, store and component for one line.
- D-B: one notice per flush, worded "setting up". Single-step setups and the oversized-batch fallback get it too.
  It is not repeated on Try again, because the retry dialog already says to choose Yes when Windows PowerShell asks.
  "Setting up", not "installing", because `setup()` also runs from `moveInstall()` and `update()`. No delay is added
  before the prompt.
- D-C: best effort. The call sits in the finally that flushes the elevated queue, so a throw is caught and logged with
  a fixed message and the error's message only; the elevated steps and `failedElevatedSteps` are unchanged.
  `windowsElevation.ts` stays free of UI and i18n.
- D-D: plain text, so both `i18next.t` calls pass `interpolation: { escapeValue: false }` and a title with `&` or `'`
  shows as written.
- D-E: uninstall is not changed. GOG uninstall elevates one step directly (`Start-Process -FilePath <unins000.exe>
  -Verb RunAs`), so its prompt should name the uninstaller, not Windows PowerShell, and it follows the user's own
  Uninstall click and GameLib's confirmation, so the context is already on screen. DLC removal during update takes
  the same single-step path. If the live check finds the uninstall prompt names Windows PowerShell, or nothing a user
  would connect with the game, that reopens this as a new todo for an uninstall notice.
- D-F: the strings live in the `gamelib` namespace with English defaults; `translation.json` is unchanged.

**Verified.** Commit `b44e7f5ab`. `setupFailure`, `setupElevation.win32`, `setup.engine` and `windowsElevation`
pass 48 of 48 (44 before); `setupFailure.test.ts` alone passes 7 (5 before); `uninstallSafety.test.ts` still passes
13; `plainTextInterpolationCensus.test.ts` still passes 44. The win32 cases (the notice precedes the one elevated
spawn, is sent once across Try again, and is absent when nothing is elevated) ran on this Windows machine; CI is
ubuntu and skips them, so the cross-platform guard is `setupFailure.test.ts` (the unescaped title and the swallowed
throw). `pnpm i18n --fail-on-update`, `find-deadcode` (308 baselined), `codecheck` and both lint scopes exit 0, and
the `gamelib` translation lint reports 0 hard failures.

**Not verified live.** Two things need the operator at a Windows UAC prompt: whether the notification is on screen
before the prompt dims the desktop (Focus Assist can also hold it), and what the uninstall prompt actually names.
Both are added to `.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md` as items 6 and 7.
