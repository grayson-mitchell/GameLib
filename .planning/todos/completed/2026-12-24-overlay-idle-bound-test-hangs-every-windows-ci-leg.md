---
created: 2026-12-24
title: The overlay idle-bound test hangs forever on Windows and uses up the CI leg
area: testing
severity: major
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-legendary/tests/idle_bound.rs
  - src-tauri/crates/gamelib-legendary/src/eos.rs
---

## Problem

`the_overlay_check_ends_a_silent_child_with_a_timeout` never ends on Windows. In `rust-test.yml` run 51430043928
(2026-12-23, main at `8d15a868ca`) it was still running when the multi-crate step hit its 60-minute limit, so every crate
after `gamelib-legendary` in that step (`gamelib-shortcuts` among them) was not tested. It blocks a green Windows leg, which
99-18 needs.

## Cause

Read from the code of tokio 1.54.1; not yet reproduced on a Windows machine.

- The test has `start_paused = true` and a real child that prints nothing. A paused clock moves only when the runtime is idle.
- On Windows tokio reads a child's pipe through `Blocking<ArcFile>` (`process/windows.rs`), which is a `spawn_blocking` task, and
  the runtime holds the paused clock still while one runs (`inhibit_auto_advance` in `runtime/blocking/schedule.rs`).
- The silent child keeps that read open, so neither the idle bound nor the test's own outer timeout can fire. On unix the
  pipe is polled, so the clock jumps and the test passes.

It came in with `e7293549b8`. No other paused-clock test was found that runs a real child on Windows.

## Solution

Do what the other tests in the file do: give the overlay check a form that takes its bounds (`is_enabled_bounded`, as
`refresh_bounded` and `launch_options_bounded` have), and run it on the real clock with `bounds(500)` inside `within`. Pin the
production bound separately, by checking that `observed_run` carries `ReadBounds::DEFAULT.idle`. Do not limit the test to unix:
that hides it instead.

## Resolution (2026-12-24)

Fixed in `cf57d6decc` (99-26), another way than proposed: the test keeps the production bound on a paused clock, moves that clock by
hand once the child runs, and has a limit in real time. It runs on Windows, not only on unix. Proved by `rust-test.yml` run
51460277477 (`f28bf5b26c`), where the Windows leg passed whole.
