---
created: 2026-12-29
title: "On Windows the exit code of gogdl, legendary and nile is lost behind PowerShell's Start-Process"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (`powershell_command`)
severity: medium
platform: windows
ready: code
---

## Problem

When PowerShell is on the PATH, a store helper is run as `powershell -NoProfile Start-Process <bin> -Wait -NoNewWindow ...`.
PowerShell exits 0 once the program has ended, whatever the program's exit code was. Measured on 2026-12-29 on Windows 11: a
`cmd /c exit 3` run this way reads as exit 0. Only a program that cannot be started gives 1.

So on Windows "Process exited with code N" is never seen for a helper. A run that fails with a plain exit code and prints no known
failure line (an uncaught Python error, for example) is recorded as done, or as "not confirmed" for GOG and Epic. The case where
gogdl prints nothing at all is handled since quick 261229-d6g.

## Next

Pass the exit code on, for example with `-PassThru` and `exit $p.ExitCode`, or start helpers without PowerShell. Check first:

- a game launch goes through the same form, and many games exit with a code other than 0; that must not become an error dialog
- the "missing game" and other callers that read a helper's error now see failures they never saw on Windows
- the golden command lines and the quoting tests pin the present form
