---
phase: quick-261204-bjw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/gog/setup.ts
  - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
  - src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
  - .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
  - .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md
files_deleted:
  - .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
autonomous: true
requirements:
  - "quick:261204-bjw"

must_haves:
  truths:
    - "On Windows, when GOG setup has at least one elevated step, exactly one OS notification goes out through `notify()` before the first elevated spawn. Its title is `Windows will ask for permission`. Its body names the game and says the prompt may name Windows PowerShell (D-A, D-B)"
    - "The game title reaches the notification unescaped. A title with an apostrophe and an ampersand shows as written, never as `&#39;` or `&amp;`, because both `i18next.t` calls pass `interpolation: { escapeValue: false }` (D-D)"
    - "Choosing Try again after a declined prompt raises no second notice. A setup with nothing to elevate (no manifest, or a non-Windows install) sends none (D-B)"
    - "The notice never changes the elevation. A throwing or missing notifications service is caught and logged. The queued steps still run under the same prompt with the same arguments, and `setup()` resolves the same `failedElevatedSteps` as before (D-C)"
    - "Both strings are in the `gamelib` namespace with English defaults. `pnpm i18n --fail-on-update` exits 0, `public/locales/en/translation.json` is unchanged, and the gamelib translation lint reports 0 hard failures (D-F)"
    - "GOG uninstall is unchanged (D-E). The todo's Resolution gives the reason, and the Windows live check gets items for the notice's timing and for what the uninstall prompt names"
    - "The todo is in `.planning/todos/completed/` with a Resolution and is gone from `pending/`. The pending Windows live check keeps its three triage keys, bare and consecutive. `pnpm planning-gates` passes 12/12"
  artifacts:
    - path: "src/backend/storeManagers/gog/setup.ts"
      provides: "announceSetupElevation (the best-effort OS notice) and its single call in runGogSetup's flush"
      contains: "announceSetupElevation"
    - path: "src/backend/storeManagers/gog/__tests__/setupFailure.test.ts"
      provides: "cross-platform tests of the notice text, the unescaped title and the swallowed throw"
      contains: "261204-bjw"
    - path: "src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts"
      provides: "win32 tests that the notice precedes the one elevated spawn, is sent once across Try again, and is absent when nothing is elevated"
      contains: "261204-bjw"
    - path: "public/locales/en/gamelib.json"
      provides: "English defaults for `notify.gog.setupElevation.{title,body}`"
      contains: "\"setupElevation\":"
    - path: ".planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261204-bjw, 2026-12-04)"
    - path: ".planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md"
      provides: "the owed live observation of the notice's timing and of the uninstall prompt's name"
      contains: "261204-bjw"
  key_links:
    - from: "src/backend/storeManagers/gog/setup.ts runGogSetup"
      to: "announceSetupElevation, then runElevatedStepsWithRetry"
      via: "the finally-block flush sends the notice after the redist status update and before the first elevated spawn"
      pattern: "announceSetupElevation\\(deps, gameInfo\\.title\\)"
    - from: "announceSetupElevation"
      to: "backend/dialog/dialog notify -> deps.notifications.show"
      via: "the existing OS-notification path, the same one the install's Finished/Failed notifications take"
      pattern: "notify\\(deps,"
    - from: "announceSetupElevation"
      to: "the gamelib catalogue"
      via: "`i18next.t('gamelib:notify.gog.setupElevation.body', ..., { title, interpolation: { escapeValue: false } })`"
      pattern: "gamelib:notify\\.gog\\.setupElevation\\.body"
---

<objective>
Tell the user, just before GOG setup's Windows permission prompt, that the prompt is for the game. This fixes
`.planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md`.

The cause: quick 261120-uzn batched setup's elevated steps (script interpreter, support executables, redists) under one
UAC prompt. That prompt names "Windows PowerShell", because PowerShell runs the batch. In the 2026-11-27 live check the
operator found this "bit unclear that is the game install". Nothing in GameLib says the prompt is coming or what it is
for. The closed `.planning/todos/completed/2026-11-20-gog-windows-elevation-live-check.md` records this as the cost of
batching ("Trade-off"). The fix keeps the single prompt and adds a notice in front of it.

