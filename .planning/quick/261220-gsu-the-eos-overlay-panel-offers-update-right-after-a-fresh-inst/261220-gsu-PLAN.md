---
phase: quick-261220-gsu
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx
  - src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx
autonomous: true
requirements: [todo-2026-12-11-eos-panel-offers-update-right-after-a-fresh-install]

estimate:
  tokens: 35000
  raw_tokens: 35000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "After a fresh EOS overlay install whose recorded version equals the latest version, the panel shows Check for updates and no Update button"
    - "After a fresh install, the installed version is re-read with getEosOverlayStatus after installEosOverlay answers and before updateEosOverlayInfo runs"
    - "After a fresh install where the latest version really is newer than the installed one, the panel still shows Update"
    - "A declined status re-read after install sets the panel unavailable and runs no update check"
    - "The Update flow re-reads the version exactly as before (one getEosOverlayStatus call after installEosOverlay)"
    - "The EOS call-site count gate stays at 11 window.api EOS call sites, all wrapped in callOrDeclare"
  artifacts:
    - path: "src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx"
      provides: "refreshEosOverlayVersion helper, called by installEosOverlay before checkForEosOverlayUpdates and by updateEosOverlay"
      contains: "refreshEosOverlayVersion"
    - path: "src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx"
      provides: "renderer test for the buttons shown after a fresh install"
      contains: "Check for updates"
  key_links:
    - from: "src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx"
      to: "src/frontend/screens/Settings/sections/StoreSettings/__tests__/EosDeclineCallSiteGuard.test.ts"
      via: "EXPECTED_EOS_CALL_SITES = 11 counts window.api.<eosChannel> occurrences in the component; the fix moves the existing status call into a helper instead of adding a twelfth"
      pattern: "EXPECTED_EOS_CALL_SITES = 11"
    - from: "src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx"
      to: "src-tauri/crates/gamelib-legendary/src/eos.rs"
      via: "the Check for updates / Update choice compares getEosOverlayStatus().version (overlay_install.json, eos.rs status) with getLatestEosOverlayVersion() (overlay_version.json buildVersion, eos.rs latest_version)"
      pattern: "eosOverlayVersion === eosOverlayLatestVersion"
---

<objective>
Fix the EOS overlay panel so that, right after a fresh install, it shows Check for updates (not Update) when the installed
version is already the latest one.

Verified still present at HEAD fae27421a3: `installEosOverlay()` (EosOverlay.tsx:148-169) sets the installed flag, the
enabled flag and then runs `checkForEosOverlayUpdates()`, which sets `eosOverlayLatestVersion`. Nothing re-reads the
installed version, so `eosOverlayVersion` stays at the `''` the not-installed mount probe gave it, and the button choice at
:379 / :400 (`eosOverlayVersion !== eosOverlayLatestVersion`) picks Update after every fresh install. `updateEosOverlay()`
(:235-260) already re-reads the version with `getEosOverlayStatus` after its install run; the install path does not.

Fix (from the todo): re-read the status (version) after the install, before the update check, and add a renderer test for
the button shown after a fresh install.

Purpose: seen in the 91.2-26 live gate (item 4, v0.15.5): the operator's "check for an update" step could only run Update.
Output: one helper in EosOverlay.tsx, used by both the install and the update path; one new renderer test file.

Phase 98 (.claude/worktrees/phase-98) does not touch EosOverlay.tsx or its __tests__ folder (its only Settings change is
WinetricksSettings/visibility.ts), so there is no merge risk.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-11-eos-panel-offers-update-right-after-a-fresh-install.md
@src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx
@src/frontend/screens/Settings/sections/StoreSettings/__tests__/removeEosOverlayConfirmation.test.tsx

Facts the executor needs (read at plan time, HEAD fae27421a3):

- `useState` slot order in EosOverlay.tsx: 0 `eosOverlayInstalled`, 1 `eosOverlayVersion`, 2 `eosOverlayLatestVersion`,
  3 `eosOverlayCheckingForUpdates`, 4 `eosOverlayInstallingOrUpdating`, 5 `eosOverlayEnabledGlobally`,
  6 `eosOverlayUnavailable`. Do not reorder or add `useState` calls: the existing test pins slot 0 and slot 6.
- `window.api.installEosOverlay()` answers the install run's error text or `null` (src/common/types/ipc/native.ts:353-360);
  `getEosOverlayStatus()` answers `{ isInstalled, version?, install_path? }`.
- `__tests__/EosDeclineCallSiteGuard.test.ts` pins `EXPECTED_EOS_CALL_SITES = 11` (count of `window.api.<eos channel>` in the
  component source) and requires every one to sit within 200 collapsed characters after a `callOrDeclare(`. Adding a new
  inline `window.api.getEosOverlayStatus()` call would make it 12 and fail that gate. Do not edit that guard test.
