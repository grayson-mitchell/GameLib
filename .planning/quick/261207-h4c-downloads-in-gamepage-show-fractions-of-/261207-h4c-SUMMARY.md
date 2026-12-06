---
phase: quick-261207-h4c
plan: 01
status: complete
subsystem: frontend/game-page
tags: [game-status, download-progress, rounding]
key-files:
  created:
    - src/frontend/screens/Game/GamePage/components/downloadProgressDisplay.ts
    - src/frontend/screens/Game/GamePage/components/__tests__/downloadProgressDisplay.test.ts
    - src/frontend/screens/Game/GamePage/components/__tests__/GameStatus.progressRounding.test.tsx
  modified:
    - src/frontend/screens/Game/GamePage/components/GameStatus.tsx
commits: 3
plan_head_before: d147c8c921c3b25da10d7c8b2d56ae5318014188
plan_head_after: f84988cba77728bc34d6900a8049f3dce129d963
actuals:
  tokens: 6000
  tasks: 2
  commits: 3
---

# Quick 261207-h4c: whole-number download progress on the game page

The game-page status line now shows whole-number percent and MB/MiB amounts ("Installing 42% [123MB]" instead of "Installing 42.57% [123.45MB]"). The rounding happens on the render side only, in `GameStatus.tsx` `getInstallLabel()`, through the pure helpers `formatProgressPercent` and `formatProgressBytes`. No backend producer changed.

Wired into the install/update line, the repairing line and the update-verifying line.

## Discretion choices

- **Floor, not round**, for both values. The percent never reads a whole number it has not reached, and the amount never overstates what is on disk.
- **GB/GiB-and-up exemption.** Only `B`, `kB`/`KB`/`KiB`, `MB`/`MiB` lose decimals. GB/GiB/TB/TiB/PB/PiB amounts and any string that is not number+unit (`""`, `"0"`, `"garbage"`) are returned unchanged. Flooring "1.97 GiB" would freeze the visible number for a whole GiB of download.
- The `is.moving` branch (already `toFixed(0)`) was left alone.

## Deviations from Plan

**1. [Rule 1 - Bug] noUncheckedIndexedAccess on regex captures**
- **Found during:** final `pnpm codecheck`
- **Issue:** destructured capture groups are `string | undefined`; `Set.has(unit)` failed typecheck.
- **Fix:** default values on the destructure.
- **Commit:** f84988cba

The plan's two tasks were committed as the tracer commit (12b7a3a94: helpers, install line, two render cases) and the second task (074bd2aed: repairing and verifying lines, three more render cases).

## Verification

- 5 GameStatus/helper test files: 23 passed.
- Raw-interpolation grep gates (`${percent}%`, `[${bytes}]`, `: ${percent} [`): 0, 0, 0.
- eslint on the four paths: 0 errors, 1 pre-existing `require-await` warning (GameStatus.tsx ~269).
- prettier --check clean on all four paths; `pnpm codecheck` exits 0.
- `graphify update .` ran; no tracked output.

## Known Stubs

None.

## Self-Check: PASSED

All four files exist; commits 12b7a3a94, 074bd2aed, f84988cba are in HEAD.
