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

## Found by 98.3-16

Dead TypeScript 98.3-16 deleted (the carry-forward of 98.3-03, 98.3-08 and 98.3-13): `bridge/bridgeVerdict.ts`,
`bridge/bridgeRoute.ts`, `library/acfState.ts`, `bridgeBottleLifecycle.ts`, `enginewine/bottles.ts` and, behind them,
`safeSteamRemove.ts`, `safety/protectedRoots.ts`, the `protectedRootsOracle` recorder, `fakeBottleRust.ts`, the
`installdirShape` classifier, `readAcfUpdateFieldsFromDir`, `createTestEngineTransport` and the `AcfState` and
`RemoveCopyResult` types. No file had a production importer. Their tests went with them (six whole files, and the
`removeSteamInstallCopy` blocks of `removeCopies.test.ts`). Seven rustInvoke wires lost their last sender and were retired on
both sides: `engine_bottle_remove_bridge` and `steampoll_acf_{enumerate_copies,find_other_manifests,read_state,remove_copy,scan_downloading,read_update_from_dir}`
(the crates keep the ops for their in-process callers). The orphan census reads 111 channels.

Left, with the reason each is not 98.3's:

- `gameSessionState.markBridgeFailedThisSession`, the `steamlibBridgeFailed` shim and the `steamlib_bridge_failed` wire have
  no production caller (tests only). The schedule row is re-dated 98.5 instead of deleted: removing them retires a wire and
  the mirror's `bridgeFailedHas`, a change across the shell, the contract and the mirror that is cheaper with the mirrors in 98.5.
- `twin.ts` exports with no caller outside the file: `isNonCrossover`, `sanitizeBottleName`, `buildFallbackGameSettings`,
  `readBottleEngineMarkerKind`, `readBottleEngineMarkerSummary`, `isPinnedEngineInstalled` and `ENGINE_PINS`. They are held to
  Rust by `twinVectors.test.ts` and `bottle_twin.json`, so deleting them means editing both; their rows are re-dated 98.5.
- `SteamSessionShim.acquireAuthenticated`, `isAppleSiliconMac`, `bridgeBottle.findBridgeInstallBottle` and
  `library/acfUpdateState.readAcfUpdateState` (from the 98.3-13 and 98.3-08 notes) were not touched.
- `sideloadShimSchedule.test.ts`'s `routerShim(... deletedBy = 98.3)` default is the planted-fixture helper, not a row; the census
  deliberately does not read it.

### Full suite, run once (2026-12-21, macOS arm64, a fresh worktree)

Baseline reds, all red on the base commit `e8c785be05` too (re-run on a clean `git archive` of that commit with
`pnpm install --ignore-scripts`: 7 suites, 36 tests failed there; the same seven suites fail on this tree). Not caused by 98.3:

- `sidecar/__tests__/appRootResolution.test.ts`, `sidecar/__tests__/bootstrap.test.ts`: the darwin `legendary` binary is absent in a worktree.
- `meta/__tests__/downloadHelperBinaries.test.ts`: no `public/bin/.release_tags` in a worktree.
- `meta/__tests__/runTs.test.ts` (host-fact pin on `esbuild/bin/esbuild`): `pnpm install --ignore-scripts` leaves esbuild's launcher unlinked.
- `meta/__tests__/{msvcCallbackBaseLayout,shimAbiGate,wireExtendedCompile}.test.ts`: C cross-compile targets and 180 s compile-hook timeouts.

Full jest (`npx jest`, 962 suites): 955 passed, exactly the seven baseline suites above red (36 tests, the same 36 as on the base tree).
Cargo workspace (`cargo test --workspace --no-fail-fast`, one macOS-only shell test skipped): 11193 passed, 2 failed, 11 ignored.
The two failures are `gamelib-depot` `tests/fetch.rs` `a_long_outage_after_fetching_began_demotes_no_host` and
`errors_before_any_success_still_demote_a_dead_host_after_a_late_start`: timing-sensitive under full-workspace load, the crate is
untouched by 98.3, and `cargo test -p gamelib-depot --test fetch` run alone passes 21/21. The steambridge `golden_launch_flow`
baseline red did not reproduce. `cargo clippy --bin gamelib-shell --tests -- -D warnings -A clippy::too_many_arguments` is clean.
The empty placeholder resources under `build/` and `src-tauri/binaries/` that let the tauri build script run in a worktree are gitignored.
