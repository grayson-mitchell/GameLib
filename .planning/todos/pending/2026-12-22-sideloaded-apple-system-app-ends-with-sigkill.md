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
