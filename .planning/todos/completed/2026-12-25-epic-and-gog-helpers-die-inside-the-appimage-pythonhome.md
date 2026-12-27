---
created: 2026-12-25
title: The Linux AppImage's own environment reaches the programs GameLib starts, so no Windows game starts, Epic and GOG cannot sign in, and .tar.xz downloads do not unpack
area: packaging
severity: medium
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-core/src/child_env.rs
  - src-tauri/crates/gamelib-proc/src/spawn.rs
---

## Problem

99-20 Sitting L, items 58, 59, 71, 73, 75, 76 and 79, on 0.15.6 and on the first 0.16.0 draft: the AppImage's own variables
(`PYTHONHOME`, `PYTHONPATH`, `LD_LIBRARY_PATH` and the GTK ones) reached every program GameLib started. Epic and GOG could not
sign in, no Windows game started under Proton, `.tar.xz` downloads did not unpack, and a Steam client started by Play carried the
variables for its whole life and then could not start Proton games.

## Fixed (quick 261225-lu0, in 0.16.0)

`gamelib_core::child_env` cleans the environment of every child inside an AppImage, and the `gamelib-proc` spawn functions, the
opener and the environment snapshots use it. GameLib's own process and WebKit's helpers keep the AppImage environment on purpose.
A gate in `rustSourceRules.test.ts` fails on a new bare spawn, opener call or environment snapshot.
A real AppImage still has to prove it: Epic and GOG sign-in, a Windows game under Proton, `.tar.xz` unpacking, and a Steam client
started by Play (`/proc/<steam pid>/environ` holds no `.mount_GameLi` path and no `PYTHONHOME`).

## Resolution (2026-12-27)

Proven live on Linux (Pop!_OS) in real AppImages:

- Epic and GOG sign-in: 99-UAT item 58, second and third 0.16.0 drafts. GOG's first failure there had another cause (the missing
  `gog_store` folder, its own todo).
- A Windows game under Proton started by GameLib: items 71 and 73. Its processes held no `.mount_GameLi` path and no `PYTHONHOME`.
- `.tar.xz` unpacking: item 75 (Proton-CachyOS installed) and item 76 (both anti-cheat runtimes).
- A Steam client started by Play, on 2026-12-27: with Steam closed, Play on ADOM started it (11:13:39). The client's environment
  held no `PYTHONHOME` and no `.mount_GameLi` path. GameLib was then closed and its mount was gone; in that same client The Age of
  Decadence (230070, `AoD64.exe`) started under Proton and was still running a minute later. None of its processes held an AppImage
  path, and Steam's console log had no `encodings` or `libXau` error. That is the case that failed in item 79.

Left over, with no harm seen: children inherit GameLib's working folder, which is inside the mount. Todo
`2026-12-27-linux-children-inherit-the-appimage-working-folder.md`.

## Not proven elsewhere

Whether an Epic or GOG sign-in carries over from 0.15.6 to 0.16.0 on Linux was never checked and cannot be: 0.15.6 could not sign
in to either (99-UAT #58, #61). `99-RELEASE.md` names this todo for that gap in SC2 and D-01.
