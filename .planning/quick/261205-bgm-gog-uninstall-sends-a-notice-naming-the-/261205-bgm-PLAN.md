---
phase: quick-261205-bgm
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/games.ts
  - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
  - src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - .planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
  - .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
  - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
files_deleted:
  - .planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
autonomous: true
requirements:
  - "quick:261205-bgm"

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "On Windows, a GOG uninstall that finds `unins000.exe` sends exactly one OS notification before its UAC prompt. The title is `Windows will ask for permission`. The body names the game unescaped and says the prompt may name Windows PowerShell. Then it waits `SETUP_PERMISSION_NOTICE_LEAD_MS` on `deps.clock`, then elevates the uninstaller, and the elevated spawn does not happen until the lead has elapsed (D-01, D-02)"
    - "A notice that throws gets no wait. The uninstall still runs the uninstaller, removes both folders and writes the installed store (bjw D-C, arm D-04)"
    - "The elevated uninstall step and its PowerShell argv are byte-identical to before. macOS, Linux and a missing `unins000.exe` send no notice and wait for nothing (D-01)"
    - "On Windows, each DLC uninstaller that an update launches gets its own notice naming the game, then the same lead, then its prompt (D-04)"
    - "Four `gamelib` keys are written by `pnpm i18n`, `pnpm i18n --fail-on-update` exits 0, `translation.json` is unchanged, and the gamelib translation lint reports 0 hard failures after the presence baseline is regenerated (D-05)"
    - "The source todo is in `.planning/todos/completed/` with a Resolution. The open Windows live-check todo carries the uninstall, program-location and DLC items, its three triage keys are still bare and consecutive, and `pnpm planning-gates` passes 12/12 (D-06)"
  artifacts:
    - path: "src/backend/storeManagers/gog/setup.ts"
      provides: "announceUninstallElevation and announceDlcRemovalElevation beside announceSetupElevation, sharing one private sendPermissionNotice and the existing lead"
      contains: "announceUninstallElevation"
    - path: "src/backend/storeManagers/gog/games.ts"
      provides: "the gated notice and wait before the uninstall's and each DLC removal's elevated launch"
      contains: "announceUninstallElevation(this.deps, noticeTitle)"
    - path: "src/backend/storeManagers/gog/__tests__/setupFailure.test.ts"
      provides: "cross-platform (CI-run) tests of both new helpers' wording, unescaped title and return values"
      contains: "261205-bgm"
    - path: "src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts"
      provides: "win32 tests of notice, then gap, then spawn; the spawn held until the lead elapses; a throwing notice with no gap and a completed uninstall"
      contains: "261205-bgm"
    - path: "public/locales/en/gamelib.json"
      provides: "notify.gog.uninstallElevation and notify.gog.dlcRemovalElevation, written by pnpm i18n"
      contains: "uninstallElevation"
    - path: ".planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261205-bgm, 2026-12-05)"
    - path: ".planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md"
      provides: "the owed Windows live observation for the uninstall and DLC notices and the prompt's program location"
      contains: "261205-bgm"
  key_links:
    - from: "GOGGame.uninstall, Windows branch (src/backend/storeManagers/gog/games.ts ~L1318)"
      to: "announceUninstallElevation, then waitForPermissionNotice, then runElevatedSteps with gogUninstallStep"
      via: "the wait runs only when the notice went out, immediately before the unchanged elevated launch"
      pattern: "if \\(announceUninstallElevation\\(this\\.deps, noticeTitle\\)\\)"
    - from: "GOGGame.update DLC-removal loop, Windows branch (games.ts ~L1470)"
      to: "announceDlcRemovalElevation, then waitForPermissionNotice, then runElevatedSteps with the unchanged uninstallExeFile step"
      via: "one notice and one lead per DLC uninstaller prompt"
      pattern: "if \\(announceDlcRemovalElevation\\(this\\.deps, noticeTitle\\)\\)"
    - from: "waitForPermissionNotice and the announce helpers (setup.ts)"
      to: "this.deps.clock and this.deps.notifications"
      via: "GOGGame's this.deps is GOGManagerDeps = ManagerDeps, which already carries both, so there is no new wiring"
      pattern: "waitForPermissionNotice\\(this\\.deps\\)"
---

<objective>
On Windows, send an OS notification naming the game before a GOG uninstall's UAC prompt, and give it the same 3 s
lead the setup notice got in quick 261205-arm, so the user knows what the prompt that names Windows PowerShell is
for. Fixes `.planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`.

Purpose: the 2026-12-04 Windows live check (item 7, recorded by quick 261204-vo6) saw the uninstall's prompt name
Windows PowerShell, with nothing saying it was for removing the game. Quick 261204-bjw's D-E named exactly that result
as the reason to reopen.

Output: an uninstall notice and the DLC-removal notice in `src/backend/storeManagers/gog/setup.ts`. Both are gated by
the existing `waitForPermissionNotice` lead and wired into `GOGGame.uninstall` and the DLC loop of `GOGGame.update`.
Four `gamelib` strings. Tests that pin notice-before-spawn and that a throwing notice still lets the uninstall run. The
todo is closed, and its Windows live observation goes into the open Windows live-check todo (D-01 to D-06).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
@.planning/quick/261205-arm-the-gog-setup-permission-notice-goes-out/261205-arm-SUMMARY.md
@.planning/quick/261204-bjw-fix-todo-planning-todos-pending-2026-11-27-gog-setup-uac-pro/261204-bjw-SUMMARY.md
@src/backend/storeManagers/gog/setup.ts
@src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
@src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts
@src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts

Read `src/backend/storeManagers/gog/games.ts` only in two ranges: the uninstall's Windows branch (~L1280-1330) and the
DLC-removal loop in `update()` (~L1443-1492). The file is over 1,700 lines.

Load `Skill("gamelib-conventions")` before starting. Three of its rules apply here: the `<verify>` formatter rule, the
todo triage frontmatter (Task 3) and the sidecar exit contract. This plan adds no timer of its own; it reuses the
unref'd wait from 261205-arm.

