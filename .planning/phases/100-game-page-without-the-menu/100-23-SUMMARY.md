---
phase: 100-game-page-without-the-menu
plan: 23
subsystem: ui
tags: [steam-shortcuts, ipc-contract, rust, react, tauri]

requires:
  - phase: 100-game-page-without-the-menu
    provides: the Show in Steam switch row and useSteamShortcut (100-21 and earlier)
provides:
  - steam_remove answers whether the game is gone from every Steam user's list
  - removeFromSteam is Promise<boolean>; a false answer fails the row with Retry
  - a second entry with the game's title counts as still in Steam
affects: [game-page, install-tab, steam-shortcuts, uninstall]

actuals:
  tokens: 6822
  tasks: 2
  commits: 2
plan_head_before: e2bd47f6c62553fc954f830f506c909db3262259
plan_head_after: ac04e06cb8a6b5c82af3412749e65bc07ccb1fd2

tech-stack:
  added: []
  patterns:
    - A write op the renderer shows as state answers whether the state holds, not only raises a notification

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs
    - src-tauri/crates/gamelib-shortcuts/src/lib.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_steam.rs
    - src-tauri/src/shortcuts_native.rs
    - src-tauri/src/shortcuts_dispatch.rs
    - src-tauri/src/sideload_dispatch.rs
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/uninstallCancelKeepsSteamShortcut.test.tsx

key-decisions:
  - "removeFromSteam answers a boolean; false exactly where the 'could not be removed' notice is raised (and with no shortcuts.vdf seam)"
  - "After a written removal, another entry with the game's title counts as refused, so the answer, the notice and isAddedToSteam agree"
  - "Uninstalls ignore the answer: the game's files are already gone, so there is no row to retry from"

patterns-established:
  - "Golden replays keep the recorded TypeScript reply untouched and assert the new answer in test code beside it"

requirements-completed: [D-12, D-18, D-24]

coverage:
  - id: D1
    description: "Turning Show in Steam off when Steam keeps the entry puts the switch back on, with red text and Retry that works"
    requirement: D-18
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/uninstallCancelKeepsSteamShortcut.test.tsx#puts the switch back on, says so with Retry, and Retry removes it"
        status: pass
      - kind: integration
        ref: "src-tauri/src/shortcuts_native.rs#a_removal_steam_kept_answers_false_and_leaves_the_file_as_it_was"
        status: pass
    human_judgment: false
  - id: D2
    description: "The answer and the notification never disagree, over every removal golden and the outcome table"
    requirement: D-24
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-shortcuts/tests/golden_steam.rs#every_remove_from_steam_golden_replays"
        status: pass
      - kind: integration
        ref: "src-tauri/crates/gamelib-shortcuts/tests/golden_steam.rs#a_removal_answers_whether_the_game_is_gone_from_steam"
        status: pass
    human_judgment: false
  - id: D3
    description: "A second same-titled entry counts as still in Steam and is left alone"
    requirement: D-24
    verification:
      - kind: integration
        ref: "src-tauri/src/shortcuts_native.rs#a_second_entry_with_the_title_counts_as_still_in_steam_and_is_left_alone"
        status: pass
      - kind: integration
        ref: "src-tauri/src/shortcuts_native.rs#two_entries_gamelib_wrote_go_one_removal_at_a_time"
        status: pass
    human_judgment: false
  - id: D4
    description: "An uninstall still finishes when its Steam entry could not be removed"
    requirement: D-12
    verification:
      - kind: unit
        ref: "src-tauri/src/sideload_dispatch.rs#sideload_dispatch_a_steam_shortcut_steam_kept_does_not_fail_the_uninstall"
        status: pass
    human_judgment: false

duration: 12min
completed: 2026-12-29
status: complete
---

# Phase 100 Plan 23: Show in Steam removal answers whether the game left Steam Summary

**`removeFromSteam` now answers a boolean from the crate to the switch, so a removal Steam kept puts Show in Steam back on with red text and Retry (WR-15).**

## Performance

- **Duration:** about 12 min
- **Started:** 2026-12-29T03:28:01Z
- **Completed:** 2026-12-29T03:40Z
- **Tasks:** 2
- **Files modified:** 11

## Accomplishments

