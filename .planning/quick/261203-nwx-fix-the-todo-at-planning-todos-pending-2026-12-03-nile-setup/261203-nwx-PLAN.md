---
phase: quick-261203-nwx
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/nile/windowsPostInstall.ts
  - src/backend/storeManagers/nile/setup.ts
  - src/backend/storeManagers/nile/games.ts
  - src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts
  - src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts
  - src/backend/storeManagers/nile/__tests__/setupFailure.test.ts
  - src/common/types/nile.ts
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md
  - .planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md
  - .planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md
files_deleted:
  - .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md
autonomous: true
requirements: ["quick:261203-nwx"]

must_haves:
  truths:
    - "On Windows, nile setup waits for each fuel.json post-install program to exit before it starts the next one and before the install reports done. A win32 test proves a program that sleeps and then writes its file has written it the moment `setup()` resolves (no polling), and that two actions never run at the same time"
    - "Only the program's own process is waited for: a program that leaves a background process behind does not hold the install open. A win32 test starts a program that leaves a detached child sleeping 20 s, and `setup()` resolves in under 10 s with the child's late file not yet written"
    - "A program that does not start (a missing program, a declined permission prompt) is a failure whatever ValidReturns says. A program that exits is judged by its exit code: against the action's own ValidReturns when it lists at least one integer, otherwise against 0, 1638, 1641 and 3010. Every outcome is logged with the exit code or the PowerShell error message"
    - "After a round with any failure, one dialog asks Try again / Install anyway / Cancel. Try again runs only the failed actions again, in their order, with byte-identical argv. Install anyway keeps the game installed. Cancel, Esc, closing the dialog and a dialog that fails all mean Cancel"
    - "On Cancel the install fails: the game leaves nile's installed.json, the in-memory installed state and cached install info are dropped, the library is refreshed, the downloaded files stay on disk, no shortcut is created, and `install()` resolves `status: 'error'` so the queue reports Installation Failed"
    - "`HideWindow: true` (the boolean true only) starts the program with `-WindowStyle Hidden`; powershell.exe itself is spawned with `windowsHide: true`"
    - "Every fuel.json Command and Arg still reaches PowerShell only through the quick 261203-a4o literals: all eleven a4o round trips, including the three argument-injection cases and the command-injection case, pass unchanged in intent"
    - "The todo is in `completed/` with a Resolution, and a live-check todo carrying `severity: medium`, `platform: windows`, `ready: live-gate` is in `pending/`"
  artifacts:
    - path: src/backend/storeManagers/nile/windowsPostInstall.ts
      provides: "The waiting statement builder, the result parser, the ValidReturns judge, the in-order runner and the retry loop, with the measured facts in its header"
      contains: "export function parsePostInstallResult"
    - path: src/backend/storeManagers/nile/setup.ts
      provides: "setup() resolving NileSetupResult, and the Try again / Install anyway / Cancel question"
      contains: "export async function askNileSetupRetry"
    - path: src/backend/storeManagers/nile/games.ts
      provides: "The install withdrawal after a cancelled setup failure, and shortcuts created only after setup succeeds"
      contains: "export function withdrawNileInstallAfterSetupFailure"
    - path: src/backend/storeManagers/nile/__tests__/setupFailure.test.ts
      provides: "Any-OS cases for the retry loop, the dialog and the withdrawal (ubuntu CI runs these)"
    - path: src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts
      provides: "Real-PowerShell cases for waiting, ordering, exit codes, a failed start, a left-behind process and the install() withdrawal (win32 only, not elevated, fake HOME)"
  key_links:
    - from: src/backend/storeManagers/nile/games.ts
      to: src/backend/storeManagers/nile/setup.ts
      via: "install() reads `blockingFailures` from the awaited `setup()` and calls `withdrawNileInstallAfterSetupFailure` when it is above 0"
      pattern: "blockingFailures > 0"
    - from: src/backend/storeManagers/nile/setup.ts
      to: src/backend/storeManagers/nile/windowsPostInstall.ts
      via: "the Windows branch of `runNileSetup` hands the actions, the game folder and `askNileSetupRetry` to `runPostInstallActionsWithRetry`"
      pattern: "runPostInstallActionsWithRetry\\("
    - from: src/backend/storeManagers/nile/windowsPostInstall.ts
      to: src/backend/utils/powershellLiteral.ts
      via: "Command, Args and the game folder still go through the shared literal builders (unchanged from a4o)"
      pattern: "from 'backend/utils/powershellLiteral'"
---

<objective>
Close the todo `2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start`
(severity medium, platform windows, ready code).

On Windows, `runNileSetup` (`src/backend/storeManagers/nile/setup.ts:182-196`) spawns `powershell` with a `Start-Process`
statement that does not wait, and drops the `spawnAsync` result. The install reports done while the programs may still be
running, several may run at once, and a program that never started (declined permission prompt, missing file) is
invisible. `ValidReturns`, `AlwaysRun` and `HideWindow` (`src/common/types/nile.ts:88-94`) are never read. Since quick
261203-a4o, actions with two or more Args start for the first time, so programs that ask for elevation now show prompts
nobody waits for.

