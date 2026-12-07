---
phase: quick-261205-cdu
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/backend_events.ts
  - src/backend/downloadmanager/installStallWatchdog.ts
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
  - src/backend/downloadmanager/__tests__/utils.test.ts
  - src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts
  - src/backend/storeManagers/nile/setup.ts
  - src/backend/storeManagers/nile/__tests__/setupFailure.test.ts
  - .planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md
  - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
files_deleted:
  - .planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md
autonomous: true
requirements:
  - "quick:261205-cdu"

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "While a GOG install's setup is in its elevated flush (the permission notice, its lead, every UAC prompt and elevated launch, and every `Setup didn't finish` question), the install stall watchdog has no timer armed and cannot trip, however long the user takes (D-01, D-02, D-03)"
    - "When that wait ends, the watchdog re-arms the full `INSTALL_NO_PROGRESS_TIMEOUT_MS` window, so anything after the wait is guarded again (D-02)"
    - "An install held on a pending question for more than 8 minutes of fake time, then answered Try again, settles `installQueueElement` exactly once, as `done`, with no stall log line and no failure dialog before the answer. The queue element stays pending throughout, so the queue does not start the next element while the dialog is open (D-01)"
    - "A genuine download stall (no progress, no wait) still trips at `INSTALL_NO_PROGRESS_TIMEOUT_MS`, not before, for gog and steam alike (D-02)"
    - "Nile's Windows post-install run and its `Try again / Install anyway / Cancel` question get the same suspension (D-04)"
    - "No progress event is faked: the suspension is a separate `installAwaitingUser-<appName>` event, and only `gog/setup.ts` and `nile/setup.ts` emit it, so Steam, legendary and sideload stall behaviour is unchanged (D-02)"
    - "The todo is in `.planning/todos/completed/` with a Resolution, and the pending Windows live-check todo carries the long-wait item (D-06)"
  artifacts:
    - path: "src/backend/downloadmanager/installStallWatchdog.ts"
      provides: "whileAwaitingUser, and withStallTimeout's suspension on installAwaitingUser-<appName>"
      contains: "export async function whileAwaitingUser"
    - path: "src/backend/backend_events.ts"
      provides: "the typed installAwaitingUser-<appName> event"
      contains: "installAwaitingUser-${string}"
    - path: "src/backend/storeManagers/gog/setup.ts"
      provides: "flushElevatedSetupSteps: the elevated flush, wrapped in whileAwaitingUser"
      contains: "export async function flushElevatedSetupSteps"
    - path: "src/backend/storeManagers/nile/setup.ts"
      provides: "runNileWindowsPostInstall: the Windows post-install run, wrapped in whileAwaitingUser"
      contains: "export async function runNileWindowsPostInstall"
    - path: "src/backend/downloadmanager/__tests__/utils.test.ts"
      provides: "the queue-level fake-timer proof: a held question past the window does not trip; a genuine gog stall does"
      contains: "261205-cdu"
    - path: ".planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261205-cdu, 2026-12-05)"
  key_links:
    - from: "runGogSetup's finally (src/backend/storeManagers/gog/setup.ts ~L366-383)"
      to: "flushElevatedSetupSteps -> whileAwaitingUser"
      via: "the finally calls flushElevatedSetupSteps instead of inlining the notice, lead and runElevatedStepsWithRetry"
      pattern: "await flushElevatedSetupSteps\\("
    - from: "whileAwaitingUser"
      to: "withStallTimeout's suspension listener"
      via: "deps.appRuntime.events, event installAwaitingUser-<appName>, true at the start of the wait and false in its finally"
      pattern: "installAwaitingUser-"
    - from: "runNileSetup's Windows branch (src/backend/storeManagers/nile/setup.ts ~L246-254)"
      to: "runNileWindowsPostInstall -> whileAwaitingUser"
      via: "the Windows branch returns runNileWindowsPostInstall(...)"
      pattern: "return runNileWindowsPostInstall\\("
---

<objective>
Stop the install stall watchdog from failing a GOG (and Amazon/Nile) install while its Windows setup waits on the
user, without faking progress and without changing any other runner's stall behaviour.

Source: `.planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md`.
Every "Done when" bullet maps to a truth above.

