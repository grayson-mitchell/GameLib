---
phase: quick-261128-dtd
plan: 01
status: complete
subsystem: launch funnel
tags: [launch, verboseLogs, launch_facts, golden-funnel]
commits: 2
plan_head_before: bf2553927
plan_head_after: 0b1c6fa8f
key-files:
  modified:
    - src/backend/launchrust/funnelHooks.ts
    - src/backend/launchrust/__tests__/managerHooks.test.ts
    - src-tauri/crates/gamelib-launch/src/hooks.rs
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/src/bin/stub_game.rs
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
  moved:
    - .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md -> completed/
---

# Quick 261128-dtd: the game's settings own verboseLogs, launch_facts reads the global settings once

The game's settings are now the only owner of `verboseLogs`. `launch_facts` no longer reads the TS game config store (a second store and a second read of the global settings) and answers no separate key. `LaunchFacts` lost its field (it keeps `deny_unknown_fields`). `lead` binds the value once for the log open, the two forced warnings and the Wine check. The wire and the strict decoder changed in one commit.

## Commits

- `eaf1d8f23` fix: eight paths (TS handler and test, `hooks.rs`, `run.rs`, `tests/funnel.rs`, and the three Rust doubles). No fixture in it.
- `0b1c6fa8f` docs: the todo moved to `completed/` by `git mv`, with its `## Resolution (quick 261128-dtd, 2026-11-28)`.

## Counts (PRE measured after dtc, before editing; POST after)

| Check | PRE | RED | POST |
|-------|-----|-----|------|
| `--test funnel` | 16 | 17 passed, 1 failed (`the_game_settings_alone_decide_...`) | 18 |
| `--lib funnel::` | 22 | | 22 |
| `--test single_flight` | 13 | | 13 |
| `--test stub_game` | 15 | | 15 |
| shell `launch_facts_sends_runner_and_app` / `launch_run_reaches_the_funnel` | 1 / 1 (plan, measured at a832fa684) | | 1 / 1 |
| `managerHooks` jest | 59 | 58 passed, 1 failed (the `launch_facts` test) | 59 |

Also green: scoped prettier over the two TS paths, eslint (0 errors, 9 warnings, the plan's ceiling), `pnpm codecheck`, `cargo fmt --check`, clippy `+1.99.1 -D warnings`, `pnpm planning-gates` 12/12. All region gates hold: TS case has no game config read or separate key and one `config.getSettings()`; no `verbose_logs` in `LaunchFacts`; no `facts.verbose_logs` in `run.rs`; 2 code reads of `settings.get("verboseLogs")`; 1 `launch_facts(` call; 4 `facts.global.*` flags; 0 `global_settings` under `funnel/`; fixtures unchanged.

## Guard mutations (both bit, files restored)

- Opening the log with `true` instead of the binding: `the_game_settings_alone_decide_the_per_game_log_and_its_warnings` and `golden_funnel_compared_at_its_floor` failed.
- Restoring the game config read in the TS handler: the `launch_facts` jest test failed (1 failed, 58 passed).

## Deviations from Plan

None. The Task 2 stub-game doubles already carried `verboseLogs: true`, so none needed the key added. Tasks 1 and 2 were committed together as the plan required.

## Decision for the user to review

The executor made the ownership decision the todo asked for (the plan's own Claude's-discretion call): the game's settings own `verboseLogs`. Trade-off: where the cached game config snapshot lags a global default changed after it loaded, for a key the game never set, the log now follows that snapshot like every other setting. No recorded golden case disagrees (54 on/on, 5 off/off), so `deltas.json` is untouched.

## Left to Phase 98

The Wine check's default-wine read and the engine step's bottle preparation still read the global document through Rust's own reader (recorded in the todo's Resolution).

## Pre-existing failures observed

None in the plan's named tests.

## Known Stubs

None.

## Self-Check: PASSED

Both commits exist (`eaf1d8f23`, `0b1c6fa8f`); the completed todo exists and the pending one is gone; STATE.md and the summary are the only uncommitted tracked-file changes besides this file.
