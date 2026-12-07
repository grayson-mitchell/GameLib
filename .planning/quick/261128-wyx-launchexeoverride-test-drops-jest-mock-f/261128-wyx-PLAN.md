---
phase: quick-261128-wyx
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts
autonomous: true
requirements:
  - "quick:261128-wyx"

estimate:
  tokens: 35000
  raw_tokens: 35000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "`src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts` makes zero module-mock calls of any of the four kinds `meta/backendDiCeilings.cjs` counts (mock, doMock, setMock, unstable_mockModule, including aliases destructured from jest), so `node meta/backendDiCeilings.cjs` exits 0. Nothing under `meta/backendDiCeilings/` changes and no `__mocks__` file is created"
    - "The suite still drives the real `NileGameManager.launch()` and keeps every assertion it had: the exact argv `launch --wine /usr/bin/wine --wine-prefix /prefix <id>` when no override is set, only nile 1.2.0 options plus the id positional for native, wine, crossover, toolkit and proton-without-UMU when all three exe sources are set, no exe token anywhere, exactly one `nile cannot launch a different executable` line naming each ignored value, and known-fix launchArgs after `--` behind the id"
    - "Every collaborator `launch()` calls reaches it through the ManagerDeps slice the `NileGameManager` constructor already takes, built by `createTestManagerDeps` overrides (`launcher`, `libraryManagers.nile.runRunnerCommand`, `requestRustInvoke`, `sendFrontendMessage`), plus instance spies on `getGameInfo`, `getSettings` and `isNative`. `src/backend/storeManagers/nile/games.ts` is not edited"
    - "The argv assertions do not depend on the host OS now that `backend/constants/environment` is real: `isNative()` is spied, `isWindows` only gates the `setupEnvVars` spread (its fake returns an empty object), and `isLinux` only gates the UMU branch, which wine, crossover and toolkit never reach and the proton row disables with `disableUMU: true`"
    - "The game-status update the launch sends (formerly hidden behind a module mock of `backend/utils`) now runs for real and is observed through the injected `sendFrontendMessage`"
    - "The file has zero eslint warnings (it had 8 `require-await`), is prettier-clean, and `pnpm codecheck` reports nothing in it"
  artifacts:
    - path: src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts
      provides: "The r52-D1 suite with no module mocks: collaborators injected through `createTestManagerDeps` and instance spies"
      contains: "createTestManagerDeps"
  key_links:
    - from: src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts
      to: src/backend/testUtils/testServices.ts
      via: "`createTestManagerDeps({ requestRustInvoke, launcher, libraryManagers, sendFrontendMessage })` passed to `new NileGameManager(GAME_ID, deps)`"
      pattern: "createTestManagerDeps\\("
    - from: src/backend/storeManagers/nile/games.ts
      to: src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts
      via: "`launch()` hands its argv to `this.deps.libraryManagers.nile.runRunnerCommand`, which the harness captures, and writes the ignored-exe line to the injected `logWriter.logWarning`"
      pattern: "runRunnerCommand"
---

<objective>
Rewrite `src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts` (added by quick 261128-r52, commit
0b8597d4b) so it makes no module-mock calls, without changing what it proves: an Amazon launch passes nile no exe
override and logs the ignored one.

Purpose: the pre-push `pnpm backend-di-ceilings` gate (`node meta/backendDiCeilings.cjs`) currently fails with
`new violation: src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts has 10 (jestMock) and no
baseline entry; remove it instead`, so main cannot be pushed. The ratchet is shrink-only and the fix it asks for is
removal, not a baseline entry.

Chosen DI approach: no new seam. `NileGameManager`'s constructor already takes every collaborator `launch()` touches
as a `Pick<ManagerDeps, ...>` slice. The suite already builds that slice with `createTestManagerDeps` overrides
(`launcher`, `libraryManagers.nile.runRunnerCommand`, `requestRustInvoke`) and spies `getGameInfo`, `getSettings` and
`isNative` on the instance. `src/backend/__tests__/runnerCallSites.test.ts` already constructs `NileGame` this way with
zero module mocks. The ten module mocks were defensive: none of the mocked modules is reached on the launch happy path
except through deps, and the real platform constants do not change the argv. So the ten mocks are deleted, the status
update they hid is observed through an injected `sendFrontendMessage`, and `games.ts` stays untouched.

Output: the rewritten suite, green; `node meta/backendDiCeilings.cjs` green; two commits.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts

