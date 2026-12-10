# Deferred items (phase 96)

Every entry below has a disposition as of 96-26 (2026-12-10).

## Found during 96-13 (2026-12-10), out of scope

- `cargo test --bin gamelib-shell` runs 1257 tests; one fails and is not touched by 96-13:
  `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  (`src-tauri/src/steamlaunch_dispatch.rs:2318`, a `getSteamDeleteRoute` expectation). 96-13 changed nothing in
  `steamlaunch_dispatch.rs`, the delete route or the Steam launch crates. Not investigated further.
  **Disposition (96-26): pre-existing, filed.** `git log fd168a544..HEAD` over `steamlaunch_dispatch.rs`,
  `gamelib-steaminstall` and `gamelib-steamlaunch` is empty. The test plants `/usr/share/steam/...`, and
  `location::steam_libraries` adds that library only under `cfg!(target_os = "linux")`, so it fails on macOS. Todo:
  `.planning/todos/pending/2026-12-10-steamlaunch-delete-route-test-assumes-the-linux-system-steam-library.md`.
- `cargo clippy --bin gamelib-shell -- -D warnings` reports 12 errors in files 96-13 did not touch
  (`login_window/devtools.rs`, `login_window/humble_open.rs`, `login_window/humble_helpers.rs`, `native_gamepad_shape.rs`,
  `store_embed/state.rs`, `shell_state.rs`). The plan's verify clippy-checks the crate only, which is clean.
  **Disposition (96-26): pre-existing, filed.** Re-run 2026-12-10: 12 errors, in exactly those six files; none was
  touched since `fd168a544`. Todo:
  `.planning/todos/pending/2026-12-10-gamelib-shell-clippy-has-twelve-errors-in-login-window-and-store-embed-files.md`.

## Found during 96-15 (2026-12-10), out of scope

- `steambridge_dispatch::tests::a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight` (`src-tauri/src/steambridge_dispatch.rs`, the pin-resolve share test from 96-13) failed once in a full
  `cargo test --bin gamelib-shell steambridge` run (assertion at the `left == right` near line 2346) and passed alone and on two
  reruns. It reads as timing-sensitive under parallel load; 96-15 changed nothing in the pin port. Not investigated further.
  **Disposition (96-26): fixed.** The first launch's 60 ms wait can end before the resolve thread was first
  scheduled, so the `calls == 1` assertion read 0. The test now waits (bounded, 2 s) for the count to reach 1 before
  asserting. The failure did not reproduce in 60 single runs under 16 CPU hogs, so the cause is reasoned from the
  code, not observed.

## Found during 96-18 (2026-12-10), out of scope

- `pnpm find-deadcode` reports knip findings in `src/backend/testUtils/steamBridgeOracle/bottleRig.ts` (`createBottleSpawn`, `scriptEngineHost`, `BottleSpawnScript`, `EngineHostScript`) and `helperRig.ts` (`answerWith`, `createScriptedSocketFactory`, `ScriptedSocketFactory`, `SocketConnectionScript`, `SocketFrameStep`). They predate 96-18, which touches neither file.
  **Disposition (96-26): fixed.** `bottleRig.ts` was clean by 96-26; `helperRig.ts` now keeps `captureHelperLogs` only;
  the exports `sessionRig.ts` and `launchRig.ts` only used internally lost their `export`; the unreferenced
  `childBackedRunner.ts` was deleted. `pnpm find-deadcode` passes.

## Found during 96-21 (2026-12-10), out of scope

- `src/backend/__tests__/steamLaunchShimSchedule.test.ts` "every row is named by exactly its usedBy files" fails: the `SteamGameHandle` (type) row's `usedBy` does not list `src/backend/testUtils/steamBridgeOracle/launchRig.ts`, which 96-20 (`ab29520d1c`) added and which names the type. 96-21 touches neither the schedule nor the rig. Fix: add `launchRig.ts` to that row's `usedBy`.
  **Disposition (96-26): already fixed before 96-26** (the suite is green at the 96-26 start; no change needed).
- `src/backend/__tests__/fakeHomeIsolation.test.ts` failed once in the full `pnpm exec jest src/backend meta` run and passed alone on rerun (load-sensitive). Not investigated further.
  **Disposition (96-26): fixed.** It walks `meta/`, where `runTsSignals.test.ts` writes `runTs.__probe__.cjs` for a moment;
  a scan that lists the file and reads it after the unlink hits ENOENT. The walk now skips `.__probe__.` files, as nine
  other scans already did. Same fix for `phase70PassthroughCensus`, `loggerPortComplete` (seen failing in the 96-26
  run) and `nativeSeamPortComplete`. The root cause stays tracked in
  `.planning/todos/pending/2026-12-10-jest-probe-file-race-flakes-seam-and-signals-suites-under-load.md`.
