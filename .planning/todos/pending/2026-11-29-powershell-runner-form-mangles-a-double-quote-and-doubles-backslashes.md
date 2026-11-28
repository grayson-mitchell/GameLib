---
created: 2026-11-29T12:00:00.000Z
title: "The PowerShell runner form hands the runner doubled backslashes and splits an argument holding a double quote"
area: launch
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (powershell_command)
  - src-tauri/crates/gamelib-launch/tests/windows_quoting.rs
---

## Problem

Measured 2026-11-29 through the real powershell.exe. Start-Process joins `-ArgumentList` with spaces, and the inner
`"value"` wrapping with every backslash doubled is not CommandLineToArgvW quoting. So `C:\dir\x` reaches the runner as
`C:\dir\x`, `C:\my dir\` as `C:\my dir\`, and an argument `a"b` followed by `c` as the single argument `ab c `.

This is ported TS behaviour that quick 261129-21p kept on purpose, so that a working call did not change at the runner.
No caller passes a `"` today.

## Solution

Windows-quote each argument (`src/backend/storeManagers/gog/windowsElevation.ts` `toWindowsArgument` is the in-repo
pattern), record it as a delta, and extend the end-to-end PowerShell test in `windows_quoting.rs` with rows holding
backslashes and double quotes (the current test deliberately has none).
