---
created: 2026-12-05T19:20:00.000Z
title: "Steam pending-adoption record is gone after refused restarts although the log says 'pending adoption kept'"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (restart_now, play_gate, on_adoption_state, boot_migrate)
severity: medium
platform: macos
ready: code
resolved: 90.2-39 live gate on signed v0.15.1, 2026-12-06: item 3 passed (record kept after refusal and 60 s later, cleared with a logged cause after adoption)
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (item 4 of `90.2-HUMAN-UAT.md`, gap G-90.2-4-ADOPT).

WazHack (264160) was installed by GameLib while Mac Steam ran, and `steam_pending_adoption.json` held 264160. It was then
reinstalled twice (07:50:19, 07:53:41 local) and "Restart Steam now" was pressed each time; both were refused with
`SteamGame: Restart Steam now for 264160 refused (quit-timeout); pending adoption kept` (07:50:54, 07:54:19). Afterwards
`steam_pending_adoption.json` had no 264160 entry. Either the record was removed by another path (the steampoll adoption
event, the reinstall, the first run's adoption clearing it and the reinstall not re-adding it, or the boot migration),
or the log line claims something the code did not do. The refusal itself was false (see
`2026-12-06-steam-helper-spawn-false-failure-blocks-uninstall-and-restart-steam-now.md`).

## Fix

Find which path drops the record: check that a GameLib reinstall of an already-adopted game writes a fresh pending
record, and that nothing between the refusal and the next read removes it. Make the "kept" log line true by
construction (log after the store write, or say what was kept), and add a golden case for install, adopt, reinstall,
refused restart, record still present.
