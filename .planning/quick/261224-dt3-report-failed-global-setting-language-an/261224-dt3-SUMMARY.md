---
phase: quick-261224-dt3
plan: 01
subsystem: settings
status: complete
tags: [settings, error-reporting, ipc, rust, react]
requires: []
provides:
  - 'settingWriteFailed push for every failed setSetting and changeLanguage'
  - 'app-wide "Settings not saved" dialog'
affects: [settings-screen, per-game-settings, library-focus-row, window-frame, tools-buttons]
tech-stack:
  added: []
  patterns: ['one reporter in Rust, one app-wide renderer handler, fixed dialogId']
key-files:
  created:
    - src/frontend/state/SettingWriteFailed.ts
    - src/frontend/state/__tests__/SettingWriteFailed.test.ts
    - src/frontend/hooks/__tests__/useSettingsContext.writeFailed.test.tsx
    - src/frontend/screens/Settings/components/__tests__/altBinClear.test.tsx
    - src/frontend/screens/Settings/components/__tests__/Tools.test.tsx
  modified:
    - src-tauri/src/settings_native.rs
    - src/preload/api/settings.ts
    - src/frontend/hooks/useSettingsContext.ts
    - src/frontend/state/initStateSubscriptions.ts
    - src/frontend/state/launchWithoutSteamSetting.ts
    - src/frontend/screens/Settings/components/Tools/index.tsx
decisions:
  - 'The UI language stays after a failed language save; only the text says which part was not saved'
  - 'writeConfig only rejects; its callers show their own message'
  - 'Event renamed gameSettingWriteFailed -> settingWriteFailed, no shim'
requirements-completed: [TODO-2026-12-22-report-failed-global-settings-writes]
metrics:
  duration: 26min
  completed: 2026-12-24
actuals:
  tokens: 20300
  tasks: 3
  commits: 6
commits: 6
plan_head_before: f96c043074d0cc1c7743bbc88237ed7cc9ca8444
plan_head_after: 1e33352a2a5bf62058ef57b5752b5c9d16215ed3
---

# Quick 261224-dt3: Report failed setting and language writes Summary

A failed `setSetting` or `changeLanguage` is now one `gamelib.log` line and one `settingWriteFailed` push, answered by a
single "Settings not saved" dialog from any screen, with the stored value re-read and mirrored app state put back.

## Commits

| Commit | What |
| --- | --- |
| `87585e2536` | Task 1: reporter, rename, app-wide dialog, global re-read, catalogue and gate records |
| `d496991ead` | Task 2: no second message, mirrored state restored, Alt*Bin clear once |
| `4aa8dcf0c3` | Task 3: Tools buttons clear "running" in a `finally` |
| `7bd6333ae4` | Gate follow-up: drop an `@public` tag that made a knip baseline line stale |
| `3e8d9ae45d` | Gate follow-up: bring the three Alt*Bin controls into the hardcoded-string scope |
| `1e33352a2a` | Todo moved to `completed/` with a resolution |

## Verification (on the final tree)

| Check | Result |
| --- | --- |
| `cargo test --bin gamelib-shell` | 2177 passed, 0 failed, 2 ignored |
| Clippy ratchet, toolchain 1.99.1 | PASS (darwin) |
| Jest Frontend, Preload, Common | 481 suites, 8485 tests passed |
| Jest Meta, the plan's pattern | 31 suites, 1527 passed, 1 skipped |
| `pnpm codecheck` | exit 0 |
| `pnpm lint` | 0 errors, 231 warnings, ratchet PASS |
| `pnpm find-deadcode`, `jest-mock-ceiling`, `check:ipc-contract` | PASS |
| `pnpm lint-translations:gamelib` | 0 hard failures |
| `pnpm planning-gates` | 12/12 |
| `rustfmt --check`, `prettier --check` on written paths | clean |

`public/locales/en/gamelib.json` is prettier-ignored, so no format check covers it. It was written by `pnpm i18n`.

## TDD

Each task's tests were written and seen to fail before the implementation (Rust: compile errors on the new signatures).
RED and GREEN share one commit per task, as the plan asks for three code commits.

## Deviations from Plan

**1. [Rule 3 - Blocking] Placeholder helper binaries for `cargo test`.** The plan's worktree prep does not include
`pnpm download-helper-binaries`, and the shell crate's build script needs `GalaxyCommunication.exe` and
`EpicGamesLauncher.exe` under `build/bin/x64/win32/`. Two one-line placeholder files were written there (git-ignored,
nothing downloaded). They are still in the worktree.

**2. [Rule 1 - Bug] Knip tag.** I added an `@public` tag to the renamed export, which made the plan's renamed baseline line
stale. Removed (`7bd6333ae4`).

**3. [Rule 3 - Blocking] Alt*Bin controls became fork-touched.** The plan did not expect Task 2 to add them to the
fork-touched list, so the `A-17` staleness guard failed. Added to scope, the gate then flagged a literal `'Invalid'` in each.
That call was overwritten by `'invalid'` on the next line in the same tick, so it was removed rather than translated or
declared as debt. A test pins the visible label and passed before and after. This goes slightly past the plan's "leave the
rest of each file alone". Final pins: fork-touched 504, scope 378 (`3e8d9ae45d`).

**4. Handler registration.** The listener is registered at once and only the handling waits for i18next, so a push that
arrives early is not lost.

## Not tested

- Nothing was run live. The dialog has not been seen on screen, in the settings modal, console mode or the login screen.
- No real failing write was reproduced in a running app.
- Windows and Linux were not run; CI covers them.
- Meta suites outside the plan's pattern were not run; CI runs them.
- `graphify update .` was not run: the worktree has no graph. Run it in the main checkout after merge.

## Known Stubs

None.

## Self-Check: PASSED

All five created files exist, and all six commits are ancestors of `HEAD`.

## Merge

Merged into main as `4decec1092` after merging main (Epic boot fixes) into the branch. The i18n gate counts became fork-touched 505, scope 379. No live check was done.
