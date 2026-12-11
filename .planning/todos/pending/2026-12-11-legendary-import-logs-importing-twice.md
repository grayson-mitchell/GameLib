---
created: 2026-12-11T09:30:00.000Z
title: "An Epic import logs `Importing <appName>.` twice for one `legendary import` run"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/game/import.rs:50 (the line)
severity: minor
platform: any
ready: code
---

## Problem

Seen in the 91.2-26 live gate (item 3, signed v0.15.5, 2026-12-11). Locate existing installation on Our Free World Demo logged
`Importing a65a0afe57db4cd1ae1d3f38e5c536a2.` at 21:06:00, then the one `legendary import …` command, then the same line again,
then `imported Our Free World Demo`. Only one import ran, so this is a duplicate log line, not a duplicate run, but it reads
like two imports.

## Fix

Find the second writer (a log in both the router and the runner, or a log inside a retry path) and keep one.