Read these specific ranges only (do not re-read the whole files):
- `src/backend/storeManagers/nile/games.ts` lines 1-87 (imports, constructor deps slice) and 347-526 (`launch()`).
- `src/backend/__tests__/runnerCallSites.test.ts` lines 1-60: the zero-mock analog that builds `NileGame` from
  `createTestManagerDeps` and uses `jest.spyOn(game, ...)` (and `jest.spyOn` on an `import * as logger` namespace).
- `src/backend/testUtils/testServices.ts` lines 330-397: `createTestManagerDeps`. Any member not overridden is a test
  fake; `launcher` is `unscriptedMembers` (throws when an unscripted member is called), `sendFrontendMessage` and
  `appRuntime` default to test fakes.
- `src/backend/utils/compatibility_layers.ts` lines 134-149: `isUmuSupported` (`if (!isLinux) return false`, then
  proton-only, then `disableUMU`).
- `src/backend/utils.ts` lines 1164-1167: `sendGameStatusUpdate(deps, payload)` calls `deps.sendFrontendMessage`
  then `deps.appRuntime.events.emit`.
- `meta/backendDiCeilings.cjs` lines 1-65: what is counted. For test files only `jestMock` applies (moduleState and
  childProcess scan non-test backend files). Counted: each call of jest's mock, doMock, setMock and
  unstable_mockModule, including names destructured from jest. Comments never count. `jest.spyOn` and `jest.fn` are
  not counted. A zero-count file needs no shard entry, and a zero entry is itself a failure.

Facts measured while planning (2026-11-28, this Windows machine, current HEAD):
- The suite passes as it stands: 9 tests (`npx jest --selectProjects Backend --runTestsByPath <file>`, 1.6 s).
- `node meta/backendDiCeilings.cjs` fails on this file only.
- `npx eslint <file>` exits 0 with 8 warnings, all `@typescript-eslint/require-await`, at pre-change lines 135, 140,
  153, 154, 155, 156, 157, 158 (async arrows with no await in the harness fakes).
- `npx prettier --file-info <file>` reports `{ "ignored": false, "inferredParser": "typescript" }`, so the prettier
  check over it is real, not vacuous.
- CI is ubuntu-only and about 95 backend suites fail locally on Windows for environment reasons. Judge only this suite.
- The Bash tool here is Git Bash, so the verify commands are POSIX. To restore a file, use
  `git show HEAD:<path> > <path>`, not `git checkout -- <path>` (the husky post-checkout hook runs `pnpm install`).
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Delete the ten module mocks and prove the suite and the DI gate green, end to end</name>
  <files>src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts</files>
  <read_first>
    - src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts (whole file, already in context)
    - src/backend/storeManagers/nile/games.ts lines 347-526
    - src/backend/__tests__/runnerCallSites.test.ts lines 1-60
    - meta/backendDiCeilings.cjs lines 1-65
  </read_first>
  <action>
Delete the ten module-level mock blocks at the top of the file (pre-change lines 19-57), in this order:
`backend/logger`, `backend/dialog/dialog`, `i18next`, `backend/utils`, `backend/humbleshortcuts/shortcuts`,
`../setup`, `backend/storeManagers/storeManagerCommon/umuGameId`, `backend/launchrust/runner`,
`backend/storeManagers/storeManagerCommon/bestEffortKill` and `backend/constants/environment`. Nothing replaces them at
module level. Do not add a doMock, setMock or unstable_mockModule call, do not destructure any of jest's mock methods
into a local name (the gate counts those calls too), and do not create a `__mocks__` file anywhere. Each of those would
dodge the ratchet rather than satisfy it. Leave the imports and everything from `import NileGameManager from
'../games'` down as they are in this task. The import block now sits directly under the header doc comment.

Why each module can run for real (a check for you, not text to paste in):
- `backend/logger`: `launch()` logs globally only on a runner error (`logError`), which the harness never returns. The
  ignored-exe line goes to the injected `logWriter`. The backend jest project's `setupFiles` (jest.setupContainment.ts)
  points HOME and the XDG variables at a fake profile, so a real logger cannot touch the real profile.
- `backend/dialog/dialog` and `i18next`: reached only when `prepareLaunch` or `prepareWineLaunch` fails. Both harness
  fakes return success, and the dialog takes `this.deps` (test `dialogs`) anyway.
- `backend/utils`: `sendGameStatusUpdate(this.deps, ...)` calls `deps.sendFrontendMessage` and
  `deps.appRuntime.events.emit`, and `createTestManagerDeps` provides test fakes for both. Task 2 observes it.
- `backend/humbleshortcuts/shortcuts`, `../setup`, `backend/launchrust/runner`, `bestEffortKill`: not on the
  `launch()` path (shortcuts, install, `stop()`).
