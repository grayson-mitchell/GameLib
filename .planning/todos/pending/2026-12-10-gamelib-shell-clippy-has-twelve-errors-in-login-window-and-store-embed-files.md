---
created: 2026-12-10T20:00:00.000Z
title: "cargo clippy --bin gamelib-shell -- -D warnings reports 12 errors in login_window, store_embed, shell_state and native_gamepad_shape"
area: tooling
files:
  - src-tauri/src/login_window/devtools.rs (doc list item without indentation, lines 101-105)
  - src-tauri/src/login_window/humble_open.rs (bool_comparison at 252, needless_borrows_for_generic_args at 477)
  - src-tauri/src/login_window/humble_helpers.rs (manual BuildHasher::hash_one at 23)
  - src-tauri/src/native_gamepad_shape.rs (item stable since 1.82.0 against MSRV 1.77.2, line 176)
  - src-tauri/src/store_embed/state.rs (dead method observe_live_url at 303; very complex type at 653)
  - src-tauri/src/shell_state.rs (very complex type at 14)
severity: minor
platform: any
ready: code
---

## Problem

`cd src-tauri && cargo clippy --bin gamelib-shell -- -D warnings` stops with 12 errors, all in files no phase-96
commit touched (`git log fd168a544..HEAD -- <the six files>` is empty; confirmed by 96-26 on 2026-12-10). The
phase-96 crates (`gamelib-steambridge`, `gamelib-log`) clippy clean with `--all-targets -D warnings`. CI runs clippy as a shrink-only ceiling ratchet
(`meta/clippyRatchet.cjs`), so these are baselined there, not new. Found by 96-13.

## Fix

Fix each lint where it stands (the doc-list indentation, `== true`, the redundant borrow, `BuildHasher::hash_one`,
the `type` aliases for the two complex types, the dead `observe_live_url`, and an MSRV-safe spelling of the 1.82
item at `native_gamepad_shape.rs:176`), then lower the per-platform ceilings in `meta/clippyRatchet.cjs`.
