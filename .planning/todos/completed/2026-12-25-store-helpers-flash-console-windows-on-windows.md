---
created: 2026-12-25
title: 'Console windows of store helpers on Windows: fixed; a start and opening a library not recorded as checked'
area: runners
severity: minor
platform: windows
ready: human
files:
  - src-tauri/crates/gamelib-proc/src/spec.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Seen in 99-20 Sitting W (items 19 to 21), on 0.15.6 and on 0.16.0: at each start, each Refresh, on opening a library and at other
actions, a cascade of console windows opened in front of GameLib. One window per helper run (`legendary.exe`, `gogdl.exe`,
`nile.exe`, `comet.exe`).

## Fixed (quick 261225-wfx, `6192a4da2e`, in 0.16.1)

Helper runs and the system probes start without a console window; the PowerShell host that runs a helper gets the flag, and its
`-NoNewWindow` makes the helper share that hidden console. A game launch keeps its console there; the console beside a GOG game
(99-UAT #57) was fixed separately by quick 261227-czv, which is in no release yet.

## Passed live

2026-12-25, development build of `main` (`200a891347`) on Windows: Refresh opened no console window.

## What is open

The check also named a start and opening a library. Neither is written down as seen. Needs: the operator confirms that a start of
0.16.1 and opening a library show no console window.

## Closed 2026-12-31: live check passed

Measured on the installed 0.16.1 on Windows, not seen by the operator: a watcher listed every visible console or Windows Terminal
window every few milliseconds, and recorded the helper processes. Each run first opened a console on purpose, and the watcher caught it.

- A start (09:46:31, watched for 40 s): legendary, gogdl and nile ran, with their PowerShell hosts. No console window.
- Opening the library from Downloads, then the Balrum page (09:47:47 to 09:47:53): gogdl ran for the page. No console window.

`comet.exe` did not run in either. It runs beside a GOG game launch, which quick 261227-czv covers.
