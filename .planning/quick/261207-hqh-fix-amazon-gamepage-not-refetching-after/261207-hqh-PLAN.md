---
phase: quick-261207-hqh
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
  - .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md
autonomous: true
requirements:
  - QUICK-261207-hqh

estimate:
  tokens: 45000
  raw_tokens: 45000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "An open game page for an Amazon (runner `nile`) game refetches `getGameInfo` when the Amazon library store changes, so the page flips from Install to Play when the post-install library refresh lands"
    - "The page's refetch watch now covers all four store libraries (epic, gog, amazon, steam); a regression in any one of them fails the new test"
    - "The new test is red on the unfixed `index.tsx` for the `nile` row only (1 failed, 4 passed) and green after the fix (5 passed)"
    - "Both effects in `GamePageContent` that list `epic.library` and `gog.library` now also list `amazon.library`"
    - "The todo lives in `.planning/todos/completed/` with a Resolution section, and is gone from `.planning/todos/pending/`"
  artifacts:
    - path: src/frontend/screens/Game/GamePage/index.tsx
      provides: "`useAmazonAccount()` subscription and `amazon.library` in the `updateGameInfo` and `updateConfig` effect dependency arrays; GAP-17 comment updated"
    - path: src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
      provides: "jsdom mount of the real GamePage default export; asserts a library change for each of the four stores triggers a `getGameInfo` refetch"
    - path: .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md
      provides: "the closed todo with its Resolution section and the owed Windows live check"
  key_links:
    - from: src/frontend/screens/Game/GamePage/index.tsx
      to: src/frontend/state/accountHooks.ts
      via: "`useAmazonAccount()` returns `library: lib.amazonLibrary`; the effect deps read `amazon.library`"
    - from: src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx
      to: src/frontend/screens/Game/GamePage/index.tsx
      via: "`useLibraryState.setState({ amazonLibrary })` -> `amazon.library` identity change -> `updateGameInfo` effect -> mocked `getGameInfo`"
---

<objective>
Make an open Amazon game page notice that the Amazon library changed, so it refetches `getGameInfo` and shows the
game as installed when an install finishes. Today `GamePageContent` subscribes to the epic, gog and steam accounts only,
so the post-install `[Nile] Refreshing library...` lands in the store and the page's local `gameInfo` is never
refetched (todo 2026-12-07-amazon-game-page-not-updated-after-install; the Steam case was fixed the same way under
GAP-17).

Purpose: close the stale-Install-view defect for Amazon, and leave a behavioural test that watches all four store
libraries so the next store added cannot be missed the way Amazon was.
Output: a one-subscription, two-dependency-array change in `GamePage/index.tsx`, one new jsdom test, and the todo moved
to `completed/`.

Scope note: this is a single-layer renderer change (one component), so there is no multi-layer tracer slice to split
out; the test-first ordering below is the proof path. Out of scope: the todo's "Optional follow-up" (refresh the library
before the `done` status is sent). It is a backend ordering change with its own risk; the Resolution section records it
as still open.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-12-07-amazon-game-page-not-updated-after-install.md
@src/frontend/screens/Game/GamePage/index.tsx
@src/frontend/state/accountHooks.ts
@src/frontend/screens/Game/GamePage/components/__tests__/AppleWikiInfo.bridgeRouteRefetch.test.tsx
@src/frontend/screens/Game/GamePage/__tests__/gamePageGate.test.tsx

Facts established while planning (do not re-derive):

- No existing test mounts `GamePageContent`, and none asserts a `steam.library` or `gog.library` refetch. The closest
  patterns are `AppleWikiInfo.bridgeRouteRefetch.test.tsx` (jsdom mount, push into `useLibraryState`, count backend
  calls, `resetAllStores()` in `afterEach`) and `gamePageGate.test.tsx` (module-mocking `frontend/helpers` with
  `mock`-prefixed plain functions, because the Frontend jest project sets `resetMocks: true` and a `jest.fn`
  implementation would be wiped before each test).
- A throwaway probe was run at planning time (then deleted) against the real `GamePage` default export, router state
  seeded with a `nile` game. Result: after mount `getGameInfo` had been called once; a change to `amazonLibrary` left
  the count at 1 (the bug); then a change to `gogLibrary` took it to 2 and to `steamLibrary` to 3. So the harness below
  works and the amazon row is genuinely red on the current source.
