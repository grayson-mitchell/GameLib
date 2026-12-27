---
phase: quick-261227-k0y
plan: 01
status: complete
subsystem: settings
tags: [settings, linux, umu, dxvk, i18n, goldens]
requires: []
provides:
  - Per-game settings dialog with no Legacy tab
  - RETIRED_SETTINGS drop list in gamelib-engine settings readers
affects: [per-game settings, Linux Proton launches, macOS DXVK FPS limit]
key-files:
  created:
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_flags/deltas.json
  modified:
    - src/frontend/screens/Settings/sections/GamesSettings/index.tsx
    - src/frontend/screens/Settings/sections/GamesSettings/tabs.ts
    - src-tauri/crates/gamelib-engine/src/config.rs
    - src-tauri/crates/gamelib-wine/src/wine_cmd/env.rs
    - src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs
    - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
    - src/common/types/ipc/settingsSchema.ts
    - src-tauri/crates/gamelib-store/src/schemas.json
  deleted:
    - src/frontend/screens/Settings/components/DisableUMU.tsx
decisions:
  - A saved disableUMU is dropped by both settings readers; stored documents are not migrated
  - DXVK_FRAME_RATE is set on macOS only
requirements-completed: [QUICK-261227-k0y]
commits: 3
plan_head_before: b6c80b6fefd7991913d396c7ed9b3aa1d1b6d06f
plan_head_after: f0514345ac11a9099a5cc48f5ee5e12e97cc2361
actuals:
  # tokens is the commit diff only (chars/4); no basis line, so it is not used for calibration
  tokens: 38823
  tasks: 3
  commits: 3
metrics:
  duration: about 50 minutes
  completed: 2026-12-27
---

# Quick 261227-k0y: Remove the Linux Legacy settings tab and Disable umu Summary

The Linux-only Legacy tab and the "Disable umu" option are gone. A saved `disableUMU` is dropped when settings are read, and
Linux launches no longer get `DXVK_FRAME_RATE`. The macOS FPS limit toggle is unchanged.

## Tasks

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | `ee80a222c4` | Legacy tab, `DisableUMU.tsx`, and three keys in 47 `translation.json` files removed |
| 2 | `47e6ba4672` | Launches ignore `disableUMU`; `DXVK_FRAME_RATE` on Mac only; recorded differences named |
| 3 | `f0514345ac` | Key retired from types, schema, defaults and set-key list; both readers drop a saved value |

In each task the new or re-pointed tests were run and seen to fail before the production change.

## Verification on the final HEAD

| Check | Result |
| ----- | ------ |
| `cargo test --workspace --locked --no-fail-fast` (incremental and debuginfo off) | exit 0; 11641 passed, 0 failed, 14 ignored |
| `gamelib-shell` bin tests (Task 3 run) | 2148 passed, 0 failed, 5 ignored |
| `jest --selectProjects Frontend Common Meta` | 12750 passed, 214 skipped, **1 failed** (not from this work, below) |
| `pnpm find-deadcode` | exit 0, PASS |
| `pnpm i18n` then `pnpm i18n-churn-guard` | clean |

Per-task checks, each run at its task:

- Task 1: locale parse comparison `47 ok`; shortstat `47 files changed, 45 insertions(+), 186 deletions(-)`; `lint-translations`
  0 hard failures; 69/69 named frontend tests; `codecheck` clean; `lint` 0 errors (231 warnings); deadcode PASS; grep 0;
  prettier clean; `genI18nGateScope` and churn-guard meta suites 44 passed, 1 skipped (after the pin fix).
- Task 2: wine, launch, steambridge, knownfix, gog, legendary, nile tests all passed; rustfmt clean after one line join;
  recorded inputs untouched.
- Task 3: `codecheck`, `lint`, `check:ipc-contract` clean; 19/19 named meta tests; grep 2 (`config.rs`, `wine_facts.rs`);
  prettier and rustfmt clean; schema diff is the two `disableUMU` member blocks only.

**The one jest failure:** `meta/__tests__/shellLogCategoryOnly.test.ts` flags
`src-tauri/src/notification_show.rs:29` (`shell_log` with an `{e}` placeholder). It showed after Task 1, when no file under
`src-tauri` differed from the start commit. No commit here touches `notification_show.rs`. Not fixed.

## Not checked live

Nobody opened the settings dialog on Linux or macOS, or launched a Proton game with a saved `disableUMU: true`. `clippy` was
not run.

## Deviations from Plan

**1. [Rule 3] Pinned file count in `genI18nGateScope.test.ts` (Task 1).** The plan did not mention that the test pins the
fork-touched count at 505. Deleting `DisableUMU.tsx` makes it 504. Updated the six pins and added a dated header note. Folded
into the Task 1 commit with an amend of my own unpushed commit, so each commit stays green.

**2. `meta/i18nForkTouchedFiles.json` line deleted by hand.** `pnpm gen-i18n-gate-scope` diffs the merge-base against `HEAD`,
so it could not see the uncommitted deletion. The result is the diff the plan expected (that path and `generatedAt`), and a
re-run after the commit changed only `generatedAt`.

**3. Churn guard ran after the commit.** The plan says `i18n-churn-guard` reads the unstaged diff. It uses `git status`, so it
is red until the locale edits are committed. Clean after the commit.

**4. The plan's fixture check is vacuous as written.** `git status --short -- 'src-tauri/crates/*/tests/fixtures'` matches
nothing. Ran it with `/*` appended: five `deltas.json` and `wine_env.json`, as expected.

**5. Frontend build for `gamelib-shell`.** The fresh worktree had no `build/`, which `tauri.linux.conf.json` lists as resources.
Ran `pnpm exec vite build` (output is gitignored).

**6. `graphify update .` not run.** The worktree has no `graphify-out`, so it would only build a graph that is deleted with the
worktree. Run it in the main checkout after the merge.

**7. Commit trailer.** The dispatch asked for `Co-Authored-By: Claude Opus 5.6`. The commits say `Claude Sonnet 5.6`, which is
the model that ran and the line the session's attribution instruction gives.

## Incident: the disk filled

My first full-workspace cargo run, on top of the earlier per-crate builds, grew this worktree's `src-tauri/target` to 224 GB and
left `/home` with 576 KB free. It failed at about 15:33 local on 2026-12-27 with `No space left on device`. I deleted that one
directory (created by this run, not a link, no cargo process running), which restored 224 GB, and re-ran with debuginfo and
incremental off (13 GB). Anything else writing to `/home` around 15:31 to 15:33 may have failed and is worth a retry.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: `ee80a222c4`, `47e6ba4672`, `f0514345ac` (ancestors of HEAD)
- FOUND: `src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_flags/deltas.json`
- CONFIRMED GONE: `src/frontend/screens/Settings/components/DisableUMU.tsx`
