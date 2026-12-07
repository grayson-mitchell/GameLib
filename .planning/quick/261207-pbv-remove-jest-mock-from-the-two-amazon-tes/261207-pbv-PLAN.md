---
phase: quick-261207-pbv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts
  - src/frontend/jest.config.js
  - src/frontend/__mocks__/assetUrlStub.js
  - src/frontend/__mocks__/sanitizeHtmlStub.js
  - src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
autonomous: true
requirements:
  - QUICK-261207-pbv

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "`node meta/backendDiCeilings.cjs` exits 0 and prints its PASS line. No baseline entry is added and no gate code changes: meta/backendDiCeilings.cjs and meta/backendDiCeilings/*.json are byte-identical to HEAD"
    - "installStateEntry.test.ts runs all 11 cases with the same names, steps and expectations, with zero module mocks. installed.json and library.json are real files under a temp AppPaths root, reached through ManagerDeps.paths"
    - "gamePageLibraryRefetch.test.tsx still mounts the real GamePage default export and runs Test 1 plus the four Test 2 rows (5 tests) with zero module mocks. getGameInfo calls are observed through window.api"
    - "The rewritten frontend test still catches its defect: with `amazon.library` removed from GamePage's refetch dependency list, the nile/amazonLibrary row fails and the epic, gog and steam rows pass"
    - "Every other frontend suite that names a png, svg?url or sanitize-html specifier still passes after the moduleNameMapper change (15 suites, all PASS at plan time on Windows)"
    - "No production source file changes. The one allowed exception is the documented LaunchOptionSelector import-path fallback in Task 2"
  artifacts:
    - path: "src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts"
      provides: "90.3-11 installState entry/stored-entry cases reached only through ManagerDeps (paths, stores, requestRustInvoke, signIn)"
    - path: "src/frontend/__mocks__/assetUrlStub.js"
      provides: "CJS stand-in for image-asset and ?url imports (default export: a fixed URL string)"
    - path: "src/frontend/__mocks__/sanitizeHtmlStub.js"
      provides: "CJS identity stand-in for sanitize-html, which jest cannot load (htmlparser2 12 is ESM-only)"
    - path: "src/frontend/jest.config.js"
      provides: "three new moduleNameMapper entries (svg?url, raster images, sanitize-html)"
    - path: "src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx"
      provides: "GamePage library-refetch cases observing getGameInfo through the window.api proxy"
  key_links:
    - from: "src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts"
      to: "src/backend/storeManagers/nile/library.ts"
      via: "deps.paths -> deriveNilePaths(paths).nileInstalled / .nileLibrary (real files the test writes)"
      pattern: "deriveNilePaths\\("
    - from: "src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts"
      to: "src/backend/storeManagers/nile/user.ts"
      via: "NileUser.isLoggedIn reads stores.nile.configStore.get_nodefault('userData')"
      pattern: "get_nodefault"
    - from: "src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx"
      to: "src/frontend/helpers/index.ts"
      via: "getGameInfo helper is window.api.getGameInfo(appName, runner); the proxy records it"
      pattern: "getGameInfo"
    - from: "src/frontend/jest.config.js"
      to: "src/frontend/__mocks__/assetUrlStub.js"
      via: "moduleNameMapper entries for \\.svg\\?url$ and \\.(png|jpe?g|gif|webp)$"
      pattern: "assetUrlStub"
---

<objective>
Get `node meta/backendDiCeilings.cjs` (the pre-push hook) green again. Remove every module mock from the
two tests it flags: installStateEntry.test.ts (6) and gamePageLibraryRefetch.test.tsx (5). Each test must
keep asserting the same behaviour, with the same cases and expectations, and must pass.

Purpose: the jestMock section of the gate is a shrink-only ratchet. New test files carry no baseline entry,
so the fix is to remove the mocks. Adding baseline entries or widening the gate is forbidden. Each test
reaches its code under test through a seam the code already exposes:
- Backend: ManagerDeps (`paths`, `stores`, `requestRustInvoke`, `signIn`), the same way the sibling
  installEndDiagnostics.test.ts reaches it with zero mocks.
