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

## Closed (2026-12-29)

Reproduced with the code of gogdl v1.3.0, a throwaway folder and a local server: a 500 or 401 for the product deleted every file of the
manifest, and an empty owned list deleted the DLC's files.

- `3e6ed59c2b`: before a native Linux update GameLib makes the same two requests with the same token. Without an answer gogdl is not
  started. The owned list is asked only when the update includes DLC.
- `e94b83d611`: hard links to the manifest's files (`.gamelib-update-keep` in the install folder) until the first progress line. A run that
  fails or leaves an empty manifest gets its missing files and manifest back. Leftovers are settled at the next update.

Moving the manifest aside was not used: gogdl then downloads the whole game again.

Limits: a file system without hard links has only the check. Not run with a real update of a real game. Not reported to gogdl yet.
