---
created: 2026-12-03T06:30:00.000Z
title: "Cargo.toml / classify.rs comments claim a regex class shorthand (\\d, \\s, \\w) cannot compile, which feature unification makes false"
area: rust
files:
  - src-tauri/crates/gamelib-humble/Cargo.toml (regex dependency comment)
  - src-tauri/crates/gamelib-humble/src/classify.rs:10-11
  - src-tauri/crates/gamelib-info/Cargo.toml (regex dependency comment)
  - src-tauri/crates/gamelib-shortcuts/Cargo.toml (regex dependency comment)
severity: minor
platform: any
ready: code
resolved: 2026-12-29
resolution: "Comments now say the no-shorthand rule is a convention the build does not enforce, in the listed files plus gamelib-humble user_agent.rs and gamelib-steambridge (Cargo.toml, drm/trace.rs). No source-scan test added to these crates."
---

## Problem

Found by the 91-23 planner while closing Phase 91 UAT gap G-91-1 (root cause G1, `.planning/debug/phase-91-rust-test-ci-red-three-os.md`).

Several crates turn off regex's Unicode features (`default-features = false`) and say in a comment that this makes a stray `\d`/`\s`/`\w` in a pattern fail to compile. That is not true in any build that links more than one of these crates. Cargo unifies a dependency's features across every package in one build, and gamelib-humble and gamelib-shortcuts enable `unicode-gencat`, which admits `\d` (`perl_digit` is cfg `unicode-perl | unicode-gencat`). The CI `cargo test -p … -p …` line and the shipped gamelib-shell are both such builds. gamelib-humble's own comment is false even when it builds alone, because it enables `unicode-gencat` itself.

91-23 corrects the same claim in the Phase 91 files (gamelib-legendary progress.rs and Cargo.toml, gamelib-launch Cargo.toml and move_install.rs). The crates listed above are outside Phase 91 and were left alone.

No live defect today: none of the patterns uses a class shorthand. The risk is that someone trusts the comment and adds one expecting the build to refuse it.

## Solution

Rewrite each comment to say what actually holds: the patterns avoid class shorthands by convention, and the build does not enforce it. Where a crate wants the guarantee, copy 91-23's approach: a test that scans the crate's own pattern literals for `\d`/`\s`/`\w`, with a self-test proving the scan can fail.