- Frontend: `window.api`, which the test already installs, plus the frontend jest config's
  `moduleNameMapper`. The mapper is how this repo already handles imports jest cannot load
  (svgReactStub for `?react`, and styleStub for scss, which quick 261117-omv added for this same ratchet).

No production seam is needed. The only production edit allowed is a conditional, behaviour-free
import-path narrowing in GamePage (Task 2 fallback). Take it only if the Settings components barrel will
not load under jest, and record why in the SUMMARY.

Output: two rewritten test files, two new `.js` jest stubs, three new mapper entries.
Do NOT push. The orchestrator pushes afterwards.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md

Sibling pattern to copy (zero module mocks, every collaborator through ManagerDeps):
@src/backend/storeManagers/nile/__tests__/installEndDiagnostics.test.ts

Files under change (read each once):
@src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts
@src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
@src/frontend/jest.config.js

Facts already established at plan time (do not re-derive):
- Gate counter (meta/backendDiCeilings.cjs `countJestMock`, about lines 366-407) counts only calls of
  jest.mock / doMock / setMock / unstable_mockModule and aliases destructured from `jest`, via the TS AST.
  Comments never count. `jest.spyOn`, `jest.fn`, `jest.clearAllMocks` and `jest.mocked` are NOT counted.
  At plan time the gate's only two failures were these two files.
- Nile paths: `deriveNilePaths(paths)` in src/backend/storeManagers/nile/constants.ts gives
  `<appFolder>/nile_config/nile/{installed.json,library.json}`. library.ts reads both through `this.deps.paths`.
- `createTestAppPaths(root)` (src/backend/testUtils/testAppPaths.ts) returns a full AppPaths under `root`
  and creates nothing on disk.
- `NileUser.isLoggedIn(deps)` (src/backend/storeManagers/nile/user.ts:315) is
  `deps.stores.nile.configStore.get_nodefault('userData') || false`.
- Shortcut helpers (src/backend/humbleshortcuts/shortcuts.ts:292-331: addShortcuts, removeShortcuts,
  removeNonSteamGame) reach Rust only via `deps.requestRustInvoke`. The test host default
  (src/backend/testUtils/testHostServices.ts:29-44) resolves `undefined` for those channels.
- nile `setup()` (src/backend/storeManagers/nile/setup.ts:98-130) returns `{ blockingFailures: 0 }` early
  when `fetchFuelJSON` finds no `fuel.json` under the install path. `install()` calls it only when
  `isWindows` (games.ts:344).
- `getFileSize` (src/backend/utils.ts:120) is the pure `filesize` formatter, exported from 'backend/utils'.
- Real `applySignInVerdict`: the spied runRunnerCommand never calls `onOutput`, so the sync classifies as
  `unknown` and the verdict is `unchanged`. It reads and writes no store, and it runs inside refreshNile's
  try/catch.
- Frontend `getGameInfo(appName, runner)` is `window.api.getGameInfo(appName, runner)`.
  `getInstallInfo` is `window.api.getInstallInfo(...)` (src/frontend/helpers/index.ts:78-103).
- sanitize-html 2.18.0 depends on htmlparser2 12.0.0, which is `"type": "module"` (ESM-only), so no jest
  suite can load the real package.
- jest-resolve gives every specifier mapped to one stub file the same module ID
  (`getModuleID` -> `_getMockPath`). An explicit jest.mock of a mapped specifier is still honoured, because
  registration and lookup both compute that same ID. But two different specifiers mapped to ONE file share
  a factory. AboutDialog.test.tsx explicitly mocks both `frontend/assets/gamelib-icon.png` and
  `../index.scss`, so image assets must NOT be mapped to the existing styleStub.ts.
- meta/genI18nGateScope.ts:166 counts only `.ts`/`.tsx`. A new `.js` stub under src/frontend therefore
  needs no i18nForkTouchedFiles.json / i18nGateScope.json bookkeeping. A `.ts` stub would.
- The frontend jest transform matches only `\.tsx?$`, so `.js` stubs must be plain CommonJS.
- Baseline at plan time on this Windows machine: both target suites PASS (backend 11 tests, frontend 5).
  So do the 15 regression suites listed in Task 2's verify.
