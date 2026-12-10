# Phase 96.1 deferred items

## From 96.1-07 (2026-12-10)

- `src/backend/__tests__/sharedBridgeBottleRetired.test.ts` fails on `src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs: R1 DEFAULT_BRIDGE_BOTTLE_NAME used as a lookup`. `guard.rs` has not changed since `4b0a4ad0b0` (96.1-02), which introduced the `strip_prefix(DEFAULT_BRIDGE_BOTTLE_NAME)` in `per_game_app_id`, so the failure predates 96.1-07 and is out of its scope. The prefix use is the per-game name rule, not a lookup of the shared bottle; the test's R1 allow-list needs the guard's use admitted (or the guard to take the prefix another way). Not touched here.
  - **Resolved by the orchestrator (2026-12-10), before 96.1-08:** fixed in the source, as the test's rule demands, with no widening of R1. `per_game_app_id` now takes the id after the last dash and requires the name to round-trip through `bridge_bottle_name_for` (the allowed `{DEFAULT_BRIDGE_BOTTLE_NAME}-` `format!` form). The import is dropped. Bottle lib tests (96), the `golden_bottle_lifecycle` replay, clippy `-D warnings`, `sharedBridgeBottleRetired` and the port-complete jest all pass.
