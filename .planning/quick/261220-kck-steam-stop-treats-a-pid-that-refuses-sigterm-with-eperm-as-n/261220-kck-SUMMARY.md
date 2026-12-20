---
phase: quick-261220-kck
plan: 01
subsystem: steam-stop
tags: [steam, stop, eperm, golden-replay, notice]
status: complete
requirements-completed: [todo-2026-12-05-steam-stop-eperm-sigterm-counts-as-no-process]
key-files:
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ports.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json
    - src-tauri/src/downloads_steam.rs
    - src/backend/storeManagers/steam/session/launchReplies.ts
    - src/common/types/steam.ts
    - src/frontend/state/SteamRequestNotice.ts
    - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
key-decisions:
  - "Only an all-refused stop is not-permitted; a stop that termed any pid stays stopped"
  - "stop_native takes the direct host's NoticeSeq as a parameter, not a StopHost field"
actuals:
  tasks: 3
  commits: 7
plan_head_before: 1f0b13fe84
plan_head_after: ba78abce15
completed: 2026-12-20
---

# Quick 261220-kck: Steam Stop answers not-permitted on EPERM

A Stop whose every running pid refuses SIGTERM, and is still alive with its start stamp, now answers
`not-permitted` instead of `no-process`, and pushes a `stop-not-permitted` in-app notice saying the game is
still running.

## Commits

- `c9b996f662` test: expect not-permitted (RED)
- `71f35e054b` fix: not-permitted outcome, stamp re-read, TS parser
- `1cf60903a6` test: expect the notice (RED)
- `ee7c79bfb1` fix: after phase pushes the notice
- `e310923502` test: expect the renderer text (RED)
- `2f96c64745` feat: renderer kind, English copy, presence baseline
- `ba78abce15` fix: spell the notice kind once in stop.rs

## Verification

| Check | Result |
|---|---|
| `golden_stop` | 10 passed, compared 35 floor 35 |
| `gamelib-steamlaunch` crate | 235 passed, 0 failed, 20 result lines (baseline 232) |
| `gamelib-shell` crate | 1744 passed, 0 failed, 2 ignored |
| clippy 1.99.1 (steamlaunch, all targets), cargo fmt | clean |
| Backend `launchReplies` | 109 passed |
| Frontend notice suites | 97 passed |
| codecheck, scoped prettier | clean |
| eslint on the plan's TS files | 0 errors, 4 warnings (as planned) |
| lint-translations:gamelib | 24528 findings, 0 hard failures |
| i18n-churn-guard (after `pnpm i18n`) | clean |
| Recording and MANIFEST.json | untouched; deltas.json has 4 keys |

The `gamelib-shell` run was made before `ba78abce15`, which changes one log line inside `gamelib-steamlaunch`.

## Deviations from Plan

1. **[Rule 3] A caller the plan missed.** `src-tauri/src/downloads_steam.rs` (the download manager's Stop)
   also calls `stop_native`. It now passes `installed.hosts.direct.notice_seq`. Commit `ee7c79bfb1`.
   The `phase/98-shell-cutover` branch showed no diff for this file against this worktree's HEAD.
2. **[Rule 3] Presence baseline regenerated.** The English-only key made `lint-translations:gamelib` report
   48 hard failures. Following quick 261220-gsx, `meta/i18nCatalogPresenceBaseline.json` was regenerated
   (+48 known-missing pairs, 24480 to 24528); no locale file other than `en` changed. Commit `2f96c64745`.
3. **[Rule 1] Log literal.** The plan's one-occurrence gate for `stop-not-permitted` in `stop.rs` failed on
   my log line. Fixed in `ba78abce15`.

The derived "gone by the stamp re-read" test failed RED on the probe count, not the outcome as the plan
said, because its expected outcome is the recorded `no-process`.

## Left to do

- The todo stays in `.planning/todos/pending/` (the orchestrator moves it).
- No live check: the notice was not seen in a running app, and no real EPERM process was stopped.
- If a batch-mate or phase 98 also changes `meta/i18nCatalogPresenceBaseline.json`, regenerate it after the
  merge with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib` rather than hand-merging.
- The 48 locales still lack `steam.stop.notPermitted`.

## Worktree setup

`pnpm install --frozen-lockfile --ignore-scripts` was run in the worktree. Placeholder build resources
(`build/`, the sidecar binary stub) were created to compile `gamelib-shell`, then removed.

## Self-Check: PASSED

The seven commits are on `worktree-agent-abb9b6d1d95875778` and the files above are in
`git diff --name-only 1f0b13fe84 HEAD`.
