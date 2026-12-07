---
phase: quick-261128-dtg
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/restartFlightValue.ts
  - src/backend/storeManagers/steam/adoptionStatus.ts
  - src/backend/storeManagers/steam/launchDispatch.ts
  - src/backend/launchrust/flights.ts
  - src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts
  - src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts
  - .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md
  - .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md
files_deleted:
  - .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md
autonomous: true
requirements:
  - "quick:261128-dtg"

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A Play (`dispatchSteamLaunch`) pressed while Restart Steam now (`restartSteamNowForAdoption`) is in flight still joins that restart's Steam flight, so its own launch never runs while Steam restarts (T-81-28 kept): there is one `steam://exit`, and the Play's `game.launch()` is not called until the restart has settled"
    - "When the restart settles, the Play enters the Steam flight again and answers its own launch result: `true` and one recent-game write when its launch starts, `false` and none when it does not. It is never answered `false` merely for having joined a restart, so `handleLaunch` and the deep link no longer report `{ status: 'error' }` for a Play that was never attempted"
    - "The restart settles the flight with `STEAM_RESTART_FLIGHT_VALUE` (`{ steamRestart: true }`), a value no launch settles. Its flight body never rejects: a restart whose own work throws still settles that value, so a Play that joined it runs its own launch. The restart itself still answers `error` and keeps the record"
    - "The restart's own answers are unchanged: a second click answers `in-progress` with one restart, and `relaunched`, `game-running`, `quit-timeout`, `steam-busy`, `error` and `no-record` are answered as before. A Play that joins a Play is answered by that Play and never enters again, even when that launch failed"
    - "The one-shot Launch without Steam (`dispatchSteamLaunchWithoutSteamOnce`) shares the same re-entry. Entering again is silent, so a press shows at most one already-starting notice"
    - "Nothing in Rust changes. `LaunchFlights`, its three ops and the 24 `golden/single_flight` cases are untouched. The adoption case still replays as recorded, because it pins the table (a joiner receives the leader's value) and not the value the restart settles"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv` and gained a `## Resolution (quick 261128-dtg, 2026-11-28)` section"
  artifacts:
    - path: src/backend/storeManagers/steam/restartFlightValue.ts
      provides: "`STEAM_RESTART_FLIGHT_VALUE`, `SteamRestartFlightValue` and the exact-shape guard `isSteamRestartFlightValue`. No imports and no work at import"
      contains: "export function isSteamRestartFlightValue"
    - path: src/backend/storeManagers/steam/adoptionStatus.ts
      provides: "`restartSteamNowForAdoption`'s flight body catches its own failure and settles `STEAM_RESTART_FLIGHT_VALUE`; its doc says a joined Play enters again (quick 261128-dtg)"
      contains: "STEAM_RESTART_FLIGHT_VALUE"
    - path: src/backend/storeManagers/steam/launchDispatch.ts
      provides: "the private `enterSteamFlight` that both Steam dispatchers lead or join through, entering again with a silent notifier while the answer is the restart value; the WR-03 module doc says so"
      contains: "async function enterSteamFlight"
    - path: src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts
      provides: "the T-81-28 test (title kept) asserting the raw joiner receives the restart value; `playDeps`; two end-to-end tests of a real `dispatchSteamLaunch` Play during a real restart (its own result, and a restart that throws)"
      contains: "a restart whose relaunch throws still settles the restart value"
    - path: src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts
      provides: "the `quick 261128-dtg` describe: the re-entry with one notice, two Plays after one restart, the one-shot after a restart, a Play joining a failed Play never enters again, and the guard's exact shape"
      contains: "quick 261128-dtg"
  key_links:
    - from: src/backend/storeManagers/steam/adoptionStatus.ts
      to: src/backend/storeManagers/steam/launchDispatch.ts
      via: "restartSteamNowForAdoption's flight body answers STEAM_RESTART_FLIGHT_VALUE -> createRustLaunchFlights lead -> launch_flight_end { result } -> Rust LaunchFlights::end -> launch_flight_wait answers it verbatim -> the joined Play's singleFlightLaunch resolves it -> enterSteamFlight sees isSteamRestartFlightValue and enters again"
      pattern: "isSteamRestartFlightValue"
    - from: src/backend/sidecar/steamFlowRegistration.ts
      to: src/backend/storeManagers/steam/launchDispatch.ts
      via: "handleLaunch (and protocol.ts's deep link) -> dispatchSteamLaunch -> enterSteamFlight -> { status: launched ? 'done' : 'error' } now reads the Play's own launch result"
      pattern: "enterSteamFlight"
---

<objective>
Stop answering a Play pressed during "Restart Steam now" with `false`, the answer a failed launch gets. Following the
todo's Fix, the join tells a restart leader apart from a launch leader, so the Play is answered with its own result:
it waits the restart out, then runs its own launch. Then close the todo.

