---
created: 2026-12-23T00:00:00.000Z
title: "One plain-thread helper should replace the three answer futures and their spellings in the shell and the bottled setup"
area: shell
files:
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/signin_dispatch.rs
  - src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-29 by quick task 261229-u1d (fcfca4f489)."
---

## Problem

"Run this on an OS thread and await its answer" is written several times over:

- `src-tauri/src/steambridge_dispatch.rs`: `struct ThreadAnswer` (1391), `struct ThreadCount` (1609),
  `struct ThreadResult<T>` (1634) and `fn on_own_thread` (1658). Three answer futures, one shape, three output types.
- `src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs`: `async fn on_plain_thread` (146). It is a
  blocking-pool task that parks in `join()` for up to the engine's 120 s cap, so it holds a pool thread that long.
- `src-tauri/src/native_router.rs`: `pub(crate) async fn on_plain_thread` (180).
- `src-tauri/src/signin_dispatch.rs`: `fn on_plain_thread` (237), and a test-only one in
  `src-tauri/src/steaminstall_dispatch.rs` (1165).

No live defect: each works. The cost is that a fix to one (a panic in the thread, a dropped receiver, the parked pool
thread) has to be found and repeated in the others.

## Solution

One generic answer future and one helper in the shell, which `ShellScriptRaiser`, `ProcGameKiller` and the bottled
setup all use. The crate's copy in `provision.rs` either takes the shell's helper as a port or moves to a shared
crate. Each touched handler keeps its thread name for the logs.

## Source

96.3-REVIEW.md IN-04 (round 1), deferred by the 96.3 gap closure (96.3-24). No live defect.
