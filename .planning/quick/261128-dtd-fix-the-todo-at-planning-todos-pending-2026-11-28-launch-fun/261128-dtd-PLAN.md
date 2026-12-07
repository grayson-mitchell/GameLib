---
phase: quick-261128-dtd
plan: 01
type: execute
wave: 7
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
  - "261128-dta"
  - "261128-dtb"
  - "261128-dtc"
files_modified:
  - src/backend/launchrust/funnelHooks.ts
  - src/backend/launchrust/__tests__/managerHooks.test.ts
  - src-tauri/crates/gamelib-launch/src/hooks.rs
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/tests/funnel.rs
  - src-tauri/crates/gamelib-launch/src/bin/stub_game.rs
  - src-tauri/crates/gamelib-launch/tests/single_flight.rs
  - src-tauri/crates/gamelib-launch/tests/stub_game.rs
  - .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md
  - .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md
files_deleted:
  - .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md
autonomous: true
requirements:
  - "quick:261128-dtd"

must_haves:
  truths:
    - "The game's settings own `verboseLogs`. One value, read from the settings `launch_facts` answers, decides the per-game log (disabled when it is off or `disableLogs` is on), the two forced warnings, the Wine check's game-log lines and the scripts' verbose flag. The engine overlay copies every stored key, so it carries the same value"
    - "A game whose settings turn `verboseLogs` off gets the two forced warnings and a disabled per-game log, with no `End of log`. This holds even when the TS game config store said on. A game whose settings turn it on gets no warning and a written log. Over the tracer that is event for event the tracer's golden, even when the game config store said off"
    - "`launch_facts` answers no separate `verboseLogs`. The TS handler no longer calls `gameConfigs.get(appName).getSettings()`, a second store and a second read of the global settings, because `readSettings` merges them. It reads the global settings once, with `config.getSettings()`. Rust's `LaunchFacts` has no such field, and with `deny_unknown_fields` a reply carrying it is refused. Both ends change in one commit"
    - "The Rust funnel reads its global facts once per launch. It makes one `launch_facts` call. `minimizeOnLaunch`, `noTrayIcon`, `disableLogs` and `disablePlaytimeSync` are read from that call's `global` and nowhere else, and no file of `funnel/` reads the global settings itself"
    - "All 59 `golden/funnel` cases replay with `deltas.json` unchanged, and every recorded case has the two `verboseLogs` stores agree (54 on/on, 5 off/off), so the decision needs no delta. `single_flight` (13), `stub_game` (15), `--lib funnel::` (22) and the shell's two `launch_facts` tests keep their counts. No recorded fixture changes"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, and gained a `## Resolution (quick 261128-dtd, 2026-11-28)` section. The section records the decision, its trade-off and the engine-layer global reads left to the global settings' move"
  artifacts:
    - path: src/backend/launchrust/funnelHooks.ts
      provides: "`launch_facts` answers the info, the settings, nativeness, the four global settings read once and `cliNoGui`, with no second store read"
      contains: "261128-dtd"
    - path: src/backend/launchrust/__tests__/managerHooks.test.ts
      provides: "The launch_facts test: the stores disagree, the answer carries the game's settings and no separate key, the game config store is never asked, and the global settings are read once"
      contains: "261128-dtd"
    - path: src-tauri/crates/gamelib-launch/src/hooks.rs
      provides: "`LaunchFacts` without the game-config field, with its doc and the trait method's doc rewritten"
      contains: "261128-dtd"
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "`lead` binds the game settings' `verboseLogs` once. The binding feeds the log open, the forced warnings and the Wine check's arguments, with a comment recording the decision"
      contains: "LaunchLog::open("
    - path: src-tauri/crates/gamelib-launch/tests/funnel.rs
      provides: "The replay's facts without the second store. Two tests: `the_game_settings_alone_decide_the_per_game_log_and_its_warnings` and `no_recorded_case_reads_two_different_verbose_logs`. One module-doc sentence"
      contains: "the_game_settings_alone_decide_the_per_game_log_and_its_warnings"
    - path: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      provides: "Its two launch-facts doubles answer the game settings alone"
    - path: src-tauri/crates/gamelib-launch/tests/stub_game.rs
      provides: "Its launch-facts double answers the game settings alone"
    - path: src-tauri/crates/gamelib-launch/src/bin/stub_game.rs
      provides: "The stub game's launch facts answer the game settings alone"
  key_links:
    - from: src/backend/launchrust/funnelHooks.ts
      to: src-tauri/crates/gamelib-launch/src/hooks.rs
      via: "answerFunnelHook launch_facts -> {gameInfo, settings, isNative, global, cliNoGui} -> SidecarManagerHooks::launch_facts decodes LaunchFacts with deny_unknown_fields (a key the struct lacks is bad-reply)"
      pattern: "deny_unknown_fields"
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/log.rs
      via: "lead: verbose_logs = truthy(settings.get(\"verboseLogs\")) -> LaunchLog::open(.., facts.global.disable_logs, verbose_logs) and the forced warnings under the same value -> CheckWineArgs.verbose_logs"
      pattern: "facts.global.disable_logs,"
---

<objective>
Settle the launch funnel's two `verboseLogs` stores and its repeated global-settings reads. The game's settings own
`verboseLogs`, and one value read from them decides the per-game log and its warnings. `launch_facts` stops reading
the TS game config store a second time, and with it the second read of the global settings. Then close the todo.