- `umuGameId`: `resolveLaunchUmuId` runs only when `isUmuSupported` is true, which needs Linux, a proton wine and
  `disableUMU` not true. The only proton row sets `disableUMU: true`.
- `backend/constants/environment`: `isNative()` is already spied per harness call (`opts.native`). `isWindows` also
  picks whether `launcher.setupEnvVars` is spread into `commandEnv`; that fake returns an empty object and the suite
  never asserts the env, so the argv is the same on win32, darwin and linux. `isLinux` (in `isUmuSupported`) is covered
  above. `getWineFlags` for wine, crossover and toolkit has no platform branch.

Rewrite the header doc comment's mock-strategy paragraph (pre-change lines 13-16, the one that begins by pointing at
`gog/__tests__/gogImportGame.test.ts`) so it says what is now true. No module is mocked (quick 261128-wyx: the
backend-di-ceilings jestMock ratchet admits no new site). Every collaborator `launch()` calls arrives through the
ManagerDeps slice the constructor takes, built with `createTestManagerDeps` overrides, which is the pattern
`src/backend/__tests__/runnerCallSites.test.ts` uses for NileGame, plus instance spies on `getGameInfo`, `getSettings`
and `isNative`. The project's `resetMocks: true` is why every fake and spy is created inside `launchHarness()`. The
host platform does not move the argv, for the `isNative`/`isWindows`/`isLinux` reasons above, in one or two sentences.
Keep the first two paragraphs (the r52-D1 statement and the live-failure account) and the third, which says the suite
drives `launch()` and parses the argv. Write it as plain prose: "no module mocks" is fine, but do not spell a jest mock
method followed by an open parenthesis. The gate ignores comments; that wording keeps a grep of the file honest.

If a test goes red once the mocks are gone, find the real module that is now reached and inject it through deps: add a
`createTestManagerDeps` override, or `jest.spyOn` on an imported module namespace as runnerCallSites.test.ts does with
`import * as logger from 'backend/logger'`. `jest.spyOn` is not counted. Never put a module mock back and never add a
shard entry. Edit `games.ts` only if a collaborator genuinely cannot be reached through its deps. In that case add it to
the constructor's `Pick<ManagerDeps, ...>` slice following the existing pattern, add that path to this plan's
`files_modified` in the SUMMARY, and record it as a deviation.