- The mount needs these module-level stubs, all verified in the probe: the vite `?url` asset
  `frontend/assets/gamelib_card.svg?url` (virtual mock returning a string, as in `StoreSearchRow.test.tsx`);
  `frontend/components/UI/StoreLogos` (default export returning null; it imports raw svg and png assets jest cannot
  transform); `sanitize-html` (ESM-only, mock default export as identity); `frontend/screens/Settings/components`
  (only `LaunchOptionSelector` is used by GamePage; the real barrel drags in the whole Settings screen and a png);
  and `frontend/helpers` as a partial mock (spread `jest.requireActual('frontend/helpers')`, override `getGameInfo` and
  `getInstallInfo`).
- `hasStatus` already re-syncs from the `gameInfo` prop (GAP-17-BOTTLE-INSTALL-DONE-DESYNC), so once `GamePage` refetches
  and sets a new `gameInfo` the status and button follow. No change is needed in `hasStatus.ts`.
- The `updateConfig` effect also lists `gameInfo` as a dependency, so the `amazon.library` entry added there is parity
  with `gog.library` and `epic.library` (as the todo asks) rather than separately observable; the `updateGameInfo` effect
  carries the behavioural proof.
- The todo file is UNTRACKED (`??` in `git status`), so `git mv` would fail on it. Use a plain `mv`.
- `.planning/**` is prettier-ignored (`npx prettier --file-info` reports `ignored: true`), so no prettier check is carried
  for the markdown paths. Both `src/frontend` paths are not ignored.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Add the GamePage library-refetch test and prove the Amazon row is red</name>
  <files>src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx</files>
  <behavior>
    - Test 1 (non-vacuity): mounting a `nile` game page through the real default export calls `getGameInfo` at least once, every call with `('kib', 'nile')`. Without this, the table below could pass or fail for the wrong reason.
    - Test 2 (table, four rows `legendary`/`epicLibrary`, `gog`/`gogLibrary`, `nile`/`amazonLibrary`, `steam`/`steamLibrary`): after mount settles, replacing that store's library with a fresh array containing a fresh entry makes `getGameInfo` be called more times than before, and the latest call is `('kib', 'nile')`.
    - On the unfixed `index.tsx` the `nile` row fails and the other three rows plus Test 1 pass.
  </behavior>
  <action>
Create `src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx`, following `AppleWikiInfo.bridgeRouteRefetch.test.tsx` for the jsdom setup and `gamePageGate.test.tsx` for the `frontend/helpers` mock. This implements brief item 3 (a library update for the `nile` runner triggers a `getGameInfo` refetch), widened to a four-store table so the existing stores act as controls that prove the harness can see a refetch.

