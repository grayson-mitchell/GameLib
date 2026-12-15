---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
fixed_at: 2026-12-10T00:00:00Z
review_path: .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-REVIEW.md
iteration: 1
findings_in_scope: 4
fixed: 4
skipped: 0
status: all_fixed
---

# Phase 96: Code Review Fix Report

**Fixed at:** 2026-12-10
**Source review:** .planning/phases/96-steam-bridge-launch-and-bottle-lifecycle/96-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 4 (WR-01..WR-04; IN-01..IN-08 were out of scope for this run)
- Fixed: 4
- Skipped: 0

Verification ran in the main checkout (`workflow.use_worktrees` is `false`), on branch `phase/95-steam-bridge-install`.
No isolated worktree was created, so the numbers below reproduce from the tree you are looking at.

## Fixed Issues

### WR-01: A rejected or unreadable helper ensure poisons the bridge session and offers the bottled-Steam fallback

**Status:** fixed: requires human verification (a logic change to the launch decision)
**Files modified:** `src/backend/storeManagers/steam/session/bridgeReplies.ts`, `src/backend/storeManagers/steam/gameBridgeLaunch.ts`, `src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts`, `src/backend/storeManagers/steam/__tests__/ensureLaunchHelperReady.test.ts`, `src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts`, `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/` (one golden)
**Commit:** 8d9a614daf
**Applied fix:** `parseHelperEnsureReply` now answers a distinct `{ status: 'rejected', ready: false, error: <category word> }` for a rejected call (`steambridge:shutting-down`, `steambridge:not-ready`, `helper:*` words, a transport error, a lost reply). `launchBridgeGameBody` returns `false` for it with no `markBridgeFailedThisSession` and no `steamBridgeSetupRequired` frame, so no `fallbackAvailable: true` is ever sent: the Play ends with no launch, as a rejection did before 96-17. `steambridge:shutting-down` logs nothing. A resolved `unreachable` / `not-inited` answer keeps its existing arm (mark, frame, fallback).

Decisions worth a look:
- A resolved but malformed reply (bad port, bad secret, wrong shape) still reads as `unreachable`, the fail-closed arm it had. Only a rejection became `rejected`, which is the set you listed. If you want a malformed reply to be silent too, it is one line in `parseHelperEnsureReply`.
- Golden: only `launch_flow--helper-ensure-rejects-reads-as-unreachable` changed. It pinned the post-cutover behaviour (a `steamlib_bridge_failed` mark and a `steamBridgeSetupRequired` emit with `fallbackAvailable: true`). Its id said "reads-as-unreachable", which is now false, so it was renamed `helper-ensure-rejects-ends-the-play-cleanly` and re-recorded; the new golden has no mark call and no emit. The case count stays 56, MANIFEST is unchanged, and every other golden is byte-identical (checked with `git status` after a write-mode run).
- Tests: parser (rejection gives `rejected` with its word, one warning, none for `shutting-down`, `unknown` for a non-word message), `ensureLaunchHelperReady` (rejection returns `rejected`), and the oracle (rejection: no mark, no emit, no launch; the existing resolved-`unreachable` and `not-inited` cases are unchanged).

