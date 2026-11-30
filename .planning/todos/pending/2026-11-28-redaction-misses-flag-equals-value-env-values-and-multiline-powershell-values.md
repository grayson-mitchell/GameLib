---
created: 2026-11-28T12:00:00.000Z
title: "Runner log redaction misses a PowerShell value holding a line terminator"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (redact_parts: matches whole elements, so a --flag=value element is never redacted)
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (redact_wrapped: the opening needs the flag to end the element, and the lazy pattern does not cross a line terminator)
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (get_runner_call_without_credentials: the env words, written KEY=value)
severity: minor
platform: any
ready: code
---

## Problem

Narrowed at the 2026-11-30 merge. Quick 261129-21u closed two of the three gaps: a `--flag=value` element is redacted on
both branches, and a caller env variable with a credential word in its name prints `NAME=<redacted>`. One is left:

- On the PowerShell branch a value holding a line terminator is not redacted, because the pattern cannot complete across
  it (`the_powershell_pattern_does_not_cross_a_line_terminator` pins it). The value stays in the line in the clear. No
  live caller passes one.

## Solution

Decide whether a PowerShell value may span a line terminator (a wrapped value that holds one would then be redacted up
to its closing text). Pin it with a unit test and record the delta in `golden/redaction/deltas.json`.
