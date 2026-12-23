---
created: 2026-12-11T08:20:00.000Z
title: "The Epic isLoggedIn and getEpicGamesStatus native channels have no caller, so their D-53 gate lines can never appear"
area: legendary
files:
  - src-tauri/src/legendary_native.rs:31-33 (the three native-path notes), :86 (is_logged_in), :177 (get_epic_games_status)
  - src-tauri/src/native_router.rs:741, :749 (registrations)
  - src/preload/api/helpers.ts:25 (the isLoggedIn invoker, with no caller)
  - src/common/types/ipc/native.ts:324-326 (the channel types)
  - .planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md (Required literals D3 and D5, gap G-91-1-D3D5)
severity: minor
platform: any
ready: code
---

## Problem

Found scoring the 91.2-26 live gate (2026-12-11, signed v0.15.4 and v0.15.5). D-53 made three lines Required literals of
gate item 1: `isLoggedIn answered on the native path`, `getUserInfo answered on the native path` and
`getEpicGamesStatus answered on the native path`. Only the `getUserInfo` line appears (once per launch). The other two count 0
in launches 1, 2 and 3, and neither channel name appears anywhere in the logs: nothing in the renderer, the preload's consumers
or the sidecar calls either channel. 91.2-31 resolved both rows REACHABLE from the emitter and the router registration, without
a caller (the Test 7 lesson: backend reachable is not gesture reachable). Gate item 1 therefore fails on D-53's rule
("a missing literal fails the gate item"), while D-53's intent, that these channels are not answered by the sidecar, holds: the
sidecar registers neither.

## Decided (operator, 2026-12-11)

Option A: rows D3 and D5 were amended to IMPOSSIBLE (no caller; never scored) and item 1 was re-scored pass from the captured
evidence, so this no longer holds the gate or STO-01. What is left is the cleanup: delete the two unused native channels (the
Rust handlers, their router registrations, the `native.ts` types and the preload's `isLoggedIn` invoker) together with the two
note constants, or give them a real caller if one is wanted. Keep `getUserInfo` and its note.

## Resolution (2026-12-24, debug/epic-at-boot)

Both channels are deleted with their handlers, registrations, types, preload invoker and tests (`60b508f933`, `383c0ef21e`).
`getUserInfo` and the shell's own `rpc_legendary_is_logged_in` stay.
