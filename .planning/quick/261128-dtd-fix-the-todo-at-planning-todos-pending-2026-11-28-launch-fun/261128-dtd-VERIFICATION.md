---
phase: quick-261128-dtd
verified: 2026-11-28T00:00:00Z
status: passed
score: 6/6 must-haves verified
---

# quick-261128-dtd Verification

Goal: the game's settings own `verboseLogs`; `launch_facts` stops reading the game config store (and the second global read); the todo moves to completed/.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | One `verboseLogs` from the game's settings drives log open, two warnings, Wine check, scripts | VERIFIED | `funnel/run.rs:437` binds `truthy(settings.get("verboseLogs"))` once; used in `LaunchLog::open` (443), the `if !verbose_logs` warnings (445), and the Wine-check args (534). `launch_script_args` reads the same key (250). |
| 2 | Disagreeing stores: settings decide | VERIFIED | `tests/funnel.rs` `the_game_settings_alone_decide_the_per_game_log_and_its_warnings` sets gameSettings/gameConfigSettings opposite in both directions; `--test funnel` 18 passed. |
| 3 | TS answers no `verboseLogs`; Rust `LaunchFacts` has no field and `deny_unknown_fields` | VERIFIED | `funnelHooks.ts:78-99` returns gameInfo, settings, isNative, global, cliNoGui, with one `config.getSettings()` and no `gameConfigs` read. `hooks.rs:56-67` has no `verbose_logs`. Keys match 1:1, so a real answer decodes. The shell test `launch_facts_sends_runner_and_app_and_decodes_the_facts_strictly` passes, and the shell fixture at `launch_dispatch.rs:3099` carries no stale key. Both changed in commit eaf1d8f23. |
| 4 | Funnel reads global facts once | VERIFIED | One `launch_facts` call (`run.rs:341`). Grep for `global_settings` in `src/funnel/` gives 0. |
| 5 | Golden replay and counts unchanged | VERIFIED | funnel 18 passed (includes the golden replay and the 2 new tests). single_flight 13, stub_game 15, `--lib funnel::` 22, shell launch_facts 1. No fixture or `deltas.json` change in eaf1d8f23 (`git diff --stat` on the fixtures dir is empty). |
| 6 | Todo moved with Resolution | VERIFIED | Gone from pending/, present in completed/ with `## Resolution (quick 261128-dtd, 2026-11-28)` (line 25). Commit 0b1c6fa8f shows a 66-line add and a 23-line delete. |

## Leftover `verbose_logs` producers and consumers
- `src/`, `meta/`: none for the launch_facts key. The only `launch_facts` TS producer is `funnelHooks.ts`.
- `src-tauri/`: the remaining `verbose_logs` hits are unrelated. They are `LaunchLog::open`'s parameter, `CheckWineArgs`, `steps.rs`, `gamelib-wine` env and `ipc_contract.rs` `LaunchCheckWineBeforeLaunchArgs`, all fed from the settings-derived binding. The four Rust doubles (funnel.rs, single_flight.rs, stub_game.rs, bin/stub_game.rs) put `verboseLogs` only inside `settings`.

## Behavioral checks run
- `npx jest --runTestsByPath src/backend/launchrust/__tests__/managerHooks.test.ts`: 59 passed. The `launch_facts` test has the stores disagree, asserts `gameConfigGet` is never called and `configGetSettings` is called once.
- cargo: the funnel, single_flight and stub_game tests plus `--lib funnel::` pass (counts above), and the shell `launch_facts` test passes.

## Gaps
None. Engine-layer global reads were deliberately left to Phase 98, as recorded in the Resolution.
