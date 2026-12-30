---
created: 2026-12-27
title: After a self-update on Linux the relaunched GameLib hands the old AppImage's library paths to everything it starts, until the next normal start
area: packaging
severity: medium
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-core/src/child_env.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

99-22 Task 3, item 93 (0.16.0 updated itself to 0.16.1 on Linux). The update passed. In the relaunched 0.16.1:

- `APPDIR` is the new mount, but `PATH`, `LD_LIBRARY_PATH`, `PYTHONPATH`, `XDG_DATA_DIRS`, `PERLLIB`, `QT_PLUGIN_PATH` and
  `GST_PLUGIN_SYSTEM_PATH*` hold the entries of the new mount AND those of the old 0.16.0 mount.
- `child_env` removes only entries under the current `APPDIR`, so every helper still gets the old mount's entries. Seen on the running
  `gogdl`: it had loaded `liblzma.so.5`, `libbz2.so.1.0` and `libffi.so.8` from the old mount.
- `PYTHONHOME` is cleaned, so `gogdl` ran and the download went on.
- The old AppImage runtime process and its mount were still there 2 minutes after the update; its file is
  `/tmp/tauri_current_app*/current_app.AppImage (deleted)`, about 133 MB held in `/tmp`.

Reproduced with a tiny archive and the `LD_LIBRARY_PATH` of that `gogdl`: `tar -xf a.tar.xz` fails with
`liblzma.so.5: version 'XZ_5.4' not found`, exit 2; without the variable it exits 0. This is the second symptom of
`2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`, back for one session. Expected from the same cause, not
tried: Proton games and a Steam client started by GameLib in that session.

## Cause

The updater's relaunch starts the new AppImage with the old process's environment, and the AppImage's launch scripts put their
entries in front of what they inherit. The unit test `a_sibling_mount_folder_is_not_under_appdir` pins that another mount is left alone.

## Fixed in code (quick 261227-en4, `5a4d775f21`)

`child_env` in the started version also drops entries of an older mount of the same AppImage (`.mount_<name><6 random>` beside
`APPDIR`), so it does not matter which version did the relaunch. The old process and its mount still stay until GameLib is closed; that is
left as it is.

A real AppImage update to a version with this fix still has to prove it: right after the relaunch, `/proc/<pid>/environ` of a helper
(`gogdl`, say) holds no `.mount_GameLi` path.

A user on 0.16.1 who has just updated: close GameLib and start it again. Checked the same day: after a normal start `gogdl` and a
launched program had no AppImage entry left, and the old process and mount were gone.
