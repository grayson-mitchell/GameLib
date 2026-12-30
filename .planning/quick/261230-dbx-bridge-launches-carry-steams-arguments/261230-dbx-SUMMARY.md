---
phase: quick-261230-dbx
plan: 01
status: complete
live_gate: passed
---

# Summary: Steam's launch arguments on bridge launches

Built as planned, on the TCP and the DRM route. `split_launch_arguments` moved from `gamelib-steamlaunch` to
`gamelib-steambridge` and is re-exported, so both launch kinds split the same way. The log says how many arguments a launch
carries, not what they are. An argument string with a control character, or over 512 characters, is dropped.

Steam lists `-game portal -steam` for Portal (read from PICS 2026-12-30).

Live check: Play Portal through the bridge; it reaches its menu, and the log has `has 3 Steam launch argument(s)`. The first
Play must be online: a target stored before this change holds no arguments.

Not done: the per-game launch arguments setting (`launcherArgs`) is not read by the Steam launch code either.

Passed live 2026-12-30: Portal (400) logged `has 3 Steam launch argument(s)` and reached its menu.
