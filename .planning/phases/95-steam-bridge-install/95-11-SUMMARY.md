---
phase: 95-steam-bridge-install
plan: 11
subsystem: steam-bridge
tags: [refresh, backfill, launch-target, steamsvc, port, golden-replay, rust]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-09 backfill_launch_targets(ctx, lease_id, app_ids) over a caller-held lease, LeaseGuard and the stored-target reader
provides:
  - gamelib_steamsvc::ports::BridgeBackfill (fn backfill(lease_id, app_ids) -> PortFuture<usize>), RefreshDeps.backfill and ServicesConfig.backfill
  - the Rust Refresh's backfill step on the CM path, after the apply and before the idle frame, on the Refresh's own lease
  - the shell's ShellBridgeBackfill over gamelib_steambridge::launch_exe::backfill_launch_targets (spawn_blocking worker)
  - the Refresh answer narrowed to { exec } on both sides (bridgeAppIds removed, no compat field)
  - TS refreshThroughRust as one steamsvc_refresh call; backfillBridgeLaunchTargets deleted from launchTarget.ts
affects: [95-12, 95-13, 96, 97]

actuals:
  tokens: 22000
  tasks: 2
  commits: 2
plan_head_before: 5ef486fe03435e169df4155a53d557b51b45de39
plan_head_after: 4e8d8f028a79c738dd29117419137136edd9a0c3

tech-stack:
  added: []
  patterns:
    - "A crate below the bridge crate reaches it through a trait the shell implements (no steamsvc -> steambridge edge; cargo tree -e normal shows none)"
    - "Blocking sync work (call_blocking CM reads) runs from the async Refresh on a spawn_blocking worker, raced against the shutdown token"
    - "A replay's scripted port stands in for a crate the replaying crate cannot depend on and applies the recorded outcome, while asserting the call, its order and its arguments"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/ports.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
    - src-tauri/crates/gamelib-steamsvc/src/services.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
    - src-tauri/crates/gamelib-steamsvc/tests/services.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
    - src-tauri/src/steamsvc_dispatch.rs
    - src/backend/storeManagers/steam/session/refreshShim.ts
    - src/backend/storeManagers/steam/session/steamsvcShims.ts
    - src/backend/storeManagers/steam/bridge/launchTarget.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchExe.oracle.test.ts
    - src/common/types/sidecarTransport.ts

key-decisions:
  - "The port takes the Refresh's lease id (backfill(lease_id, app_ids)), not just the ids: 95-09's backfill_launch_targets reads PICS on a caller-held lease and acquires none, and the Refresh already holds one on the CM path"
  - "The port is async and the shell runs the synchronous backfill on a tauri spawn_blocking worker: its CM port blocks through call_blocking, which is illegal from an async task (the Refresh future) and legal from a spawn_blocking worker"
  - "The backfill races the Refresh's shutdown token like the CM call; the bulk read is bounded by the PICS bulk timeout, so a worker cannot outlive the exit by more than that"
  - "A Mac Steam fallback to the CM path keeps the carried bridge ids and backfills; a finished Mac Steam attempt holds no lease and runs none (a missing target resolves at launch)"
  - "The six launch_exe backfill oracle cases are retired through retiredCases (their goldens and the MANIFEST count stay; golden_launch_exe keeps replaying them), since the TS they drove is deleted"

requirements-completed: []

duration: 55 min
completed: 2026-12-08
---

# Phase 95 Plan 11: The Refresh backfill folded into the port Summary

**The Rust Refresh runs the bridge launch-target backfill itself on the CM path, after its library and metadata apply and before the idle frame, through a steamsvc port the shell implements over `backfill_launch_targets`; the TS Refresh shim is one `steamsvc_refresh` call with a `{ exec }` reply.**

## Accomplishments

- `BridgeBackfill` trait in `gamelib-steamsvc/src/ports.rs`; `RefreshDeps` and `ServicesConfig` carry it. The CM path hands `built.bridge_app_ids` and its own `LeaseGrant.lease_id` to it after `apply_result` and before `finish_ok`; empty ids, a cancelled shutdown token or a Mac Steam finish run nothing. The count goes to the log only; a failure answers 0 and never fails the Refresh (P-03).
- `RefreshOutcome` is `{ exec }`: `bridge_app_ids` is gone from the reply (the internal `Built` member stays), and the module docs say where the backfill runs now.
- The shell's `ShellBridgeBackfill` (steamsvc_dispatch.rs) calls `gamelib_steambridge::launch_exe::backfill_launch_targets` over `gamelib_steambridge::current()` on a `spawn_blocking` worker; 0 when the bridge context is not installed. Two shell tests drive the plain function `run_bridge_backfill` (no context answers 0; one bulk read on the held lease for the numeric ids missing a target, with tokens, a failed read recording 0) over a recording CM, so no test reaches the real Steam.
- `golden_refresh` replays both backfill cases with `ScriptedBackfill`. For `refresh--bridge-bottle-backfill` the file ends with the Refresh's own update (`metacritic_score` 99, which the TS recording had stale-skipped) AND the recorded `.bridge.launchTarget`, the update already being in the file when the port was called; the port's lease and ids equal the recorded `steamcm_product_info`'s; the call sits after the apply, before the lease release, and before any terminal `steamSyncStatus` frame. The fails-soft case syncs with nothing written. `deltas.json` documents the delta and the delta-table test includes it.
- The Mac Steam path is asserted to run no backfill: every case whose only `steamcm_refresh` was a Mac Steam call has a bridge title injected into the inputs the Refresh computed, and the replay demands zero port calls.
- TS: `parseRefreshReply` narrows `{ exec }`; `refreshThroughRust` returns after the one call (no lease, no backfill import); `backfillBridgeLaunchTargets` and its bulk-timeout import are deleted from `launchTarget.ts`; the six `launch_exe--backfill-*` cases are `RETIRED_BACKFILL_IDS`; the four library tests lose the `launchTarget` mock; the todo moved to `.planning/todos/completed/` with a RESOLVED note naming 95-11.

