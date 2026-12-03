---
phase: quick-261204-bjt
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/gameEngineDialogs.ts
  - src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts
  - src/backend/storeManagers/steam/gameLaunch.ts
  - src/backend/storeManagers/steam/gameInstall.ts
  - src/backend/storeManagers/steam/gameLaunchOverlay.ts
  - src/backend/storeManagers/steam/updateLaunchPrompt.ts
  - src/backend/storeManagers/steam/updateBridge.ts
  - src/backend/__tests__/plainTextInterpolationCensus.test.ts
  - src-tauri/src/steampoll_dispatch.rs
  - src-tauri/crates/gamelib-steampoll-cli/src/replay.rs
  - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
  - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
  - .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
  - .planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
  - .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md
  - .planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md
  - .planning/todos/pending/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md
files_deleted:
  - .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
autonomous: true
requirements: ["quick:261204-bjt"]

must_haves:
  truths:
    - "A Steam game title holding an apostrophe or a slash shows as written in the engine refusal notification and its in-app MESSAGE dialog sent from the TS sidecar: the four title-bearing prepareDrmBottleForCrossover refusals, driven through the real i18next over the shipped en catalog, send `Baldur's Gate 3 / Director's Cut` verbatim to notify and to the MESSAGE frame, and failed against the escaping default before the change"
    - "Every interpolating i18next call whose text reaches a plain-text surface (OS notification, MESSAGE frame, native message box) or is a value later shown or re-interpolated (an InstallResult error, a log line) passes interpolation: { escapeValue: false }: 25 calls switched in gameEngineDialogs.ts (5), gameLaunch.ts (10), gameInstall.ts (1), gameLaunchOverlay.ts (1), updateLaunchPrompt.ts (5) and updateBridge.ts (3)"
    - "ERROR-frame calls keep the escaping default, because MessageBoxModal's decodeHTML decodes them: downloadmanager/utils.ts box.error.install.failed, installFlowRegistration.ts box.error.moving and legendary/launchFailure.ts (3) are pinned unescaped-free"
    - "plainTextInterpolationCensus.test.ts classifies 40 options-carrying translate calls in 14 files (30 plain, 5 ERROR-frame, 5 inert), fails when a plain call loses the option or an ERROR call gains it, and fails when any options-carrying call under storeManagers/steam/ sits in an unclassified file"
    - "The Steam poll notifications render with t_unescaped in the shell (render_notify_text) and in the replay CLI that models it; a new shell test with an apostrophe-and-slash title failed before the switch and passes after; all 29 frozen steampoll streams still replay equal (no golden changed, so no ledger entry)"
    - "The wine-change question (check_wine.rs continue_with_found_wine, a native message box) shows wine names holding ' / & < > as written: a new utils_pieces.rs test failed before the switch and passes after; every check_wine golden still replays (no golden changed, so no deltas.json entry)"
    - "The todo is in completed/ with a dated Resolution (census figures, per-surface classes, what pins it, where the todo was not exact); its pending copy is gone; the Linux markup todo notes that sidecar and poll bodies are raw now; two new pending todos (frozen_parity Windows-local red; rfd GTK3 format-string) carry severity, platform, ready in order; the todo gate and all 12 planning gates pass"
  artifacts:
    - path: "src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts"
      provides: "Real-i18next pin of showEngineDialog's plain-text bodies through prepareDrmBottleForCrossover"
      contains: "Baldur's Gate 3 / Director's Cut"
    - path: "src/backend/__tests__/plainTextInterpolationCensus.test.ts"
      provides: "Source pin of the TS census: every options-carrying translate call in 14 files classified plain, ERROR-frame or inert"
      contains: "escapeValue"
    - path: "src-tauri/src/steampoll_dispatch.rs"
      provides: "render_notify_text renders with t_unescaped; a test with an apostrophe-and-slash title"
      contains: "t_unescaped"
    - path: "src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs"
      provides: "continue_with_found_wine renders the native question with t_unescaped"
      contains: "t_unescaped"
    - path: ".planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md"
      provides: "The closed todo with its Resolution"
      contains: "## Resolution (2026-12-04)"
  key_links:
    - from: "gameEngineDialogs.ts prepareDrmBottleForCrossover / drmOfflinePrecheck (escapeValue: false)"
      to: "OS notification and MessageBoxModal MESSAGE branch"
      via: "showEngineDialog -> notify(deps, {title, body}) + showDialogBoxModalAuto(deps, {type: 'MESSAGE'})"
      pattern: "showEngineDialog\\("
    - from: "gameInstall.ts ensureBuiltInEngineForInstall downloadFailed (unescaped value)"
      to: "downloadmanager/utils.ts box.error.install.failed ERROR frame (escapes once, decodeHTML decodes once)"
      via: "InstallResult.error -> installErrorReason -> {{error}}"
      pattern: "installErrorReason"
    - from: "steampoll_dispatch.rs render_notify_text (t_unescaped)"
      to: "OS notification"
      via: "show_translated_notification -> show_notification"
      pattern: "render_notify_text"
    - from: "check_wine.rs continue_with_found_wine (t_unescaped)"
      to: "native message box (rfd)"
      via: "dialogs::ask -> ShellDialogs (launch_dispatch.rs) -> dialogs::rpc_dialog_message"
      pattern: "dialogs::ask\\("
---

<objective>
Fix todo `2026-12-04-escaped-interpolation-remaining-plain-text-sites.md`, the sites quick 261204-7je left. The rule, from
7je: text bound for a plain-text surface (an OS notification, a `MESSAGE` frame, a native message box) takes the unescaped
call; `ERROR`-frame text stays escaped, because MessageBoxModal's `decodeHTML` decodes it. Today these sites send escaped
values to plain text, so `Baldur's Gate 3` shows as `Baldur&#39;s Gate 3`.

- **TS, named site (Task 1, tracer).** `gameEngineDialogs.ts`: its five catalog calls feed `showEngineDialog` (notify plus
  a MESSAGE frame). They pass `interpolation: { escapeValue: false }`, pinned end to end through the real i18next.
- **TS, census (Task 2).** The planner re-measured the census (figures in `<context>`) and classified every
  options-carrying translate call in `src/backend`. The 20 remaining plain-text/value calls in five steam files switch the
  same way; a source pin holds the whole classification so it cannot drift silently. Nothing is left unclassified, so no
  remainder todo is needed.
- **Rust (Task 3).** `steampoll_dispatch.rs` `render_notify_text` (poll notifications) and `check_wine.rs`
  `continue_with_found_wine` (traced at planning: a native message box) switch to `t_unescaped`, as does the replay CLI's
  render that models the shell. No golden changes (measured: no recorded value holds an escapable character), so no
  `deltas.json`/divergence entry; the Resolution records why.

Output: four commits (TS tracer; TS census; Rust; todos), each by explicit path.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/STATE.md
@.planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
@.planning/todos/completed/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md
@.planning/quick/261204-7je-fix-the-todo-planning-todos-pending-2026-12-04-escaped-inter/261204-7je-SUMMARY.md

**Surfaces, traced by the planner (2026-12-04, HEAD `d824a0ace`):**
- `notify(deps, {title, body})` (`backend/dialog/dialog.ts`) is an OS notification: plain text.
- `showDialogBoxModalAuto` with `type: 'MESSAGE'` is MessageBoxModal's default branch, a React text node (7je pinned it in
  `MessageBoxModal/__tests__/messageFramePlainText.test.tsx`); `type: 'ERROR'` decodes with `decodeHTML`.