Purpose: an Amazon install on Windows finishes only after its post-install programs have run, reports a program that did
not run or failed, lets the user try again, and does not claim an installed game when setup did not finish. The GOG side
is the model (quick 261129-21q: wait, count failures, offer Try again, fail the install).

Output:
- a waiting `Start-Process` statement with a parseable result, a ValidReturns judge and an in-order runner
  (`nile/windowsPostInstall.ts`);
- `setup()` resolving `NileSetupResult`, a three-button question, and the install withdrawal in `nile/games.ts`;
- any-OS cases plus real-PowerShell cases on win32;
- the todo closed, field docs on the fuel.json type, and a live-check todo filed.

Execution host: a quick-batch worktree on this Windows 11 machine. Do not push. Do not write STATE.md, ROADMAP.md or
BATCH.json. The main checkout has three unrelated modified files (`src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
`src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs`,
`src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`): never touch, stage or
revert them. Stage only this plan's paths by name; never `git add -A` or `git add .`. Never run `git checkout -- <file>`
(the husky post-checkout hook runs `pnpm install`).
</objective>

<decisions>
The todo says "Decide what a failed start and a non-zero exit mean for each of `ValidReturns` and `AlwaysRun` before
wiring them". There is no CONTEXT.md for a quick item, so these are planner decisions, cited by id in the tasks.

- **PD-01 Wait for the program, not for what it leaves behind.** The statement starts the program with `-PassThru` and
  waits on the returned process (`WaitForExit()`), not with Start-Process's own wait switch. In Windows PowerShell 5.1
  that switch puts the program in a job object and waits until every process in it has ended, so a program that starts a
  tray helper or an updater would hold the install open for as long as that helper runs (Task 1 measures it once by hand
  on this host and records the result in the header). A bootstrapper that hands off to a child and exits is waited for
  until it exits, which is never less than today (no wait at all). Actions run one after another.
- **PD-02 Three outcomes.** The statement reports exactly one of: the program's exit code; "no process to wait for"
  (Start-Process returned nothing because the shell handed the file to a running program); or a failure (Start-Process
  threw, or waiting threw: a declined prompt, a missing program). A failure is a failure whatever `ValidReturns` says,
  because there is no exit code to compare. "No process" is logged as a warning and not counted, because nothing can be
  judged.
- **PD-03 ValidReturns.** When the action's `ValidReturns` is an array with at least one integer, an exit code is a
  success only if it is one of those integers (the publisher's list, honoured as written, never merged with defaults).
  When it is absent, empty, not an array, or holds no integer, the success codes are 0, 1638, 1641 and 3010 (Windows
  Installer: success; another version of the product is already installed; success with a restart started; success with
  a restart required). Most redistributables are MSI-based. Prior art: grid-launcher's `DEFAULT_VALID_RETURNS` is 0, 1638,
  3010.
- **PD-04 AlwaysRun changes nothing here, on purpose.** GameLib runs PostInstall only after an install: `update()` does
  not run it, and the `prepareLaunch` hook in `storeManagers/index.ts` runs only on the Wine path, never the Windows
  branch. No failure skips a later action, so every action already runs every time setup runs. `AlwaysRun` therefore
  changes neither which actions run nor what a failure means: a failed `AlwaysRun` action is a failure like any other,
  and a retry runs only the failed actions. No public definition of the field exists (searched 2026-12-03: Heroic, irori
  and grid-launcher all ignore it), so wiring behaviour to it would be a guess. The decision is written on the type.
- **PD-05 HideWindow.** `HideWindow === true` adds `-WindowStyle Hidden` to the statement; any other value leaves the
  window style alone. powershell.exe itself is spawned with `windowsHide: true` (as GOG's `spawnElevated` does), because
  it now lives for as long as the program runs.
- **PD-06 Retry with three buttons.** After every action has run once, any failure raises one dialog: Try again /
  Install anyway / Cancel, with `cancelId` on Cancel. Try again runs only the failed actions again, in their order; the
  loop repeats while failures remain and the answer is Try again. This departs from GOG's two buttons on purpose: GOG's
  only failure is a declined prompt, which the user can always fix, while a missing program or an exit code outside
  `ValidReturns` cannot be fixed by the user, and without Install anyway such a game could never be installed.
- **PD-07 Fail the install on Cancel.** The game is not marked installed: its entry leaves nile's `installed.json`, the
  in-memory installed map is reloaded, the cached install info is dropped and the library is refreshed (the same
  `refreshLibrary` message `uninstall()` sends). The downloaded files stay, as GOG's withdrawal leaves them, so Install
  again runs the setup again. Shortcuts move after the setup check so a withdrawn install creates none. A rejected spawn
  (powershell.exe missing) still propagates, unchanged.
- **Out of scope:** the Wine branch (macOS and Linux) is unchanged. It already waits (`wait: true`), and the todo is
  Windows-only.
</decisions>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md
@.planning/quick/261203-a4o-fix-the-todo-at-planning-todos-pending-2026-11-29-nile-setup/261203-a4o-SUMMARY.md
@src/backend/storeManagers/nile/windowsPostInstall.ts
@src/backend/storeManagers/nile/setup.ts
@src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts
@src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts

# The GOG model (quick 261129-21q). Read, do not modify.
@src/backend/storeManagers/gog/windowsElevation.ts
@src/backend/storeManagers/gog/__tests__/setupFailure.test.ts

Read by range only (large files):
- `src/backend/storeManagers/nile/games.ts:268-321` (`install()`), `:596-619` (`uninstall()`), `:670-672` (`forceUninstall()`).
- `src/backend/storeManagers/nile/library.ts:130-155` (`removeFromInstalledConfig`, which clears the whole in-memory
  map), `:311-330` (`refreshInstalled`), `:531-544` (`installState`).
- `src/backend/storeManagers/gog/games.ts:105-145` (`withdrawInstallAfterSetupFailure`) and `:576-603` (its call site).
- `src/backend/storeManagers/gog/setup.ts:180-215` (`askSetupElevationRetry`).
- `src/common/types/nile.ts:88-103` (`FuelPostInstall`, `FuelSchema`).

Interfaces this plan creates (names are fixed; the bodies are the executor's):
- `windowsPostInstall.ts`: `DEFAULT_VALID_RETURNS: readonly number[]` (0, 1638, 1641, 3010);
  `type PostInstallResult = { kind: 'exited'; exitCode: number } | { kind: 'not-waited' } | { kind: 'failed'; reason: string }`;
  `parsePostInstallResult(result: { code: number | null; stdout: string; stderr: string }): PostInstallResult`;
  `postInstallActionWorked(result: PostInstallResult, validReturns: unknown): boolean`;
  `postInstallPowerShellArgs(command, args, gameFolder, isFile = isFileOnDisk, opts: { hidden?: boolean } = {})`;
  `runPostInstallActions(deps: { spawnAsync: SpawnAsync }, actions: readonly FuelPostInstallAction[], gameFolder: string): Promise<{ failed: FuelPostInstallAction[] }>`
  where `FuelPostInstallAction = FuelSchema['PostInstall'][number]`;
  `runPostInstallActionsWithRetry(deps, actions, gameFolder, askRetry: () => Promise<'retry' | 'keep' | 'cancel'>): Promise<{ blockingFailures: number; acceptedFailures: number; attempts: number }>` (Task 2).
- `setup.ts`: `interface NileSetupResult { blockingFailures: number }` resolved by the default export;
  `askNileSetupRetry(deps: Pick<NileSetupDeps, 'dialogs'>, title: string): Promise<'retry' | 'keep' | 'cancel'>` (Task 2).
- `games.ts`: `withdrawNileInstallAfterSetupFailure(deps: Pick<ManagerDeps, 'libraryManagers' | 'sendFrontendMessage'>, appName: string, title: string, blockingFailures: number): { status: 'error'; error: string }`.

Formatter facts (measured 2026-12-03, `npx prettier --file-info`, prettier 3.7.4): every `.ts` path above and
`meta/i18nCatalogPresenceBaseline.json` report `"ignored": false`; `public/locales/en/gamelib.json` and every
`.planning/` path report `"ignored": true, "inferredParser": null`, so `--check` over them would prove nothing and is
omitted. `meta/i18nCatalogPresenceBaseline.json` passes `--check` at HEAD `2a8385417`.

Baselines at HEAD `2a8385417` (nile and powershellLiteral files unchanged since a4o's `3f40aab08`):
`windowsPostInstall.test.ts` 18 passed; `setupPostInstall.win32.test.ts` 11 passed on this win32 host;
`pnpm -s planning-gates` 12/12.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): a post-install program is waited for, judged by its exit code, and a failure fails the Amazon install on Windows</name>
  <files>src/backend/storeManagers/nile/windowsPostInstall.ts, src/backend/storeManagers/nile/setup.ts, src/backend/storeManagers/nile/games.ts, src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts, src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts</files>
  <read_first>
    - src/backend/storeManagers/nile/windowsPostInstall.ts (whole file; its header records a4o's measured facts and must stay true)
    - src/backend/storeManagers/nile/setup.ts:162-212
    - src/backend/storeManagers/nile/games.ts:268-321 and :596-619
    - src/backend/storeManagers/nile/library.ts:130-155, :311-330, :531-544
    - src/backend/storeManagers/gog/games.ts:105-145
    - src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts (whole file; the harness is reused)
  </read_first>
  <behavior>
    Any OS (`windowsPostInstall.test.ts`):
    - The statement holds `-PassThru` and `.WaitForExit()`, sets `$ErrorActionPreference` to Stop inside a try/catch,
      still has no `-Verb`, and still carries Command, every Arg and the folder only as a4o's literals.
    - `{ hidden: true }` adds ` -WindowStyle Hidden`; without it the statement has no `-WindowStyle`.
    - The hostile-argument guard is restated so the statement's own `;` separators do not trip it: the statement built
      from the hostile Args, with every single-quoted literal stripped, equals the one built from the same number of
      plain Args, stripped the same way.
    - `parsePostInstallResult`: code 0 with stdout holding the exit marker for 7 gives `exited` 7 (CRLF and a trailing
      newline tolerated; the last marker line wins); a negative code such as -1073741819 parses; the none marker gives
      `not-waited`; a non-zero code gives `failed` with the first stderr line as `reason`; code 0 with no marker gives
      `failed` ("no result reported"); code `null` (killed or timed out) gives `failed`.
    - `postInstallActionWorked`: `exited` 3010 with `undefined` is true; `exited` 5 with `undefined` is false; `exited` 7
      with `[0, 7]` is true; `exited` 1638 with `[0]` is false; `exited` 1641 with `[]` is true; `['x', 0]` acts as `[0]`;
      a non-array acts as absent; `failed` is false for every list; `not-waited` is true.
    - `runPostInstallActions` with a fake `spawnAsync`: the second spawn starts only after the first has resolved; every
      spawn is `powershell` with `{ cwd: gameFolder, windowsHide: true }`; `failed` lists exactly the actions judged
      failed, in order; `HideWindow: true` reaches the argv as `-WindowStyle Hidden`; a rejecting spawn propagates.
    Win32 only, real powershell.exe, no elevation (`setupPostInstall.win32.test.ts`):
    - A program that sleeps 1.5 s and then writes its file: the file exists when `setup()` resolves, read without polling.
    - Two actions: the second records whether the first's output file already existed when it started; it did.
    - Exit 7 with `ValidReturns: [0]` resolves `blockingFailures` 1; exit 7 with `[0, 7]` resolves 0; exit 3010 with no
      ValidReturns resolves 0; exit 5 with no ValidReturns resolves 1.
    - A Command that names no file anywhere resolves `blockingFailures` 1 and does not throw.
    - A program that leaves a detached child (the child sleeps 20 s and then writes a late file) and exits 0:
      `setup()` resolves in under 10 s and the late file does not exist yet. The child is killed by its recorded PID
      before the test ends.
    - `NileGameManager.install()` with a stubbed `runRunnerCommand` and a program exiting 7 under `ValidReturns: [0]`
      resolves `{ status: 'error' }` with an error naming the setup, calls `removeFromInstalledConfig` with the id, sends
      `refreshLibrary` for `nile`, and leaves the game folder's files in place. The same install with a program exiting
      0 resolves `{ status: 'done' }` and withdraws nothing.
    - The existing eleven a4o cases still pass; their polling helpers may stay.
  </behavior>
  <action>
    RED first: write the behaviour cases above and run them against the untouched source; record which fail and with
    what (the SUMMARY needs the RED table, as a4o's has). Commit the failing tests on their own.

    Then, per PD-01, PD-02 and PD-05, change `postInstallPowerShellArgs` in `windowsPostInstall.ts`. Keep the a4o
    `-FilePath`, `-ArgumentList` and `-WorkingDirectory` construction exactly as it is. Add `-PassThru`, and ` -WindowStyle
    Hidden` when `opts.hidden` is true, to that Start-Process. Wrap it: set `$ErrorActionPreference` to `'Stop'`, then a
    `try` block that assigns the process to `$p`, reads `$p.Handle` once (Windows PowerShell 5.1 can report an empty
    ExitCode when no handle was held before the process ended), calls `$p.WaitForExit()` and writes one marker line with
    `$p.ExitCode` to stdout; when `$p` is null it writes the none marker instead. The `catch` writes
    `$_.Exception.Message` to stderr through `[Console]::Error.WriteLine` and runs `exit 1`. Use exported constants for
    the marker text, so the parser and the statement cannot drift. Only this module's own fixed text sits outside a
    literal; no fuel.json value is ever interpolated anywhere but inside a4o's literals.

    Add `DEFAULT_VALID_RETURNS`, `parsePostInstallResult` and `postInstallActionWorked` to the same module, per PD-02 and
    PD-03, with the semantics in the behaviour list. `postInstallActionWorked` filters `validReturns` to integers before
    deciding which list applies.

    Add `runPostInstallActions(deps, actions, gameFolder)`: for each action in order, build the argv (`action.Args ?? []`,
    `{ hidden: action.HideWindow === true }`), log `Setup: Executing` as today, await `deps.spawnAsync('powershell', argv,
    { cwd: gameFolder, windowsHide: true })`, parse, judge with `action.ValidReturns`, and log under `LogPrefix.Nile`:
    `logInfo` for a success with its exit code; `logWarning` for an exit code outside the list (name the code and the
    list that applied); `logWarning` for `failed` with the reason cut to its first line and at most 300 characters;
    `logWarning` for `not-waited`. Collect the failed actions and return them. No failure stops a later action (PD-04). A
    rejected spawn is not caught.

    In `setup.ts`, per PD-07, export `NileSetupResult` and make the default export resolve it. Every early return and the
    non-Windows paths resolve a frozen `{ blockingFailures: 0 }` constant (GOG's `NO_FAILED_STEPS` pattern). The Windows
    branch of `runNileSetup` calls `runPostInstallActions(deps, postInstall, basePath)` and resolves `blockingFailures`
    as the number of failed actions; the Wine loop below it is unchanged. The `prepareLaunch` hook in
    `storeManagers/index.ts` awaits and ignores the result, which needs no change.

    In `games.ts`, per PD-07, export `withdrawNileInstallAfterSetupFailure(deps, appName, title, blockingFailures)`:
    call `deps.libraryManagers.nile.removeFromInstalledConfig(appName)`, then `refreshInstalled()` (the removal clears
    the whole in-memory map, so the other installed games must be read back), then `installState(appName, false)`, then
    `deps.sendFrontendMessage('refreshLibrary', 'nile')`; log a warning naming the title and the count, saying the
    downloaded files were left in place; return `{ status: 'error', error: 'Amazon setup did not finish (a setup program
    did not start or reported an error)' }`. In `install()`, keep `installState(this.id, true)` and the metadata read
    before `setup()`, read `blockingFailures` from the awaited `setup()` on Windows, return the withdrawal when it is
    above 0, and move the `void this.addShortcuts()` block after that check so a withdrawn install creates no shortcut.

    Rewrite the header paragraph of `windowsPostInstall.ts` that says the statement has no wait and points at this
    todo: state PD-01's waiting rule, PD-02's outcomes, PD-03's defaults and PD-05, with the date. Measure once by hand
    on this host, with real powershell.exe and the detached-child probe, how long Start-Process's own wait switch holds
    versus `-PassThru` with `WaitForExit()`, and record both numbers in that paragraph as a4o recorded its facts. Do not
    add that comparison as a test.

    Win32 test harness: reuse `createRealRunner()` and `createRunnerSpawnAsync()` (fake HOME for every child), and add a
    `dialogs` fake that answers Cancel (`response: 2`) and counts its calls to both the `runSetup` deps and the
    `install()` deps, so the cases keep their meaning once Task 2 asks the question. Write new probe scripts beside the
    existing `PROBE` (for example one taking an output file, a delay and an exit code, and one that starts a detached
    `process.execPath` child with `stdio: 'ignore'`, writes the child's PID and exits). The probe passes no `env` of its
    own, so the child inherits the harness profile and `fakeHomeIsolation.test.ts` stays green. For the `install()`
    cases construct `NileGameManager` with cast stub deps in the style of `gog/__tests__/setupElevation.win32.test.ts`:
    `config.getSettings` returns `disableLogs: true` and every shortcut setting false, so no real shortcut is written;
    `libraryManagers.nile` stubs `runRunnerCommand`, `installState`, `getInstallMetadata` (path is the temp folder),
    `getGameInfo`, `fetchFuelJSON`, `removeFromInstalledConfig` and `refreshInstalled`, recording calls. Register every
    temp folder for cleanup as the existing harness does; assert no `gl-nwx-*` folder is left and no probe process is
    left running.

    Update the a4o builder cases whose exact statement changed (the four-argv case, the no-arguments case, the case that
    asserted no wait) to the new shape. Keep every quoting assertion. GREEN, then commit.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts   # [HEAD 2a8385417: 18 + 11 passed; EXPECT more passed than 29, 0 failed, 0 skipped on this win32 host]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/utils/__tests__/powershellLiteral.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setup.engine.test.ts src/backend/__tests__/storeLaunchHooks.test.ts src/backend/__tests__/fakeHomeIsolation.test.ts   # [EXPECT 0 failed: the shared literals, the GOG suites, the macOS engine path through nile setup, the launch hook and the fake-HOME gate]</automated>
    <automated>grep -v '^\s*//' src/backend/storeManagers/nile/games.ts | grep -v '^\s*\*' | grep -c 'withdrawNileInstallAfterSetupFailure'   # [HEAD=0; EXPECT>=2: the definition and the install() call]</automated>
    <automated>grep -v '^\s*//' src/backend/storeManagers/nile/setup.ts | grep -v '^\s*\*' | grep -c 'runPostInstallActions'   # [HEAD=0; EXPECT>=1]</automated>
    <automated>pnpm -s codecheck && pnpm -s boundaries && pnpm -s backend-di-ceilings && pnpm -s find-deadcode</automated>
    <automated>npx eslint src/backend/storeManagers/nile/windowsPostInstall.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/games.ts src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts && npx prettier --check src/backend/storeManagers/nile/windowsPostInstall.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/games.ts src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts</automated>
  </verify>
  <done>On this win32 host, setup() waits for each program in turn, resolves before a left-behind background process
  ends, counts a failed start and an exit code outside ValidReturns (or outside 0, 1638, 1641, 3010) as failures, and
  install() withdraws the game and resolves status 'error' on a failure while leaving its files. Every a4o case passes.
  Two commits: the RED tests, then the fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Try again / Install anyway / Cancel after a failed post-install program</name>
  <files>src/backend/storeManagers/nile/windowsPostInstall.ts, src/backend/storeManagers/nile/setup.ts, src/backend/storeManagers/nile/__tests__/setupFailure.test.ts, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - src/backend/storeManagers/gog/windowsElevation.ts:180-207 (`runElevatedStepsWithRetry`)
    - src/backend/storeManagers/gog/setup.ts:180-215 (`askSetupElevationRetry`)
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts (whole file: the real-i18next setup and the dialog cases)
    - src/backend/host/dialogs.ts:1-10 (a dismissal and a transport error resolve the caller's `cancelId`)
    - public/locales/en/gamelib.json:13-42 (`box`, with `box.cancel` and `box.gog.setupElevationDeclined`)
  </read_first>
  <behavior>
    Any OS (`setupFailure.test.ts`, new; fake `spawnAsync` reporting chosen exit markers; no process spawned):
    - Every action passes: no question, `{ blockingFailures: 0, acceptedFailures: 0, attempts: 1 }`.
    - Two of three actions fail, then Try again and both pass: the second round spawns only those two, in order, each
      with argv byte-identical to its first spawn; `blockingFailures` 0, `attempts` 2, one question.
    - A failure, then Install anyway: `blockingFailures` 0, `acceptedFailures` equal to the failures left, no further spawn.
    - A failure, then Cancel: `blockingFailures` equal to the failures left, no further spawn.
    - A failure that persists, answered Try again, Try again, then Cancel: three rounds and three questions, each round
      spawning only the actions that still failed, and `blockingFailures` equal to the failures left after round three.
    - No actions: no spawn, no question, `attempts` 0.
    - `askNileSetupRetry`: one `showMessageBox` call with `type: 'warning'`, title "Setup didn't finish", buttons
      `['Try again', 'Install anyway', 'Cancel']`, `cancelId: 2`, `defaultId: 0`, and a message holding the game title
      unescaped (`Tom & Jerry`, never `&amp;`). Response 0 gives `retry`, 1 gives `keep`, 2 gives `cancel`; a rejected
      dialog and missing `dialogs` give `cancel`.
    - `withdrawNileInstallAfterSetupFailure` with recording stubs: `removeFromInstalledConfig(id)`, `refreshInstalled()`,
      `installState(id, false)` and `sendFrontendMessage('refreshLibrary', 'nile')` in that order; result status `error`
      with an error containing `setup`; a file in a real temp game folder is still there.
    - `setup()` for a game whose fuel.json lists no PostInstall resolves `{ blockingFailures: 0 }` and spawns nothing.
  </behavior>
  <action>
    RED first, as in Task 1; commit the failing tests on their own.

    Per PD-06, add `runPostInstallActionsWithRetry(deps, actions, gameFolder, askRetry)` to `windowsPostInstall.ts`,
    built on Task 1's `runPostInstallActions`: run all actions; while the failed list is non-empty, log a warning, ask;
    on `retry` run only the failed actions again (the same action objects, so the argv is rebuilt from identical input
    and comes out byte-identical); on `keep` return with `acceptedFailures` set to the failures left and
    `blockingFailures` 0, logging a warning that the user kept the game; on `cancel` return with `blockingFailures` set.
    Empty `actions` returns `attempts` 0 without asking. The loop is bounded only by the user's answers, as GOG's is; a
    rejected spawn propagates and asks nothing.

    In `setup.ts`, export `askNileSetupRetry(deps, title)`, modelled on GOG's `askSetupElevationRetry`: a warning
    `showMessageBox` whose title is `gamelib:box.nile.setupFailed.title` ("Setup didn't finish"), whose message is
    `gamelib:box.nile.setupFailed.message` with the default "GameLib couldn't finish setting up {{title}}: one or more of
    its setup programs didn't start or reported an error, so the game may not run. If Windows asked for permission,
    choose Try again and then Yes. Install anyway finishes the install without them. Cancel stops the install and keeps
    the downloaded files, so installing it again runs the setup again." and `{ title, interpolation: { escapeValue:
    false } }`; buttons `gamelib:box.nile.setupFailed.retry` ("Try again"), `gamelib:box.nile.setupFailed.keep`
    ("Install anyway") and `gamelib:box.cancel` ("Cancel"); `defaultId: 0`; `cancelId: 2`, so Esc, closing the dialog
    and a failed transport all land on Cancel. Response 0 maps to `retry`, 1 to `keep`, anything else to `cancel`; the
    whole call sits in a try/catch that returns `cancel`. Wire the Windows branch of `runNileSetup` to
    `runPostInstallActionsWithRetry(deps, postInstall, basePath, () => askNileSetupRetry(deps, title))`, where `title` is
    the game title `setup()` already has (pass it down), and resolve `blockingFailures` from its result. `games.ts` needs
    no change: it already withdraws when `blockingFailures` is above 0.

    Add the three new keys to `public/locales/en/gamelib.json` by running `pnpm i18n` (the parser writes only `en`,
    sorted, 4-space indent), then confirm `pnpm i18n --fail-on-update` changes nothing more and
    `public/locales/en/translation.json` is untouched. Regenerate the presence baseline the way quick 261129-21q did:
    `LINT_TRANSLATIONS_WRITE_BASELINE=1 LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node
    --target=node21 meta/lintTranslations.ts` (the `pnpm lint-translations:gamelib` script starts with `export`, which
    this Windows shell rejects). The baseline diff must add only the three new `box.nile.setupFailed.*` keys to
    `missing`, move `totalPairs` by exactly the pairs added, and change `generatedAt`; anything else in the diff is a
    stop-and-report.

    In `setupFailure.test.ts`, use the real i18next exactly as `gog/__tests__/setupFailure.test.ts` does (`jest.unmock`,
    an `init` with an empty resource set) so the default texts are what the dialog cases see. GREEN, then commit.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/setupFailure.test.ts src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts src/backend/storeManagers/gog/__tests__/setup.engine.test.ts src/backend/__tests__/storeLaunchHooks.test.ts   # [setupFailure.test.ts absent at HEAD; EXPECT 0 failed, 0 skipped on this win32 host]</automated>
    <automated>pnpm i18n --fail-on-update && git diff --quiet HEAD -- public/locales/en/translation.json   # [EXPECT exit 0: the parser changes nothing more, the upstream catalogue is untouched]</automated>
    <automated>grep -c '"setupFailed"' public/locales/en/gamelib.json   # [HEAD=0; EXPECT==1]</automated>
    <automated>LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts   # [EXPECT exit 0, 0 hard failures after the baseline regeneration]</automated>
    <automated>grep -v '^\s*//' src/backend/storeManagers/nile/setup.ts | grep -v '^\s*\*' | grep -c 'cancelId: 2'   # [HEAD=0; EXPECT>=1: the fail-safe is declared]</automated>
    <automated>pnpm -s codecheck && pnpm -s find-deadcode && pnpm -s backend-di-ceilings</automated>
    <automated>npx eslint src/backend/storeManagers/nile/windowsPostInstall.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/__tests__/setupFailure.test.ts && npx prettier --check src/backend/storeManagers/nile/windowsPostInstall.ts src/backend/storeManagers/nile/setup.ts src/backend/storeManagers/nile/__tests__/setupFailure.test.ts meta/i18nCatalogPresenceBaseline.json   # public/locales/en/gamelib.json is prettier-ignored (measured), so it is checked by `pnpm i18n --fail-on-update` above instead</automated>
  </verify>
  <done>A failed round asks Try again / Install anyway / Cancel once; Try again re-runs only the failed actions with
  identical argv; Install anyway keeps the game; Cancel and every dismissal fail the install through Task 1's
  withdrawal. The any-OS cases run on ubuntu CI. The catalogue and the presence baseline carry exactly the three new
  keys. Two commits: the RED tests, then the fix.</done>
</task>

<task type="auto">
  <name>Task 3: record the field decisions on the fuel.json type, close the todo, file the live check</name>
  <files>src/common/types/nile.ts, .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md, .planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md, .planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md</files>
  <read_first>
    - src/common/types/nile.ts:88-103
    - .planning/todos/completed/2026-11-29-nile-setup-hands-powershell-its-post-install-command-unquoted.md (its `## Resolution` is the shape to follow)
    - .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md (the shape of a live-check todo)
  </read_first>
  <action>
    In `src/common/types/nile.ts`, add a one-to-three-line doc comment to each of `ValidReturns`, `AlwaysRun` and
    `HideWindow` on `FuelPostInstall`, stating how GameLib treats it and pointing at `nile/windowsPostInstall.ts`:
    `ValidReturns` per PD-03 (the publisher's list when it holds an integer, else 0, 1638, 1641, 3010; a program that did
    not start fails whatever it lists); `AlwaysRun` per PD-04 (read nowhere, on purpose: setup runs only after an
    install and runs every action every time, and no public definition of the field exists); `HideWindow` per PD-05.
    No type changes.

    Move the todo with `git mv` from `pending/` to `completed/`, then append `## Resolution (2026-12-03)` in the shape of
    the 2026-11-29 nile todo's: the commits; PD-01 to PD-07 in one line each, with the hand-measured wait-switch versus
    `WaitForExit()` numbers from Task 1; the RED and GREEN results that were actually measured (case counts, what failed
    at HEAD and how); and what was not run (no live Amazon install, no program that asks for elevation, so whether an
    elevated program's exit code can be read by a non-elevated PowerShell is unmeasured; CI runs only the any-OS
    cases). Write only what was observed.

    Create `.planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md` modelled on the GOG
    live-check todo: frontmatter `created`, `title`, `area: windows`, `files` (the three nile source files), then exactly
    `severity: medium`, `platform: windows`, `ready: live-gate` in that order, bare and lowercase, then `found_by` naming
    quick 261203-nwx. Body: what is owed live on Windows: an Amazon install whose post-install program asks for
    elevation (accept: GameLib waits and reads its exit code; decline: the dialog appears, Try again prompts again,
    Cancel reports Installation Failed and leaves the game uninstalled with its files on disk); and a real
    redistributable returning 1638 or 3010 finishing as done.

    Commit with explicit paths only. After `git mv`, stage the edited completed path and the new pending path by name,
    check `git status --short` shows exactly this task's paths staged (the old pending path as a rename source, the new
    live-check todo, `src/common/types/nile.ts`) and nothing from the three unrelated files, then commit, chaining with
    `&&` so a failed `git add` stops the commit (a4o's deviation 2).
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md && test ! -e .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md && grep -q '^## Resolution (2026-12-03)' .planning/todos/completed/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md</automated>
    <automated>grep -Pzo 'severity: medium\r?\nplatform: windows\r?\nready: live-gate\r?\n' .planning/todos/pending/2026-12-03-nile-post-install-wait-and-retry-live-check.md > /dev/null && pnpm -s planning-gates | grep -E '12/12 planning gates passed'   # [HEAD 12/12; EXPECT 12/12]</automated>
    <automated>grep -c 'windowsPostInstall' src/common/types/nile.ts   # [HEAD=0; EXPECT>=1: the field docs point at the module that owns them]</automated>
    <automated>pnpm -s codecheck && npx prettier --check src/common/types/nile.ts   # the three .planning paths are prettier-ignored (measured), so they are not checked</automated>
  </verify>
  <done>The todo is in `completed/` with a Resolution that records only measured results, the live-check todo passes
  the triage gate (12/12), the fuel.json type documents how each of the three fields is treated, and the three unrelated
  modified files are untouched. One docs commit.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| publisher fuel.json -> PowerShell statement | `Command`, `Args`, `HideWindow` come from the downloaded game's fuel.json and shape the statement GameLib runs |
| publisher fuel.json -> install decision | `ValidReturns` and the program's exit code decide whether the install is reported done |
| powershell.exe stdout/stderr -> GameLib | the exit marker and the error message are parsed and logged |
| GameLib -> nile installed.json | a cancelled failure removes one entry from nile's own install record |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261203-nwx-01 | Elevation of privilege / Tampering | `postInstallPowerShellArgs` | high | mitigate | Command, every Arg and the folder still enter only through a4o's single-quoted literals; the new text (`-PassThru`, the try/catch, `WaitForExit`, the marker writes, `-WindowStyle Hidden`) is fixed module text. `HideWindow` only selects a constant switch via `=== true`; `ValidReturns` never enters the statement. The a4o injection round trips (three Arg payloads, one Command payload) stay in the win32 suite, and the restated separator guard proves hostile Args add no separator outside a literal. |
| T-261203-nwx-02 | Denial of service | the wait in `runPostInstallActions` | medium | accept | A program that never exits holds the install open, as GOG's elevated wait and nile's own Wine branch (`wait: true`) already do; the user can close the program. PD-01 waits for the program only, so a left-behind background process cannot hold it (win32 test). No timeout is added: installers legitimately run for a long time. |
| T-261203-nwx-03 | Spoofing | `parsePostInstallResult` | low | mitigate | The marker is accepted only when powershell.exe exits 0, and only as an integer or the none token. The program cannot write to PowerShell's stdout: Start-Process uses the shell, which gives it its own console and no inherited handles. A forged or missing marker is a failure, never a success. |
| T-261203-nwx-04 | Information disclosure | setup log lines | low | mitigate | Logged: the Command (already logged before this change), the exit code, the list applied, and the PowerShell error message cut to one line of at most 300 characters. fuel.json holds no secret; no environment or token is logged. |
| T-261203-nwx-05 | Tampering | `withdrawNileInstallAfterSetupFailure` | low | mitigate | Uses the existing `removeFromInstalledConfig`, which filters out only the matching id, then re-reads the file with `refreshInstalled` so other games' state is restored; no file on disk is deleted (any-OS test asserts the game file remains). |
| T-261203-nwx-06 | Repudiation | install result | medium | mitigate | A failed setup is no longer reported as a finished install: Cancel resolves `status: 'error'`, Install anyway is an explicit user choice that is logged with the accepted count. |
| T-261203-nwx-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed by this plan: `package.json`, `pnpm-lock.yaml` and `Cargo.lock` stay untouched (checked in the SUMMARY), so the package-legitimacy gate has nothing to audit. |
</threat_model>

<verification>
- Task 1 and Task 2 jest runs: 0 failed, 0 skipped on this win32 host; the any-OS files (`windowsPostInstall.test.ts`,
  `setupFailure.test.ts`) are what ubuntu CI runs.
- Regression suites: `powershellLiteral`, GOG `windowsElevation`, `setupElevation.win32`, `setupFailure`, `setup.engine`,
  `storeLaunchHooks`, `fakeHomeIsolation` all pass.
- `pnpm codecheck`, `pnpm boundaries`, `pnpm backend-di-ceilings`, `pnpm find-deadcode`, `pnpm planning-gates` (12/12)
  pass; `pnpm i18n --fail-on-update` exits 0; the gamelib translation lint has 0 hard failures.
- eslint and `npx prettier --check` are clean over exactly the `.ts` paths and the baseline JSON written.
- After the runs: no `gl-nwx-*` or `gl-a4o-*` folder in the temp directory and no probe process running.
- `git status` in the main checkout still shows only the three unrelated modified files it had before.
</verification>

<success_criteria>
- An Amazon install on Windows waits for each post-install program in turn and reports done only after they have run.
- A program that did not start or that exited with a code outside its valid list is logged and leads to the
  Try again / Install anyway / Cancel question; Cancel fails the install without claiming an installed game.
- `ValidReturns` and `HideWindow` are honoured; the `AlwaysRun` decision is written on the type with its reason.
- The todo is closed with a measured Resolution and the owed live check is filed.
</success_criteria>

<output>
Create `.planning/quick/261203-nwx-fix-the-todo-at-planning-todos-pending-2026-12-03-nile-setup/261203-nwx-SUMMARY.md`
when done, in the shape of `261203-a4o-SUMMARY.md`: commits table, RED results against the untouched source, tests
actually run with counts, the hand-measured wait numbers, deviations, owed live checks, threat flags.
</output>
