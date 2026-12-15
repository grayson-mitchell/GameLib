---
phase: 95-steam-bridge-install
plan: 18
subsystem: steam-bridge
tags: [rust, shutdown-contract, steambridge, rustinvoke, gap-closure]
requires:
  - phase: 95-steam-bridge-install
    provides: per-bottle PlacementLock and atomic writes (95-16)
provides:
  - BridgeCtx.shutdown, a per-op steambridge Registrant and the steambridge:shutting-down refusal (WR-01)
  - place_shim and resolve_launch_exe start no write or new PICS read once shutdown has begun
  - both steambridge channels on the 10 minute LONG_RUST_CHANNELS ceiling, docs corrected (WR-03)
affects: [95-20]
status: complete
gap_ids: [G-95-2]
requirements-completed: [STM-03]
commits: 3
plan_head_before: 17607b120c57398ba439d9c12ea201350d28d5b7
plan_head_after: 84aa4f690848148ac0806bc5b980531b9b5e8dd6
actuals:
  tokens: 7500
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "An op holds one Registrant on the ctx's Shutdown for its duration and checks the token only where a write or read batch would START; a started write finishes (atomic temp-plus-rename)"
    - "A quit check sits after the per-bottle lock, so a waiter that outlived a quit refuses instead of writing"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/src/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/crates/gamelib-steambridge/src/place.rs
    - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
    - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
    - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src/backend/sidecar/sidecarRpc.ts
    - src/common/types/sidecarTransport.ts
    - src/backend/__tests__/dialogOptionForwarding.test.ts
key-decisions:
  - "withhold and withhold_if_restorable take the BridgeCtx (not just the token): the smaller change, since every caller already holds ctx"
  - "The cancelled-token checks live in the crate op bodies and the Registrant in ops::dispatch; the shell's run_op adds neither, so there is one place that owns the contract"
---

# Phase 95 Plan 18: Shutdown registrant and long ceiling for the steambridge ops Summary

Every `steambridge_*` op now holds a `steambridge` registrant on the app-wide `Shutdown` (through the new `BridgeCtx.shutdown`, filled with `global().clone()` by the shell) for exactly its duration, and `place_shim` and `resolve_launch_exe` start no write or fresh PICS read once the token is cancelled. Both channels moved onto the 10 minute rustInvoke ceiling. This closes G-95-2 (WR-01, WR-03).

## Accomplishments

- **Task 1 (tracer).** `BridgeCtx.shutdown` added; `ops::dispatch` answers `steambridge:shutting-down` (pub const `SHUTTING_DOWN`) if the token is already cancelled, otherwise holds the registrant across `route` (it drops on return or unwind, after `catch_unwind`). Shell `bridge_ctx` fills `shutdown: global().clone()`; all other literals in the crate and shell tests take a fresh `Shutdown::new()` (golden_place and golden_walk use `..` spread, so only `tests/common/mod.rs` needed it). Tests: `an_op_holds_the_steambridge_registrant_for_its_duration`, `an_op_after_shutdown_began_is_refused`, `the_boot_context_uses_the_app_wide_shutdown`. The registrant test was confirmed red by removing the `register` call (first drain returned `[]`).
- **Task 2.** `place.rs` gains `quitting(ctx)` and calls it: right after the `PlacementLock` is taken (the 95-16 carry-forward), between `withhold`'s probe pass and restore pass, before each runtime-loaded dll's backup-and-copy, and before `place_imported`'s backup-and-copy. `launch_exe::resolve_launch_exe` skips the anonymous read, the open-session acquire and the `product_info` read once cancelled, and never starts the `.bridge` write; the stored-target fallback still answers. `PlacementLock` doc now records that every check runs after the lock and that a waiter is bounded by its holder. Tests: `a_placement_cancelled_before_its_write_writes_nothing`, `a_placement_that_starts_after_the_quit_writes_nothing`, `a_withhold_cancelled_before_its_restores_restores_nothing`, `a_cancelled_resolve_makes_no_pics_read_and_no_write`, plus `an_uncancelled_resolve_still_reads_pics` (guards the cancelled test against a resolve that never reads). Each was confirmed red by neutralising the cancel check.
- **Task 3.** `RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE` and `RUST_STEAMBRIDGE_PLACE_SHIM` appended to `LONG_RUST_CHANNELS` with a Phase 95 paragraph in the block comment; `dialogOptionForwarding.test.ts` gained a `STEAMBRIDGE` group in both the not-unbounded loop and the exact Set compare (red first, then green). The two channel docs in `sidecarTransport.ts` no longer call the ops bounded file-system reads.

## Verification

- `cargo test -p gamelib-steambridge` 87 lib tests plus goldens green; `cargo test --bin gamelib-shell steambridge` 12 and `steamsvc_dispatch` green; `cargo clippy -p gamelib-steambridge --all-targets -D warnings` clean; `cargo fmt -p gamelib-steambridge --check` and per-file `rustfmt --check` on the two shell files clean.
- `jest dialogOptionForwarding` 20/20; `pnpm codecheck` and `pnpm check:ipc-contract` pass; `prettier --check` clean on the three TS files.
- The import check in `dialogOptionForwarding.test.ts` iterates `EXPECTED`, which is the unbounded list, so the two long channels were not added to it (the plan's "if that list covers long members" did not apply).

## Deviations from Plan

None. The plan executed as written. `withhold` takes `&BridgeCtx` (the plan allowed ctx or token).

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or trust-boundary file access; the only new coupling is the registrant pointing at gamelib-core (D-03 holds: no reverse channel).

## Self-Check: PASSED

- Commits `3d12e05f9`, `b1ebf9c66`, `84aa4f690` present on `phase/95-steam-bridge-install`; the three TS files and the eight Rust files named above are in them.