- `deps.dialogs.showMessageBox` (TS) and gamelib-launch `dialogs::ask` (Rust) reach `dialogs::rpc_dialog_message`, a native
  rfd box: NSAlert on macOS, a Windows dialog, GTK3 on Linux (tauri-plugin-dialog's default `gtk3` feature). Plain text.
  Rust trace: `check_wine.rs continue_with_found_wine` -> `prepare/dialogs.rs ask` -> `launch_dispatch.rs ShellDialogs`
  -> `dialogs::rpc_dialog_message`.
- **Value texts.** `gameInstall.ts` `ensureBuiltInEngineForInstall`'s `downloadFailed` text is a value: the launch path
  shows it through `showEngineDialog` (plain), and the install path puts it into `downloadmanager/utils.ts`'s
  `box.error.install.failed` `{{error}}`, an ERROR frame that escapes it again. Escaped then escaped again, decoded once,
  a `/` in the reason showed as `&#x2F;`. Raw is right for both. `updateBridge.ts`'s three errors are values too: the only
  `update()` caller (`downloadmanager/utils.ts:517`) discards `error`, so their readers are the unattended log line and
  that result. The rule for a value: render unescaped; the surface's own call escapes it if it is an ERROR frame.

**The TS census, re-measured at `d824a0ace`:**
- 152 `i18next.t(` calls in 31 non-test files under `src/backend` (equal to 7je's measure). The todo's count missed two
  spellings: a bare `t(` imported from i18next in 6 files (`gog/games.ts`, `legendary/games.ts`,
  `legendary/launchFailure.ts`, `nile/games.ts`, `nile/setup.ts`, `utils.ts`), and quitHandler's injected `deps.t` (no
  params).
- Calls that pass an options object: 37 `i18next.t` plus 4 bare `t` = 41. Classified:
  - **Plain or value, switched here (25):**
    - `steam/gameEngineDialogs.ts` (5): `steam.engine.downloadFailed`, `restoreFailed`, `sharedBottle`, `markerNewer`,
      `drmSwitchRefused`. They go to showEngineDialog.
    - `steam/gameLaunch.ts` (10):
      - `steam.bridge.drm.detail` goes to notify plus a MESSAGE frame (`{{cause}}` can hold a path);
      - `steam.engine.crossoverRequired.drm`, `crossoverRequired.bottled`, `downloadFailed`, `overrideUnavailable`,
        `selectionRejected`, `restoreFailed`, `sharedBottle`, `markerNewer` and `didntStart.body` go to showEngineDialog.
    - `steam/gameInstall.ts` (1): `steam.engine.downloadFailed`, a value.
    - `steam/gameLaunchOverlay.ts` (1): `steam.overlay.toast.body` goes to notify. Its `{{step}}` is a translated
      sentence holding `'`, such as "Mac Steam's overlay files were not found.".
    - `steam/updateLaunchPrompt.ts` (5): `steam.update.prompt.finishFirst`, `updating` and `queued` go to notify;
      `messagePartial` and `message` go to the native showMessageBox.
    - `steam/updateBridge.ts` (3): `steam.update.refusedRunning`, `branchUnknown`, `notEnoughDisk`, all values.
  - **Already unescaped (6):** `humble/expirationAlerts.ts` (4), `nile/setup.ts` (1), `gog/setup.ts` (1).
  - **ERROR frame, stays escaped (5):** `downloadmanager/utils.ts` `box.error.install.failed`;
    `sidecar/installFlowRegistration.ts` `box.error.moving`; `legendary/launchFailure.ts` `box.error.launch.epic.*` (3).
  - **Inert: no value can hold an escapable character (5):**
    - `downloadmanager/utils.ts` and `steam/depotErrors.ts` `box.error.install.stalled` (`{{count}}` is a number);
    - `sidecar/appShellFlowRegistration.ts` `box.warning.snap.message` (`{{newLine}}` is `\n`) and
      `box.warning.snap.checkbox` (defaultValue only);
    - `gamedetails/dispatch.ts` `launch.default` (`ns` only).
- Renderer `t()` is out of scope: the renderer's init sets `escapeValue: false`.

**The Rust census, re-grepped:** outside tests, the only escaping catalog calls with params are the two switched here
plus ERROR frames that stay: `prepare/wine_begin.rs`, `winetricks/install.rs`, `runner/error_handler.rs` (the legendary
modal 5ky pinned) and shortcuts `show_error` (7je). `epic.rs`, `ask_force_uninstall`, the wine manager and
`install_tool.rs` pass no params.

**Goldens (measured):**
- Steampoll: `gamelib-steampoll/tests/fixtures/expected-ts` (29 streams). Every title is `Test Game`, and every notify
  param is one of `2001`, `2001, 2002`, `Test Game`, `Mac Steam`, `Steam bridge` or `Windows Steam (CrossOver)`. None
  holds `& < > " ' /`. `divergences.json` is `[]`.
- check_wine: `gamelib-launch/tests/fixtures/golden/check_wine`. Its dialogs name `Wine-Game-8.0`, `Wine-Alt-7.0` and
  `Wine-Default-9.0`, with no entity anywhere.
- So no golden changes. Should one change anyway, give it the file's established named delta (check_wine `deltas.json`
  entry, or a `DV-80-nn` ledger entry in `divergences.json`) and record it. Never edit a case file.

**Baselines (Windows, this machine, at `d824a0ace`):**
- jest:
  - `updateLaunchPrompt`, `updateBridge`, `updateDispatch`, `gamesModuleSurface` and `engineWineShimSchedule`: 5 suites,
    95 tests passed (about 55 s, 51 s of it engineWineShimSchedule).
  - `steam/__tests__/games.test.ts`: 658 passed, 116 skipped, 774 total (about 8 s). It mocks i18next, so it cannot see
    escaping.
- eslint, errors/warnings per file: gameEngineDialogs 0/5, gameLaunch 0/21, gameInstall 0/4, gameLaunchOverlay 0/3,
  updateLaunchPrompt 0/0, updateBridge 0/5.
- `node meta/steamLineCeiling.cjs`: PASS, 214 files scanned. gameLaunch.ts is 944 lines; the ceiling is 1000.
- `npx prettier --check` over the six TS sources passes. `pnpm -s i18n-churn-guard` reports clean.
- Rust:
  - `cargo test -p gamelib-launch --test utils_pieces`: 11 passed.
  - `cargo test -p gamelib-shell steampoll_dispatch::`: 12 passed (about 77 s with the compile).
  - `rustfmt --edition 2021 --check` over the four touched `.rs` files: exit 0.
  - `cargo +1.99.1 clippy -p gamelib-launch -p gamelib-steampoll-cli -p gamelib-shell --all-targets`: 22 warnings, all in
    shell files this plan does not touch (`login_window/*`, `single_instance.rs`, `main.rs` and others), 0 in a touched
    file.
- The replay comparison in Task 3's verify: `29 replayed, 0 differ`.
- `python .planning/todos/todo-frontmatter-gate.py`: OK over 53 pending todos.

**Measured traps:**
- `cargo fmt -p gamelib-shell -- --check` is red before any change, on `src/ipc_contract.rs`. Use `rustfmt --check` on
  the exact files.
