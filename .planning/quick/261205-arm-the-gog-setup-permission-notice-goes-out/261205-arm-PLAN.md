---
phase: quick-261205-arm
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
  - src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts
  - .planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md
  - .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md
  - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
files_deleted:
  - .planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md
autonomous: true
requirements:
  - "quick:261205-arm"

estimate:
  tokens: 40000
  raw_tokens: 40000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "On Windows, when GOG setup has at least one elevated step, the order is: the `Windows will ask for permission` notice, then one wait of `SETUP_PERMISSION_NOTICE_LEAD_MS` (3000 ms) on `deps.clock`, then the first elevated spawn. The spawn does not happen until the wait has elapsed (D-01, D-03)"
    - "Try again after a declined prompt raises the prompt again with no second notice and no second wait. A setup with nothing to elevate gets neither. A notice that throws gets no wait (D-04)"
    - "The wait's timer is unref'd (the clock records no keep-alive reason for it) and bounded by one constant no larger than 5000 ms, so it cannot hold the sidecar's event loop past stdin EOF (D-02, sidecar exit contract)"
    - "The elevated steps are unchanged: the same single prompt, the same decoded `-EncodedCommand` lines, byte-identical args on Try again, and the same `failedElevatedSteps`"
    - "The source todo is in `.planning/todos/completed/` with a Resolution that records why (a) was chosen over (b). A new pending Windows live-check todo carries `severity: minor`, `platform: windows`, `ready: live-gate`, bare and consecutive. `pnpm planning-gates` passes 12/12 (D-05)"
  artifacts:
    - path: "src/backend/storeManagers/gog/setup.ts"
      provides: "SETUP_PERMISSION_NOTICE_LEAD_MS, waitForPermissionNotice, announceSetupElevation returning whether the notice went out, and the gated wait in runGogSetup's flush"
      contains: "SETUP_PERMISSION_NOTICE_LEAD_MS"
    - path: "src/backend/storeManagers/gog/__tests__/setupFailure.test.ts"
      provides: "cross-platform tests (the ones CI runs) of the wait's bound, its unref'd timer and announceSetupElevation's return value"
      contains: "261205-arm"
    - path: "src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts"
      provides: "win32 tests of notice, then gap, then spawn; no gap and no second notice on Try again; no gap when the notice throws"
      contains: "261205-arm"
    - path: ".planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261205-arm, 2026-12-05)"
    - path: ".planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md"
      provides: "the owed Windows live observation that the banner is on screen before the UAC prompt"
      contains: "261205-arm"
  key_links:
    - from: "src/backend/storeManagers/gog/setup.ts runGogSetup"
      to: "announceSetupElevation, then waitForPermissionNotice, then runElevatedStepsWithRetry"
      via: "the finally-block flush waits only when the notice was handed off, and only before the retrying runner, so Try again (inside the runner) never waits"
      pattern: "if \\(announceSetupElevation\\(deps, gameInfo\\.title\\)\\)"
    - from: "waitForPermissionNotice"
      to: "deps.clock (ManagerDeps.clock, the boot clock from backend/process/clock createClock)"
      via: "a timer with no options, which the boot clock unrefs (Phase 66 D-04)"
      pattern: "deps\\.clock\\.setTimeout\\(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS\\)"
    - from: "GOGGame install / update / moveInstall (src/backend/storeManagers/gog/games.ts ~L583, ~L1052, ~L1643)"
      to: "setup(this.deps, ...)"
      via: "this.deps is GOGManagerDeps = ManagerDeps, which already carries clock, so adding 'clock' to SetupDeps's Pick needs no new wiring"
      pattern: "setup\\(this\\.deps"
---

<objective>
Give the GOG setup permission notice a short, bounded lead before the first UAC prompt, so the Windows banner is on
screen before the prompt dims the desktop. Fixes
`.planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`.

