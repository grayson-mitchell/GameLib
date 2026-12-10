# Deferred items (phase 96)

## Found during 96-13 (2026-12-10), out of scope

- `cargo test --bin gamelib-shell` runs 1257 tests; one fails and is not touched by 96-13:
  `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  (`src-tauri/src/steamlaunch_dispatch.rs:2318`, a `getSteamDeleteRoute` expectation). 96-13 changed nothing in
  `steamlaunch_dispatch.rs`, the delete route or the Steam launch crates. Not investigated further.
- `cargo clippy --bin gamelib-shell -- -D warnings` reports 12 errors in files 96-13 did not touch
  (`login_window/devtools.rs`, `login_window/humble_open.rs`, `login_window/humble_helpers.rs`, `native_gamepad_shape.rs`,
  `store_embed/state.rs`, `shell_state.rs`). The plan's verify clippy-checks the crate only, which is clean.

## Found during 96-15 (2026-12-10), out of scope

- `steambridge_dispatch::tests::a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight` (`src-tauri/src/steambridge_dispatch.rs`, the pin-resolve share test from 96-13) failed once in a full
  `cargo test --bin gamelib-shell steambridge` run (assertion at the `left == right` near line 2346) and passed alone and on two
  reruns. It reads as timing-sensitive under parallel load; 96-15 changed nothing in the pin port. Not investigated further.

## Found during 96-18 (2026-12-10), out of scope

- `pnpm find-deadcode` reports knip findings in `src/backend/testUtils/steamBridgeOracle/bottleRig.ts` (`createBottleSpawn`, `scriptEngineHost`, `BottleSpawnScript`, `EngineHostScript`) and `helperRig.ts` (`answerWith`, `createScriptedSocketFactory`, `ScriptedSocketFactory`, `SocketConnectionScript`, `SocketFrameStep`). They predate 96-18, which touches neither file.

## Found during 96-21 (2026-12-10), out of scope

- `src/backend/__tests__/steamLaunchShimSchedule.test.ts` "every row is named by exactly its usedBy files" fails: the `SteamGameHandle` (type) row's `usedBy` does not list `src/backend/testUtils/steamBridgeOracle/launchRig.ts`, which 96-20 (`ab29520d1c`) added and which names the type. 96-21 touches neither the schedule nor the rig. Fix: add `launchRig.ts` to that row's `usedBy`.
- `src/backend/__tests__/fakeHomeIsolation.test.ts` failed once in the full `pnpm exec jest src/backend meta` run and passed alone on rerun (load-sensitive). Not investigated further.