**Decisions (this plan's own, D-01 to D-06). Quick 261204-bjw's D-A to D-F and quick 261205-arm's D-01 to D-05 are
cited with their quick id:**

- **D-01: a notice on the uninstall's Windows branch, sent right before the elevated launch, and only when
  `unins000.exe` exists.** That is the only case in which a prompt comes.
  - bjw's rules apply unchanged: an OS notification (D-A), best effort (D-C), the title unescaped (D-D), and the
    strings in the `gamelib` namespace (D-F).
  - This reopens bjw D-E on D-E's own condition: the live check saw the prompt name Windows PowerShell.
  - The title is `resolveGameTitle(this.deps.libraryManagers, 'gog', this.id)`. The uninstall's refusal notice already
    shows that title, and it is never empty (it falls back to the app name).
  - Wording:
    - title `Windows will ask for permission`, the same as the setup notice, so the live check's log line matches both;
    - body `GameLib needs it to uninstall {{title}}. The prompt may name Windows PowerShell, which runs the
      uninstaller.`
  - "May" is deliberate. The live check saw Windows PowerShell, and the code does not show why: a single step
    elevates `unins000.exe` directly through `Start-Process -Verb RunAs`. The todo asks someone to expand the prompt's
    details and read its program location. That needs a live UAC prompt, so it goes to the live check (D-06), and
    "may" stays true either way.
- **D-02: share arm's lead. No second mechanism.**
  - The call site is `if (announceUninstallElevation(...)) { await waitForPermissionNotice(this.deps) }`, which is
    arm's own shape.
  - One constant covers every GOG permission notice, so a retune from the live check moves them all together.
  - `SETUP_PERMISSION_NOTICE_LEAD_MS` keeps its name. The open live-check todo names it, and a rename would churn tests
    and docs without changing any behavior. Its doc comment gains one sentence saying uninstall and DLC removal share
    it.
  - The gap belongs to the notice (arm D-04): a notice that throws gets no wait.
  - The wait runs on the boot clock, which unrefs it (arm D-02). If GameLib quits during the 3 s, the sidecar drains
    and no prompt is raised. The uninstall has changed nothing by then: the installed store and the folders are
    touched only after the uninstaller runs.
- **D-03: the helpers live in `setup.ts`, beside `announceSetupElevation` and the lead.**
  - `windowsElevation.ts` stays free of UI and i18n (bjw D-C).
  - `games.ts` already imports `setup` from `./setup`.
  - One private `sendPermissionNotice` holds the try / `notify` / catch for all three announce helpers. The string
    thunk is called inside the try, so D-C holds.
  - `announceSetupElevation` keeps its strings, its return values and its warning text
    (`Setup permission notice was not shown:`). The existing `setupFailure` and `setupElevation.win32` cases pin all
    three.
- **D-04: DLC removal during an update gets the notice too, one per DLC uninstaller prompt.**
  - It takes the same single-step elevation as the uninstall (`runElevatedSteps` with one step, then
    `elevatedStartProcessArgs`), so by construction its prompt names whatever the uninstall's prompt names.
  - bjw D-E's reason for leaving the uninstall alone was that the user's own Uninstall click and the confirmation put
    the context on screen. That reason is weaker here: the user chose Apply in the Modify Install dialog, which is an
    update, not a removal.
  - The update's own `Update Started` notification (`src/backend/downloadmanager/utils.ts`) is handed off the same
    second as this prompt. 261205-arm showed that a notice sent that close to the prompt is not seen.
  - One notice per prompt keeps the pairing the uninstall has. Removing several DLCs in one update is rare, and the
    cost is 3 s per prompt.
  - The loop itself (one prompt per DLC, no batching) is unchanged. Batching would change the elevation, not its
    notice.
  - Body: `GameLib needs it to remove DLC from {{title}}. The prompt may name Windows PowerShell, which runs the
    uninstaller.`
  - The wiring is pinned by a grep and an order gate, not by an integration test. No `GOGGame.update` harness exists,
    and `update()` reaches `GOGUser.getCredentials` before the DLC loop. The helper's wording and return values are
    pinned cross-platform, and that is recorded in the Resolution.
- **D-05: the catalogue.**
  - Four keys: `notify.gog.uninstallElevation.{title,body}` (Task 1) and `notify.gog.dlcRemovalElevation.{title,body}`
    (Task 2), each written by `pnpm i18n`.
  - The presence baseline is regenerated once, in Task 2. This keeps every task within five files, and the
    translation lint is not a CI step.
  - At HEAD the lint already reports 96 hard failures. Quick 261204-l6w (`cb8871f13`) added `box.quit.gameRunningNamed`
    and `box.quit.gamesRunning` without regenerating the baseline (2 keys x 48 locales). The regeneration records those
    two keys as well. That is the remedy the lint names, and the baseline cannot be written for only some keys.
- **D-06: close the todo and split out the live check.**
  - The todo's first two Done-when items are met by Tasks 1 and 2. The third, a Windows live run, needs the operator.
  - The live observation and the program-location question go into the open
    `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`, not a new file.
  - Quick 261205-arm filed a new live check only because no open one existed (arm D-05). This one is open, needs the
    same machine and the same game, and the natural run covers both notices: install Balrum, then uninstall it.
  - bjw extended an open live check in the same way. Its filename stays, because arm's completed todo and SUMMARY link
    to it.

**Facts measured while planning (2026-12-05, HEAD `9b7bb36fa`, this Windows machine):**

- Jest counts (`npx jest --selectProjects Backend --runTestsByPath ...`):
  - `setupFailure.test.ts`: 9 passed.
  - `uninstallSafety.test.ts`: 13 passed. The one `winIt` case ran.
  - All 14 files in `src/backend/storeManagers/gog/__tests__/`: 13 suites pass and 1 fails; 184 passed and 3 failed.
    The 3 are the pre-existing Windows-local `gogImportGame.test.ts` `GOGGame.launch: comet on the process runner`
    cases.
  - The source pins that read `gog/games.ts` (the seven paths in Task 1's fourth `<automated>` line): 148 passed and 1
    failed. The failure is the pre-existing `runnerLaunchClass.test.ts` case
    `no other call sets the game class (T-88.2-29) › exactly the five launch sites name spawnClass ...`.
- `uninstallSafety.test.ts` is the only test that calls `GOGGame.uninstall`. Its `build()` gives no `notifications`
  and no `clock`. With the change, `notify()` throws on the missing member, the D-C catch returns false, and no clock
  is touched, so the existing cases stay green unchanged.
- The Backend jest project's `roots` is `src/backend`, so `src/backend/__mocks__/i18next.ts` applies to every backend
  test that does not call `jest.unmock('i18next')`.
  - That mock's `t` returns the key.
  - `uninstallSafety.test.ts` does not unmock, so in its win32 cases the notice body is the key string. That proves
    which notice went out.
  - `setupFailure.test.ts` unmocks and initialises i18next, so the wording is pinned there.
- Status at HEAD:
  - `pnpm -s codecheck` exits 1 with exactly one error,
    `AppleWikiInfo.bridgeRouteRefetch.test.tsx(262,17): error TS2722`, and that is its only output line. It is
    pre-existing: quick 261205-9sp committed it in `8661743a0`, and 261205-arm deferred it. Out of scope. Because the
    script chains two `tsc` runs with `&&`, the `tsconfig.meta.json` run does not happen while that error stands. This
    plan touches no file in that project.
  - eslint on `setup.ts`, `games.ts` and the two test files: exit 0, 0 errors, 40 warnings.
  - `pnpm -s find-deadcode`: `PASS (308 baselined knip findings ...)`.
  - `pnpm -s planning-gates`: `12/12 planning gates passed.`
  - `pnpm -s i18n --fail-on-update`: exit 0.
  - `LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts`:
    `23328 findings, 96 hard failures`. All 96 are `box.quit.gameRunningNamed` / `box.quit.gamesRunning`, each reported
    as `a new key is not localised and was not recorded`.
- `npx prettier --file-info`:
  - `setup.ts`, `games.ts` and both test files report `{ "ignored": false, "inferredParser": "typescript" }`.
  - `meta/i18nCatalogPresenceBaseline.json` reports `{ "ignored": false, "inferredParser": "json" }`.
  - All five pass `--check` at HEAD.
  - `public/locales/en/gamelib.json` and every `.planning/` path report `{ "ignored": true, "inferredParser": null }`.
- Grep baselines (comment lines stripped):
  - a bare global timer call in `setup.ts` plus `games.ts`: 0;
  - `escapeValue: false` in `setup.ts`: 3;
  - `announceUninstallElevation`, `announceDlcRemovalElevation` and `noticeTitle` in either file: 0;
  - `"uninstallElevation":` and `"dlcRemovalElevation":` in `gamelib.json`: 0.
- `pnpm lint-translations:gamelib` fails under cmd.exe (`'export' is not recognized`), as bjw measured. Run the
  direct `node meta/runTs.cjs ...` form in Git Bash.

**Working tree hygiene.** These paths belong to other sessions. Never stage, revert or commit them:
- the uncommitted edits to `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`;
- `.planning/debug/*.md`;
- `.planning/quick-batches/261204-djg/`;
- `.planning/quick/261114-2gg-backend-di-ceilings-green-baseline-or-in/`;
- `.planning/quick/261204-djh-*`, `261204-dji-*`, `261204-djj-*` and `261204-djk-*`.

Stage every commit by explicit path. Never use `git add -A` or `git add .`. Never use `git checkout -- <file>`: the
husky post-checkout hook runs `pnpm i`. Restore a file with `git show HEAD:<path> > <path>` instead. Every commit
message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

<interfaces>
From src/backend/storeManagers/gog/setup.ts (existing, after 261205-arm):
- `export const SETUP_PERMISSION_NOTICE_LEAD_MS = 3_000`.
- `export function waitForPermissionNotice(deps: Pick<SetupDeps, 'clock'>): Promise<void>`: one unref'd timer on the
  injected clock.
- `export function announceSetupElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): boolean`: a
  try / `notify(deps, { title: i18next.t(...), body: i18next.t(...) })` / return true. Its catch logs
  `['Setup permission notice was not shown:', message]` with `LogPrefix.Gog` and returns false.
- `SetupDeps` picks `'notifications'` and `'clock'` from `GOGManagerDeps` (= `ManagerDeps`).

From src/backend/storeManagers/gog/windowsElevation.ts (unchanged):
- `runElevatedSteps(deps: { spawnAsync }, steps): Promise<{ spawns; failed }>`. One step means one direct elevated
  spawn of `powershell` with `elevatedStartProcessArgs(step)` and `{ windowsHide: true }`, plus `cwd` when the step
  has a working directory.
- `gogUninstallStep(uninstallerPath, productId, installDirectory)` and `gogUninstallerSwitches(productId)`.

From src/backend/utils/gameTitle.ts (already imported in games.ts):
- `resolveGameTitle(libraryManagers, runner, appName): string`, never empty.

From src/backend/testUtils/fakeClock.ts (unchanged):
- `createFakeClock(): FakeClock`, with `advance(ms)`, `pendingCount()` and `keepAliveReasons()`. The methods are
  closures, so the object can be spread into a recording wrapper.

From src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts (copy, do not import; a helper file under
`__tests__/` would be collected as a test):
- `recordingClock(events, holdGap)` returns `{ clock, fake, armed }`. It pushes `gap:<ms>` and delegates to a fake
  clock. It auto-fires unless held. `armed` resolves when the first timer is set (the arm flake fix).
- `turnsUntil(done, max)` yields bounded `setImmediate` turns.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A GOG uninstall on Windows sends a notice naming the game, waits the shared lead, then raises its UAC prompt</name>
  <files>src/backend/storeManagers/gog/setup.ts, src/backend/storeManagers/gog/games.ts, src/backend/storeManagers/gog/__tests__/setupFailure.test.ts, src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts, public/locales/en/gamelib.json</files>
  <precondition>`src/backend/storeManagers/gog/setup.ts` exports `waitForPermissionNotice` and `SETUP_PERMISSION_NOTICE_LEAD_MS` (quick 261205-arm, `fb27c808a`): `grep -c 'export function waitForPermissionNotice' src/backend/storeManagers/gog/setup.ts` prints 1.</precondition>
  <behavior>
    Cross-platform, in setupFailure.test.ts (CI runs this file). Add a describe `261205-bgm announceUninstallElevation`
    beside the existing `261204-bjw announceSetupElevation` one, built the same way (D-01, D-03):
    - `261205-bgm sends one plain-text notice naming the game, with the title unescaped`:
      - `announceUninstallElevation(deps, "Tom & Jerry's Game")` returns `true`;
      - exactly one notice is shown, and its title is `Windows will ask for permission`;
      - the body contains `Tom & Jerry's Game`, `uninstall` and `Windows PowerShell`;
      - the body contains neither `&amp;` nor `&#39;`.
    - `261205-bgm swallows a throwing notifications service`: it returns `false`, and returning at all proves it did not
      throw.
    - The existing `announceSetupElevation` cases stay unchanged and must still pass. They pin D-03's refactor.

    Win32, in uninstallSafety.test.ts (D-01, D-02):
    - Copy `recordingClock` (with `armed`) and `turnsUntil` from setupElevation.win32.test.ts to module level. Give the
      doc comment the tag `261205-bgm` and name where the code was copied from.
    - `Harness` gains `events: string[]`, `shown: { title?: string; body?: string }[]`, `clock: FakeClock | undefined`
      and `armed: Promise<void> | undefined`.
    - `build()` gains a fourth optional parameter `elevation?: { holdGap?: boolean; noticeThrows?: boolean }`.
      - `spawnAsync` always pushes `spawn` into `events`, after its existing counters.
      - Only when `elevation` is given does `deps` gain a `notifications.show` and the recording clock.
        `notifications.show` throws `new Error('no host')` if `noticeThrows` is set. Otherwise it pushes its options
        into `shown` and `notice` into `events`.
      - Without `elevation`, deps has neither member. Say in a comment that the existing cases therefore take bjw
        D-C's catch path and touch no clock.
    - Add a new describe `261205-bgm GOGGame.uninstall announces its Windows permission prompt` with its own
      `winIt = process.platform === 'win32' ? it : it.skip`. Every case uses
      `fakeSafetyRustInvoke({ base: shortcutsReply })`, and `GAP` is built from the imported
      `SETUP_PERMISSION_NOTICE_LEAD_MS`, never a literal 3000. The cases:
      - `261205-bgm sends one notice, waits the lead, then elevates the uninstaller`:
        - the uninstall resolves `{ stdout: '', stderr: '' }`;
        - `events` is `notice`, `GAP`, `spawn`;
        - `shown` has one entry whose body is `gamelib:notify.gog.uninstallElevation.body`. Comment that the project
          i18next mock returns the key, so this proves it is the uninstall's own notice; the wording is pinned in
          setupFailure.test.ts;
        - `spawnCalls[0].args` equals `elevatedStartProcessArgs(gogUninstallStep(join(installDir, 'unins000.exe'), ID, installDir))`.
          The elevation is unchanged.
      - `261205-bgm the elevated uninstaller waits for the lead`, with `holdGap: true`:
        - start the uninstall and do not await it;
        - `await h.armed`;
        - then `events` is `notice`, `GAP`, `spawnCalls` is empty, and `clock.keepAliveReasons()` is `[]`;
        - after `clock.advance(LEAD - 1)` and `turnsUntil(() => h.spawnCalls.length > 0, 20)`, there is still no spawn;
        - after `clock.advance(1)`, the promise resolves `{ stdout: '', stderr: '' }` and `events` is `notice`, `GAP`,
          `spawn`.
      - `261205-bgm a notice that throws gets no gap, and the uninstall still runs`, with `noticeThrows: true`:
        - `events` is exactly `spawn`;
        - the uninstall resolves `{ stdout: '', stderr: '' }`;
        - `existsSync(installDir)` is false;
        - `installedSet` equals `[[]]`.
  </behavior>
  <action>
    **RED first.** Write the tests in `<behavior>` before you touch `setup.ts` or `games.ts`.
    - Import `announceUninstallElevation` from `../setup` in setupFailure.test.ts.
    - Import `SETUP_PERMISSION_NOTICE_LEAD_MS` from `../setup` and `createFakeClock` / `type FakeClock` from
      `backend/testUtils/fakeClock` in uninstallSafety.test.ts.
    - Keep each file's existing style: real temp folders, plain fakes, and no `jest.mock` (a new one would break the
      backend-di ceilings). Tag every new case name with `261205-bgm`.
    - Run the first two `<automated>` lines and confirm that the new cases fail. Expected:
      - both helper cases fail with `announceUninstallElevation is not a function`;
      - the order case gets `spawn` only;
      - the held case times out on `armed`;
      - the throwing-notice case passes vacuously, as arm's did, because there is no wait to skip.
    - Commit only the two test files:
      `test(quick-261205-bgm): a GOG uninstall on Windows announces its permission prompt before raising it (RED)`.

    **GREEN, in `src/backend/storeManagers/gog/setup.ts` (per D-01, D-02, D-03):**
    - Add a private `sendPermissionNotice(deps: Pick<SetupDeps, 'notifications'>, what: string, text: () => { title: string; body: string }): boolean`.
      - Inside a try, it calls `notify(deps, text())` and returns `true`.
      - Its catch logs `[\`${what} permission notice was not shown:\`, message]` with `LogPrefix.Gog`, using the same
        message expression the current catch uses, and returns `false`.
    - Reduce `announceSetupElevation` to a call of that helper with `'Setup'`. Keep both `i18next.t` calls, their keys,
      defaults and options exactly as they are, inside the thunk. Keep its doc comment.
    - Export `announceUninstallElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): boolean`, calling the
      helper with `'Uninstall'`.
      - Title: `i18next.t('gamelib:notify.gog.uninstallElevation.title', 'Windows will ask for permission', { interpolation: { escapeValue: false } })`.
      - Body: `i18next.t('gamelib:notify.gog.uninstallElevation.body', 'GameLib needs it to uninstall {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.', { title, interpolation: { escapeValue: false } })`.
      - Doc comment: the 2026-12-04 live check saw the uninstall's prompt name Windows PowerShell with nothing saying
        it was for the game (quick 261205-bgm, D-01). Same rules as the setup notice: plain text, so the title is
        unescaped (bjw D-D); best effort (bjw D-C); returns whether it went out, because the caller waits only then
        (arm D-04).
    - Add one sentence to the `SETUP_PERMISSION_NOTICE_LEAD_MS` doc comment: the GOG uninstall waits the same lead
      after its own notice (quick 261205-bgm, D-02).
    - Do not add a timer of any kind, a call to the global timer function, or a hand-written unref. The existing
      `waitForPermissionNotice` is the only wait.

    **GREEN, in `src/backend/storeManagers/gog/games.ts` (per D-01, D-02):**
    - Change `import setup from './setup'` to also import `announceUninstallElevation` and `waitForPermissionNotice` by
      name.
    - In `uninstall()`'s Windows `else` branch, keep the existing elevation comment. Below it, add a short comment
      tagged `261205-bgm`: the 2026-12-04 live check saw this prompt name Windows PowerShell (the condition bjw D-E
      set), so a notice naming the game goes out first and gets the setup notice's lead.
    - Then, in order:
      - `const noticeTitle = resolveGameTitle(this.deps.libraryManagers, 'gog', this.id)`;
      - `if (announceUninstallElevation(this.deps, noticeTitle)) {`, then `await waitForPermissionNotice(this.deps)`,
        then the closing brace;
      - the unchanged `await runElevatedSteps(this.deps, [gogUninstallStep(uninstallerPath, this.id, installDirectory)])`.
    - Change nothing else in `uninstall()`: not the macOS/Linux wine branch, the `existsSync(uninstallerPath)` guard,
      the logging, the kept-saves plan or the guarded delete. Leave `windowsElevation.ts` alone.

    **Catalogue (per D-05), in Git Bash:**
    - Run `pnpm i18n`. It writes `notify.gog.uninstallElevation.title` and `.body` into
      `public/locales/en/gamelib.json`, sorted with 4-space indent. Do not hand-edit that file.
    - Check that `public/locales/en/translation.json` is unchanged.
    - Do not regenerate the presence baseline here. Task 2 does it once for all four keys (D-05).

    Run every `<automated>` line. Then commit `setup.ts`, `games.ts` and `public/locales/en/gamelib.json`, each by
    name, as `feat(quick-261205-bgm): a GOG uninstall sends a notice naming the game before its UAC prompt`.
    - If GREEN had to adjust a test, stage that test file in this commit too, by name.
    - The message body has one bullet each for: the helper and its strings, the gated wait before the elevated launch,
      the `sendPermissionNotice` refactor (with `announceSetupElevation`'s behavior unchanged), and the two catalogue
      keys.

    Tracer gate: every `<automated>` line must be green before Task 2 starts.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts   # the cross-platform guard CI runs [HEAD=9 passed @9b7bb36fa; EXPECT>=11 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts   # win32 order cases plus the unchanged guard cases [HEAD=13 passed @9b7bb36fa; EXPECT>=16 passed, 0 failed on win32]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath $(ls src/backend/storeManagers/gog/__tests__/*.test.ts)   # no collateral [HEAD=184 passed, 3 failed @9b7bb36fa, the 3 being gogImportGame's `GOGGame.launch: comet` cases; EXPECT>=189 passed and exactly those 3 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/safety/__tests__/nonSteamDeleteGate.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/humbleShortcutsShimSchedule.test.ts src/backend/__tests__/runnerCallSites.test.ts src/backend/__tests__/runnerLaunchClass.test.ts src/backend/storeManagers/storeManagerCommon/__tests__/umuGameId.test.ts src/backend/__tests__/plainTextInterpolationCensus.test.ts   # source pins that read gog/games.ts [HEAD=148 passed, 1 failed @9b7bb36fa, the 1 being runnerLaunchClass `T-88.2-29 ... five launch sites`; EXPECT 148 passed and exactly that 1 failed]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/games.ts | grep -c 'if (announceUninstallElevation(this.deps, noticeTitle))'   # the gate on the Windows branch; comments stripped [HEAD=0; EXPECT==1]</automated>
    <automated>awk '/if \(announceUninstallElevation\(this\.deps, noticeTitle\)\)/{a=NR} a&&!b&&NR>a&&/await runElevatedSteps\(this\.deps, \[/{b=NR} b&&!c&&NR>b&&/gogUninstallStep\(uninstallerPath, this\.id, installDirectory\)/{c=NR} END{exit !(a&&b&&c&&b-a<=3&&c-b==1)}' src/backend/storeManagers/gog/games.ts   # the notice and wait sit immediately before the uninstall's own elevated launch [HEAD exit 1; EXPECT exit 0]</automated>
    <automated>cat src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts | grep -vE '^\s*(//|/\*|\*)' | grep -cE '(^|[^.[:alnum:]_])setTimeout\('   # no bare global timer; the boot clock owns the unref [HEAD=0; EXPECT==0]</automated>
    <automated>pnpm -s i18n --fail-on-update >/dev/null 2>&1 && git diff --quiet HEAD -- public/locales/en/translation.json   # exit status: the parser has nothing left to write, and the upstream catalogue is untouched [HEAD exit 0; EXPECT exit 0]</automated>
    <automated>grep -c '"uninstallElevation":' public/locales/en/gamelib.json   # the new object key [HEAD=0; EXPECT==1]</automated>
    <automated>o=$(mktemp); pnpm -s codecheck > "$o" 2>&1; grep -v 'AppleWikiInfo.bridgeRouteRefetch.test.tsx' "$o" | grep -c .   # every output line other than the pre-existing 8661743a0 error, so a new type error or a crash both count [HEAD=0 (exit 1, the one AppleWikiInfo TS2722 line) @9b7bb36fa; EXPECT==0]</automated>
    <automated>npx eslint src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts && npx prettier --check src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts   # exit status; eslint 0 errors [HEAD exit 0, 40 warnings @9b7bb36fa; EXPECT exit 0]</automated>
    <automated>pnpm -s find-deadcode   # knip ratchet; the new export is imported by games.ts and the test [HEAD PASS, 308 baselined @9b7bb36fa; EXPECT PASS, 308 baselined]</automated>
    Formatter: the four TS paths report `{ "ignored": false, "inferredParser": "typescript" }` (measured), so the
    prettier check above is real. `public/locales/en/gamelib.json` is prettier-ignored (measured
    `{ "ignored": true, "inferredParser": null }`), so it is left out: a `--check` over it would match no file and
    prove nothing. The parser's `sort: true` and `indentation: 4` write it, and `--fail-on-update` confirms that the
    parser has nothing left to change.
  </verify>
  <done>
    - On Windows, a GOG uninstall that finds `unins000.exe` sends one notice naming the game, waits
      `SETUP_PERMISSION_NOTICE_LEAD_MS` on `deps.clock`, then elevates the unchanged uninstaller step.
    - A throwing notice gets no wait, and the uninstall still completes.
    - `announceSetupElevation` behaves exactly as before.
    - The two uninstall keys are in `gamelib.json`.
    - Two commits, RED then GREEN, each staged by explicit path.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Removing a GOG DLC during an update announces each permission prompt, and the presence baseline records the new keys</name>
  <files>src/backend/storeManagers/gog/setup.ts, src/backend/storeManagers/gog/games.ts, src/backend/storeManagers/gog/__tests__/setupFailure.test.ts, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <behavior>
    Cross-platform, in setupFailure.test.ts. Add a describe `261205-bgm announceDlcRemovalElevation`, shaped like Task
    1's (D-04):
    - `261205-bgm sends one plain-text notice naming the game, with the title unescaped`:
      - it returns `true`, and exactly one notice is shown;
      - the title is `Windows will ask for permission`;
      - the body contains `Tom & Jerry's Game`, `DLC` and `Windows PowerShell`;
      - the body contains neither `&amp;` nor `&#39;`.
    - `261205-bgm swallows a throwing notifications service`: it returns `false`.
  </behavior>
  <action>
    **RED.** Add the describe in `<behavior>`, importing `announceDlcRemovalElevation` from `../setup`. Run the first
    `<automated>` line and confirm that the two new cases fail (`is not a function`). Commit only setupFailure.test.ts:
    `test(quick-261205-bgm): removing a GOG DLC announces its permission prompt (RED)`.

    **GREEN, in `src/backend/storeManagers/gog/setup.ts` (per D-04):**
    - Export `announceDlcRemovalElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): boolean`. It calls
      Task 1's `sendPermissionNotice` with `'DLC removal'`.
      - Title: `i18next.t('gamelib:notify.gog.dlcRemovalElevation.title', 'Windows will ask for permission', { interpolation: { escapeValue: false } })`.
      - Body: `i18next.t('gamelib:notify.gog.dlcRemovalElevation.body', 'GameLib needs it to remove DLC from {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.', { title, interpolation: { escapeValue: false } })`.
      - Doc comment: an update that drops a DLC runs that DLC's uninstaller with the same single-step elevation as
        the uninstall. The user chose Apply in Modify Install, not a removal, so nothing on screen says what the prompt
        is for (quick 261205-bgm, D-04).
    - Extend Task 1's sentence in the `SETUP_PERMISSION_NOTICE_LEAD_MS` doc comment so it names the GOG uninstall and
      DLC removal.

    **GREEN, in `src/backend/storeManagers/gog/games.ts` (per D-04):**
    - Add `announceDlcRemovalElevation` to the named imports from `./setup`.
    - In `update()`'s DLC-removal loop, inside the existing `if (isWindows) {` block and before its
      `await runElevatedSteps(this.deps, [` call, add a short comment tagged `261205-bgm (D-04)`: each DLC uninstaller
      is its own prompt, so each gets the notice and its lead.
    - Then, in order:
      - `const noticeTitle = resolveGameTitle(this.deps.libraryManagers, 'gog', this.id)`;
      - `if (announceDlcRemovalElevation(this.deps, noticeTitle)) {`, then `await waitForPermissionNotice(this.deps)`,
        then the closing brace.
    - Leave the step literal (`filePath: uninstallExeFile`, `gogUninstallerSwitches(productId)`, `workingDirectory`),
      the wine branch, the ini parsing and the rest of `update()` exactly as they are.

    **Catalogue and baseline (per D-05), in Git Bash:**
    - Run `pnpm i18n`. It writes `notify.gog.dlcRemovalElevation.title` and `.body`. Check that
      `public/locales/en/translation.json` is unchanged.
    - Regenerate the presence baseline with
      `LINT_TRANSLATIONS_WRITE_BASELINE=1 LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts`.
      Never hand-edit the baseline.
    - The regeneration also records 261204-l6w's `box.quit.gameRunningNamed` and `box.quit.gamesRunning`, which were
      unrecorded at `9b7bb36fa` (D-05). The `<automated>` key gates allow exactly those two besides this plan's four.
    - Re-run the lint without the WRITE variable. It must report 0 hard failures.

    Run every `<automated>` line. Then commit `setup.ts`, `games.ts`, `public/locales/en/gamelib.json` and
    `meta/i18nCatalogPresenceBaseline.json`, each by name, as
    `feat(quick-261205-bgm): removing a GOG DLC during an update announces each permission prompt`.
    - If GREEN had to adjust the test, stage it in this commit too.
    - The message body has one bullet each for: the helper and its strings, the gated wait in the DLC loop, the four
      keys now in the presence baseline, and l6w's two keys that the regeneration recorded.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts   # the cross-platform guard CI runs [after Task 1=11 passed; EXPECT>=13 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath $(ls src/backend/storeManagers/gog/__tests__/*.test.ts)   # no collateral [after Task 1>=189 passed, 3 failed; EXPECT>=191 passed and exactly the 3 gogImportGame comet failures]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/games.ts | grep -c 'if (announceDlcRemovalElevation(this.deps, noticeTitle))'   # the gate in the DLC loop; comments stripped [HEAD=0; EXPECT==1]</automated>
    <automated>awk '/if \(announceDlcRemovalElevation\(this\.deps, noticeTitle\)\)/{a=NR} a&&!b&&NR>a&&/await runElevatedSteps\(this\.deps, \[/{b=NR} b&&!c&&NR>b&&/filePath: uninstallExeFile,/{c=NR} END{exit !(a&&b&&c&&b-a<=3&&c-b<=2)}' src/backend/storeManagers/gog/games.ts   # the notice and wait sit immediately before the DLC uninstaller's own elevated launch [HEAD exit 1; EXPECT exit 0]</automated>
    <automated>cat src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts | grep -vE '^\s*(//|/\*|\*)' | grep -cE '(^|[^.[:alnum:]_])setTimeout\('   # still no bare global timer [HEAD=0; EXPECT==0]</automated>
    <automated>pnpm -s i18n --fail-on-update >/dev/null 2>&1 && git diff --quiet HEAD -- public/locales/en/translation.json   # exit status [HEAD exit 0; EXPECT exit 0]</automated>
    <automated>grep -c '"dlcRemovalElevation":' public/locales/en/gamelib.json   # the new object key [HEAD=0; EXPECT==1]</automated>
    <automated>LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts 2>&1 | grep -c ', 0 hard failures$'   # the gamelib lint agrees with the regenerated baseline [HEAD=0 (23328 findings, 96 hard failures from l6w's two keys) @9b7bb36fa; EXPECT==1]</automated>
    <automated>d=$(mktemp) && git diff -U0 HEAD -- meta/i18nCatalogPresenceBaseline.json > "$d" && grep -cE '^\+    "notify\.gog\.(uninstallElevation|dlcRemovalElevation)\.(title|body)": \[' "$d"   # run before the GREEN commit; git's status is captured by && so a failed diff prints nothing: this plan's four keys are recorded [HEAD=0; EXPECT==4]</automated>
    <automated>d=$(mktemp) && git diff -U0 HEAD -- meta/i18nCatalogPresenceBaseline.json > "$d" && grep -E '^\+    "[^"]+": \[' "$d" | grep -cvE 'notify\.gog\.(uninstallElevation|dlcRemovalElevation)\.|box\.quit\.(gameRunningNamed|gamesRunning)"'   # run before the GREEN commit: no key recorded beyond this plan's four and l6w's two [HEAD=0; EXPECT==0]</automated>
    <automated>o=$(mktemp); pnpm -s codecheck > "$o" 2>&1; grep -v 'AppleWikiInfo.bridgeRouteRefetch.test.tsx' "$o" | grep -c .   # every output line other than the pre-existing 8661743a0 error, so a new type error or a crash both count [HEAD=0 (exit 1, the one AppleWikiInfo TS2722 line) @9b7bb36fa; EXPECT==0]</automated>
    <automated>npx eslint src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts && npx prettier --check src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/games.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts meta/i18nCatalogPresenceBaseline.json   # exit status [HEAD exit 0; EXPECT exit 0]</automated>
    <automated>pnpm -s find-deadcode   # [HEAD PASS, 308 baselined; EXPECT PASS, 308 baselined]</automated>
    Formatter: the three TS paths report `"ignored": false` with the typescript parser, and
    `meta/i18nCatalogPresenceBaseline.json` reports `"ignored": false` with the json parser (measured), so those
    checks are real. `public/locales/en/gamelib.json` is prettier-ignored and left out, for the reason given in Task 1.
  </verify>
  <done>
    - On Windows, each DLC uninstaller that an update launches is preceded by its own notice naming the game and the
      shared lead. The elevated step is unchanged.
    - The four keys are in `gamelib.json` and the presence baseline, and the gamelib lint reports 0 hard failures.
    - Two commits, RED then GREEN, each staged by explicit path.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with a Resolution and extend the open Windows live check</name>
  <files>.planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md, .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md, .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md</files>
  <action>
    **Close the todo (per D-06).**
    - `git mv` `.planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`
      into `.planning/todos/completed/`. Leave its frontmatter alone: `completed/` is exempt from the triage gate.
    - Append `## Resolution (quick 261205-bgm, 2026-12-05)`. Write it in the bold-lead prose of the `## Resolution` in
      `.planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`,
      wrapped at 120 columns by hand (`.planning/` is prettier-ignored). Cover:
      - **Cause.** The uninstall elevates one step directly and sent nothing first. The live check saw its prompt name
        Windows PowerShell, which is bjw D-E's reopen condition. Why it names PowerShell is still not established from
        the code; the live check's program-location item answers it.
      - **Change.** `announceUninstallElevation` and `announceDlcRemovalElevation` in `setup.ts`, sharing a private
        `sendPermissionNotice` with `announceSetupElevation` (whose behavior is unchanged). Each call site waits
        `waitForPermissionNotice` only when the notice went out, immediately before its unchanged `runElevatedSteps`.
        Give the four keys.
      - **Decisions.** D-01 to D-05, one line each. Say plainly that the lead is arm's, shared, with no second
        mechanism, and that bjw D-A, D-C, D-D and D-F are applied unchanged.
      - **DLC removal.** D-04's reasons in short. Say that its wiring is pinned by a grep and an order gate rather than
        an integration test, and why: there is no `GOGGame.update` harness, and credentials come first.
      - **Catalogue.** The baseline regeneration also recorded l6w's two `box.quit.*` keys, which had been unrecorded
        since `cb8871f13` (96 hard failures at `9b7bb36fa`).
      - **Verified.** The test counts from Tasks 1 and 2 and all four commit shas. Say that the win32 order cases ran on
        this machine and that CI skips them, so the CI-run guard is `setupFailure.test.ts`: both helpers' wording,
        unescaped title and return values.
      - **Not verified live.** Whether the uninstall banner is on screen before its prompt, what the prompt's program
        location is, and the DLC path. Point at
        `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md` by file name.
      - Name no user path.

    **Extend the open live check** at `.planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md`
    (per D-06). Keep its filename, `created`, `area`, `found_by` and its three triage keys exactly as they are: bare,
    lowercase and consecutive (`severity: minor`, `platform: windows`, `ready: live-gate`).
    - `title:` (still quoted): `Live-check on Windows that the GOG setup and uninstall permission notices are on screen before their UAC prompts dim the desktop`.
    - `files:` gains `src/backend/storeManagers/gog/games.ts`.
    - `## Problem` gains two sentences:
      - quick 261205-bgm added the same notice and lead before the GOG uninstall's prompt, and before each DLC
        uninstaller an update runs;
      - the order is unit-tested, but no live prompt has been seen, and the source todo is
        `.planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md`.
    - `## What to check`: keep items 1 to 3 word for word. Renumber the current item 4 (the retune) to 7, and amend it
      to cover every banner in this list. Insert:
      4. Uninstall the same game from GameLib.
         - The `Windows will ask for permission` banner appears and is readable before the UAC prompt dims the desktop.
           Its body names the game and says the prompt may name Windows PowerShell.
         - In `%LOCALAPPDATA%\GameLib\logs\gamelib.log`, the `notify(): "Windows will ask for permission"` line is
           about 3 s before the `Running elevated` line for `unins000.exe`.
      5. On that uninstall prompt, choose Show more details and record the program location: `powershell.exe` or
         `unins000.exe`. This is the source todo's open question. Either way the notice's "may name Windows
         PowerShell" stays true, so record the answer, not a pass or fail.
      6. If a GOG game with an installed DLC is at hand, open Modify Install, deselect the DLC and apply.
         - Each DLC uninstaller prompt gets its own banner about 3 s before it.
         - If no such game is at hand, write that the item was not checked. It is the same single-step elevation as
           item 4, so item 4's result stands for it.
    - `## Links` gains `Quick 261205-bgm (uninstall and DLC-removal notices; D-01 to D-06)` and the completed source
      todo's path.

    Commit as `docs(quick-261205-bgm): close the uninstall permission-notice todo and extend the Windows live check`.
    - Stage the completed path and the live-check path, each by name. `git mv` has already staged the pending path's
      deletion; naming that path fails with "pathspec did not match", which is expected (bjw measured this).
    - Leave PLAN, SUMMARY and STATE to the quick workflow's docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md && test ! -e .planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md && grep -c '^## Resolution (quick 261205-bgm, 2026-12-05)$' .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md   # [HEAD=error @9b7bb36fa; EXPECT==1]</automated>
    <automated>grep -c '2026-12-05-gog-setup-permission-notice-lead-live-check.md' .planning/todos/completed/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md   # the Resolution points at the live check [HEAD=error; EXPECT>=1]</automated>
    <automated>grep -c '261205-bgm' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # [HEAD=0; EXPECT>=2]</automated>
    <automated>awk '/^severity: /{s=NR; sv=$0} /^platform: /{p=NR; pv=$0} /^ready: /{r=NR; rv=$0} END{exit !(sv=="severity: minor" && pv=="platform: windows" && rv=="ready: live-gate" && p==s+1 && r==p+1)}' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # the three triage keys, bare, in order, consecutive [HEAD exit 0; EXPECT exit 0]</automated>
    <automated>grep -cE '^[1-7]\. ' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # seven check items [HEAD=4; EXPECT==7]</automated>
    <automated>grep -ci 'program location' .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md   # the source todo's open question is carried [HEAD=0; EXPECT>=1]</automated>
    <automated>pnpm -s planning-gates   # [HEAD=12/12 @9b7bb36fa; EXPECT==12/12]</automated>
    Formatter: every path this task writes is under `.planning/`, which is prettier-ignored (measured
    `{ "ignored": true, "inferredParser": null }`). The prettier check is left out, because a `--check` over these
    paths would match no file and prove nothing. Wrap and indentation are matched by hand to the sibling todos.
  </verify>
  <done>
    - The source todo is in `completed/` with a Resolution recording D-01 to D-06 and the DLC decision, and it is gone
      from `pending/`.
    - The open Windows live check covers the uninstall banner, the prompt's program location and the DLC path, with
      its triage keys intact and seven items.
    - Planning gates pass 12/12.
    - One commit, staged by explicit path.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar → Windows UAC prompt | GameLib's elevated launch of `unins000.exe` / `unins###.exe`. The new notice and wait sit just before it, and must never change what is elevated |
| Rust shell stdin → sidecar lifetime | The sidecar exits by event-loop drain at stdin EOF. The reused wait must not hold the loop |
| user → notice → prompt | The 3 s gap is a window between GameLib's notice and GameLib's own prompt |
| game title → OS notification | A GOG-supplied title is interpolated, unescaped, into plain text |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261205-bgm-01 | Elevation of privilege | `GOGGame.uninstall` and the `update()` DLC loop, Windows branches | medium | mitigate | The notice and wait are a side step before an unchanged `runElevatedSteps` call. No `ElevatedStep` is built, changed or reordered. The new win32 case asserts the uninstall's argv equals `elevatedStartProcessArgs(gogUninstallStep(...))`, and the existing 261120-uzn case still does. The awk gates pin that each notice sits immediately before its own unchanged step literal |
| T-261205-bgm-02 | Denial of service | sidecar exit contract | medium | mitigate | No new timer. Both call sites reuse `waitForPermissionNotice`, whose boot-clock timer has no keep-alive reason. The held win32 case asserts `keepAliveReasons()` is `[]`, and arm's CI-run test pins the bound. A grep gate forbids a bare global timer in `setup.ts` and `games.ts`. It is not boot work |
| T-261205-bgm-03 | Denial of service | quit during the wait | low | accept | With the timer unref'd, a quit during the 3 s lets the sidecar drain, and no prompt is raised. The uninstall has mutated nothing by then (the store and folders are touched after the uninstaller), and an update is left as any mid-update quit leaves it |
| T-261205-bgm-04 | Spoofing (social engineering) | the 3 s gap between notice and prompt | low | accept | Another process's UAC prompt arriving in the gap could be taken for GameLib's. That needs code already running as the user, which can raise a prompt at any time without this gap. The notice names the game and never says to always accept, and the UAC details view stays the authority (live-check item 5) |
| T-261205-bgm-05 | Tampering | game title in the notification body | low | accept | `escapeValue: false` is correct for a plain-text OS notification, which renders no markup (bjw D-D). The title is display-only and is never executed or used as a path. The CI-run cases pin an unescaped `&` and `'` |
| T-261205-bgm-06 | Information disclosure | notification content, log lines | low | mitigate | The notice carries the game title only, with no path and no arguments. `notify()` logs by notification title, never by body. `sendPermissionNotice`'s warning logs the error message only, as `announceSetupElevation`'s did. The existing `Running elevated` lines are unchanged |
| T-261205-bgm-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added. No `package.json` or `Cargo.toml` change |
</threat_model>

<verification>
- Every `<automated>` line in Tasks 1 to 3 is green.
- Re-read the final `uninstall()` Windows branch: the existing comment, then `noticeTitle`, then the gated wait, then the
  unchanged `runElevatedSteps` with `gogUninstallStep`. The macOS/Linux branch and everything after the launch are
  untouched.
- Re-read the DLC loop: inside `if (isWindows)`, `noticeTitle`, then the gated wait, then the unchanged step literal.
  The wine branch is untouched.
- Re-read `setup.ts`: three announce helpers, each a `sendPermissionNotice` call with literal `i18next.t` keys inside
  its thunk. `announceSetupElevation`'s keys, defaults and warning text match HEAD. No new timer.
- `git diff --stat 9b7bb36fa` touches exactly the paths in `files_modified`, and not `windowsElevation.ts`,
  `translation.json` or any locale other than `en/gamelib.json`. Measure it against the plan's base, because other
  sessions may commit meanwhile.
- `git log --oneline` shows, in order: `test` (RED), `feat`, `test` (RED), `feat` and `docs`, all for
  quick-261205-bgm. `git status` shows only the other sessions' paths listed under Working tree hygiene.
</verification>

<success_criteria>
- On Windows, uninstalling a GOG game sends `Windows will ask for permission`, naming the game and saying the prompt
  may name Windows PowerShell. Then it waits 3 s, then raises the uninstaller's UAC prompt, so the user knows what the
  prompt is for.
- A notice that cannot be shown never blocks the uninstall.
- Removing a DLC during an update gets the same notice and lead before each DLC uninstaller's prompt.
- The elevation itself is unchanged, and the wait cannot keep the sidecar alive past stdin EOF.
- The todo is closed with its reasoning. The live observation and the program-location question are owed by the open
  Windows live-check todo, which the triage gate accepts.
</success_criteria>

<output>
Create `.planning/quick/261205-bgm-gog-uninstall-sends-a-notice-naming-the-/261205-bgm-SUMMARY.md` when done.
</output>
