---
phase: quick-261206-cqj
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
  - src/backend/storeManagers/steam/gameEngineDialogs.ts
  - src/backend/__tests__/plainTextInterpolationCensus.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts
  - src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts
  - src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - .planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md
autonomous: true
requirements:
  - "quick:261206-cqj"

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A Steam bridge launch whose wine process exits on its own with a non-zero exit code (or none) before the bottle process monitor ever matched a game process shows the `Game didn't start` notice, through the same `showEngineDialog` surface the launch deadline uses (OS notification plus an in-app MESSAGE dialog, tag `exited-before-start`). The body names the game and points to Settings > Logs"
    - "No notice when the game ran and then quit (`game-gone`), when the monitor gave up listing processes (`ps-unavailable`), when the user pressed Stop during Launching, when a second launch replaced this one, when the wine spawn rejected (reportLaunchFailure already tells the user), when the launch deadline fired (its own `did not start within N seconds` dialog already shows), when the launcher exited 0 (a hand-off to a process the monitor cannot see), or when a launch without Steam already pushed its needs-Steam notice"
    - "A launcher that hands off to a game process inside the install root is recorded as a match by launcherExited's final ps check and never reaches the fast-exit branch"
    - "The monitor's onStopped gets exactly one reason per terminal path: `game-gone`, `launcher-exited-before-match` or `ps-unavailable`. Supersede, stopBottleProcessMonitor and stopAll still fire no onStopped"
    - "A game title with an apostrophe shows as written in the notice body, not as `&#39;`"
    - "Bottled-Steam launches are unchanged (they pass no onStopped and never call launcherExited). Epic, GOG and Amazon launches do not use this monitor and are untouched"
    - "Todo item 3 is RESOLVED with quick 261206-cqj, item 2 stays open, and the frontmatter keeps `severity: medium`, `platform: macos`, `ready: live-gate` in that order"
  artifacts:
    - path: "src/backend/storeManagers/steam/bottleProcessMonitor.ts"
      provides: "BottleMonitorStopReason and the reason passed to onStopped on each terminal path"
      contains: "launcher-exited-before-match"
    - path: "src/backend/storeManagers/steam/gameBridgeWineLaunch.ts"
      provides: "reportExitedBeforeStartIfDue (the gate) and its call from the monitor's onStopped"
      contains: "reportExitedBeforeStartIfDue("
    - path: "src/backend/storeManagers/steam/gameEngineDialogs.ts"
      provides: "exitedBeforeStartText and notifyExitedBeforeStart (showEngineDialog, tag exited-before-start)"
      contains: "exited-before-start"
    - path: "src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts"
      provides: "the shown / not-shown matrix through a recording fake SteamGameHandle"
    - path: "public/locales/en/gamelib.json"
      provides: "the steam.engine.exitedBeforeStart catalog string"
      contains: "exitedBeforeStart"
    - path: ".planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md"
      provides: "item 3 RESOLVED, item 2 open"
      contains: "261206-cqj"
  key_links:
    - from: "src/backend/storeManagers/steam/bottleProcessMonitor.ts"
      to: "src/backend/storeManagers/steam/gameBridgeWineLaunch.ts"
      via: "launcherExited()'s no-match branch calls onStopped('launcher-exited-before-match'); fireBridgeWineLaunch's onStopped passes that reason on"
    - from: "src/backend/storeManagers/steam/gameBridgeWineLaunch.ts"
      to: "src/backend/storeManagers/steam/gameEngineDialogs.ts"
      via: "reportExitedBeforeStartIfDue -> notifyExitedBeforeStart -> showEngineDialog(..., 'exited-before-start')"
    - from: "src/backend/storeManagers/steam/gameEngineDialogs.ts"
      to: "public/locales/en/gamelib.json"
      via: "i18n key gamelib:steam.engine.exitedBeforeStart (title reuses gamelib:steam.engine.didntStart.title)"
---

<objective>
Tell the user when a Steam bridge launch dies before any game process appears. Today `bottleProcessMonitor`'s
`launcherExited()` no-match branch logs `launcher exited before any game process matched`, sends `done`, and Play flips
Launching -> Play with no message. This is item 3 of
`.planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md`.
It was found in the Gothic Remake relaunch incident (`.planning/debug/resolved/gothic-remake-relaunch-after-qu.md`):
the wine client exited 1 in under a second, and the operator could not tell that from "nothing happened".

