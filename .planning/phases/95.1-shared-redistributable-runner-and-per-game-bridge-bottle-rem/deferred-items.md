# Deferred items (95.1)

## Found by 95.1-17 (pre-existing, outside its files) — RESOLVED by the orchestrator-dispatched `fix(95.1)` commit (see git log)

- `src/backend/__tests__/safetyWireParity.test.ts` (2 cases): the bottle op's reason-literal extractor returns `guard-objects-after-cxbottle` and misses `delete-failed`. RESOLVED: `delete-failed` was moved, not dropped (95.1-10 put it in `remove_core.rs`); the test now scans `remove_per_game.rs`, `remove_bridge.rs` and `remove_core.rs`, and `BOTTLE_REMOVAL_REASONS` gained `guard-objects-after-cxbottle` and `still-present`. Neither file nor the Rust bottle op was touched by 95.1-17.
- `src/backend/__tests__/engineWinePortComplete.test.ts` (`SCHEDULE equals EXPECTED_SURVIVORS`): an extra `src/backend/enginewine/bottles.ts#removeBridgeBottle (shim)` row. `enginewine/` was not touched by 95.1-17. RESOLVED: the row is added to `EXPECTED_SURVIVORS` (68 rows).

## Found by 95.1-20 (outside its files)

- `src-tauri/src/steamlaunch_dispatch.rs` test `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (`cargo test --bin gamelib-shell`): the first assertion gets `gamelibDelete: false` where `true` is expected, for a library path under `/usr/share/steam/...`. The file is untouched since 90.2-34 and the failure does not touch steaminstall; it looks host-dependent (macOS vs the Linux-shaped root). The rest of the shell bin suite passes (1226 passed). Not investigated further.
