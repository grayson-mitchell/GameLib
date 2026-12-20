---
phase: quick-261220-gsz
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/frontend/screens/Game/GamePage/stopClickedLatch.ts
  - src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/components/MainButton.tsx
  - src/frontend/screens/Game/GamePage/components/__tests__/MainButton.stopClick.test.tsx
autonomous: true
requirements: [261220-gsz]

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "Clicking Stop on a running game disables the game page's Play/Stop button until the stop has landed (the kill IPC has settled, or this game's rendered status is no longer 'playing') AND at least 600 ms have passed since the Stop click"
    - "A click that arrives inside that window, such as the second half of a double-click on Stop, starts no launch: the button is disabled, and handlePlay returns before both sendKill and launch while the latch is held"
    - "If the stop never lands, the latch lets go 15 s after the click, so Stop can be clicked again. It never leaves the button dead for good"
    - "A game that exits on its own, with no Stop click, shows an enabled Play at once, exactly as at HEAD"
    - "Every runner's game page gets the guard: it lives in GamePage's handlePlay and MainButton, with no runner or store check"
    - "No user-facing copy changes. Nothing under public/locales changes"
  artifacts:
    - path: "src/frontend/screens/Game/GamePage/stopClickedLatch.ts"
      provides: "STOP_CLICK_FLOOR_MS, STOP_CLICK_CEILING_MS, releasesStopClicked(status), createStopClickLatch(onChange, now?) returning { hold, release, isHeld, cancel }"
      contains: "export function createStopClickLatch"
    - path: "src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts"
      provides: "fake-timer behaviour tests (double-click replay, floor, ceiling, cancel) plus source-text pins of the GamePage call sites"
      contains: "261220-gsz"
    - path: "src/frontend/screens/Game/GamePage/index.tsx"
      provides: "stopClicked state + stopLatchRef; handlePlay guard and hold/release around sendKill; status effect release; cancel on page change; stopping={stopClicked} passed to MainButton"
      contains: "stopping={stopClicked}"
    - path: "src/frontend/screens/Game/GamePage/components/MainButton.tsx"
      provides: "optional `stopping` prop folded into disabledPlayButtons (which also hides the alt-play button)"
      contains: "stopping"
    - path: "src/frontend/screens/Game/GamePage/components/__tests__/MainButton.stopClick.test.tsx"
      provides: "tree tests: the play button stays disabled across the Stop to Play flip while `stopping` is set, and is enabled without it"
      contains: "261220-gsz"
  key_links:
    - from: "src/frontend/screens/Game/GamePage/index.tsx"
      to: "src/frontend/screens/Game/GamePage/stopClickedLatch.ts"
      via: "createStopClickLatch(setStopClicked) held in stopLatchRef; isHeld() guard, hold() before and release() in a finally after sendKill; releasesStopClicked(status) in a status effect; cancel() in an [appName, runner] cleanup"
      pattern: "stopLatchRef\\.current"
    - from: "src/frontend/screens/Game/GamePage/index.tsx"
      to: "src/frontend/screens/Game/GamePage/components/MainButton.tsx"
      via: "<MainButton ... stopping={stopClicked} /> and MainButton's disabledPlayButtons including `stopping`"
      pattern: "stopping=\\{stopClicked\\}"
---

<objective>
Stop a double-click on the game page's Stop button from relaunching the game.

Verified at planning time (HEAD fae27421a3), so the problem still exists:
- `components/MainButton.tsx` renders one play button. It reads Stop while `is.playing` and Play otherwise, and its
  `onClick` is `handlePlay(gameInfo)` in both cases. Its `disabledPlayButtons` has no Stop-side term.
- `index.tsx` `handlePlay` (lines 790-808) does `if (isPlaying || isUpdating) return sendKill(appName, gameInfo.runner)`
  with no latch. Once the kill reply lands, the status leaves `playing`, the button re-renders as an enabled Play, and
  the next click is a launch. This is the 96.2 log sequence `steamlaunch_stop` → `steambridge_session_stop` →
  `steamlaunch_play`.
- `playClickedLatch.ts` guards only the Play side (`playClicked`, lines 167 / 387-402 / 483 / 795-807). No
  `stopClickedLatch.ts` exists.

