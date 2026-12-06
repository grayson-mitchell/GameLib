---
created: 2026-12-05T19:20:00.000Z
title: "Steam helper probes fail falsely: uninstall is refused on every game and Restart Steam now never relaunches"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs (is_process_running_from_folder)
  - src-tauri/src/steaminstall_dispatch.rs (ShellHelperRun::run, HELPER_STDOUT_CAP, asyncapi::call_blocking)
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (restart_steam, steam_running, mac_pgrep)
severity: major
platform: macos
ready: live-gate
resolved: 90.2-39 live gate on signed v0.15.1, 2026-12-06: items 1 (uninstall, busy table 238248 bytes, running refusal) and 3 (Restart Steam now relaunched once) passed
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (items 1 and 4 of `90.2-HUMAN-UAT.md`, gap G-90.2-1-HELPER).

1. **Uninstall is refused on every Steam game.** WazHack (264160) three times (07:24:05, 07:24:16, 07:25:02 local) and
   The Bard's Tale (41900) once (07:39:00) showed "Couldn't check whether <game> is running", with
   `SteamGame: delete of appId <id> refused: running check failed (ps timed out after 2000 ms)` in `gamelib.log`. The
   same `/bin/ps -A -ww -o args=` under `env -i` takes 0.04 s on that Mac. The timeout is false.
2. **"Restart Steam now" never relaunches.** Twice, `steam_osx` exited (the pid watch shows it gone at 07:50:27 and
   07:53:52), yet GameLib logged `[Steam] Steam did not quit within 30157 ms; not relaunching 264160` (30191 ms the second
   time) and showed "Steam didn't quit, so WazHack couldn't be set up". `restart_steam` treats a failed `pgrep` probe as
   still running (`steam_running(ctx, host).unwrap_or(true)`), so a probe that always fails reads as "Steam never quit".
   The Play path's adoption restart, which runs the same probe, worked (pid 50363 to 55448, one restart).

## Leads (not confirmed)

- `ps` printed 197 KB on that Mac, above `HELPER_STDOUT_CAP` (64 KB) in `steaminstall_dispatch.rs`. Check what
  `gamelib_proc::spec::SpecProcRunner` returns when stdout passes `max_buffer`: if the run ends with no exit code,
  `is_process_running_from_folder` maps `code: None` to "ps timed out". A busy process table on any unix box would do
  the same.
- `ShellHelperRun::run` maps any `asyncapi::call_blocking` error to `HelperOutput::default()` (code `None`, so again
  "timed out"). If `call_blocking` fails when called from some contexts (an IPC handler already on the runtime), both
  the uninstall and the Restart-now button would fail while the Play path does not. The Restart-now path uses
  `ctx.spawner` rather than `ShellHelperRun`, so check whether its spawner fails the same way from the button's call
  context.
- Neither failure path logs why the probe failed. Log the real cause (cap hit, spawn error, call_blocking error).

## Fix

Find the real cause (start with the two leads), make a probe failure distinguishable from a timeout and log it, and do
not let a failed probe read as "still running" forever in `restart_steam` without saying so. Re-run items 1 (uninstall)
and 4 (Restart Steam now) of the 90.2 UAT on a signed build. Leftover from the gate: The Bard's Tale is still installed
on the operator's Mac because it could not be uninstalled.
