# Deferred items (95.1)

## Found by 95.1-17 (pre-existing, outside its files) — RESOLVED by the orchestrator-dispatched `fix(95.1)` commit (see git log)

- `src/backend/__tests__/safetyWireParity.test.ts` (2 cases): the bottle op's reason-literal extractor returns `guard-objects-after-cxbottle` and misses `delete-failed`. RESOLVED: `delete-failed` was moved, not dropped (95.1-10 put it in `remove_core.rs`); the test now scans `remove_per_game.rs`, `remove_bridge.rs` and `remove_core.rs`, and `BOTTLE_REMOVAL_REASONS` gained `guard-objects-after-cxbottle` and `still-present`. Neither file nor the Rust bottle op was touched by 95.1-17.
- `src/backend/__tests__/engineWinePortComplete.test.ts` (`SCHEDULE equals EXPECTED_SURVIVORS`): an extra `src/backend/enginewine/bottles.ts#removeBridgeBottle (shim)` row. `enginewine/` was not touched by 95.1-17. RESOLVED: the row is added to `EXPECTED_SURVIVORS` (68 rows).
