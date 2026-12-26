---
created: 2026-12-25
title: 'AppImage environment fix: a Steam client started by GameLib is still to be checked on Linux'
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

Proven on a real AppImage: Epic sign-in (99-UAT #58, second draft), GOG sign-in (#58, third draft), a Windows game under Proton
(#71, #73), Proton-CachyOS unpacking from `.tar.xz` (#75).

After a self-update the old mount's entries come back for one session; that is
`2026-12-27-relaunch-after-linux-self-update-keeps-the-old-appimage-environment.md`.

## What is open

With Steam closed, press Play on a Steam game so GameLib starts the client: `/proc/<steam pid>/environ` holds no
`.mount_GameLi` path and no `PYTHONHOME`.

## Not proven elsewhere

Whether an Epic or GOG sign-in carries over from 0.15.6 to 0.16.0 on Linux was never checked and cannot be: 0.15.6 could not sign
in to either (99-UAT #58, #61). `99-RELEASE.md` names this todo for that gap in SC2 and D-01.