- `cargo test -p gamelib-steampoll-cli --test frozen_parity` is red on this machine before any change. Its `replay()`
  calls `env_clear()`, and with no TEMP the CLI's tempdir falls back to `C:\Windows`: `replay: tempdir: Access is denied.
  (os error 5)`, exit 2. Task 3 runs the same comparison directly, with only `SystemRoot`, `TEMP` and `TMP` set, and files
  a todo. CI runs `frozen_parity` on its three OS legs.
- During planning, a full `cargo test -p gamelib-launch` failed with "only metadata stub found for `dylib` dependency
  `std`" and ICEs ("no resolution for an import"), while another build used the target dir. That is contention, not code:
  wait and re-run, never edit code for it.

**Prettier** (`npx prettier --file-info`, measured):
- The six TS sources and both new test paths: `{ "ignored": false, "inferredParser": "typescript" }`. They get a check.
- `.rs` paths: `{ "ignored": false, "inferredParser": null }`. Prettier has no Rust parser; rustfmt is their formatter.
- `.planning/` paths: `{ "ignored": true, "inferredParser": null }`. A check over them proves nothing, so none is carried.

**Spawns:**
- No in-repo spawn site is added: the new tests read files or call mocked modules, and the Rust tests use
  `FakeHome`/`CheckRig`.
- Task 3's verify runs the replay CLI from a one-off command, with an env holding only `SystemRoot`, `TEMP` and `TMP`.
  None of the eight profile variables are set, so it cannot reach a real profile, the same intent as `frozen_parity`'s
  `env_clear`.
- No Rust spawn, task or exit work is added.

**Batch neighbours:**
- 261204-bju edits the engine, wine and info CLI `Cargo.toml` files (not steampoll-cli's).
- 261204-bjv edits `gamelib-steamlib` `mac_arch.rs`.
- 261204-bjw edits gog `windowsElevation.ts`/`setup.ts` and a locale string. The census pin therefore leaves
  `gog/setup.ts` out (its one call already passes the option) and covers no gog file.
- No file overlaps, so `depends_on: []`.

**Working tree:**
- `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx` hold the user's
  uncommitted changes, and `.planning/debug/*` and `.planning/quick*/` hold untracked files. Never stage, edit or revert
  any of them.
- Commit only by explicit path.
- To revert a file use `git show HEAD:<path> > <path>`, never `git checkout -- <path>` (the husky post-checkout hook runs
  `pnpm install`).
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Steam engine refusal dialogs from the sidecar show a game title as written (gameEngineDialogs.ts, real-i18next pin)</name>
  <files>src/backend/storeManagers/steam/gameEngineDialogs.ts, src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts</files>
  <read_first>
    - src/backend/storeManagers/steam/gameEngineDialogs.ts (whole file, 185 lines): `showEngineDialog`, `drmOfflinePrecheck` (one `downloadFailed` call), `prepareDrmBottleForCrossover` (four calls, its two dynamic imports)
    - src/backend/humble/__tests__/oracle/secretsAlerts.oracle.test.ts lines 56-82 and 690-722 (`jest.unmock('i18next')`, `LOCALES_DIR`, `initSidecarI18next`: the init to copy, eslint-disable line included)
    - src/backend/humble/expirationAlerts.ts lines 100-150 (the house spelling of the per-call option and its doc comment)
    - src/backend/storeManagers/steam/__tests__/updateLaunchPrompt.test.ts lines 1-40 (module-mock style for `backend/logger` and `backend/dialog/dialog`)
    - src/backend/enginewine/decision.ts lines 28-34 (`CrossoverPreflight` healthy shape)
  </read_first>
  <behavior>
    - With the real i18next at en and the title `Baldur's Gate 3 / Director's Cut`, `prepareDrmBottleForCrossover` answers `{ ok: false }` for each refusal below. notify gets exactly `{ title: T, body: E }` once, and showDialogBoxModalAuto gets exactly `{ title: T, message: E, type: 'MESSAGE', ackId: 'ack-1' }` once.
    - dxvk-failed: E = `GameLib couldn't finish switching Baldur's Gate 3 / Director's Cut back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch.`
    - shared-bottle: E = `Baldur's Gate 3 / Director's Cut is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle.`
    - marker-newer: E = `Baldur's Gate 3 / Director's Cut's game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib.`
    - game-running: E = `Baldur's Gate 3 / Director's Cut could not start in Steam DRM mode because GameLib couldn't switch its game files back to CrossOver (game-running). Close any game running from this bottle and try again.`
    - No body holds `&#` or `&amp;`.
  </behavior>
  <action>
**Step 0 (baseline).** Run the five-suite jest set from `<context>` (expect 5 suites, 95 passed) and `pnpm -s codecheck`
(expect exit 0). If either is red before you change anything, stop and report it.

**Part A: RED. Write the test first:** `src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts`.
- **Docblock.** It pins that showEngineDialog's bodies are plain text (an OS notification and a MESSAGE frame), rendered
  with `interpolation: { escapeValue: false }` (quick 261204-bjt; the Rust twin is gamelib-engine `step.rs`, 7je). Real
  i18next is used because the backend jest project's key-echo mock (`src/backend/__mocks__/i18next.ts`) cannot see escaping.
- **Mocks.**
  - `jest.unmock('i18next')`.
  - `jest.mock` for:
    - `backend/dialog/dialog`: `notify` is a `jest.fn`, and `showDialogBoxModalAuto` is a `jest.fn` returning `true`;
    - `backend/logger`: `logInfo`, `logWarning` and `LogPrefix.Steam`;
    - `backend/utils`: `sendGameStatusUpdate`;
    - `../engine/pinnedEngine`: `pinnedEngineReader`;
    - `../engine/prepareBottle`: `prepareBottle`, a `jest.fn`;
    - `../engine/steamEngineDeps`: `steamPrepareFacts`, returning an empty object.
- **i18next init.** In `beforeAll`, await a copy of the oracle test's `initSidecarI18next`: the same options, with
  `LOCALES_DIR` five levels up from `__dirname`, then `public/locales`. Clear the mocks in `beforeEach`.
- **Stubs.**
  - A `steamGame`: `appId '1000'`; `getGameInfo` returning `{ title: T }`; and `deps` holding `appState.raiseMainWindow`
    (a `jest.fn`), `dialogs.displayAcks` (`newId` returning `'ack-1'`, `track` a `jest.fn`), `paths: {}` and
    `requestRustInvoke` (a `jest.fn`); plus `restorePinEngine`. Cast it through `unknown` to the `SteamGame` type,
    imported with `import type`.
  - A healthy preflight: `{ kind: 'healthy', binDir: '/cx/bin', build: '24.0', trialDaysRemaining: null }`.
- **The test.** One `it.each` over the four `<behavior>` rows, as `[reason, E]`, with T = `Baldur's Gate 3 / Director's Cut`:
  - mock `prepareBottle` to resolve `{ ok: false, reason, detail: 'x' }`;
  - call `prepareDrmBottleForCrossover(stub, 'bottle-1', pre)` and assert the result and the exact `notify` and
    `showDialogBoxModalAuto` calls from `<behavior>` (the first argument is `stub.deps`);
  - assert the body contains neither `&#` nor `&amp;`.
  - Write every E literally, as in `<behavior>`. Never build it by calling the catalog. The planner checked that the shipped
    en strings equal the inline defaults.

Run it with `npx jest --runTestsByPath` on the new file. Expect 4 FAIL: each received body holds `Baldur&#39;s Gate 3 &#x2F; Director&#39;s Cut`.
Record that for the SUMMARY. A row that passes here is not testing the change: fix the test.