## Verification

- `cargo test -p gamelib-steamsvc`: all suites green (golden_refresh compared 41 cases); `cargo test --bin gamelib-shell steamsvc`: 52 passed; the two new backfill shell tests pass.
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steamsvc --check` clean; `steamsvc_dispatch.rs` formatted (the only remaining fmt diff in the shell is the pre-existing generated `ipc_contract.rs`).
- `cargo tree -p gamelib-steamsvc -e normal | grep -c gamelib-steambridge` is 0 (no cycle).
- Jest: the ten affected suites (194 tests) pass; `pnpm codecheck` and `pnpm planning-gates` (12/12) pass; `npx prettier --check` over the thirteen touched TS files passes.
- Acceptance greps: `pub trait BridgeBackfill` 1, `pub bridge_app_ids` 0, `backfill_launch_targets` in steamsvc_dispatch.rs 4, `bridgeAppIds` in refreshShim.ts 0, `acquireOpenAuthenticated` in refreshShim.ts 0.
- The tracer gate: the tracer's `<verify>` is automated-only and was re-run end to end before expansion (passed).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Reply references outside the plan's file list**
- **Found during:** Task 2
- **Issue:** `bridgeAppIds` was also in `steamsvcShims.ts` (doc comment), `steamsvcShims.test.ts`, `sidecar/__tests__/skeletonFlows.test.ts` (a scripted reply) and `src/common/types/sidecarTransport.ts` (the channel's doc comment); the plan's "gone from both sides" would not have held without them.
- **Fix:** each now says or answers `{ exec }`.
- **Files modified:** the four files above.
- **Commit:** 4e8d8f028

**2. [Rule 3 - Blocking] The port takes the lease id, and is async**
- **Found during:** Task 1
- **Issue:** the plan's sketch was `fn backfill(&self, app_ids: &[String]) -> usize`. 95-09's `backfill_launch_targets` takes a caller-held `lease_id` (no `acquire_open`), and its CM port blocks through `call_blocking`, which cannot run on an async task.
- **Fix:** `fn backfill(&self, lease_id: u32, app_ids: Vec<String>) -> PortFuture<'_, usize>`; the shell runs the work on a `spawn_blocking` worker.
- **Files modified:** ports.rs, refresh.rs, steamsvc_dispatch.rs
- **Commit:** a8b0afb2f

**3. [Rule 1 - Bug, in my own edit] A bulk sed clobbered `groups.push((None, Vec::new()))`**
- Caught by the first compile and fixed before the commit; the final diff contains no other `Vec::new()` change.

### Plan items resolved a different way

- **`refresh--bridge-bottle-backfill` is now a documented delta in `deltas.json`.** The plan said to document it there; the table test (`the_documented_deltas_are_exactly_the_cases_the_rules_change`, renamed from "three rules") now includes `BACKFILL_DELTA`.
- **The oracle's backfill cases are retired, not rewritten.** They stay in `CASE_IDS` (MANIFEST count 59 unchanged) through `RETIRED_BACKFILL_IDS`; their `run` bodies were removed with the deleted TS.
- **The four library tests asserted no Refresh calls** (they never reached the shim), so "exactly one shim call" is asserted in `refreshShim.test.ts` instead, over a ready bridge bottle that holds a bridge title.

**Total deviations:** 3 auto-fixed (2 blocking, 1 self-inflicted), 3 plan items resolved differently. **Impact:** none on the plan's goal.

## Flagged assumption

The STM-03 edge-coverage row stays unclassified and unresolved (spec-less edge probe). The explicit edges this plan asserts are the failed bulk read (fail-soft, `refresh--bridge-bottle-backfill-fails-soft`) and the Mac Steam path (no backfill, injected bridge title); neither is claimed as a verified STM-03 edge. `.planning/REQUIREMENTS.md` does not exist in this worktree, so STM-03 was not marked.

## Known Stubs

None.

## Threat Flags

None. The backfill adds no endpoint, auth path or file access beyond 95-09's: it reuses the Refresh's own lease (T-95-31: no logon, released by `with_lease` on every exit), writes only the `.bridge` sub-record through the owner's sub-key write (T-95-32: the replay asserts the update and the sub-record both survive), and races the shutdown token with a bounded read (T-95-33).

## Carry-forward

- 95-13: the services schedule's `refreshThroughRust` row text that mentions the backfill is 95-13's edit (not touched here, as planned).
- The shell's `ShellBridgeBackfill::backfill` itself (the global-slot read plus `spawn_blocking`) has no unit test, only `run_bridge_backfill`: a test through the trait would race the process-wide bridge slot other shell tests use. The live gate's Mac items observe it.

## Self-Check: PASSED

- Commits a8b0afb2f and 4e8d8f028 are ancestors of HEAD.
- `git rev-list --count 5ef486fe0..HEAD` was 2 at SUMMARY time (this SUMMARY's commit follows).
- The todo is at `.planning/todos/completed/2026-12-02-steam-bridge-launch-target-backfill-runs-after-refresh-apply.md` and absent from pending.
