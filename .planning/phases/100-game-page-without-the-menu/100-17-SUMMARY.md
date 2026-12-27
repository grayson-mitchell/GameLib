---
phase: 100-game-page-without-the-menu
plan: 17
subsystem: ui
tags: [tauri, rfd, file-picker, install-tab, gap-closure]

requires:
  - phase: 100-game-page-without-the-menu
    provides: Location row and its row actions (plan 100-13)
provides:
  - File and folder pickers on dialog_open are parented to the main window, raised first and logged
  - Move reads "Moving…" while its folder picker or invoke is pending
affects: [100 UAT tests 6 and 20, any picker that goes through rpc_dialog_open]

actuals:
  tokens: 3489
  tasks: 2
  commits: 4
commits: 4
plan_head_before: 22eb3826906a8583a270bd3310b138cedd9c7154
plan_head_after: 498d8812034ddc9b026077db3103a3930fd32397

tech-stack:
  added: []
  patterns:
    - "Look the main window up with get_window, not get_webview_window, when a child webview may be attached"

key-files:
  created:
    - .planning/phases/100-game-page-without-the-menu/deferred-items.md
  modified:
    - src-tauri/src/dialogs.rs
    - meta/__tests__/dialogOptionForwarding.test.ts
    - src/frontend/screens/Game/GamePage/actions/useInstallLocationActions.ts
    - src/frontend/screens/Game/GamePage/components/InstallTab/LocationRow.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx

key-decisions:
  - "The picker's parent is looked up with get_window: get_webview_window answers None once the store embed is a child of the main window"
  - "Showing a hidden window for a picker also clears the hidden-by-GameLib flag, as a raise does"
  - "No timeout or watchdog on the picker; the log lines and the row's busy look make a stuck one visible"

requirements-completed: [D-10, D-11, D-12, D-13, D-18]

coverage:
  - id: D1
    description: "Folder and file pickers attach to GameLib's main window, brought back first if minimised or hidden (G-100-20)"
    verification:
      - kind: unit
        ref: "meta/__tests__/dialogOptionForwarding.test.ts#dialog_open parents the picker to the main window (G-100-20)"
        status: pass
    human_judgment: true
    rationale: "A source gate pins the code shape. No picker was opened in a running app; UAT tests 6 and 20 decide it."
  - id: D2
    description: "gamelib.log records the picker being presented and whether a path came back, naming no path"
    verification:
      - kind: unit
        ref: "meta/__tests__/dialogOptionForwarding.test.ts#gamelib.log hears when the picker is presented and how it returned"
        status: pass
    human_judgment: true
    rationale: "The log lines are pinned in source; none has been read from a live gamelib.log."
  - id: D3
    description: "Move reads Moving… and ignores clicks while its picker is pending, and is idle again after a cancel"
    verification:
      - kind: unit
        ref: "installTabRows.test.tsx#G-100-20: Move reads busy while its folder picker is open"
        status: pass
    human_judgment: false

duration: ~20min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 17: Move's folder picker attaches to the main window Summary

**`rpc_dialog_open` now parents its picker to GameLib's main window, brought back if needed and logged,
and the Location row reads "Moving…" while that picker is open.**

**Restart `pnpm tauri:dev` to pick up the shell change** before re-running UAT tests 6 and 20.

## Performance

- **Duration:** about 20 min (the start was not recorded; the base commit is from 09:13Z)
- **Completed:** 2026-12-27
- **Tasks:** 2
- **Files modified:** 5 source and test files

## Accomplishments

- The picker no longer goes to whatever window AppKit calls main or first.
- A minimised or hidden main window is brought back before the picker is presented.
- A picker that never returns now shows in `gamelib.log` ("presenting" with no "returned" or
  "cancelled") and in the row.

## Task Commits

1. **Task 1 (tracer): parent the picker** - `08517ea3d5` (test), `4d967e9e56` (fix)
2. **Task 2: Move busy while the picker is open** - `c436270ce1` (test), `498d881203` (fix)

