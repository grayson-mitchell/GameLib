---
created: 2026-12-25
title: The GOG user name and user id are written to gamelib.log when Comet starts
area: gog
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/runner.rs
resolved: '2026-12-27, quick 261227-hqf: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

Seen in 99-UAT item 86 (Linux, second 0.16.0 draft). The line that starts Comet redacts both tokens but prints `--user-id` and `--username`
in plain text, and the abort line prints them again. A player who shares the log shares their GOG account name.

## Solution

Redact both values in the logged command, as the tokens are. Find where the Comet command is logged first; `runner.rs` is a starting point,
not a confirmed place.
