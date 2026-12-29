---
phase: quick-261229-o4a
plan: 01
subsystem: steam-bridge
status: complete
tags: [steam-bridge, process-lifetime, macos]
---

# A bridged game left open by a crash is picked up at the next start

Commit `b25d8126ea`.

- New `session/adopt.rs`: one scan at boot. An open game gets an ordinary bridged session, already `Running`, with no window raise.
  Stop, the quit question, the quit kill and the exit settle needed no change.
- A process counts only when the engine reports it as that bottle's own, so the same title in the shared `GameLibSteam` bottle is not taken.
- The wineserver used by Stop and quit is read from the running server's command line.
- `playing` is sent again on every `frontendReady`.
- A Play waits at most 5 s for the scan. The launch without Steam now also checks for a live session; before, it did not.
- The Steam link stays gone until the game is started again. Play time counts from the pick-up.

Tests of `gamelib-steambridge`, `gamelib-steamlaunch` and `gamelib-shell`, clippy, rustfmt and the two shell-source meta tests pass. One
`gamelib-shell` test outside this change (`a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight`, a 60 ms wait) failed once
under load, then passed 10 of 10 alone and in a full rerun. Planned and written inline, without the planner and executor agents.

**Seen live** (log, 2026-12-29, The Planet Crafter): picked up at two dev restarts (17:18:44, 17:22:30); its end was noticed at 17:23:41,
and no Wine process was left after the quit at 17:23:43.

**Follow-up `1ed4db7f9f`** (live check, 21:25): with `wineserver` and the game force-quit, `UnityCrashHandler64.exe` survived, was picked up as a
running game, and kept its bottle's Wine processes from the clean-up. A game whose bottle has no wineserver in two looks a second apart
is now ended with its bottle. Seen live at 21:26:27: "ended 8 Wine process(es)", none picked up, none left.

**Stop, Play and a quit on a picked-up game:** the operator ran these steps on 2026-12-29 and reported no problem. The logs of those runs
were already rotated away, so they are not confirmed from a log.