</context>

<tasks>

<task type="auto">
  <name>Task 1: installStateEntry.test.ts — replace six module mocks with ManagerDeps seams and real temp files</name>
  <files>src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts</files>
  <action>
Rewrite the file so it declares no module mock, following installEndDiagnostics.test.ts in the same
directory. Change only the fixture plumbing. All 11 `it` cases keep their names, steps and `expect` calls.
Replace each mock with the seam the code already takes:

1. graceful-fs mock (installed.json and library.json served from memory) becomes real files.
   - At module scope, create a temp root with mkdtempSync(join(tmpdir(), 'gamelib-nile-entry-')), using
     node:fs, node:os and node:path.
   - Set `PATHS = createTestAppPaths(ROOT)` (import from 'backend/testUtils/testAppPaths') and
     `NILE = deriveNilePaths(PATHS)` (import from '../constants').
   - In beforeAll, mkdirSync(NILE.nileConfigPath, { recursive: true }). In afterAll,
     rmSync(ROOT, { recursive: true, force: true }).
   - Delete the `mockInstalledFile` and `mockLibraryFile` variables. Add two helpers, `writeInstalled(records)`
     and `writeLibrary(rows)`, that writeFileSync JSON.stringify(...) to NILE.nileInstalled and NILE.nileLibrary.
   - Turn every former assignment to the installed variable into a writeInstalled call. That covers
     beforeEach, `refreshed()`, the runRunnerCommand spy's install and uninstall branches, and the case bodies.
   - beforeEach writes an empty installed list and a library of libraryRow(ID) and libraryRow(OTHER).
   - Pass `paths: PATHS` to BOTH createTestManagerDeps calls in build().

2. The `../setup` mock goes away. Change INSTALL_PATH from the hardcoded Windows string to
   join(ROOT, 'games', 'Entry'), a directory that is never created.
   - On Windows, install() now runs the real setup(). Its fetchFuelJSON finds no fuel.json under that path,
     so setup takes its existing early return with zero failures. This is hermetic on every machine.
   - Elsewhere, install() skips setup() through its isWindows gate.
   - INSTALLED_FIELDS keeps referencing INSTALL_PATH, so the expectations keep their shape.
   - Delete the `setup` import and the beforeEach line that scripted it.

3. The `backend/utils` mock goes away. Import the real getFileSize from 'backend/utils' and set
   INSTALLED_FIELDS.install.install_size to getFileSize(1234), the installedRecord size. The assertion is
   unchanged: install_size is the formatted installed.json size.

4. The `../user` mock goes away.
   - Add `get_nodefault` to the nile configStore stub in build(). Make it a plain function, not jest.fn:
     the jest config sets resetMocks. It returns a truthy object for the key 'userData' and undefined for
     every other key. NileUser.isLoggedIn reads exactly that.
   - Delete the NileUser import and the beforeEach line that scripted isLoggedIn.

5. The `backend/signInProbe/verdict` mock goes away, and the real verdict runs.
   - It is `unchanged` here, it touches no store, and it sits inside refreshNile's catch. Nothing asserted
     depends on it.
   - If, and only if, the real path breaks a case, inject a `signIn` override into the library manager's
     createTestManagerDeps call. Never reintroduce a module mock.

6. The `backend/humbleshortcuts/shortcuts` mock goes away.
   - Uninstall's removeShortcuts and removeNonSteamGame reach Rust only through deps.requestRustInvoke.
     The createTestManagerDeps host default resolves undefined for those channels.
   - Keep `jest.spyOn(game, 'addShortcuts')`.
   - The uninstall case's events expectation (store.set then send:refreshLibrary) is unaffected: those
     helpers never call sendFrontendMessage.

Keep jest.spyOn(mgr, 'runRunnerCommand'), jest.clearAllMocks() in refreshed() and the logger transport
binding. The gate counts none of them.

Rewrite the header docstring to describe what is real now, mirroring installEndDiagnostics.test.ts's
"No module is mocked" paragraph:
- installed.json and library.json are real files under a temp AppPaths root, reached through
  ManagerDeps.paths.