Purpose: a user who sees a PowerShell UAC prompt at the end of a GOG install knows it is the game's setup, and is less
likely to decline it by accident. An accidental decline now costs a Try again dialog (quick 261129-21q).
Output: one best-effort OS notification before the elevated setup flush, two gamelib catalogue strings, tests on every
OS plus win32, the todo closed, and the notice added to the pending Windows live check.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md
@.planning/todos/completed/2026-11-20-gog-windows-elevation-live-check.md
@.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md

Load `Skill("gamelib-conventions")` before you write a `<verify>` result or edit the todo files.

**Decisions** (the todo leaves these open, and the quick description says to consider uninstall). Each one is recorded
here and in the Resolution:

- **D-A: the surface is the OS notification, `notify()` in `backend/dialog/dialog`.** It goes through
  `deps.notifications`, which `SetupDeps` already picks. It is not a new in-app NoticeStack toast. Three reasons:
  - GOG setup runs at the end of a download, often while GameLib is in the background. The UAC prompt reaches the user
    wherever they are, and an OS notification does too. An in-app toast shows only inside GameLib's window.
  - This is the path the same install's other toasts already take (`Installation Finished`, `Installation Failed`). The
    2026-11-27 live check saw those toasts in Windows `pnpm tauri:dev`.
  - The in-app path would need a new frontend message channel, an IPC schema, a preload hook, a store, a component and
    a NoticeStack registration, all for one line of text.

  The `bridgeWaitNotice.ts` precedent (an OS notification nobody saw) was macOS `tauri dev`, which never delivers one.
  This notice is Windows-only by construction. Focus Assist or Do Not Disturb can hold it. That is accepted and
  recorded in the live check.
- **D-B: one notice per setup flush, sent just before the prompt, worded "setting up".**
  - It is sent once in `runGogSetup`'s finally, when `elevated.length > 0`. It goes after the redist status update and
    immediately before `runElevatedStepsWithRetry`. `elevated` is filled only on Windows, so nothing changes on macOS
    or Linux.
  - Single-step setups and the oversized-batch fallback get the notice too. Their prompts name an installer
    executable, which does not name the game either.
  - It is not repeated on Try again, because the retry dialog already says to choose Yes when Windows PowerShell asks.
  - The wording is "finish setting up", not "finish installing". `setup()` also runs from `moveInstall()` and
    `update()`, and "setting up" matches the retry dialog's own "couldn't finish setting up {{title}}".
  - No artificial delay is added before the prompt. Whether the notification is on screen before the secure desktop
    dims everything is a live question, and it is filed (Task 2).
- **D-C: best effort.** The call sits inside the `finally` that flushes the elevated queue. If it threw there, the
  elevated steps would be skipped and the failure count lost. `announceSetupElevation` therefore catches any throw and
  logs a warning that names no path. `windowsElevation.ts` stays free of UI and i18n.
- **D-D: plain text, so the title is unescaped.** An OS notification renders no markup. Both `i18next.t` calls pass
  `interpolation: { escapeValue: false }`. That is the rule from quick 261204-7je, the same one sibling 261204-bjt
  applies elsewhere, and the precedent is `humble/expirationAlerts.ts`. The backend i18next init sets no
  `interpolation` option, so it escapes by default.
- **D-E: uninstall is considered and not changed.** The GOG uninstall elevates one step directly: `runElevatedSteps`
  with one `gogUninstallStep` goes to `elevatedStartProcessArgs`, which is `Start-Process -FilePath <unins000.exe>
  -Verb RunAs`. So its prompt names the uninstaller, not Windows PowerShell. It also follows the user's own Uninstall
  click and GameLib's uninstall confirmation, so the context is already on screen, and a third interruption would be
  noise. DLC removal during update is the same single-step path. The live check records what the uninstall prompt
  actually names (Task 2). If it names Windows PowerShell, or nothing a user would connect with the game, that is
  filed as a new todo.
