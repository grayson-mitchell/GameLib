---
created: 2026-12-08T12:00:00.000Z
title: "Windows CI: the real-PowerShell .lnk golden test times out at 30 s on slow runners"
area: shortcuts
files:
  - src-tauri/crates/gamelib-shortcuts/src/windows/lnk.rs:35 (WRITE_SHORTCUT_TIMEOUT)
  - src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs (a_real_powershell_run_writes_a_lnk_holding_the_launch_url)
severity: minor
platform: windows
ready: code
---

## Problem

`rust-test.yml` run 47034003952 (the first three-OS run of phase 91) failed its Windows leg in gamelib-shortcuts `golden_windows` with `powershell did not exit within 30000ms` from `a_real_powershell_run_writes_a_lnk_holding_the_launch_url`. Phase 91 did not cause it: nothing in gamelib-shortcuts or its dependencies changed, and main run 46124286666 failed the same test with the same message on its first attempt and passed on rerun.

The cap is `WRITE_SHORTCUT_TIMEOUT` (30 s, lnk.rs:35). On main the `golden_windows` binary took 18.7 s, 24 s and 25.5 s against it. The test's own comment records 23-28 s PowerShell 5.1 `Add-Type` module scans on windows-latest (measured 2026-11-26). The same constant also bounds the shipped shortcut write, so a slow user machine could hit it too.

## Solution

Rerunning the Windows job is the workaround. Either give the test its own wider bound, or make the timeout a parameter the test widens. Decide separately whether the shipped 30 s cap should grow. Verify on `rust-test.yml`'s Windows leg.

## Resolution (2026-12-24)

Fixed in `810514b522` (quick 261224-fj9). Both real-PowerShell tests now run under a 120 s bound of their own. The shipped 30 s
`WRITE_SHORTCUT_TIMEOUT` is unchanged and still checked. No code was changed for a slow user machine: whether the shipped cap should
grow is still undecided.

Not yet seen on Windows: the tests only compile for it from a Mac. The first `rust-test.yml` Windows leg that reaches
`golden_windows` has to confirm it, and that needs `2026-12-24-overlay-idle-bound-test-hangs-every-windows-ci-leg.md` fixed first.