- sign-in comes from stores.nile.configStore.
- the shortcut helpers reach Rust through deps.requestRustInvoke.
- setup() on Windows finds no fuel.json under the never-created install path.
- runRunnerCommand is spied, so no binary is spawned and the fake-HOME rule does not apply.

Keep the 90.3-11 lead paragraph. Make no other change, and do not touch any production file.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|●" | tail -40</automated>
    <automated>node meta/backendDiCeilings.cjs 2>&1 | grep -c installStateEntry</automated>
    <automated>npx prettier --check src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts</automated>
    <automated>npx eslint src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts 2>&1 | tail -15</automated>
  </verify>
  <done>
- The jest run shows `PASS Backend ...installStateEntry.test.ts` and `Tests: 11 passed, 11 total`.
- The gate grep prints 0: the file is no longer a violation. The frontend file's violation still prints
  until Task 2.
- prettier exits 0 and eslint reports 0 errors.
- All 11 cases keep their original names and expect calls, and only fixture plumbing changed.
- `git diff --stat` shows only this test file.
  </done>
</task>

<task type="auto">
  <name>Task 2: gamePageLibraryRefetch.test.tsx — observe getGameInfo through window.api; resolve asset and sanitize-html imports through moduleNameMapper</name>
  <files>src/frontend/__mocks__/assetUrlStub.js, src/frontend/__mocks__/sanitizeHtmlStub.js, src/frontend/jest.config.js, src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx</files>
  <action>
**Part A: jest config seam.** This is test infra only. It follows the existing moduleNameMapper precedent
in src/frontend/jest.config.js, where quick 261117-omv's scss entry says it exists because the jestMock
ratchet counts per-test mocks.

- Create src/frontend/__mocks__/assetUrlStub.js as plain CommonJS. It exports an object with
  `__esModule: true` and a `default` that is a fixed URL-like string, so a default import yields a string
  the way vite's image and ?url imports do. Its header comment says:
  - it stands in for raster-image and `?url` asset imports.
  - it is `.js` because the frontend transform only handles .ts/.tsx, and because the i18n scope generator
    (meta/genI18nGateScope.ts) counts only .ts/.tsx, so a .js stub needs no i18n artifact bookkeeping.
  - every specifier mapped to it shares one jest module ID. A suite that explicitly mocks two different
    asset specifiers with different factories would therefore see one value. No suite does today.
- Create src/frontend/__mocks__/sanitizeHtmlStub.js as plain CommonJS. It exports `__esModule: true` and
  a `default` identity function that returns its first argument. Its header comment says:
  - sanitize-html 2.18 requires htmlparser2 12, which is ESM-only, so jest cannot load the real package.
  - this stub does NOT sanitize.
  - its only caller is GameChangeLog, opened from InstallTab/WhatsNewLink, and no suite asserts
    sanitisation. The identity is what the removed per-test mock returned.
- In src/frontend/jest.config.js, add three moduleNameMapper entries after the two existing ones. Keep the
  `?react` entry first so those specifiers still resolve to svgReactStub.
  - `'\\.svg\\?url$'` and `'\\.(png|jpe?g|gif|webp)$'` map to '<rootDir>/src/frontend/__mocks__/assetUrlStub.js'.
  - `'^sanitize-html$'` maps to '<rootDir>/src/frontend/__mocks__/sanitizeHtmlStub.js'.
  - Add a short comment in the style of the scss entry. It cites quick 261207-pbv and says why the targets
    are separate files and not styleStub.ts. jest-resolve gives every specifier mapped to one file a shared
    module ID, and AboutDialog.test.tsx explicitly mocks both a png and a .scss.
- Suites that already explicitly mock these specifiers keep their factories: AboutDialog, the NavShell
  trio, StoreSearchRow and StoreSearchScreen. Their gate counts do not change. Do not edit them or their
  baseline entries.

**Part B: rewrite the test.**

- Delete all five module mocks: the virtual gamelib_card.svg?url mock, StoreLogos, sanitize-html, the
  Settings components barrel (it now loads for real, since its png resolves through the mapper) and
  frontend/helpers.