Purpose: the todo (`.planning/todos/pending/2026-12-11-stop-button-flips-to-play-so-a-double-click-relaunches.md`) asks
for a Stop-side latch that mirrors `playClickedLatch.ts`. A Stop click disables the button until the backend shows the
stop has landed, plus a short floor so a double-click's second event cannot fall through. A relaunch on a bridged game
costs a full bottle settle and shim placement.
Output: a pure, fake-timer-tested Stop latch module; GamePage wired to it; MainButton disabled while it holds; tests
pinning all three.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-11-stop-button-flips-to-play-so-a-double-click-relaunches.md
@src/frontend/screens/Game/GamePage/playClickedLatch.ts
@src/frontend/screens/Game/GamePage/__tests__/playClickedLatch.test.ts
@src/frontend/screens/Game/GamePage/components/__tests__/MainButton.steamStarting.test.tsx

Interfaces the executor needs (from the code, so no exploration is needed):
- `index.tsx`. `const [playClicked, setPlayClicked] = useState(false)` is at line 167. The `status` effect that releases
  `playClicked` is at lines 387-391. The `window.api.handleGameStatus` frame subscription is at 396-402. The
  `<MainButton gameInfo handlePlay handleInstall />` render is at lines 640-644. `handlePlay` is the inner
  `async function` at lines 790-808, and it is passed only to MainButton. `sendKill` is imported from
  `frontend/helpers` (it is `window.api.kill`, an invoke that resolves when the backend's stop finishes and can
  reject). `Status` comes from `common/types` (a union that includes 'playing', 'done', 'error', 'installed' and
  'syncing-saves').
- `MainButton.tsx`. The `Props` interface is at lines 30-36. `disabledPlayButtons` is at lines 44-58. `altPlayAction()`
  returns an empty fragment when `disabledPlayButtons` is true, so adding a term there also hides the alt-play
  button. The play button carries `disabled={disabledPlayButtons}` and the class `mainBtn`, inside the
  `div.playButtons`.
