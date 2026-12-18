---
phase: 98-shell-cutover
fixed_at: 2026-12-18T00:00:00Z
review_path: .planning/phases/98-shell-cutover/98-REVIEW.md
iteration: 1
findings_in_scope: 1
fixed: 1
skipped: 0
status: all_fixed
---

# Phase 98: Code Review Fix Report

**Fixed at:** 2026-12-18
**Source review:** .planning/phases/98-shell-cutover/98-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 1 (the caller scoped this run to CR-01; WR-01 and IN-01 were not attempted and stay open in REVIEW.md)
- Fixed: 1
- Skipped: 0

## Fixed Issues

### CR-01: Connectivity owner calls `rpc_engine_set_online` from tokio tasks, so the engine's online flag is never updated after boot

**Files modified:** `src-tauri/src/connectivity_native.rs`
**Commit:** a7b4cf8a92
**Status:** fixed: requires human verification (concurrency fix; the unit tests prove the hand-off and ordering, not the live download-resume path)
**Applied fix:** Took the review's option 1. `ShellSinks::status_changed` no longer calls `rpc_engine_set_online` inline. It keeps the in-process `signin_dispatch::observe_connectivity` call inline (unchanged behaviour) and sends the status down an `mpsc` channel to a new `EngineEdge`: one dedicated plain `std` thread (`connectivity-engine-edge`), started in `start_connectivity`, so a single consumer preserves the owner's change order and the engine call (`set_engine_online`, which also drives the download-queue and GOG edges) runs with no tokio runtime context. Rust shutdown contract: the thread holds a `gamelib_core::shutdown::global()` registrant only while applying one item (an idle thread holds none), drops items dequeued after the token is cancelled, and each item's work is bounded (a local flag plus two in-process hooks, no wait). A panic ends one item, not the thread. A thread that cannot start, or a send to a gone thread, logs the existing fixed warning line.

Regression tests (real `ShellSinks` and `EngineEdge`, with the engine call replaced by a recorder as the only seam):
- `connectivity_native_engine_edge_runs_off_the_runtime_for_a_probe_driven_change`: a `ConnectivityOwner` over the real `ShellSinks` goes `check-online` then `online` from tasks on the runtime; both edge calls arrive in order, each with `Handle::try_current()` failing.
- `connectivity_native_engine_edge_keeps_the_order_of_changes_from_a_task`: four statuses sent from one spawned task arrive in order.
- `connectivity_native_engine_edge_holds_a_registrant_only_while_applying_and_drops_after_cancel`: the registrant is held during an in-flight item, released when idle, and a status sent after cancel is not applied.

## Verification

Run in the worktree checkout (`.claude/worktrees/phase-98`) with `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target`.

- `cargo test --bin gamelib-shell connectivity`: 26 passed, 0 failed.
- `cargo test --bin gamelib-shell`: 1938 passed, 1 failed, 2 ignored. The one failure is the known pre-existing `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`.
- `cargo +1.99.1 clippy --workspace --all-targets` plus `node meta/clippyRatchet.cjs`: PASS (darwin, toolchain 1.99.1). A first draft used `Option::is_none_or`, which tripped `clippy::incompatible_msrv`; it was replaced with a `matches!` before commit.
- `rustfmt --check --edition 2021 src-tauri/src/connectivity_native.rs`: clean.
- `pnpm backend-di-ceilings`: PASS (unaffected).
- No new Rust source file was added, so `SHELL_SOURCE_FILES` and `SHELL_SOURCE_PARTS` are unchanged.

---

_Fixed: 2026-12-18_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
