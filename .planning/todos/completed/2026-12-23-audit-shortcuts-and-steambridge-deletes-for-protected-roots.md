---
created: 2026-12-23T00:00:00.000Z
title: "Audit the gamelib-shortcuts and gamelib-steambridge deletes against the shell's protected roots"
area: shell
files:
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/art.rs
  - src-tauri/crates/gamelib-steambridge/src/clone/fs.rs
severity: minor
platform: any
ready: code
---

## Problem

98.2 SC3. `gamelib_engine::config::protected_roots` now feeds the engine, wine and knownfix removals and the shell's
download deletes. The trust-rooted deletes in `gamelib-shortcuts` (`remove.rs`, `steam/art.rs`) and `gamelib-steambridge`
(`clone/fs.rs`) were never audited, so the plan's must-have that every Rust removal asks that one function is not met
for them.

## Solution

Read each delete, decide whether it can be pointed at a user folder (for example through `defaultInstallPath` or
`sharedWinePrefix`), and route those that can through `protected_roots`. Where a delete can only reach GameLib's own
data, record that in a comment and close the item. Add a test per delete that now asks the list.

## Resolution

Closed 2026-12-29 by `fd7c3394d3` (quick 261229-vhm). The `gamelib-shortcuts` deletes ask `protected_roots`, including a fourth
one this todo did not list (`mac.rs`, a raw `remove_dir_all` before a bundle is rewritten). The `gamelib-steambridge` deletes
reach only GameLib's own names, recorded at `guarded_remove`. Not run live.