- **D-F: catalogue.** The keys are `notify.gog.setupElevation.title` and `notify.gog.setupElevation.body` in
  `public/locales/en/gamelib.json`. They mirror `translation.json`'s `notify.*` subtree for OS notifications. They are
  written by `pnpm i18n`, not by hand. The presence baseline is regenerated as quick 261129-21q did.
  - English defaults: title `Windows will ask for permission`; body
    `GameLib needs it to finish setting up {{title}}. The prompt may name Windows PowerShell, which runs the setup.`

**Facts measured while planning (2026-12-04, HEAD `d824a0ace`, this Windows machine):**

- `npx jest --selectProjects Backend --runTestsByPath` counts:
  - `setupFailure.test.ts`: 5 passed.
  - `setupElevation.win32.test.ts`: 5 passed (win32 only; ubuntu CI skips every case).
  - `setupFailure`, `setupElevation.win32`, `setup.engine` and `windowsElevation` together: 4 suites, 44 passed.
  - `uninstallSafety.test.ts`: 13 passed.
- These exit 0 at HEAD:
  - `pnpm -s codecheck`
  - `pnpm -s i18n --fail-on-update`. It prints thousands of `Parsing ...` lines, so redirect its output.
  - `pnpm -s find-deadcode`: `PASS (308 baselined knip findings ...)`.
  - `pnpm -s planning-gates`: `12/12 planning gates passed.`
- `pnpm -s lint-translations:gamelib` FAILS on this machine with `'export' is not recognized`. pnpm runs scripts
  through cmd.exe, and the script starts with `export`. Run the same thing directly in Git Bash:
  - `LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts`
    exits 0. Its last line is `lint-translations[gamelib]: 23136 findings, 0 hard failures`.
  - Regenerating the baseline uses the same command with `LINT_TRANSLATIONS_WRITE_BASELINE=1` prefixed.
- `npx prettier --file-info` results:
  - `setup.ts` and both test files: `{ "ignored": false, "inferredParser": "typescript" }`.
  - `meta/i18nCatalogPresenceBaseline.json`: `{ "ignored": false, "inferredParser": "json" }`. It passes
    `--check` at HEAD.
  - `public/locales/en/gamelib.json` and every `.planning/` path: `{ "ignored": true, "inferredParser": null }`.
- Grep baselines (comment lines stripped where noted):
  - `grep -v '^\s*//' src/backend/storeManagers/gog/setup.ts | grep -c 'escapeValue: false'` is 1.
  - `grep -c '"setupElevation":' public/locales/en/gamelib.json` is 0.
  - `grep -c '261204-bjw' .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md` is 0.
- Jest facts:
  - The Backend jest project has no automock. `src/backend/dialog/__mocks__/dialog.ts` applies only under an explicit
    `jest.mock`, and no setup test calls one. So the real `notify()` runs and calls the fixture's
    `notifications.show`.
  - `setup.engine.test.ts` mocks `backend/constants/environment` to `{ isWindows: false }`. Nothing is elevated there,
    so the notice is never reached.
  - On win32 the real `isSteamDeckGameMode` is false (`XDG_CURRENT_DESKTOP` is not `gamescope`).
