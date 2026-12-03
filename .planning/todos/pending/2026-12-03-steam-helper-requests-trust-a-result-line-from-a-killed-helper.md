---
created: 2026-12-03T12:30:00.000Z
title: "Steam bridge-helper requests answer from a result line printed by a helper that was then killed or truncated"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/helper.rs (call_helper)
  - src-tauri/crates/gamelib-steampoll/src/update.rs (request_steam_install_app)
severity: medium
platform: any
ready: code
---

## Problem

`callHelper` never reads the exit code. When the helper prints a complete result line and is then timeout-killed or
its stdout is truncated, the request still answers from that line (`helper--install-timeout-with-result-line` answers
`ok`). The poll crate's own twin, `request_steam_install_app`, answers `helper-failed` on a missing code, so the two
Rust implementations of the same request now disagree on this case.

Recorded by the 90.1-06 oracle and copied as recorded by 90.1-13 (`helper.rs` ports the TS, D-18).

## Fix

Decide which is right. A complete line printed before the kill is probably a real answer for install (the request
was made), but not for `--wait` requests, where a kill means the wait did not finish. Then make `helper.rs` and the
steampoll twin agree (or route the twin through `helper.rs`), and re-record the case.