Purpose: a launch that fails before it starts becomes a one-minute report ("<game> exited before it started; see the
log") instead of a silent flip, and it must never fire on a healthy launch.

Output: the monitor reports why it stopped. The bridge launch gates the notice on that reason and on the launch's own
state. The notice reuses the launch deadline's `Game didn't start` surface. Tests cover the fast-exit branch and every
legitimate exit. The todo is updated.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md
@.planning/debug/resolved/gothic-remake-relaunch-after-qu.md
@src/backend/storeManagers/steam/bottleProcessMonitor.ts
@src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
@src/backend/storeManagers/steam/gameEngineDialogs.ts

## Which paths reach the fast-exit branch (measured at planning, HEAD ba3b9c725)

The branch is `launcherExited()` in `bottleProcessMonitor.ts` (lines 604-633). It runs only when the monitor is
still live and nothing ever matched: one immediate ps check, then the info line, `sendTerminalDoneOnce`,
`fireStoppedOnce`, `clearEntry`.

- **Callers.** Only `gameBridgeWineLaunch.ts` calls `launcherExited()`, from both settlements of `winePromise`
  (lines ~720-750). `bottledSteam.ts:406` starts a `bottled-steam` monitor with no onStopped and never calls
  `launcherExited()`, so bottled Steam cannot take this branch. Epic, GOG and Amazon do not use this monitor (it has
  two callers, both Steam). The monitor is macOS-only (`if (!isMac) return null`), so on other hosts there is no
  branch to take.
- **Wine spawn rejected.** The rejection handler calls `clearLaunchRecord()`, then `reportLaunchFailure(error)`
  (which already tells the user), then `launcherExited()`. The record is gone by the time onStopped runs.
- **User Stop during Launching.** `bridge/bridgeStopProbe.ts` deletes the launch record first, then awaits
  `stopPerGameBridgeBottle` (wineserver -k), then calls `stopBottleProcessMonitor`. The kill can settle the wine
  promise and reach the branch before the monitor stop, but the record is already gone.
- **Superseding launch.** `startMonitor` runs `cancelMonitor` on the old entry, so `launcherExited()` is a no-op
  (`isLive()` false). The new launch also replaces the record.
- **Launch deadline.** `onBridgeLaunchDeadline` (`bridge/bridgeLaunchNotices.ts`) calls `stopBottleProcessMonitor`
  before it kills the bottle, then shows its own `Game didn't start` dialog. Two `await import`s come first, so
  `deadlineFired()` is checked as well.
- **App quit.** `stopAllBottleProcessMonitors` cancels silently. No onStopped.
- **Launcher hands off inside the install root, or the game relaunches itself.** CreateProcess has returned, so the
  child exists when the parent exits. `launcherExited()`'s final ps check matches it (`recordFirstMatch`) and the
  branch is never reached. Existing test: `launcherExited before any match but a game process exists records the
  match and does not stop`.
- **Launcher hands off outside the install root and exits.** The monitor can never see that process. The wrapper's
  exit code is the only signal. On the TCP route the wine client runs the exe itself (`steamBridgeLaunchCommandParts`
  = exe + args). On the DRM route the helper waits on the game and reads its code
  (`native/steam-bridge/steamclient-layer/helper/steam.c:198-199` WaitForSingleObject + GetExitCodeProcess). So the
  code is the game's or the launcher's. A clean hand-off exits 0. The Gothic failure exited 1: in the debug session's
  hand experiment, the stock CrossOver `wine` client exited 1 against the probe-warmed server. Gate:
  `wrapperCode !== 0`. As in `isAbnormalOverlayExit` (`bridge/overlay/overlayPolicy.ts`), an undefined code (signal,
  no numeric code) counts as abnormal.
- **Launch without Steam.** onStopped already pushes `direct-launch-needs-steam` (`reportDirectLaunchEarlyExit`)
  when the process is gone within 15 s. That is the same fast exit, and it must get one notice, not two.
- **Overlay abnormal exit.** `isAbnormalOverlayExit` returns false without `firstMatchAt`, so it never fires on this
  branch. No overlap.

onStopped already computes `endedOnItsOwn` (the launch record is still this launch's) **before** `clearLaunchRecord()`.
Its comment states the invariant this plan relies on: "Stop, a superseding launch, a wine rejection and the launch
deadline all clear or replace the record first, so only a self-exit is 'on its own'". `wrapperCode` is set in
`winePromise.then` before `handle?.launcherExited()` runs, so onStopped can read it on this path.

## Surface (discretion, recorded)

The notice reuses `showEngineDialog` (`gameEngineDialogs.ts`), the surface of the sibling outcome: the launch deadline's
`Game didn't start` (`onBridgeLaunchDeadline`). It sends an OS notification plus an in-app MESSAGE dialog with
display-ack logging. The title key is shared (`gamelib:steam.engine.didntStart.title`). The body points at the same
"Check the launch log (Settings > Logs)".

The bottom-right toast stack (sketch 006) was not used. Its kinds are closed and renderer-rendered
(`SteamEngineLaunchNotice`, `steamRequestNotice`), so a new kind would need Rust and renderer work. That would be a new
channel for an outcome that already has one. The raise in `showEngineDialog` steals nothing here, because no game
window ever opened.

## Repo gates this plan must keep green (measured at HEAD)

- `src/backend/__tests__/plainTextInterpolationCensus.test.ts`: an options-carrying `i18next.t` call in a steam file
  must be classified. `gameEngineDialogs.ts` is already in CENSUS, so the new body key joins its `plain` list. A call
  with only a default string is not options-carrying.
- `src/backend/__tests__/steamLaunchShimSchedule.test.ts`: every export of a *scheduled* file (one a row's `file:`
  names, e.g. `bridge/bridgeLaunchNotices.ts`) needs a row. `gameEngineDialogs.ts`, `gameBridgeWineLaunch.ts` and
  `bottleProcessMonitor.ts` are not scheduled files, so new exports there need no row. Do NOT add exports to any
  `bridge/` file.
- `src/backend/storeManagers/steam/__tests__/gamesModuleSurface.test.ts`: `gameBridgeWineLaunch` (rank 4) may import
  `./gameEngineDialogs` (rank 1). No re-exports.
- `meta/backendDiCeilings.cjs`: the jest.mock count is a shrink-only per-file ratchet, so the new test file uses no
  `jest.mock`. `src/backend/storeManagers/steam/__tests__/bridgeUserGameEnv.test.ts` already imports
  `../gameBridgeWineLaunch` with no mocks.
- `meta/i18nCatalogPresenceBaseline.json`: a new en key must be recorded as missing in the other 48 locales.
  Regenerate with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib` (precedent `39bb31c89`).
- `pnpm steam-line-ceiling`: 1000 lines per steam file. HEAD: gameBridgeWineLaunch.ts 770, bottleProcessMonitor.ts
  704.
- The backend jest project maps `i18next` to `src/backend/__mocks__/i18next.ts`, whose `t(key)` returns the key.
  `src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts` unmocks it and loads the real en catalog.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End-to-end fast-exit notice: the monitor reports why it stopped, the bridge launch gates on it, the "Game didn't start" dialog shows</name>
  <files>src/backend/storeManagers/steam/bottleProcessMonitor.ts, src/backend/storeManagers/steam/gameBridgeWineLaunch.ts, src/backend/storeManagers/steam/gameEngineDialogs.ts, src/backend/__tests__/plainTextInterpolationCensus.test.ts, src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts</files>
  <behavior>
    - reportExitedBeforeStartIfDue(handle, { reason: 'launcher-exited-before-match', endedOnItsOwn: true, deadlineFired: false, wrapperCode: 1, directEarlyExitReported: false }) returns true. The fake handle's deps.notifications.show is called once with { title: 'gamelib:steam.engine.didntStart.title', body: 'gamelib:steam.engine.exitedBeforeStart' } (key-echo mock), and deps.sendFrontendMessage is called once with 'showDialog' and type 'MESSAGE'
    - The existing bottleProcessMonitor suite stays green unchanged (51 passed). The reason argument is additive, and jest.fn() onStopped mocks ignore it
  </behavior>
  <action>
Wire one path end to end. Do not touch the deadline, Stop, the overlay exit logic or bottled Steam.

1. `src/backend/storeManagers/steam/bottleProcessMonitor.ts`:
   - Export `type BottleMonitorStopReason = 'game-gone' | 'launcher-exited-before-match' | 'ps-unavailable'`.
   - Change `onStopped` in `StartBottleProcessMonitorArgs` and `MonitorEntry` from `() => void` to
     `(reason: BottleMonitorStopReason) => void`.
   - Give `fireStoppedOnce` a third `reason` parameter and pass it to `entry.onStopped(reason)`.
   - Call sites: the ps give-up path passes `'ps-unavailable'`, the matched-gone branch passes `'game-gone'`, and the
     `launcherExited()` no-match branch passes `'launcher-exited-before-match'`.
   - Rewrite the stale `onStopped` doc comment. It still says it fires only when the matched set empties, which has
     been wrong since 51-23. It fires exactly once on each terminal path, with that path's reason, and never on
     supersede, stop or stopAll.
   - Keep the info line text `launcher exited before any game process matched — stopping` byte-identical (an existing
     test greps it). Keep the order `sendTerminalDoneOnce` -> `fireStoppedOnce` -> `clearEntry`.

2. `src/backend/storeManagers/steam/gameEngineDialogs.ts`:
   - Add an exported pure `exitedBeforeStartText(title: string): { title: string; body: string }`. The title is
     `i18next.t('gamelib:steam.engine.didntStart.title', "Game didn't start")`, the deadline's existing title key with
     no options. The body is `i18next.t('gamelib:steam.engine.exitedBeforeStart', '{{title}} exited before it started.
     Check the launch log (Settings > Logs).', ...)` with options `{ title, interpolation: { escapeValue: false } }`.
     It is plain text (OS notification plus MESSAGE frame), per the file's 261204-bjt rule.
   - Add an exported `notifyExitedBeforeStart(steamGame: SteamGameHandle): void`. It builds the text from
     `steamGame.getGameInfo().title` and calls `showEngineDialog(steamGame, text.title, text.body,
     'exited-before-start')`.
   - Give it a one-line doc comment saying it copies the launch deadline's surface (`onBridgeLaunchDeadline`).

3. `src/backend/__tests__/plainTextInterpolationCensus.test.ts`: add `'gamelib:steam.engine.exitedBeforeStart'` to the
   `plain` list of the `gameEngineDialogs.ts` CENSUS entry. Read the test's comparison first, and match its ordering
   rule if it has one.

4. `src/backend/storeManagers/steam/gameBridgeWineLaunch.ts`:
   - Imports: `import type { BottleMonitorStopReason } from './bottleProcessMonitor'`, and `notifyExitedBeforeStart`
     from `'./gameEngineDialogs'`.
   - Add an exported `reportExitedBeforeStartIfDue(steamGame: SteamGameHandle, facts: { reason:
     BottleMonitorStopReason; endedOnItsOwn: boolean; deadlineFired: boolean; wrapperCode: number | undefined;
     directEarlyExitReported: boolean }): boolean`.
     - When `reason` is not `'launcher-exited-before-match'`, return false and log nothing (a normal game exit must
       not log).
     - Otherwise find the first failing condition, in this order:
       - `!endedOnItsOwn` -> `not-own-exit` (Stop, a superseding launch or a wine rejection cleared or replaced the
         record).
       - `deadlineFired` -> `deadline` (its dialog already shows).
       - `directEarlyExitReported` -> `direct-launch-notice`.
       - `wrapperCode === 0` -> `clean-exit` (a launcher that handed off outside the install root).
     - On a failing condition, write one `logInfo` to `LogPrefix.Steam`:
       `SteamGame: appId <id> exited-before-start notice skipped (<cause>, wrapperCode=<code or none>)`. Return false.
     - Otherwise write one `logInfo`:
       `SteamGame: appId <id> exited before any game process matched (wrapperCode=<code or none>); showing the
       didn't-start notice`. Call `notifyExitedBeforeStart(steamGame)` and return true.
     - An undefined `wrapperCode` counts as abnormal, as in `isAbnormalOverlayExit`.
     - Wrap the notify call in try/catch with a `logWarning`: a notice must never change a launch's teardown.
   - In `fireBridgeWineLaunch`, change the monitor's `onStopped: () =>` to `onStopped: (reason) =>`.
     - Leave `endedOnItsOwn` computed first, as now.
     - Declare `let directEarlyExitReported = false` just before the existing `opts?.withoutSteam && endedOnItsOwn`
       block, and set it to true inside that block where `reportDirectLaunchEarlyExit` is fired.
     - Right after that block, before the `overlayInjected` block, call `reportExitedBeforeStartIfDue(steamGame, {
       reason, endedOnItsOwn, deadlineFired: deadlineFired(), wrapperCode, directEarlyExitReported })`.

5. Create `src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts` with no `jest.mock` (the
   backendDiCeilings jest.mock ratchet).
   - Import `reportExitedBeforeStartIfDue` from `'../gameBridgeWineLaunch'`, as `bridgeUserGameEnv.test.ts` does.
   - Build a recording fake handle: a literal cast through `unknown` to `SteamGameHandle`, with:
     - `appId: '1297900'` and `getGameInfo` returning `{ title: 'Gothic 1 Remake' }`;
     - `deps.notifications.show`: jest.fn;
     - `deps.appState.raiseMainWindow` and `deps.appState.raiseMainWindowForInAppDialog`: jest.fn;
     - `deps.dialogs.displayAcks.newId` returning a fixed id, and `deps.dialogs.displayAcks.track`: jest.fn;
     - `deps.sendFrontendMessage`: jest.fn returning true.
   - Add the one tracer case from `<behavior>`: the Gothic shape, wrapper code 1.
  </action>
  <verify>
    <automated>npx jest src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts 2>&1 | grep -aE '^Tests:'   # [HEAD: file absent; EXPECT: Tests: 1 passed, 1 total]</automated>
    <automated>for f in src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/__tests__/steamLaunchShimSchedule.test.ts src/backend/storeManagers/steam/__tests__/gamesModuleSurface.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts src/backend/storeManagers/steam/__tests__/bridgeUserGameEnv.test.ts; do npx jest "$f" 2>&1 | grep -aE '^Tests:'; done   # [HEAD: 51, 38, 33, 3, 35, 4 passed (bridgeUserGameEnv not measured); EXPECT: same counts for the first six, all passed, 0 failed in every line]</automated>
    <automated>grep -v '^\s*\*' src/backend/storeManagers/steam/bottleProcessMonitor.ts | grep -v '^\s*//' | grep -c "'launcher-exited-before-match'"; grep -v '^\s*\*' src/backend/storeManagers/steam/gameBridgeWineLaunch.ts | grep -v '^\s*//' | grep -c 'reportExitedBeforeStartIfDue('; grep -c "'exited-before-start'" src/backend/storeManagers/steam/gameEngineDialogs.ts; git diff --quiet src/backend/storeManagers/steam/bottledSteam.ts src/backend/storeManagers/steam/bridge/ && echo untouched   # [HEAD: 0; 0; 0; untouched. EXPECT: >=2 (union member + the launcherExited call); 2 (definition + the onStopped call); 1; untouched]</automated>
    <automated>pnpm codecheck && pnpm -s steam-line-ceiling && npx eslint src/backend/storeManagers/steam/bottleProcessMonitor.ts src/backend/storeManagers/steam/gameBridgeWineLaunch.ts src/backend/storeManagers/steam/gameEngineDialogs.ts src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts   # [EXPECT exit 0, eslint 0 errors]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/bottleProcessMonitor.ts src/backend/storeManagers/steam/gameBridgeWineLaunch.ts src/backend/storeManagers/steam/gameEngineDialogs.ts src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts   # all five report "ignored": false, "inferredParser": "typescript" (probed at planning) [EXPECT exit 0]</automated>
  </verify>
  <done>
- On a self-exit before any match, with a non-zero or missing wrapper code, the bridge launch calls
  `showEngineDialog(..., 'exited-before-start')` through `reportExitedBeforeStartIfDue`.
- The monitor passes its stop reason on all three terminal paths.
- The census, schedules, module-surface and monitor suites are green at their HEAD counts.
- codecheck, eslint, the line ceiling and prettier pass.
- No `bridge/` file and not `bottledSteam.ts` changed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The notice stays silent on every legitimate exit, the copy renders as written, and the catalog carries the key</name>
  <files>src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts, src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts, src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <behavior>
    - Monitor: launcherExited() with an empty ps calls onStopped once, with 'launcher-exited-before-match'
    - Monitor: a match, then an empty ps, calls onStopped once, with 'game-gone'
    - Monitor: 20 consecutive ps failures call onStopped once, with 'ps-unavailable' (after onUnavailable, as now)
    - Monitor, hand-off inside the install root: launcherExited() while a process under the install root is listed records the match, with no onStopped. A later empty ps calls onStopped with 'game-gone', never with 'launcher-exited-before-match'
    - Monitor, user Stop or deadline: stopBottleProcessMonitor() before launcherExited() means onStopped is never called
    - Monitor, superseded entry: launcherExited() on the old handle never calls onStopped
    - Reporter shown: wrapperCode 1, and wrapperCode undefined (killed by a signal). Each returns true and records one notifications.show and one showDialog frame
    - Reporter not shown: reason 'game-gone'; reason 'ps-unavailable'; endedOnItsOwn false (Stop, supersede, wine rejection); deadlineFired true; wrapperCode 0 (clean hand-off); directEarlyExitReported true. Each returns false, with notifications.show and sendFrontendMessage never called
    - Copy (real i18next over the en catalog): exitedBeforeStartText("Baldur's Gate 3 / Director's Cut") returns title "Game didn't start" and body "Baldur's Gate 3 / Director's Cut exited before it started. Check the launch log (Settings > Logs).", with no '&#'
  </behavior>
  <action>
Add the coverage that proves the gate fires only on a genuine "never started". Write the tests first. The
implementation from Task 1 should already satisfy them. If one fails, fix the implementation, not the test, unless the
test contradicts the enumeration in `<context>`.

1. `src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts`: add a `describe('stop reason
   (261206-cqj)', ...)` with the six monitor cases from `<behavior>`.
   - Reuse the file's helpers: `startBridge`, `spawnDeps`, `mockedSpawnAsync`, `flushMicrotasks`, `installPath`,
     `bottleDir`, `__stopAllBottleProcessMonitors`, and the fake-timer pattern.
   - Model the hand-off case on the existing `launcherExited before any match but a game process exists records the
     match and does not stop`.
   - Tighten the existing `launcherExited before any match with nothing running fires onStopped once and clears` to
     also assert `toHaveBeenCalledWith('launcher-exited-before-match')`.
   - Keep `jest.getTimerCount()` at 0 after each case.
   - Add no new `jest.mock`.

2. `src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts`: extend Task 1's file with the
   shown / not-shown matrix from `<behavior>`, one test per case, each with a fresh fake handle. Name each case after
   the real-world path it stands for, e.g. `user pressed Stop during Launching (record cleared first): no notice`.
   Still no `jest.mock`.

3. `src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts`: add a `describe` that drives the pure
   `exitedBeforeStartText` with the file's existing title constant `T`, under the real i18next init the file already
   does. Assert the exact body, the exact title, and the absence of `&#`. Update the header comment's list of driven
   functions.

4. `public/locales/en/gamelib.json`: hand-add `"exitedBeforeStart": "{{title}} exited before it started. Check the
   launch log (Settings > Logs)."` under `steam.engine`.
   - Place it alphabetically, between `"drmSwitchRefused"` and `"markerNewer"`, with the file's 4-space indent.
   - The string must equal the default in `gameEngineDialogs.ts` byte for byte.
   - Do not run `pnpm i18n`, which rewrites catalogs broadly.
   - This path is prettier-ignored, so match the surrounding wrap and key order by hand.

5. Regenerate the presence baseline with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`.
   - Then `git diff --stat meta/i18nCatalogPresenceBaseline.json` and read the diff. It should add only the
     `"steam.engine.exitedBeforeStart"` entry, listing the 48 non-en locales, plus the `generatedAt` and `totalPairs`
     updates. Nothing may be removed.
   - If anything else moved, stop and report it rather than committing it.

6. Run `graphify update .`. The output is gitignored and local only.
  </action>
  <verify>
    <automated>for f in src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts; do npx jest "$f" 2>&1 | grep -aE '^Tests:'; done   # [HEAD: 51 passed; absent; 4 passed. EXPECT: >=56 passed 0 failed; >=9 passed 0 failed; >=5 passed 0 failed]</automated>
    <automated>jq -r '.steam.engine.exitedBeforeStart' public/locales/en/gamelib.json; grep -c '"steam.engine.exitedBeforeStart"' meta/i18nCatalogPresenceBaseline.json; pnpm -s lint-translations:gamelib 2>&1 | tail -1   # [HEAD: null; 0; "lint-translations[gamelib]: 23520 findings, 0 hard failures" exit 0. EXPECT: {{title}} exited before it started. Check the launch log (Settings > Logs).; 1; 0 hard failures, exit 0]</automated>
    <automated>npx jest src/backend/__tests__/plainTextInterpolationCensus.test.ts 2>&1 | grep -aE '^Tests:'; npx eslint src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts   # [HEAD: 38 passed. EXPECT: 38 passed; eslint 0 errors]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/__tests__/bottleProcessMonitor.test.ts src/backend/storeManagers/steam/__tests__/bridgeExitedBeforeStart.test.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts meta/i18nCatalogPresenceBaseline.json   # the three tests report "ignored": false, "inferredParser": "typescript", and the baseline "ignored": false, "inferredParser": "json" (probed at planning). public/locales/en/gamelib.json is prettier-ignored ("ignored": true), so it is deliberately left out of this check: hand-matched to the surrounding corpus instead [EXPECT exit 0]</automated>
  </verify>
  <done>
- Every legitimate exit enumerated in `<context>` has a test proving no notice: Stop, supersede, wine rejection,
  deadline, game ran and quit, ps unavailable, clean hand-off outside the install root, hand-off inside it, and the
  direct-launch notice.
- The fast-exit cases prove the notice shows.
- The copy renders the title as written from the real en catalog.
- The baseline records the new key and nothing else.
- lint-translations:gamelib has 0 hard failures.
  </done>
</task>

<task type="auto">
  <name>Task 3: Mark todo item 3 RESOLVED (quick 261206-cqj), keep item 2 open</name>
  <files>.planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md</files>
  <action>
Edit the pending todo in place. It stays in `pending/` because item 2 is still open.

- **title:** now one gap left. Use: `Steam bridge relaunch after a probe, one gap left (DRM-mode gap fixed and the
  silent fast exit now notified, 2026-12-06): a built-in-engine (fallback) launch after the probe is unchecked`.
- **files:**
  - Mark the `bottleProcessMonitor.ts` entry `(item 3, RESOLVED in quick 261206-cqj; listed for reference only)`.
  - Add `src/backend/storeManagers/steam/gameBridgeWineLaunch.ts (item 3 fix: reportExitedBeforeStartIfDue, called
    from the monitor's onStopped; reference only)`.
- **Triage keys:** leave `severity: medium`, `platform: macos`, `ready: live-gate` exactly as they are, in that order.
  Item 2 still needs a live relaunch on a Staging-engine title on the Mac.
- **Body:**
  - Change "Item 1 is resolved (2026-12-06); items 2 and 3 remain open." to say items 1 and 3 are resolved and item 2
    remains open.
  - Rename the heading `### 3. The failure is silent to the user` to `### 3. The failure is silent to the user:
    RESOLVED 2026-12-06`.
  - Under the renamed heading, before the original paragraph (keep that paragraph for history), add a resolution
    paragraph. It must name quick `261206-cqj` and the Task 1 and Task 2 commit hashes, and cover:
    - what now shows: `Game didn't start` / "<title> exited before it started. Check the launch log (Settings >
      Logs).", through the deadline's `showEngineDialog` surface, tag `exited-before-start`;
    - the gate: the monitor's reason `launcher-exited-before-match`, a self-exit (the launch record is still this
      launch's), no deadline, no direct-launch notice, and a wrapper code that is not 0;
    - the legitimate paths it excludes, each pinned by a test in `bridgeExitedBeforeStart.test.ts` and
      `bottleProcessMonitor.test.ts`;
    - the caveat: not live-checked. The Gothic and Grim Dawn causes are fixed, so no current fast-exit repro exists,
      and the evidence is unit and source level only. A launcher that hands off outside the install root and exits
      non-zero would still show the notice.
- Item 2's text is unchanged.

This file is prettier-ignored (`"ignored": true`, probed at planning), so no formatter check applies. Match the
file's existing wrap by hand.
  </action>
  <verify>
    <automated>F=.planning/todos/pending/2026-12-03-steam-drm-relaunch-same-boot-runner-change-gate-skips-the-bottle-session-end.md; grep -nE '^(severity|platform|ready):' "$F"; grep -c '261206-cqj' "$F"; grep -c 'RESOLVED' "$F"; grep -c '^### 2\. Built-in-engine (fallback) launches after a probe$' "$F"   # [HEAD: lines 9-11 = severity: medium / platform: macos / ready: live-gate; 0; 1; 1. EXPECT: three consecutive lines in that order with those exact values; >=2; >=3; 1]</automated>
    <automated>pnpm -s planning-gates 2>&1 | tail -1   # [HEAD: "12/12 planning gates passed." EXPECT: 12/12 planning gates passed.]  (no prettier check: the todo path is prettier-ignored, "ignored": true)</automated>
  </verify>
  <done>
- Item 3 reads RESOLVED with quick 261206-cqj, its commits and the live caveat.
- Item 2 is unchanged and open.
- The three triage keys are intact and in order.
- `pnpm planning-gates` passes 12/12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| library data -> notice text | The game title (from the library or the store) is interpolated into a user-facing body |
| wine child -> launch teardown | The wrapper's exit code and timing (from a Windows process GameLib does not control) decide whether the notice shows |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-cqj-01 | Information disclosure | exitedBeforeStartText / notice body | low | mitigate | The body names only the game title (already shown in the library) and points to Settings > Logs. The wrapper code, paths, env and wine output go only into the log line (reportExitedBeforeStartIfDue) |
| T-cqj-02 | Tampering | title interpolation into the notice | low | mitigate | Plain-text surfaces only: OS notification and MESSAGE frame (a React text node). `escapeValue: false` per the plainTextInterpolationCensus rule. Never an ERROR frame (which decodes HTML) and never HTML. Pinned by the engineDialogPlainText test |
| T-cqj-03 | Denial of service | showEngineDialog raise and dialog per failed Play | low | accept | At most one per launch: fireStoppedOnce guards onStopped, and one Play makes one monitor. Only after a user-initiated Play that never produced a game window, so the raise steals focus from nothing. Same cadence as the deadline dialog and notifyCrossoverRequired ("shown on every blocked attempt") |
| T-cqj-04 | Repudiation | the notice decision | low | mitigate | Every fast-exit decision writes one info line, shown or `skipped (<cause>, wrapperCode=...)`, so a user report can be matched to the log |
| T-cqj-SC | Tampering | npm/pip/cargo installs | high | accept | No package-manager installs in this plan, so the legitimacy gate has nothing to check |
</threat_model>

<verification>
- Task 1 and Task 2 suites are green.
- The repo gates this plan touches are at or above their HEAD counts: census 38, steamLaunchShimSchedule 33,
  gamesModuleSurface 3, engineWineShimSchedule 35.
- `pnpm codecheck`, `pnpm -s steam-line-ceiling`, `pnpm -s lint-translations:gamelib` (0 hard failures) and
  `pnpm -s planning-gates` (12/12) pass.
- Scoped `npx prettier --check` passes over every non-ignored path written.
- `git diff --stat` touches only the `files_modified` paths. No `bridge/` file and not `bottledSteam.ts`.
- Not verified here: the notice live in the running app. No current repro exists, and the todo records this.
</verification>

<success_criteria>
- A Steam bridge game whose client dies before any process matches produces "Game didn't start" / "<title> exited
  before it started. Check the launch log (Settings > Logs)." instead of a silent Launching -> Play flip.
- None of the enumerated legitimate exits produces it, and each has a test.
- Todo item 3 is RESOLVED with 261206-cqj, item 2 is open, and the planning gates pass.
</success_criteria>

<output>
Create `.planning/quick/261206-cqj-notify-the-user-when-a-steam-bridge-laun/261206-cqj-SUMMARY.md` when done
</output>
