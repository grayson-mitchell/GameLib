---
created: 2026-12-04T23:00:00Z
title: "The install stall watchdog fails a GOG install while its Setup didn't finish dialog waits for an answer"
area: downloads
severity: medium
platform: windows
ready: code
files:
  - src/backend/downloadmanager/utils.ts
  - src/backend/downloadmanager/installStallWatchdog.ts
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/windowsElevation.ts
  - src/backend/storeManagers/gog/games.ts
  - src/backend/storeManagers/nile/setup.ts
  - src/backend/storeManagers/nile/games.ts
found_by: 'The 2026-12-04 Windows live check of 2026-11-29-gog-declined-setup-retry-live-check.md, recorded by quick 261204-vo6'
---

## Problem

Found during the 2026-12-04 Windows live check (first run of item 1), installing Balrum (GOG id 1769415595) in
`pnpm tauri:dev`. Log: `%LOCALAPPDATA%\GameLib\logs\gamelib.log`.

- 21:33:47: the UAC prompt was declined, `Elevated step exited with code 1`, then `Elevated steps failed, asking
  whether to retry`. The `Setup didn't finish` dialog opened and was left unanswered.
- 21:41:38, with the dialog still open: `Stall watchdog tripped for 1769415595 but no abort controller is registered
  — nothing could be signalled`, `Installation of 1769415595 failed with: install stalled — no progress observed for
  480s (no-progress bound 8m)`, `No in-flight download to abort ...`, `Installation of 1769415595 failed!`, and a
  Balrum failure notification.
- 21:43:34: the operator pressed Cancel. Setup was not marked installed and the files were left in place.

The user was still being asked a question when GameLib told them the install had failed.

## Cause

`installQueueElement` wraps the whole `library[runner].getGame(appName).install(...)` in `withStallTimeout`
(`src/backend/downloadmanager/utils.ts` ~L262) with `INSTALL_NO_PROGRESS_TIMEOUT_MS` = 8 minutes
(`installStallWatchdog.ts:44`). On Windows, GOG `install()` (`gog/games.ts` ~L425) awaits `setup()` (~L583), whose
flush awaits `runElevatedStepsWithRetry` with `askSetupElevationRetry` as its question (`gog/setup.ts` ~L287,
~L186; `windowsElevation.ts` ~L188). Nothing emits `progressUpdate-<appName>` during the UAC prompt, the elevated
steps or the dialog, so that time counts as no download progress.

At the trip no abort controller is registered (the CLI runners register one only while a runner command is spawned,
per the watchdog's doc comment), so the watchdog cannot stop the setup: it only reports failure, and the wrapped
install promise keeps running. The stall reason shown to the user, "No download progress for 8 minutes — the install
was stopped" (`gamelib:box.error.install.stalled`, utils.ts stall branch ~L304-321), is wrong on both counts here:
there was no download to progress and nothing was stopped.

## Nile runs its retry dialog inside the same watchdog

Established by reading the code on 2026-12-04, not observed live. Nile `install()` (`nile/games.ts` ~L303) awaits
`setup()` (~L346) on Windows, and `nile/setup.ts` passes `askNileSetupRetry` (~L63, Try again / Install anyway /
Cancel, quick 261203-nwx) to `runPostInstallActionsWithRetry` (~L248-253), inside the same watchdog-wrapped
`.install()` call.

The update path is not affected: `updateQueueElement` awaits `.update()` at utils.ts ~L517 with no watchdog, and
utils.ts ~L262 is the only non-test `withStallTimeout` call site, so a GOG update's retry dialog (live-check item 5's
path) is outside it.

## Consequences (reasoned from code, not observed live)

1. GOG `install()` writes the installed record (`gog/games.ts` ~L570-575) before setup runs, so between the trip and
   the user's answer the store lists the game as installed while the download manager has already reported the
   install failed.
2. Choosing Try again after the trip runs setup, and `install()` then resolves `done` to a promise nobody awaits: the
   game ends installed with setup applied, after the download manager and its notification said it failed.
3. Cancel after the trip (observed at 21:43:34) withdraws the record and keeps the files.
4. To check at fix time: whether the download queue starts its next element while the dialog is still open.

## Fix direction

Options for the fixer to weigh; none is decided here.

- (a) Let the wrapped install tell the watchdog it is waiting on the user, suspending the no-progress window around
  the elevated launch and the retry question and re-arming it after.
- (b) Move setup and its retry question out of the watchdog-wrapped call, since the watchdog guards download
  progress and setup is not a download.

Do not fake progress events to keep it alive: the watchdog re-arms on an advance in `percent` or `bytes`, so a
keepalive would misreport progress. Steam and the other runners' stall behaviour must not change.

## Done when

- A GOG install on Windows whose setup waits on the UAC prompt or the `Setup didn't finish` dialog is not failed by
  the stall watchdog, however long the user takes.
- Try again after more than 8 minutes ends in one consistent result: installed, a finished toast, no earlier failure
  notice.
- A genuine download stall still trips at 8 minutes.
- Nile's dialog gets the same treatment, or this todo's resolution records why not.
- A fake-timer test holds an `install()` on a pending question past `INSTALL_NO_PROGRESS_TIMEOUT_MS` and asserts no
  trip.

## Links

- The closed live check: `.planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md`
- Quick 261204-vo6 (recorded it)
- Quick 261129-21q (added the GOG retry dialog)
- Quick 261203-nwx (added the Nile one)