What the code does today (measured at `a832fa684`). Siblings dt7 to dtc will have shifted the line numbers in
`run.rs` and `tests/funnel.rs`, so find each spot by its text.
- `src/backend/launchrust/funnelHooks.ts`, the `launch_facts` case (78-100):
  - It reads `game.getSettings()`.
  - Under the comment `The per-game config is a different store from settings`, it then reads
    `deps.gameConfigs.get(appName).getSettings()` for `verboseLogs` (84-86).
  - Then it reads `deps.config.getSettings()` once for the four global flags (87).
  - It answers `verboseLogs` as its own key (92).
  - `GameConfig.readSettings` (`src/backend/game_config.ts` 141-181) merges `globalConfig.getSettings()`. So the
    second store read is also a second read of the global settings.
- `src-tauri/crates/gamelib-launch/src/hooks.rs`:
  - `LaunchFacts` (51-68, `deny_unknown_fields`) carries that value as `verbose_logs` (62-63). Its doc calls it a
    D-20 candidate.
  - The trait method's doc (150-151) names it.
- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`, in `lead`:
  - The log opens with `LaunchLog::open(.., facts.global.disable_logs, facts.verbose_logs)` (411-417): that is the
    game config store.
  - The two forced warnings are under `if !truthy(settings.get("verboseLogs"))` (418-431): that is the game's
    settings.
  - The Wine check gets `verbose_logs: truthy(settings.get("verboseLogs"))` (507). dt7 moves it into an inner block
    and keeps the line.
  - `launch_script_args` reads the same key from the settings it is given (232).
  - So when the two stores disagree, a game gets "IMPORTANT: Logs are disabled" over a log that is written, or a
    disabled log with no warning.
- The global half is already one read on the Rust side:
  - `lead` calls `launch_facts` once (322).
  - It reads `minimize_on_launch` and `no_tray_icon` (392), `disable_logs` (415 and the Wine-check args) and
    `disable_playtime_sync` (the tail) from `facts.global` only.
  - No file of `src/funnel/` references `global_settings` (grep: 0).
  - The TS funnel's three to five `config.getSettings()` reads were in `launcher.ts`, deleted in 88.3-17
    (`6a42fbb6e`).

Which store owns `verboseLogs` (the todo asks for a decision; Claude's discretion, recorded here): the game's settings
(`game.getSettings()`, the `settings` of `launch_facts`).
- The launch takes every other per-game setting from them: the wine, the scripts, the saves and the launch option.
- They already decide three of the four uses: the warnings, the scripts' verbose flag and the Wine check's lines.
  Only the log's disabled flag came from the other store.
- For a bridge-eligible Steam game, `game.getSettings()` is what the Settings screen reads and writes
  (`settingsFlowRegistration.ts` routes Steam games through `getGame().getSettings()`). It is
  `getSteamBottleSettings()`, which spreads the global settings, with the title's own `verboseLogs` over it
  (`TITLE_AUTHORITATIVE_KEYS`, `steam/titleSettings.ts`).
- For every other runner, both reads are the same `GameConfig`: the cached `.config`, or a fresh `getSettings()`.
  `setSetting` updates `.config`, so the two differ only where `.config` lags a global default changed after it
  loaded, for a key the game never set. That lag already applies to every setting the launch reads, and it moves
  with the game config into Rust (91, 92, 92.1). Making the log follow the same snapshot keeps one launch
  self-consistent.
- Rejected: making the game config store the owner. That keeps the second read and its global read. It overrides
  one key of `settings` with a store the launch takes nothing else from. And for Steam it is not the store the
  Settings screen shows.
- The engine overlays (`build_crossover_game_settings`, `build_plain_prefix_settings`,
  `build_fallback_game_settings` in `gamelib-engine/src/tool_settings.rs`) start from the stored settings and insert
  only wine keys. So `verboseLogs` is the same value before and after the overlay, and `launch_script_args` needs no
  change.

Left out of this item (recorded in the Resolution, not silently dropped):
- The Wine check's `PrepareDeps::global_default_wine` (`prepare/deps.rs` near 311) reads the global document. It does
  so only after the game's wine was found invalid (`check_wine.rs` near 308).
- The engine step's bottle preparation (`gamelib-engine/src/launch/step.rs` 266 and 762) reads it as well.
- Those reads go through Rust's own reader, `gamelib_engine::config::global_settings`. They read keys the funnel's
  facts never carry (the default wine, the global engine), and their steps serve other callers too (Steam bottle
  provisioning, the GOG and Nile setups).
- Folding them into the launch's one read needs one owner of the global settings' defaults. TS's
  `createGlobalConfig` and Rust's `global_settings` (with its PATH default wine) differ today. That is the global
  settings' move, which `88-RESEARCH.md` (line 199, "config 98") and the todo's own Fix assign to Phase 98.

No golden case shows the disagreement:
- In all 59 `golden/funnel` cases, `scenario.gameSettings.verboseLogs` equals `scenario.gameConfigSettings.verboseLogs`
  (54 true, 5 false: `funnel--pairwise-02`, `-04`, `-06`, `-07`, `-10`).
- A delta must be applied by a case or `golden_funnel_compared_at_its_floor` fails. So, as dt7 did, the change is
  recorded in the code, in non-golden tests and in the Resolution, not in `deltas.json`.

Built on dt7 to dtc (all land first, on the same files):
- From dt7: `case_named(id)` and `replay_with`, whose facts JSON this plan edits; dt7's Wine-check block, whose
  argument line this plan edits in place.
- From dt7, dta and dtc: the module doc's paragraph on non-golden tests, which this plan extends by one sentence.
- From dtb: the drop pass in `tests/single_flight.rs`'s `expected_events`, untouched here.
- This plan redefines nothing of theirs.

Purpose: a game's verbose-logs switch means one thing for a whole launch. A launch no longer reads the global settings
a second time through the game config.
Output: the funnel and the TS handler with their tests, and the remaining Rust doubles (one commit across two tasks,
because the wire and its strict decoder change together). Then the todo is closed (a second commit).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md
@.planning/quick/261128-dt7-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-win/261128-dt7-PLAN.md
@.planning/quick/261128-dtc-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-tot/261128-dtc-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/run.rs
@src-tauri/crates/gamelib-launch/tests/funnel.rs
@src/backend/launchrust/funnelHooks.ts

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, sequential on `main`, no worktree. dt7 to dtc have landed before this runs. dte to dth
  follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- The shell package `gamelib-shell` has no lib target. Its tests run with `--bins`.
- `tests/funnel.rs`, `tests/single_flight.rs` and `tests/stub_game.rs` have no cfg gate and run here.
  `managerHooks.test.ts` is green here (not among the Windows-local jest failures). Nothing in this plan is owed to
  CI alone.
- Rust shutdown contract and sidecar exit contract: no new spawn, task, timer, handle or exit work. The change
  removes one read and one field.
- Dev rebuilds the sidecar on every `pnpm tauri:dev:run` (`pnpm build:sidecar`), and the packaged SEA is built from
  the same tree. So the TS answer and the Rust decoder always ship together, provided they land in one commit.

Measured at `a832fa684` (before dt7):
- `--test funnel` 5 passed, `--lib funnel::` 22, `--test single_flight` 13, `--test stub_game` 15.
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-shell --bins launch_facts_sends_runner_and_app`: 1
  passed. `... --bins launch_run_reaches_the_funnel`: 1 passed. About 14 s on a warm target.