**Decision (the todo's Fix offers two mechanisms, left to the planner).** The restart keeps the shared Steam key, and
the join tells the leaders apart by the value the leader settles. The other option, giving the restart its own key, is
rejected. A Play pressed during the restart would then lead `('steam', appId)` while the restart runs. With the pending
record still stored, the restart-on-Play gate inside `game.launch()` would start a second quit-and-relaunch alongside
the first. That is the race T-81-28 exists to prevent, and the current docs say why the key is shared:
`adoptionStatus.ts` line 287 says "a Play pressed meanwhile joins this one instead of starting another restart", and
the test at `adoptionStatus.test.ts` line 489 says "its own launch body must never run while the restart is in flight".

So:
- the restart settles `{ steamRestart: true }`, which no launch settles (every launch settles a boolean);
- a Steam Play that receives it enters the flight again. It leads its own launch, or joins a launch another Play has
  started by then;
- the T-81-28 ordering holds, because the Play's body runs only after the restart's flight has been given back.

What the code does today (measured at `a832fa684`; no sibling of this batch touches any file below, per their
`files_modified`, so line numbers hold):
- `src/backend/storeManagers/steam/adoptionStatus.ts` `restartSteamNowForAdoption` (lines 286-319) leads
  `singleFlightLaunch('steam', appId, ...)`. Its body sets `outcome = await runRestartNow(..)` and answers the boolean
  false (line 308). A throw from `runRestartNow` (the relaunch rejects: test `a throwing relaunch answers error and
  keeps the record`) escapes the body. The glue's `lead` (`launchrust/flights.ts` 115-136) then ends the flight with
  `{ rejected: true }`, and every joiner rejects with `the leader's launch rejected (rejected)`. The outer catch
  (311-317) logs `SteamGame: Restart Steam now for ${appId} failed: ...` and answers `in-progress` when joined, else
  `error`.
- `src/backend/storeManagers/steam/launchDispatch.ts`:
  - `dispatchSteamLaunch` (62-72) and `dispatchSteamLaunchWithoutSteamOnce` (84-115) each lead or join
    `singleFlightLaunch('steam', appName, () => notifyAlreadyLaunching(deps, appName), run)`;
  - a joiner gets the leader's value verbatim, so a Play that joins a restart answers false;
  - `handleLaunch` (`sidecar/steamFlowRegistration.ts` 368-379) and the deep link (`protocol.ts` 295-309) map that to
    `{ status: 'error' }`. The one-shot's handler answers it as false.
- The Rust table holds a value, not a status (`flights.rs` module doc: "what a leader settles is up to its caller").
  `launch_flight_end` takes `result: Value` (`lib.rs` 597-603; zod `result: z.unknown()` with `x-rust-value`), and
  `launch_flight_wait` answers it verbatim. The fake table (`testUtils/fakeLaunchFlightTransport.ts`) does the same.
  An object value crosses unchanged, so no Rust change is needed.
- `engineWineShimSchedule.test.ts` line 301 pins the importers of `launchrust/flights.ts` to `appRuntime.ts` alone.
  The restart value therefore lives in a new Steam module with no imports, not in the glue.
- The golden case `adoptionStatus--restartsteamnowforadoption-d-02-a-second-click-and-a-play-pressed-meanwhile-join-the-flight-in-progress-one-restart-no-recent-game-t-81-28`
  (`kind: flights`) drives the table with three begins and `settle restart false`. Its id is the jest title of the
  T-81-28 test, and that title is kept. `launchPortComplete.test.ts` line 886 says the single_flight goldens "are what
  the Rust table is held to". The table is unchanged and no replayed outcome changes, so no delta is added: dte's and
  dtf's floor test requires every documented delta to be applied, so a doc-only delta key would turn it red.

Purpose: a player who presses Play while GameLib restarts Steam for an adoption gets the game once Steam is back. The
press is no longer reported as a failed launch that never happened.
Output: the restart value, the restart's settle, the Steam dispatch's re-entry and their tests (two commits). Then the
todo is closed (a third commit).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md
@src/backend/storeManagers/steam/adoptionStatus.ts
@src/backend/storeManagers/steam/launchDispatch.ts
@src/backend/launchrust/flights.ts

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash. The batch runs sequentially on `main` with no worktree. dt7 to dtf land before this, and
  dth follows on this checkout. Another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`). The new module is untracked until its
  `git add`, so add before committing.
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `node -e` for scripted checks.
- Sidecar exit contract: this plan adds no timer, watcher, socket or child handle, and no work at boot or at import.
  The re-entry is an await on the flight's own wait, which ends when the leader settles, at sidecar EOF or on shutdown.
- No Rust file is edited, so the Rust shutdown contract is not engaged.

Measured PRE at `a832fa684` (run on this host while planning; the executor re-measures before editing and records the
numbers in SUMMARY):
- `npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts` gives
  `Tests:       2 failed, 52 passed, 54 total`. The two failures are environmental and the same before and after:
  - `Restart Steam now at the GameLib 1026 edge, no pending record (D-02, Phase 81 Gap 2) › the handler body reaches the same restart end to end`;
  - `the action handler bodies reject a bad appId before doing anything (T-81-27) › a valid appId reaches the game; a throwing lookup answers error and never rejects`.
  - Both call `answerSteamAdoptionRestartNow`, which uses the default `hostPlatform()`, and that is `win32` here. The
    harness scripts only `pgrep`. CI is ubuntu.
- `launchDispatch.test.ts`: `Tests:       16 passed, 16 total`.
- `flights.shims.test.ts` 17, `sidecar/__tests__/steamFlows.test.ts` 9, `engineWineShimSchedule.test.ts` 34 and
  `launchPortComplete.test.ts` 339, all passing. Run together that is `Tests:       399 passed, 399 total`.
- `npx tsc --noEmit -p tsconfig.json` exits 0 (about 30 s).
- `npx eslint --no-cache --max-warnings 0` over the five existing TS paths exits 0, with no output.

Prettier facts (`npx prettier --file-info`, measured here):
- All six TS paths report `{ "ignored": false, "inferredParser": "typescript" }`. That includes the new
  `restartFlightValue.ts`, judged by its path, so each task runs `npx prettier --check` over exactly the TS paths it
  wrote. `npx prettier --check` over the five existing paths exits 0 today.
- The completed todo path reports `{ "ignored": true, "inferredParser": null }`. Task 3 writes only that path, so it
  carries no prettier check.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | A Play that joins the restart's flight gets `false`, the answer of a failed launch | Task 1: the restart settles `STEAM_RESTART_FLIGHT_VALUE`, and the Play enters again and answers its own launch (end-to-end test over the real restart) |
| GOAL (todo Fix) | Either give the restart its own key or let a join tell a restart leader from a launch leader | The join-distinguishes option, decided in `<objective>` (own key breaks T-81-28). Task 1 (`isSteamRestartFlightValue` in `enterSteamFlight`) |
| GOAL (todo Fix) | "a Play during a restart is answered with its own result" | Task 1 (own launch after the restart, `true` or `false`; a throwing restart still settles the value). Task 2 (the one-shot too; a Play joining a failed Play is not re-run) |
| GOAL (existing guarantee) | T-81-28: one restart, and the Play's body never runs while it is in flight | Task 1 (launch not called while held, one `steam://exit`, the launch ordered after `steam://open/main`) |
| GOAL (todo `files:`) | `adoptionStatus.ts`, `flights.rs` | `adoptionStatus.ts` in Task 1. `flights.rs` is unchanged by design: Task 3's Resolution explains, and Task 3 re-runs the single_flight replay |
| CONTEXT (planner brief) | Golden-delta convention, move the todo to `completed/` | No delta: no replayed outcome changes, explained in `<objective>` and the Resolution. Task 3 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A Play pressed during Restart Steam now waits the restart out and answers its own launch</name>
  <files>src/backend/storeManagers/steam/restartFlightValue.ts, src/backend/storeManagers/steam/adoptionStatus.ts, src/backend/storeManagers/steam/launchDispatch.ts, src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts</files>
  <read_first>
    - src/backend/storeManagers/steam/adoptionStatus.ts lines 254-319 (`runRestartNow`, `restartSteamNowForAdoption` and its doc).
    - src/backend/storeManagers/steam/launchDispatch.ts, the whole file (186 lines): the module doc's WR-03 paragraph, both dispatchers, `notifyAlreadyLaunching` and `runDispatch`.
    - src/backend/launchrust/flights.ts lines 74-186 (`REJECTED_MARKER`, `isRejectedMarker`, `lead`, `join`, `singleFlightLaunch`): the guard shape to mirror, and the reason a rejecting body rejects its joiners.
    - src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts lines 1-40 (imports), 243-370 (`Harness`, `harness`, `notices`, `unwatched`) and 372-509 (the `restartSteamNowForAdoption (D-02)` describe, especially the T-81-28 test at 484 and `a throwing relaunch answers error and keeps the record` at 476).
    - src/backend/info/recentGames.ts lines 15-22 (`addRecentGame` sends `RUST_INFO_RECENT_ADD` through `deps.requestRustInvoke`, so the harness's `rust` log records it).
  </read_first>
  <behavior>
    - In the T-81-28 test (title kept, because the golden case id is that title), the raw table joiner `playResult`
      resolves to an object equal to `STEAM_RESTART_FLIGHT_VALUE`, where it was `false`. Every other assertion of the
      test is unchanged: `second` answers `in-progress`, `first` answers `relaunched`, `play` is never called,
      `onJoin` is called once and there is one `steam://exit`.
    - New `test.each([[true, 1], [false, 0]])` in the same describe, titled `a Play pressed during the restart waits
      it out, then runs its own launch and answers its own result (launch %p, %p recent-game writes; quick
      261128-dtg)`, over `harness({ holdRestart: true })`:
      - `first` is the restart and `play` is `dispatchSteamLaunch(playDeps(h, launch), APP_ID)`. `launch` resolves
        the row's boolean;
      - after `await new Promise(setImmediate)`, `launch` has not been called (T-81-28);
      - `h.hold.release()`, then `first` answers `relaunched` and `play` answers the row's boolean;
      - `launch` was called exactly once, and its first `mock.invocationCallOrder` is greater than that of the
        `openExternal` call for `steam://open/main`;
      - `steam://exit` was opened exactly once, and the record is gone;
      - `h.rust` holds exactly the row's count of `RUST_INFO_RECENT_ADD` calls. When it is 1, the argument is
        `{ appName: APP_ID, title: 'Dota 2', runner: 'steam' }`.
    - New test `a restart whose relaunch throws still settles the restart value: a Play pressed meanwhile runs its own
      launch (quick 261128-dtg)`, over `harness({ holdRestart: true, relaunchFails: true })`:
      - after the release, the restart answers `error`, the record is kept and `play` answers `true`;
      - `launch` was called exactly once.
    - RED (`restartFlightValue.ts` and the test file written; `adoptionStatus.ts` and `launchDispatch.ts` as at HEAD):
      `Tests:       6 failed, 51 passed, 57 total`.
      - The four new failures are the T-81-28 test (got `false`), both `test.each` rows (`launch` never called) and
        the throwing-restart test (`play` rejects with `the leader's launch rejected (rejected)`).
      - The other two failures are the two environmental ones named in `<context>`.
    - GREEN: `Tests:       2 failed, 55 passed, 57 total`, where the two failures are exactly those two environmental
      ones. `launchDispatch.test.ts` stays at 16 passed. The four guard suites stay at 399 passed.
  </behavior>
  <action>
    Measure PRE first:
    - run the `adoptionStatus.test.ts`, `launchDispatch.test.ts` and four-suite jest commands from `<verify>`;
    - run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight`. Task 3 compares
      against this count. Expect 18 if dte and dtf have landed (13, then +2, then +3);
    - record all of them in SUMMARY.

    RED first. Write `restartFlightValue.ts` and the `adoptionStatus.test.ts` changes, and leave `adoptionStatus.ts`
    and `launchDispatch.ts` as they are. Run the adoptionStatus suite, record its `Tests:` line and failing titles in
    SUMMARY, then write the production change.

    `src/backend/storeManagers/steam/restartFlightValue.ts` (new, no imports):
    - Module doc:
      - Phase 81 D-02 and quick 261128-dtg: the value Restart Steam now settles the shared Steam launch flight with;
      - a Play pressed during the restart joins that flight, so its own launch never runs while Steam restarts
        (T-81-28), and it receives this value;
      - no launch settles it (a launch settles a boolean), so the Steam dispatch can tell a restart leader from a
        launch leader and enter the flight again for the Play's own launch;
      - it crosses the Rust table verbatim (`launch_flight_end` takes any JSON `result`, and `launch_flight_wait`
        answers it unchanged);
      - its shape is not the glue's rejected marker;
      - exit contract: no imports, no handles, no work at import.
    - `export const STEAM_RESTART_FLIGHT_VALUE`, the object with the one key `steamRestart` set to `true`, declared
      `as const`.
    - `export type SteamRestartFlightValue` as its type.
    - `export function isSteamRestartFlightValue(value: unknown): value is SteamRestartFlightValue`. It answers true
      only for a non-null, non-array object whose own keys are exactly `steamRestart`, with that key's value `true`.
      This is the same check `isRejectedMarker` in `launchrust/flights.ts` makes for its marker, so a copy that
      crossed JSON still matches and no other value does.

    `src/backend/storeManagers/steam/adoptionStatus.ts`, in `restartSteamNowForAdoption` only:
    - Import `STEAM_RESTART_FLIGHT_VALUE` from `./restartFlightValue`.
    - The flight body (the fourth argument) catches its own failure:
      - it awaits `runRestartNow(steamGame, platform)` into `outcome` inside a try;
      - on a throw it logs the existing warning text `SteamGame: Restart Steam now for ${appId} failed: ${String(err)}`
        with `LogPrefix.Steam` and sets `outcome` to `'error'`;
      - it then answers `STEAM_RESTART_FLIGHT_VALUE`. It no longer answers the boolean false, and it never rejects.
    - The outer try and catch stay for flight failures (a refused begin, a join that ended `abandoned`, `rejected` or
      on shutdown), with the same answers: `in-progress` when joined, `error` otherwise. Their warning becomes
      `SteamGame: Restart Steam now for ${appId}: the Steam flight failed: ${String(err)}`, so the two lines differ.
    - The doc comment above it keeps its first two sentences. Replace the sentence about the flight resolving false
      with two points:
      - the flight settles `STEAM_RESTART_FLIGHT_VALUE`, never a launch's boolean, so a Play that joined is not
        answered as a failed launch: the Steam dispatch enters the flight again for its own launch once the restart
        has settled (quick 261128-dtg);
      - the body never rejects, so a failed restart settles that value too.
    - Change nothing else in the file. `runRestartNow`, `runWaitingEdgeRestart` and the handlers stay as they are.

    `src/backend/storeManagers/steam/launchDispatch.ts`:
    - Import `isSteamRestartFlightValue` and the type `SteamRestartFlightValue` from `./restartFlightValue`.
    - Add the private `async function enterSteamFlight(deps: LaunchDispatchDeps, appName: string, run: () =>
      Promise<boolean>): Promise<boolean>`:
      - its first entry is `deps.appRuntime.launchFlights.singleFlightLaunch<boolean | SteamRestartFlightValue>('steam',
        appName, () => notifyAlreadyLaunching(deps, appName), run)`. It is called before the function's first await,
        so a begin is still sent in call order;
      - while the answer passes `isSteamRestartFlightValue`, it logs one info line with `LogPrefix.Steam`,
        `dispatchSteamLaunch: appId ${appName} waited out a Restart Steam now; entering the Steam flight for its own
        launch (quick 261128-dtg)`, then enters again with the same key and `run`, and with a notifier that does
        nothing, because the press was already told once;
      - it answers the boolean.
      - Doc: why it exists (the T-81-28 ordering, and the Play's own result). Also why the loop ends: each round
        waits for a restart leader to settle, and a round ends as soon as the Play leads or joins a launch, so it is
        bounded by the restarts the user starts. It uses no timer.
    - `dispatchSteamLaunch` answers `enterSteamFlight(deps, appName, () => runDispatch(deps, appName))`, and its doc is
      unchanged. `dispatchSteamLaunchWithoutSteamOnce` stays as it is; Task 2 moves it.
    - In the module doc's WR-03 paragraph, add a sentence: a Play pressed during Restart Steam now joins that
      restart's flight, so its launch never runs while Steam restarts (T-81-28). When the restart settles, the Play
      enters the flight again for its own launch, so it is answered with its own result and not the restart's (quick
      261128-dtg).

    `src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts`:
    - Imports: `dispatchSteamLaunch` from `../launchDispatch`, `STEAM_RESTART_FLIGHT_VALUE` from
      `../restartFlightValue`, and `RUST_INFO_RECENT_ADD` added to the existing `common/types/sidecarTransport` import.
    - Add `function playDeps(h: Harness, launch: jest.Mock)` next to `notices`. It answers the dispatch deps (cast
      through `unknown` to `Parameters<typeof dispatchSteamLaunch>[0]`):
      - `libraryManagers.steam.getGame` answers a game whose `launch` is `launch`, whose `getSettings` resolves `{}`
        and whose `getGameInfo` answers `{ app_name: APP_ID, title: 'Dota 2', runner: 'steam' }`;
      - `notifications: { show: jest.fn() }`;
      - `sendFrontendMessage: h.sendFrontendMessage`;
      - `requestRustInvoke` is the harness game's own (so the recent-game write lands in `h.rust`);
      - `stores: {}` and `appRuntime: { launchFlights: h.flights }`.
      - Doc it: the Play's side of the same boot, over the same flight table as the restart.
    - In the T-81-28 test, keep the title and every other line. Change the `playResult` assertion to
      `resolves.toEqual(STEAM_RESTART_FLIGHT_VALUE)`, and its comment to: the restart settles its own value, never a
      launch's boolean, and a raw joiner runs no body and records no recent game (quick 261128-dtg).
    - Add the `test.each` and the throwing-restart test that `<behavior>` describes, after the T-81-28 test. Start the
      restart, then the Play, with one `await Promise.resolve()` between them, as the T-81-28 test does.
    - Change no other test.

    Run `npx prettier --write` on the four paths before the checks.

    If a `<verify>` count differs from its EXPECT, stop and report the difference in SUMMARY. Do not loosen a test to
    make it pass.

    Commit once, staging only the four paths:
    - `git add` the four paths.
    - `git commit -m "fix(quick-261128-dtg): a Play pressed during Restart Steam now waits the restart out and answers its own launch, not the restart's false" -m "<body>" -- <the four paths>`.
    - The body has three bullets:
      - restart: the flight settles `STEAM_RESTART_FLIGHT_VALUE` and its body never rejects;
      - dispatch: `enterSteamFlight` enters the Steam flight again, silently, for a Play that waited out a restart,
        and T-81-28's ordering is kept;
      - tests: a real Play during a real restart gets its own result, also when the restart throws.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts 2>&1 | grep -E '^Tests:|●.*›'   # [PRE="Tests: 2 failed, 52 passed, 54 total" plus the two win32 titles named in context @a832fa684 EXPECT: "Tests: 2 failed, 55 passed, 57 total" with exactly those two titles GUARD MUTATION: make the restart body answer false again (the T-81-28 test and both test.each rows fail); drop the body's own catch (the throwing-restart test fails with "rejected"); make enterSteamFlight answer the restart value instead of entering again (both test.each rows fail)]</automated>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts 2>&1 | grep -E '^Tests:'   # the existing join, release and recent-game tests are unchanged [PRE="Tests: 16 passed, 16 total" EXPECT==PRE]</automated>
    <automated>npx jest --runTestsByPath src/backend/launchrust/__tests__/flights.shims.test.ts src/backend/sidecar/__tests__/steamFlows.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/launchPortComplete.test.ts 2>&1 | grep -E '^Tests:'   # the glue, the launch handler, the shim schedule (flights.ts importers pinned to appRuntime.ts) and the port census [PRE="Tests: 399 passed, 399 total" EXPECT==PRE GUARD MUTATION: import the value from launchrust/flights.ts in launchDispatch.ts (engineWineShimSchedule fails)]</automated>
    <automated>npx tsc --noEmit -p tsconfig.json   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>npx eslint --no-cache --max-warnings 0 src/backend/storeManagers/steam/restartFlightValue.ts src/backend/storeManagers/steam/adoptionStatus.ts src/backend/storeManagers/steam/launchDispatch.ts src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts   # exit status, no warnings [HEAD=0 over the three existing paths EXPECT==0]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/restartFlightValue.ts src/backend/storeManagers/steam/adoptionStatus.ts src/backend/storeManagers/steam/launchDispatch.ts src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts   # exit status; all four report "ignored": false with the typescript parser [HEAD=0 over the three existing paths EXPECT==0]</automated>
    <automated>a=src/backend/storeManagers/steam/adoptionStatus.ts; d=src/backend/storeManagers/steam/launchDispatch.ts; printf '%s %s %s %s\n' "$(grep -c 'return false' $a)" "$(grep -v '^[[:space:]]*\*\|^[[:space:]]*//\|^[[:space:]]*/\*' $a | grep -c 'STEAM_RESTART_FLIGHT_VALUE')" "$(grep -v '^[[:space:]]*\*\|^[[:space:]]*//\|^[[:space:]]*/\*' $d | grep -c 'enterSteamFlight(')" "$(grep -v '^[[:space:]]*\*\|^[[:space:]]*//\|^[[:space:]]*/\*' $d | grep -c 'isSteamRestartFlightValue(')"   # code lines only (doc and line comments stripped): the restart no longer settles false (hasGameLibInstallPoll's own one stays), the value is imported and settled, the helper is defined and called once, the guard is read [HEAD="2 0 0 0" EXPECT: first==1, second==2, third==2, fourth>=1 @a832fa684]</automated>
    <automated>sha=$(git log -1 --format=%H --grep='quick-261128-dtg' -- src/backend/storeManagers/steam/adoptionStatus.ts) && test -n "$sha" && all=$(git show --name-only --format= "$sha") && test "$(printf '%s\n' "$all" | wc -l)" -eq 4 && ! printf '%s\n' "$all" | grep -q '^src-tauri/'   # exit status: one commit holds exactly the four paths and nothing in Rust; git's status is captured before any pipe [HEAD=1 EXPECT==0 @a832fa684]</automated>
  </verify>
  <done>
    - A Play pressed during Restart Steam now waits out the restart, then runs its own launch. It answers `true` with
      one recent-game write when the launch starts, and `false` with none when it does not.
    - The restart's body never rejects and settles `STEAM_RESTART_FLIGHT_VALUE`. T-81-28 holds: one restart, and no
      Play body runs while it is in flight.
    - adoptionStatus is at PRE+3 passed with the same two environmental failures. launchDispatch and the four guard
      suites are unchanged. tsc, eslint and prettier are clean.
    - PRE and RED are recorded in SUMMARY, and one commit holds exactly the four paths.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The one-shot Launch without Steam waits a restart out too, and the re-entry is pinned silent and exact</name>
  <files>src/backend/storeManagers/steam/launchDispatch.ts, src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts, src/backend/launchrust/flights.ts</files>
  <read_first>
    - src/backend/storeManagers/steam/launchDispatch.ts as Task 1 left it (`enterSteamFlight`, `dispatchSteamLaunchWithoutSteamOnce`).
    - src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts, the whole file (336 lines): the module mocks (`notifyMock`, `addRecentGameMock`, logger, i18next), `createTestAppRuntime`, `createFakeLaunchFlightTransport`, and the `WR-03` and `Phase 81 D-05` describes, which give the shape of a held launch.
    - src/backend/launchrust/flights.ts lines 74-78 (the `REJECTED_MARKER` doc).
  </read_first>
  <behavior>
    New describe `quick 261128-dtg: a Steam Play that joined Restart Steam now runs its own launch` in
    `launchDispatch.test.ts`, using `appId = '999006'` and a fresh `createTestAppRuntime()` per test. Its helper
    `leadRestart()` leads the Steam flight for `appId` the way `restartSteamNowForAdoption` does: it calls
    `deps.appRuntime.launchFlights.singleFlightLaunch('steam', appId, () => undefined, run)`, where `run` answers
    `STEAM_RESTART_FLIGHT_VALUE` once a held promise resolves. It answers `{ settled, release }`.
    - `a Play that joins a restart runs nothing until it settles, then launches once with one notice`:
      - `launchMock` resolves true;
      - while the restart is held, `launchMock` is not called and `notifyMock` has been called once;
      - after `release()`, the Play answers `true`, `launchMock` and `addRecentGameMock` were each called once, and
        `notifyMock` is still at one;
      - `settled` resolves to an object equal to `STEAM_RESTART_FLIGHT_VALUE`.
    - `two Plays that join one restart launch once after it, one notice per press`:
      - both Plays answer `true`;
      - `launchMock` and `addRecentGameMock` were each called once;
      - `notifyMock` was called twice: one notice per press, and none on entering again.
    - `the one-shot Launch without Steam that joins a restart runs its own direct launch after it`:
      - `dispatchSteamLaunchWithoutSteamOnce` answers `true`;
      - `withoutMock` was called once, after `release()`, and `launchMock` never.
    - `a Play that joins a Play whose launch failed answers that failure and never enters again`:
      - over `createFakeLaunchFlightTransport()` as the existing tracer test does, with `launchMock` resolving false;
      - both answer `false` and `launchMock` was called once;
      - `table.sent` holds exactly two `launch_flight_begin` calls.
    - `the restart value is recognised by its exact shape only`, for `isSteamRestartFlightValue`:
      - true for `STEAM_RESTART_FLIGHT_VALUE`, and for `JSON.parse(JSON.stringify(STEAM_RESTART_FLIGHT_VALUE))`;
      - false for `true`, `false`, `null`, `undefined`, `'steamRestart'`, `[]`, `{}`, `{ rejected: true }`,
        `{ steamRestart: false }`, `{ steamRestart: 'true' }` and `{ steamRestart: true, extra: 1 }`.
    - RED, with the tests written and `dispatchSteamLaunchWithoutSteamOnce` as Task 1 left it:
      `Tests:       1 failed, 20 passed, 21 total`. The failure is the one-shot test (it answers the restart object,
      and `withoutMock` is never called). The other four pass at Task 1's code and are pins.
    - GREEN: `Tests:       21 passed, 21 total`. adoptionStatus and the four guard suites stay at Task 1's counts.
  </behavior>
  <action>
    RED first: write the describe, run the suite, and record its `Tests:` line in SUMMARY. Then:

    `src/backend/storeManagers/steam/launchDispatch.ts`:
    - `dispatchSteamLaunchWithoutSteamOnce` answers `enterSteamFlight(deps, appName, <its existing async body>)`. The
      body is unchanged: the verdict check, `launchWithoutSteam`, `addRecentGame` and the false answers.
    - Its doc gains a clause: like Play, a press during Restart Steam now waits the restart out and then runs its own
      direct launch (quick 261128-dtg).
    - After this, both dispatchers enter the Steam flight only through `enterSteamFlight`.

    `src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts`:
    - Import `STEAM_RESTART_FLIGHT_VALUE` and `isSteamRestartFlightValue` from `../restartFlightValue`.
    - Add the describe that `<behavior>` lists, after the `Phase 81 D-05` describe. Its `beforeEach`:
      - calls `jest.clearAllMocks()` and sets `deps.appRuntime = createTestAppRuntime()`;
      - makes `getGameMock` answer a game with `launch`, `launchWithoutSteam`, a `getDirectLaunchVerdict` resolving
        `{ applies: true }`, a `getSettings` resolving `{}`, and a `getGameInfo` with `title: 'Some Steam Game'`;
      - makes `addRecentGameMock` resolve.
      - The fourth test replaces `deps.appRuntime` with `createTestAppRuntime(table.deps)`.
    - Settle with `await new Promise(setImmediate)`, as the file's held-launch tests do.
    - Change no existing test.

    `src/backend/launchrust/flights.ts`, a comment only: the `REJECTED_MARKER` doc's parenthesis "(the Steam dispatch
    settles a boolean)" becomes "(a Steam launch settles a boolean and Restart Steam now settles `{ steamRestart:
    true }`, quick 261128-dtg)". Leave all code, and every other comment, as it is.

    Run `npx prettier --write` on the three paths before the checks.

    Commit once, staging only the three paths:
    - `git add` the three paths.
    - `git commit -m "fix(quick-261128-dtg): the one-shot Launch without Steam also waits a Restart Steam now out; pin the re-entry" -m "<body>" -- <the three paths>`.
    - The body has two bullets: the one-shot through `enterSteamFlight`, and the five tests (one notice per press, two
      Plays, the one-shot, no re-entry after a failed Play, the exact shape).
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts 2>&1 | grep -E '^Tests:'   # [PRE="Tests: 16 passed, 16 total" EXPECT="Tests: 21 passed, 21 total" GUARD MUTATION: pass notifyAlreadyLaunching on entering again (the first two new tests fail on the notice count); enter again on any answer that is not true (the failed-Play test fails: two launches, three begins); drop the exact-keys check from isSteamRestartFlightValue (the shape test fails on the extra key)]</automated>
    <automated>npx jest --runTestsByPath src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts 2>&1 | grep -E '^Tests:'   # unchanged from Task 1 [EXPECT="Tests: 2 failed, 55 passed, 57 total"]</automated>
    <automated>npx jest --runTestsByPath src/backend/launchrust/__tests__/flights.shims.test.ts src/backend/sidecar/__tests__/steamFlows.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/launchPortComplete.test.ts 2>&1 | grep -E '^Tests:'   # a comment-only change to the glue moves nothing [PRE="Tests: 399 passed, 399 total" EXPECT==PRE]</automated>
    <automated>npx tsc --noEmit -p tsconfig.json   # exit status [EXPECT==0]</automated>
    <automated>npx eslint --no-cache --max-warnings 0 src/backend/storeManagers/steam/launchDispatch.ts src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts src/backend/launchrust/flights.ts   # exit status, no warnings [HEAD=0 EXPECT==0]</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/launchDispatch.ts src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts src/backend/launchrust/flights.ts   # exit status; all three report "ignored": false with the typescript parser [HEAD=0 EXPECT==0]</automated>
    <automated>d=src/backend/storeManagers/steam/launchDispatch.ts; sha=$(git log -1 --format=%H --grep='quick-261128-dtg' -- src/backend/launchrust/flights.ts) && test -n "$sha" && glue=$(git show --format= "$sha" -- src/backend/launchrust/flights.ts) && printf '%s %s %s\n' "$(grep -v '^[[:space:]]*\*\|^[[:space:]]*//\|^[[:space:]]*/\*' $d | grep -c 'enterSteamFlight(')" "$(awk '/^export (async )?function dispatchSteamLaunch/,/^}/' $d | grep -v '^[[:space:]]*\*\|^[[:space:]]*//' | grep -c 'singleFlightLaunch')" "$(printf '%s\n' "$glue" | grep '^[-+][^-+]' | grep -vc '^[-+][[:space:]]*\*')"   # after the Task 2 commit: the helper is defined and called by both dispatchers; neither dispatcher's body enters the table itself; the glue diff is comment lines only [after Task 1, before Task 2: first==2, second==1 EXPECT=="3 0 0" GUARD MUTATION: change a code line of flights.ts (third value > 0)]</automated>
    <automated>sha=$(git log -1 --format=%H --grep='quick-261128-dtg' -- src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts) && test -n "$sha" && all=$(git show --name-only --format= "$sha") && test "$(printf '%s\n' "$all" | wc -l)" -eq 3 && ! printf '%s\n' "$all" | grep -q '^src-tauri/'   # exit status: one commit holds exactly the three paths; git's status is captured before any pipe [EXPECT==0]</automated>
  </verify>
  <done>
    - Both Steam dispatchers enter the flight only through `enterSteamFlight`. The one-shot Launch without Steam,
      pressed during a restart, runs its own direct launch once the restart settles.
    - A press shows at most one notice. A Play that joins a failed Play is answered `false` and never runs again. Only
      the exact restart value triggers a second entry.
    - launchDispatch is at 21 passed. adoptionStatus and the four guard suites are at Task 1's counts. tsc, eslint and
      prettier are clean.
    - RED is recorded in SUMMARY, and one commit holds exactly the three paths.
  </done>
</task>

<task type="auto">
  <name>Task 3: Confirm the Rust replay is unchanged, close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md (27 lines)
    - .planning/todos/completed/2026-11-25-gog-dummy-install-copies-to-an-empty-path-when-winepath-answers-nothing.md, its `## Resolution` section only (a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose)
  </read_first>
  <action>
    - Run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight`. Its passed count
      must equal the PRE count Task 1 recorded, with 0 failed. This plan edits no Rust, so the run confirms that the
      adoption golden case replays as recorded at the current tree.
    - Run `git mv .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dtg, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.**
        - `restartSteamNowForAdoption` led `('steam', appId)` and settled the boolean false. A Play that joined
          received it, and `handleLaunch` and the deep link reported `{ status: 'error' }`.
        - A restart whose own work threw ended the flight with the glue's `{ rejected: true }`, so a joined Play
          rejected instead.
      - **Decision.** Of the todo's two options, the join tells the leaders apart and the restart keeps the shared
        key. An own key would let a Play lead `('steam', appId)` during the restart. Its restart-on-Play gate would
        then start a second quit-and-relaunch while the record is still stored, which is what T-81-28 forbids.
      - **Change.**
        - The restart settles `STEAM_RESTART_FLIGHT_VALUE` (`{ steamRestart: true }`, in `restartFlightValue.ts`),
          and its flight body never rejects.
        - Both Steam dispatchers enter through `enterSteamFlight`. A Play or one-shot that receives the restart value
          enters again, silently, and answers its own launch.
        - The restart's own answers are unchanged. No timer, watcher or boot work was added.
      - **Rust and the golden.**
        - No Rust change. `LaunchFlights` holds a value, not a status, `launch_flight_end` takes any JSON `result`,
          and `launch_flight_wait` answers it verbatim.
        - The golden case `adoptionStatus--restartsteamnowforadoption-d-02-...-t-81-28` (its id is the kept jest
          title) pins the table, three begins and the leader's value to every joiner, and still replays as recorded.
          Give the `--test single_flight` count from this task.
        - No delta: no replayed outcome changed.
      - **`files:`.** `adoptionStatus.ts` changed. `gamelib-launch/src/funnel/flights.rs` is unchanged, for the
        reason above.
      - **Verified.**
        - The jest counts from Tasks 1 and 2: adoptionStatus PRE+3 with the same two win32-only failures,
          launchDispatch 21, the four guard suites unchanged.
        - tsc, eslint and prettier clean, and the cargo count.
        - The two commit shas.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dtg): close the Steam restart flight todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE measured in Task 1, 18 expected after dte and dtf EXPECT==PRE]</automated>
    <automated>shas=$(git log --format=%H --grep='quick-261128-dtg') && test -n "$shas" && files=$(for s in $shas; do git show --name-only --format= "$s" || exit 1; done) && printf '%s\n' "$files" | grep -c '^src-tauri/'   # no dtg commit touches Rust or a golden fixture; git's status is captured before the grep [EXPECT==0, printed as 0]</automated>
    <automated>test -f .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md && test ! -e .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dtg, 2026-11-28)$' .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'STEAM_RESTART_FLIGHT_VALUE\|enterSteamFlight\|T-81-28\|flights.rs' .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md   # the Resolution names the value, the re-entry, the kept guarantee and the unchanged Rust file [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dtg)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{ "ignored": true, "inferredParser": null }`, measured on the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The single_flight replay is at its PRE count with no Rust or fixture change from this item.
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the decision and why the own-key option was rejected, the change, the
      unchanged Rust table and golden, the `files:` note and the verified counts.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer / tray / deep link -> `dispatchSteamLaunch` | A Play of a Steam appId, possibly while Restart Steam now runs for it |
