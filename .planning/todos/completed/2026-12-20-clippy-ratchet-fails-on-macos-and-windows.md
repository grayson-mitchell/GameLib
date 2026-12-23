---
created: 2026-12-20
title: Clippy ratchet fails on macOS and Windows with new warnings
area: ci
severity: minor
platform: any
ready: code
files:
  - src-tauri/src/engine_dispatch.rs
  - meta/clippyRatchet.cjs
---

## Problem

Run 50469773343 on `17ae78efd9`.

- macOS: `clippy::too_many_arguments`, 1 warning (no ceiling), `src/engine_dispatch.rs:303` `build_ctx` (8 of 7).
- Windows: the same one, plus `dead_code` 25 (ceiling 5), `unused_imports` 9 (no ceiling), `unused_mut` 1 (no ceiling).

## Done when

The ratchet passes on both legs.

Proved fixed 2026-12-24 on `8d15a868ca`: the clippy ratchet step passed on macOS and Windows in Rust test run 51430043928.
