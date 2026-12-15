---
created: 2026-12-13T12:00:00.000Z
title: "The head's engine log lines format port error text (error, detail, why) that may carry a path"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/head/engine.rs (the warn lines at :322, :438, :465, :496, :583, :596, :601, :648)
  - src-tauri/crates/gamelib-steambridge/tests/head_log_hygiene.rs
severity: minor
platform: any
ready: code
---

## Problem

`head_log_hygiene.rs` (97-11) replays every recorded `launch_head` case and finds no path, HOME or setting value in any
line, and `head::run` itself now logs a fixed step word where it used to log a port's error text. `head/engine.rs` still
formats `{error}`, `{detail}` and `{why}` (the engine ports' own error strings) into several `warn` lines. The recorded
errors carry no path, so the test is green, but the production engine ports (`engine_bottle_prepare`,
`engine_decide_launch`, `ensure_pinned_engine`) can answer an OS error that names the bottle or the engine's folder
(T-28-04).

## Fix

Log the reason word the engine ports already classify (`reason`) and drop the free text, or pass the text through a path
scrubber, and add a case to `head_log_hygiene.rs` whose scripted engine port errors with a planted path. 97.3 can take
it with the cutover, which is when the ports become live.

## Closed

Closed by 97.3-03: every head engine warn line now carries a fixed step word, the engine's reason word or a code-shaped token (`error_code`), never free text; `engine_port_errors_with_a_planted_path_never_reach_the_log` plants a path in every port failure.
