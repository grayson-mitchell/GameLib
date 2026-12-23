---
created: 2026-12-18T00:00:00.000Z
title: "Quitting a game yourself within seconds shows failure notices"
area: steam
severity: medium
platform: macos
ready: code
---

## Problem

Two notices judge only by run length: "probably needs the Steam app" after a without-Steam run under 15 s, and "Game closed soon after starting" (`overlay-exit-abnormal`) after a run under 30 s. Both fired after the operator quit from the game's own menu.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.

## Resolution (2026-12-24, quick 261224-e7i)

### Cause

Both notices decided by run length alone. For the overlay notice the wrapper's exit code was also
unknown, not "other than 0": CrossOver's wrapper exits 3 to 4 s after the game, so at the 3 s grace
there was usually no code yet, and no code counted as abnormal.

### The rule now

| notice                    | reported when the game ended on its own inside the window and                             |
| ------------------------- | ----------------------------------------------------------------------------------------- |
| without Steam, under 15 s | Wine logged a crash, or no window was ever seen                                           |
| overlay, gone within 30 s | Wine logged a crash, or no window was ever seen and the wrapper code is not a clean exit |

"A window was seen" means the window raiser raised one. That a raise means the game had a window is
inferred from the saved logs, not proved. "Wine logged a crash" means Wine's own
`wine: ... starting debugger` line appeared in the launcher's output. That line has not been seen
yet for a bridged game on CrossOver.

### Limits that remain

1. A game that handles its own crash after its window appeared (Unity, probably Unreal) prints no
   Wine line, so the overlay notice stays silent.
2. A without-Steam game that shows its own "Steam must be running" box (Avernum 6 did in November)
   no longer also gets GameLib's notice. Its own message stands.
3. A without-Steam game that flashes a window and then quits to restart through Steam gets no notice.
4. A quit before the raise has hit (roughly the first two seconds), and a title whose window belongs
   to a process the raise does not target, can still show the false notice.
5. A game that crashes while the player is quitting it is reported. It did crash.
6. The wrapper code of a clean quit stays unknown until the new log line is seen in a live run.

The Mac-native half (`gamelib-steamlaunch/src/direct.rs`) was already fixed in 90.5-20.

### Live checks still owed to a person

These have NOT been done. Restart `pnpm tauri:dev` first, then:

- Quit an overlay game (Planet Crafter, 1284190, is installed) from its own menu within 30 s and see
  no notice.
- Quit a game started without Steam within 15 s and see no notice.
- Read the wrapper's code from the `superseded session exited (code ...)` line of the overlay run.

### Live check, 2026-12-24 (Planet Crafter, 1284190)

- Overlay run: PASS. Quit from inside the game, gone after 28 s of play, no notice. Log 10:54:00: `the game had shown its
  window, so its exit after 28075 ms is not reported as abnormal`.
- Wrapper code of a clean quit: `Some(0)`, logged 3 s after the game was gone (limit 6 is answered).
- Launch without Steam: STILL OWED. No notice was shown, but that run lasted 22 s of play, past the 15 s window, so it proves
  nothing about the new rule.
