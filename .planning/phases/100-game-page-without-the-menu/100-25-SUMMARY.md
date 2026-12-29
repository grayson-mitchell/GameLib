---
phase: 100-game-page-without-the-menu
plan: 25
subsystem: ui
tags: [steam, optional-content, dlc, install-tab, gating, react]

requires:
  - phase: 100-22
    provides: only the edit order of installTabRows.test.tsx and gamelib.json
provides:
  - gate id `optInDlc`; the Optional content switches and their Retry follow the Install tab's gating
  - per-DLC failure map with an unconfirmed state that keeps the wanted state in every update
  - 10-second re-read for a queued change that never shows as busy
  - todo for the shell guard Phase 101 needs
affects: [phase-101-steam-verify-and-move-install]

actuals:
  tokens: 9900
  tasks: 3
  commits: 3
plan_head_before: 4bf0109336b52de3cd8c32af00253f6a385d7b3a
plan_head_after: 925e2a7d9823816378c35bcc5437d7cec436530c

tech-stack:
  added: []
  patterns:
    - "A read that answers nothing keeps the last answer on screen and records the change as unconfirmed; writes built from that answer use the wanted state for it"

key-files:
  created:
    - .planning/todos/pending/2026-12-28-refuse-an-optional-content-update-while-a-bridge-game-moves.md
  modified:
    - src/frontend/screens/Game/GamePage/actions/installActionGates.ts
    - src/frontend/screens/Game/GamePage/actions/__tests__/installActionGates.test.ts
    - src/frontend/screens/Game/GamePage/components/InstallTab/OptInDlcRows.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/index.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json

key-decisions:
  - "Optional content switches are gated although D-11 lists switch rows as live: they queue an update that writes the install folder"
  - "An unchecked DLC keeps its message, and its wanted state goes into every update, until a read answers"
  - "IN-12 left alone: the set of DLCs still comes from the last read, not from a fresh read before each dispatch"

requirements-completed: [D-10, D-11, D-12, D-18]

coverage:
  - id: D1
    description: "Optional content switches and Retry are greyed with a reason while anything else has the install, and queue nothing"
    requirement: "D-11"
    verification:
      - kind: unit
        ref: "installActionGates.test.ts#optInDlc (WR-09); installTabRows.test.tsx#WR-09: the rows wait for whatever else has the install"
        status: pass
    human_judgment: false
  - id: D2
    description: "A change that cannot be checked keeps the group, reports in the row, and cannot delete that DLC through another change"
    requirement: "D-12"
    verification:
      - kind: unit
        ref: "installTabRows.test.tsx#WR-10: a change that cannot be checked"
        status: pass
    human_judgment: false
  - id: D3
    description: "No row stays busy for ever: a throwing log call or a never-seen busy status still settles"
    verification:
      - kind: unit
        ref: "installTabRows.test.tsx#WR-11: no row stays busy for ever"
        status: pass
    human_judgment: false

duration: 15min
completed: 2026-12-29
status: complete
---

# Phase 100 Plan 25: Optional content gating and unchecked changes Summary

**The Optional content DLC switches now wait for whatever else has the install, and a change GameLib cannot check keeps the list, says so
per DLC, and cannot get that DLC deleted by a later change.**

## Performance

- **Duration:** 15min
- **Tasks:** 3 of 3
- **Files:** 8

## Accomplishments

- WR-09: gate `optInDlc` greys every switch and Retry during move, verify, uninstall, sync, launch, update, queue and play, with the
  reason the other rows give. `change` returns early too.
- WR-10: a re-read that answers nothing, or rejects, no longer replaces the last answer. The row reads "Couldn't check whether {name}
  changed. Details are in the log." and its Retry only reads again. Failures are kept per DLC.
- WR-11: all logging goes through `reportRowActionFailure`, and a queued change never seen busy is re-read after 10 seconds.
- IN-13: tests for the above.
- Todo filed for the shell's missing move guard, blocked on Phase 101.

