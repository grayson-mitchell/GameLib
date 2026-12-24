---
created: 2026-12-17
title: gamelib-steambridge has about 50 Windows test reds, hidden until its test targets compiled there
area: testing
severity: medium
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/src
  - src-tauri/crates/gamelib-steambridge/tests/golden_launch_flow.rs
---

## Problem

Until 6942ca714b, `tests/common/overlay_steps.rs` used unix-only fs APIs with no `cfg(unix)` gate, so on
windows-latest `cargo test` stopped at a compile error (E0433/E0599/E0425), and every steambridge test on
Windows was unseen. Once that compiled (rust-test runs 49950984323 and 49951406573, 2026-12-17), the
crate's lib tests reported 37 failures (1093 passed), plus `setups_for_two_apps_run_their_own_sub_steps` and
`the_drm_setup_goldens_replay_through_the_rust_setup` among its integration tests. The failing modules are:

- bottled::facts, bottled::launch
- clone::fs
- drm::component, drm::prefetch, drm::setup, drm::valve_net
- head::input, head::run
- install::flow, install::root
- maintenance::followups, maintenance::remove_all
- session::effects, session::monitor

From the messages they look mostly like separator and unix-path assumptions on a Windows host. These are not
caused by phase 92.x (it adds no steambridge code), and they are red on main too.

The same runs also hit two different macOS `golden_launch_flow.rs` cases, one in each run, on otherwise identical
steambridge code. Both look timing-dependent: the deadline case left the registrants `steambridge-deadline` and
`steambridge-session-ledger` held, with no emits.

## Solution

Go through the Windows job log module by module. Fix the path handling where the production code is wrong on
a Windows host, gate with `cfg(unix)` the tests that are about unix-only mechanisms (with a comment saying why),
and re-run windows-latest. Make the two golden_launch_flow cases wait on the event they assert on, not on
wall-clock time.

Proved fixed 2026-12-24 on `f28bf5b26c`, Rust test run 51460277477 (success on all three systems): `gamelib-steambridge` had 1432 passed, 0 failed on Windows. Its unix-only test files are compiled out there.