**Part B: GREEN.**
- In `gameEngineDialogs.ts`, add `interpolation: { escapeValue: false }` to the options object of all five catalog calls.
  That is `downloadFailed` in `drmOfflinePrecheck` (its `reason` is `'offline'`, so the output is unchanged; the call
  states its surface) and the four in `prepareDrmBottleForCrossover`. Spell it inline, in the house style
  (`humble/expirationAlerts.ts`, `nile/setup.ts`).
  - Not a shared constant or a wrapper: i18next-parser and `lint-translations` read keys and defaults from the literal
    calls.
  - Put no trailing `//` comment on a line inside a call (the Task 2 source pin reads call text).
- Extend `showEngineDialog`'s JSDoc by at most 3 lines:
  - title and body are plain text (an OS notification and a MESSAGE frame), so callers render interpolated values with
    the per-call option;
  - only an ERROR frame stays escaped, because MessageBoxModal decodes it;
  - cite quick 261204-bjt.
- Run the new suite: 4 passed.

**Finish.**
- Run the full `<verify>` block.
- Commit exactly the two `<files>` by explicit path as `fix(quick-261204-bjt): Steam engine refusal dialogs show a game title as written`.
- Then run `graphify update .` (its output is gitignored).
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts src/frontend/components/UI/DialogHandler/components/MessageBoxModal/__tests__/messageFramePlainText.test.tsx   # EXPECT "Test Suites: 2 passed" and "Tests: 7 passed, 7 total" (4 new + 7je's 3 MESSAGE-branch pins: raw values in a MESSAGE frame render as text); Part A's RED run (4 failed) is recorded in the SUMMARY</automated>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/updateLaunchPrompt.test.ts src/backend/storeManagers/steam/__tests__/updateBridge.test.ts src/backend/storeManagers/steam/__tests__/updateDispatch.test.ts src/backend/storeManagers/steam/__tests__/gamesModuleSurface.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts   # EXPECT "Test Suites: 5 passed" and "Tests: 95 passed, 95 total" (measured), about 55 s</automated>
    <automated>grep -vE '^\s*(\*|//)' src/backend/storeManagers/steam/gameEngineDialogs.ts | grep -c 'escapeValue: false'   # EXPECT 5 (was 0): the JSDoc and comment lines are excluded, so only the five calls count</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/gameEngineDialogs.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts   # EXPECT "All matched files use Prettier code style!" (both paths measured "ignored": false, typescript)</automated>
    <automated>npx eslint --max-warnings 0 src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts   # EXPECT exit 0: a new warning moves the test lint ceiling</automated>
    <automated>npx eslint -f json src/backend/storeManagers/steam/gameEngineDialogs.ts | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{const r=JSON.parse(s);console.log(r.reduce((a,x)=>a+x.errorCount,0)+' errors, '+r.reduce((a,x)=>a+x.warningCount,0)+' warnings')})"   # EXPECT "0 errors, 5 warnings" (measured 0/5 before; no new warning)</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0: the stub cast and mocks type-check</automated>
  </verify>
  <done>
    All five gameEngineDialogs.ts catalog calls pass `interpolation: { escapeValue: false }`, and showEngineDialog's JSDoc
    states the plain-text contract. The real-i18next suite failed 4 times against the escaping default and now passes 4,
    with the title `Baldur's Gate 3 / Director's Cut` reaching notify and the MESSAGE frame verbatim. 7je's MESSAGE-branch
    pins and the 95 related tests stay green. prettier, eslint (no new warning) and codecheck are green. The commit holds
    exactly the two files.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The rest of the TS census, with launch, overlay and update notices rendered unescaped and the classification pinned in source</name>
  <files>src/backend/__tests__/plainTextInterpolationCensus.test.ts, src/backend/storeManagers/steam/gameLaunch.ts, src/backend/storeManagers/steam/gameInstall.ts, src/backend/storeManagers/steam/gameLaunchOverlay.ts, src/backend/storeManagers/steam/updateLaunchPrompt.ts, src/backend/storeManagers/steam/updateBridge.ts</files>
  <read_first>
    - src/backend/storeManagers/steam/gameLaunch.ts lines 320-345 (`steam.bridge.drm.detail`: notify plus MESSAGE), 400-425, 490-570, 595-665 and 755-775 (the nine showEngineDialog bodies)
    - src/backend/storeManagers/steam/gameInstall.ts lines 596-631 (`ensureBuiltInEngineForInstall`) and src/backend/downloadmanager/utils.ts lines 280-295 and 445-455 (the install ERROR frame that re-interpolates the error)
    - src/backend/storeManagers/steam/gameLaunchOverlay.ts lines 118-136 and src/backend/storeManagers/steam/bridge/overlay/overlayNotice.ts lines 80-107 (the step sentences holding apostrophes)
    - src/backend/storeManagers/steam/updateLaunchPrompt.ts lines 55-140 and src/backend/storeManagers/steam/updateBridge.ts lines 62-80, 116-150 and 185-200
    - src/backend/testUtils/stripSourceComments.ts lines 1-45 (the shared comment stripper source gates use)
    - src/backend/__tests__/fakeHomeIsolation.test.ts lines 28-40 and 140-170 (`REPO_ROOT`, the walk, house style for a source gate)
    - The <context> census list (the classification table this task pins)
  </read_first>
  <behavior>
    - Source pin, `plainTextInterpolationCensus.test.ts`: in each of 14 files, the options-carrying translate calls (`i18next.t(` and a bare `t(`), keyed by their first string-literal argument, are exactly the table's plain + escaped + inert keys (a multiset).
    - Each plain call's options argument holds `escapeValue: false`, and no escaped call's does.
    - Every file under `src/backend/storeManagers/steam/` (tests excluded) with an options-carrying call is in the table.
    - The table holds 30 plain, 5 escaped and 5 inert entries.
  </behavior>
  <action>
**Part A: RED. Write the source pin first:** `src/backend/__tests__/plainTextInterpolationCensus.test.ts`.
- **Docblock.** Cover:
  - the per-surface rule. An OS notification, a MESSAGE frame or a native message box is plain text, and so is a value
    text (an InstallResult error, a log line), which a later surface escapes itself if it is an ERROR frame. Plain text
    takes `interpolation: { escapeValue: false }`; ERROR-frame text keeps the escaping default because MessageBoxModal's
    `decodeHTML` decodes it.
  - the three classes and what "inert" means;
  - what this covers: the 14 listed files, and every file under `storeManagers/steam/`;
  - what it does not: other files, renderer `t()` (its init sets `escapeValue: false`) and Rust (gamelib-i18n's
    `t`/`t_unescaped` docs);
  - why `gog/setup.ts` is absent: batch neighbour 261204-bjw edits it, and its one call already passes the option;
  - quick 261204-bjt.
- **Scanner.** A function over a file's text after `stripSourceComments` that finds every call of `i18next.t(` or of a
  bare `t(`. A bare `t(` is one preceded by start-of-text or a character outside `[A-Za-z0-9_$.]`.
  - Include calls nested inside another call's arguments.
  - For each, walk to the matching `)`, skipping single-quoted, double-quoted and template-literal contents (escape
    sequences included), and split the arguments at depth-0 commas.
  - Record:
    - the key: the first argument when it is a single- or double-quoted literal, else null;
    - whether any later argument, trimmed, starts with `{` (an options object);
    - whether that options argument's text matches `escapeValue:\s*false`.
  - Only calls with an options object are classified.
