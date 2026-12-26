---
created: 2026-12-25
title: The Linux AppImage's own environment reaches the programs GameLib starts, so no Windows game starts, Epic and GOG cannot sign in, and .tar.xz downloads do not unpack
area: packaging
severity: major
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-proc/src/spawn.rs
  - src-tauri/crates/gamelib-wine/src/extract.rs
---

## Problem

99-20 Sitting L, items 58 and 59, on 0.15.6 and 0.16.0. Nobody can sign in to Epic or GOG in the AppImage: `gogdl auth`,
`legendary auth --code` and `legendary cleanup` all exit 1 with no output. The profile does not matter; an empty one fails too.

## Cause

The running 0.16.0 `gamelib-shell` has `PYTHONHOME=<AppImage mount>/usr/` in its environment (also `PYTHONPATH`,
`LD_LIBRARY_PATH` and the GTK variables), and the helpers inherit it. Both helpers are bundled Python programs. Reproduced by hand
with the bundled 0.15.6 binaries in an empty folder:

- clean environment: `gogdl auth` prints `null`, exit 0; `legendary --version` exit 0.
- only `PYTHONHOME` added: both exit 1, `ModuleNotFoundError: No module named 'encodings'`.
- only `PYTHONPATH` or only `LD_LIBRARY_PATH` added (gogdl): exit 0.

GameLib's log shows only the exit code; the Python error on stderr is not logged. A game's launch log lists the versions as
`Legendary: invalid`, `gogdl: invalid`, while comet 0.2.0 and Nile 1.2.0 answer, so nile is not affected.

## Second symptom: Proton-CachyOS does not install (item 75)

`Proton-CachyOS-latest` (a `.tar.xz`) downloaded, then `wine-tar failed with exit code 2` and `failed: extract`. GE-Proton (a
`.tar.gz`) installed. Reproduced with a tiny archive and the running app's `LD_LIBRARY_PATH`: the system `xz` loads the AppImage's
older `liblzma.so.5` and stops with `version 'XZ_5.4' not found`; `tar` then exits 2. Without the variable it unpacks. So any
system program GameLib starts can break this way, depending on the distribution's versions.

## Third symptom: no Windows game starts (items 71, 73, 76)

A Windows game (Avernum 6, sideloaded, GE-Proton-latest) never started, twice. The launch log shows the command
`tools/runtimes/umu/umu_run.py <exe>` and then Python's fatal error `No module named 'encodings'` with
`PYTHONHOME = '/tmp/.mount_GameLi…/usr/'`. umu runs on the system's Python, and Proton's own `proton` script is Python too, so
turning umu off is not expected to help (not tried). In the same launches `eac_runtime` and `battleye_runtime` failed with
`extract tar-failed`, as in the second symptom. The user saw no error: the button just went back to Play.

## Fourth symptom: a Steam client started by GameLib inherits it (item 79)

With Steam closed, Play in GameLib started the client (14:24:57). That `steam` process carried `PYTHONHOME`, `PYTHONPATH`,
`LD_LIBRARY_PATH` and the GTK variables of the AppImage for its whole life, also after GameLib was ended and the mount they point
to was gone. Steam's console log repeats `No module named 'encodings'`, and Avernum 6 (Proton) ended at once with exit code 127,
`steam-runtime-launch-client: ... libXau.so.6: cannot open shared object file`. ADOM (native) did run. After Steam was started from
the desktop, with none of the variables, the same Play worked in four seconds. Steam also updated itself between the two tries.

## Next

Remove the AppImage's own variables, `PYTHONHOME` first, from the environment of helpers. Check what games and Wine started by
GameLib inherit as well. Log the last stderr lines of a failed helper. Verify in a real AppImage: a
dev build does not have these variables. Find out how CI or an AppImage smoke test could run one helper from inside the image.

## Fixed in code (quick 261225-lu0)

`gamelib_core::child_env` cleans the environment of every child inside an AppImage: it drops the variables the AppImage's launch
scripts set (`PYTHONHOME`, `GTK_PATH`, `APPDIR`, ...), removes the AppImage's entries from `PATH`, `LD_LIBRARY_PATH`,
`XDG_DATA_DIRS` and the other list variables while keeping the user's own, and leaves a game's own settings on the command alone.
The `gamelib-proc` spawn functions call it themselves; the opener (browser, `steam://`) starts through `open::commands` and
`spawn_first_detached`; the deep-link registration commands are repeated clean; snapshots of the environment used to build a
child's environment (launch, Wine, runner host, Steam launch) are cleaned. GameLib's own process and WebKit's helper processes
keep the AppImage environment on purpose. Failed helpers' stderr is NOT logged (it can hold authorization codes).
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
