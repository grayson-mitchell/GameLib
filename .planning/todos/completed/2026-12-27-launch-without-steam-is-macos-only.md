---
created: 2026-12-27
title: "Launch without Steam works on macOS only; make it work on Windows and Linux too"
area: steam-launch
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (verdict_and_input, compute_mac_native, launch_without_steam)
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (without_steam_needs_adoption)
  - src/frontend/screens/Settings/sections/GamesSettings/index.tsx (isMacSteamTitle gate on the Steam card)
  - src/frontend/screens/Settings/components/LaunchWithoutSteam.tsx
---

## Problem

Operator decision, 2026-12-27: "Launch without Steam" is not an OS-dependent feature and should not be Mac only.

It was built for macOS only (quicks 261117-p38 and 261117-q1t). Two gates keep it there:

- `verdict_and_input` in `direct.rs` answers `host-unsupported` for any host but `darwin`, before it looks at the install.
- The settings page shows the Steam card, which holds the toggle, only for `isMacSteamTitle`.

Taking the two gates away is not enough: past them there is a verdict and a launch only for a Mac-native game and for a bridge install.

## Solution

Add a verdict and a direct launch for each kind of install the other systems have:

| Host | Install | How GameLib starts it |
| --- | --- | --- |
| Windows | Windows game | run the exe |
| Linux | native Linux game | run the binary (reads ELF for the Steam API check) |
| Linux | Windows game | run the exe through Wine or Proton |

- **Verdict:** keep today's rules on every host. Steam DRM (SteamStub, CEG) disables the toggle; a game that uses the Steam API, or that
  could not be checked, gets the warning. The bridge arm already checks a Windows exe for both; see whether Windows and Linux can use
  the same checks. A Linux binary needs a new check.
- **Launch entry:** `pick_launch_entry` already takes the OS; ask it for `windows` or `linux`.
- **Spawn:** `SpawnClass::Game` through `gamelib-proc`, tracked so that Stop works and the end is seen.
- **Settings:** show the toggle on every OS and let the backend verdict decide. `SteamOverlayOverride` shares the card and must stay as it is.
- **Boundary:** never replace or emulate `steam_api`. A game that needs Steam stays on the Steam launch.

To settle when planning:

- Linux, Windows game: which Wine or Proton, and whether to use Steam's own prefix (`compatdata/<appid>`), where the saves already are.
- Whether the early-exit and "Steam took over" handling works on Windows and Linux, or needs its own signals there.

## Related

`2026-12-25-scripts-card-shown-for-steam-games-but-scripts-never-run.md`. Operator rule, 2026-12-27: show the Scripts card, and run the
scripts, when GameLib launches the Steam game itself; hide the card when Steam is handed the launch. No Steam route runs the scripts
today. Decide the card by who launches, not by the OS, so that it follows this todo onto Windows and Linux.

Built in 261229-txd: the card follows the backend verdict. Each new direct launch must call `GameScripts` `before` and `after`
(`host.scripts` in `direct.rs`), as the Mac-native one does.

## Done when

On Windows and on Linux (one native and one Windows game), a game without Steam DRM starts with Steam fully closed, Stop ends it, and
GameLib sees it end. A Steam DRM game shows the toggle disabled. macOS behaves as before.

## Resolution

Built in quick 261229-vij. **It has not run on Windows or Linux.** Both are tested on this Mac with stand-ins only, and the live checks
are in `.planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md`.

- **Windows:** the game's own exe is started, judged by the SteamStub, CEG and Steam API checks the bridge uses. An exe that needs
  administrator rights goes to Steam.
- **Linux, native game:** the game's binary is started with the system's own libraries, not Steam's runtime.
- **Linux, Windows game:** started in the prefix Steam made for it, under the Proton and runtime that made it. With no prefix, Play goes
  to Steam and the toggle appears after the first run through Steam.
- **macOS:** unchanged.
- **Settings:** the Steam card shows for every Steam game and the backend verdict decides what is in it.
