---
phase: 100-game-page-without-the-menu
plan: 18
subsystem: ui
tags: [react, zustand, cloud-saves, i18n, gog, legendary]

requires:
  - phase: 100-game-page-without-the-menu
    provides: 100-05 Cloud saves fact row, 100-19 IntegrationRows shortcut label
provides:
  - resolveCloudSavePaths and useCloudSavePaths().ensure(), a click-driven saves-folder lookup
  - Sync now, Open saves folder and Auto-sync usable on a game whose folder was never worked out
  - an inline "couldn't find this game's saves folder" failure with Retry
affects: [UAT test 8, Install tab Cloud saves row, Auto-sync saves switch]

actuals:
  tokens: 6819
  tasks: 2
  commits: 4
commits: 4
plan_head_before: 727788aacde91a0d6b90b3cb5e76d8772688deec
plan_head_after: 77873ccd18a61a8b6d6f6c7f61768cae2a75d65d

tech-stack:
  added: []
  patterns:
    - "A flag two sibling rows must agree on lives in a small store beside the pure helpers (registerStoreForReset for tests)"
    - "A click-driven lookup is shared while in flight, keyed by appName"

key-files:
  created: []
  modified:
    - src/frontend/screens/Game/GamePage/actions/cloudSync.ts
    - src/frontend/screens/Game/GamePage/actions/__tests__/cloudSync.test.ts
    - src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json

key-decisions:
  - "The 'lookup found nothing' flag is a store, not component state, so one lookup disables all three controls as the plan's must-have requires."
  - "The Auto-sync row shows the red failure only for its own lookup, so its Retry never turns Auto-sync on for someone who only asked to open the folder."
  - "One saves-folder lookup per game at a time."

patterns-established:
  - "The saves folder is looked up from a click only, never from an effect."

requirements-completed: [D-03, D-12, D-18, D-21]

coverage:
  - id: D1
    description: "The resolver returns a saved folder, else looks the default up (GOG, Legendary), and answers null when there is none"
    requirement: "D-03"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/actions/__tests__/cloudSync.test.ts#resolveCloudSavePaths"
        status: pass
    human_judgment: false
  - id: D2
    description: "Open saves folder, Sync now and Auto-sync are enabled with no saved folder, and look it up, save it and act on click"
    requirement: "D-03"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#Cloud saves (G-100-8)"
        status: pass
    human_judgment: true
    rationale: "The real lookup (gogdl, legendary) and the live Balrum case are UAT test 8, left to the operator."
  - id: D3
    description: "No folder found: the three controls disable with the needsFolder reason, the row shows the failure with Retry, and Auto-sync snaps back off"
    requirement: "D-12"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#Cloud saves (G-100-8)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Force upload asks for confirmation before any lookup or sync (T-100-14)"
    requirement: "D-21"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#asks before a forced upload, and only then looks up and syncs (T-100-14)"
        status: pass
    human_judgment: false

duration: 15min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 18: Cloud saves without opening the settings dialog first Summary

**Sync now, Open saves folder and Auto-sync now work out a game's saves folder on click and save it, and disable only after a lookup finds nothing (G-100-8).**

## Performance

- **Duration:** 15 min
- **Started:** 2026-12-27T09:55:57Z
- **Completed:** 2026-12-27T10:11:24Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- `resolveCloudSavePaths` and `useCloudSavePaths().ensure()` in `cloudSync.ts`. A found folder is saved through the same per-game settings the settings dialog writes.
- `cloudSavesPathMissing` now needs a failed lookup, so a folder nobody has worked out disables nothing.
- A sync never runs with an empty folder list. When none is found the row shows fixed red text with Retry, which repeats what was asked.
- Auto-sync moves at once, reads "Finding saves folder…", and snaps back off when nothing is found.

## Task Commits

1. **Task 1: Open saves folder resolves, saves and opens** - `e70bf69764` (test), `41b815f600` (feat)
2. **Task 2: Sync now, Auto-sync and the no-folder failure** - `54b50002bd` (test), `77873ccd18` (feat)

The tracer check was re-run after Task 1 and passed (112 tests) before Task 2 started.

Both RED runs failed for the planned reasons (12 tests, then 8), judged by reading the jest output. They were not run through `gsd-tools check tdd-red-evidence`.

## Verification

| Check | Result |
| --- | --- |
| installTabRows, installTabSource, cloudSync, shortcutsToggle | 142 passed |
| Meta: lintTranslations, genI18nGateScope, hardcodedStringGate | 236 passed, 1 skipped |
| Frontend `screens/Game` (includes uninstallCancelKeepsSteamShortcut) | 66 suites, 1032 passed |
| `pnpm codecheck` | exit 0 |
| `pnpm lint` | 0 errors, both ceilings PASS |
| `pnpm find-deadcode` | PASS |
| `pnpm jest-mock-ceiling` (replaces `backend-di-ceilings`, per the amendment) | PASS |
| New catalog keys present | yes |
| `prettier --check` on the written files | clean (`gamelib.json` is prettier-ignored) |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The "found nothing" flag is shared between the two rows**
- **Found during:** Task 1
- **Issue:** The action text holds the flag in `useState`. CloudSavesSync and IntegrationRows each call the hook, so a lookup from one row would not disable the other, against the must-have "the three controls disable".
- **Fix:** A small store in `cloudSync.ts`, keyed by appName and registered for test reset. The Auto-sync row shows its failure only when its own lookup found nothing (the action text said whenever `paths.missing && !autoSyncBusy`).
- **Commits:** `41b815f600`, `77873ccd18`

**2. [Rule 3 - Blocking] IntegrationRows changed in Task 1**
- **Found during:** Task 1
- **Issue:** It is the other caller of `cloudSavesPathMissing`, so Task 1's `pnpm codecheck` failed without it.
- **Fix:** It reads `paths.missing` from the hook. The toggle behaviour waited for Task 2.
- **Commit:** `41b815f600`

**3. [Rule 2 - Missing critical] One lookup per game at a time**
- **Found during:** Task 2
- **Issue:** Repeated clicks on Open saves folder would start parallel Legendary lookups, each able to run legendary and verify the Wine prefix.
- **Fix:** `ensure()` joins a lookup already in flight.
- **Commit:** `77873ccd18`

**4. [Rule 2 - Missing critical] Retry cannot start a second or gated sync**
- **Found during:** Task 2
- **Issue:** The no-folder failure stays true while a retried lookup runs, and a sync Retry ignored the Sync now gate (D-11).
- **Fix:** The failure is hidden while the row is busy, and a sync Retry is inert when Sync now is gated.
- **Commit:** `77873ccd18`

---

**Total deviations:** 4 auto-fixed (1 bug, 1 blocking, 2 missing critical).
**Impact on plan:** No new files and no extra strings. The only design change is where the flag lives.

## Known Limits

- Open saves folder shows no busy label while the lookup runs, which can take a while for Legendary. Repeat clicks join the same lookup.
- The "found nothing" flag lasts for the app session. It clears on a successful Retry, and stops mattering once a folder is set in the settings dialog.
- Auto-sync writes `true` before the lookup answers, as planned. A launch during the lookup finds no saved folder yet.
- Auto-sync that was already on for a game with no saved folder shows disabled and on after a failed lookup, until Retry or the settings dialog.

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

- UAT test 8's live re-run (Balrum) is left to the operator.
- `graphify update` was not run: `graphify-out/` does not exist in this worktree.
- STATE.md and ROADMAP.md were not touched.

## Self-Check: PASSED

All seven modified files exist, and commits `e70bf69764`, `41b815f600`, `54b50002bd` and `77873ccd18` are ancestors of HEAD.