- `__tests__/EosActionConfirmationGuard.test.ts` requires `onClick={confirmInstallEosOverlay}` and
  `onClick={confirmUpdateEosOverlay}` exactly once each and never a bare `onClick={installEosOverlay}`. The fix touches no
  `onClick`.
- The Frontend jest project is `testEnvironment: 'node'` with no jsdom: render by calling `EosOverlay()` directly under a
  mocked `useState` slot harness, exactly as removeEosOverlayConfirmation.test.tsx does.
- The working tree has unrelated uncommitted files (92.3-HUMAN-UAT.md, .planning/debug/*, a .dmg). Stage only the two files
  in files_modified by explicit path; never `git add -A` or `git add .`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Red renderer test for the fresh-install button, then re-read the version after install</name>
  <files>src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx, src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx</files>
  <read_first>
    src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx (whole file, 482 lines)
    src/frontend/screens/Settings/sections/StoreSettings/__tests__/removeEosOverlayConfirmation.test.tsx (the harness to copy)
  </read_first>
  <behavior>
    - (a) Fresh install, versions match: mount with slot 0 false; click the Install button; call the captured dialog's
      affirmative onClick and await it. Mocks: installEosOverlay resolves null, getEosOverlayStatus resolves
      { isInstalled: true, version: '1.0.0' }, updateEosOverlayInfo resolves undefined, getLatestEosOverlayVersion resolves
      '1.0.0'. Re-render without clearing slots. Expect a button whose text includes 'Check for updates', no button whose
      flattened text is exactly 'Update', and slot 1 equal to '1.0.0'. Fails at HEAD (slot 1 stays '' and Update renders).
    - (b) Order: getEosOverlayStatus's mock.invocationCallOrder is after installEosOverlay's and before updateEosOverlayInfo's.
      Fails at HEAD (getEosOverlayStatus never called).
    - (c) Fresh install, latest really newer: status version '1.0.0', latest '2.0.0'. After re-render a button with exact
      text 'Update' exists and no 'Check for updates' button (guards against a fix that hides Update outright).
    - (d) Status re-read declines after install: getEosOverlayStatus rejects. Slot 6 (unavailable) is true and
      updateEosOverlayInfo was not called. Fails at HEAD (no status call, so slot 6 stays false).
    - (e) Update path unchanged: mount with slot 0 true, slot 1 '1.0.0', slot 2 '2.0.0'; click the exact-'Update' button,
      run the dialog's affirmative onClick. installEosOverlay called once, getEosOverlayStatus called once, slot 1 becomes
      the status version ('2.0.0').
  </behavior>
  <action>
RED first. Create __tests__/eosOverlayFreshInstall.test.tsx by copying the harness from
removeEosOverlayConfirmation.test.tsx: the `frontend/testUtils/tauriWindow` import, the react-i18next mock (t returns its
default value), the `react` mock built on `withStoreHooks` with the slot/cursor `useState` and no-op `useEffect`, and the
`collectElements` / `flattenText` helpers. Add one harness method, `__resetCursor`, that sets the cursor to 0 without
clearing slots, so the test can re-render after the async install flow and read the post-install state. Add an exact-text
button finder (flattened text trimmed and compared with ===) next to the includes-based one, because 'Check for updates'
and 'Updating...' must never satisfy a lookup for the Update button. In beforeEach set
`window.api = { installEosOverlay, getEosOverlayStatus, updateEosOverlayInfo, getLatestEosOverlayVersion, logError }`
(all jest.fn, reset each test), `useLibraryState.setState({ libraryStatus: [] })`, and
`useUiState.setState({ platform: 'linux', showDialogModal: mockShowDialogModal })`; afterEach `resetAllStores()`. Name the
slot indices as constants (installed 0, version 1, latest 2, unavailable 6). Type the captured dialog options through an
interface like CapturedDialogOptions rather than indexing `mock.calls` as any. Write cases (a) to (e) from `<behavior>`.
Run the file at HEAD and record in the SUMMARY which cases fail (expected: a, b, d fail; c, e pass).

GREEN. In EosOverlay.tsx add `async function refreshEosOverlayVersion(): Promise<boolean>` that moves the existing
`getEosOverlayStatus` callOrDeclare block out of `updateEosOverlay()` unchanged (same channel, EOS_FEATURE, EOS_DEFERRAL,
same thunk): on a decline it calls `setEosOverlayUnavailable(true)` and returns false; otherwise it calls
`setEosOverlayVersion(statusResult.value.version ?? '')` and returns true. Replace the inline block in `updateEosOverlay()`
with `await refreshEosOverlayVersion()` so the Update path behaves exactly as before. In `installEosOverlay()`, after
`setEosOverlayEnabledGlobally(isWindows)` and before `await checkForEosOverlayUpdates()`, call
`refreshEosOverlayVersion()` and return early when it answers false (a declined panel runs no update check, matching every
other decline branch in this file). Keep `setEosOverlayInstalled(!result.value)` as it is. Put a short comment on the new
call saying why: without it `eosOverlayVersion` stays at the not-installed '' and the panel offered Update after every fresh
install (todo 2026-12-11-eos-panel-offers-update-right-after-a-fresh-install). Moving the call keeps exactly 11
`window.api` EOS call sites, so EosDeclineCallSiteGuard.test.ts needs no change; do not edit it, the confirmation guard, or
the mount-time `getEosStatus` effect. Do not add, remove or reorder any `useState` call.

Commit the two files by explicit path: `fix(quick-261220-gsu): re-read the EOS overlay version after a fresh install`.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx src/frontend/screens/Settings/sections/StoreSettings/__tests__/removeEosOverlayConfirmation.test.tsx src/frontend/screens/Settings/sections/StoreSettings/__tests__/EosDeclineCallSiteGuard.test.ts src/frontend/screens/Settings/sections/StoreSettings/__tests__/EosActionConfirmationGuard.test.ts 2>&1 | grep -E "^(Tests|Test Suites):|✕|FAIL" # at HEAD the three existing suites pass 24/24 and the new file is absent; after: 4 suites passed, 24 plus the new cases passed, 0 failed</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx | grep -oE 'window\.api\.(getEosOverlayStatus|getLatestEosOverlayVersion|updateEosOverlayInfo|installEosOverlay|removeEosOverlay|enableEosOverlay|disableEosOverlay|isEosOverlayEnabled)' | wc -l # [HEAD=11 EXPECT==11 @fae27421a3 GUARD MUTATION: an inline window.api.getEosOverlayStatus() call added to installEosOverlay instead of the shared helper makes it 12]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx | grep -c 'refreshEosOverlayVersion' # [HEAD=0 EXPECT>=3 @fae27421a3] definition, install call, update call</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx</automated>
  </verify>
  <done>
    The new test file fails cases a, b and d at HEAD (recorded in the SUMMARY) and passes all five after the fix; the three
    existing EOS test files still pass 24/24; the component still has 11 EOS window.api call sites; both files are
    prettier-clean; one commit holds exactly the two files.
  </done>
</task>

<task type="auto">
  <name>Task 2: Typecheck and lint the change</name>
  <files>src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx, src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx</files>
  <read_first>
    The two files as committed by Task 1 (only if a check below fails).
  </read_first>
  <action>
Run the repo typecheck and eslint over the two files. If either reports an error in the two files, fix it in place, re-run
Task 1's jest and prettier commands, and amend nothing: make a follow-up commit
`chore(quick-261220-gsu): typecheck and lint fixes` with only the two files, staged by explicit path. Warnings that also
exist in removeEosOverlayConfirmation.test.tsx (it carries 10 `no-unsafe-*` warnings at HEAD) are not a blocker, but the new
file should not add `no-unsafe-*` warnings where a typed capture is possible. If both checks are clean, make no commit.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && pnpm codecheck 2>&1 | tail -20 # expect exit 0 and no error lines</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx eslint src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx src/frontend/screens/Settings/sections/StoreSettings/__tests__/eosOverlayFreshInstall.test.tsx 2>&1 | tail -15 # expect 0 errors</automated>
  </verify>
  <done>`pnpm codecheck` exits 0 and eslint reports 0 errors for both files.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer to sidecar/Rust (window.api) | The panel reads overlay status and versions legendary wrote to disk; no new channel, no new input crosses |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-q261220gsu-01 | Denial of service | EosOverlay.tsx installEosOverlay | low | mitigate | A declined status re-read sets the panel unavailable and stops before the update check (case d), the same decline shape every other EOS call uses through callOrDeclare |
| T-q261220gsu-02 | Tampering | EOS call-site count gate | low | mitigate | The status call is moved into a helper, not duplicated, so EosDeclineCallSiteGuard's count of 11 and its callOrDeclare-wrapping check keep holding without being edited |
</threat_model>

<verification>
- Task 1 jest command: 4 suites pass, 0 failures; RED run of the new file at HEAD recorded in the SUMMARY.
- EOS call-site count stays 11; `refreshEosOverlayVersion` appears at least 3 times outside comments.
- Prettier clean on both files; `pnpm codecheck` exits 0; eslint 0 errors.
- `git show --stat HEAD` (and HEAD~1 if Task 2 committed) lists only the two files in files_modified.
</verification>

<success_criteria>
After a fresh install whose installed and latest versions match, the EOS overlay panel offers Check for updates. Update
still appears when a newer version really exists, the Update flow is unchanged, and a renderer test proves all three.
</success_criteria>

## Decision for user

None needed. The executor keeps `setEosOverlayInstalled(!result.value)` (installed is still decided by the install run's
answer) and only adds the version re-read. It does not make the re-read status the source of truth for "installed". That is
the smallest change that closes the todo.

<output>
Create `.planning/quick/261220-gsu-the-eos-overlay-panel-offers-update-right-after-a-fresh-inst/261220-gsu-SUMMARY.md` when done
</output>
