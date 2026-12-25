---
created: 2026-12-25
title: In the Linux AppImage every Epic and GOG helper run fails, because the AppImage's PYTHONHOME reaches gogdl and legendary
area: packaging
severity: major
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-proc/src/spawn.rs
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

## Next

Remove the AppImage's own variables, `PYTHONHOME` first, from the environment of helpers. Check what games and Wine started by
GameLib inherit as well. Log the last stderr lines of a failed helper. Verify in a real AppImage: a
dev build does not have these variables. Find out how CI or an AppImage smoke test could run one helper from inside the image.