| renderer -> `restartSteamNowForAdoption` | The adoption note's Restart Steam now press, appId re-validated by `answerSteamAdoptionRestartNow` |
| TS leader -> Rust `launch_flight_end` / `launch_flight_wait` | The settled value crosses the shell as opaque JSON and comes back verbatim to every joiner |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dtg-01 | Tampering | a Play's launch running alongside a Steam restart, two quit-and-relaunch sequences at once (T-81-28) | high | mitigate | The restart keeps the shared `('steam', appId)` key, so the Play still joins it and runs its body only after the restart's flight is given back. The `test.each` asserts no launch while the restart is held, one `steam://exit`, and the launch after `steam://open/main` |
| T-dtg-02 | Spoofing | a launch leader's answer mistaken for a restart, so a Play runs a second launch | medium | mitigate | `isSteamRestartFlightValue` matches only the exact one-key shape, and no launch path settles an object. `a Play that joins a Play whose launch failed answers that failure and never enters again` and the shape test pin it |
| T-dtg-03 | Denial of Service | a Play that enters the flight again without end | low | mitigate | Each round awaits a restart leader's settle, and the loop ends the moment the Play leads or joins a launch. So it is bounded by user-started restarts. There is no timer, and the wait still ends at sidecar EOF (`abandoned`) and on shutdown |
| T-dtg-04 | Denial of Service | a restart that throws strands or rejects the Play that joined it | medium | mitigate | The restart's flight body catches its own failure and still settles the restart value. `a restart whose relaunch throws still settles the restart value` asserts the Play runs its own launch |
| T-dtg-05 | Information Disclosure | the new log line | low | accept | It carries the appId and fixed text only, the same as the existing WR-03 line |
| T-dtg-06 | Tampering | the recorded goldens and the Rust table | medium | mitigate | No `src-tauri/` path is in any dtg commit (Task 1, 2 and 3 gates), and Task 3 re-runs the single_flight replay at its PRE count |
| T-dtg-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and neither lockfile is touched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - adoptionStatus is at `2 failed, 55 passed, 57 total`, and the two failures are the named win32-only ones from PRE;
  - launchDispatch is at 16, and the four guard suites are at 399;
  - tsc, eslint (no warnings) and prettier exit 0;
  - the grep gate reads `1 2 2 1`, and one commit holds exactly the four paths.
- Task 2's battery: launchDispatch at 21, adoptionStatus and the guard suites unchanged, tsc, eslint and prettier
  clean, a comment-only glue diff, and a three-path commit.
- PRE and RED were observed before each implementation and are recorded in SUMMARY.
- Task 3's battery: the single_flight replay at PRE, no Rust path in any dtg commit, the todo moved with its
  Resolution, the rename committed, and the planning gates at 12 of 12.
- Nothing is owed to CI alone. The two environmental adoptionStatus failures are red before and after on this win32
  host and green on ubuntu CI.
</verification>

<success_criteria>
- A Play pressed while Restart Steam now runs is answered with its own launch result once the restart is over, never
  with `false` merely for having joined. The restart and the Play still never run at the same time.
- A restart that fails still lets the Play that joined it launch, and the restart's own answers are unchanged.
- The Rust table and the 24 golden single_flight cases are untouched and still replay.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dtg-fix-the-todo-at-planning-todos-pending-2026-11-28-steam-rest/261128-dtg-SUMMARY.md` when done.
</output>
