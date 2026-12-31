---
created: 2026-12-30
title: A game started through Steam that opens its own launcher reads as not started
area: steam
severity: medium
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/steam_log.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs
  - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
---

## Problem

Seen live on macOS on 2026-12-30 with Stellaris (281990), "Launch without Steam" off, during the checks of batch
261227-hqd. Steam starts `dowser` from the game's folder; that ends within seconds and the Paradox Launcher takes over from
`~/Library/Application Support/Paradox Interactive/`. The watch of a Steam launch looks only in the game's folder. Both
plays went wrong while the launcher was open:

| Play  | What the watch saw                                                               | What the operator saw                                 |
| ----- | -------------------------------------------------------------------------------- | ----------------------------------------------------- |
| 22:12 | `dowser` and the launcher's installer at 22:12:53, gone at 22:12:58: Playing, done | The button went back to Play as the launcher loaded   |
| 22:13 | Nothing: `dowser` came and went between two looks                                | Launching for 90 s, then Play; no message noticed     |

- In the second play GameLib pushed `launch-not-started` at 22:15:21, which was false: the launcher ran until 22:16.
- The operator did not see that notice. It hides itself after 8 s, and the operator was probably in the launcher; GameLib
  next got the focus at 22:16:06. Not proven.
- With no Playing, Stop cannot be reached. The game itself was not started from the launcher in these two plays.
- "Launch without Steam" does it right: its follow knows the Paradox Launcher (quick 261206-shw). On the same evening it
  showed Playing through the launcher and the game, and Stop closed the game.

Steam knew all along. Its `gameprocess_log.txt` for the second play:

    22:13:53 AppID 281990 adding PID 67862 as a tracked process "'.../Stellaris/dowser'"
    22:13:54 AppID 281990 adding PID 67868 as a tracked process        (the Paradox Launcher)
    22:16:16 Remove 281990 from running list

## Solution

On macOS let the watch read Steam's game log, as the follow already does (`steam_log.rs`): `Launched` is Playing and
`Removed` is done. That covers any launcher, not only Paradox's. Keep the folder scan for when the log cannot be read. With
that, `launch-not-started` is not sent for a game Steam still has in its running list.

Check how Stop behaves then: it ends only processes under the game's folder, so with only the launcher open it has nothing
to close. Windows and Linux have Steam's RunningAppID and were not tested.

Consider keeping `launch-not-started` until it is dismissed: it comes 90 s after Play, when the user may be elsewhere.

**Live check:** Stellaris with "Launch without Steam" off. Playing while the launcher is open for over 90 s, and in the
game; Play after both are closed; no notice.

## Fixed 2026-12-30 in `9eb8f3546e` (quick 261230-v58), live check owed

The watch reads Steam's game log beside the game's folder: Playing for as long as Steam lists the game, and no
`launch-not-started` for a game it lists. When Steam removes a run that nothing else attached to, within 90 s of Play,
GameLib waits up to 10 s for a launcher to take over, because on 2026-11-27 the launcher showed up 2 s after the removal.
The cost: a game quit within 90 s of Play gives the Play button back up to 10 s later, before 2 to 4 s.

Not changed: with only the launcher open, Stop closes nothing and the button goes back to Play. The notice still hides
itself after 8 s.

**Live check (macOS)**, with "Launch without Steam" off for Stellaris:

- [x] Playing while the launcher is open for over 90 s, and in the game; Play after both are closed; no notice
- [x] An ordinary Mac game played for over 90 s and quit: how long until the button is back on Play

## Closed 2026-12-31: passed live on macOS

- Stellaris through Steam: Playing from 10:09:12, through about 5 minutes in the launcher and into the game, until 3 s after
  Steam removed it at 10:15:00. The operator confirmed the button; the log has no `launch-not-started`.
- That run ended in a crash of Stellaris itself (SIGSEGV while loading planet classes, with four mods on, three of them made
  for versions 1.6 to 2.1). Not GameLib.
- LIMBO (48000), in Steam's list from 10:17:12 to 10:20:34: Playing, then back to Play. Confirmed by the operator.

Left as they are: Stop with only the launcher open closes nothing, and the notice hides itself after 8 s.
