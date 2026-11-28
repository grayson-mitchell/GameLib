---
created: 2026-11-28T12:00:00.000Z
title: "Runner log redaction misses the --flag=value form, caller env values in the per-game line, and a PowerShell value holding a line terminator"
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

Three latent gaps in the runner-call redaction, left open when quick 261128-v90 closed the repeated-flag todo (that
change was scoped to the repeated flag). No live caller passes any of the three today: the original todo's census
checked the `--code`, `--token`, `--password` and `--client-id` call sites.

- From 88.2 code review IN-04: a `--flag=value` argv element never equals the flag, so its value is not redacted. This
  holds on the argv branch (`redact_parts`) and in the wrapped PowerShell shape (`redact_wrapped`), whose opening needs
  the flag to end the element.
- From 88.2 code review IN-04: the caller env values are written as `KEY=value` in the per-game full line
  (`get_runner_call_without_credentials`). gamelib.log's general form lists env names only (`changed_env_names`, quick
  261127-u6h), so only the per-game logs carry the values. Anything credential-like a future caller puts in
  `options.env` reaches them.
- Found during quick 261128-v90: on the PowerShell branch a value holding a line terminator is not redacted, because the
  pattern keeps the TS `.` rule and cannot complete across it (`the_powershell_pattern_does_not_cross_a_line_terminator`
  pins it). The value stays in the line in the clear.

## Solution

Decide all three in one change, as the original todo asked: redact the value of a `--flag=value` element on both
branches, decide whether the per-game line redacts or names its env values, and decide whether a PowerShell value may
span a line terminator (a wrapped value that holds one would then be redacted up to its closing text). Pin each with a
unit test, and re-record any golden vector that moves with a note in the replay's module doc.
