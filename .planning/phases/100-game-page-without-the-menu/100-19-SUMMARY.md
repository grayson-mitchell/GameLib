---
phase: 100-game-page-without-the-menu
plan: 19
subsystem: ui
tags: [rust, gamelib-shortcuts, macos-tcc, info-plist, i18n, react]

requires: []
provides:
  - a separate log line for a GameLib shortcut that could not be deleted
  - NSDesktopFolderUsageDescription in src-tauri/Info.plist
  - a macOS shortcut label that names the Desktop while Desktop shortcuts are on
affects: [100-21, UAT item 11, gamelib-shortcuts, InstallTab]

actuals:
  tokens: 4700
  tasks: 2
  commits: 4
commits: 4
plan_head_before: 22eb3826906a8583a270bd3310b138cedd9c7154
plan_head_after: 5ff4102e93973171758892fc5922677e8f70f72e

tech-stack:
  added: []
  patterns:
    - "A log line per cause: FilesOutcome.failed_delete is the proven-but-undeleted part of refused"

key-files:
  created:
    - src-tauri/Info.plist
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/remove.rs
    - src-tauri/crates/gamelib-shortcuts/tests/remove.rs
    - src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts
    - meta/__tests__/packagingConfig.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json

key-decisions:
  - "No ownership predicate was added: the Rust port already proves ownership before any delete or presence answer, whatever the setting (plan amendment)."
  - "RemoveOutcome is unchanged on the wire; failed deletes stay in refused and are told apart only in FilesOutcome and the log."
  - "The label follows the global addDesktopShortcuts setting, read once per page mount on macOS."

patterns-established:
  - "Log lines in gamelib-shortcuts stay fixed text with no path or title; the macOS variant may name the System Settings pane."

requirements-completed: [D-01, D-12, D-18]

coverage:
  - id: D1
    description: "A proven shortcut whose delete failed is logged as a failed delete (with the Privacy & Security hint on macOS), stays in refused, and answers existsAfter true"
    requirement: "D-12"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-shortcuts/tests/remove.rs#a_proven_desktop_link_that_cannot_be_deleted_is_logged_as_a_failed_delete"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-shortcuts/tests/remove.rs#a_stemless_file_that_cannot_be_deleted_is_logged_as_a_failed_delete"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-shortcuts/tests/remove.rs#a_failed_delete_and_a_foreign_item_each_get_their_own_line"
        status: pass
    human_judgment: false
  - id: D2
    description: "A user's own ~/Desktop/<title>.app is neither deleted nor counted, and nothing on disk reports nothing"
    requirement: "D-18"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-shortcuts/tests/remove.rs#a_users_own_desktop_bundle_is_kept_uncounted_and_logged_as_unproven"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-shortcuts/tests/remove.rs#nothing_on_disk_reports_and_logs_nothing"
        status: pass
    human_judgment: false
  - id: D3
    description: "The macOS switch label names the Desktop while Desktop shortcuts are on"
    requirement: "D-01"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts#the macOS shortcut label names the Desktop when Desktop shortcuts are on (G-100-11)"
        status: pass
    human_judgment: true
    rationale: "A source gate only (no jsdom): the rendered label needs the live app, UAT item 11."
  - id: D4
    description: "The bundled app's Desktop prompt says why GameLib asks"
    verification:
      - kind: unit
        ref: "meta/__tests__/packagingConfig.test.ts#carries a non-empty NSDesktopFolderUsageDescription"
        status: pass
    human_judgment: true
    rationale: "Only a bundled build shows the prompt with this text; a dev run's TCC subject is the terminal or IDE host."

duration: 12min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 19: Desktop shortcut honesty (G-100-11) Summary

**The macOS shortcut switch now names the Desktop when it manages a link there, the bundle explains the Desktop prompt, and a shortcut that will not delete is no longer logged as not GameLib's.**

## Performance

- **Duration:** about 12 min
- **Started:** 2026-12-27T09:14Z
- **Completed:** 2026-12-27T09:26Z
- **Tasks:** 2
- **Files modified:** 8

## Task Commits