- **Table.** A `CENSUS` array of `{ file, plain, escaped, inert }`, with repo-relative POSIX paths and keys exactly as
  written, `gamelib:` prefix included. It holds the <context> classification:
  - **Plain:**
    - `src/backend/storeManagers/steam/gameEngineDialogs.ts` (5) and `gameLaunch.ts` (10);
    - `src/backend/storeManagers/steam/gameInstall.ts` (1) and `gameLaunchOverlay.ts` (1);
    - `src/backend/storeManagers/steam/updateLaunchPrompt.ts` (5) and `updateBridge.ts` (3);
    - `src/backend/humble/expirationAlerts.ts`: `humble.notification.expiringTitleSingle`, `expiringBodySingle`,
      `expiringTitlePlural`, `expiringBodyPlural`;
    - `src/backend/storeManagers/nile/setup.ts`: `gamelib:box.nile.setupFailed.message`.
  - **Escaped:**
    - `src/backend/downloadmanager/utils.ts`: `gamelib:box.error.install.failed` (its inert entry is
      `gamelib:box.error.install.stalled`);
    - `src/backend/sidecar/installFlowRegistration.ts`: `box.error.moving`;
    - `src/backend/storeManagers/legendary/launchFailure.ts`: `gamelib:box.error.launch.epic.credentials`, `.network` and
      `.loginFailed` (bare `t`).
  - **Inert:**
    - `src/backend/storeManagers/steam/depotErrors.ts`: `gamelib:box.error.install.stalled`;
    - `src/backend/sidecar/appShellFlowRegistration.ts`: `box.warning.snap.message` and `box.warning.snap.checkbox`;
    - `src/backend/gamedetails/dispatch.ts`: `launch.default`.
- **Tests.** Exactly these, so the suite has 44:
  - one `it`: the table totals 30 plain, 5 escaped and 5 inert (a floor, so an emptied table cannot pass);
  - one `it`: walk `src/backend/storeManagers/steam` (skipping `__tests__` and `.test.` files). Every `.ts` file with an
    options-carrying call is a `CENSUS` file. On failure, name the file and its keys;
  - a `describe.each(CENSUS)` with three `it`s per file:
    - the multiset of the file's options-carrying keys equals plain + escaped + inert (sorted arrays; a null key fails
      with the call's line);
    - every call whose key is in `plain` passes the option;
    - no call whose key is in `escaped` passes it.

Run it with `npx jest --runTestsByPath` on the new file.
- Expect exactly 5 FAIL, each the plain `it` of one file: gameLaunch.ts, gameInstall.ts, gameLaunchOverlay.ts,
  updateLaunchPrompt.ts and updateBridge.ts (20 calls without the option). Everything else passes, gameEngineDialogs.ts
  included, after Task 1.
- Record that for the SUMMARY. Any other failure is a scanner or table error: fix the test, not the source.

**Part B: GREEN.** Add `interpolation: { escapeValue: false }` to the options object of the 20 calls: gameLaunch.ts (10),
gameInstall.ts (1), gameLaunchOverlay.ts (the OUTER `steam.overlay.toast.body` call only; the inner step call takes no
params), updateLaunchPrompt.ts (5) and updateBridge.ts (3).
- Spell it inline, with no trailing `//` comment on a line inside a call.
- Add one comment line at the first switched call in each file, at most 120 characters, naming the surface:
  - gameLaunch.ts: notify plus a MESSAGE frame or showEngineDialog;
  - gameInstall.ts: a value, shown plain on launch and re-escaped by the install ERROR frame;
  - gameLaunchOverlay.ts: an OS notification;
  - updateLaunchPrompt.ts: notify and the native message box;
  - updateBridge.ts: a value, read in a log line and the update result.

  Each cites quick 261204-bjt.
- Run `npx prettier --write` on exactly the five files.
- Then run the census suite: 44 passed.

**Step C (prove the escaped half can fail).**
1. Temporarily add the option to `box.error.moving` in `src/backend/sidecar/installFlowRegistration.ts`.
2. Run the census suite. Expect exactly one failure: that file's escaped `it`.
3. Restore with `git show HEAD:src/backend/sidecar/installFlowRegistration.ts > src/backend/sidecar/installFlowRegistration.ts`.
4. Confirm `git diff --quiet -- src/backend/sidecar/installFlowRegistration.ts` exits 0.

