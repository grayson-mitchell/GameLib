---
created: 2026-12-29
title: "PowerShell's Start-Process -Wait adds about one second to every store helper run on Windows"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (`powershell_command`, `passing_the_exit_code`)
severity: minor
platform: windows
ready: code
---

## Problem

Measured on 2026-12-29 on Windows 11, `cmd /c exit 3` with captured output, median of six runs: 1.23 s with `Start-Process -Wait`,
0.23 s with `-PassThru` and `WaitForExit()`. Started without PowerShell, one run took 0.02 s. So each gogdl, legendary and nile run
takes about a second longer than it needs to. This was so before the exit code fix (quick 261229-do8), which adds no time.

## Next

Start helpers without PowerShell, or wait with `$p = Start-Process ... -PassThru; $null = $p.Handle; $p.WaitForExit(); exit $p.ExitCode`.
Check first: `-Wait` also waits for the programs the helper started, and the PowerShell form runs a batch file set as an alternative
binary, which the direct path refuses.
