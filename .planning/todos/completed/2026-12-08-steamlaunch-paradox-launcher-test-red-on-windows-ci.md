---
created: 2026-12-08T09:00:00.000Z
title: "gamelib-steamlaunch launcher_settings_declare_the_paradox_launcher is red on the Windows CI leg"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (tests::launcher_settings_declare_the_paradox_launcher, assertion at :1447)
severity: medium
platform: windows
ready: code
---

## Problem

`Rust test` run 47939292203 at `755b3eed4`, leg `cargo-test (windows-latest)`: `direct::tests::launcher_settings_declare_the_paradox_launcher`
panicked at `crates/gamelib-steamlaunch/src/direct.rs:1447:9` (74 passed, 1 failed in that crate). The same test is
green on the Linux leg. Found while re-baselining CI at the start of 91.1 (91.1-01); not caused by any 91.1 file.

## Solution

Owner: the phase that last touched `direct.rs` (90.4-04, `c2eb020c0`). Diagnose on the Windows leg: the assertion at
:1447 sits in the `declared_launcher_from(...)` block, which takes a host-keyed platform string and a home path, so
a Windows path-separator or home-resolution difference is the first suspect. 91.1-24's CI proof lists this as a
pre-existing red and does not fix it.

Proved fixed 2026-12-24 on `f28bf5b26c`, Rust test run 51460277477 (success on all three systems): the named test passed on Windows.