### WR-02: The readiness budgets use the wall clock, so a clock step can stretch "bounded" waits without limit or cut them short

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-steambridge/src/prod.rs`, `src-tauri/crates/gamelib-steambridge/src/helper/ports.rs`
**Commit:** 6365af27d0
**Applied fix:** `SystemHelperClock` captures a `std::time::Instant` origin at construction and `now_ms` returns milliseconds since it, so the 1.5 s, 20 s and 60 s budgets (differences of two readings) cannot stretch or collapse on a wall-clock step. The 50 ms shutdown-wake slices of `sleep` are unchanged. Nothing used `now_ms` as an epoch for this clock (the redist and maintenance clocks are separate types), and the test that asserted an epoch now asserts the monotonic origin. The `HelperClock::now_ms` doc says only differences mean anything.

### WR-03: An ensure that is already running is not cancelled by `on_sidecar_eof_stop_helpers` or a per-app stop, and keeps spawning full-AppID helpers

**Status:** fixed: requires human verification (concurrency logic)
**Files modified:** `src-tauri/crates/gamelib-steambridge/src/helper/registry.rs`, `src-tauri/crates/gamelib-steambridge/src/helper/spawn.rs`, `src-tauri/crates/gamelib-steambridge/src/helper/ready.rs`, `src-tauri/crates/gamelib-steambridge/src/helper/ops.rs`, `src-tauri/crates/gamelib-steambridge/src/helper/ready/tests.rs`, `src/backend/storeManagers/steam/session/bridgeReplies.ts`, `src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts`, `src/common/types/sidecarTransport.ts`
**Commit:** 283e7749f8
**Applied fix:** The registry keeps stop generations under its one lock: `Registry::stop` (the user's Stop) bumps that appId's, `stop_all` (the sidecar-EOF stop) bumps a registry-wide one, in the same critical section that removes the entries. `ensure_ready` takes a `StopStamp` before its first spawn. Every spawn checks it before the pin resolve, again inside `insert_if_absent_at` (under the lock, before anything is inserted), and once more before the spawner is handed the request. A stale ensure answers `ReadyError::Stopped` (`steambridge:stopped`) without spawning, and the lock is never held across a spawn. The machine's own replacements (failed InitFlat, the Steam-hold helper, the 480 fallback) go through the new `Registry::retire`, which stops the child without bumping a generation, so a call never stops itself. The TS narrower treats `steambridge:stopped` like `shutting-down` (silent, no mark, no fallback).

Tests are deterministic, on the virtual clock with `ScriptedSpawner` (no sleeps): no spawn and nothing registered after a stop-all mid Steam wait; none after a user Stop mid Steam wait; a stop of another appId does not overtake; a call that starts after a stop is current; the 480 fallback is not self-overtaken. Registry and `ensure_spawned_for` unit tests cover the stale insert and the lock-side check. The shell's `on_sidecar_eof_stop_helpers` is a one-line call to `stop_all`, so it is covered through that.

### WR-04: The per-spawn secret is placed in `ProcSpec.env`, and `ProcSpec` derives `Debug`

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-core/src/process.rs`, `src-tauri/crates/gamelib-steambridge/src/prod.rs`
**Commit:** f0f27559d9
**Applied fix:** `ProcSpec` no longer derives `Debug`. The hand-written impl prints the env's keys with `<redacted>` for every value, and redacts the stdin text; every other field prints as before. `ProcHelperSpawner` builds its spec in a small `helper_spec` function so the production path is testable. Tests assert that `format!("{:?}", spec)` and `{:#?}` hold the 64-hex secret nowhere, for a core spec and for the helper's spec, while the spec's `env` still carries the value to the child. `ProcSpec`'s one change reaches the whole workspace (`cargo check --workspace --all-targets` is green), and `cargo test -p gamelib-proc` (the orphan harness) is green.

## Skipped Issues

None.

## Verification

All run in the main checkout.

- `cargo test -p gamelib-steambridge -p gamelib-proc -p gamelib-core`: 777 passed, 0 failed.
- `cargo test --bin gamelib-shell steambridge`: 47 passed, 0 failed.
- `cargo clippy -p gamelib-steambridge -p gamelib-proc -p gamelib-core --all-targets -- -D warnings`: clean.
- `cargo fmt --check` on `gamelib-core` and `gamelib-steambridge`: clean.
- `cargo check --workspace --all-targets`: clean.
- `pnpm codecheck`: clean.
- `pnpm exec jest --runTestsByPath` on the touched TS tests plus `steamBridgeLaunchFlow.oracle.test.ts` and the fixture-redaction, port-complete, shim-schedule and helper-ready tests: 418 passed, 0 failed.
- `npx prettier --check` over the six TS files touched: clean.

Not mine, left alone: the shell delete-route test and the 12 shell clippy errors (both filed as todos).

---

_Fixed: 2026-12-10_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
