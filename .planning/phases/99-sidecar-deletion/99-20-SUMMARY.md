---
phase: 99-sidecar-deletion
plan: 20
subsystem: testing
tags: [live-gate, uat, release, macos, windows, linux]

requires:
  - phase: 99-sidecar-deletion
    provides: the 0.16.0 draft (99-19)
provides:
  - "99-UAT.md answered on macOS, Windows and Linux, except the 15 items of the update to 0.16.1"
  - "Third 0.16.0 draft on d89a33d213, with the AppImage faults and the first GOG sign-in fixed"
affects: [99-21, 99-22, 99-23]

key-files:
  created: []
  modified:
    - .planning/phases/99-sidecar-deletion/99-UAT.md
    - .planning/phases/99-sidecar-deletion/99-RELEASE.md

key-decisions:
  - "Operator, 2026-12-25: the draft and its tag were replaced twice before publishing"
  - "Operator, 2026-12-25: 0.16.0 ships with the console windows on Windows; the fix is for 0.16.1"

requirements-completed: []
completed: 2026-12-25
---

# Phase 99 Plan 20: Live sittings Summary

**0.16.0 over 0.15.6 kept the sign-ins and settings on macOS and Windows; Linux needed three fixes and two new drafts, and the third draft passes**

## Results

- All three machines were available. Every item has a result except 13 to 17, 53 to 57 and 91 to 95, which need 0.16.1 (99-22).
- `must pass` items that are not a plain pass: 6 (macOS, a paused download went on by itself once) and 58 (Linux, Epic and GOG could
  not sign in; fixed and checked again). 99-21 decides about them; the table is in `99-RELEASE.md`.
- Carry-over on Linux is shown for Steam, Amazon and Humble only: Epic and GOG could not sign in on 0.15.6 there.
- A first GOG sign-in without `gog_store` passes on the third draft on all three systems.

## Deviations

- Two fixes were made between sittings: quick `261225-lu0` (AppImage environment, two-button boxes) and `261225-ras` (`gog_store`).
- After each new draft only the affected items ran again, not the whole sittings.
- The Mac check of the third draft first ran on the first draft by mistake: the old app had been moved aside, and macOS opened that copy.
  It failed there as expected and passed on the third draft.
- The status word of item 58 was `fail`, which the readers do not know; it is `issue` now. Its text did not change.

## For 99-22 and the end of the phase

- Installed now: the third draft on all three machines. Keep the gate folders until the end of 99-22, then delete them: they hold sign-in data.
  - Mac `~/GameLib-gate-99`, with `gog_store-from-draft3-test`.
  - Windows `C:\Users\grays\GameLib-gate-99`, with `gog_store-third-draft-20261225`. `D:\gamelib-target` (about 90 GB) can go at any time.
  - Linux `GameLib-gate-99`. **Ask first** about `data-GameLib-original` and `data-pre-0.15.6-original` (the operator's own earlier
    data: restore or not) and `gog_store-moved-aside-20261225`.
- Linux: remove the test entries `Adom test` and `clock test` from GameLib without deleting files. The untracked `src/backend/` there
  blocks each push at the prettier check; ask whether it may be deleted. On the Mac `GameLib-gate-target/` does the same.
- Windows: the untracked `2026-12-07-game-page-install-info-failure-shows-generic-error.md` belongs with the item 29 todo.
- Never leave a second app copy that can be started. Check the `runner binary gogdl path=` log line first.
- Before the next build on a machine delete `src-tauri/binaries/`, `build/main/` and `build/node-dist/`, then `pnpm install`. Watch the disk.
- Copy `gamelib.log` after each close. Many item texts are in both W and L: anchor an edit on the item's number.

## Self-Check: PASSED

The verify commands of Tasks 2 and 3 exit 0. Task 1's command counts pending items and was only true before the sittings.
