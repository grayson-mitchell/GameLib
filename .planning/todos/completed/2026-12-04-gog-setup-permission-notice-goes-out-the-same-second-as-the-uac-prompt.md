---
created: 2026-12-04T23:00:00Z
title: "The GOG setup permission notice goes out the same second as the UAC prompt, so it is not seen before the desktop dims"
area: gog-install
severity: minor
platform: windows
ready: code
files:
  - src/backend/storeManagers/gog/setup.ts
found_by: 'Item 6 of the 2026-12-04 Windows live check of 2026-11-29-gog-declined-setup-retry-live-check.md, recorded by quick 261204-vo6'
---

## Problem

In the 2026-12-04 Windows live check (Balrum, GOG id 1769415595, `pnpm tauri:dev`), the `Windows will ask for
permission` notification was handed off at 21:33:40, the same second as `Running 3 elevated steps under one prompt`.
It reached Windows (the operator found it in the notification center, stamped 9:33 pm) but was not seen before the
UAC prompt dimmed the desktop. Whether a banner showed after the prompt or Focus Assist held it was not determined.
Try again raised no second notification (one at 21:45:12, none at the 21:45:25 retry), as D-B intends.

The logged time is the hand-off to Windows, not when a banner was displayed.

## Background

Quick 261204-bjw added `announceSetupElevation` (`gog/setup.ts` ~L222), called once in the elevated flush of
`runGogSetup` immediately before `runElevatedStepsWithRetry` (~L287), fire-and-forget through `notify()`. Its D-B
chose no delay before the prompt. The live check's item 6 said to file this todo if the notice was never seen before
the prompt, which reopens that part of D-B. D-A (an OS notification, because setup often runs with GameLib in the
background) is not reopened.

## Fix direction

Options for the fixer to weigh; none is decided here.

- (a) A short, bounded wait between the notice and the first elevated spawn, only before the first prompt, never
  before a Try again (the dialog is the notice there, per D-B). This code runs in the Node sidecar, so any timer must
  follow the sidecar exit contract in gamelib-conventions: `unref()` it and keep it bounded. The wait also counts
  against the install stall window of
  `2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md` (seconds against 8
  minutes).
- (b) Send the notice earlier in `runGogSetup`, when the elevated steps are first queued, so the gap comes from real
  work rather than a sleep.

No ordering helps if Focus Assist holds the notice; the retry dialog's wording stays the fallback.

## Done when

- A test pins the order: notice, then the gap, then the one elevated spawn; and no gap and no second notice on Try
  again.
- A Windows live run shows the banner on screen before the UAC prompt dims the desktop.

## Links

- The closed live check: `.planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md` (item 6)
- Quick 261204-vo6 (recorded it)
- Quick 261204-bjw (D-A, D-B)
- `.planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md`

## Resolution (quick 261205-arm, 2026-12-05)

**Cause.** `runGogSetup` handed the notice to Windows immediately before `runElevatedStepsWithRetry`, and PowerShell
reached the UAC secure desktop within the same second, so the banner had no time on screen before the desktop dimmed.

**Change.** Option (a). `src/backend/storeManagers/gog/setup.ts` exports `SETUP_PERMISSION_NOTICE_LEAD_MS` (3000 ms)
and `waitForPermissionNotice`, which resolves through `deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)`
on the injected boot clock; `SetupDeps` now picks `clock`, which every `setup()` caller already passes in `this.deps`.
`announceSetupElevation` returns whether the notice went out, and `runGogSetup` waits only then, in its elevated flush,
before the first prompt. The elevated steps, the single prompt, the retry dialog and every string are unchanged.

**Why (a), not (b).** On Windows, between the first queued step and the flush, `collectGogSetupSteps` only reads local
files (at most an `existsSync`, one `readFile` and `JSON.parse` of the redist manifest) and pushes onto an array, so
sending the notice when the steps are first queued buys milliseconds, not the seconds a banner needs. Sending it any
earlier (at the top of `runGogSetup`, or before `setup()` in `GOGGame.install`) announces a prompt that may never come:
with nothing to elevate there is no prompt, and no notice goes out then. A combination (send early, pad the rest) is
all padding in practice.

**Decisions.**
- D-02: the wait runs on the boot clock with no timer options, so the clock unrefs it (Phase 66 D-04) and it never
  holds the sidecar's event loop. A quit during the wait drains the sidecar, and no prompt is raised after GameLib has
  gone. It is one constant-bounded timer during an install's setup, not boot work.
- D-03: 3 s is long enough for the banner to slide in and its title to be read, and under Windows' default 5 s display,
  so the banner is still up when the prompt dims the desktop. It is a judgment, not a measurement; the live check
  confirms or retunes it. The tests bound the constant at 5000 ms or less.
- D-04: the gap belongs to the notice. A notice that throws gets no wait. The wait sits before the retrying runner,
  and Try again runs inside it, so a retry gets no second notice and no second wait, which keeps bjw's D-B. Only D-B's
  "no delay added" clause is reopened; D-A (an OS notification, not an in-app toast) is unchanged.

**Stall window.** The 3 s counts inside the 8-minute no-progress window of
`2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md` (0.6% of it). That todo
is unchanged.

**Verified.** Commits `4942cd8b4` (RED) and `fb27c808a` (GREEN). `setupFailure.test.ts` passes 9 (7 before);
`setupFailure`, `setupElevation.win32`, `setup.engine` and `windowsElevation` pass 52 of 52 (48 before); all 14 files in
`gog/__tests__/` pass 184 with the same 3 pre-existing Windows-local `gogImportGame` comet failures. The win32 order
cases (notice, gap, spawn; the spawn held until the lead elapses; no second notice or gap on Try again; no gap when the
notice throws; nothing elevated, no notice and no gap) ran on this Windows machine. CI is ubuntu and skips them, so the
CI-run guard is `setupFailure.test.ts`: the lead's bound, the wait resolving only after the lead on one timer with no
keep-alive reason, and `announceSetupElevation`'s return value. `find-deadcode` (308 baselined), eslint (0 errors) and
prettier pass on the three files.

**Not verified live.** Whether the banner is on screen before the UAC prompt dims the desktop. That is owed by
`.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`.
