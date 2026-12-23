---
phase: quick-261223-n5s
plan: 01
subsystem: downloads
tags: [steam-bridge, download-queue, i18n]
status: complete
requires: []
provides:
  - "`Runner::busy`, `RunError.busy`, `RunOutcome::busy()` and `is_busy()` on the download queue port"
  - "`busy: true` on a bridge install or update refused by the flight table"
affects: [95.3]
key-files:
  modified:
    - src-tauri/crates/gamelib-downloads/src/ports.rs
    - src-tauri/crates/gamelib-downloads/src/run.rs
    - src-tauri/crates/gamelib-downloads/src/notify.rs
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-steambridge/src/flight.rs
    - src-tauri/crates/gamelib-steambridge/src/orchestrate/install.rs
    - src-tauri/crates/gamelib-steambridge/src/orchestrate/maintenance.rs
    - src-tauri/src/bridge_orchestrator.rs
    - src-tauri/src/downloads_runners.rs
    - src-tauri/src/downloads_steam.rs
    - src-tauri/src/game_in_flight.rs
    - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/phases/95.3-bridge-update-verify-uninstall-and-live-gate/95.3-REVIEW-FIX.md
    - .planning/phases/95.3-bridge-update-verify-uninstall-and-live-gate/95.3-REVIEW-DISPOSITION.md
key-decisions:
  - "The queue asks whether a title is held before its first status frame, because suppressing only the done would be too late"
  - "A title is held when the shell claims it (uninstall or move), or a bridge flight has no orchestrator run behind it"
plan_head_before: 6a3d935b1045a060c0739b181629a8bacbd9209a
plan_head_after: 6c07d08f0bf8469612ad65e229ca43d0928cae76
commits: 3
actuals:
  tokens: 11650
  tasks: 3
  commits: 3
completed: 2026-12-23
---

# Quick task 261223-n5s: bridge busy refusals in the download queue (95.3 WR-02)

A queued Steam update or install of a title another operation holds now leaves that operation's tile alone, aborts and
stops nothing, and tells the user another operation is running instead of reporting a failure.

## Commits

| Task | Commit | What |
|------|--------|------|
| 1 | 350fe4aa32 | A refused bridge update, end to end: port, run, notification, shell, catalogue key |
| 2 | 78ad9cdd4a | A refused bridge install: no queued/installing/done frame, no abort, Stop or dialog |
| 3 | 6c07d08f0b | Refused-uninstall notice reworded; 95.3 ledger notes updated |

## Verification

- `gamelib-downloads` and `gamelib-steambridge`: all pass at Task 1 (1873). At Task 2, 1876 pass and 1 fails
  (`two_sessions`, timing; 3/3 on rerun). Queue golden fixtures are unedited.
- `gamelib-shell` filters: 191 of 192 pass at Task 2; the one failure predates this task (see below).
  `uninstall_native`: 17/17.
- Frontend: 116/116 in the two notice suites. `codecheck`, prettier over the two `.tsx` files and the baseline,
  `i18n --fail-on-update`, `i18n-churn-guard`, `lint-translations:gamelib` (0 hard failures), clippy `-D warnings`
  on the three library crates, `cargo fmt --check` and `planning-gates` (12/12) pass.
- RED was seen before GREEN for Tasks 1 (compile failure), 2 (three new tests failing) and 3 (the reworded row).

## Deviations from Plan

None in the code. `src-tauri/crates/gamelib-app/src/uninstall/steam.rs` is unchanged: its busy-arm comment already
named no particular operation, which the plan made the condition for editing it.

## Deferred Issues

Recorded in `deferred-items.md` beside this file:

- `downloads_host::tests::a_steam_cancel_delete_answers_what_the_delete_function_answered` fails. Commit `cbe2d9d43d`
  (90.3 WR-03) mapped "install restarted" to `NothingToDelete` and left this test expecting `Refused`.
- `two_sessions::an_appid_that_is_a_prefix_of_another_never_crosses_with_it` failed once on timing.

## Not done

Not checked by a person in the running app. To check: uninstall a large Steam bridge game, and while the tile says it
is uninstalling, start its queued update from Downloads. The tile should keep saying uninstalling and the notification
should say another operation is running.

## Known limit

An uninstall that is refused still sends its own `uninstalling` and `done`.

## Self-Check: PASSED

The three commits are ancestors of HEAD, and this file and `deferred-items.md` exist.
