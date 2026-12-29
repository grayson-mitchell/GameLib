---
phase: quick-261229-u1d
plan: 01
subsystem: shell
status: complete
completed: 2026-12-29
commits: [fcfca4f489]
---

# One plain-thread helper: summary

`gamelib_core::plain_thread::on_plain_thread` is the one way to run work on an OS thread and await it. It replaces
`ThreadAnswer`, `ThreadCount`, `ThreadResult` and `on_own_thread` in `steambridge_dispatch.rs`, the slots in
`native_router.rs` and `launch_dispatch.rs`, the channel in `signin_dispatch.rs`, and the blocking-pool task in
`bottled/provision.rs`. Thread names and error words are unchanged. `native_router`, `signin_dispatch` and
`launch_dispatch` keep a thin wrapper that maps the error to their own words.

## What behaves differently

- The bottled setup no longer parks a blocking-pool thread for up to the engine's 120 s cap.
- A panic in the `steambridge-game-kill` thread now answers 0. Before, nothing caught it and the caller waited for ever,
  so the todo's "no live defect" was not quite right.

## Deviations

- Planned and executed inline, without the planner and executor agents.
- `launch_dispatch.rs` was added to the scope: a copy the todo did not list.
- The test-only `on_plain_thread` in `steaminstall_dispatch.rs` stays: it is a blocking `spawn().join()`, not a future.
- The bottled setup's golden replay now holds its paused clock still between `advance` steps. tokio's paused clock sees
  blocking-pool tasks but not plain threads, so it jumped 1500 ms while a port call was running. Test harness only.
- The shell's own-thread test went; the core tests cover the same.

## Verified

Shell 2236 tests, core, steambridge and steamlaunch 2271 tests, all passed. Repo `meta` tests passed (before the rebase).
Clippy ratchet passes on macOS. The bottled replay ran 40 times with no failure. Not run live, and not built on Windows or
Linux.
