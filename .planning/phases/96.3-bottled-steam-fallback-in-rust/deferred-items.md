# Deferred items, phase 96.3

## 96.3-02

- `session::launch::tail_tests::the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record` (a unit
  test in `gamelib-steambridge/src/session/launch.rs`, 96.2-08) fails at HEAD `48f761448a` before any 96.3-02 change
  (verified on a clean detached worktree of HEAD on 2026-12-11): `dialog didnt-start is made once` with the calls
  `[settle-cancel, ensure, arm, redist, kill, helper-stop, clear-selection, engine engine_ledger_mark_stopped]`. The
  test is timing-dependent: it failed on every isolated run (5 of 5, with and without 96.3-02) and passed in one full
  `cargo test -p gamelib-steambridge` run. Its settle loop leaves as soon as the registry is empty, but the fired deadline's last effect (the dialog) comes after
  the ledger stop mark, which runs on a plain OS thread (quick 261211-9uv port), so on this machine the test reads the
  calls before the dialog. Out of scope for 96.3-02 (nothing it changed touches the deadline effects); not fixed.

## 96.3-03

- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (a shell
  unit test, `src-tauri/src/steamlaunch_dispatch.rs`) fails deterministically on this Mac: its first assertion reads
  `gamelibDelete: false` where the test expects `true` for a `/usr/share/steam/steamapps/common/Dota` install path
  (3 of 3 runs, alone and in the `steamlaunch_dispatch` filter). It reads `install_root_of` and the delete setting only,
  nothing 96.3-03 changed (the plan's shell changes there are two doc comments and one new test, and `slot_turn` in
  `steambridge_dispatch.rs`); it looks environment-dependent (the system Steam library on this host), not confirmed on a
  clean HEAD build. Out of scope for 96.3-03; not fixed. The other 25 `steamlaunch_dispatch` tests pass.

## 96.3-04

- `cargo fmt --check` over the shell crate (the plan's `cargo fmt --check -- src/steambridge_dispatch.rs` form checks the
  whole crate, not one file) reports diffs in `src-tauri/src/ipc_contract.rs` that nothing in 96.3-04 touches. The one
  shell file this plan changed, `steambridge_dispatch.rs`, is clean under `rustfmt --check --edition 2021`. Not fixed.
- `cargo clippy --bin gamelib-shell --tests -- -D warnings` fails on two `clippy::type_complexity` sites in
  `steambridge_dispatch.rs`: the `ShellBottledLibrary::entry` field (96.3-03) and a test's handler array (older). Neither
  is in 96.3-04's lines. Not fixed; the plan's clippy gate is `-p gamelib-steambridge` and `-p gamelib-steamlaunch`, both clean.
- `pnpm lint` reports one error in the tests scope, `src/backend/storeManagers/steam/__tests__/bridgeBottleAdapters.test.ts:281`
  (`'deps' is assigned a value but never used`), a file 96.3-04 does not touch. Not fixed.

## 96.3-06

- `golden_launch_flow::a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`
  (`gamelib-steambridge`, real-time deadline) failed once in one full-suite run of
  `cargo test -p gamelib-steambridge -p gamelib-engine -p gamelib-steamlaunch --no-fail-fast` and passed 3 of 3 alone
  (14 tests each). It starts only bridged monitors (`waiting: None`), which 96.3-06 did not change in behaviour; it is the
  same load-sensitive deadline class as the known `session::launch::tail_tests::the_real_deadline_callback_...` flake
  (which also failed once in the first full run and passed in the next). Not fixed.
- The plan's `cargo fmt --check -- src/steambridge_dispatch.rs` form checks the whole shell crate, which still reports the
  known `ipc_contract.rs` diffs; `steambridge_dispatch.rs` and `steaminstall_dispatch.rs` are clean under
  `rustfmt --edition 2021`. The two `clippy::type_complexity` sites of 96.3-04 remain.

## 96.3-09

Pre-existing at the plan's start (each names a file or row this plan did not touch); not fixed:

- FIXED (`d41b00fc4d`, `41d61b7c1a`, `93d002badd`): the four schedule and census gates (`steamLaunchShimSchedule`,
  `engineWineShimSchedule`, `engineWinePortComplete`, `launchPortComplete`) now list `bottledRig.ts` as a caller; the
  `provision.rs` bare-name lookup (`sharedBridgeBottleRetired` R1) is rewritten to the per-game prefix form;
  `steamBridgeInstallPortComplete` KEPT holds the four `bottled_*` MANIFESTs; the `launchShims` Play test replies with the
  bridge hand-off. Plans 96.3-16/17 shrink or delete `bottledRig.ts` and must drop it from those lists.
- `pnpm find-deadcode` reports 11 new findings, all in `bottledRig.ts` (unused exports and types) and `bridge/livePhase.ts`
  (`LivePhase`); none is a symbol this plan touched.
- Dead funnel op: `persist_bottle_wine_version` (Rust `launch_dispatch.rs` constant, trait method and test; the `funnelHooks.ts`
  decode table) now always answers "unavailable". A later cleanup can delete it on both sides.

## 96.3-15

Pre-existing at the plan's start (verified by running the same test on a clean checkout of HEAD `f4fd513073`); not fixed:

- `steamBridgeBottledMonitor.oracle.test.ts`, the two `bottled_stop` cases (`stop-ends-the-monitor`, `stop-after-match-ends-the-monitor`)
  fail with "tick made unscripted spawn(s)": since 96.3-14 `stopBridgeSession` asks Rust alone and no longer ends the TS
  monitor, so the next tick polls. The monitor oracle test and its recorder are deleted by 96.3-16, which owns the fix.
- `pnpm find-deadcode`: two `bottledRig.ts` type findings remain (`BottledMonitorStart`, `BottledSeedView`); they are 96.3-16's.