1. **Task 1 (as amended): separate log line for a failed delete** - `0f000be4b0` (test), `5ff4102e93` (fix)
2. **Task 2: macOS label and Info.plist** - `7df3378e8f` (test), `6bb77ee327` (feat)

Task 2 was done first, while the cold cargo build ran.

## Accomplishments

- `shortcuts_remove` writes "could not be deleted" for GameLib's own shortcut and keeps "not provably a GameLib shortcut" for anything else. On macOS the first line points to System Settings → Privacy & Security → Files and Folders. Neither line names a path.
- The legacy stem-less failures (`old.refused`) count as failed deletes too.
- The switch reads "Applications & Desktop shortcut" while "Add desktop shortcuts automatically" is on, else "Applications shortcut".
- `src-tauri/Info.plist` adds `NSDesktopFolderUsageDescription` and nothing Tauri owns.
- The i18n baseline gained one key only (`gamepage.installTab.shortcuts.macDesktopLabel`, 48 languages).

## Existing pins confirmed (amendment step 3)

In `gamelib-shortcuts/tests/remove.rs`:

- A user's own bundle survives: `a_users_own_same_named_app_survives_and_is_refused` (Applications), and the `darwin-not-created-desktop-real-folder` golden through `every_removal_golden_replays_with_its_recorded_delta` (Desktop).
- A foreign Desktop item is kept and not counted: `a_foreign_desktop_item_beside_a_gamelib_bundle_is_kept_and_the_notice_names_only_applications`, and the same replay's "no GameLib shortcut remains" check.
- Nothing removed when nothing was there: `the_reserved_con_goldens_remove_the_typescripts_stemless_tree_for_their_own_game` pinned it at function level only. Added `nothing_on_disk_reports_and_logs_nothing` for the op and its log.
- Added `a_users_own_desktop_bundle_is_kept_uncounted_and_logged_as_unproven` so the Desktop bundle case is also pinned through the op.

## Verification

- `cargo +1.99.1 test -p gamelib-shortcuts`: all pass (the three failed-delete tests failed before the fix).
- `cargo +1.99.1 clippy -p gamelib-shortcuts --all-targets`: clean. `rustfmt --check --edition 2021` on both Rust files: clean.
- Jest (installTabSource, shortcutsToggle, packagingConfig): 93 passed. Meta lintTranslations / genI18nGateScope / hardcodedStringGate: 236 passed, 1 skipped.
- `plutil -lint`: OK. `pnpm codecheck`: exit 0. `pnpm lint`: exit 0, 0 errors. `pnpm jest-mock-ceiling`: PASS. Scoped `prettier --check`: clean.
- `graphify update .` not run: the worktree has no `graphify-out/`.

## For plan 100-21 (UAT item 11)

- **Gap-truth interpretation:** "without a macOS prompt for Desktop folder access" holds when the switch does not manage a Desktop item (setting off, no GameLib link). With Desktop shortcuts on, the switch really creates and deletes a Desktop link; macOS asks once per app identity and no code can skip that. The label then says "Desktop" and the prompt carries GameLib's reason.
- **Bundled build only:** the plist reaches the prompt in a bundled build. A dev run's TCC subject is the terminal or IDE host.

## Known limits

- With Desktop shortcuts off, a foreign real `~/Desktop/<title>.app` is still READ by the ownership proof, and reading inside `~/Desktop` can raise the macOS prompt. The same proof backs `shortcuts_exist`, so this applies when the Install tab loads, not only on toggle. GameLib's symlink is judged by lstat and readlink only.
- The label follows the setting, not the disk. A GameLib Desktop link made while the setting was on is still removed with the setting off, while the label reads "Applications shortcut".

## Deviations from Plan

Task 1 was replaced by the plan's own amendment. Within the amended plan there were no auto-fixed issues. Two tests beyond the amendment's list were added (legacy failed delete, and both lines at once).

`packagingConfig.test.ts` got two cases rather than one (the required key, and the keys Tauri owns).

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

The live re-run is UAT test 11, carried by plan 100-21.

## Self-Check: PASSED

`src-tauri/Info.plist` exists and all four task commits are ancestors of HEAD.
