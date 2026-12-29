---
phase: quick-261229-vij
reviewed: 2026-12-29T10:35:21Z
depth: deep
diff_range: 47ddfd1fd2..b5ba2c504b
files_reviewed: 28
files_reviewed_list:
  - src-tauri/crates/gamelib-app/src/steam_actions.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/steam_actions/verdict-reply-unknown-kind.json
  - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/elf.rs
  - src-tauri/crates/gamelib-steamlaunch/src/installed.rs
  - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
  - src-tauri/crates/gamelib-steamlaunch/src/macho.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
  - src-tauri/crates/gamelib-steamlaunch/src/proton.rs
  - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--host-unsupported-linux.json
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src/common/types.ts
  - src/common/types/steam.ts
  - src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx
  - src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts
  - src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts
  - src/frontend/screens/Settings/sections/GamesSettings/index.tsx
findings:
  critical: 0
  warning: 5
  info: 1
  total: 6
  necessity: 0
status: issues_found
---

# Quick 261229-vij: Code Review Report

**Reviewed:** 2026-12-29T10:35:21Z
**Depth:** deep
**Files Reviewed:** 28 (the large test file `direct_hosts.rs` in part)
**Status:** issues_found

## Summary

Review by reading only. Nothing was run, on any system. No blocker was found. The five warnings are wrong choices of what to run (the entry,
the build, the Proton, the client folder) and one cache rule that turns the setting off when offline.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A tagged side tool is chosen over an untagged default entry

**File:** `src-tauri/crates/gamelib-steamlaunch/src/installed.rs:77-85`
**Issue:** The entries are sorted by type, but the first one tagged for the system wins over every untagged one, whatever its type.
With `[{Game.exe, type "default", no oslist}, {Config.exe, type "config", oslist "windows"}]` the choice is `Config.exe`. Play then opens the
config tool instead of the game, and the DRM and Steam API verdict is about the wrong exe. The same happens on Linux with an untagged
`game.sh` and a tagged `editor.sh`. The bridge's `pick_windows_launch` and the Mac pick have the same tag-first rule, so this is an old rule
taken to new systems. The pick test covers tagged entries of different types and one untagged entry, never this mix.
**Fix:** Keep the entries that fit the system (tagged for it, or untagged and fitting), then sort by `(type_rank, untagged, x86)` and take the
first. Tagged then wins only within one type.

### WR-02: A forced Steam Play install runs the native build when both builds are on disk

**File:** `src-tauri/crates/gamelib-steamlaunch/src/installed.rs:335-341`
**Issue:** `compute` returns the native build as soon as the Linux entry's file exists. A game that ships its Linux and Windows files in one
shared depot has both on disk. When the user forces Proton for it in Steam, GameLib still starts the Linux binary, so the saves in the
Proton prefix are not there and a second set of saves starts. D-07 wants the installed type because Steam Play can be forced; file
presence alone cannot tell in this case.
**Fix:** When both entries resolve, read the app manifest's `UserConfig` `platform_override_source` (Steam writes `windows` there for a forced
install; this key name is from knowledge of Steam, not from this repo) and choose the Windows build when it says so. Without that
answer, `route-unsupported` is the safe choice.

### WR-03: The client folder falls back to a setting that is not checked and differs from the record

**File:** `src-tauri/crates/gamelib-steamlaunch/src/proton.rs:182-193`
**Issue:** When the client folder in `config_info` is gone, `defaultSteamPath` is used if it is only an absolute path. It is not checked to exist
and it is not the recorded text. Scenario: games, prefix and Proton are on a second disk, and the home folder was renamed. The recorded client
folder is gone but the Proton is still found, so the run starts with another client path, or one that does not exist. By this module's own
description, Proton compares that text and refreshes the prefix when it differs, so GameLib changes the prefix Steam also uses. That goes
against D-02 and T-261229vij-03 (anything unclear uses Steam). `the_setting_stands_in_only_for_a_recorded_client_folder_that_is_gone` locks
the behaviour in.
**Fix:** Drop the fallback: a recorded client folder that is gone answers `None`. Steam then runs the game once and writes a new record.

