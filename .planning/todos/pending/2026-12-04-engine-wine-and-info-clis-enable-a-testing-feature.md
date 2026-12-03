---
created: 2026-12-04T00:00:00.000Z
title: 'gamelib-engine-cli, gamelib-wine-cli and gamelib-info-cli enable a library testing feature'
area: build
severity: minor
platform: any
ready: code
found_by: 'quick 261204-9n8 planning census'
files:
  - src-tauri/crates/gamelib-engine-cli/Cargo.toml
  - src-tauri/crates/gamelib-wine-cli/Cargo.toml
  - src-tauri/crates/gamelib-info-cli/Cargo.toml
---

## Problem

The census `grep -n 'features = \[.*"testing"' src-tauri/crates/*-cli/Cargo.toml` prints 4 lines after quick
261204-9n8 (it printed 5 before; gamelib-steampoll-cli is gone):

- gamelib-engine-cli/Cargo.toml:14 enables gamelib-engine's `testing` feature for `gamelib_engine::testing::FixedClock`
  (main.rs:26, :82).
- gamelib-wine-cli/Cargo.toml:14-15 enables gamelib-engine's and gamelib-wine's for the same `FixedClock` (main.rs:27,
  :84).
- gamelib-info-cli/Cargo.toml:14 enables gamelib-info's for `gamelib_info::http::Replay` behind `--replay` (main.rs:151;
  gated at http.rs:294-299). Its `MemorySecretSource` is used only in drift.rs `#[cfg(test)]`.

The effect is the one 261204-9n8 removed for steampoll: in a multi-package build that includes any of these CLIs
(`cargo build --workspace`), Cargo feature unification compiles the library's test doubles into every crate that links
that library, the shell included.

## Why it is minor

None of these CLIs ships. tauri.conf.json `externalBin` lists only `binaries/gamelib-sidecar`, and release-tauri.yml's
tauri-action builds gamelib-shell alone, so no release binary links the test surface.

## Fix

The 261204-9n8 shape. Each of engine-cli and wine-cli gets its own clock on the public `gamelib_core::clock::Clock` in
place of `FixedClock`, and drops the feature. For info-cli, decide whether `Replay` becomes a non-test public item or
the `--replay` mode moves out of the binary. Check each with `cargo build -p <cli>` run alone: a multi-package
invocation turns the feature on through the library's own dev-dependency and hides a regression.

Not done in 261204-9n8 because that item was scoped to gamelib-steampoll-cli.
