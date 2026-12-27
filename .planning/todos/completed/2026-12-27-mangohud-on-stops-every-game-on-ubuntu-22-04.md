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

Not GameLib's environment: reproduced in a plain terminal shell, without GameLib.

- `mangohud --dlsym /bin/true`: `can't get libdl.so`, exit 1. Every program stops.
- `mangohud /bin/true`: exit 0, but `mangohud .../Endless Sky/start.sh` ends in under a second with `can't get dlopen()` and a bus
  error. A small Python program that loads libGL and asks for `glXGetProcAddress` stops the same way.

So this package cannot preload its libraries here at all, and `mangohud` without `--dlsym` is no way out. Likely, not confirmed in its
source: glibc 2.34 and later hold libdl inside libc, and MangoHud 0.6.5 looks for `dlopen` in `libdl.so`. It is the only version the
machine's package sources offer.

## Fixed in code (2026-12-27)

`b15f414cf0` fell back to plain `mangohud`, chosen by a probe that started `true`. That was wrong: an OpenGL game would still have
died. Corrected the same day: `probe_mangohud` starts `true` through `mangohud --dlsym` once (a helper, 5 s limit). If that does not
exit 0, the game gets `/usr/bin/env MANGOHUD=1` in place of the `mangohud` script. That turns on MangoHud's Vulkan layer and preloads
nothing, and a warning in the game's launch log says that OpenGL games start without the overlay. Inside gamescope nothing is probed,
because gamescope shows the overlay itself.

Endless Sky started with `/usr/bin/env MANGOHUD=1` in a terminal kept running until it was stopped after 8 s. No overlay is expected
there: it is an OpenGL game.

## Seen in a build (2026-12-27)

Local AppImage of `e373264be9`, Pop!_OS 22.04: with "Enable Mangohud" and "Use GameMode" both on, the Linux version of Endless Sky
started and ran until the operator closed it (13:07:09 to 13:08:10). Its launch log has the warning and the wrapper
`/usr/bin/env MANGOHUD=1 /usr/games/gamemoderun`.

In the same build Our Free World Demo (Epic, Windows, umu and Proton) started with "Enable Mangohud" on, and no overlay showed. That is
as designed: it is a Godot game on OpenGL (its own log: `OpenGL API 3.3.0 ... Compatibility`). MangoHud's Vulkan layer did load inside the
Proton container, for the game too (`wine-Our Free World Demo.conf` in the launch log), so `MANGOHUD=1` gets through.

Alan Wake (GOG, umu and Proton, DXVK on Vulkan) also started and ran, with no overlay. It is a 32-bit game, and only the 64-bit
MangoHud library is installed (`/usr/lib/x86_64-linux-gnu/mangohud`; the package sources offer no i386 one). `alanwake.exe` had
`MANGOHUD=1` and `winevulkan`, but no MangoHud library in its memory map.

## Closed (2026-12-27)

The overlay showed (operator) over the Schedule I Free Sample, a 64-bit DirectX 11 game, added to GameLib by hand and started by it
through Proton with "Enable Mangohud" on. Its launch log names it in MangoHud's config lines.

So on this machine the overlay shows over 64-bit Vulkan games only. OpenGL and 32-bit games start without it: that is the
distribution's MangoHud, not GameLib. The Windows version of Endless Sky, part of the first report, was not started again; Our Free World
Demo took the same path (Windows, OpenGL, Proton).
