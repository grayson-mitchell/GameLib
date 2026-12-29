---
created: 2026-12-28
title: "Updating a Linux GOG game deletes its files when GOG answers an error"
area: gog
severity: critical
platform: linux
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/game/update.rs
  - src-tauri/crates/gamelib-gog/src/runner.rs
resolved: 2026-12-29
resolution: "GameLib asks GOG for the same data with the same token right before it starts gogdl, and does not start it without a Linux installer in the answer. Cause proven by running the real gogdl 1.3.0 manager against an API that answers nothing: it deleted the game file. Left: an answer lost in the moment between the two requests. Not run on Linux."
---

## Problem

Read in the source of the pinned gogdl v1.3.0 (`gogdl/dl/managers/linux.py`), not reproduced live.

When GOG does not answer the game data (an HTTP error or a sign-in problem), `setup()` logs "Could not fetch game data. Check your
connection or auth." and carries on with an empty list of installers. The update then compares the files in `.gogdl-linux-manifest`
with that empty list, counts every one of them as deleted, removes them, and writes a new manifest with no files.

GameLib already reads that log line as a failure, but by then the game is gone.

## Solution

Prove it first with gogdl in a folder of its own and a server that answers an error. Then stop it before the run: for a native Linux
GOG game, ask GOG for the game data in GameLib first and do not start gogdl when there is no answer. That leaves a small gap between
the two requests. Moving `.gogdl-linux-manifest` aside for the run closes it (gogdl then has nothing to compare and deletes nothing),
but removed files would stay after a real update, so weigh the two. Also report it upstream.

Found by the research of quick 261228-8i2.
