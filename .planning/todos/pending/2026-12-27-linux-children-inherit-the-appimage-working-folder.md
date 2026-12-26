---
created: 2026-12-27
title: On Linux, programs started from the AppImage inherit its working folder, which is gone once GameLib closes
area: packaging
severity: minor
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-core/src/child_env.rs
  - src-tauri/crates/gamelib-proc/src/spawn.rs
  - src-tauri/src/shell_open.rs
---

## Problem

Seen on 2026-12-27 while closing `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`. Play started the Steam client
from the AppImage, then GameLib was closed:

- Steam's outer launch script (`bash`) kept its working folder in the unmounted AppImage: listing `/proc/<pid>/cwd` answered
  `Transport endpoint is not connected`.
- That script, the outer `steam` process and `srt-logger` had `PWD=/tmp/.mount_GameLi.../usr`. The Steam client itself did not: Steam
  changes to its own folder.

No harm was seen: Steam and a Proton game ran. A program that stays in the inherited folder could fail once GameLib closes.

## Cause (likely, not confirmed)

`child_env` cleans the environment, not the working folder. A shell sets `PWD` again from the folder it starts in, so cleaning the
variable alone cannot remove it.

## Next

Give a child with no working folder of its own one outside the mount (the home folder, say) when GameLib runs from an AppImage. First
check that no helper relies on the inherited folder. Prove it in a real AppImage: `/proc/<pid>/cwd` of a started Steam's launch script.

## Fixed in code (2026-12-27)

`child_env` now cleans the working folder with the environment, in the one step every spawn goes through (`ChildEnv::apply`). In a
running AppImage, a command with no working folder of its own starts in the home folder, or in `/` when `HOME` is no folder. A folder
the caller chose stays, and nothing changes outside an AppImage. No spawn was found that relies on the inherited folder, which is
read-only inside the mount.

`gamelib-proc/tests/child_env.rs` starts real children from a stand-in inside a fake mount and reads their working folder; it fails
with the fix taken out. GameLib's own process, its reaper and WebKit's processes keep the AppImage folder on purpose.

A real AppImage with this fix still has to prove it: with Steam closed, press Play on a Steam game. `/proc/<pid>/cwd` and `PWD` of
Steam's launch script must not name a `.mount_GameLi` path.
