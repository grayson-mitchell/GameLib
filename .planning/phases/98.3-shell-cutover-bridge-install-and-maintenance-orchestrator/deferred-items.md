# Phase 98.3 deferred items

## Failing tests before the phase (98.3-01 baseline)

none, baseline at 419f4ec14a: predates 98.3 list empty

Run from `src-tauri` on 2026-12-21, macOS arm64. The tree was 419f4ec14a plus 98.3-01's own tests and fixtures, with no
product code change.

- `cargo test --bin gamelib-shell`: 2096 passed, 0 failed, 2 ignored.
- `cargo test -p gamelib-steambridge -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-app -p gamelib-launch`:
  182 suites, 2854 passed, 0 failed.

## Environment only: two jest reds in a fresh worktree

`sidecar/__tests__/appRootResolution.test.ts` and `sidecar/__tests__/bootstrap.test.ts` (one test each) fail where
`public/bin/arm64/darwin/legendary` has not been downloaded. They are not code failures: `pnpm download-helper-binaries`
did not fetch every binary in the 98.3-01 worktree.

A fresh worktree also needs `pnpm build:sidecar-sea`, `pnpm exec vite build` and `pnpm download-helper-binaries` before
`gamelib-shell` compiles (exit 101 otherwise).

## Found by 98.3-03

- `cargo clippy --bin gamelib-shell --tests -- -D warnings` fails on `too_many_arguments` (8/7) at
  `src-tauri/src/engine_dispatch.rs:302`. 98.3-03 did not touch the file; it passes with `-A clippy::too_many_arguments`.
- Flaky once, passed on rerun:
  `store_dispatch::tests::store_frame_queue_high_water_is_logged_once_per_crossing_and_never_drops_a_frame`.
- `storeManagers/steam/bridge/bridgeVerdict.ts` and `bridge/bridgeRoute.ts` have no production importer after 98.3-03;
  only their tests read them. No 98.3 plan names them for deletion.

## Found by 98.3-08

- TS `kill` no longer reaches a running bridge Verify (it did through the TS abort registry, `cancelOnAbort` ->
  `steaminstall_cancel`). No Stop control shows during `repairing`, and exit still cancels through the shutdown token. The
  plan that ports `kill` should call `gamelib_steambridge::orchestrate::cancel::cancel_app`.
- `bridgeBottle.findBridgeInstallBottle` and `library/acfUpdateState.readAcfUpdateState` have no production caller after
  98.3-08; only tests read them. Neither is a shim, so they were left.
- A GOG repair with no credentials, or of a game that is not installed, answers stderr only, so it still notifies
  "Finished Repairing". The TypeScript did the same; the goldens pin it.

## Found by 98.3-10

- The `commandRunner` service has no production consumer. Its transport rows are re-dated 98.4; knip does not flag it.
- Stop no longer reaches TS-held AbortControllers (`bridgeInstallDriver.ts`, `installFlight.ts`); only the Steam 32-bit
  recovery `SteamRouterGame.install` uses that path until 98.3-12.
- The TS abort registry's `ifMissing: 'info'` option has no production caller.

## Found by 98.3-11

- Full `npx jest src/backend meta` in a worktree on 2026-12-21: `meta/__tests__/{msvcCallbackBaseLayout,shimAbiGate,wireExtendedCompile}.test.ts`
  fail on compile-hook timeouts (180 s and more; `wireExtendedCompile` alone also). They compile C for the Windows targets
  and read nothing this plan changed.
- `src-tauri/crates/gamelib-steampoll/src/lib.rs` still says the `steamMacArchVerdict` frame starts the i386 prompt without
  saying the shell takes it in process.

## Found by 98.3-12

- `cargo clippy --bin gamelib-shell --tests -- -D warnings` fails on `engine_dispatch.rs` `build_ctx` (too_many_arguments, 8/7).
  98.3-12 did not touch the file; with that lint allowed the run is clean.

## Found by 98.3-13

Dead TypeScript left after the bridge install route went. knip does not report any of it (tests import it, or it is an
interface member), so 98.3-13 left it outside the four file groups its plan named.

- `steam/library/acfState.ts` has no production importer. It is the only caller of `removePerGameBridgeBottle`, so
  `bridgeBottleLifecycle.ts`, `enginewine/bottles.removeBridgeBottle` and the `engine_bottle_remove_bridge` sender survive
  only through it (with `safeSteamRemove.ts` and `safety/rustSafety.ts` behind them).
- `gameSessionState.markBridgeFailedThisSession` and the `nativeInstallsInFlight` table have no production caller, and
  `mirror.bridgeFailedHas` no reader.
- `SteamSessionShim.acquireAuthenticated` has no caller (98.3-14 owns the lease side).
- `isAppleSiliconMac` has no production reader.
- `twin.ts` exports read only inside the file or by tests: `isNonCrossover`, `buildFallbackGameSettings`,
  `readBottleEngineMarkerKind`, `readBottleEngineMarkerSummary`, `isPinnedEngineInstalled`, `parseEngineOverride`.
- Frontend comments in `engineFilter.ts` and `steamBottleDefaults.ts` still name the deleted `provisionBridgeBottle`.
- In the shell, the `steambridge_install_finish` wire and `install::finish` stay (98.3-15 retires the wire); nothing
  settles an owed record on sidecar EOF any more.