Purpose: in the 2026-12-04 Windows live check the notice was handed off the same second as `Running 3 elevated steps
under one prompt`, and it was not seen before the prompt. The notice (quick 261204-bjw) only helps if it is read first.

Output: a 3000 ms wait on the injected boot clock between the notice and the first elevated spawn, never before a Try
again (D-01 to D-04). Tests pin the order. The todo is closed, and the live observation it still owes is filed as its
own Windows live-check todo (D-05).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md
@.planning/quick/261204-bjw-fix-todo-planning-todos-pending-2026-11-27-gog-setup-uac-pro/261204-bjw-SUMMARY.md
@src/backend/storeManagers/gog/setup.ts
@src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
@src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts
@src/backend/testUtils/fakeClock.ts

Load `Skill("gamelib-conventions")` before starting. Two of its rules govern this plan: the sidecar exit contract (every
timer unref'd, no unbounded in-flight work) and the `<verify>` formatter rule.

**Decisions (this plan's own, D-01 to D-05; quick 261204-bjw's D-A to D-F are separate, and only the "no delay added"
clause of its D-B is reopened, as the todo says):**

- **D-01: option (a), a bounded wait between the notice and the first elevated spawn. Option (b) is rejected, and so
  is a combination.**
  - On Windows, `runSetupCommand` only pushes onto the in-memory `elevated` array. Between the first push and the
    flush, `collectGogSetupSteps` does no spawn and no network. It does at most an `existsSync`, one `readFile` and
    `JSON.parse` of the local `.gogdl-redist-manifest`, and a loop of array pushes. Sending the notice "when the steps
    are first queued" would buy milliseconds, not the seconds a banner needs.
  - Sending it at the top of `runGogSetup`, before the walk, adds only the game-manifest read. It would also announce
    a prompt that may never come: with no manifest nothing is elevated, and the existing win32 case
    `sends no notice when nothing is elevated` pins that no notice goes out then.
  - Sending it before `setup()` (in `GOGGame.install`) puts it minutes ahead of the prompt, before anyone knows a
    prompt is coming.
  - A combination (send early, then pad the remainder of the lead) would be all padding in practice, plus a timestamp
    subtraction for no gain.
- **D-02: the wait runs on the injected boot clock**, `deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)`,
  with no timer options.
  - The boot clock (`src/backend/process/clock.ts`, Phase 66 D-04) unrefs every timer not given a keep-alive reason.
    That satisfies half 1 of the sidecar exit contract without a hand-written unref call.
  - The wait is one constant-bounded timer, and it runs during an install's setup, not at boot (half 2).
  - Tests drive it with `createFakeClock()` instead of jest fake timers. That is the precedent in
    `online_monitor.ts`, `installedJsonWatcher.ts` and `macSteamAdoption.ts`.
  - If stdin closes during the wait, the unref'd timer lets the sidecar drain and exit, and no UAC prompt is raised
    after GameLib has quit.
- **D-03: the lead is 3000 ms.**
  - Long enough for the toast to slide in and its five-word title to be read.
  - Shorter than Windows' default 5 s notification display, so the banner is still up when the prompt dims the
    desktop, and the user can connect the two.
  - Small beside the install stall watchdog's 8-minute no-progress window: 3 s is 0.6% of it. That todo
    (`.planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md`)
    is not touched here.
  - This is a judgment, not a measurement. The live check (D-05) confirms or retunes it. The test bounds the constant
    at 5000 ms or less, so it can never become an unbounded wait.
- **D-04: the gap belongs to the notice.**
  - `announceSetupElevation` returns `true` when `notify()` returned without throwing, and `false` from its catch.
    `runGogSetup` waits only on `true`, because there is nothing to wait for when no notice went out.
  - The wait sits before `runElevatedStepsWithRetry`, and the Try-again loop is inside that runner. So a retry gets no
    second notice and no second wait, which keeps D-B's "not repeated on Try again". The retry dialog's wording is
    still the notice there.
  - The oversized-batch fallback (one prompt per step) waits once, before its first prompt.
  - D-A (an OS notification) is unchanged. No ordering helps if Focus Assist holds the banner, and the retry dialog's
    wording stays the fallback.
- **D-05: the live-check remainder is filed as its own todo, and the source todo is closed.**
  - The source todo's last Done-when item, a Windows live run showing the banner before UAC, needs the operator.
  - Recent quick tasks close the source todo and file a `...-live-check.md` todo in `pending/` with the three triage
    keys and `ready: live-gate`. Examples: 261203-nwx (`2026-12-03-nile-post-install-wait-and-retry-live-check.md`)
    and 261204-pn0 (`2026-12-04-offline-cover-art-live-check.md`).
  - The Windows live check that 261204-bjw extended (`2026-11-29-gog-declined-setup-retry-live-check.md`) is already
    closed (261204-vo6), so there is no open one to extend.

**Facts measured while planning (2026-12-05, HEAD `a23d637b7`, this Windows machine):**

- Jest counts (`npx jest --selectProjects Backend --runTestsByPath ...`):
  - `setupFailure.test.ts`: 7 passed.
  - `setupElevation.win32.test.ts`: 7 passed (win32 only; the ubuntu CI skips every case).
  - `setupFailure`, `setupElevation.win32`, `setup.engine` and `windowsElevation` together: 4 suites, 48 passed.
  - All 14 files in `src/backend/storeManagers/gog/__tests__/`: 13 suites pass, 1 fails, 180 passed, 3 failed. The 3
    failures are pre-existing Windows-local reds in `gogImportGame.test.ts`, all `GOGGame.launch: comet on the process
    runner`, and unrelated to setup.
  - `--testPathPattern` does not filter on this machine (it ran the whole Backend project). Use `--runTestsByPath`.
- These pass at HEAD:
  - `pnpm -s find-deadcode`: `PASS (308 baselined knip findings ...)`.
  - eslint on the three TS files: exit 0, 0 errors, 11 warnings.
  - `pnpm -s planning-gates`: `12/12 planning gates passed.`
- `npx prettier --file-info`:
  - `setup.ts` and both test files: `{ "ignored": false, "inferredParser": "typescript" }`, and all three pass
    `--check` at HEAD.
  - Every `.planning/` path: `{ "ignored": true, "inferredParser": null }`.
- Grep baselines on `setup.ts`, comment lines stripped:
  - a bare global timer call (`(^|[^.[:alnum:]_])setTimeout\(`): 0.
  - `| 'clock'`: 0.
  - `SETUP_PERMISSION_NOTICE_LEAD_MS`: 0.
- `SetupDeps` is `StatusUpdateDeps & RustInvokeDeps & Pick<GOGManagerDeps, ...>`, and `GOGManagerDeps = ManagerDeps`.
  `ManagerDeps.clock: Clock` (`src/backend/services/types.ts` ~L155) is the boot clock. All three `setup()` callers
  in `gog/games.ts` pass `this.deps`.
- The Backend jest project has no automock, and these tests mock no module, so the real `notify()` runs. A fixture
  with no `notifications` member throws inside `notify()`, D-C's catch takes it, and with D-04 no clock is touched.
  So other suites that reach the flush without a notifications fake are unaffected.

**Working tree hygiene.** These paths belong to other sessions. Never stage, revert or commit them:
- the uncommitted edits to `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`;
- `.planning/debug/*.md`;
- `.planning/quick-batches/261204-djg/`;
- `.planning/quick/261114-2gg-backend-di-ceilings-green-baseline-or-in/`;
- `.planning/quick/261204-djh-*`, `261204-dji-*`, `261204-djj-*` and `261204-djk-*`.

Stage every commit by explicit path. Never use `git add -A` or `git add .`. Never use `git checkout -- <file>`, because
the husky post-checkout hook runs `pnpm i`. Restore a file with `git show HEAD:<path> > <path>` instead. Every commit
message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

<interfaces>
From src/backend/process/types.ts (unchanged):
- `interface Clock { now(): number; setTimeout(fn: () => void, ms: number, opts?: TimerOptions): TimerHandle; setInterval(...): TimerHandle; clear(handle: TimerHandle): void }`
- `TimerOptions` holds an optional keep-alive reason. Passing none means the boot clock unrefs the timer.

From src/backend/testUtils/fakeClock.ts (unchanged):
- `createFakeClock(startMs = 0): FakeClock`. `FakeClock extends Clock` with `advance(ms)`, `runAll()`,
  `pendingCount()`, `keepAliveReasons(): string[]` and `assertNoKeepAlive()`. Time moves only on `advance` or
  `runAll`. The methods are closures, so the object can be spread into a wrapper.

From src/backend/storeManagers/gog/setup.ts (existing, to change):
- `announceSetupElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): void`. Its return type becomes
  `boolean`.
- `runGogSetup`'s finally: `if (elevated.length > 0) { sendGameStatusUpdate(...); announceSetupElevation(deps, gameInfo.title); failed = (await runElevatedStepsWithRetry(deps, elevated, () => askSetupElevationRetry(deps, gameInfo.title))).failed }`.

From src/backend/storeManagers/gog/windowsElevation.ts (unchanged):
- `runElevatedStepsWithRetry(deps, steps, askRetry)`. It loops `runElevatedSteps` while a run fails and `askRetry()`
  resolves true, so every Try again happens inside this call.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The first GOG setup prompt waits a bounded, unref'd 3 s after the permission notice, and Try again does not</name>
  <files>src/backend/storeManagers/gog/setup.ts, src/backend/storeManagers/gog/__tests__/setupFailure.test.ts, src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts</files>
  <behavior>
    Cross-platform, in setupFailure.test.ts (this is what the ubuntu CI runs):
    - The existing notice test also asserts that `announceSetupElevation` returns `true` (D-04).
    - The existing throwing-service test asserts that it returns `false`. A `false` result also proves it did not
      throw (D-04).
    - New case `261205-arm waitForPermissionNotice resolves only after the lead, on one unref'd timer` (D-02):
      - Call it with `{ clock: createFakeClock() }` and a settled flag set in `.then`.
      - Right after the call, `pendingCount()` is 1 and `keepAliveReasons()` is `[]`.
      - After `advance(SETUP_PERMISSION_NOTICE_LEAD_MS - 1)` and an awaited `Promise.resolve()`, the flag is still
        false.
      - After `advance(1)` and awaiting the promise, the flag is true and `pendingCount()` is 0.
    - New case `261205-arm the lead is bounded` (D-03): `SETUP_PERMISSION_NOTICE_LEAD_MS` is greater than 0 and at most
      5000.

    Win32, in setupElevation.win32.test.ts:
    - `build()` gains a recording clock. Each `setTimeout(fn, ms, opts)` pushes `gap:<ms>` into the shared ordered
      `events` list, then delegates to a `createFakeClock()`. Unless the case asked to hold the gap, it then fires at
      once by advancing that fake clock by `ms`.
    - `build()` returns the fake clock, so a held case can read `pendingCount()` and `keepAliveReasons()` and call
      `advance`.
    - Existing order assertions become:
      - batched case: `notice`, `gap:<lead>`, `spawn`;
      - single-step case: `notice`, `gap:<lead>`, `spawn`;
      - Try-again case: `notice`, `gap:<lead>`, `spawn`, `spawn`. Retitle it to say there is no second notice and no
        second gap, and tag it `261205-arm`;
      - nothing-elevated case: still `[]`, so no gap either.
    - New case `261205-arm the elevated spawn waits for the lead` (D-01, D-02):
      - Start `setup(deps, ID)` with the gap held, and do not await it.
      - Yield real event-loop turns (`await new Promise((r) => setImmediate(r))`, bounded at 500 turns) until the fake
        clock has one pending timer.
      - Then: `events` is `notice`, `gap:<lead>`; no spawn has been made; `keepAliveReasons()` is `[]`.
      - After `advance(lead - 1)` and a few yielded turns, still no spawn.
      - After `advance(1)` the promise resolves `{ failedElevatedSteps: 0 }`, and `events` ends with exactly one
        `spawn`.
    - New case `261205-arm a notice that throws gets no gap` (D-04): `notifications.show` throws, so `events` is exactly
      `spawn` and setup resolves `{ failedElevatedSteps: 0 }`.
    - The `GOGGame.install` describe's `deps` gains the same auto-firing clock. Its assertions are unchanged.
  </behavior>
  <action>
    **RED first.** Write the tests in the `<behavior>` block before touching `setup.ts`.
    - Import `SETUP_PERMISSION_NOTICE_LEAD_MS` and `waitForPermissionNotice` from `../setup`, and `createFakeClock`
      from `backend/testUtils/fakeClock`, in both test files as each needs them.
    - Build the expected gap entry from the imported constant, never a literal 3000.
    - Keep each file's existing style: real temp files, plain fakes, no `jest.mock` (a new one would break the
      backend-di ceilings), and the `261205-arm` tag in new or retitled case names.
    - Run the first two `<automated>` jest lines and confirm the new and changed cases fail. The new names do not exist
      yet, so `gap:undefined` is expected and never recorded.
    - Commit only the two test files:
      `test(quick-261205-arm): the first GOG setup prompt waits for the permission notice's lead (RED)`.
      The pre-commit hook checks only prettier on staged files, so a RED commit passes it.

    **GREEN.** In `src/backend/storeManagers/gog/setup.ts`:
    - Add `'clock'` to the `Pick<GOGManagerDeps, ...>` union in `SetupDeps`. No caller changes: `GOGManagerDeps` is
      `ManagerDeps`, which already carries `clock`.
    - Export `SETUP_PERMISSION_NOTICE_LEAD_MS = 3_000`. Its doc comment gives D-03's reasons briefly: the banner slides
      in and its title is read; it stays under Windows' default 5 s display so the banner is still up at the prompt;
      it is bounded and not boot work.
    - Export `waitForPermissionNotice(deps: Pick<SetupDeps, 'clock'>): Promise<void>`. It resolves through
      `deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)`, written in exactly that form with no third
      argument. Its doc comment says the boot clock unrefs a timer given no options, so a quit during the wait drains
      the sidecar and raises no prompt (D-02, sidecar exit contract).
    - Do not call the global timer function or a hand-written unref anywhere in this file. The clock owns both.
    - Change `announceSetupElevation` to return `boolean`: `true` after `notify(...)` returns, `false` from its catch.
      Add one sentence to its doc comment: the caller waits only for a notice that went out (quick 261205-arm, D-04).
    - In `runGogSetup`'s finally, replace the bare `announceSetupElevation(deps, gameInfo.title)` statement with
      `if (announceSetupElevation(deps, gameInfo.title)) {`, then `await waitForPermissionNotice(deps)` inside it,
      then the closing brace. Keep it immediately before the unchanged `failed = (await
      runElevatedStepsWithRetry(...)).failed`.
    - Update the comment above the flush to say that the notice goes out and its banner gets a few seconds on screen
      before the first prompt, once, not again on Try again (quick 261205-arm). Update `runGogSetup`'s doc comment the
      same way.
    - Leave the flush inside the `finally`, the `sendGameStatusUpdate` call, `collectGogSetupSteps`, `windowsElevation.ts`,
      `games.ts` and every i18n string exactly as they are. No catalogue changes.

    Run every `<automated>` line. Then commit only `src/backend/storeManagers/gog/setup.ts`:
    `fix(quick-261205-arm): the first GOG setup prompt waits 3 s after the permission notice, on the unref'd boot clock`.
    If the GREEN step had to adjust a test, stage that test file in this commit too, by name.

    Tracer gate: every `<automated>` line must be green before Task 2 starts.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts   # the cross-platform guard CI runs [HEAD=7 passed @a23d637b7; EXPECT>=9 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts src/backend/storeManagers/gog/__tests__/setup.engine.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts   # Tests: line [HEAD=48 passed, 4 suites @a23d637b7; EXPECT>=52 passed, 0 failed on win32]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath $(ls src/backend/storeManagers/gog/__tests__/*.test.ts)   # no collateral [HEAD=180 passed, 3 failed @a23d637b7, the 3 being gogImportGame's `GOGGame.launch: comet` cases; EXPECT>=184 passed and exactly those 3 failed]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)'   # the one wait, no timer options; comments stripped [HEAD=0; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'if (announceSetupElevation(deps, gameInfo.title))'   # the gate in the flush [HEAD=0; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -cE '(^|[^.[:alnum:]_])setTimeout\('   # no bare global timer: the clock owns the unref [HEAD=0; EXPECT==0]</automated>
    <automated>grep -c "| 'clock'" src/backend/storeManagers/gog/setup.ts   # SetupDeps picks the boot clock [HEAD=0; EXPECT==1]</automated>
    <automated>pnpm -s codecheck && npx eslint src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts && npx prettier --check src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts   # exit status; eslint 0 errors [HEAD exit 0, 11 warnings; EXPECT exit 0]</automated>
    <automated>pnpm -s find-deadcode   # knip ratchet; the two new exports are imported by the tests [HEAD PASS, 308 baselined @a23d637b7; EXPECT PASS, 308 baselined]</automated>
    Formatter: all three paths report `{ "ignored": false, "inferredParser": "typescript" }` (measured), so the prettier
    check above is real. This task writes no ignored path.
  </verify>
  <done>
    - On Windows, a GOG setup with elevated steps sends the notice, waits `SETUP_PERMISSION_NOTICE_LEAD_MS` on
      `deps.clock`, then spawns. Try again spawns again with no notice and no wait. Nothing elevated means no notice
      and no wait. A throwing notice means no wait.
    - The wait's timer has no keep-alive reason, and the lead is between 1 and 5000 ms, both pinned by the CI-run
      cross-platform tests.
    - The elevated arguments, the single prompt and `failedElevatedSteps` are unchanged. The existing decode and
      byte-identical-retry assertions still pass.
    - Two commits, RED then GREEN, each staged by explicit path.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with a Resolution and file its Windows live check</name>
  <files>.planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md, .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md, .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md</files>
  <action>
    **Close the todo (per D-05).**
    - Run `git mv` on `.planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`
      to move it into `.planning/todos/completed/`. Leave its frontmatter alone: `completed/` is exempt from the triage
      gate.
    - Append `## Resolution (quick 261205-arm, 2026-12-05)`. Write it in the bold-lead prose of
      `.planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md`, wrapped at 120 columns
      by hand. `.planning/` is prettier-ignored. Cover:
      - **Cause.** The notice was handed to Windows immediately before `runElevatedStepsWithRetry`, and PowerShell
        reached the UAC secure desktop within the same second, so the banner had no time on screen.
      - **Change.** `SETUP_PERMISSION_NOTICE_LEAD_MS` (3000 ms) and `waitForPermissionNotice` on `deps.clock`.
        `announceSetupElevation` now returns whether the notice went out, and `runGogSetup` waits only then, before
        the first prompt.
      - **Why (a), not (b).** Give D-01's reasons in short: on Windows the walk between the first queued step and the
        flush is local file reads and array pushes, so (b) buys milliseconds. An earlier send announces prompts that
        may not come, and a combination is all padding.
      - **Decisions.** D-02 to D-04, one line each: the boot clock unrefs the timer, and a quit during the wait raises
        no prompt; why 3 s, a judgment the live check confirms; the gap is tied to the notice, and Try again keeps
        bjw's D-B. Say plainly that only D-B's "no delay added" clause is reopened, and that D-A is unchanged.
      - **Stall window.** The 3 s counts inside the 8-minute window of
        `2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md`. That todo is
        unchanged.
      - **Verified.** Task 1's test counts and both commit shas. Say that the win32 order cases ran on this machine and
        that CI skips them, so the CI-run guard is `setupFailure.test.ts` (the lead's bound and the unref'd timer).
      - **Not verified live.** Whether the banner is on screen before the prompt dims the desktop. Point at the new
        live-check todo by file name.
      - Name no user path.

    **File the live check** at `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`.
    Shape it on `.planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md`.
    - Frontmatter keys in this order:
      - `created: 2026-12-05T12:00:00Z`;
      - `title:` quoted, `Live-check on Windows that the GOG setup permission notice is on screen before the UAC prompt dims the desktop`;
      - `area: gog-install`;
      - `files:` listing `src/backend/storeManagers/gog/setup.ts`;
      - then, on consecutive lines, bare and lowercase: `severity: minor`, `platform: windows`, `ready: live-gate`;
      - `found_by:` quoted, `Owed by quick 261205-arm, 2026-12-05: unit-tested on a fake clock, never seen at a live UAC prompt`.
    - `## Problem`: two or three sentences. Quick 261205-arm added a 3 s lead on the unref'd boot clock between the
      `Windows will ask for permission` notice and the first elevated spawn, and none on Try again. The order is
      unit-tested, but no live prompt has been seen. The source todo is
      `.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`.
    - `## What to check`, run in `pnpm tauri:dev` on Windows, installing a GOG game whose setup elevates (Balrum, GOG
      id 1769415595, was used before):
      1. The banner appears and is readable before the UAC prompt dims the desktop. In
         `%LOCALAPPDATA%\GameLib\logs\gamelib.log`, the `notify(): "Windows will ask for permission"` line is about 3 s
         before `Running N elevated steps under one prompt`.
      2. Decline the prompt and choose Try again. There is no second notification, and the prompt returns without the
         3 s pause.
      3. Note whether Focus Assist or Do Not Disturb was on. No ordering can beat a held banner, and the retry dialog's
         wording is the fallback.
      4. If the banner is still not seen before the dim, or 3 s feels slow, record the measured gap and file a todo to
         retune `SETUP_PERMISSION_NOTICE_LEAD_MS`.
    - `## Links`: quick 261205-arm, quick 261204-bjw (D-A, D-B), quick 261204-vo6, and the closed source todo.

    Commit: `docs(quick-261205-arm): close the permission-notice timing todo and file its Windows live check`.
    - Stage, each by name: the completed path, the new live-check path, and the pending source path if `git mv` has not
      already staged its deletion. A "pathspec did not match" error on the old path means it is already staged.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md && test ! -e .planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md && grep -c '^## Resolution (quick 261205-arm, 2026-12-05)$' .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md   # [HEAD=error @a23d637b7; EXPECT==1]</automated>
    <automated>grep -c '2026-12-05-gog-setup-permission-notice-lead-live-check.md' .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md   # the Resolution points at the live check [HEAD=error; EXPECT>=1]</automated>
    <automated>grep -c '261205-arm' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # [HEAD=error (file absent); EXPECT>=2]</automated>
    <automated>awk '/^severity: /{s=NR; sv=$0} /^platform: /{p=NR; pv=$0} /^ready: /{r=NR; rv=$0} END{exit !(sv=="severity: minor" && pv=="platform: windows" && rv=="ready: live-gate" && p==s+1 && r==p+1)}' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # the three triage keys, bare, in order, consecutive [HEAD=error; EXPECT exit 0]</automated>
    <automated>grep -cE '^[1-4]\. ' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # the four check items [HEAD=error; EXPECT==4]</automated>
    <automated>pnpm -s planning-gates   # [HEAD=12/12 @a23d637b7; EXPECT==12/12]</automated>
    Formatter: every path this task writes is under `.planning/`, which is prettier-ignored (measured
    `{ "ignored": true, "inferredParser": null }`). The prettier check is left out, because a `--check` over these
    paths would match no file and prove nothing. Wrap and indentation are hand-matched to the sibling todos.
  </verify>
  <done>
    - The source todo is in `completed/` with a Resolution recording (a) over (b) and D-02 to D-04, and is gone from
      `pending/`.
    - The new Windows live-check todo is in `pending/` with its three triage keys bare and consecutive, and four
      check items.
    - Planning gates pass 12/12.
    - One commit, staged by explicit path.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar → Windows UAC prompt | GameLib's elevated launch. The new wait sits just before it and must never change what is elevated |
