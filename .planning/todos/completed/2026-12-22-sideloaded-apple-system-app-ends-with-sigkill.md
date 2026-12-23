---
created: 2026-12-22T00:00:00Z
title: A sideloaded Apple system app (Chess) is killed by SIGKILL when GameLib starts it
area: sideload
severity: minor
platform: macos
ready: code
files:
  - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
---

## Problem

Phase 98.5 live gate, item 7, launch 3: a sideloaded `/System/Applications/Chess.app/Contents/MacOS/Chess` ended with signal
SIGKILL at 06:21:43 (games log). The crash report shows a launch constraint violation: macOS refuses an Apple system binary that
is exec'd directly instead of being started through LaunchServices.

## Fix direction

Start a sideloaded `.app` bundle through LaunchServices (`open -W -n -a <bundle>` so GameLib still gets an exit) instead of
exec'ing the binary inside it, or decline a program that lives under `/System` or `/Applications` Apple bundles with a clear
message. Pick one with the operator; the first keeps the game tracked, the second only stops the failure.

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-GATE-FINDINGS.md` and the `test: 7` gap
entries in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).

## Resolution (2026-12-24): fixed in code, live check owed

The operator chose to start such an app through macOS (quick 261224-eqy).

A Mac game whose program is inside an `.app` under `/System` is no longer run directly. Play now asks macOS to open the app
(`/usr/bin/open -W -n -a <bundle>`, with the game's arguments after `--args`), and GameLib shows the game as playing until the app
has closed. Stop, and the quit's "end the running games", close the app itself, also after GameLib was restarted while the app
ran. A copy of the app that was already open before the launch is left alone. If macOS cannot start the app, the launch reports
that it did not start. Every other sideloaded game launches as before.

**Owed: the live check.** No test starts Chess or `open`, so none of this has been seen on the real app. Start a fresh dev build
with `pnpm tauri:dev`, then:

1. Play the sideloaded Chess. It opens and stays open, and GameLib shows it as playing.
2. Close Chess with Cmd-Q. GameLib shows it as no longer playing, with no error message.
3. Play it again and press Stop in GameLib. Chess closes within about a second.
4. Open Chess from the Finder, then Play it from GameLib (a second Chess opens) and press Stop. Only GameLib's copy closes.
5. Play it, close GameLib and choose to end the running games. Chess closes.
6. Play it, close GameLib and leave the game running. Start GameLib again: Chess shows as playing, and Stop closes it.
7. Play one ordinary sideloaded Mac game. It starts and stops as before.

A failure in any of these reopens this todo.

**Limits.**

- The app's own output is not in the game's log.
- GameLib cannot tell a crash of the app from a normal close.
- Wrapper commands act on `open` only, not on the app, and a wrapper that itself fails reads as an app that did not start.
- A helper program inside a system app's bundle opens that app, not the helper.
- A system app with no window of its own was not tried.