**Finish.**
- Run the full `<verify>` block.
- Commit exactly the six `<files>` by explicit path as `fix(quick-261204-bjt): Steam launch, overlay and update notices render interpolated values unescaped; pin the census`.
- Then run `graphify update .`.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts src/backend/storeManagers/steam/__tests__/updateLaunchPrompt.test.ts src/backend/storeManagers/steam/__tests__/updateBridge.test.ts src/backend/storeManagers/steam/__tests__/updateDispatch.test.ts src/backend/storeManagers/steam/__tests__/gamesModuleSurface.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/storeManagers/steam/__tests__/games.test.ts   # EXPECT "Test Suites: 8 passed, 8 total" and "Tests: 116 skipped, 801 passed, 917 total" (44 census + 4 Task 1 + 95 measured + games.test.ts 658 passed/116 skipped measured); Part A's RED run (5 failed) and Step C (1 failed) are recorded in the SUMMARY</automated>
    <automated>git diff --quiet -- src/backend/sidecar/installFlowRegistration.ts && echo restored   # EXPECT "restored": Step C's mutation is gone</automated>
    <automated>node meta/steamLineCeiling.cjs   # EXPECT "PASS (214 files scanned, 0 allowlisted over 1000)": gameLaunch.ts (944 measured) stays under 1000</automated>
    <automated>npx prettier --check src/backend/__tests__/plainTextInterpolationCensus.test.ts src/backend/storeManagers/steam/gameLaunch.ts src/backend/storeManagers/steam/gameInstall.ts src/backend/storeManagers/steam/gameLaunchOverlay.ts src/backend/storeManagers/steam/updateLaunchPrompt.ts src/backend/storeManagers/steam/updateBridge.ts   # EXPECT "All matched files use Prettier code style!" (all six measured "ignored": false, typescript)</automated>
    <automated>npx eslint --max-warnings 0 src/backend/__tests__/plainTextInterpolationCensus.test.ts   # EXPECT exit 0</automated>
    <automated>npx eslint -f json src/backend/storeManagers/steam/gameLaunch.ts src/backend/storeManagers/steam/gameInstall.ts src/backend/storeManagers/steam/gameLaunchOverlay.ts src/backend/storeManagers/steam/updateLaunchPrompt.ts src/backend/storeManagers/steam/updateBridge.ts | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{const r=JSON.parse(s);console.log(r.reduce((a,x)=>a+x.errorCount,0)+' errors, '+r.reduce((a,x)=>a+x.warningCount,0)+' warnings')})"   # EXPECT "0 errors, 33 warnings" (measured 21+4+3+0+5; no new warning)</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0</automated>
    <automated>pnpm -s i18n-churn-guard   # EXPECT "i18n-churn-guard: clean": no catalog changed; the option is not a catalog edit</automated>
  </verify>
  <done>
    All 25 plain-text and value calls (Task 1's 5 + these 20) pass the option, and each file names its surface once. The
    census pin holds 40 classified calls in 14 files plus the whole steam directory. It failed 5 times before the switch
    and once when an ERROR-frame call was mutated, and passes 44 now. The steam suites (games.test.ts included) stay at
    their measured counts. The steam line ceiling, prettier, eslint (33 warnings, unchanged), codecheck and the churn guard
    are green. The commit holds exactly the six files.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Steam poll notifications and the wine-change question show values as written; close the todo and file what planning found</name>
  <files>src-tauri/src/steampoll_dispatch.rs, src-tauri/crates/gamelib-steampoll-cli/src/replay.rs, src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs, src-tauri/crates/gamelib-launch/tests/utils_pieces.rs, .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md, .planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md, .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md, .planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md, .planning/todos/pending/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md</files>
  <read_first>
    - src-tauri/src/steampoll_dispatch.rs lines 218-255 (`show_translated_notification`, `render_notify_text`) and 345-360, 470-488 (the test module head; `notify_text_literal_passes_through_and_key_falls_back_to_default`, the no-locales catalog to copy)
    - src-tauri/crates/gamelib-steampoll-cli/src/replay.rs lines 195-245 (`ReplayHost::render`, `notify`)
    - src-tauri/crates/gamelib-steampoll/src/effects.rs lines 97-110 (`restart_steam_notice`: the `{{game}}` body)
    - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs lines 1-30 (module doc) and 155-185 (`continue_with_found_wine`)
    - src-tauri/crates/gamelib-launch/src/prepare/dialogs.rs lines 1-50 and src-tauri/src/launch_dispatch.rs lines 50-85 (`ShellDialogs` -> `dialogs::rpc_dialog_message`)
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs lines 905-975 (`CheckRig`), 1316-1357 (a test building `ScriptedPrepareDeps` and `CheckWineArgs` by hand) and 1446-1467 (`wine_change_question_inputs`)
    - src-tauri/crates/gamelib-i18n/src/lib.rs lines 140-156 (`t` / `t_unescaped` docs)
    - .planning/todos/completed/2026-12-04-escaped-interpolation-reaches-plain-text-notices.md (the Resolution shape to follow)
    - .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md (its Problem says the sidecar and poll bodies "stay escaped until todo A")
    - src-tauri/crates/gamelib-steampoll-cli/tests/frozen_parity.rs lines 16-25 (`replay()` and its `env_clear`)
    - ~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rfd-0.16.0/src/backend/gtk3/message_dialog.rs lines 80-113, and src-tauri/src/dialogs.rs (which rfd field carries the message)
  </read_first>
  <behavior>
    - shell: `render_notify_text` over the no-locales catalog, for the key `steam.waitingForSteam.notify` with default `Restart Steam to finish installing {{game}}` and `game` = `Baldur's Gate 3 / Director's Cut`, gives `Restart Steam to finish installing Baldur's Gate 3 / Director's Cut`. A Literal holding that title passes through unchanged.
    - launch: a game whose wine `Wine-GE's 8.0 / x64` is not valid, while the default wine `Proton's 9.0 / AT&T <beta>` is, asks exactly one question, answered No (`Some(1)`).
      - Its title is `Wine not found!` and its buttons are `["Yes", "No"]`.
      - Its message is `We could not find the selected wine version to launch this title (Wine-GE's 8.0 / x64). ` + a newline + ` We found another one, do you want to continue launching using Proton's 9.0 / AT&T <beta> ?`, verbatim.
      - The reply is not ok.
    - replay: all 29 timelines still replay equal to `expected-ts`.
  </behavior>
  <action>
**Step 0 (baseline).** Run `cargo test -p gamelib-launch --test utils_pieces` (expect 11 passed) and
`cargo test -p gamelib-shell steampoll_dispatch::` (expect 12 passed). Then run the replay comparison from `<verify>`
(expect `29 replayed, 0 differ`).

Also run `cargo test -p gamelib-steampoll-cli --test frozen_parity` once and record its failure: `replay
install-bottle-handoff-1026-incomplete failed`, `left: Some(2)`. That is the pre-existing env_clear red; do not fix it.

If a cargo run fails with metadata-stub or ICE errors, a concurrent build is using the target dir: wait and re-run.

**Part A: RED.**
1. **steampoll_dispatch.rs `mod tests`.** Add `a_poll_notification_shows_a_title_with_an_apostrophe_and_a_slash_as_written`,
   per `<behavior>`. Use the same temp-dir no-locales catalog as the existing literal/default test; the empty catalog
   renders the inline default through the same path.
2. **utils_pieces.rs.** Add `the_wine_change_question_shows_wine_names_as_written`, per `<behavior>`.
   - Use `CheckRig::new(Platform::Linux, vec![Some(1)])`, `WineHost::default()` and
     `ScriptedPrepareDeps::new(&rig.ctx, &host)`, set the way `wine_change_question_inputs` sets them:
     - `unlisted_wines_valid = false`;
     - `default_wine` is the new name, with `type wine`, `bin /d/wine` and `wineserver /d/wineserver`;
     - `wine_validity` maps it to true;
     - `CheckWineArgs` carries the game wine `{"name": "Wine-GE's 8.0 / x64", "type": "wine", "bin": "/g/wine"}`.
   - Build it inline; leave `wine_change_question_inputs` and its callers unedited.
   - Assert the reply, then `rig.dialogs.asked()`: exactly one entry, with the title, message and buttons above.
   - Build the expected message from literal words. Never build it by calling the catalog.

Run both suites:
- `utils_pieces` expects 1 FAIL, with the message holding `Wine-GE&#39;s 8.0 &#x2F; x64` and `AT&amp;T &lt;beta&gt;`;
- `steampoll_dispatch::` expects 1 FAIL, with `&#39;` and `&#x2F;`.

Record both for the SUMMARY.

**Part B: GREEN, per the todo's Solution (Rust: `t_unescaped`).**
- **steampoll_dispatch.rs.** `render_notify_text` renders a Key with `Catalog::t_unescaped`.
  - Its doc says: an OS notification shows text as given, so params are placed as written; quick 261204-bjt; the same rule
    as gamelib-engine's notices (7je).
- **replay.rs.** `ReplayHost::render` renders a Key with `t_unescaped`.
  - A comment of at most 2 lines: it models the shell's `render_notify_text`. The frozen TS streams hold no escapable
    value, so they replay unchanged; a future timeline with one would diverge from the escaping TS recording and need a
    `DV-80-nn` ledger entry.
- **check_wine.rs.** All four calls in `continue_with_found_wine` (title, message, Yes, No) use `t_unescaped`. Only the
  message has params; the others' output is identical, and the call states the surface.
  - Extend its doc: the question is a native message box (`dialogs::ask` -> the shell's `ShellDialogs` ->
    `dialogs::rpc_dialog_message`, rfd), which shows text as given, so wine names are placed as written. Quick 261204-bjt.
- Re-run:
  - `steampoll_dispatch::`: 13 passed;
  - `utils_pieces`: 12 passed, with `every_golden_check_wine_case_replays` unchanged;
  - `cargo build -p gamelib-steampoll-cli`, then the replay comparison: `29 replayed, 0 differ`.
- If a golden comparison fails, apply `<context>`'s "Goldens" rule and record it. The planner expects none.
- Run the Rust `<verify>` lines.
- Commit exactly the four `.rs` files by explicit path as
  `fix(quick-261204-bjt): Steam poll notifications and the wine-change question show values as written`.
- Then run `graphify update .`.

**Part C: the todos.** Wrap at about 120 columns, like the corpus.
1. **Move the todo.** `git mv` the pending todo to `.planning/todos/completed/` under the same name. Keep its frontmatter
   and body.
   - Append `## Resolution (2026-12-04)`:
     - **Outcome.** Fixed in quick 261204-bjt; cite the three fix commits.
     - **Per surface.**
       - TS:
         - the 25 calls switched, by file, with Task 1's 5 and Task 2's 20;
         - the value-text rule (`gameInstall.ts` `downloadFailed` was escaped twice into the install ERROR frame;
           `updateBridge.ts`);
         - the ERROR-frame calls that stay escaped.
       - Rust: `render_notify_text` and the replay CLI; `continue_with_found_wine`, now traced to the native rfd box.
     - **The census, as measured.** 152 calls in 31 files, plus the two missed spellings (6 bare-`t` files and
       `deps.t`), 41 options-carrying calls, and the four classes with their counts. The todo's figures were right for
       `i18next.t(`; they missed the bare `t(`.
     - **What pins it.**
       - `engineDialogPlainText.test.ts` (RED 4) and `plainTextInterpolationCensus.test.ts` (RED 5; Step C);
       - the shell and utils_pieces tests (each RED 1);
       - 7je's `messageFramePlainText.test.tsx`, still green.
     - **Goldens.** None changed:
       - the steampoll streams' values hold no escapable character (29/29 replay equal);
       - the check_wine wine names hold none;
       - so no `deltas.json` or `divergences.json` entry was made. `frozen_parity` itself is red on this Windows machine
         before and after (env_clear), so the comparison was run directly (name the new todo).
     - **Where the todo was not exact:**
       - the census missed two call spellings;
       - `check_wine`'s surface is a native box, not an in-app frame;
       - the steampoll ledger is `divergences.json`, not a `deltas.json`.
     - **Not done here.** Name the two new todos, and the Linux markup todo's addendum.
2. **The Linux markup todo.** Append a short dated section to it: `## Update (2026-12-04, quick 261204-bjt)`. Since
   todo A closed, the sidecar's engine, launch and update notifications and the Steam poll notifications send raw text
   too, so every notification body reaches a Linux server raw. Leave its frontmatter unchanged.
3. **New todo** `2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md`.
   - Frontmatter, in the corpus order:
     - `created:` (an ISO timestamp);
     - `title:` "frozen_parity clears the replay CLI's environment, so on Windows the CLI's tempdir falls back to
       C:\\Windows and the test is red without write access there";
     - `area: testing`;
     - `files:` `src-tauri/crates/gamelib-steampoll-cli/tests/frozen_parity.rs` (`replay()` calls `env_clear`);
     - then exactly `severity: minor`, `platform: windows`, `ready: code`.
   - `## Problem`:
     - the measured failure and the direct `tempdir: Access is denied. (os error 5) at path "C:\\Windows\\.tmp…"`;
     - with only `SystemRoot`, `TEMP` and `TMP` passed, all 29 streams replay equal;
     - whether CI's windows-latest leg is green is not verified;
     - the engine, info, knownfix and launch CLI tests also call `env_clear`, and were not measured.
   - `## Solution`: after `env_clear`, pass `TEMP` and `TMP` (and `SystemRoot`) back on Windows. That still sets no
     profile variable. Re-run on this machine.
4. **New todo** `2026-12-04-rfd-gtk-message-text-is-a-printf-format.md`.
   - Frontmatter:
     - `created:`;
     - `title:` "Linux native message boxes: rfd 0.16's GTK3 backend hands the message text to
       gtk_message_dialog_format_secondary_text as a printf format, so a % in a title, wine name or error is read as a
       conversion";
     - `area: dialogs`;
     - `files:` `src-tauri/src/dialogs.rs` (`rpc_dialog_message`, the rfd call);
     - then exactly `severity: medium`, `platform: any`, `ready: code`.
   - Before writing `## Problem`, confirm in `src-tauri/src/dialogs.rs` which rfd setter carries the message, and say so.
   - `## Problem`:
     - rfd-0.16.0 `src/backend/gtk3/message_dialog.rs:112` calls `gtk_message_dialog_format_secondary_text(ptr,
       description)` with no further argument, so the description is a printf format. The title goes through `"%s"`, so
       it is safe.
     - tauri-plugin-dialog 2.7.2's default `gtk3` feature selects that backend on Linux.
     - A `%` followed by a conversion character reads an absent argument: garbage, a crash on `%s`, a memory write on
       `%n`. Real titles hold `%` (for example "100% Orange Juice").
     - Reached by every native dialog with interpolated text: the update prompt (`updateLaunchPrompt.ts`), the GOG and
       Nile setup retry, and the wine-change question.
     - HTML escaping never touched `%`, so quick 261204-bjt neither caused nor fixed it.
     - Found by reading the source during 261204-bjt planning. Not seen live.
   - `## Solution`:
     - on Linux, double every `%` in the text handed to rfd's description, in one pure helper that is unit-tested on any
       OS;
     - or patch or upgrade rfd;
     - confirm live on a GTK desktop.

Run the todo `<verify>` lines.
- Commit the five planning paths by explicit path (the `git mv` pair, the Linux todo and the two new files) as
  `docs(quick-261204-bjt): close the remaining plain-text sites todo; file the frozen_parity and rfd format-string todos`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-shell steampoll_dispatch::   # EXPECT "test result: ok. 13 passed" (12 measured + 1 new); Part A's RED (1 failed) is recorded in the SUMMARY</automated>
    <automated>cd src-tauri && cargo test -p gamelib-launch --test utils_pieces   # EXPECT "test result: ok. 12 passed" (11 measured + 1 new), every_golden_check_wine_case_replays included</automated>
    <automated>cd src-tauri && cargo build -p gamelib-steampoll-cli && cd .. && node -e "const fs=require('fs'),cp=require('child_process'),p=require('path'),u=require('util');const f='src-tauri/crates/gamelib-steampoll/tests/fixtures';const exe='src-tauri/target/debug/gamelib-steampoll-cli'+(process.platform==='win32'?'.exe':'');const env={SystemRoot:process.env.SystemRoot||'',TEMP:process.env.TEMP||'',TMP:process.env.TMP||''};let n=0;const bad=[];for(const t of fs.readdirSync(p.join(f,'timelines')).filter(x=>x.endsWith('.json'))){const got=JSON.parse(cp.execFileSync(exe,['replay',p.join(f,'timelines',t)],{env,stdio:['ignore','pipe','ignore']}));const want=JSON.parse(fs.readFileSync(p.join(f,'expected-ts',t),'utf8'));n++;if(!u.isDeepStrictEqual(got,want))bad.push(t)}console.log(n+' replayed, '+bad.length+' differ'+(bad.length?': '+bad.join(' '):''))"   # EXPECT "29 replayed, 0 differ" (measured the same before the change): frozen_parity's comparison with an empty ledger, run with no profile variable set</automated>
    <automated>cd src-tauri && rustfmt --edition 2021 --check src/steampoll_dispatch.rs crates/gamelib-steampoll-cli/src/replay.rs crates/gamelib-launch/src/prepare/check_wine.rs crates/gamelib-launch/tests/utils_pieces.rs   # EXPECT exit 0 (measured exit 0). Prettier: these four .rs paths have no prettier parser (measured inferredParser null), so rustfmt is their formatter and no prettier check is carried</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -p gamelib-launch -p gamelib-steampoll-cli -p gamelib-shell --all-targets --message-format=short 2>&1 | grep -E 'steampoll_dispatch\.rs|replay\.rs|check_wine\.rs|utils_pieces\.rs' | grep -c 'warning'   # EXPECT 0 (measured 0; the 22 baseline warnings are all in untouched shell files)</automated>
    <automated>grep -vE '^\s*//' src-tauri/src/steampoll_dispatch.rs | grep -c 'catalog\.t('; grep -vE '^\s*//' src-tauri/crates/gamelib-steampoll-cli/src/replay.rs | grep -c 'catalog\.t('; grep -vE '^\s*//' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs | grep -c 'i18n\.t('   # EXPECT 0, 0, 0 (were 1, 1, 4): no escaping call left on these plain-text paths</automated>
    <automated>git diff --stat HEAD -- src-tauri/crates/gamelib-steampoll/tests/fixtures src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine   # EXPECT empty output: no golden, deltas.json or divergences.json changed</automated>
    <automated>test ! -e .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md && test -f .planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md && grep -c '^## Resolution (2026-12-04)' .planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md   # EXPECT 1</automated>
    <automated>grep -c '^## Update (2026-12-04, quick 261204-bjt)' .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md   # EXPECT 1</automated>
    <automated>sed -n '/^severity:/,/^ready:/p' .planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md; sed -n '/^severity:/,/^ready:/p' .planning/todos/pending/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md   # EXPECT six lines: "severity: minor", "platform: windows", "ready: code", then "severity: medium", "platform: any", "ready: code"</automated>
    <automated>python .planning/todos/todo-frontmatter-gate.py   # EXPECT exit 0 and "OK: N pending todo(s) all carry in-vocabulary severity, platform, ready triage keys." (53 measured; this task nets +1, and batch neighbours each close one)</automated>
    <automated>python meta/runPlanningGates.py   # EXPECT "12/12 planning gates passed." (7je measured 12/12). Every path Part C writes is under .planning/ and prettier-ignored (measured), so no prettier check is carried for them</automated>
  </verify>
  <done>
    `render_notify_text`, the replay CLI's render and `continue_with_found_wine` render with `t_unescaped`. The new shell
    and utils_pieces tests each failed against the escaping call and now pass (13 and 12). All 29 steampoll streams
    replay equal and no golden changed. rustfmt and clippy are clean in the touched files. The todo is closed with a
    Resolution recording the census, the surfaces, the pins and the goldens. The Linux markup todo carries its update.
    The frozen_parity and rfd todos pass the triage gate, and all 12 planning gates pass. Two commits (code, docs), each by
    explicit path.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| store catalogs / user / system -> backend text | Game titles come from vendor catalogs or the user's own sideload. Wine names, reasons, causes and errors are system text. All of it is untrusted, and it is interpolated into notices, dialogs and log lines |
| backend -> OS notification | macOS: the bundle's notification delivery. Windows: tauri-winrt-notification XML-escapes its own text. Linux: notify-rust passes the body unchanged |
| backend -> renderer (`showDialog` frame) | A MESSAGE frame is rendered as React text. An ERROR frame goes through `decodeHTML`, then React text |
| backend -> native message box | rfd: NSAlert, a Windows dialog, or GTK3 on Linux, where the description is a printf format (T-261204-bjt-04) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-bjt-01 | Elevation of privilege | MESSAGE frames now carrying raw interpolated values from the TS sidecar (showEngineDialog, the bridge DRM notice): markup injection into the webview | medium | mitigate | The MESSAGE branch renders `props.message` as a React text node. 7je's `messageFramePlainText.test.tsx` pins that `<img onerror>`/`<b>` create no element and run no handler, and Task 1's verify re-runs it. No renderer code changes |
| T-261204-bjt-02 | Tampering | ERROR-frame fidelity: a value text escaped before it reaches an ERROR frame was escaped twice and decoded once (`gameInstall.ts` downloadFailed into `box.error.install.failed`) | low | mitigate | Value texts render unescaped, and the ERROR frame's own call escapes once. The census pin keeps the 5 ERROR-frame calls on the escaping default, and Step C proves that half can fail |
| T-261204-bjt-03 | Spoofing | Linux OS notification bodies: sidecar and poll bodies are now raw, so a body-markup server may parse `& < >` | low | accept | The subset runs no script, titles come from vendor catalogs or the user's own sideload, and macOS/Windows show text. Tracked by the existing Linux markup todo (minor/linux/blocked), which Task 3 updates to cover these bodies |
| T-261204-bjt-04 | Tampering | rfd 0.16 GTK3 message description used as a printf format: a `%` in a title, wine name or error reads a nonexistent argument (`%n` writes) | medium | transfer | Pre-existing and unchanged by this plan: HTML escaping never touched `%`. Filed as `2026-12-04-rfd-gtk-message-text-is-a-printf-format.md` (medium/any/code) with the fix (double `%` before rfd on Linux) |
| T-261204-bjt-05 | Information disclosure | New test fixtures, todo text, the replay one-liner's environment | low | mitigate | Only synthetic titles and names are used (`Baldur's Gate 3 / Director's Cut`, `Wine-GE's 8.0 / x64`, `Proton's 9.0 / AT&T <beta>`). The replay one-liner passes only `SystemRoot`, `TEMP` and `TMP`, no profile variable, and the CLI reads synthetic fixtures only |
| T-261204-bjt-06 | Tampering | Golden recordings (steampoll `expected-ts`/`divergences.json`, check_wine) | low | mitigate | No case or ledger file is edited. Task 3's `git diff --stat` line proves both golden trees unchanged, and the 29-stream comparison and `every_golden_check_wine_case_replays` prove they still replay |
| T-261204-bjt-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed and no manifest or lockfile changes, so no legitimacy gate applies |
</threat_model>

<verification>
- TS: `engineDialogPlainText.test.ts` (4) and `plainTextInterpolationCensus.test.ts` (44) pass after recorded RED runs
  (4 and 5 failures) and the Step C mutation (1 failure).
- The steam suites hold their measured counts: 95 tests in the five-suite set; games.test.ts at 658 passed and 116
  skipped. 7je's MESSAGE-branch pins pass.
- `codecheck`, prettier (the eight TS paths), eslint (no new warning; the new tests at 0), steam-line-ceiling and the churn
  guard are green.
- Rust: `steampoll_dispatch::` 13, `utils_pieces` 12, the 29-stream replay comparison equal, rustfmt clean, and clippy at 0
  in the touched files. No golden changed.
- The todo is closed with its Resolution. The Linux todo is updated, two new todos pass the triage gate, and the
  planning gates pass 12/12.
- CI also runs `frozen_parity` on its three OS legs. The planner's measurement says it is unchanged there: the replay of
  the frozen streams is byte-equal before and after.
</verification>

<success_criteria>
- A title like Baldur's Gate 3, a wine name or a reason holding `' / & < >` shows as written in:
  - every Steam engine, launch, overlay and update notice the TS sidecar sends;
  - the Steam poll notifications;
  - the wine-change question.
- A value that ends in the install ERROR frame is escaped exactly once.
- Every options-carrying TS translate call in `src/backend` is classified, and the classification of 14 files and the
  whole steam directory is enforced by a test, so it cannot drift silently.
- No remainder todo is needed. The two defects found at planning (the frozen_parity Windows red and rfd's GTK format
  string) are triaged, gate-passing pending work.
- Four commits, each holding exactly its paths. The user's two uncommitted files and the untracked planning files are
  untouched.
</success_criteria>

<output>
Create `.planning/quick/261204-bjt-fix-todo-planning-todos-pending-2026-12-04-escaped-interpola/261204-bjt-SUMMARY.md` when done.
</output>