- Why a MainButton prop and not a new `GameContext` `is.stopping` flag: `GameContextType['is']` is a record whose
  fields are all required. It is built in `src/frontend/screens/Game/GameContext.tsx` and in typed `DEFAULT_IS`
  fixtures in five test suites, and `tsconfig.json` includes `src`, so `pnpm codecheck` types those tests. Only
  MainButton needs the flag. An optional prop keeps those files untouched and every existing `MainButton({...})`
  call in the suites type-correct. (Claude's discretion.)
- Test harness. The Frontend jest project (`src/frontend/jest.config.js`) is a node environment with no jsdom and no
  renderHook, and sets `resetMocks: true`. MainButton suites call the component as a plain function, with `react`'s
  `useContext` mocked to `{ is, statusContext }` (copy the mocks from `MainButton.steamStarting.test.tsx`).
  `labelSuiteI18nCensus.test.ts` enrols every suite in `components/__tests__` that renders MainButton and mocks
  `react-i18next`, and fails one that does not use `faithfulReactI18next()` from `./faithfulTranslate`. Source-text
  pins use `stripSourceComments` from `backend/testUtils/stripSourceComments`, as `playClickedLatch.test.ts` does.
  Jest's default modern fake timers also fake `Date.now`, so a latch that defaults `now` to `Date.now` is driven by
  `jest.advanceTimersByTime`.
- The todo asks for "a component test that fires two clicks on Stop". With no jsdom, the plan proves it in three
  parts: (1) the latch reports `isHeld()` at the second click's time even after the stop landed, (2) a source pin
  shows `handlePlay` returns on `isHeld()` before `sendKill` and `launch`, and (3) MainButton's play button is
  `disabled` in the flipped state (status no longer playing, latch held), so a browser does not dispatch the second
  click at all.
- Phase 98 worktree (`.claude/worktrees/phase-98`, branch `phase/98-shell-cutover`). Its diff from the merge base
  touches none of the five files in `files_modified`. Its only overlap with this area is
  `public/locales/en/gamelib.json`, which this plan does not touch. No merge risk.
- Siblings: no other item in batch 261220-gsv edits GamePage `index.tsx` or `MainButton.tsx`, so `depends_on` is empty.
- Unrelated dirty files sit in the main checkout (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, a `.dmg`). Stage only the
  paths each task names, with explicit `git add <path>`. Never use `git add -A` or `git add .`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A Stop click holds the play button until the stop lands plus a 600 ms floor (latch, GamePage wiring, MainButton disable)</name>
  <files>src/frontend/screens/Game/GamePage/stopClickedLatch.ts, src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts, src/frontend/screens/Game/GamePage/index.tsx, src/frontend/screens/Game/GamePage/components/MainButton.tsx</files>
  <behavior>
    Each test uses `jest.useFakeTimers()` and restores real timers in `afterEach`. `onChange` is a `jest.fn()`.
    - Double-click replay: `hold()` at t=0, so `isHeld()` is true and `onChange` was called with true. At t=50 call
      `release()` (the kill settled, the status flipped). At t=200 (the second click of a double-click) `isHeld()` is
      still true. At t=599 it is still true. At t=600 it is false, and `onChange` calls were exactly [true], [false].
    - Late signal: `hold()` at t=0, then `release()` at t=1000. The latch is released at once, after at most
      `jest.advanceTimersByTime(0)`.
    - Ceiling: `hold()` with no `release()` keeps `isHeld()` true at t=14999 and false at t=15000. `onChange(false)`
      fires once.
    - Re-hold while held keeps the first click time: `hold()` at 0, `hold()` at 300, `release()` at 400, released at
      600, not 900. `onChange(true)` fires only once.
    - Two `release()` calls end the hold once (one `onChange(false)`).
    - `cancel()` while held sets `isHeld()` to false and calls `onChange(false)` once. Advancing past the ceiling then
      calls `onChange` no more. `cancel()` while not held calls nothing.
    - `releasesStopClicked`: false for 'playing'. True for 'done', 'error', 'installed', 'syncing-saves' and undefined.
    - GamePage call-site pins (source text of `../index.tsx` after `stripSourceComments`):
      (a) it imports `createStopClickLatch` and `releasesStopClicked` from './stopClickedLatch';
      (b) inside `async function handlePlay(`, an `isHeld()` check comes before the first `sendKill(` and before
      `await launch(`;
      (c) `.hold()` comes before a `try {` that contains `sendKill(`, whose `finally {` block calls `.release()`;
      (d) the source contains `releasesStopClicked(status)` and `stopping={stopClicked}` and calls `.cancel()`;
      (e) the existing play-latch lines are untouched: `releasesPlayClicked(status)` and the
      `finally { setPlayClicked(false)` around `await launch(` are still present.
    - MainButton pin (source text of `../components/MainButton.tsx` after `stripSourceComments`): the
      `disabledPlayButtons` initialiser contains the `stopping` term.
  </behavior>
  <action>
    RED first. Create `__tests__/stopClickedLatch.test.ts`, headed by a comment that cites 261220-gsz and the 96.2 live
    test (the double-click on Stop relaunched bridged game 1297900). The comment also explains why the "two clicks"
    proof is split across the latch, the handlePlay pin and the MainButton suite: no jsdom. Write the tests in
    `<behavior>` above. Run the file and confirm it fails because the module is missing.

    GREEN, part 1: create `stopClickedLatch.ts`, modelled on `playClickedLatch.ts`'s doc style. It exports:
    - `STOP_CLICK_FLOOR_MS = 600` (the macOS and Windows default double-click interval is 500 ms, plus margin);
    - `STOP_CLICK_CEILING_MS = 15_000` (a stop that never lands must not leave Stop dead);
    - `releasesStopClicked(status: Status | undefined): boolean`, true for any status other than 'playing'. A stop
      ends in 'done', 'installed', 'syncing-saves' or 'error', and Stop is only offered while 'playing';
    - an exported `StopClickLatch` interface with `hold(): void`, `release(): void`, `isHeld(): boolean` and
      `cancel(): void`;
    - `createStopClickLatch(onChange: (held: boolean) => void, now: () => number = Date.now): StopClickLatch`.
    Latch semantics:
    - `hold()` is a no-op while held. Otherwise it records `heldAt = now()`, starts the ceiling `setTimeout`, and
      calls `onChange(true)`.
    - `release()` is a no-op when not held or when a release is already scheduled. Otherwise it ends the hold after
      `Math.max(0, heldAt + STOP_CLICK_FLOOR_MS - now())` ms, at once when that is 0.
    - Ending the hold clears both timers, sets held to false and calls `onChange(false)` exactly once.
    - `cancel()` ends a current hold the same way. When not held it does nothing.
    Use the global `setTimeout` and `clearTimeout`. No React import, so it stays a pure, node-testable module.
    Doc-comment each export with the reason (the double-click relaunch, 261220-gsz).

    GREEN, part 2, `index.tsx`. Keep the edits minimal and next to the play-latch code. Import `createStopClickLatch`,
    `releasesStopClicked` and `type StopClickLatch` from './stopClickedLatch'. Under the `playClicked` state, add
    `const [stopClicked, setStopClicked] = useState(false)` and a `stopLatchRef = useRef<StopClickLatch | null>(null)`,
    lazily initialised with `createStopClickLatch(setStopClicked)` on first render (if-null-then-create, so there is
    one latch per mounted page).
    After the existing play-latch status effect, add:
    - a `useEffect` on `[status]` that calls `stopLatchRef.current?.release()` when `releasesStopClicked(status)`;
    - a `useEffect` on `[appName, runner]` whose cleanup calls `stopLatchRef.current?.cancel()`, so a hold never
      outlives the page or carries over to another game.
    In `handlePlay`:
    - first line: if `stopLatchRef.current?.isHeld()` is true, return (a click while Stop is latched does nothing);
    - in the `isPlaying || isUpdating` branch, call `stopLatchRef.current?.hold()`, then
      `try { return await sendKill(appName, gameInfo.runner) } finally { stopLatchRef.current?.release() }`. The
      `finally` covers a rejected kill too. A kill that answered while the game still runs releases after the floor
      and shows an enabled Stop again;
    - leave the Play path (`setPlayClicked(true)`, `await launch(...)`, `finally { setPlayClicked(false) }`)
      byte-identical.
    Pass `stopping={stopClicked}` to `<MainButton>`. Add a two-line comment at the handlePlay guard citing 261220-gsz.
    Do not subscribe to `handleGameStatus` for this latch. The play latch needs frames because 'launching' is
    transient and can be skipped between renders. The end state of a stop ('installed'/'done') persists in the
    rendered status, and the kill reply is a second signal.

    GREEN, part 3, `MainButton.tsx`. Add an optional `stopping?: boolean` to `Props`, destructured with default
    `false`, and add `stopping ||` as a term of `disabledPlayButtons`, with a one-line comment citing 261220-gsz.
    Change no label, class or `t()` call. This plan adds no copy (see Decision for user).

    Run the new suite and `playClickedLatch.test.ts` until both pass. Commit only these four paths with explicit
    `git add <path>`.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts src/frontend/screens/Game/GamePage/__tests__/playClickedLatch.test.ts 2>&1 | grep -E "^(PASS|FAIL)|Tests:|✕" | tail -20   # [HEAD: stopClickedLatch.test.ts absent, playClickedLatch 18 passed; EXPECT both PASS, 0 failed]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src/frontend/screens/Game/GamePage/index.tsx | grep -c "stopping={stopClicked}"   # [HEAD=0 EXPECT=1]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src/frontend/screens/Game/GamePage/components/MainButton.tsx | grep -c "stopping"   # [HEAD=0 EXPECT>=2]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Game/GamePage/stopClickedLatch.ts src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts src/frontend/screens/Game/GamePage/index.tsx src/frontend/screens/Game/GamePage/components/MainButton.tsx</automated>
  </verify>
  <done>A Stop click latches the play button. The latch ends only once the kill has settled or the status has left
  'playing', and never earlier than 600 ms after the click, or at the 15 s ceiling. handlePlay ignores clicks while the
  latch is held. MainButton disables the button (and hides alt-play) while `stopping`. The Play-side latch is
  unchanged. Both latch suites pass, the four files are prettier-clean, and only they are committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Pin MainButton across the Stop to Play flip, and run the GamePage regression gates</name>
  <files>src/frontend/screens/Game/GamePage/components/__tests__/MainButton.stopClick.test.tsx</files>
  <behavior>
    - Running, Stop just clicked (`is.playing` true, `stopping: true`): the play button (the `mainBtn` button inside
      `div.playButtons`) has `disabled === true`, and the tree has no `altPlay` button.
    - The double-click window (`is.playing` false because the status already flipped to installed, `stopping: true`):
      the play button still has `disabled === true` and there is no `altPlay`. This is the state the second click
      landed on in the 96.2 log.
    - Controls, so the two cases above are caused by `stopping`: `is.playing` true without `stopping` leaves the button
      enabled, so Stop is clickable once. `is.playing` false with `stopping: false` leaves Play enabled, and its
      `onClick` calls `handlePlay` once with the game info.
  </behavior>
  <action>
    Create `MainButton.stopClick.test.tsx` with a header citing 261220-gsz. Copy the mock set from
    `MainButton.steamStarting.test.tsx`: `react` `useContext` returning `{ is: mockIs, statusContext }`,
    `react-i18next` through `faithfulReactI18next()` (the census gate `labelSuiteI18nCensus.test.ts` requires it),
    `frontend/hooks/useSetting` returning `[true, jest.fn()]`, and the `InstallGameModal` and `Dropdown` mocks. Use the
    same full `baseIs` record and an installed, non-Steam game info (e.g. runner 'gog'). Call MainButton as a plain
    function with `stopping` passed as a prop. Locate the play button structurally, by the `mainBtn` class token
    under the `playButtons` div. Write the tests in `<behavior>` above. They should pass at once on Task 1's code.
    If one fails, fix `MainButton.tsx` (Task 1's file) rather than the test, and report it in the SUMMARY.

    Then run the whole GamePage test tree. This includes the MainButton census and catalog-default gates, the
    installClickRouting flag census, and both latch suites. Also run eslint over the five files and
    `pnpm codecheck`. Commit only the new test file (plus `MainButton.tsx` if it needed a fix) with explicit
    `git add <path>`.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend src/frontend/screens/Game/GamePage 2>&1 | grep -E "^FAIL|Tests:|Test Suites:|✕" | tail -20   # [HEAD=61 suites / 936 tests passed; EXPECT 63 suites passed, 0 failed]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx eslint src/frontend/screens/Game/GamePage/index.tsx src/frontend/screens/Game/GamePage/components/MainButton.tsx src/frontend/screens/Game/GamePage/stopClickedLatch.ts src/frontend/screens/Game/GamePage/__tests__/stopClickedLatch.test.ts src/frontend/screens/Game/GamePage/components/__tests__/MainButton.stopClick.test.tsx 2>&1 | grep -E "problems|error" | tail -10   # [HEAD over index.tsx + MainButton.tsx = 15 problems (0 errors, 15 warnings); EXPECT 0 errors and at most 15 warnings, none in the three new files]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && pnpm codecheck 2>&1 | tail -20   # EXPECT exit 0, no errors</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Game/GamePage/components/__tests__/MainButton.stopClick.test.tsx src/frontend/screens/Game/GamePage/components/MainButton.tsx</automated>
  </verify>
  <done>The MainButton suite proves the play button is disabled across the Stop to Play flip while `stopping` is set, and
  enabled without it. The whole GamePage tree passes: 61 suites from HEAD plus 2 new, 0 failed. eslint adds no
  warning or error, codecheck is clean, the files are prettier-clean, and the new suite is committed alone.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| none new | Renderer-only UI state on an existing button; no new IPC channel, input, storage or network call. The existing `kill` invoke is called exactly as before |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsz-01 | Denial of service | GamePage stop latch | medium | mitigate | A latch that never ends would leave a running game with no Stop on its page. `STOP_CLICK_CEILING_MS` (15 s) ends every hold, `cancel()` runs on page change and unmount, and the ceiling and cancel tests in `stopClickedLatch.test.ts` pin both |
| T-gsz-02 | Tampering | handlePlay launch path | low | mitigate | The new guard returns only while the Stop latch is held. The Play latch lines (`setPlayClicked`, `releasesPlayClicked`, the `finally` around `await launch(`) are pinned unchanged by the new call-site test and by the existing `playClickedLatch.test.ts` |
</threat_model>

<verification>
- `stopClickedLatch.test.ts` passes: double-click replay, floor, ceiling, re-hold, cancel, `releasesStopClicked`, and
  the GamePage and MainButton source pins.
- `MainButton.stopClick.test.tsx` passes: disabled while `stopping` both before and after the status flip, enabled
  without it.
- The whole GamePage test tree is green (63 suites); eslint adds no warning or error over the touched files;
  `pnpm codecheck` is clean; scoped prettier is clean.
- The committed diff touches only the five files in `files_modified`. Nothing under `public/locales` changed.
</verification>

<success_criteria>
After a Stop click, a second click arriving within 600 ms of it, or before the stop lands, cannot relaunch the game
on any store's game page. A game that exits by itself still offers Play at once. A stop that never lands frees the
button after 15 s.
</success_criteria>

## Decision for user

1. **Disabled, no "Stopping…" label.** The todo allows either "disables the button (or shows 'Stopping')". A new
   label is a new `gamelib` string. This repo translates those into all 48 locales, with MT manifests and a fill
   record (as `dbf9d7dd35` did for `didNotStart`). So this plan only disables the button. While the stop is in
   flight, the button keeps its "Playing (Stop)" text, greyed out. If you want "Stopping…", file it as a copy
   follow-up.
2. **Timings.** A 600 ms floor, measured from the Stop click (the default double-click interval on macOS and Windows
   is 500 ms), and a 15 s ceiling.
3. **Scope.** This covers the game page only, as the todo names. The Library card's Stop (`GameCard/index.tsx` line
   778, `sendKill`) and Console mode are not changed.

<output>
Create `.planning/quick/261220-gsz-the-game-page-s-stop-button-turns-back-into-play-at-once-so/261220-gsz-SUMMARY.md` when done
</output>
