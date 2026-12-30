---
phase: quick-261230-dbx
plan: 01
type: execute
autonomous: true
---

# Bridge launches carry the arguments Steam starts the game with

Found live 2026-12-30: Portal (400) stops with "setup file gameinfo.txt doesn't exist in subdirectory hl2". The log shows
`Running Wine command: hl2.exe`; Steam starts it as `hl2.exe -game portal`. `launch_exe.rs` read a launch entry's
`executable` and `workingdir` and dropped its `arguments`.

1. Keep `arguments` on the picked entry and in the stored `.bridge.launchTarget`, so an offline launch has them too.
2. Command parts: the exe, Steam's arguments, the known fix's. On the DRM route they follow the game's path (the helper starts
   the game with the rest of its command line).
3. Not when a known fix names another exe, and not on a launch without Steam, whose verdict already brings them.

Verify: head replays for each shape, goldens unchanged, clippy.
