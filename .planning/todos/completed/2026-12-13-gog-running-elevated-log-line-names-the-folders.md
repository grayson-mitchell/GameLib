---
created: 2026-12-13T00:00:00.000Z
title: "GOG `Running elevated <program> <args>` log line names the install and support folders (92-16's elevation.rs, kept at parity)"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/elevation.rs (run_elevated_steps: the `Running elevated {file} {args}` line)
  - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs (the uninstall--win32-- and move--win32-- cases)
severity: minor
platform: windows
ready: code
closed: "2026-12-13, fixed by e2dd69cb66 (fix(92.1-05)); delta gog-elevated-log-names-no-path"
---

## Problem

`run_elevated_steps` logs one line per step before it launches it: `Running elevated <file> <args>`, with the uninstaller's or the
setup interpreter's path and arguments (`/DIR=<install folder>`, `/supportDir=<support folder>`, a working folder). 92-16 ported
it as the TS wrote it, and 92-23's uninstall fix (`gog-uninstall-logs-name-no-path`) deliberately left it alone because the line
is that module's: the `uninstall--win32--` and `move--win32--` goldens replay it verbatim. A line in `gamelib.log` names no path
(Prohibition 1), and these name the user's game folders.

## Proposal

Write the program and each folder argument as `<path>` (keep the switches, which name no place), one `fix(92-NN)` commit with its
key in `golden/install/deltas.json`, and move the recorded expectation of the three families that replay it (`setup--win32--`,
`uninstall--win32--`, `move--win32--`). D-13.
