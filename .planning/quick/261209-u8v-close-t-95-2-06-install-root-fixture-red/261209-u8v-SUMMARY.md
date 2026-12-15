---
phase: quick-261209-u8v
plan: 01
subsystem: testing
tags: [redaction, fixtures, security, steambridge]
requires: []
provides:
  - install_root vectors redaction-gated with their own file floor
  - GOLDEN_FILE_FLOOR equal to the measured golden count (413)
  - T-95.2-06 recorded closed in 95.2-SECURITY.md
affects: [95.2-SECURITY.md]
key-files:
  modified:
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - .planning/phases/95.2-bridge-install-runs-in-rust/95.2-SECURITY.md
decisions:
  - Second scan root derived from GOLDEN_ROOT; no fixture moved, no harness export added
metrics:
  tasks: 3
  files: 2
status: complete
commits: 3
plan_head_before: a0340e3a7880a2b9fe4bc14970942e67ccb9ce51
plan_head_after: 7ff3756ba7164b098d7565011c1159ffc8d25445
actuals:
  tokens: 3000
  tasks: 3
  commits: 3
---

# Quick 261209-u8v: Close T-95.2-06 (install_root fixture redaction)

The redaction suite now scans `tests/fixtures/install_root/` as a second root with its own floor of 1, `GOLDEN_FILE_FLOOR` is back to the measured 413, and T-95.2-06 is closed in 95.2-SECURITY.md.

## Tasks

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | a6eb80da0 | `INSTALL_ROOT_FIXTURE_ROOT`, `INSTALL_ROOT_FILE_FLOOR = 1`, new `it`, header names two roots |
| 2 | fab352f8f | `GOLDEN_FILE_FLOOR` 272 to 413 with a ledger naming all ten families; stale "no file floor yet" header clause replaced |
| 3 | 7ff3756ba | T-95.2-06 Status `closed`, closure note naming `a6eb80da0`, new 38/38/0 audit row, follow-up line |

## Mutation proof (Task 1)

With the root pointed at the missing sibling `install_root_moved`, the new `it` went red:

```
steambridge install_root fixture files scanned: scanned 0, below the floor of 1; the scan is broken
Tests:       1 failed, 7 passed, 8 total
```

Restored to `install_root`: `Tests: 8 passed, 8 total`. The mutation lived only in the test file for that one run; nothing under `tests/fixtures/` was touched (`git diff a0340e3a7 -- tests/fixtures` is empty).

## Measurements (Task 2)

Re-measured golden JSON count: 413 (walk 37, originals 38, coverage 26, place 84, verdict 29, launch_exe 61, redist_pure 12, redist_run 74, bottle_remove 27, install_flow 25). Identical to plan time.

## Verification

- Redaction suite: 8 passed, 8 total. eslint clean, prettier clean, `pnpm codecheck` clean.
- All Task 3 grep gates match EXPECT (38 threat rows, `threats_open: 0`, original 37/38 row untouched). Prettier omitted for SECURITY.md (ignored path); table padding hand-matched and row widths checked equal.
- `graphify update .` run after Task 2.

## Deviations from Plan

None - plan executed exactly as written.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Commits a6eb80da0, fab352f8f and 7ff3756ba exist on `phase/95-steam-bridge-install`; both modified files present.