Setup, in this order:
- `@jest-environment jsdom` docblock; first import `frontend/testUtils/jsdomNoticeEnv`; then the i18next plugin registration used by the sibling tests (`use(initReactI18next).init({ lng: 'en', resources: {}, initImmediate: false, interpolation: { escapeValue: false } })`).
- The five module mocks listed in the context block, with `__esModule: true` on the default-export ones. Anything a `jest.mock` factory closes over must be prefixed `mock`: use `mockGetGameInfoCalls` (array of `[appName, runner]` pairs) and `mockGetGameInfoImpl` (a plain function returning a promise). Do not use `jest.fn`. `getInstallInfo` resolves null; the page's own catch branch then logs through `console.error`, which is harmless noise and not worth suppressing.
- In `beforeEach`, install `window.api` as a Proxy with `Object.assign(window, { api })`. This must run after the imports, because importing `frontend/helpers` attaches the real preload API. Property rules: names starting with `handle` return a function that returns a no-op unsubscribe function; names starting with `request` return a function resolving `{ wineVersion: { type: 'wine' } }` (the page's `useSettingsContext` needs a non-null config object and `InstallTab` reads `gameSettings?.wineVersion.type`); `getAchievements` resolves an empty array; everything else returns a function resolving null. Also reset `mockGetGameInfoCalls`, point `mockGetGameInfoImpl` at a promise of the not-installed `nile` fixture, and seed `useLibraryState.setState` with all five library lists (the amazon list holds the fixture, the others empty), as the sibling tests do.
- `afterEach`: `cleanup()` then `resetAllStores()` (from `frontend/state/storeKit`).
- Fixture: a `game(runner, isInstalled)` helper returning a `GameInfo`-cast object with `app_name: 'kib'`, `title: 'Kiborg'`, `is_installed`, `install: {}` and the given runner.
- Mount helper: render `GamePage` (the default export of `../index`) inside `MemoryRouter` with `initialEntries` of `[{ pathname: '/gamepage/nile/kib', state: { gameInfo } }]` and a `Routes`/`Route` with path `/gamepage/:runner/:appName`. Flush with two consecutive `await act(async () => {})` calls (`hasStatus` resolves its status asynchronously and the refetch effect only runs once `status` is set).
- Push helper: `act(() => useLibraryState.setState({ [key]: [fresh entry] }))` then `await act(async () => {})`.

Name the describe `GamePage library refetch`, the tests `Test 1: ...` and `Test 2: a %s library push refetches this page's game info`, matching the sibling `Test N:` naming, with the runner as the `%s`.

Do not touch `index.tsx` in this task. If a further missing-module or unexpected-token error appears at suite load, stub that module the same way (virtual or factory mock in the test file); do not change production source to make the mount work.

Then run the test BEFORE the source fix and confirm the red state: exactly the `nile` row fails with the call count not increasing, and the other four tests pass. If anything else fails, fix the test harness until only the `nile` row is red. If `prettier --check` reports a diff, run `npx prettier --write` on this one path and re-check.
  </action>
  <verify>
    <automated>out=$(npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx 2>&1); echo "$out" | grep -E "^Tests: +1 failed, 4 passed, 5 total" && echo "$out" | grep -E "● .*nile" | head -3; npx prettier --check src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx</automated>
  </verify>
  <done>The new test file exists, prettier-clean. Run against the unfixed `index.tsx` it reports 1 failed, 4 passed, 5 total, and the single failure is the `nile` row of Test 2 (its `getGameInfo` count did not increase). This red result is the proof that the test fails without the fix; do not commit this task on its own, since the suite is red until Task 2.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Subscribe GamePage to the Amazon library and watch it in both effects</name>
  <files>src/frontend/screens/Game/GamePage/index.tsx</files>
  <behavior>
    - With the edits in place, all five tests in `gamePageLibraryRefetch.test.tsx` pass, including the `nile` row.
    - `gamePageGate.test.tsx` (which source-gates this same file) still passes.
  </behavior>
  <action>
Edit `src/frontend/screens/Game/GamePage/index.tsx` only. This implements brief items 1 and 2. Four scoped edits, nothing else in the file:

1. Import: add `useAmazonAccount` to the existing named import from `frontend/state/accountHooks` (currently `useEpicAccount`, `useGogAccount`, `useSteamAccount`). `useAmazonAccount` already exists in `src/frontend/state/accountHooks.ts` and returns `library: lib.amazonLibrary`; do not modify that file.
2. Hook call: add `const amazon = useAmazonAccount()` in `GamePageContent`, directly after `const gog = useGogAccount()` and before `const steam = useSteamAccount()`.
3. `updateGameInfo` effect (the one that calls `getGameInfo` and `window.api.getExtraInfo`): add `amazon.library` to its dependency array, next to `gog.library`, `epic.library` and `steam.library`. Prettier will wrap the array onto separate lines; let it. Extend the GAP-17-BOTTLE-INSTALL-NOT-RECOGNIZED comment that follows that effect call so it also names `amazon.library` in its list of mirrored dependencies and adds the Amazon reason in one or two sentences: the Amazon (`nile`) install-end refresh lands after the `done` status, so the library store only learns the game is installed when that refresh arrives, and only a library change tells the open page. Keep the existing GAP-17 wording about steam intact.
4. `updateConfig` effect (the second effect, whose dependency array currently lists `status`, `epic.library`, `gog.library`, `gameInfo`, `settingsModalProps.isOpen`, `isOffline`): add `amazon.library` right after `gog.library`. Do NOT add `steam.library` there; that is outside this task.

Do not change `hasStatus.ts`, `accountHooks.ts`, or any other file. If `prettier --check` reports a diff on `index.tsx`, run `npx prettier --write` on that single path and re-check.

Then run the new test file together with `gamePageGate.test.tsx` and confirm every test passes and the `amazon.library,` dependency lines number at least two, one per effect (the anchored pattern in the verify command skips comment lines, which begin with `//`).
  </action>
  <verify>
    <automated>out=$(npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageGate.test.tsx 2>&1); echo "$out" | grep -E "^Tests:"; ! echo "$out" | grep -qE "^Tests:.* failed" && test "$(grep -cE '^\s+amazon\.library,$' src/frontend/screens/Game/GamePage/index.tsx)" -ge 2 && npx prettier --check src/frontend/screens/Game/GamePage/index.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx</automated>
  </verify>
  <done>`useAmazonAccount()` is subscribed in `GamePageContent`; `amazon.library` appears in both effect dependency arrays (at least two anchored dependency lines, one per effect); the GAP-17 comment mentions Amazon; the new test reports 5 passed (the `nile` row now green) and `gamePageGate.test.tsx` has no failures; prettier is clean on both paths. Commit Tasks 1 and 2 together (test plus fix) staging only `src/frontend/screens/Game/GamePage/index.tsx` and `src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx` by explicit path.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo</name>
  <files>.planning/todos/pending/2026-12-07-amazon-game-page-not-updated-after-install.md, .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md</files>
  <action>
Implements brief item 4. `.planning/todos/completed/` already exists (942 files).

1. Move the file with a plain `mv` from `.planning/todos/pending/2026-12-07-amazon-game-page-not-updated-after-install.md` to `.planning/todos/completed/` under the same name. Do not use `git mv`: the todo is untracked, so git rejects it. Do not touch `.planning/todos/pending/2026-12-07-game-page-install-info-failure-shows-generic-error.md` (a different, also-untracked todo) or anything else under `.planning/debug` or other quick directories.
2. In the moved file's frontmatter, add three keys after `ready: code`, matching the closed-todo precedent in `.planning/todos/completed/switch-gog-user-api-off-userdata-json.md`: `status: CLOSED`, `closed: 2026-12-07`, and `closed_by: 'quick 261207-hqh'`. Leave `created`, `title`, `area`, `files`, `severity`, `platform` and `ready` as they are. (The completed directory is not covered by the pending-todo frontmatter gate.)
3. Append a section headed `## Resolution 2026-12-07: fixed in quick 261207-hqh`, in the style of the closed todo `.planning/todos/completed/2026-12-05-steam-watch-posix-already-running-at-play-is-never-tracked.md`. Cover, in prose: `GamePageContent` now subscribes with `useAmazonAccount()` and lists `amazon.library` in the `updateGameInfo` and `updateConfig` effect dependency arrays; the GAP-17 comment now covers Amazon; the new test `src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx` mounts the real page and asserts a library change for each of epic, gog, amazon and steam triggers a `getGameInfo` refetch (the amazon row was red before the fix). Then two labelled follow-ups so neither is lost: an **Owed live check** (not gated here): on Windows, install an Amazon game with its page open and watch the page flip from Install to Play when the install completes; and **Still open**: the todo's optional follow-up of refreshing the library before the `done` status is sent, so the state is correct without the page watching the library, was not done here.
4. Stage by explicit path only (the completed-todo path), never `git add -A` or `git add .`. The two pre-existing modified files and the untracked debug and quick directories stay untouched and unstaged.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md && ! test -e .planning/todos/pending/2026-12-07-amazon-game-page-not-updated-after-install.md && test -e .planning/todos/pending/2026-12-07-game-page-install-info-failure-shows-generic-error.md && grep -n '^## Resolution 2026-12-07' .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md && grep -n '^closed_by:' .planning/todos/completed/2026-12-07-amazon-game-page-not-updated-after-install.md</automated>
  </verify>
  <done>The todo exists only under `.planning/todos/completed/`, with `status: CLOSED`, `closed` and `closed_by` frontmatter and a single `## Resolution 2026-12-07` section that records the fix, the new test, the owed Windows live check and the still-open optional follow-up. The sibling pending todo is still present and unmodified. No prettier check is carried for these markdown paths because `.planning/**` is prettier-ignored.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer store -> game page | Library arrays pushed by the backend change what the page refetches; no user-controlled input crosses here and no new IPC channel is added |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261207-01 | D | `GamePageContent` `updateGameInfo` and `updateConfig` effects | low | accept | Adding `amazon.library` makes an open page refetch on each Amazon library push, the same bounded behaviour epic, gog and steam already have; Amazon library pushes are rare (refresh and install end). No loop: the refetch sets `gameInfo`, not the library. |
| T-261207-02 | T | test-only `window.api` Proxy and module mocks | low | accept | Confined to the new test file; nothing is exported or shipped. |
| T-261207-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan, so there is no install task to gate. |
</threat_model>

<verification>
- `gamePageLibraryRefetch.test.tsx` shows 1 failed, 4 passed before the source edit (Task 1) and 5 passed after it (Task 2).
- `gamePageGate.test.tsx` (source gate on the same `index.tsx`) still passes.
- `npx prettier --check` is clean on `index.tsx` and the new test file.
- `git status --short` shows this task changed only the three paths in `files_modified` (plus the removal of the untracked pending copy); `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` are still the same pre-existing modifications, unstaged.
- Run jest by explicit test path with `--selectProjects Frontend`; never the whole suite. Filter output (`tail -40` or `grep -E`) per the token-economy rule.
</verification>

<success_criteria>
- An open Amazon game page refetches its `GameInfo` when the Amazon library changes (proved by a test that was red without the fix).
- The page's library watch is symmetric across epic, gog, amazon and steam, with a test row per store.
- The todo is closed in `.planning/todos/completed/` with the Windows live check and the open optional follow-up recorded.
</success_criteria>

<output>
Create `.planning/quick/261207-hqh-fix-amazon-gamepage-not-refetching-after/261207-hqh-SUMMARY.md` when done
</output>