### WR-04: The recorded Proton path is not tied to the Steam that owns the prefix

**File:** `src-tauri/crates/gamelib-steamlaunch/src/proton.rs:77-95`, used at `:166`
**Issue:** Any recorded path that exists on this machine is accepted. GameLib supports Flatpak Steam (`gamelib-steamfiles/src/discover.rs:76`),
whose games are under `~/.var/app/com.valvesoftware.Steam/`. Inside that sandbox Steam sees its folder as `~/.local/share/Steam`, so the
prefix's record names paths there. On a machine that also has the normal Steam package, the same text is the other Steam's folder. If that one
has a Proton of the same name but another version, GameLib runs the Flatpak prefix with it, which D-01 forbids because it can upgrade or
damage the prefix. The sandbox path is from knowledge of the Flatpak package and was not checked here.
**Fix:** Require the Proton to be in one of the libraries of the Steam GameLib is set to use, or in that Steam's `compatibilitytools.d`, and the
recorded client folder to resolve to that same Steam root. Otherwise answer `None`.

### WR-05: A native Linux game started by a script never launches without Steam when offline

**File:** `src-tauri/crates/gamelib-steamlaunch/src/installed.rs:253`, `src-tauri/crates/gamelib-steamlaunch/src/direct.rs:1012-1013`
**Issue:** A launch entry such as `start.sh` is not an ELF file, so its warning is `unknown`, and `unknown` is never stored. Online, Play works.
Offline, the launch entry cannot be read, there is no record, the verdict has no binary, and Play goes to Steam ("no launch binary") although
the same game launched directly before. Launch scripts are common for native Linux games, and offline is a main reason to use the setting.
Windows `.bat` entries have the same problem.
**Fix:** Store an `unknown` verdict that has a binary and whose cause is a file that is readable but not an executable format. Keep read errors
and panics out of the cache. The buildid check and `cached_binary_is_gone` already limit a stale answer.

## Info

### IN-01: The install folder check does not follow links

**File:** `src-tauri/crates/gamelib-steamlaunch/src/installed.rs:106-137` and the check in `launch` (`is_inside`)
**Issue:** `find_under` uses a `stat` that follows links, and `is_inside` compares path text. If the install holds a link `bin` to `/opt/other`, an
entry `bin/game` passes both checks and a file outside the install runs. T-261229vij-01 says the exe is checked to be inside the folder.
`proton.rs` checks a tool's program the same way. The risk is low: the content comes from the game or tool, whose own code runs anyway.
**Fix:** Compare the real path of the binary with the real path of the install or tool folder before the start.

## Checked, no defect found

- **Script balance:** every path after a before script that ran reaches one `after`: exit with no follow, the follow's end, a follow that did
  not start, a refused or failed start, and the elevation fallback. The exception is an exit watcher thread that cannot start, which is older
  than this change.
- **Elevation:** error 740 keeps its OS code through the spawner, sends no status frame, and goes to Steam.
- **Waits:** the Proton run waits for its process group and ends on Stop or shutdown. A program the game leaves running in that group keeps
  the game shown as playing until Stop.
- **Windows paths:** joins, containment and the process scan accept mixed separators; verbatim paths appear only inside the scans.
- **Cache:** a record answers only for its own kind, folder and buildid, and a missing binary is computed again. A change of launch options in
  Steam without a new buildid is not seen, as before on macOS.
- **Hostile input:** the ELF, `config_info` and `toolmanifest.vdf` reads are bounded, with checked arithmetic.
- **macOS:** the environment, entry pick, verdict and cache rules are the same.
- **Settings card:** both controls return nothing when they do not apply, and the stylesheet hides a card that holds only its title.

Accepted limits listed in the SUMMARY (Proton's per-game workarounds, a child in its own session, no Steam runtime for native games) are not
repeated as findings.

---

_Reviewed: 2026-12-29T10:35:21Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_