| Rust shell stdin → sidecar lifetime | The sidecar exits by event-loop drain at stdin EOF. A new timer must not hold the loop |
| user → notice → prompt | The 3 s gap is a window between GameLib's notice and GameLib's own prompt |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261205-arm-01 | Elevation of privilege | `runGogSetup` flush | medium | mitigate | The wait is a side step before an unchanged `runElevatedStepsWithRetry(deps, elevated, ...)`. No `ElevatedStep` is built, changed or reordered. The existing win32 assertions on the decoded `-EncodedCommand` lines and on byte-identical retry args still run and must pass (Task 1's second jest line) |
| T-261205-arm-02 | Denial of service | sidecar exit contract (`waitForPermissionNotice`) | medium | mitigate | The timer goes through `deps.clock.setTimeout` with no options, so the boot clock unrefs it (Phase 66 D-04). The CI-run test asserts `keepAliveReasons()` is empty. The lead is one constant, tested at 5000 ms or less. A grep gate forbids a bare global timer in `setup.ts`. It is not boot work |
| T-261205-arm-03 | Denial of service | quit during the wait | low | accept | With the timer unref'd, a quit during the 3 s lets the sidecar drain, and the prompt is never raised. The install is left as any mid-setup quit leaves it, and the existing quit confirmation for in-flight operations already guards that path |
| T-261205-arm-04 | Spoofing (social engineering) | the 3 s gap between notice and prompt | low | accept | Another process's UAC prompt arriving in the gap could be taken for GameLib's. That needs code already running as the user, which can raise a prompt at any time without this gap. The notice names the game and never says to always accept, and the UAC prompt's details view stays the authority. The gap is only 3 s, before the first prompt only |
| T-261205-arm-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added. No `package.json` or `Cargo.toml` change |
</threat_model>

<verification>
- Every `<automated>` line in Tasks 1 and 2 is green.
- Re-read the final `runGogSetup`:
  - the flush is still in the `finally`, so a throw still flushes and propagates;
  - inside `if (elevated.length > 0)` the order is: the redist status update, then
    `if (announceSetupElevation(...)) await waitForPermissionNotice(deps)`, then the retrying runner;
  - the return value is still only the elevated failure count.
- `git diff --stat HEAD~3` touches exactly the paths in `files_modified`. `windowsElevation.ts`, `games.ts` and every
  locale file are not among them.
- `git log --oneline -3` shows the `test` (RED), `fix` and `docs` commits for quick-261205-arm. `git status` shows only
  the other sessions' paths listed under Working tree hygiene.
</verification>

<success_criteria>
- On Windows, installing (or updating or moving) a GOG game whose setup elevates sends `Windows will ask for
  permission`, then waits 3 s, then raises the UAC prompt, so the banner has time on screen before the desktop dims.
- Try again raises the prompt again at once, with no second notice.
- The wait cannot keep the sidecar alive past stdin EOF, and it is bounded.
- The elevation itself is unchanged.
- The todo is closed with its (a)-over-(b) reasoning, and the live observation it still owes is a pending Windows
  live-check todo that the triage gate accepts.
</success_criteria>

<output>
Create `.planning/quick/261205-arm-the-gog-setup-permission-notice-goes-out/261205-arm-SUMMARY.md` when done.
</output>
