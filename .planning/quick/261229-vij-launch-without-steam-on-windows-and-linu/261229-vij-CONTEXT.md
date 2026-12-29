# 261229-vij context: Launch without Steam on Windows and Linux

Source: `.planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md` (operator decision, 2026-12-27: not Mac only).

## Decisions made by the orchestrator (the todo left these to planning)

- **D-01 Linux, Windows game: Steam's own prefix and the Proton that made it.** Run it in `<library>/steamapps/compatdata/<appid>`,
  where the saves are, with the Proton build Steam last used for that prefix. Identify it from the prefix's own record (`config_info`
  names paths inside the Proton folder; `version` is only a label). Never create a prefix, never pick another Proton, never use
  GameLib's own per-game Wine settings: a different Proton can upgrade or damage the prefix Steam also uses.
- **D-02 No prefix, or its Proton is gone:** the game has never run through Steam. The verdict does not apply (existing
  `route-unsupported`, not cached) and Play uses Steam as today.
- **D-03 Run it the way Steam does:** `STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `STEAM_COMPAT_INSTALL_PATH`,
  `proton waitforexitandrun <exe>`, inside the Steam Linux Runtime the Proton's `toolmanifest.vdf` requires (`require_tool_appid`) when
  that is installed; if a required runtime is missing, treat as D-02.
- **D-04 DRM boundary:** never replace, emulate or write a `steam_api` file, never write `steam_appid.txt`, and do not set `SteamAppId`
  or `SteamGameId`. The macOS direct launch sets none of these. A game that needs Steam stays on the Steam launch.
- **D-05 Same verdict rules on every host.** Known-fix CEG, SteamStub and CEG give `steam-drm`; Steam API use gives `steam-api`; not
  readable gives `unknown`. Reuse the PE scanners the bridge arm uses, without needing a bridge bottle or the bridge head. The native
  Linux arm needs an ELF check (needed libraries and shipped `libsteam_api.so`), bounded reads, in the style of `macho.rs`.
- **D-06 Takeover signals:** the follow's RunningAppID poller is already the documented claim signal on Windows and Linux. Use it as it
  is. Do not extend `steam_log` (unmeasured there). The early-exit dialog and notices then apply on these hosts too.
- **D-07 Linux install type** (native or Windows game) comes from what is installed, not from appinfo alone: Steam Play can be forced on
  a game that has a Linux build.
- **D-08 Settings:** the Steam card shows on every OS for a per-game Steam title when it has content. No empty card. `isMacSteamTitle`
  keeps its other uses. `SteamOverlayOverride` behaviour stays as it is.
- **D-09 Scripts:** each new direct launch calls `GameScripts` `before` and `after` as the Mac-native one does.
- **D-10 No users yet:** no compatibility code for old cache records; bump the cache version if the shape changes.
- **D-11 macOS behaviour is unchanged.**

## Facts already established

- `verdict_and_input`, `resolve_input`, `compute_mac_native`, `launch_mac_native_without_steam` in `gamelib-steamlaunch/src/direct.rs`.
- `pick_launch_entry` lets an untagged entry fit only `windows` or a `.app`; decide the untagged case for `linux`. Its Windows executables
  use `\` separators and may differ in case from the files on a Linux disk.
- PE probes: `ProdBridgeProbes` in `prod.rs` (needs `BridgeCtx` and a bottle). `procscan` on Linux matches `/proc/<pid>/exe`, which for a
  Proton game is Wine's loader, not the game: Stop and the follow must be checked for that case.
- `without_steam_needs_adoption` in `play.rs` is about Mac Steam adoption and must stay false off macOS.
- Other hosts can only be compiled and unit tested here. Live checks on Windows and Linux are the operator's.

## Working rules

- Another session has uncommitted changes in `src-tauri/crates/gamelib-shortcuts` and `Cargo.lock` on main. Do not touch either.
- Plan at most 3 tasks. Filter test output. Use a private `CARGO_TARGET_DIR` and test only the crates changed.
- Cross-check other hosts with `cargo check --target` for Windows and Linux when the toolchain allows; report it if it does not.
