---
phase: quick-261229-nlu
plan: 01
subsystem: steam-bridge
status: complete
tags: [steam-bridge, process-lifetime, macos]
---

# GameLib cleans up a crashed session's bridge bottles at startup

Commit `fe3b254d97`.

- Decision (operator, 2026-12-29): after a crash or Force Quit a bridged game stays open, without its Steam link. D-07 is amended.
  A graceful quit is unchanged.
- At startup every per-game bridge bottle gets one idle-only settle. A bottle that holds only Wine plumbing is ended; a bottle whose game
  is still open is left alone. The shared `GameLibSteam` bottle is never swept.
- It is the existing exit settle without its delay, so a launch calls it off or waits for it, and an exit drops what has not run.
  Setup lists one directory and queues; the probes run on the settle's thread.
- A game still open at that start is not watched. When it closes, Wine normally shuts its own bottle down; anything left goes at the
  next launch of that game or the next GameLib start.

All `gamelib-steambridge` and `gamelib-shell` tests, clippy, rustfmt and the two shell-source meta tests pass. Planned and written
inline, without the planner and executor agents.

**Not run live.** Check: start a bridged game, `kill -9` GameLib, then restart GameLib, once with the game open and once after ending the game. With the
game open the log says the bottle "still runs"; with only Wine processes left it says "ended N Wine process(es)".
