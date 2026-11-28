---
created: 2026-11-28T00:00:00.000Z
title: 'windowsExeNameFromCommand splits on a backslash only and cuts at the first .exe'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as D-20 candidate 8 by 88.3-02, copied as recorded by plan 88.3-13; case: wineWindowRaise--winewindowraise-windowsexenamefromcommand (golden window_raise)).'
files:
  - src/backend/utils/wineWindowRaise.ts
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts
  - src-tauri/crates/gamelib-launch/src/raise.rs
---

## Problem

`windowsExeNameFromCommand` takes the text after the last backslash, so `D:/Games/Forward/Slash.exe` answers the whole path; it cuts at the first `.exe`, so `C:\a\b.exe.bak` answers `b.exe` and `run.exe other.exe` answers `run.exe`. The bottle monitor uses the answer as a process name for the raise fallback, so a forward-slash command falls back to a name that matches no process. Copied as recorded in `raise::windows_exe_name_from_command`.

## Fix

Split on both separators, and cut at the `.exe` that ends the program path (the one followed by a space or the end) rather than the first.

## Resolution (quick 261128-r55, 2026-11-28)

**Cause.** Both twins searched for the first `.exe` anywhere and split on a backslash only. The bottle monitor matches a plain Wine engine game by its host path (59-UAT G8), so on macOS the raise's name fallback was handed a whole host path that matches no process. The defect was live, not latent. The old TS also indexed a lower-cased copy, so a character whose lower case is longer (U+0130) slid its cut (`C:\İ\İ.exe -x` answered `İ.exe -`).

**Change.** Both twins cut at the first `.exe` followed by a space or the end of the text, and take the text after the last backslash or forward slash before it. The TS searches the original text. `raise.ts` keeps its five exports, so the shim schedule is unchanged.

**Decision.** `run.exe other.exe` still answers `run.exe`. The todo listed it under Problem, but its own Fix rule gives `run.exe`, which is the program (`other.exe` is its argument), so the recorded row stands. "A space" means U+0020, the only separator `ps` puts between argv elements.

**Golden.** `golden/window_raise/deltas.json` records `exe-name-cut-at-the-program-exe-on-either-separator`, for two rows (`D:/Games/Forward/Slash.exe` -> `Slash.exe`, `C:\a\b.exe.bak` -> null). Both replays apply it to exactly those rows and require each still to differ from the recording. No recorded file is edited. The six parity vectors are shared by `raise.shims.test.ts` and `raise.rs`'s unit test. The bottle monitor's new host-path test pins `processNames: ['fallout2.exe']`.

**`files:`.** `src/backend/utils/wineWindowRaise.ts` was deleted in 88.3-20, and the twin is `src/backend/launchrust/raise.ts`. `bottleProcessMonitor.ts` itself is unchanged: its call already passes each matched command.

**Verified.** On the Windows host (commits `1f9308d04` and `d8d8c80ab`): `raise.shims` 20 -> 27, `bottleProcessMonitor` 49 -> 50 passed with the Windows-only G8 host-path failure unchanged, the shim schedule at 34, lib `raise::` at 4, and `golden_window_raise` 6 -> 7. Prettier, eslint, codecheck, clippy `-D warnings` and `cargo fmt --check` are clean.