- The real frontend helpers call window.api, and the test already installs `apiProxy` as window.api in
  beforeEach.
  - In the proxy's get handler, before the default branch, add a `getGameInfo` branch. It pushes
    [appName, runner] onto the call log and returns the per-test impl.
  - getInstallInfo keeps resolving null through the default branch. You may make that branch explicit for
    readability.
- Rename mockGetGameInfoCalls and mockGetGameInfoImpl to drop the `mock` prefix, which only jest.mock
  factory hoisting needed. Keep them plain variables and functions, not jest.fn, because the frontend
  config sets resetMocks. Update their comment to match.
- Rewrite the header docstring:
  - no module is mocked.
  - getGameInfo is observed through window.api, because the helper is a thin wrapper over it.
  - asset and sanitize-html imports resolve through the frontend jest config's moduleNameMapper.
  - keep the quick 261207-hqh lead and the control-rows explanation.
- Test 1 and the four Test 2 rows keep their names, steps and expectations.

**Fallback.** Take this only if the real Settings components barrel still fails to load after Part A.
- In src/frontend/screens/Game/GamePage/index.tsx, point the LaunchOptionSelector import at the
  component's own module, 'frontend/screens/Settings/components/LaunchOptionSelector'. The barrel only
  re-exports its default (index.ts:42), so this is the same component and only the import path changes.
- Record in the SUMMARY why it was needed, and add that file to the prettier and eslint checks below.
- Never add a mapper for a TypeScript module, and never reintroduce a module mock.

**Mutation check.** This proves the rewritten test still catches the defect it was written for.
1. With Edit, delete the `amazon.library,` line from the dependency list of GamePage's refetch useEffect,
   the one listing status, gog.library, epic.library, amazon.library, steam.library and isMoving.
2. Run the suite. The nile/amazonLibrary row of Test 2 must FAIL, while the legendary, gog and steam rows
   and Test 1 pass.
3. Restore the line with Edit. Never use `git checkout -- <file>` for this, because the husky
   post-checkout hook runs pnpm install.
4. Afterwards, `git diff -- src/frontend/screens/Game/GamePage/index.tsx` must be empty, or show only the
   fallback import change if you took it.
5. Record the mutation result (which rows failed) in the SUMMARY.
  </action>
  <verify>
    <automated>npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx src/frontend/screens/StoreSearch/__tests__/StoreSearchRow.test.tsx src/frontend/screens/StoreSearch/__tests__/StoreSearchScreen.test.tsx src/frontend/components/UI/AboutDialog/__tests__/AboutDialog.test.tsx src/frontend/components/UI/CachedImage/__tests__/index.test.tsx src/frontend/components/UI/NavShell/__tests__/destinationCoverage.test.tsx src/frontend/components/UI/NavShell/__tests__/NavShell.test.tsx src/frontend/components/UI/NavShell/__tests__/StoresPanel.test.tsx src/frontend/customThemes/__tests__/applyTheme.test.ts src/frontend/customThemes/__tests__/customTheme.test.ts src/frontend/customThemes/__tests__/validate.test.ts src/frontend/screens/Accessibility/ThemeEditor/__tests__/GradientField.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Settings/components/SettingsModal/__tests__/SettingsModalHeader.test.tsx src/frontend/screens/StoreSearch/__tests__/storeSearchSession.test.ts src/frontend/screens/StoreSearch/__tests__/useDebouncedStoreSearch.test.ts 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|●" | tail -40</automated>
    <automated>node meta/backendDiCeilings.cjs</automated>
    <automated>git diff --quiet -- meta/backendDiCeilings.cjs meta/backendDiCeilings && echo gate-untouched</automated>
    <automated>npx prettier --check src/frontend/__mocks__/assetUrlStub.js src/frontend/__mocks__/sanitizeHtmlStub.js src/frontend/jest.config.js src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx</automated>
    <automated>npx eslint src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx 2>&1 | tail -15</automated>
  </verify>
  <done>