## TDD Gate Compliance

Both RED runs were recorded as JUnit reports and classified `RED_EVIDENCE_OK` by
`check tdd-red-evidence`. Jest has no built-in JUnit reporter, so a small one outside the repo wrote the
report from the real run.

- **Task 1 RED:** 5 new tests failed, 16 passed. Semantic assessment: the target failed on its
  assertion (the handler had no parent call), with no load or setup fault.
- **Task 2 RED:** 1 failed, 59 passed. Semantic assessment: the target failed because Move's `busy` was
  false while `openDialog` was pending. The cancel case passed before and after, as it pins behaviour
  that must not change.

## Checks

| Check | Result |
| --- | --- |
| `cargo test -p gamelib-shell --bin gamelib-shell` | 2201 passed, 2 ignored |
| `cargo +1.99.1 clippy -p gamelib-shell --all-targets` | no message in `dialogs.rs` |
| `rustfmt --check` on `dialogs.rs` | clean |
| `pnpm codecheck` | clean |
| `pnpm lint` | 0 errors |
| `pnpm jest-mock-ceiling` | PASS, 582 calls in 149 files |
| `prettier --check` on the 4 TypeScript files | clean |
| Jest, `src/frontend/screens/Game` | 1004 passed |
| Jest, `Meta` project | 4674 passed, 29 skipped |

The Game screen and lint runs came before a last typing change in `installTabRows.test.tsx`; that file's
60 tests, eslint, prettier and codecheck were re-run after it.

Tracer gate: verify was automated only and green, so Task 2 started without a checkpoint.

## Decisions Made

See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The planned window lookup would have left the picker parentless**

- **Found during:** Task 1
- **Issue:** The plan named `app.get_webview_window(MAIN_WINDOW_LABEL)`. In tauri 2.11.5 that returns
  `None` while the main window holds a child webview, and the store embed stays attached (hidden) after a
  store visit. The picker would then have had no parent, which is the bug being fixed.
- **Fix:** Use `app.get_window(MAIN_WINDOW_LABEL)`. The gate requires it and rejects the webview-window
  lookup.
- **Files modified:** `src-tauri/src/dialogs.rs`, `meta/__tests__/dialogOptionForwarding.test.ts`
- **Committed in:** `08517ea3d5`, `4d967e9e56`

**2. [Rule 2 - Missing critical] Clear the hidden-by-GameLib flag when the picker shows the window**

- **Found during:** Task 1
- **Issue:** The flag means "GameLib hid the window". Left set after the window is shown again, a later
  in-app dialog could force back a window the user had since hidden.
- **Fix:** `hidden_by_gamelib().clear()` in the not-visible branch.
- **Committed in:** `4d967e9e56`

---

**Total deviations:** 2 auto-fixed (1 bug, 1 missing critical).
**Impact on plan:** Both stay inside `dialogs.rs` and its gate.

As the amendment directs, the `rpc_dialog_save` and sidecar host steps were skipped (that code is gone),
`jest-mock-ceiling` replaced `backend-di-ceilings`, and clippy ran for the shell package only. The helper
takes no `channel` argument, since it has one caller.

## Issues Encountered

- A fresh worktree could not build the shell until `pnpm download-helper-binaries` and `pnpm exec vite
  build` had produced the resources its build script requires.
- Deferred, in `deferred-items.md`: the other 14 `get_webview_window(MAIN_WINDOW_LABEL)` sites in the
  shell likely miss the main window after a store visit. Read from source, not reproduced.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

UAT tests 6 and 20 are for the operator in `/gsd-verify-work 100`, after restarting `pnpm tauri:dev`.
`STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` were not touched.

## Self-Check: PASSED

The 5 changed files, this SUMMARY and `deferred-items.md` exist; commits `08517ea3d5`, `4d967e9e56`,
`c436270ce1` and `498d881203` are ancestors of HEAD; `pnpm planning-gates` passed 12 of 12.
