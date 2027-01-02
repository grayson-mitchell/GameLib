---
phase: quick-270102-hxn
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-270102-hxn]
files_modified:
  - src-tauri/crates/gamelib-nile/src/command.rs
  - src-tauri/crates/gamelib-nile/src/library/install_info.rs
  - src-tauri/crates/gamelib-app/src/uninstall.rs
---

# Quick 270102-hxn: an Amazon uninstall is run while the game's page loads

Todo: `2027-01-01-amazon-uninstall-is-refused-while-its-page-loads`.

1. Give `nile install --info` the abort id `<app>/install-info`. The ops on a game go on claiming the bare app name, so a
   real second op is still refused.
2. The read can now outlive an uninstall, so it must not cache what it read of the installed game.
3. Log the store's fixed error word when its uninstall does not run.

Verify: `cargo test -p gamelib-nile --features harness`, `cargo test -p gamelib-app --all-features`, clippy, `cargo fmt --check`.
Prettier does not cover Rust or `.planning/`.