Commit as `test(quick-261128-wyx): launchExeOverride drives nile launch through ManagerDeps with no module mocks`,
ending with the `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts && node meta/backendDiCeilings.cjs && npx prettier --check src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts && test -z "$(git status --porcelain meta/backendDiCeilings src/backend/storeManagers/nile/games.ts)" && test -z "$(git status --porcelain --untracked-files=all -- ':(glob)src/**/__mocks__/**')"</automated>
  </verify>
  <done>
The suite reports 9 passed, with the same test names and assertions as before. `node meta/backendDiCeilings.cjs` exits
0. `git status` shows no change under `meta/backendDiCeilings/`, none to `src/backend/storeManagers/nile/games.ts` and
no new or modified `__mocks__` path under `src/`. The existing tracked `src/backend/__mocks__` and
`src/frontend/__mocks__` files stay untouched. The header comment describes the no-module-mock strategy. Committed.
  </done>
</task>

<task type="auto">
  <name>Task 2: Observe the real status update through the injected sendFrontendMessage, clear the 8 lint warnings, run the full battery</name>
  <files>src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts</files>
  <read_first>
    - src/backend/testUtils/testServices.ts lines 330-397
    - src/backend/utils.ts lines 1164-1167
  </read_first>
  <action>
Inject the status-update collaborator that the `backend/utils` module mock used to swallow. In `launchHarness()`, create
`const sent = jest.fn()` and pass it to `createTestManagerDeps` as `sendFrontendMessage: sent as never`, beside the
existing `requestRustInvoke`, `launcher` and `libraryManagers` overrides. Add `sent` to the harness's return object. In
the `'none set: argv is launch, the options, the id (the harness proof)'` test only, add one assertion after the
existing ones: `sent` was called with `'gameStatusUpdate'` and `expect.objectContaining({ appName: GAME_ID, runner:
'nile', status: 'playing' })`. That shows the real `sendGameStatusUpdate` ran through the deps seam. Do not change,
loosen or remove any existing assertion. Leave `appRuntime` at its `createTestManagerDeps` default.

Clear the 8 `@typescript-eslint/require-await` warnings (pre-change lines 135, 140 and 153-158). Each is an async arrow
with no await inside a harness fake. Make each a plain arrow that returns `Promise.resolve(<same value>)`, as
runnerCallSites.test.ts writes its fakes. That covers the `runRunnerCommand` `jest.fn`, the `requestRustInvoke`
function (every return becomes a `Promise.resolve(...)`, including the final `undefined`; keep the `as never` cast)
and the six `launcher` fakes (`prepareLaunch`, `setupWrapperEnvVars`, `setupEnvVars`, `getKnownFixesEnvVariables`,
`setupWrappers`, `prepareWineLaunch`). The resolved values and the typed parameters stay exactly as they are. Make no
other edits.

Then run the full battery below. If `pnpm codecheck` exits non-zero, the task still passes only when nothing in its
output names `launchExeOverride.test.ts` and the same errors appear without this change. Record that in the SUMMARY
rather than fixing unrelated files. Afterwards run `graphify update .` to refresh the local code graph. It is
gitignored, so it is not committed and does not gate the task.

Commit as `test(quick-261128-wyx): launchExeOverride observes the real status update through deps and lints clean`,
ending with the `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` trailer.
  </action>
  <verify>
    <automated>npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts && node meta/backendDiCeilings.cjs && npx eslint --max-warnings 0 src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts && pnpm codecheck && npx prettier --check src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts && test -z "$(git status --porcelain meta/backendDiCeilings src/backend/storeManagers/nile/games.ts)"</automated>
  </verify>
  <done>
The suite passes, 9 tests, and the harness-proof test also asserts the `gameStatusUpdate` / `playing` message through
the injected `sendFrontendMessage`. `node meta/backendDiCeilings.cjs` exits 0. `npx eslint --max-warnings 0` on the
file exits 0 with 0 warnings, down from 8. `pnpm codecheck` is clean, or at least reports nothing in this file (see the
action). Prettier passes on the file. Nothing under `meta/backendDiCeilings/` and nothing in `games.ts` changed.
Committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| test process -> host profile | Real backend modules (the logger in particular) now load inside the jest worker instead of being mocked |
| commit -> shrink-only ratchet | The DI gate holds only if the fix removes the sites instead of moving or admitting them |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-wyx-01 | Tampering | `meta/backendDiCeilings/*.json`, `__mocks__` files, aliased jest mock methods | medium | mitigate | Both verify blocks assert `git status --porcelain meta/backendDiCeilings` is empty. Task 1 also asserts no new `__mocks__` path. The gate itself counts destructured aliases. The action forbids every evasion route. |
| T-261128-wyx-02 | Information disclosure | real `backend/logger` in the jest worker | low | accept | The backend jest project's `setupFiles` (`src/backend/jest.setupContainment.ts`) points HOME, USERPROFILE, APPDATA, LOCALAPPDATA and XDG_* at a fake profile for every backend suite before its imports run. The launch happy path logs globally only on a runner error, which the harness never returns. Nothing is spawned. |
| T-261128-wyx-03 | Repudiation | assertions weakened while rewriting | low | mitigate | Neither task may change, loosen or remove an existing assertion, and both `<done>` blocks pin 9 passing tests by name. Task 2 only adds an assertion. |
| T-261128-wyx-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added. The plan touches one test file and runs only existing tooling. |
</threat_model>

<verification>
- `npx jest --selectProjects Backend --runTestsByPath src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts`: 9 passed.
- `node meta/backendDiCeilings.cjs`: exit 0 (the unrestricted run, the same command the pre-push hook's `pnpm backend-di-ceilings` uses).
- `npx eslint --max-warnings 0 src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts`: exit 0.
- `pnpm codecheck`: clean, or nothing reported in the touched file.
- `npx prettier --check src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts`: passes. The path is not prettier-ignored (checked with `--file-info`).
- `git diff --stat HEAD~2 -- meta/ src/backend/storeManagers/nile/games.ts` is empty, and the two commits touch only the test file.
</verification>

<success_criteria>
- The suite makes zero module-mock calls and the DI ceilings gate passes, with no baseline entry added.
- The same r52-D1 assertions hold: no exe override reaches nile under any of the five launch shapes, and exactly one log line names the ignored values.
- Collaborators are injected through `NileGameManager`'s existing ManagerDeps constructor slice. No production file changed.
- The touched file lints with 0 warnings, typechecks, and is prettier-clean.
</success_criteria>

<output>
Create `.planning/quick/261128-wyx-launchexeoverride-test-drops-jest-mock-f/261128-wyx-SUMMARY.md` when done
</output>