- The existing win32 fixtures in `setupElevation.win32.test.ts` (`build()` and the install describe's `deps`) have no
  `notifications` member. They must gain one, or the notice would hit D-C's catch, and the test would pass silently
  without proving the notice.
- Sibling 261204-bjt (escaped interpolation) names `gameEngineDialogs.ts`, `steampoll_dispatch.rs` and `check_wine.rs`.
  Its todo counts `gog/setup.ts`'s one `escapeValue` as already correct, and no GOG file calls `notify(` today, so
  its census has no reason to edit any file this plan writes. `depends_on` stays empty. The batch's file-overlap
  partitioner sequences the two items if their declared files ever overlap.

Paths that belong to other sessions must never be staged, reverted or committed: `.planning/debug/*.md`,
`.planning/quick-batches/261204-bjs/`, `.planning/quick/261114-2gg-backend-di-ceilings-green-baseline-or-in/`, and the
uncommitted edits to `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and
`src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Stage every commit by
explicit path. Never use `git add -A` or `git add .`. Never use `git checkout -- <file>`, because the husky
post-checkout hook runs `pnpm i`. Restore a file with `git show HEAD:<path> > <path>` instead.

<interfaces>
From src/backend/dialog/dialog.ts (exported, unchanged):
- `notify(deps: { notifications: Pick<Notifications, 'show'> }, { title, body }: { title: string; body: string }): void`.
  It skips under Steam Deck game mode. Otherwise it calls `deps.notifications.show({ title, body }, { onShown, onFailed })`,
  and the callbacks only log, by notification title and never by body.

From src/backend/host/notifications.ts (unchanged):
- `Notifications.show(options: { title?: string; body?: string }, callbacks?: { onShown?: (backend?: string) => void; onFailed?: (message: string) => void }): void`.
  The host implementation never throws. A fixture may throw, and D-C must survive that.

From src/backend/storeManagers/gog/setup.ts (existing):
- `SetupDeps` already includes `'notifications'` in its `Pick<GOGManagerDeps, ...>`.
- `askSetupElevationRetry(deps: Pick<SetupDeps, 'dialogs'>, title: string): Promise<boolean>` is the sibling helper
  whose shape and placement the new helper follows.
- `runGogSetup`'s finally block: `if (elevated.length > 0) { sendGameStatusUpdate(...redist...); failed = (await runElevatedStepsWithRetry(deps, elevated, () => askSetupElevationRetry(deps, gameInfo.title))).failed }`.

New (this plan):
- `export function announceSetupElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): void`
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A GameLib notification names the game just before GOG setup's Windows permission prompt</name>
  <files>src/backend/storeManagers/gog/setup.ts, src/backend/storeManagers/gog/__tests__/setupFailure.test.ts, src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <precondition>The executor runs on Windows: `node -p process.platform` prints `win32`. Anywhere else setupElevation.win32.test.ts skips every case, and the ordering truths go unproven.</precondition>
  <read_first>
    - src/backend/storeManagers/gog/setup.ts lines 1-36 (imports) and 180-266 (`askSetupElevationRetry`, `runGogSetup`).
    - src/backend/dialog/dialog.ts lines 48-51 and 156-202 (`NotifyDeps`, `notify`).
    - src/backend/humble/expirationAlerts.ts lines 112-150: `escapeValue: false` on both the title and the body call.
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts (whole file, 168 lines). Follow its real-i18next
      boot and its plain fakes.
    - src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts (whole file, 322 lines): the `build()`
      fixture and the install describe's `deps`.
  </read_first>
  <behavior>
    - setupFailure.test.ts, new describe `261204-bjw announceSetupElevation` (every OS):
      - Test A: `announceSetupElevation(deps, "Tom & Jerry's Game")` calls the fake `notifications.show` exactly once.
        The title equals `Windows will ask for permission`. The body contains `Tom & Jerry's Game` and
        `Windows PowerShell`, and contains neither `&amp;` nor `&#39;`.
      - Test B: when `notifications.show` throws, `announceSetupElevation` returns normally and does not throw.
    - setupElevation.win32.test.ts (win32 only). `build()` gains a `notifications.show` fake. It records each call's
      options and pushes `'notice'` onto a shared `events` array, and the existing `spawnAsync` fake pushes `'spawn'`
      onto the same array:
      - The existing batched-run test also asserts `events` equals `['notice', 'spawn']`, and that the one notice's
        body contains `Some Game`.
      - The existing interpreter-only (single-step) test also asserts exactly one notice, before the spawn.
      - The existing declined-prompt test (`codes: [1]`, `answers: [1]`) also asserts exactly one notice.
      - New test C (Try again, `codes: [1, 0]`, `answers: [0]`): `events` equals `['notice', 'spawn', 'spawn']`, so
        there is one notice across both attempts.
      - New test D (nothing to elevate): `setup(deps, '<an id with no manifest file>')` resolves
        `{ failedElevatedSteps: 0 }` with no notice and no spawn.
      - The install describe's `deps` gains a `notifications.show` fake. The test also asserts one notice alongside
        its one spawn.
  </behavior>
  <action>
    RED. Write the tests in `<behavior>` first. Import `announceSetupElevation` next to `askSetupElevationRetry` in
    setupFailure.test.ts. Run the verify jest line and confirm the new cases fail: the import does not exist yet, and
    the order assertions see no notice. Do not commit a red tree. RED and GREEN land in one commit.

    GREEN, in `src/backend/storeManagers/gog/setup.ts`:
    - Import `notify` from `backend/dialog/dialog`, the import path `steam/gameEngineDialogs.ts` uses.
    - Add `export function announceSetupElevation(deps: Pick<SetupDeps, 'notifications'>, title: string): void`. Put it
      directly after `askSetupElevationRetry`.
      - Give it a short doc comment: it sends an OS notification before setup's Windows permission prompt, because the
        batched prompt names Windows PowerShell and not the game (quick 261204-bjw, D-A); it is plain text, so the
        title is unescaped (D-D); it is best effort and never throws (D-C).
      - Inside a try, call `notify(deps, { title, body })` with:
        - title: `i18next.t('gamelib:notify.gog.setupElevation.title', 'Windows will ask for permission', { interpolation: { escapeValue: false } })`;
        - body: `i18next.t('gamelib:notify.gog.setupElevation.body', 'GameLib needs it to finish setting up {{title}}. The prompt may name Windows PowerShell, which runs the setup.', { title, interpolation: { escapeValue: false } })`.
      - In the catch, call `logWarning` with `LogPrefix.Gog`, a fixed message (`Setup permission notice was not shown:`)
        and the error's message. Nothing more: no path, no argument line (D-C).
    - In `runGogSetup`'s finally, inside `if (elevated.length > 0)`, call `announceSetupElevation(deps, gameInfo.title)`
      after the `sendGameStatusUpdate(...)` redist call and immediately before `failed = (await
      runElevatedStepsWithRetry(...)).failed` (D-B). Extend the existing one-line comment above the status update so
      it also says the notice goes out once, before the first prompt, and not again on Try again.
    - Add one sentence to `runGogSetup`'s doc comment saying a notice precedes the flush.
    - Change nothing in `windowsElevation.ts` or `games.ts`. The uninstall stays as it is (D-E).

    Catalogue (D-F). Run each command in Git Bash:
    - `pnpm i18n`. The parser writes `notify.gog.setupElevation.title` and `.body` into
      `public/locales/en/gamelib.json`, sorted, with 4-space indent. Do not hand-edit the file.
    - Check that `public/locales/en/translation.json` is unchanged.
    - Regenerate the presence baseline with `LINT_TRANSLATIONS_WRITE_BASELINE=1 LINT_TRANSLATIONS_NAMESPACES=gamelib
      node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts`. Do not use
      `pnpm lint-translations:gamelib`: it fails under cmd.exe (measured).
    - Re-run the lint without the WRITE variable. It must report 0 hard failures.

    Run every `<automated>` line. Then commit once:
    `feat(quick-261204-bjw): a notification names the game before GOG setup's Windows permission prompt`.
    - Stage the five files in `<files>` by explicit path.
    - The message body lists, one bullet each: the helper, the single call before the flush, D-C's catch, and the
      two catalogue keys with the regenerated baseline.
    - End the message with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts src/backend/storeManagers/gog/__tests__/setup.engine.test.ts src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts   # Tests: line [HEAD=44 passed, 4 suites @d824a0ace; EXPECT>=48 passed, 0 failed on win32]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/setupFailure.test.ts   # the cross-platform guard CI runs [HEAD=5 passed; EXPECT>=7 passed, 0 failed]</automated>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts   # uninstall unchanged (D-E) [HEAD=13 passed; EXPECT==13 passed, 0 failed]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'announceSetupElevation(deps, gameInfo.title)'   # the one call in the flush; line and JSDoc comments stripped [HEAD=0 @d824a0ace; EXPECT==1]</automated>
    <automated>grep -vE '^\s*(//|/\*|\*)' src/backend/storeManagers/gog/setup.ts | grep -c 'escapeValue: false'   # the retry dialog's one plus the notice's title and body; comments stripped [HEAD=1 @d824a0ace; EXPECT==3]
    <automated>pnpm -s i18n --fail-on-update >/dev/null 2>&1 && git diff --quiet HEAD -- public/locales/en/translation.json   # exit status: the parser has nothing left to write, and the upstream catalogue is untouched [HEAD exit 0; EXPECT exit 0]</automated>
    <automated>grep -c '"setupElevation":' public/locales/en/gamelib.json   # the new object key [HEAD=0 @d824a0ace; EXPECT==1]</automated>
    <automated>LINT_TRANSLATIONS_NAMESPACES=gamelib node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts 2>&1 | grep -c ', 0 hard failures$'   # the gamelib lint agrees with the regenerated baseline [HEAD=1 (23136 findings) @d824a0ace; EXPECT==1]</automated>
    <automated>pnpm -s find-deadcode   # knip ratchet [HEAD PASS, 308 baselined @d824a0ace; EXPECT PASS, 308 baselined]</automated>
    <automated>pnpm -s codecheck && npx eslint src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts && npx prettier --check src/backend/storeManagers/gog/setup.ts src/backend/storeManagers/gog/__tests__/setupFailure.test.ts src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts meta/i18nCatalogPresenceBaseline.json   # exit status [HEAD exit 0; EXPECT exit 0]</automated>
    Formatter: `public/locales/en/gamelib.json` is prettier-ignored (measured `{ "ignored": true, "inferredParser": null }`),
    so it is left out of the prettier check. A `--check` over it would match no file and prove nothing. The parser's
    `sort: true` and `indentation: 4` write it, and `--fail-on-update` above confirms the parser has nothing left to
    change.
  </verify>
  <done>
    - On Windows, an elevated GOG setup sends one notification before its first elevated spawn. The notification names
      the game unescaped, and none is sent on Try again or when nothing is elevated.
    - A throwing notifications service changes nothing about the elevation or the result.
    - The two keys are in `gamelib.json`, `translation.json` is unchanged, the baseline is regenerated, and knip and
      the gamelib lint are green.
    - One commit.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with its Resolution and add the notice to the pending Windows live check</name>
  <files>.planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md, .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md, .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md</files>
  <read_first>
    - The pending todo (whole file, 27 lines).
    - .planning/todos/completed/2026-11-27-gog-declined-setup-uac-reports-install-success.md from `## Resolution`
      to the end. It is the bold-lead prose style to match.
    - .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md (whole file, 35 lines).
  </read_first>
  <action>
    **Close the todo.**
    - Run `git mv .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md .planning/todos/completed/`.
      Leave its frontmatter alone, as quick 261129-21q did. `completed/` is exempt from the triage gate.
    - Append `## Resolution (quick 261204-bjw, 2026-12-04)` in the plain bold-lead prose of the sibling completed
      todo. Cover:
      - **Cause**: the batched prompt names Windows PowerShell (quick 261120-uzn), and nothing in GameLib said the
        prompt was coming or what it was for.
      - **Change**: `announceSetupElevation` and its single call before `runGogSetup`'s elevated flush. Give the
        English title and body, and the two `gamelib` keys.
      - **Decisions D-A to D-F**, one line each. Say why it is an OS notification and not an in-app toast (D-A). Say
        why it is "setting up" and not repeated on Try again (D-B). Say why uninstall is unchanged, and what live
        observation would reopen that (D-E).
      - **Verified**: Task 1's test counts and its commit sha. Say plainly that the win32 cases ran on this machine and
        that CI skips them, so the cross-platform guard is `setupFailure.test.ts`.
      - **Not verified live**: two things need the operator at a Windows UAC prompt. One is whether the notification
        is on screen before the prompt dims the desktop. The other is what the uninstall prompt names. Both are added
        to `.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md` as items 6 and 7.
      - Name no user path.

    **Extend the pending live check, rather than filing a second Windows live-check todo.** The same `pnpm tauri:dev`
    run on Windows (install Balrum, meet the prompt) covers both. In
    `.planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md`:
    - Change only the `title:` value, kept quoted, to:
      `Live-check GOG setup elevation on Windows: the notice before the prompt, Try again after a decline, and Cancel failing the install`.
      Leave `created`, `area`, `files`, `found_by` and the three triage keys exactly as they are: `severity: medium`,
      `platform: windows`, `ready: live-gate`, on consecutive lines, bare and lowercase.
    - In `## Problem`, replace the sentence about the sibling PowerShell-prompt todo with:
      `Quick 261204-bjw closed the sibling 2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md (now in completed/): a Windows notification now goes out just before the setup prompt. Items 6 and 7 check it.`
      Use backticks around the file name, as the file already does.
    - Append two items to `## What to check`, keeping items 1 to 5 as they are:
      - Item 6: during item 1's install, just before the UAC prompt, a Windows notification titled `Windows will ask
        for permission` names the game and says the prompt may name Windows PowerShell. Record three things: whether
        it was on screen before the prompt dimmed the desktop, whether it showed only after the prompt, or whether
        Focus Assist held it. Also check that Try again (item 2) raised no second notification. If the notification
        is never seen before the prompt, file a todo for a short wait before the elevated launch.
      - Item 7: uninstall a GOG game and note what the UAC prompt names (quick 261204-bjw D-E). If it names Windows
        PowerShell, or nothing a user would connect with the game, file a todo for an uninstall notice.

    Commit: `docs(quick-261204-bjw): close the PowerShell-prompt todo and add the notice to the Windows live check`.
    - Stage the pending path (the move's deletion), the completed path and the live-check path, each by name.
    - End the message with the session's Co-Authored-By trailer.
    - Leave PLAN, SUMMARY and STATE to the quick-batch workflow's docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md && test ! -e .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md && grep -c '^## Resolution (quick 261204-bjw, 2026-12-04)$' .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md   # [HEAD=error @d824a0ace; EXPECT==1]</automated>
    <automated>grep -c '2026-11-29-gog-declined-setup-retry-live-check.md' .planning/todos/completed/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md   # the Resolution points at the live check [HEAD=error; EXPECT>=1]</automated>
    <automated>grep -c '261204-bjw' .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md   # the Problem sentence and items 6 and 7 [HEAD=0 @d824a0ace; EXPECT>=2]</automated>
    <automated>grep -cE '^(6|7)\. ' .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md   # the two new numbered items [HEAD=0; EXPECT==2]</automated>
    <automated>awk '/^severity: /{s=NR; sv=$0} /^platform: /{p=NR; pv=$0} /^ready: /{r=NR; rv=$0} END{exit !(sv=="severity: medium" && pv=="platform: windows" && rv=="ready: live-gate" && p==s+1 && r==p+1)}' .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md   # the three triage keys, bare, in order, consecutive [HEAD exit 0 @d824a0ace; EXPECT exit 0]</automated>
    <automated>pnpm -s planning-gates   # gates passed [HEAD=12/12 @d824a0ace; EXPECT==12/12]</automated>
    Formatter: every path this task writes is under `.planning/`, which is prettier-ignored (measured
    `{ "ignored": true, "inferredParser": null }`). The prettier check is left out, because a `--check` over these
    paths would match no file and prove nothing.
  </verify>
  <done>
    - The todo is in `completed/` with a Resolution, and is gone from `pending/`.
    - The pending Windows live check carries items 6 and 7 and the new title, with its triage keys unchanged.
    - The planning gates pass.
    - One commit.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| GOG catalogue → OS notification text | The game title (GOG-supplied) is interpolated into the notification body |
| sidecar → Rust `notification_show` → Windows | The notice crosses the existing host RPC. Nothing new crosses it |
| user → Windows UAC prompt | The notice tries to inform this decision. It must never alter what is elevated |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-bjw-01 | Elevation of privilege | `runGogSetup` flush / `announceSetupElevation` | medium | mitigate | The notice is a side call before an unchanged `runElevatedStepsWithRetry(deps, elevated, ...)`. No `ElevatedStep` is built, changed or reordered, and the existing win32 assertions on the decoded `-EncodedCommand` lines and on byte-identical retry args still hold. D-C's catch means a throwing notice cannot skip the flush or lose `failedElevatedSteps`. Test B and the order tests cover it |
| T-261204-bjw-02 | Tampering | game title in the notification body | low | accept | `escapeValue: false` is correct for a plain-text OS notification, which renders no markup. The title is display-only and is never executed or used as a path. Test A pins the unescaped `&` and `'` |
| T-261204-bjw-03 | Spoofing (social engineering) | notice wording | low | accept | A notice saying "the prompt may name Windows PowerShell" could teach users to approve any PowerShell prompt. It is sent only from `runGogSetup`, immediately before GameLib's own elevated launch. It names the specific game and never says to always accept. The UAC prompt itself, with its details view, is still the authority |
| T-261204-bjw-04 | Information disclosure | notification content, log lines | low | mitigate | The notification carries the game title only, with no path and no arguments. `notify()` logs by notification title (`Windows will ask for permission`), never by body. D-C's warning logs the error message only. The existing `Running elevated` lines are unchanged |
| T-261204-bjw-05 | Denial of service | sidecar exit contract | low | mitigate | No timer, watcher, socket or child is added, and no delay (D-B). `notify()` is fire-and-forget over the existing host RPC, and nothing awaits it, so the setup's timing and the sidecar's drain-on-EOF exit are unchanged |
| T-261204-bjw-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added. There is no `package.json` or `Cargo.toml` change |
</threat_model>

<verification>
- Every `<automated>` line in Tasks 1 and 2 is green.
- Re-read the final `runGogSetup`:
  - the flush is still in the `finally`, so a throw still flushes and propagates;
  - inside `if (elevated.length > 0)` the order is the redist status update, then `announceSetupElevation`, then the
    retrying runner;
  - the return value is still only the elevated failure count.
- `git diff HEAD~2 --stat` touches exactly the eight paths in `files_modified`. `windowsElevation.ts` and `games.ts`
  are not among them.
- `git log --oneline -2` shows the `feat` and `docs` commits for quick-261204-bjw. `git status` shows only the paths
  that belong to other sessions.
</verification>

<success_criteria>
- On Windows, installing (or updating or moving) a GOG game whose setup needs elevation shows one notification just
  before the UAC prompt. The notification is titled `Windows will ask for permission`, names the game, and explains
  that the prompt may name Windows PowerShell.
- Titles with apostrophes or ampersands show as written.
- The elevation, its single prompt, Try again and the install result behave exactly as before.
- GOG uninstall is unchanged, with the reason recorded and a live observation filed.
- The i18n parser, the gamelib translation lint (with the regenerated baseline) and the knip ratchet stay green, with
  the new strings in `gamelib.json` only.
- The todo is in `completed/` with a Resolution, and the pending Windows live check carries the two new items.
</success_criteria>

<output>
Create `.planning/quick/261204-bjw-fix-todo-planning-todos-pending-2026-11-27-gog-setup-uac-pro/261204-bjw-SUMMARY.md` when done.
</output>