- `steam_remove` answers true when the entry was removed or there was none, false where the "could not be removed" notice is raised.
- The channel is `Promise<boolean>` (manifest, snapshot, type); `ipc_contract.rs` did not change.
- The hook treats false like a failed add: the switch stays on, the row fails with Retry, `removeFromSteam answered false` is logged.
- A second entry titled like the game makes the answer false; only GameLib's own entry is touched.

## Task Commits

1. **Task 1 (tracer): a removal Steam kept is a failure in the row** - `9e5bdbaa5c` (fix)
2. **Task 2: the answer matches the notice in every outcome** - `ac04e06cb8` (fix)

Each task is one commit holding its tests and fix; the failing runs are recorded below.

## Failing runs before the fixes

**Task 1, hook (jest):** `WR-15: a removal Steam kept is a failure in the row > puts the switch back on, says so with Retry, and Retry removes it` failed with `Unable to find role="alert"`. Tests: 1 failed, 10 passed.

**Task 1, shell (cargo test -p gamelib-shell shortcuts):** 35 passed, 4 failed.

- `a_removal_steam_kept_answers_false_and_leaves_the_file_as_it_was`: left `Ok(Null)`, right `Ok(Bool(false))`
- `a_removal_of_gamelibs_own_entry_answers_true`: left `Ok(Null)`, right `Ok(Bool(true))`
- `add_to_steam_writes_and_remove_takes_out_a_real_shortcuts_file`: left `Ok(Null)`, right `Ok(Bool(true))`
- `every_remove_from_steam_golden_replays`: left `Ok(Null)`, right `Ok(Bool(false))`

**Task 2, two-entry cases, before step 2:** 60 passed, 2 failed.

- `a_second_entry_with_the_title_counts_as_still_in_steam_and_is_left_alone`: left `Ok(Bool(true))`, right `Ok(Bool(false))`
- `two_entries_gamelib_wrote_go_one_removal_at_a_time`: left `Ok(Bool(true))`, right `Ok(Bool(false))`

The outcome table and the sideload case passed on first run: they pin Task 1's rule and existing behaviour.

## Verification

| Check | Result |
|-------|--------|
| `cargo test -p gamelib-shortcuts` | pass |
| `cargo test -p gamelib-shell` (whole crate) | 2237 passed, 0 failed, 2 ignored |
| `cargo test -p gamelib-app -p gamelib-sideload` | pass, no failing result line |
| `cargo fmt -p gamelib-shortcuts -p gamelib-shell -- --check` | clean |
| `pnpm check:ipc-contract` | up to date |
| hook jest file | 11 passed |
| Meta `genIpcContract|nativeChannelOwnership|ipcDomainCensus` | 45 passed |
| `pnpm codecheck` | exit 0 |
| `prettier --check` on the four prettier-visible files | pass |
| fixture diff against `e2bd47f6c6` | empty |

The tracer gate re-ran Task 1's checks after its commit; all passed.

## Uninstalls ignore the answer

`uninstall_native.rs` `ProdShell::shortcut_op` and the sideload port both map any `Ok` to `()`, and neither was changed. The game's files are already gone by then, so there is nothing to retry from a row that no longer exists; the notification is the only sign, as before.

## Decisions Made

None beyond the plan.

## Deviations from Plan

None in the code. Two setup differences:

- The fixture check compared against `e2bd47f6c6`, not the plan's `ee79a3f37e`, as the dispatch directed.
- Building `gamelib-shell` needed the bundle resources, so `pnpm download-helper-binaries` and `pnpm exec vite build` ran first. Their output is ignored by git.

## Issues Encountered

- **Pre-existing, not fixed:** `steam_remove` collects the read, corruption and write messages in `errors` but only checks whether the list is empty; the messages are never logged. The log gets the fixed note "the game could not be removed from all Steam users" (and a note for an entry left in place), while the row says "Details are in the log". Worth a todo.
- One compound shell command of the tracer re-run was denied by Claude Code's built-in safety check (it could not parse the `((` opening). It removed nothing; the same checks were run as plain separate commands.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

WR-15 is closed in tests. Not checked live: the app was not started.

---
*Phase: 100-game-page-without-the-menu*
*Completed: 2026-12-29*

## Self-Check: PASSED

All eleven listed files are in the plan's diff, and `9e5bdbaa5c` and `ac04e06cb8` are ancestors of HEAD.