- `npx jest --runTestsByPath src/backend/launchrust/__tests__/managerHooks.test.ts`: 59 passed.
- `npx eslint` over `funnelHooks.ts` and `managerHooks.test.ts`: exit 0, 0 errors, 9 warnings (one of them the
  game config double's async `getSettings` at test line 113).
- `npx prettier --check` over the same two files: exit 0. `pnpm -s codecheck`: exit 0 (measured by dtb's plan).
- clippy (`+1.99.1`, `-D warnings`) exit 0, `cargo fmt --check` exit 0, `pnpm -s planning-gates` 12/12.
- Expected `--test funnel` once dtc lands: 16 (dt7 8, dt8 9, dt9 10, dta 12, dtb 13, dtc 16). Measure again before
  editing (PRE) and record it in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured):
- `funnelHooks.ts` and `managerHooks.test.ts` report `{"ignored":false,"inferredParser":"typescript"}`, so Task 1
  carries a scoped `npx prettier --check` over them.
- `hooks.rs` and the other `.rs` files report `{"ignored":false,"inferredParser":null}`. Prettier has no parser for
  `.rs` and `--check` would exit 2, so `cargo fmt --check` is their formatter check.
- Both todo paths report `{"ignored":true,"inferredParser":null}`.

Golden facts (read, never edited):
- The tracer `funnel--native-legendary-plain`:
  - its scenario is legendary `alpha`, linux, native, `disableLogs: false`, with `verboseLogs` true in both stores;
  - its golden's one `gameLog` event is `============= End of log =============` (`rotate: true`), after the `launch`
    hook event.
- `funnel--pairwise-04` (both stores false): its golden's `gameLog` events are exactly the two forced warnings. They
  are `IMPORTANT: Logs are disabled` (`rotate: true`), then
  `Turn on Verbose logs in the game's settings (Advanced tab) before reporting an issue.`, with no `End of log`.
- `LaunchLog::close` writes `End of log` unforced, so a disabled log never has one. Only the forced warnings reach a
  disabled log.

The Rust doubles that answer the removed key today (each a JSON decode, so a leftover key panics at run time, not at
compile time):
- `tests/funnel.rs`, in the replay's facts (`"verboseLogs": s["gameConfigSettings"]["verboseLogs"]`);
- `tests/single_flight.rs`, twice: its scenario double (`self.settings["verboseLogs"]`) and the shutdown test's
  facts;
- `tests/stub_game.rs`, once;
- `src/bin/stub_game.rs`, once.
- Every settings value those last three carry already has `verboseLogs: true`. That covers `facts_json()`,
  `funnel_ctx`'s settings, `after_script_settings()` and the bin's settings, so their logs stay as they were.
- The shell's tests in `src-tauri/src/launch_dispatch.rs` (3099, 3242) answer facts without the key and need no
  change.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | `config.getSettings()` read for `minimizeOnLaunch`/`noTrayIcon`, `disableLogs`, `disablePlaytimeSync` and inside the Wine check | Task 1: the Rust funnel asks once and reads the four from `facts.global` (gates); the TS test pins one `config.getSettings()` per `launch_facts`; Task 3 records the engine-layer reads left to Phase 98 |
| GOAL (todo Problem) | `verboseLogs` from two stores, `game.getSettings()` and `gameConfigs.get(app).getSettings()` | Task 1 (the TS handler reads the game's settings only; the Rust facts lose the field) |
| GOAL (todo Problem) | The Rust funnel keeps both values (`settings.verboseLogs`, `LaunchFacts.verbose_logs`) | Task 1 (one binding from the settings) and Task 2 (the remaining doubles) |
| GOAL (todo Fix) | Read the global settings once per launch | Task 1 (the second store read and its hidden global read are gone; one `launch_facts`) |
| GOAL (todo Fix) | Decide which store owns `verboseLogs` | Task 1 (the game's settings; reasons in the objective, the code comments and Task 3's Resolution) |
| GOAL (todo Fix) | Both belong to Phase 98 and the game config's move into Rust | Task 3 Resolution: what this quick moved, and what stays with 98 (one reader of the global settings) and 91/92/92.1 (the game config snapshot) |
| GOAL (todo `files:`) | `launcher.ts`, `run.rs`, `playtime.rs` | `launcher.ts` deleted in `6a42fbb6e`; `run.rs` Task 1; `playtime.rs` reads no setting (grep), so no change |
| GOAL (todo `found_by`) | every case of `golden/funnel` | Task 1 (`no_recorded_case_reads_two_different_verbose_logs`: all 59 agree, so no delta) |
| CONTEXT (planner brief) | Golden-delta convention, reuse earlier helpers | No delta (no case is changed, and an unused delta fails the floor test, dt7's precedent); `case_named` reused |
| CONTEXT (planner brief) | Move the todo to `completed/` | Task 3 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The game's settings own verboseLogs, end to end from the TS answer to the per-game log</name>
  <files>src/backend/launchrust/funnelHooks.ts, src/backend/launchrust/__tests__/managerHooks.test.ts, src-tauri/crates/gamelib-launch/src/hooks.rs, src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/tests/funnel.rs</files>
  <precondition>dtc has landed: `grep -c 'total-played-rounds-to-the-nearest-minute' src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json` is 1 and `grep -cE 'fn (case_named|replay_with)\(' src-tauri/crates/gamelib-launch/tests/funnel.rs` is 2; halt if not.</precondition>
  <read_first>
    - src/backend/launchrust/funnelHooks.ts lines 26-35 (`FunnelHookDeps`) and the `launch_facts` case (78-100).
    - src/backend/launchrust/__tests__/managerHooks.test.ts lines 55-135 (`FakeGame`, `fakeGame`, `Rig`, `rigOver`) and the `launch_facts answers ...` test (455-476).
    - src-tauri/crates/gamelib-launch/src/hooks.rs lines 36-68 (`GlobalFacts`, `LaunchFacts`) and 150-158 (the `launch_facts` trait method).
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs:
      - the module doc's first paragraph, as dtb and dtc left it;
      - in `lead`, from `let mut log = LaunchLog::open(` through the two forced warnings;
      - the Wine-check block's `CheckWineArgs` (as dt7 left it).
    - src-tauri/crates/gamelib-launch/tests/funnel.rs:
      - the module doc's paragraph on non-golden tests (dt7's, extended by dta and dtc);
      - `replay_with` (where it builds `facts`);
      - dt7's `case_named`;
      - `expected_events`;
      - the tracer test (the shape to compare a whole transcript).
  </read_first>
  <behavior>
    Rust, two new top-level `#[test]`s in `tests/funnel.rs`.

    `the_game_settings_alone_decide_the_per_game_log_and_its_warnings` covers two directions. Each one clones
    `case_named(TRACER)`, edits the clone's scenario in memory and replays it with its own `used`. The scenario's
    `gameConfigSettings` is the TS recorder's second store. The test sets it against the game's settings to show it no
    longer decides anything.
    - Off:
      - set `scenario.gameSettings.verboseLogs` to `false` and `scenario.gameConfigSettings.verboseLogs` to `true`;
      - the `text` values of the `gameLog` events in `got.events` equal, in order, the `text` values of the `gameLog`
        events of `expected_events("funnel--pairwise-04", ..)`, which are the two forced warnings;
      - no `gameLog` event of `got` has a `raw` of `============= End of log =============`;
      - `got.plays` equals exactly `[{"status": "done"}]`.
    - On:
      - set `scenario.gameSettings.verboseLogs` to `true` and `scenario.gameConfigSettings.verboseLogs` to `false`;
      - `first_difference(&got.events, &expected_events(TRACER, &used))` is `None`, with the difference in the panic
        message;
      - `got.plays` equals exactly `[{"status": "done"}]`.
    - At HEAD both directions fail, because the log follows the game config store. Off writes `End of log`. On writes
      none.

    `no_recorded_case_reads_two_different_verbose_logs`:
    - for every case of `cases()`, `scenario.gameSettings.verboseLogs` equals `scenario.gameConfigSettings.verboseLogs`;
    - the message names the case id and says that a recorded case where they disagree needs a delta, now that the
      game's settings own the key (quick 261128-dtd);
    - it passes at HEAD and after: it is the reason the decision needs no delta.

    TS, the existing `launch_facts answers ...` test in `managerHooks.test.ts`, rewritten in place (the suite stays at
    59):
    - `game.getSettings` resolves `{ autoSyncSaves: true, savesPath: '/s', verboseLogs: false }`, while the rig's game
      config double still answers `{ verboseLogs: true }`, so the two stores disagree;
    - the answer `toEqual`s `{ gameInfo, settings: { autoSyncSaves: true, savesPath: '/s', verboseLogs: false },
      isNative: false, global: { the four }, cliNoGui: true }`, with no separate key;
    - `rig.gameConfigGet` was not called;
    - the global settings double was called exactly once.
    - At HEAD it fails: the answer has the extra key and the game config store was asked.

    RED and GREEN:
    - RED: write the two Rust tests and the TS test first.
      - `--test funnel`: PRE + 1 passed, 1 failed (the decision test).
      - The TS suite: 58 passed, 1 failed.
    - GREEN: `--test funnel` PRE + 2 passed, 0 failed. `--lib funnel::` keeps PRE. The TS suite is 59 passed.
      - `--test single_flight` and `--test stub_game` are red at the end of this task by design: their doubles still
        answer the removed key. Task 2 fixes them before the one commit.
  </behavior>
  <action>
    Measure PRE first. Record each passed count in SUMMARY. The expected values are after dtc.
    - `--test funnel`: 16.
    - `--lib funnel::`: 22.
    - `--test single_flight`: 13.
    - `--test stub_game`: 15.
    - The two shell tests: 1 each.
    - The TS suite: 59.

    Then RED: write the two Rust tests and the rewritten TS test, run both suites, and record the failing and
    passing names in SUMMARY. Then change the code.

    `src/backend/launchrust/funnelHooks.ts`, the `launch_facts` case:
    - Delete the per-game config read and its comment (the `const` that awaits the game config store's
      `getSettings()`). Delete the separate key from the answer.
    - The answer is `gameInfo`, `settings`, `isNative`, `global` (from the one `deps.config.getSettings()`, unchanged)
      and `cliNoGui`.
    - Add a two-line comment where the read was. The game's settings own the verbose-logs switch (quick 261128-dtd):
      the funnel reads it from `settings`. A second store would be a second read of the global settings too, because
      the game config's `getSettings` merges them.
    - Leave `FunnelHookDeps` alone: `wine_settings_write` still uses `gameConfigs`. Change nothing else in the file.

    `src/backend/launchrust/__tests__/managerHooks.test.ts`:
    - In `rigOver`, name the global settings double. Bind the `jest.fn` that `deps.config.getSettings` uses to a
      `configGetSettings` const, return it from the rig, and add `configGetSettings: jest.Mock` to the `Rig` interface.
    - Rewrite the `launch_facts answers ...` test as `<behavior>` says. Its title becomes `launch_facts answers the
      info, the settings (which own verboseLogs, quick 261128-dtd), nativeness, the four global settings read once and
      cliNoGui`.
    - Replace its closing comment and the `toHaveBeenCalledWith('some-app')` assertion with the two assertions:
      `gameConfigGet` was not called and `configGetSettings` was called once.
    - Change no other test. The rig's game config double keeps its `getSettings`: the test needs a second store that
      disagrees.

    `src-tauri/crates/gamelib-launch/src/hooks.rs`:
    - Remove the per-game field (`#[serde(default)]` and its `bool` line) from `LaunchFacts`. Keep
      `deny_unknown_fields`.
    - Rewrite the struct's doc. It holds the TS `getGameInfo()` and `getSettings()` answers as JSON the funnel reads by
      key, whether the game is native, the global settings and `isCLINoGui`. The game's settings own `verboseLogs`
      (quick 261128-dtd), where the TS also read it from the game config store and let that read decide the per-game
      log (D-20, recorded by 88.3-01).
    - Rewrite the `launch_facts` trait method's doc to name `getGameInfo`, `getSettings`, `isNative` and the global
      settings only.

    `src-tauri/crates/gamelib-launch/src/funnel/run.rs`, in `lead`:
    - Right before `LaunchLog::open(`, bind `let verbose_logs = truthy(settings.get("verboseLogs"));`. `settings` is
      still the stored settings there.
    - Pass `verbose_logs` as `LaunchLog::open`'s last argument. Use `if !verbose_logs` for the two forced warnings.
    - In the Wine check's `CheckWineArgs`, the `verbose_logs` field takes the binding (field init shorthand). The block
      runs only when no engine controls the launch, so `settings` there is the stored settings and the value is the
      same.
    - Add a comment above the binding:
      - The game's settings own `verboseLogs` (quick 261128-dtd). It decides the per-game log, its two forced
        warnings, the Wine check's game-log lines and, through `launch_script_args`, the scripts' verbose flag.
      - An engine overlay copies every stored key and adds only the wine keys, so it carries the same value.
      - The TS opened the log with the game config store's `verboseLogs`, read separately. A game whose two reads
        disagreed got the warnings over a log that was written, or a disabled log with no warning (D-20).
    - In the module doc's first paragraph, change "the per-game log and its two forced warnings" to say both follow
      the game's settings' `verboseLogs` (quick 261128-dtd). Change only those words; dtb's and dtc's wording stays.
    - Leave `launch_script_args`, the scripts, the engine step, the tail and the rejection paragraph untouched.

    `src-tauri/crates/gamelib-launch/tests/funnel.rs`:
    - In `replay_with`'s facts JSON, delete the top-level line that reads `gameConfigSettings`. Rewrite the comment
      above it to name the TS `getGameInfo`, `getSettings`, `isNative` and the global settings.
    - Add the two `#[test]`s as `<behavior>` says. Use `case_named`, `replay`, `expected_events`, `first_difference`
      and `TRACER`.
    - Add one sentence to the module doc's paragraph on non-golden tests. Two tests (quick 261128-dtd) pin that the
      game's settings own `verboseLogs`. One sets the TS recorder's second store against them in both directions over
      the tracer. The other checks no recorded case has the two disagree, which is why the decision needs no delta.
    - Do not change `FUNNEL_FLOOR`, `expected_events`, `expected_plays`, `compare`, `got_plays`, `deltas.json`,
      `cases.json`, `MANIFEST.json`, any `expected/` file, or any sibling helper or test.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` and
    `npx prettier --write src/backend/launchrust/funnelHooks.ts src/backend/launchrust/__tests__/managerHooks.test.ts`
    before the checks.

    If a golden case replays differently, stop and report the event in SUMMARY. That cannot be the decision, since
    every case agrees. Do not edit a fixture.

    Do not commit. The removed field makes the other three Rust doubles refuse their own facts, and the TS answer
    and the Rust decoder have to land together. Task 2 fixes the doubles and commits all eight paths at once.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed [PRE=16 after dtc, measured first EXPECT==PRE+2 GUARD MUTATION: open the log with `true` in place of the binding (the decision test's Off direction fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>npx jest --runTestsByPath src/backend/launchrust/__tests__/managerHooks.test.ts   # Tests: passed count, 0 failed [HEAD=59 EXPECT==59 @a832fa684 GUARD MUTATION: put the game config read back (the launch_facts test fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-shell --bins launch_facts_sends_runner_and_app   # passed count: the strict decode still takes the four-key global and refuses an unknown key [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-shell --bins launch_run_reaches_the_funnel   # passed count: a facts reply with no separate key reaches the funnel and the launch hook [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <automated>npx prettier --check src/backend/launchrust/funnelHooks.ts src/backend/launchrust/__tests__/managerHooks.test.ts   # exit status; both report "ignored":false with the typescript parser, so the check is real [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>npx eslint --max-warnings 9 src/backend/launchrust/funnelHooks.ts src/backend/launchrust/__tests__/managerHooks.test.ts   # exit status: no error and no new warning [HEAD=0 (0 errors, 9 warnings) EXPECT==0 @a832fa684]</automated>
    <automated>pnpm -s codecheck   # exit status: the tsc pass over src and meta [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <!-- planner-discipline-allow: gameConfigs\|verboseLogs -->
    <!-- planner-discipline-allow: gameConfigs -->
    <!-- planner-discipline-allow: verboseLogs -->
    <automated>awk "/case 'launch_facts'/,/case 'launch':/" src/backend/launchrust/funnelHooks.ts | grep -v '^[[:space:]]*//' | grep -c 'gameConfigs\|verboseLogs'   # region-scoped, code lines only: the launch_facts case neither reads the game config store nor answers the separate key [HEAD=3 EXPECT==0 @a832fa684 GUARD MUTATION: restore the read]</automated>
    <automated>awk "/case 'launch_facts'/,/case 'launch':/" src/backend/launchrust/funnelHooks.ts | grep -v '^[[:space:]]*//' | grep -c 'config.getSettings()'   # the one global read of the case [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <!-- planner-discipline-allow: verbose_logs -->
    <automated>awk '/pub struct LaunchFacts/,/^}/' src-tauri/crates/gamelib-launch/src/hooks.rs | grep -v '^[[:space:]]*//' | grep -c 'verbose_logs'   # region-scoped to the struct: no per-game field (CheckWineArgs and LaunchLog::open keep theirs, legitimately) [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <!-- planner-discipline-allow: facts\.verbose_logs -->
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'facts\.verbose_logs'   # the funnel no longer reads a second store [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'settings.get("verboseLogs")'   # code lines reading the key: the one binding in lead and launch_script_args; the warnings and the Wine check use the binding [PRE=3 after dtc EXPECT==2]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'launch_facts('   # one ask of the managers per launch [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <automated>grep -o 'facts\.global\.[a-z_]*' src-tauri/crates/gamelib-launch/src/funnel/run.rs | sort -u | wc -l   # the four global flags, all from the one facts answer [HEAD=4 EXPECT==4 @a832fa684]</automated>
    <automated>grep -rlw 'global_settings' src-tauri/crates/gamelib-launch/src/funnel/ | wc -l   # files of funnel/ that read the global settings themselves [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>git diff --quiet -- src-tauri/crates/gamelib-launch/tests/fixtures && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: no fixture edited or added by this item (deltas.json is the siblings', committed) [PRE=0 after dtc EXPECT==0 GUARD MUTATION: add a key to golden/funnel/deltas.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/hooks.rs src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/tests/funnel.rs; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # .rs paths prettier would check: 0 (no parser), so cargo fmt above is their formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/backend/launchrust/funnelHooks.ts to the list]</automated>
  </verify>
  <done>
    - One value from the game's settings decides the per-game log, its warnings and the Wine check's lines. Neither the
      TS handler nor the Rust facts carry a second store.
    - The TS handler reads the global settings once per `launch_facts`.
    - `--test funnel` is PRE+2 and the TS suite is 59, with `--lib funnel::` and the two shell tests unchanged.
      Prettier, ESLint, codecheck and rustfmt are clean.
    - PRE and RED are recorded in SUMMARY. Nothing is committed yet.
  </done>
</task>

<task type="auto">
  <name>Task 2: The remaining launch-facts doubles answer the game's settings alone; one commit for both ends</name>
  <files>src-tauri/crates/gamelib-launch/src/bin/stub_game.rs, src-tauri/crates/gamelib-launch/tests/single_flight.rs, src-tauri/crates/gamelib-launch/tests/stub_game.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/bin/stub_game.rs lines 295-316 (`launch_facts`).
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs lines 140-153 (the scenario double's `launch_facts`) and 636-678 (`facts_json`, the shutdown test's facts).
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs lines 789-802 (`launch_facts`), 880-895 (`funnel_ctx`'s settings) and 1136-1140 (`after_script_settings`).
  </read_first>
  <action>
    In each launch-facts JSON below, delete only the top-level per-game line, which sits next to `"isNative": true,`.
    Leave the `settings` value and everything else as they are:
    - `src/bin/stub_game.rs` `launch_facts`. Its settings already carry `verboseLogs: true`.
    - `tests/single_flight.rs`, the scenario double's `launch_facts`. It read the key from `self.settings`, which now
      decide it alone.
    - `tests/single_flight.rs`, the shutdown test's facts. `facts_json()` carries `verboseLogs: true`.
    - `tests/stub_game.rs` `launch_facts`. Every settings value its hooks are built with carries `verboseLogs: true`
      (`funnel_ctx` and `after_script_settings`).

    If a settings value one of these doubles answers lacks `verboseLogs: true`, add the key to that settings value,
    so the double's log stays enabled as before, and name it in SUMMARY.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    Commit once, staging exactly the eight paths of Tasks 1 and 2: `funnelHooks.ts`, `managerHooks.test.ts`,
    `hooks.rs`, `run.rs`, `tests/funnel.rs`, `src/bin/stub_game.rs`, `tests/single_flight.rs` and
    `tests/stub_game.rs`.
    - `git add` the eight paths.
    - `git commit -m "fix(quick-261128-dtd): the game's settings own verboseLogs, and launch_facts reads the global settings once" -m "<body>" -- <the eight paths>`.
    - The body has three bullets:
      - TS: `launch_facts` no longer reads the game config store, which was a second store and a second global
        read, and answers no separate key;
      - funnel: `LaunchFacts` loses the field, and one value from the game's settings opens the per-game log, gates
        its two warnings and feeds the Wine check; the Steam reason and the snapshot trade-off go in one line;
      - tests: two non-golden tests over the tracer and every recorded case, and the launch_facts TS test with the
        stores disagreeing. No golden changes, because every recorded case agrees.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed: its doubles decode again and a rejected leader still settles [PRE=13 EXPECT==PRE GUARD MUTATION: leave the key in the scenario double (every launch case panics on the facts decode)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed: the stub game binary and its test double [PRE=15 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed: unchanged by this task [EXPECT==Task 1's count]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- src-tauri/crates/gamelib-launch/src/hooks.rs) && printf '%s\n' "$s" | grep -c '^fix(quick-261128-dtd)'   # the commit landed; path-scoped so a concurrent session's commit is not read; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>c=$(git log -1 --format=%H -- src-tauri/crates/gamelib-launch/src/hooks.rs) && n=$(git show --name-only --format= "$c") && printf '%s\n' "$n" | grep -c .   # the commit holds exactly the eight paths [EXPECT==8 GUARD MUTATION: commit Task 1 alone (5)]</automated>
    <automated>c=$(git log -1 --format=%H -- src-tauri/crates/gamelib-launch/src/hooks.rs) && git diff --quiet "$c~1" "$c" -- src-tauri/crates/gamelib-launch/tests/fixtures   # exit status: the commit changes no fixture [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/bin/stub_game.rs src-tauri/crates/gamelib-launch/tests/single_flight.rs src-tauri/crates/gamelib-launch/tests/stub_game.rs; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths this task writes that prettier would check: 0 (three .rs files, no parser), so cargo fmt above is the formatter check; Task 1 checked the two TS paths [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/backend/launchrust/funnelHooks.ts to the list]</automated>
  </verify>
  <done>
    - Every Rust launch-facts double answers the game's settings alone.
    - `single_flight` is 13, `stub_game` 15 and `--test funnel` Task 1's count. Clippy and rustfmt are clean.
    - One commit holds exactly the eight paths, with no fixture in it.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md (23 lines)
    - .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md, its `## Resolution` section only. That is dtc's, the sibling shape: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose.
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dtd, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.**
        - The TS handler behind `launch_facts` read the game's settings, then the game config store for the one
          key, then the global settings.
        - The game config's `getSettings` merges the global settings, so that was a second global read.
        - The Rust funnel opened the per-game log with the second store's value and wrote the forced warnings, the
          scripts' flag and the Wine check's lines from the first.
        - The TS funnel's three to five global reads were in `launcher.ts`, deleted in 88.3-17 (`6a42fbb6e`). The
          Rust funnel already asked once and read the four flags from `facts.global`.
      - **Decision.** The game's settings own `verboseLogs`. Give the reasons from the objective:
        - every other per-game setting of the launch comes from them;
        - they already decided three of the four uses;
        - for a bridge-eligible Steam game they are what the Settings screen reads and writes, with the title's own
          `verboseLogs` over the bottle settings (name `TITLE_AUTHORITATIVE_KEYS`);
        - for every other runner the two reads are the same game config, the cached snapshot or a fresh read.
        Give the trade-off: where the snapshot lags a global default changed after it loaded, for a key the game
        never set, the log now follows the snapshot as every other setting does. That lag is the game config's own
        and moves with it into Rust (91, 92, 92.1). Name the rejected alternative and why.
      - **Change.**
        - The TS handler no longer reads the game config store and answers no separate key.
        - `LaunchFacts` lost the field.
        - `lead` binds the value once for the log, the warnings and the Wine check.
        - The overlay carries the same value, so the scripts needed no change.
        - The wire and the strict decoder changed in one commit.
      - **Tests.**
        - No recorded case has the two stores disagree (54 on/on, 5 off/off), so `golden/funnel/deltas.json` is
          untouched, and `no_recorded_case_reads_two_different_verbose_logs` keeps it so.
        - `the_game_settings_alone_decide_the_per_game_log_and_its_warnings` sets the old second store against the
          game's settings in both directions over the tracer.
        - The TS `launch_facts` test pins one global read and no game config read.
      - **Left to the global settings' move.**
        - The Wine check's default-wine read, only after a game's wine is found invalid, and the engine step's
          bottle preparation still read the global document through Rust's own reader.
        - They read keys the facts never carry, and their steps serve other callers.
        - One read for the whole launch needs one owner of the global settings' defaults, the move `88-RESEARCH.md`
          and this todo's Fix assign to Phase 98.
      - **`files:`.**
        - `src/backend/launcher.ts` was deleted in `6a42fbb6e`.
        - `funnel/run.rs` carries the fix, with `hooks.rs` and the TS handler.
        - `funnel/playtime.rs` reads no setting, so it needed no change.
      - **Verified.** The counts from Task 1 (`--test funnel` PRE+2, `--lib funnel::`, the TS suite 59, the two shell
        tests, prettier, ESLint, codecheck, rustfmt) and Task 2 (`single_flight`, `stub_game`, clippy), and the commit
        sha.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dtd): close the repeated settings reads and two verboseLogs stores todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md && test ! -e .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dtd, 2026-11-28)$' .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'the_game_settings_alone_decide_the_per_game_log_and_its_warnings\|Phase 98\|6a42fbb6e\|TITLE_AUTHORITATIVE_KEYS' .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md   # the Resolution names the test, the residue's owner, the TS deletion and the Steam reason (the kept Fix line already says Phase 98 once) [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dtd)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`, measured on the pending and the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the decision with its reasons, trade-off and rejected alternative, the change,
      the tests, the reads left to Phase 98 and the `files:` notes.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar `launch_facts` answer -> shell `SidecarManagerHooks` -> `LaunchFacts` (`deny_unknown_fields`) | The facts the TS handler answers, decoded strictly in Rust |
| funnel -> per-game log | Whether the game's launch log is written, and the warnings that say it is not |
| recorded golden -> replay | The 59 recorded `golden/funnel` cases are the only record of the deleted TS behaviour |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dtd-01 | Denial of Service | a sidecar that still answers the removed key, so the strict decode answers `bad-reply` and every launch fails `launch:facts:bad-reply` | medium | mitigate | Both ends land in one commit (Task 2's eight-path gate). Dev rebuilds the sidecar on every `tauri:dev:run`, and the packaged SEA is built from the same tree. The TS test pins the answer's exact keys with `toEqual`, and the shell test still decodes a reply with no separate key |
| T-dtd-02 | Repudiation | a per-game log disabled while no warning says so, or warnings over a log that was written | low | mitigate | One binding from the game's settings feeds the log open and the warnings. The decision test asserts both directions over the tracer |
| T-dtd-03 | Information Disclosure | the facts crossing the sidecar boundary | low | accept | One key fewer crosses, and nothing is added. The settings JSON already crossed and is unchanged |
| T-dtd-04 | Tampering | the recorded goldens | medium | mitigate | No fixture or `deltas.json` is edited. A working-tree `git diff --quiet` gate in Task 1 and a commit-range gate in Task 2 prove it. The agreement test proves no case needed a delta |
| T-dtd-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and neither `Cargo.lock` nor `pnpm-lock.yaml` is touched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test funnel` PRE+2 passed, the 59-case replay among them;
  - `--lib funnel::` at PRE, the TS suite at 59, and the two shell tests at 1 each;
  - prettier over the two TS paths, ESLint at 9 warnings or fewer, codecheck and `cargo fmt --check` clean;
  - the region gates hold: no game config read or separate key in the TS case and no per-game field in
    `LaunchFacts`. One `launch_facts` call, four `facts.global` flags and no `global_settings` under `funnel/`;
  - no fixture is changed.
- Task 2's battery: `single_flight` 13, `stub_game` 15, clippy clean. One commit of exactly eight paths, with no
  fixture in it.
- PRE and RED were observed before the implementation and are recorded in SUMMARY.
- Task 3's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone.
</verification>

<success_criteria>
- A game's verbose-logs switch, read from its own settings, decides its launch log and the warnings about it. The TS
  game config store is no longer a second source.
- `launch_facts` reads the global settings once, and the Rust funnel takes all four global flags from that one
  answer.
- The 59 golden funnel cases replay unchanged, and no recorded fixture is edited.
- The todo is in `.planning/todos/completed/` with a Resolution that records the decision and what is left to
  Phase 98.
</success_criteria>

<output>
Create `.planning/quick/261128-dtd-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fun/261128-dtd-SUMMARY.md` when done.
</output>