- The jest run shows `Test Suites: 16 passed, 16 total`. That is the refetch suite (5 tests) plus the 15
  regression suites, all of which were PASS at plan time.
- `node meta/backendDiCeilings.cjs` exits 0 and prints its `backend-di-ceilings: PASS` line.
- `gate-untouched` prints.
- prettier exits 0 over the four written paths, plus GamePage/index.tsx if the fallback was taken.
- eslint reports 0 errors.
- The mutation check failed the nile row as described, and GamePage/index.tsx is back to HEAD (or holds
  only the documented fallback import change).
- `git diff --stat` shows only the files in this task, plus the Task 1 file.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| none new | Test-only change. No runtime input, IPC, network or credential path is added or altered. The frontend jest config change affects the Frontend jest project only, never the built app. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-pbv-01 | Tampering | gamePageLibraryRefetch.test.tsx (vacuous rewrite) | medium | mitigate | Task 2 mutation check: removing `amazon.library` from GamePage's refetch dependencies must fail the nile row. Test 1 still asserts every recorded call is ['kib','nile'], so a stray window.api caller cannot pad the count unnoticed. |
| T-pbv-02 | Tampering | installStateEntry.test.ts (vacuous rewrite) | medium | mitigate | Every case keeps its positive INSTALLED_FIELDS / NOT_INSTALLED_FIELDS assertions over real installed.json contents. If the files were not read, the installed cases would fail, not pass. |
| T-pbv-03 | Tampering | src/frontend/jest.config.js global moduleNameMapper | medium | mitigate | Separate stub files, so no module ID is shared with styleStub.ts (AboutDialog mocks both png and scss). The 15 suites that name these specifiers re-run and must all PASS (Task 2 verify). |
| T-pbv-04 | Elevation of Privilege | backend-di-ceilings ratchet | high | mitigate | No baseline entry is added and the gate is not widened. `git diff --quiet -- meta/backendDiCeilings.cjs meta/backendDiCeilings` is a verify step. |
| T-pbv-05 | Information Disclosure | sanitizeHtmlStub.js (identity, does not sanitize) | low | accept | Jest-only. The production bundle never resolves the mapper. The real package cannot load under jest anyway (ESM-only htmlparser2), and the header comment states it does not sanitize. |
| T-pbv-06 | Denial of Service | temp dir from installStateEntry.test.ts | low | mitigate | afterAll removes it recursively with force. It holds synthetic fixture data only. |
| T-pbv-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package, so the legitimacy gate has nothing to check. |
</threat_model>

<verification>
Run in this order from the checkout root:
1. `node meta/backendDiCeilings.cjs` exits 0 with its PASS line (the pre-push failure is gone).
2. Run both target suites together, filtered:
   `npx jest --selectProjects Backend Frontend --runTestsByPath src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|●" | tail -40`.
   Expect 2 suites passed and 16 tests passed. Many unrelated suites are red locally on Windows (see
   memory). Judge only these two and Task 2's named regression list.
3. `npx prettier --check` over exactly the written paths (per task), plus eslint 0 errors on the TS files.
   The `.js` stubs and jest.config.js are eslint-ignored. prettier sees all five written paths, as
   confirmed with --file-info at plan time.
4. `git diff --stat` lists only files_modified, plus GamePage/index.tsx if the documented fallback was taken.
5. Housekeeping, not a gate: `graphify update .` (AST-only; graphify-out is gitignored).
Do not push.
</verification>

<success_criteria>
- The pre-push gate `node meta/backendDiCeilings.cjs` passes without any baseline or gate edit.
- Both tests run with zero module mocks. They keep every case and expectation, and they pass.
- The frontend test is proven non-vacuous by the mutation check.
- No regression in the 15 frontend suites that name the newly mapped specifiers.
- No production code change beyond the optional, documented import-path fallback.
</success_criteria>

<output>
Create `.planning/quick/261207-pbv-remove-jest-mock-from-the-two-amazon-tes/261207-pbv-SUMMARY.md` when done.
It must record:
- which seam replaced each of the 11 removed mocks.
- whether the Settings-barrel fallback was needed.
- the mutation-check result.
- the gate's PASS line.
</output>