## Task Commits

1. **Task 1: one `optInDlc` gate for the rows and their Retry** - `b78864f3f4` (fix)
2. **Task 2: unchecked changes, logging, 10-second re-read, catalog** - `28fb4e2793` (fix)
3. **Task 3: todo for the shell's move guard** - `925e2a7d98` (docs)

Tasks 1 and 2 are TDD tasks committed once each: the failing run is recorded below, not as its own commit.

## Failing runs before the fix

| Task | Before | After |
|------|--------|-------|
| 1 (gate and rows) | 22 failed, 136 passed | 186 passed |
| 2 (unchecked, throwing log, never busy) | 14 failed, 119 passed | 133 passed (rows file alone), then 135 with the two late-answer cases |

In Task 2 one new case passed before the fix, as it had to: "does not start the 10 seconds while the dispatch is in flight", because no
timer existed. In Task 1 the busy-row and Steam-managed cases passed too; they pin behaviour that must not change.

## Checks

| Check | Result |
|-------|--------|
| Frontend `screens/Game` | 67 suites, 1162 tests passed |
| Meta `lintTranslations\|genI18nGateScope\|hardcodedStringGate` | pass: 58 (1 skipped) in the first two suites, 178 in `hardcodedStringGate` after deviation 2 |
| `pnpm codecheck` | pass |
| `pnpm lint` | 0 errors |
| `pnpm find-deadcode` | pass |
| `pnpm jest-mock-ceiling` | pass (582 calls in 149 files) |
| `pnpm planning-gates` | 12/12 |
| English catalog has `gamepage.installTab.optInDlc.unconfirmed` | yes |
| `npx prettier --check` on the written paths | pass (`gamelib.json` and `.planning/` are prettier-ignored) |

Acceptance counts, compared with the worktree base 4bf0109336 (they match the plan's HEAD values): `optInDlc` in the gates file 0 to 3,
`gates.optInDlc` in the rows 0 to 2, `logError` in the rows 4 to 0, `reportRowActionFailure` in the rows 0 to 5.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A late answer from an earlier dispatch could act on a later change**
- **Found during:** Task 2
- **Issue:** The plan sets a marker on `pending` when the dispatch resolves. A dispatch can resolve or reject after its change is already
  settled and another one is pending. It would then start the 10 seconds for a dispatch still in flight, or clear the other row's busy state.
- **Fix:** `pending` also carries a per-dispatch token; `then` and `catch` act on `pending` only when the token matches.
- **Files modified:** OptInDlcRows.tsx
- **Test:** two cases under "a dispatch that answers after its change has settled"; both fail when the token checks are removed
- **Commit:** `28fb4e2793`

**2. [Rule 3 - Blocking] The plan's action name failed the hard-coded-string gate**
- **Found during:** Task 2
- **Issue:** `action: 'optional content change'` is an object property with spaces, so `hardcodedStringGate` reads it as untranslated UI copy.
- **Fix:** the action is `changeOptInDlc`, the camelCase shape every other row action uses. The error still names the DLC. The gate's
  other way out, an `i18n-gate-exempt` comment, would have exempted the whole component.
- **Files modified:** OptInDlcRows.tsx
- **Commit:** `28fb4e2793`

Choices the plan left open: the read effect also depends on `failed`, so the judgement is made against the current map; a failure already
known is not logged again on each later read.

## Limits

- Not run in the app. Everything above is from unit tests under the hook harness (no jsdom).
- The 10-second re-read assumes a queued update shows a status within that time. If one shows later, the row reads "Couldn't change" first.
- While a Retry only re-reads, the row shows its usual "Adding…" or "Removing…" label.
- An unconfirmed state lives in the component. Leaving the page drops it, and the next visit reads what is installed afresh.
- IN-12 is unchanged: the set of DLCs comes from the last read.

## Issues Encountered

None.

## User Setup Required

None.

## Self-Check

PASSED: the three task commits are ancestors of HEAD, and the new todo and changed files exist.
