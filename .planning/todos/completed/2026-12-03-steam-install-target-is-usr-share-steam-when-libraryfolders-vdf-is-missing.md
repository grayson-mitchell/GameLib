---
created: 2026-12-03T09:50:00.000Z
title: "Steam install target is /usr/share/steam/steamapps on every platform when libraryfolders.vdf is missing or does not parse"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (steam_libraries, SYSTEM_STEAM_LIBRARY)
  - src/backend/utils.ts (getSteamLibraries)
severity: major
platform: any
ready: code
---

## Problem

`getSteamLibraries` starts its list with `/usr/share/steam` and filters the list by existence only when
`libraryfolders.vdf` exists and parses. With no `libraryfolders.vdf` (or a malformed one) it returns
`['/usr/share/steam']` unfiltered, so `resolveSteamInstallTarget` targets `/usr/share/steam/steamapps`, on macOS and
Windows too, where that directory never exists. The install then fails late, writing nowhere useful, instead of
answering "no registered Steam library". Where `/usr/share/steam` does exist (a Linux distro package) it is always the
primary library, ahead of the user's own `defaultSteamPath`.

Recorded by the 90.1-01 oracle (`install_location--target-missing-libraryfolders`) and copied as recorded by 90.1-09
(D-18): the Rust `steam_libraries` returns the same unfiltered list.

## Fix

Add `/usr/share/steam` on Linux only, and filter by existence on every path (missing and malformed
`libraryfolders.vdf` included), so the no-library case answers `LocationError::NoLibraries`. Then re-record the case.
Also decide whether the system library should come before the user's `defaultSteamPath` at all.

## Resolution 2026-12-07

D-01. The location half landed in 90.3-01: a missing or unparsed `libraryfolders.vdf` is an empty library list on every OS, so the target answers `LocationError::NoLibraries`. The install copy is here (90.3-06): `location_error_result` maps `NoLibraries` to its own `steam.download.error.noLibrary` copy ("Your Steam library folder couldn't be found..."), never "Steam pre-download timed out". Unit-tested in `defects_903_install.rs`. Commit d4de4e409.
