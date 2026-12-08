# Deferred items (95.1)

## Found by 95.1-17 (pre-existing, outside its files)

- `src/backend/__tests__/safetyWireParity.test.ts` (2 cases): the bottle op's reason-literal extractor returns `guard-objects-after-cxbottle` and misses `delete-failed`. Neither file nor the Rust bottle op was touched by 95.1-17.
- `src/backend/__tests__/engineWinePortComplete.test.ts` (`SCHEDULE equals EXPECTED_SURVIVORS`): an extra `src/backend/enginewine/bottles.ts#removeBridgeBottle (shim)` row. `enginewine/` was not touched by 95.1-17.
