---
created: 2026-12-17
title: golden_drm_launch's nothing_live_names_the_drm_seam_or_the_head is red now that the seam is wired
area: testing
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
---

## Problem

`nothing_live_names_the_drm_seam_or_the_head` (added in 97.1-10, f8c1b54131, when `ProdDrmSeam` was "still dark")
asserts that no live source names the DRM seam or the head. Later 97.x work named it in
`src-tauri/src/steambridge_dispatch.rs` and `crates/gamelib-steamlaunch/src/play.rs`, so the test fails on every OS
(`named live: [.../steambridge_dispatch.rs, .../play.rs]`). It is one reason Rust CI (`rust-test.yml`) has been red on
main since about 2026-12-14; found while getting the 92.2 and 92.3 branch CI proof on 2026-12-17.

## Solution

Decide whether the seam is meant to be live now (it looks deliberate in 97.x). If so, retire the dark assertion or
turn it into the live-wiring pin that names exactly these call sites; if not, unwire them. Rerun
`cargo test -p gamelib-steambridge --test golden_drm_launch`.

## Resolution (2026-12-23)

The seam is meant to be live. The assertion that said otherwise, `nothing_live_names_the_drm_seam_or_the_head`, was retired by
`61121790a4` (97.3-19) and `ec0e3a375a` (quick 261217-vml); a search of `src-tauri/crates` and `src-tauri/src` finds no trace
of it.
