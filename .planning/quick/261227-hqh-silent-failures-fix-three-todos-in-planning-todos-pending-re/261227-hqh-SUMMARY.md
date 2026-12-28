---
phase: quick-261227-hqh
plan: 01
subsystem: verify, wine-manager, game-page
tags: [silent-failures, notices, verify, wine, install-info, i18n]
status: complete
requires: []
provides:
  - VerifyResult answer from the repair channel
  - WineInstallResult answer (with the failed step) from installWineVersion
  - ActionOutcomeNotice, a slot of the existing NoticeStack
affects: [ipc-contract, gamelib-catalog, notice-stack, game-page]
key-files:
  created:
    - src/frontend/state/ActionOutcomeNotice.ts
    - src/frontend/components/UI/ActionOutcomeNotice/index.tsx
    - src/frontend/components/UI/ActionOutcomeNotice/index.scss
    - src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx
    - src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx
  modified:
    - src-tauri/crates/gamelib-app/src/repair.rs
    - src-tauri/src/game_control_native.rs
    - src-tauri/crates/gamelib-wine/src/manager/install.rs
    - src-tauri/src/wine_dispatch.rs
    - src/frontend/screens/Game/GamePage/index.tsx
    - src/frontend/screens/Game/ModifyInstallModal/index.tsx
    - src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx
    - src/frontend/screens/WineManager/components/WineItem/index.tsx
key-decisions:
  - Verify says verified, repaired or finished only when the store helper's output shows the check ran to its end
  - A failed install-details read is its own state on the game page, not the page error
  - The outcome notice takes its icon tone through --notice-icon-color, with the accent as the default
requirements-completed: [QUICK-261227-hqh]
commits: 5
plan_head_before: 8c580122bb4190105f7da729c636f10ddc669806
plan_head_after: 4dae7a8af8df93a67c5bf6d3dad3b07ca3ea6e81
completed: 2026-12-27
duration: not recorded
---

# Quick 261227-hqh: Silent failures Summary

GameLib now says how a Verify ended, announces a failed Wine or Proton install with a cause-specific reason, and
keeps the game page usable when a store's install details cannot be read.

## Commits

| Commit | What |
| ------ | ---- |
| 3d87104ccf | The repair channel answers how a Verify ended (Task 1, part 1) |
| 4cdba7c8e5 | The app shows that outcome as a notice or in the Version row (Task 1, part 2) |
| cb9c355e59 | A failed Wine or Proton install is announced, with the failed step (Task 2) |
| 79145728da | The game page survives a failed install-details read (Task 3) |
| 4dae7a8af8 | The notice theme gate pins the icon's new accent-default form |

## Stays open, and what was not fixed

- **The game-page todo stays open.** Task 3 fixes the page, but why gogdl printed nothing right after Play is not known.
  It needs `gamelib.log` from the Windows machine around the launch. A non-zero exit already logs "Error running
  command", so an excerpt without that line points at gogdl exiting 0 with no output.
- **An Epic Verify checks the game itself, not its installed DLC.** That is how `legendary repair` works and was so
  before this plan. A DLC is its own legendary app, so checking it needs a repair run of its own.
- A full disk during an install or update still ends as a success (legendary `Writing for ... failed!`, gogdl
  `Task writer failed`, nile `Not enough space available`, all exit 0). Needs its own todo.
- Check on the Windows machine whether Task 3 closes `2026-12-07-game-page-install-info-failure-shows-generic-error.md`,
  which is not in this checkout.
- A Steam Verify refused because the game is busy reads as "Verify failed", with the reason in the log.
- An Epic repair with more than 512 KB of helper output ends as "without saying how it went". nile neither counts
  repairs nor reports a file it could not download, so an Amazon "Finished Repairing" proves the check, not the repair.

## Deviations from Plan

1. **[Rule 3] `NoticeStack/index.scss` changed, not in the plan's file list.** The shared icon reads
   `var(--notice-icon-color, var(--accent))`, so the outcome notice can colour it by tone without restyling a shared part.
