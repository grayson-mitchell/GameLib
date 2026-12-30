---
status: resolved
trigger: "Our Free World Demo (the Epic capture title N1) crashes before its title screen under CrossOver 26.3"
created: 2026-12-30
updated: 2026-12-30
---

## Current Focus

hypothesis: confirmed (see Resolution)
next_action: none

## Symptoms

expected: the demo reaches its title screen
actual: fatal error right after the `Godot Engine v4.7.1.stable` line; no window
errors: `wine: Unhandled page fault on read access to 0000000000000000 at address 0000000000000000`
reproduction: every launch in the game's bottle, CrossOver 26.3.0.39832

## Evidence

All arms ran `wine --bottle GameLib-legendary-a65a0afe57db4cd1ae1d3f38e5c536a2 "./Our Free World Demo.exe" --verbose` outside
GameLib, on macOS 27.2.1 (Apple M5 Ultra), 2026-12-30.

| Arm | Result |
| --- | ------ |
| no change | crash within 3 s; last lines `NVAPI: Init OK!`, `NVAPI: Deleting old profile...` |
| `WINEDLLOVERRIDES="nvapi64,nvapi="` | same crash; NVAPI still initialises, so CrossOver drops the variable (as spike 031 found) |
| `--rendering-method mobile --rendering-driver vulkan` | no crash in 25 s; Vulkan 1.2.290 device up (window not looked at) |
| per-exe `AppDefaults\Our Free World Demo.exe\DllOverrides` nvapi64="" | no crash in 25 s; OpenGL 4.1 device up; window shows "Welcome to Our Free World" with a Play Game button |

`user.reg` was backed up before the last arm and restored after it (`cmp` identical).

## Eliminated

- A GameLib launch defect: the crash reproduces without GameLib.
- Wine-Staging as the fix: not tried, not needed once the CrossOver arm worked.

## Resolution

root_cause: Godot 4's OpenGL startup writes an NVIDIA driver profile whenever `nvapi64.dll` loads. CrossOver's nvapi64 answers
the init call, then a later profile call goes through a null pointer. Inferred from the last log line, the jump to address 0 and
the override arm; the exact missing function was not traced. Same crash as Overlooting 3410180 (53-19).
fix: bundled tier-2 known fix `a65a0afe57db4cd1ae1d3f38e5c536a2-epic.profile.json` disabling nvapi64 for this exe only.
verification: gamelib-knownfix tests pass, including a new one that pins the compiled `reg add`. Launch through GameLib passed 2026-12-30
21:27 (dev build, operator): GameLib wrote the override into the restored `user.reg`, the log reaches `OpenGL API 4.1 Metal`,
`raiseWineGameWindow` raised the window, and the operator confirmed the welcome screen.
files_changed: public/fixes/a65a0afe57db4cd1ae1d3f38e5c536a2-epic.profile.json, src-tauri/crates/gamelib-knownfix/tests/bundled_seeds.rs