**Decisions (this plan's; no CONTEXT.md exists for a quick task):**

- **D-01: fix option (a), not (b).** The wrapped install tells the watchdog it is waiting on the user, and the
  watchdog suspends its no-progress window for exactly that span, re-arming after. Option (b) (moving setup out of the
  watchdog-wrapped `.install()` call) was rejected for three reasons read from the code. First, it changes the
  `InstallResult` / `install()` contract that all five library managers share, or adds a post-install continuation that
  every `install()` caller must remember to run. Second, it removes the bound from setup's non-interactive work too
  (non-elevated steps run during collection), not only from the waits. Third, `installQueueElement` (utils.ts ~L262)
  would gain a second, unguarded await per runner. Option (a) touches only the spans that wait on a person, keeps
  everything else under the 8-minute window, and leaves Steam, legendary and sideload byte-identical because they never
  emit the new event.
- **D-02: the channel.** This is a new typed backend event, `installAwaitingUser-${appName}` with payload
  `(awaiting: boolean)`, on the boot's event bus, which is the same bus and the same per-app key shape as
  `progressUpdate-${appName}`. It is emitted only by a new `whileAwaitingUser(deps, appName, wait)` exported from
  `installStallWatchdog.ts`, which emits `true`, awaits `wait()`, and emits `false` in a `finally`, so a rejecting wait
  still ends the suspension. It is NOT a progress event. It never touches `percent` or `bytes`, and while suspended no
  timer exists at all, so nothing can trip. A depth counter handles overlapping waits, and an unmatched `false` is
  ignored. When the last wait ends, the full window re-arms through the existing `rearm()`, which keeps its
  `.unref?.()`. A progress advance seen during a wait updates `lastPercent` / `lastBytes` but does not arm a timer.
- **D-03: GOG span.** The span is the whole elevated flush in `runGogSetup`'s finally: the permission notice, its
  `waitForPermissionNotice` lead, every elevated launch (a UAC prompt and the elevated installers it runs share one
  `Start-Process -Wait` spawn, so they cannot be told apart) and every `askSetupElevationRetry` question. It is
  extracted as `export async function flushElevatedSetupSteps`, so it is testable on every OS (CI is ubuntu). The
  `redist` status update stays in the finally, before the call. Steps run without elevation during collection stay
  under the watchdog.
- **D-04: Nile gets the same treatment.** The span is the whole Windows post-install run with its retry question
  (`runPostInstallActionsWithRetry` with `askNileSetupRetry`). It is extracted as
  `export async function runNileWindowsPostInstall`, because each post-install program can raise its own UAC prompt
  (the dialog text tells the user to "choose Try again and then Yes") and the question waits on the user. The
  non-Windows wine branch is unchanged.
- **D-05: an accepted consequence.** A setup program that hangs inside a suspended span is no longer reported as a
  stall. The old report was false anyway. No abort controller is registered during setup (the watchdog's own doc
  comment says so), so the trip stopped nothing and the install kept running, which is this todo's Cause. The
  dialog's Cancel is still the way out. Record this in the Resolution.
- **D-06: live verification.** The Windows live re-run is owed by an item appended to the already-pending live check
  `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`, which uses the same Balrum
  install. No new todo is created.

Purpose: the user is never told an install failed while GameLib is still asking them a question about it.
Output: a suspension mechanism in the runner-agnostic watchdog, wired into GOG and Nile setup, proven by fake-timer
tests at the watchdog, setup and queue levels; the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md

Source files (read each once, in the task that edits it):
- src/backend/downloadmanager/installStallWatchdog.ts (166 lines: `withStallTimeout`, `rearm`, the progress `listener`, the top doc comment)
- src/backend/backend_events.ts (`BackendEvents`, L11-24)
- src/backend/downloadmanager/utils.ts L128-300 (`installQueueElement`; the only non-test `withStallTimeout` call site, ~L262. Read only, NOT modified)
- src/backend/storeManagers/gog/setup.ts L182-237 (`askSetupElevationRetry`, `SETUP_PERMISSION_NOTICE_LEAD_MS`, `waitForPermissionNotice`), L246-262 (`announceSetupElevation`), L338-394 (`runGogSetup` and its finally)
- src/backend/storeManagers/gog/windowsElevation.ts L180-207 (`runElevatedStepsWithRetry`. Read only)
- src/backend/storeManagers/nile/setup.ts L57-93 (`askNileSetupRetry`), L224-276 (`runNileSetup`)
- src/backend/storeManagers/nile/windowsPostInstall.ts L276-330 (`runPostInstallActionsWithRetry`. Read only)
- src/backend/downloadmanager/downloadqueue.ts L270-300 (the queue loop awaits `installQueueElement` before taking the next element. Read only; it answers the todo's consequence 4)

Test patterns to copy:
- src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts: `emitProgress`, `createTestAppRuntime()` per test, `createAbortRegistry()`, `jest.useFakeTimers()` + `jest.advanceTimersByTimeAsync`, and the mocked `backend/logger`
- src/backend/downloadmanager/__tests__/utils.test.ts L30-76 (`installMock`, `libraryManagerMap.gog`, `queueDeps` with an `appRuntime` getter), L413-470 (the stall describe and its `beforeEach`, which re-applies mocks because `resetMocks: true` is set), L1105-1125 (a gog `makeParams` override)
- src/backend/storeManagers/gog/__tests__/setupFailure.test.ts L128-215 (the `dialogs.showMessageBox` and `notifications.show` fakes), L290-310 (`createFakeClock`, `clock.advance`)
- src/backend/storeManagers/nile/__tests__/setupFailure.test.ts L95-128 (`scripted(codes)` spawn fake, `FOLDER`, actions `A`/`B`/`C`)

<interfaces>
Existing, unchanged signatures the new code calls:
- `withStallTimeout<T>(deps: { aborts: Pick<AbortRegistry,'has'|'call'> } & AppRuntimeSlice<'events'>, promise: Promise<T>, appName: string, stallMs: number, label: string): Promise<T>`
- `AppRuntimeSlice<K> = { appRuntime: Pick<AppRuntime, K> }` (backend/appRuntime). `StatusUpdateDeps` includes `AppRuntimeSlice<'events'>`, so both setup deps types already carry `appRuntime`.
- `runElevatedStepsWithRetry(deps: { spawnAsync }, steps: readonly ElevatedStep[], askRetry: () => Promise<boolean>): Promise<{ spawns; failed; attempts }>`
- `askSetupElevationRetry(deps: Pick<SetupDeps,'dialogs'>, title): Promise<boolean>`; `announceSetupElevation(deps: Pick<SetupDeps,'notifications'>, title): boolean`; `waitForPermissionNotice(deps: Pick<SetupDeps,'clock'>): Promise<void>`
- `runPostInstallActionsWithRetry(deps: { spawnAsync }, actions, gameFolder, askRetry: () => Promise<'retry'|'keep'|'cancel'>): Promise<{ blockingFailures; acceptedFailures; attempts }>`
- `askNileSetupRetry(deps: Pick<NileSetupDeps,'dialogs'>, title): Promise<'retry'|'keep'|'cancel'>`; `NileSetupResult = { blockingFailures: number }`

New signatures this plan adds:
- installStallWatchdog.ts: `export async function whileAwaitingUser<T>(deps: AppRuntimeSlice<'events'>, appName: string, wait: () => Promise<T>): Promise<T>`
- backend_events.ts `BackendEvents`: `` [key: `installAwaitingUser-${string}`]: (awaiting: boolean) => void ``
- gog/setup.ts: `export async function flushElevatedSetupSteps(deps: Pick<SetupDeps, 'appRuntime' | 'notifications' | 'clock' | 'spawnAsync' | 'dialogs'>, appName: string, title: string, elevated: readonly ElevatedStep[]): Promise<number>` (resolves the failed-launch count)
- nile/setup.ts: `export async function runNileWindowsPostInstall(deps: Pick<NileSetupDeps, 'appRuntime' | 'spawnAsync' | 'dialogs'>, appName: string, title: string, basePath: string, postInstall: FuelSchema['PostInstall']): Promise<NileSetupResult>`
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer: a GOG setup question held past 8 minutes does not trip the watchdog, end to end through installQueueElement</name>
  <files>src/backend/backend_events.ts, src/backend/downloadmanager/installStallWatchdog.ts, src/backend/storeManagers/gog/setup.ts, src/backend/storeManagers/gog/__tests__/setupFailure.test.ts, src/backend/downloadmanager/__tests__/utils.test.ts</files>
  <behavior>
    utils.test.ts, new describe `installQueueElement — 261205-cdu: a setup question pauses the stall watchdog`. Its beforeEach re-applies `libraryManagerMap.gog.getGame.mockReturnValue({ install: installMock, getGameInfo: getGameInfoMock, stop: stopMock })`, `getGameInfoMock` and `isOnline`, as the L413 describe does. afterEach calls `jest.useRealTimers()`. Every case uses `makeParams({ appName: '1769415595', runner: 'gog', gameInfo: { app_name: '1769415595', runner: 'gog' } as never })` and `jest.useFakeTimers()`.
    - C1 (RED, Done-when bullet 5): `installMock`'s implementation is an async function. It first awaits one microtask, because the real `install()` reaches setup only after its download, which is after `withStallTimeout` has subscribed. It then awaits `whileAwaitingUser({ appRuntime }, '1769415595', () => question)`, where `question` is a deferred promise the test holds, and resolves `{ status: 'done' }` when the answer is true. Advance `2 * INSTALL_NO_PROGRESS_TIMEOUT_MS + 60_000` with `jest.advanceTimersByTimeAsync`. The `installQueueElement` promise is still pending (track it with a `settled` flag). `logError` has no call whose joined args contain `install stalled`. `showDialogBoxModalAuto` is not called. `sendGameStatusUpdateMock` has no `status: 'done'` call yet. Then resolve the question with true (Try again) and await the result. It is `status: 'done'`, still no `install stalled` log, and exactly one `status: 'done'` status update.
    - C2: the same hold past the window, then the question answers false (Cancel), and the install resolves `{ status: 'error', error: 'setup did not finish' }`. The result is `status: 'error'`, and `logError` carries `setup did not finish` and never `install stalled`.
    - C3 (control, green at HEAD): a gog `installMock` that never settles and never waits on the user. After `INSTALL_NO_PROGRESS_TIMEOUT_MS - 1` it is not settled. After 1 more ms it settles `status: 'error'`, with a `logError` call containing `install stalled`.
    gog setupFailure.test.ts, new describe `261205-cdu flushElevatedSetupSteps`. Use one shared `order: string[]`. A `createTestAppRuntime()` (import from `backend/testUtils/testAppRuntime`) whose `installAwaitingUser-<ID>` listener pushes `awaiting:true` or `awaiting:false`. A `notifications.show` that pushes `notice`. A `createFakeClock()`. A `spawnAsync` that pushes `spawn` and answers exit codes from a queue, as `{ code, stdout: '', stderr: '' }`. A `dialogs.showMessageBox` that pushes `ask` and answers from a queue. One step `{ filePath: 'C:\\a.exe', args: ['/x'] }`. Advance the fake clock by `SETUP_PERMISSION_NOTICE_LEAD_MS` once the notice has gone out.
    - G1 (RED): codes [1, 0], answer Try again (`{ response: 0 }`). It resolves 0, and `order` is exactly `awaiting:true, notice, spawn, ask, spawn, awaiting:false`.
    - G2: codes [1], answer Cancel (`{ response: 1 }`). It resolves 1, and `order` ends with `ask, awaiting:false`.
    - G3: a `spawnAsync` that rejects. The flush rejects, and `order` still ends with `awaiting:false` (the finally).
  </behavior>
  <action>
    RED first. Add C1-C3 to utils.test.ts and G1-G3 to gog setupFailure.test.ts. Import `whileAwaitingUser` and `INSTALL_NO_PROGRESS_TIMEOUT_MS` from `../installStallWatchdog` (the real module, which utils.test.ts does not mock), and `flushElevatedSetupSteps` from `../setup`. Run the first two automated lines. C1, G1, G2 and G3 must fail, on the missing exports (or C1 on the stall trip once the export exists), and C3 must pass. Commit only the two test files, by name, as `test(quick-261205-cdu): a setup question held past the stall window must not fail the install (RED)`.

    GREEN, per D-01 and D-02:
    1. backend_events.ts: add the `installAwaitingUser-${string}` index entry to `BackendEvents`, directly under the `progressUpdate-${string}` entry, with a one-line comment that it pauses the install stall watchdog while an install waits on the user (quick 261205-cdu).
    2. installStallWatchdog.ts:
       - Add `whileAwaitingUser` exactly as the interface above. It emits `true` on `deps.appRuntime.events` under `installAwaitingUser-${appName}`, then `try { return await wait() } finally { emit false }`. It creates no timer and no handle.
       - In `withStallTimeout`, add `let awaitingDepth = 0` and `let pausedAt = 0`, and a `waitListener(awaiting: boolean)`:
         - On `true`, increment the depth. On the 0-to-1 step, clear the timer, set it to undefined, record `pausedAt = Date.now()`, and log through `logInfo` with `LogPrefix.DownloadManager` the exact text `Stall watchdog paused for ${appName}: the install is waiting on the user`.
         - On `false`, return if the depth is 0, otherwise decrement it. On the 1-to-0 step, log `Stall watchdog re-armed for ${appName} after ${seconds}s waiting on the user` (seconds = `Math.round((Date.now() - pausedAt) / 1000)`) and call `rearm()`.
       - In the progress `listener`, after `lastPercent` and `lastBytes` are updated, return before `rearm()` when `awaitingDepth > 0`.
       - Subscribe `waitListener` in the `stallPromise` executor next to the progress listener, and remove it in the existing `finally` next to the progress `off`.
       - Do not change `trip`, `rearm`, the `.unref?.()` call, `INSTALL_NO_PROGRESS_TIMEOUT_MS` or the StallError shape.
       - Add a `261205-cdu` paragraph to the top doc comment covering four points. The suspension exists because GOG and Nile setup wait on a person inside the guarded `install()`, where no abort controller is registered, so a trip there could only misreport. It is not a keepalive: no percent or bytes advance is fabricated, and no timer exists while suspended. The full window re-arms after. Only `whileAwaitingUser` emits the event, and the watchdog must already be listening when the wait starts, which in the queue it always is, because `install()` reaches setup only after its download.
    3. gog/setup.ts, per D-03:
       - Import `whileAwaitingUser` from `backend/downloadmanager/installStallWatchdog`. That module imports nothing from storeManagers, so there is no cycle, and `steam/depotErrors.ts` already imports from it.
       - Add `flushElevatedSetupSteps` exactly as the interface above. It returns `whileAwaitingUser(deps, appName, async () => { ... })`, whose body is the code moved unchanged from `runGogSetup`'s finally: the `announceSetupElevation` gate, the `waitForPermissionNotice` lead, then `runElevatedStepsWithRetry(deps, elevated, () => askSetupElevationRetry(deps, title))` and its `.failed`. Give it a doc comment naming quick 261205-cdu and what the span covers.
       - In `runGogSetup`'s finally, keep the `sendGameStatusUpdate` `redist` call where it is, then set `failed = await flushElevatedSetupSteps(deps, appName, gameInfo.title, elevated)`. Keep the existing comment, trimmed to what now sits there, and update the function's doc comment to say the flush pauses the stall watchdog.
       - Change no `ElevatedStep`, argv, notice text or lead.
    Run every automated line. Then commit the three source files by name (plus a test file only if GREEN had to adjust it) as `feat(quick-261205-cdu): a GOG setup waiting on the user pauses the install stall watchdog`, ending the message with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/downloadmanager/__tests__/utils.test.ts   # queue-level proof [HEAD=54 passed @958db2990; EXPECT>=57 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts   # GOG flush order, cross-platform so CI runs it [HEAD=13 passed @958db2990; EXPECT>=16 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts   # no regression in the watchdog or the elevation runner [HEAD=15 + windowsElevation all passed @958db2990; EXPECT 0 failed]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'await flushElevatedSetupSteps('   # the finally routes through the paused flush; prefix only, since prettier may wrap the arguments [HEAD=0; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'runElevatedStepsWithRetry(deps, elevated'   # the retry loop runs only inside the flush [HEAD=1; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/downloadmanager/installStallWatchdog.ts | grep -c 'setTimeout('   # still one timer, in rearm [HEAD=1; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/downloadmanager/installStallWatchdog.ts | grep -c 'unref?.()'   # the sidecar exit contract kept [HEAD=1; EXPECT==1]</automated>
    <automated>grep -E "^import|from '" src/backend/downloadmanager/installStallWatchdog.ts | grep -c storeManagers   # stays runner-agnostic [HEAD=0; EXPECT==0]</automated>
    <automated>o=$(mktemp); pnpm -s codecheck > "$o" 2>&1; grep -v 'AppleWikiInfo.bridgeRouteRefetch.test.tsx' "$o" | grep -c .   # any new type error or crash counts [HEAD=0 (exit 1, the one pre-existing AppleWikiInfo TS2722 line) @958db2990; EXPECT==0]</automated>
    <automated>npx eslint src/backend/backend_events.ts src/backend/downloadmanager/installStallWatchdog.ts src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/downloadmanager/__tests__/utils.test.ts && npx prettier --check src/backend/backend_events.ts src/backend/downloadmanager/installStallWatchdog.ts src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/downloadmanager/__tests__/utils.test.ts   # exit status; all five paths report "ignored": false under --file-info [EXPECT exit 0, 0 eslint errors]</automated>
  </verify>
  <done>C1-C3 and G1-G3 pass, on every OS. A GOG-shaped install waiting on a question for more than 8 minutes of fake time settles once as `done` after the answer, with no stall log and no dialog before it. A genuine gog stall still trips at the window. The flush emits `awaiting:true` before its notice and `awaiting:false` after its last answer, including on a rejected spawn. Two commits: RED, then GREEN.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Pin the suspension's edges and give Nile's retry dialog the same treatment</name>
  <files>src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts, src/backend/storeManagers/nile/setup.ts, src/backend/storeManagers/nile/__tests__/setupFailure.test.ts</files>
  <behavior>
    installStallWatchdog.test.ts, new describe `261205-cdu whileAwaitingUser pauses withStallTimeout`, using the file's mocked logger, fake timers, `createAbortRegistry()` and a fresh `createTestAppRuntime()`. In each case, start `withStallTimeout` first, then start the wait, matching the production order.
    - W1: hold a wait for `3 * INSTALL_NO_PROGRESS_TIMEOUT_MS` with no trip. End it, and the window is fresh: not settled at `INSTALL_NO_PROGRESS_TIMEOUT_MS - 1` after the end, then a StallError at the window, whose `msSinceProgress` equals `INSTALL_NO_PROGRESS_TIMEOUT_MS` (measured from the re-arm, not from the call).
    - W2: no wait at all trips at exactly the window (not at window - 1). This is "a genuine download stall still trips at 8 minutes".
    - W3: a wait under a different appName does not pause this watchdog. It trips on time.
    - W4: a wait whose work rejects passes the rejection through, still emits the end, and the watchdog re-arms and later trips. After the guarded promise settles, `listenerCount` is 0 for both `progressUpdate-<app>` and `installAwaitingUser-<app>`.
    - W5: progress advances emitted during a wait arm nothing: no trip during the wait, and the full window only after it ends.
    - W6: two overlapping waits keep it paused until the second ends. An extra unmatched `false` emit does not re-arm a second timer: spy on `setTimeout` filtered to `INSTALL_NO_PROGRESS_TIMEOUT_MS` and count arms.
    - W7 (exit contract): the timer armed when a wait ends has `hasRef() === false`.
    nile setupFailure.test.ts, new describe `261205-cdu runNileWindowsPostInstall`, with a `createTestAppRuntime()` listener pushing `awaiting:true` or `awaiting:false` into a shared `order`, the file's `scripted(codes)` spawn (wrapped to also push `spawn <command>`), and a `dialogs.showMessageBox` that pushes `ask` and answers from a queue.
    - N1 (RED): action A with codes [5, 0], answer Try again (`{ response: 0 }`). It resolves `{ blockingFailures: 0 }`, and `order` is `awaiting:true, spawn a.exe, ask, spawn a.exe, awaiting:false`.
    - N2: codes [5], answer Cancel (`{ response: 2 }`). It resolves `{ blockingFailures: 1 }`, and `order` ends `ask, awaiting:false`.
    - N3: no actions (an empty PostInstall list). It resolves `{ blockingFailures: 0 }`, nothing is spawned or asked, and the awaiting pair is still balanced (true then false), or neither is emitted. Assert whichever the implementation does, and assert it is balanced.
  </behavior>
  <action>
    W1-W7 pin the edges of the mechanism Task 1 built (D-02). They are expected to pass against it. Any that fails is a Task 1 defect: fix it in `src/backend/downloadmanager/installStallWatchdog.ts` (adding that file to this task's commit) and not in the test.

    For Nile, per D-04, RED first. Add N1-N3 and import `runNileWindowsPostInstall` from `../setup`. Run the nile automated line: N1-N3 must fail on the missing export. Commit `installStallWatchdog.test.ts` and the nile test file by name as `test(quick-261205-cdu): pin the stall pause's edges, and Nile's setup question must pause it too (RED)`.

    GREEN: in `src/backend/storeManagers/nile/setup.ts`:
    - Import `whileAwaitingUser` from `backend/downloadmanager/installStallWatchdog`.
    - Add `runNileWindowsPostInstall` exactly as the interface. It returns `whileAwaitingUser(deps, appName, async () => ...)`, whose body is the call moved from `runNileSetup`'s Windows branch: `runPostInstallActionsWithRetry(deps, postInstall, basePath, () => askNileSetupRetry(deps, title))`, keeping only `blockingFailures`. Give it a doc comment: quick 261205-cdu, the post-install programs can raise their own UAC prompt and the question waits on the user, so the whole run pauses the stall watchdog.
    - In `runNileSetup`'s `if (isWindows)` branch, return `runNileWindowsPostInstall(deps, appName, title, basePath, postInstall)` and keep the branch's existing comment.
    - Leave the wine branch, `askNileSetupRetry`'s text and `windowsPostInstall.ts` untouched.

    Run every automated line, then commit `nile/setup.ts` by name as `feat(quick-261205-cdu): an Amazon setup waiting on the user pauses the install stall watchdog`, ending with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts   # edge pins [HEAD=15 passed @958db2990; EXPECT>=22 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/setupFailure.test.ts src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts   # Nile wiring plus the untouched runner [HEAD setupFailure=16 passed @958db2990; EXPECT setupFailure>=19 passed, 0 failed overall]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/nile/setup.ts | grep -c 'return runNileWindowsPostInstall('   # the Windows branch routes through the paused run; prefix only, since prettier may wrap the arguments [HEAD=0; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/nile/setup.ts | grep -c 'runPostInstallActionsWithRetry('   # the retry run is called only inside runNileWindowsPostInstall [HEAD=1; EXPECT==1]</automated>
    <automated>grep -rlE "whileAwaitingUser|installAwaitingUser-" src/backend --include=*.ts | grep -v __tests__ | sort | tr '\n' ' '   # exactly backend_events.ts, installStallWatchdog.ts, gog/setup.ts, nile/setup.ts: no Steam, legendary or sideload file emits it [HEAD=(none); EXPECT=src/backend/backend_events.ts src/backend/downloadmanager/installStallWatchdog.ts src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/nile/setup.ts]</automated>
    <automated>cat src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/nile/setup.ts | grep -vE '^\s*(//|/\*|\*)' | grep -cE '(^|[^.[:alnum:]_])setTimeout\('   # no bare global timer added [HEAD=0; EXPECT==0]</automated>
    <automated>o=$(mktemp); pnpm -s codecheck > "$o" 2>&1; grep -v 'AppleWikiInfo.bridgeRouteRefetch.test.tsx' "$o" | grep -c .   # [HEAD=0 @958db2990; EXPECT==0]</automated>
    <automated>npx eslint src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/__tests__/setupFailure.test.ts src/backend/downloadmanager/installStallWatchdog.ts && npx prettier --check src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/__tests__/setupFailure.test.ts src/backend/downloadmanager/installStallWatchdog.ts   # exit status; every path is "ignored": false [EXPECT exit 0, 0 eslint errors]</automated>
  </verify>
  <done>W1-W7 and N1-N3 pass on every OS. Nile's Windows post-install run and its question are inside one balanced pause. Only the four named files reference the event or the helper. Two commits: RED, then GREEN.</done>
</task>

<task type="auto">
  <name>Task 3: Collateral run, close the todo with a Resolution, and owe the Windows live re-run</name>
  <files>.planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md, .planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md, .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md</files>
  <action>
    1. Run the collateral, find-deadcode and planning-gates lines below and record the numbers.
    2. Move the todo with `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/` (same filename). Leave its frontmatter as it is, since `completed/` is exempt from the triage gate. Append `## Resolution (quick 261205-cdu, 2026-12-05)` in the shape of the Resolution in `.planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`, with bold-lead paragraphs:
       - **Cause.** One or two sentences confirming the todo's cause.
       - **Change.** Name `whileAwaitingUser`, the `installAwaitingUser-<appName>` event, the suspension in `withStallTimeout` (depth counter, full re-arm, no timer while paused), `flushElevatedSetupSteps` and `runNileWindowsPostInstall`, and give the two exact log lines.
       - **Decisions.** D-01 to D-06 from this plan, one bullet each, including why (b) was rejected and D-05's accepted consequence.
       - **Consequence 4 answered.** `downloadqueue.ts` awaits `installQueueElement` before it takes the next element. Before the fix the trip settled the element, so the next one could start while the dialog was still open. Now the element stays pending until the answer (C1 pins the pending state).
       - **Done when.** One line per bullet, each naming its test: C1 and G1 (no trip), C1 (one `done`, no earlier failure; the finished toast is `processNotification`'s `done` branch, unchanged), C3 and W2 (genuine stall), N1-N3 (Nile), C1 (fake-timer hold).
       - **Verified.** The commit hashes and the measured counts from every automated line in this plan.
       - **Not verified live.** The Windows run is owed by the live-check todo below.
    3. In `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`, append item 8 under `## What to check`, matching its numbered-list wrap. In the same Balrum install, decline the UAC prompt and leave `Setup didn't finish` open for more than 8 minutes, then choose Try again and accept. Expect:
       - `gamelib.log` shows `Stall watchdog paused for 1769415595: the install is waiting on the user` before the notice, and `Stall watchdog re-armed for 1769415595 after N s waiting on the user` with N above 480.
       - There is no `Stall watchdog tripped` and no `install stalled` line.
       - One `Installation Finished` notification, no failure notification, and the game is shown installed.
       - If a second game is queued, it does not start until the dialog is answered.
       Also add `src/backend/downloadmanager/installStallWatchdog.ts` to its `files:` list, and add a Links bullet `Quick 261205-cdu (the stall watchdog pauses while setup waits on the user)`. Keep `severity:`, `platform:` and `ready:` bare, lowercase and consecutive, as they are. Change nothing else. Its title stays.
    4. Commit the moved todo (both paths, so the rename is recorded) and the live-check todo, by name, as `docs(quick-261205-cdu): close the stall-watchdog setup-dialog todo and owe its Windows live re-run`, ending with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/__tests__/diPhaseGates.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/downloadmanager/__tests__/downloadqueue.test.ts src/backend/downloadmanager/__tests__/downloadqueueFinished.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts src/backend/storeManagers/gog/__tests__/setup.engine.test.ts src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts src/backend/sidecar/__tests__/downloadQueueFlows.test.ts   # collateral: pins that read or mock the changed modules [HEAD=9 suites passed, 0 failed @958db2990; EXPECT 9 passed, 0 failed]</automated>
    <automated>pnpm -s find-deadcode   # knip ratchet; the new exports are imported by setup.ts callers and tests [HEAD PASS, 308 baselined @958db2990; EXPECT PASS, 308 baselined]</automated>
    <automated>pnpm -s planning-gates 2>&1 | tail -1   # todo triage frontmatter and the rest [HEAD "12/12 planning gates passed." @958db2990; EXPECT the same]</automated>
    <automated>test -f .planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md && ! test -e .planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md && grep -c '^## Resolution (quick 261205-cdu, 2026-12-05)' .planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md   # moved, with one Resolution [HEAD exit 1; EXPECT 1]</automated>
    <automated>grep -c '261205-cdu' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # the owed live item and link [HEAD=0; EXPECT>=1]</automated>
    <automated>awk '/^severity:/{s=NR} /^platform:/{p=NR} /^ready:/{r=NR} END{exit !(s && p==s+1 && r==p+1)}' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # triage keys still consecutive [HEAD exit 0; EXPECT exit 0]</automated>
    Formatter: every path this task writes is under `.planning`, which `npx prettier --file-info` reports as `"ignored": true`, so a `--check` would be vacuous and is omitted. Match the surrounding todo's wrap and list shape by hand.
  </verify>
  <done>The collateral suites, find-deadcode and planning-gates are at their HEAD values. The todo is in `completed/` with a Resolution covering every Done-when bullet with its test. The pending live-check todo owes the long-wait Windows run with exact log lines to grep. One docs commit.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| install queue → install watchdog | The watchdog is the bound that ends a wedged install. The new pause narrows it, and must not be reachable from anything that is not waiting on a person |
| sidecar → Windows UAC prompt | The GOG flush and the Nile post-install run launch programs with or without elevation. The refactor must not change what runs |
| Rust shell stdin → sidecar lifetime | The sidecar exits by event-loop drain. The pause must add no handle |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261205-cdu-01 | Denial of service | `withStallTimeout` suspension | medium | mitigate | `whileAwaitingUser` ends the pause in a `finally`, so a rejecting wait cannot leave the watchdog disabled (G3, W4). Only `gog/setup.ts` and `nile/setup.ts` emit the event, which Task 2's file-list grep pins. An unmatched end is ignored, and overlapping waits are counted (W6). The full window re-arms after every pause (W1) |
| T-261205-cdu-02 | Denial of service | a setup program that hangs while paused | low | accept | D-05: no abort controller exists during setup, so the old trip stopped nothing and only misreported. The dialog's Cancel and the user's queue Cancel are unchanged. Recorded in the Resolution |
| T-261205-cdu-03 | Elevation of privilege | `flushElevatedSetupSteps`, `runNileWindowsPostInstall` | medium | mitigate | A pure extraction: the same `ElevatedStep` objects, `runElevatedStepsWithRetry` / `runPostInstallActionsWithRetry` calls and questions. G1 and N1 assert the spawn and question order, and `windowsElevation.test.ts` and `windowsPostInstall.test.ts` (argv pins) run unchanged |
| T-261205-cdu-04 | Denial of service | sidecar exit contract | low | mitigate | No new timer or handle. The paused state has no timer at all, and the re-arm reuses `rearm()`'s `.unref?.()` (W7, plus the `setTimeout(` and `unref?.()` count gates) |
</threat_model>

<verification>
- All five target test files green, on any OS: utils.test.ts, installStallWatchdog.test.ts, gog and nile setupFailure.test.ts, and windowsElevation.test.ts.
- The collateral 9 suites are green, codecheck has only the pre-existing AppleWikiInfo line, eslint has 0 errors, prettier is clean over every TS path written, find-deadcode PASSes at 308, and planning-gates passes 12/12.
- The file-list grep shows exactly the four emitting/declaring files.
</verification>

<success_criteria>
- Every "Done when" bullet of the todo has a named passing test, cited in the Resolution.
- No progress event is fabricated, and Steam, legendary and sideload source is untouched.
- Five commits: two RED, two GREEN, one docs.
</success_criteria>

<output>
Create `.planning/quick/261205-cdu-fix-todo-2026-12-04-the-install-stall-wa/261205-cdu-SUMMARY.md` when done.
</output>