2. **[Rule 1] That change broke `launchNoticeThemeTokens.test.ts`**, which pinned `var(--accent)`. The per-task runs did
   not include it; the full Frontend run found it. Its assertion now pins the new form (4dae7a8af8).
3. Repair output is split on both newline and carriage return, where the plan said to trim a trailing return.
4. Amazon's "Download complete" must start the message after the INFO marker, which is stricter than the plan's "with".
5. The golden repair replay also derives `busy` from a recorded ":already-running" rejection.
6. Removing a Wine version also clears the row's "Installation Failed" mark.
7. A temporary commit was made so `gen-i18n-gate-scope` (which reads committed files only) saw the new files, then undone
   with `git reset --soft HEAD~1`. It is not in history.
8. In the game page tests, the settings-error case checks "at most one log line per settings read", not an exact count,
   because `useSettingsContext` reads the settings too.
9. The first two commits carry `Co-Authored-By: Claude Opus 5.6`; the last three carry `Claude Sonnet 5.6`, after the
   session's attribution notice changed. History was not rewritten.

Line numbers had moved since planning; nothing in the current code contradicted the plan. `ipc_contract.rs` is listed
in the plan but its generated content did not change.

## Verification

Tests for each task were run and seen to fail before the implementation.

| Check | Result |
| ----- | ------ |
| `cargo test -p gamelib-app -p gamelib-wine --features gamelib-wine/testing` | exit 0 |
| `cargo test -p gamelib-shell --bin gamelib-shell` | 2200 passed, 0 failed, 2 ignored |
| `cargo clippy --all-targets -- -D warnings` (app, wine, shell), `cargo fmt --all -- --check` | exit 0 |
| `jest --selectProjects Frontend` (whole) | first run 7466 passed, 1 failed (deviation 2); that file and the stylesheet gate then 44/44 |
| `jest --selectProjects Meta Common Preload Relay` | 5957 passed, 7 failed, 29 skipped; see below |
| `jest ... meta/__tests__/shimAbiGate.test.ts` alone | 7 passed |
| `check:ipc-contract`, `codecheck`, `lint:src`, `i18n-churn-guard`, `planning-gates` (12/12) | exit 0 |
| `lint-translations:gamelib` | 27648 findings, 0 hard failures (baseline regenerated) |

The 7 failures were all in `shimAbiGate.test.ts` (`spawn Unknown system error -88`), on the run during which this fresh
worktree first downloaded the gate's pinned zig into `.build-tools/`. The suite passed 7/7 alone afterwards. It was not
run on the base commit; no bridge or shim file is changed here.

`graphify update .` ran and left no tracked changes.

## Not run

The app was not launched, no real Verify ran and no real Wine version was installed. All live checks are owed.

## Owed live checks (operator)

Windows:

1. Play a GOG game (Balrum) and open its page while it runs. The page stays. Reopening it offline is not the same case.
2. Epic: Verify an intact game, then a damaged one. "All files verified", then the repaired count, also after leaving
   the page.
3. GOG: Verify with a damaged file. Amazon: Verify says "Finished Repairing"; with less free space than the game's size
   it must say Verify failed.
4. Epic: Verify one game while another Epic game downloads. The notice says another task is still running.

macOS:

5. Epic Verify, and Verify of a Steam game over the bridge and of a native Steam game.
6. The notice is visible with a store page open, frameless window on and off.
7. Verify while offline says so.

Linux:

8. Install a Proton version whose download is cut off or cannot be unpacked. The notice names version and reason; the
   row reads "Installation Failed" with Install. With a full disk the text names the disk, not the connection.
9. Steam Deck game mode, if at hand: the Verify notice shows.

## Known Stubs

None.

## Self-Check: PASSED

The five created source and test files exist, and the five commits are ancestors of HEAD (checked after writing).
