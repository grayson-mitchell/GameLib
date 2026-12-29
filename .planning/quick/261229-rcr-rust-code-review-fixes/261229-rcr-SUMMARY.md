---
phase: quick-261229-rcr
plan: 01
subsystem: rust
status: complete
completed: 2026-12-29
commits: [3fb208a0, 410f06f0, 819b297a, c3be9022, 261aa148, 11c3886f, 2bc0433a, 46f5508d, 96a39be9, 320cafab, 8662a308, 1751803b]
---

# Fixes from the Rust code review: summary

Report: https://claude.ai/artifact/V6qo8XAc5WNPVoCG3TiDSs. Pull request 29.

## Fixed

| Commit | Problem |
| --- | --- |
| `3fb208a0` | On Windows a store page could reach GameLib's own commands through the cover-art address |
| `c3be9022` | A GOG uninstall or update wrote back an old installed list and lost another game's record |
| `819b297a` | A Steam repair failed on read-only files, wrote through links, and failed when two depots ship one path |
| `261aa148` | "Remove prefix" deleted a prefix another installed game uses |
| `410f06f0` | A timed-out helper could leave a process running |
| `2bc0433a` | A forced Amazon uninstall made every other Amazon game look not installed until a refresh |
| `46f5508d` | A Wine version cut off while unpacking counted as installed and could not be repaired |
| `96a39be9` | An Epic first launch that was cut off never ran its setup again; known fixes had the same gap in every store |
| `8662a308` | A crash on Windows left no record, because the log path came from `HOME` |
| `1751803b` | On macOS, a sign-in window that failed to open blocked every sign-in for up to 25 seconds |
| `11c3886f` | Two bridge script tests did not compile on Windows, so main's Windows test job failed |

## Choices that are easy to change

- When two depots ship different copies of one path, the last depot in the plan is written.
- An uninstall refuses to remove a prefix another installed game uses, and names that game. The two strings are English
  only (`removalRefused.reason.prefixOfAnotherGame`, `...Unnamed`).

## Deviations

- The Humble sign-in window got no navigation rule: a pinned test forbids one there, and the caller check covers it.
- No Tauri app manifest entry for the relay commands: a capability is per window and would also cover the store embed, so
  the commands check the calling view themselves.
- The wider list of protected folders (`/Applications`, Music, external drive roots) is not done: it changes pinned goldens.
- Planned and executed inline, without the planner and executor agents.

## Verified

Tests of the touched crates pass in the cloud container, with the Steam network crate stubbed because codeberg.org blocks
that machine; `cargo fmt --check` and the pre-push gates pass. The first full compile and test on three systems is the pull
request's CI. The GOG and Wine tests fail without their fix. Not checked that way: process timeout, depot, prefix, Amazon
and first launch. The Epic launch wiring has no test of its own, only the function it shares with Amazon. The store view
attack and fix were tried in a small Tauri app on Linux. Nothing was run in GameLib itself.

The sign-in fix (`1751803b`) is macOS code: it was not compiled or run here, only its call count is pinned.

## Coverage

Two passes. The second read the desktop shell, the Steam bridge and the code that calls macOS or Windows directly. The
store libraries and the launch code were mostly read, not completely. `inprocess_args.rs` in the shell was only skimmed,
and the data in `shim_tables.rs` was not checked entry by entry. macOS and Windows code was read but could not be compiled
or run in the Linux cloud container.
