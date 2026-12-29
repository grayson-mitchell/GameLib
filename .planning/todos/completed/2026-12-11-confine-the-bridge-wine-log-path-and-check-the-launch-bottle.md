---
created: 2026-12-11T18:00:00.000Z
title: "Confine the bridge wine-log path to the GameLib trace root, open it O_NOFOLLOW, and check the launch bottle equals the app's own"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/prod.rs (BoundedWineLog::open / open_capped)
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs (LaunchInput::within_bounds, path_ok)
  - src-tauri/crates/gamelib-launch/src/wine_cmd/env.rs (CX_BOTTLE / WINEPREFIX from settings)
  - src/common/types/ipc/rustInvoke.ts (stale `secret?` comment near RUST_STEAMBRIDGE_HELPER_ENSURE)
severity: minor
platform: macos
ready: code
resolved: 2026-12-29
resolution: "Already fixed by plan 97-05 (9e1f120778, d4078e2911): the wine log is confined to the two GameLib trace roots by folder and name shape, opened O_NOFOLLOW with an fstat regular-file check, and gets no marker once past its cap; the launch refuses a bottle or a wine prefix other than the app's own. The stale comment in rustInvoke.ts is gone. The todo was never closed; checked against the code and tests on 2026-12-29."
---

## Problem

The 96.2 security audit (96.2-SECURITY.md, F-96.2-10 / AR-96.2-02) accepted this at low severity, below the
high block threshold.

- **Wine-log path is not confined.** `BoundedWineLog::open` creates the file if missing (0600, append) at the
  absolute `wineLog.path` in the `steambridge_launch` input. Only its length is bounded (`path_ok`, <= 4096
  UTF-16). It is not confined to the GameLib trace root or a bottle. The TS head builds it from fixed locations
  (`openOverlayWineLog(buildOverlayPaths(appFolder).traceRoot, ...)` and `drmWineLogPathFor(...)`). However, a
  caller of the op could create or append to any user-writable file.
- **Symlink check is racy and partial.** The check is `symlink_metadata` then `open` with no `O_NOFOLLOW`, which
  leaves a check-then-open window. Intermediate symlinks are followed. Once a file is already past the cap, a
  truncation marker is still appended to it.
- **Launch bottle is not checked (observation on T-96.2-16).** The wine command's `CX_BOTTLE`/`WINEPREFIX` come
  from the head-supplied `settings` and are never compared to `bridge_bottle_name_for(app_id)`, though everything
  else in the session derives the bottle from the appId.
- **Stale comment.** The `RUST_STEAMBRIDGE_HELPER_ENSURE` comment in `rustInvoke.ts` still says the reply carries
  `secret?`. Since 96.2-17 it does not.

## Solution

- In `open_capped`, require the parent dir to resolve, after canonicalizing, inside the GameLib trace root, as
  `parent_is_within_bottle` does for the cfg. Alternatively, accept only the `<appId>-<digits>.overlay.wine.log`
  / `.wine.log` name shapes under known roots. Open with `O_NOFOLLOW` and refuse a non-regular file afterwards
  through `fstat`. Write no marker into a file that is already past the cap.
- In `LaunchInput::within_bounds`, refuse a `settings.wine_crossover_bottle` (and a `WINEPREFIX` that resolves to
  a bottle) that is not `bridge_bottle_name_for(app_id)` for the bridge arm. Answer `steambridge_launch:bad-args`.
- Fix the stale comment.
- Add tests: a path outside the root, a final-component symlink planted between check and open, and a foreign
  bottle name are each refused.
