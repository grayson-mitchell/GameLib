---
created: 2026-12-05T19:20:00.000Z
title: "Steam launch watch loses a game that hands off to another process, so Play never shows playing and Stop is unreachable"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
severity: medium
platform: macos
ready: live-gate
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (item 4 of `90.2-HUMAN-UAT.md`, gap G-90.2-4-WATCH).

With "Launch without Steam" on and Steam quit:

- WazHack (264160) uses the Steam API, so it relaunched through Steam. GameLib's toast explained that correctly, but the
  Play button never changed to playing although WazHack was running.
- Stellaris (281990) launched without Steam (the core claim holds), then handed off to the Paradox Launcher, a separate
  app. The Play button never changed to playing, so Stop could not be reached.

`gamelib.log` has no launch or watch lines at all for these plays (only the setting toggle and the achievement cache),
so there is nothing to diagnose from. With Steam open, a normal Play of WazHack did show playing, and Stop closed it.

## Fix

1. Log the launch and the watch's decisions (started, which pid or claim it follows, why it ended) for every launch
   route, names and counts only.
2. Make the watch follow a hand-off: a Steam-API game relaunched by Steam (its RunningAppID claim or the folder pid
   scan) and a launcher hand-off (pids running from the install folder, or a known launcher mapping), so playing and
   Stop work for both. Re-run item 4's launch-without-Steam step on a signed build.

## Re-run on the signed gap build v0.15.1 (90.2-39, 2026-12-06): still open for launcher hand-offs

The gap build logs the launch and the watch now, and WazHack passes (playing shown, Stop closes it, back to Play), but
only through the needs-Steam fallback. Stellaris still fails (G-90.2-4-WATCH, item 4 of `90.2-GAP-HUMAN-UAT.md`):

- 20:22:03 direct start of the install folder's `dowser`; 20:22:06 it exits after 3330 ms and hands over to the Paradox
  Launcher.
- The Paradox Launcher runs from `~/Library/Application Support/Paradox Interactive/launcher-v2.2026.15/`, outside the
  install folder. The follow looks only for processes under the install folder, so there is no playing status (the
  button reads Play while the launcher is up), Stop is unreachable, and at 20:23:37 the follow ends "no successor
  within the start window".
- The same exit also pushes the notice `direct-launch-needs-steam` ("closed right after starting without Steam...
  turn it off in its settings"), which is false here: the launcher was running and the launcher itself offered to
  continue without Steam.

Fix on top of the list above: when the direct start exits early, decide "needs Steam" only if no successor is found
anywhere; follow a launcher hand-off by a known launcher mapping (Paradox Launcher for Paradox titles) or by a process
whose parent chain or start time ties it to the launch, not only by the install folder, and make Stop reach it. Re-run
item 4 on a signed build. See also `2026-12-06-steam-direct-launch-early-exit-should-offer-to-start-steam-and-turn-off-the-setting.md`.

## Resolution 2026-12-06: fixed in code (quick task 261206-shw); the live re-run is owed by 90.2-GAP-HUMAN-UAT item 4

What changed. The follow now recognises a launcher that the game's own files declare. Paradox's
`launcher-settings.json` at the install root (string `gameId` and `exePath`) maps to
`~/Library/Application Support/Paradox Interactive/`, on macOS only. A process under that root counts as a
successor when it started at or after the launch process (both start stamps come from the same source), alongside the
install folder and the RunningAppID claim. So playing holds through the launcher and the game it starts, and Stop is
reachable throughout.

For a declared game, the needs-Steam notice waits for the follow. It is dropped when any successor shows inside the
start window, and pushed once, before the follow's `done`, when the window ends with none. Games that declare no
launcher keep the notice at the exit, which is the WazHack path the 90.2-39 run passed.

Item 1 of the todo (the launch and watch lines) and the Steam-relaunch half of item 2 were done by 90.2-34.

Options weighed. Argv naming the install path: rejected, the Paradox argv was never captured. The parent chain:
rejected, `dowser` has exited and its children are reparented to launchd before the first look. A LaunchServices
relationship: rejected, no API ties a launched app to its opener after the fact. Chosen: the declared root plus the
start-stamp rule.

Known limits.

- A Paradox Launcher already open before Play is not followed (its stamp is earlier), and the game is found only if
  it starts from the install folder inside the start window.
- An argv[0] outside the root (for example, App Translocation) falls back to today's folder-only look, and the notice
  then comes at the window end instead of at the exit.
- Stop ends the follow and closes the game from the install folder, but leaves the launcher open. The Stop kill set
  stays inside the install folder.

The live proof still owed: item 4 of
`.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/90.2-GAP-HUMAN-UAT.md`, re-run on a signed
build.

The related UX todo `2026-12-06-steam-direct-launch-early-exit-should-offer-to-start-steam-and-turn-off-the-setting.md`
stays open and is untouched.

Commits: 614f14e2d (tests, RED), ad2701c50 (the fix, GREEN).
