# Phase 98.2 deferred items

## From 98.2-01 (2026-12-19)

Code left unreachable by the retirement of the launch hook channel. None of it was in the plan's files.

- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`: the `sidecar_lost` path (a launch hook answering
  `HookError("sidecar")`, then skipping the presence clear and the GOG playtime post). No hook answers `sidecar` now.
- `src/backend/logger/targetWriter.ts`: the `rotationOwed` option, `rotationClaimed` and the "return the rotation to the
  funnel" branch have no production caller; only `targetWriter.test.ts` reaches them.
- `src-tauri/crates/gamelib-nile/src/launch/hooks.rs` and `gamelib-sideload/src/launch/hooks.rs`: `answer` and
  `hook_refusal` (the port of the TS frame handler) are called only by each crate's `golden_hooks.rs` replay.

## From 98.2-02 (2026-12-19)

Code left without a production caller by the retirement of the runner-call path and the six library and known-fix
channels. None of it was in the plan's files.

- `src/backend/logger/index.ts`: `getRunnerLogWriter` (and its `runnerLogWriters` map) had one production caller, the
  boot wiring of the adapter's `callRunner`. Only tests reach it now (`loggerWriters.test.ts`, and the Steam bottle tests
  that mock or spy it).
- `src-tauri/crates/gamelib-launch`: the `launch_runner_call` op (dispatched by name) is now reached only by the shell's
  kill, abort and tracked-kill tests (`launch_dispatch.rs`), `bin/stub_game.rs` and the crate's own tests.
