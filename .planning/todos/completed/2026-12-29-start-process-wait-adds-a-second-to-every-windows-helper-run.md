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

## Tried and taken back 2026-12-30 (quick 261230-tdo)

The `-PassThru`, `$p.Handle`, `WaitForExit()` form is **not safe** on Windows PowerShell. It opens the process only after the start, so a helper
that ends at once leaves no exit code, and a good run read as "Process exited with code 1" on the Windows CI (`6d838dda47`, reverted).
What is left: `[Diagnostics.Process]::Start`, which holds the handle from the start, or no PowerShell at all. Either needs work on a Windows
machine. `legendary uninstall` must keep `-Wait`, because it starts the game's own uninstaller.

## Done 2027-01-02 (quick 270102-eqx, `6974137975`)

Store helpers are started without PowerShell when their program is an absolute `.exe`. `legendary uninstall`, games, batch files and bare names
keep it. With the real CLIs a run is 0.4 to 0.6 s shorter.
