---
created: 2026-12-27
title: "With \"Enable Mangohud\" on, a game does not start when the distribution's MangoHud is broken in --dlsym mode (Ubuntu 22.04, Pop!_OS 22.04)"
area: launch
severity: medium
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
  - src-tauri/crates/gamelib-launch/src/builders/mangohud.rs
---

## Problem

99-UAT item 74 on 0.16.1 (Pop!_OS 22.04, glibc 2.35, package `mangohud` 0.6.5-2). Endless Sky (GOG, Linux version) with "Enable
Mangohud" on ended within a second, and Play came back with no message. With the switch off the same game started. The Windows version
did not start with it either, as the user reports.

The launch log holds `can't get libdl.so`, a text of MangoHud's own libraries, after the wrapper `/usr/bin/mangohud --dlsym`.

## Cause

Not GameLib's environment: reproduced in a plain terminal shell.

- `mangohud --dlsym /bin/true`: `can't get libdl.so`, exit 1.
- `mangohud /bin/true`: exit 0.

So this package's `--dlsym` mode stops every program. Likely, not confirmed: glibc 2.34 and later hold libdl inside libc, and MangoHud
0.6.5 looks for a loaded `libdl.so`. GameLib always passes `--dlsym` (`prepare_launch`, taken over from the TypeScript).

## Next

Before a launch with MangoHud on, run `mangohud --dlsym true` once, bounded, with the child environment. If it fails, leave `--dlsym`
out and say so in the launch log. If plain `mangohud` fails too, start the game without it and say so. Then check that the overlay
shows over a native OpenGL game without `--dlsym`; that was not tried.

## Fixed in code (2026-12-27)

Before a game is wrapped in MangoHud, `probe_mangohud` starts `true` through it (a helper, 5 s limit per try): with `--dlsym`, then
without. The first that exits 0 is used. If neither does, the game starts without MangoHud. Both fallbacks write a warning to the
game's launch log. A launch inside gamescope is not probed, because gamescope shows the overlay itself.

Run against this machine's MangoHud 0.6.5, the probe answers `Plain`.

Still to see, in a build with this fix: Endless Sky starts with "Enable Mangohud" on, and whether the overlay shows without `--dlsym`.
