# Phase 98.2 deferred items

## From 98.2-01 (2026-12-19)

Code left unreachable by the retirement of the launch hook channel. None of it was in the plan's files.

- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`: the `sidecar_lost` path (a launch hook answering
  `HookError("sidecar")`, then skipping the presence clear and the GOG playtime post). No hook answers `sidecar` now.
- `src/backend/logger/targetWriter.ts`: the `rotationOwed` option, `rotationClaimed` and the "return the rotation to the
  funnel" branch have no production caller; only `targetWriter.test.ts` reaches them.
- `src-tauri/crates/gamelib-nile/src/launch/hooks.rs` and `gamelib-sideload/src/launch/hooks.rs`: `answer` and
  `hook_refusal` (the port of the TS frame handler) are called only by each crate's `golden_hooks.rs` replay.
