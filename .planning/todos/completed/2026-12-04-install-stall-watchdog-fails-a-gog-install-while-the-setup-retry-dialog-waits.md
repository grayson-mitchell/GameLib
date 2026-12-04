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

## Resolution (quick 261205-cdu, 2026-12-05)

**Cause.** Confirmed as stated above. `installQueueElement` wraps the whole `install()` in `withStallTimeout`, and GOG
and Nile setup wait on the user inside it (UAC prompts and the `Setup didn't finish` question) with no progress event,
so the wait counted as no download progress. No abort controller is registered during setup, so the trip stopped
nothing: it only reported a failure while the question was still open.

**Change.** `src/backend/downloadmanager/installStallWatchdog.ts` exports `whileAwaitingUser(deps, appName, wait)`,
which emits the new typed `installAwaitingUser-<appName>` event (`backend_events.ts`, payload `awaiting: boolean`)
`true` before the wait and `false` in a finally. `withStallTimeout` listens for it beside `progressUpdate-<appName>`:
the first open wait clears the timer and no timer exists while paused; a depth counter covers overlapping waits and an
unmatched `false` is ignored; when the last wait ends the full window re-arms through the existing unref'd `rearm()`.
A progress advance during a wait updates the last seen percent and bytes but arms nothing. No progress is fabricated.
`gog/setup.ts` exports `flushElevatedSetupSteps`, which wraps the notice, its lead, every elevated launch and every
question; `runGogSetup`'s finally calls it after the unchanged `redist` status update. `nile/setup.ts` exports
`runNileWindowsPostInstall`, which wraps `runPostInstallActionsWithRetry` with `askNileSetupRetry`; `runNileSetup`'s
Windows branch returns it. The two log lines (`LogPrefix.DownloadManager`, info) are:

- `Stall watchdog paused for <appName>: the install is waiting on the user`
- `Stall watchdog re-armed for <appName> after <N>s waiting on the user`

**Decisions.**
- D-01: option (a), not (b). Moving setup out of the wrapped `install()` would change the `InstallResult` / `install()`
  contract all five library managers share (or add a continuation every caller must run), would unbound setup's
  non-interactive work too, and would give `installQueueElement` a second unguarded await per runner. (a) touches only
  the spans that wait on a person, and Steam, legendary and sideload never emit the event.
- D-02: the channel is a separate typed event on the boot's event bus, emitted only by `whileAwaitingUser`, not a
  progress event. It never touches percent or bytes; the pause holds no timer; the end is in a finally.
- D-03: the GOG span is the whole elevated flush (notice, lead, every UAC prompt and elevated launch, which share one
  `Start-Process -Wait` spawn, and every question). Steps run without elevation during collection stay guarded.
- D-04: Nile gets the same treatment over its whole Windows post-install run, because each program can raise its own
  UAC prompt and the question waits on the user. The wine branch is unchanged.
- D-05: accepted consequence. A setup program that hangs inside a paused span is no longer reported as a stall. The
  old report was false anyway: no abort controller exists during setup, so the trip stopped nothing and the install
  kept running. The dialog's Cancel is still the way out.
- D-06: the Windows live re-run is owed by item 8 of the pending live check below, on the same Balrum install. No new
  todo.

**Consequence 4 answered.** `downloadqueue.ts` awaits `installQueueElement` before it takes the next element. Before
the fix the trip settled the element, so the next one could start while the dialog was still open. Now the element
stays pending until the answer; the first `utils.test.ts` 261205-cdu case pins that pending state past two windows.

**Done when.**
- Not failed while setup waits, however long: `utils.test.ts` "a question held past the window, then Try again"
  (C1) and `gog/__tests__/setupFailure.test.ts` "pauses the stall watchdog from before the notice until after the last
  answer" (G1).
- Try again after more than 8 minutes ends in one consistent result: C1 asserts one `done` status update, no stall
  log and no failure dialog before the answer. The finished toast is `processNotification`'s `done` branch, unchanged.
- A genuine download stall still trips at 8 minutes: `utils.test.ts` control case (C3, gog) and
  `installStallWatchdog.test.ts` "with no wait, a genuine stall trips at exactly the window" (W2).
- Nile gets the same treatment: `nile/__tests__/setupFailure.test.ts` 261205-cdu cases (N1 to N3).
- A fake-timer test holds an install on a pending question past `INSTALL_NO_PROGRESS_TIMEOUT_MS`: C1 (two windows plus
  a minute) and W1 (three windows at the watchdog level).

**Verified.** Commits `5bab22b30` (RED), `ef9cad392` (GREEN, watchdog and GOG), `5d5682e1e` (RED) and `9dc6e9f6c`
(GREEN, Nile). `utils.test.ts` passes 57 (54 before); `gog/__tests__/setupFailure.test.ts` 16 (13 before);
`installStallWatchdog.test.ts` 22 (15 before); `nile/__tests__/setupFailure.test.ts` 19 (16 before), with
`windowsPostInstall.test.ts` alongside 61 in all; `installStallWatchdog.test.ts` with `windowsElevation.test.ts` 39 at
the GOG GREEN. The nine collateral suites pass 323. Greps: one `await flushElevatedSetupSteps(` and one
`runElevatedStepsWithRetry(deps, elevated` in `gog/setup.ts`; one `setTimeout(` and one `unref?.()` in the watchdog,
which imports nothing from `storeManagers`; one `return runNileWindowsPostInstall(` and one
`runPostInstallActionsWithRetry(` in `nile/setup.ts`; no bare `setTimeout(` in either setup file; the event and helper
appear only in `backend_events.ts`, `installStallWatchdog.ts`, `gog/setup.ts` and `nile/setup.ts`. `codecheck` shows
only the pre-existing `AppleWikiInfo.bridgeRouteRefetch.test.tsx` TS2722 line; eslint 0 errors; prettier clean;
`find-deadcode` PASS at 308 baselined; `planning-gates` 12/12.

**Not verified live.** The Windows run (a declined prompt, the question left open past 8 minutes, then Try again) is
owed by item 8 of `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`.
