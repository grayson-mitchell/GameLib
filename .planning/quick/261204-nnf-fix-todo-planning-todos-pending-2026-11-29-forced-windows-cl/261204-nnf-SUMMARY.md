---
phase: quick-261204-nnf
plan: 01
subsystem: steam-library
status: complete
tags: [gamelib-steamlib, golden, poll-sink, forced-windows, push]
requires: []
provides:
  - "Owner::push_held (re-push the entry as held)"
  - "clear_forced_windows answers whether it wrote"
  - "golden poll_events PUSH_DELTAS"
affects:
  - src-tauri/crates/gamelib-steamlib (poll sink, uninstall observe op)
tech-stack:
  added: []
  patterns: ["named golden delta recorded RED before the fix (D-20)", "scratch-copy mutations"]
key-files:
  created:
    - .planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/sink.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
    - .planning/todos/completed/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md (moved from pending/)
decisions:
  - "The forced-Windows flag is not mirrored into the library entry, so a clear pushes the entry as held and persists nothing"
  - "The poll sink pushes after every clear that wrote; the observe op pushes only on its deferral return"
metrics:
  duration: ~45 min
  completed: 2026-12-04
actuals:
  tokens: 8900
  tasks: 3
  commits: 5
plan_head_before: 9035220f8b6271cd04638caa75d1cff10f2d6908
plan_head_after: 30ae457ddfeca16e4e3d9722911a005117e39fae
---

# Quick 261204-nnf: forced-Windows clear pushes the library entry as held

Once a forced-Windows clear has written, the poll sink now re-pushes the library entry exactly as held. The
`steamlib_uninstall_observe` op does the same when its survivor probe defers. A deferring tick therefore no longer
leaves the renderer waiting for a later tick or a Refresh, and the entry, `rev`, mirror and `steam_library` are
untouched.

## Baseline (HEAD 9035220f8, the user's `boot_bounds.rs` edit in the tree)

- `cargo test -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_write_sites --test dispatch`:
  lib 39, golden_poll_events 10 (`golden poll_events: compared 62 floor 62`), golden_write_sites 5 (install 6,
  uninstall 11), dispatch 20, all passed.
- Whole crate (`cargo test -j 2 -p gamelib-steamlib --no-fail-fast`): 173 passed, 0 failed (boot_bounds 7 passed).
- clippy `-D warnings` clean; scoped `rustfmt --check` over the four `.rs` files exit 0; jest port gate
  `steamLibPortComplete.test.ts` 62/62.
- HEAD had moved from the batch base 8e09aaf01 by item nne's three commits, all in gamelib-launch and todos. None
  touched gamelib-steamlib.

## Mirror grep (before the fix commit)

`grep -rln forcedWindowsViaBottle src-tauri/crates src/common --include=*.rs --include=*.ts` (target excluded) hit more
files than the plan listed. Every one sits on the `steam_metadata` side or is the event itself:

- gamelib-steamlib `metadata.rs`, `reconcile.rs` and tests;
- gamelib-steamcm `refresh/meta_entry.rs` (the metadata-cache round-trip struct, a `SteamMetadataCacheEntry` mirror)
  and `refresh/capture.rs` (a test of it);
- gamelib-steampoll `events.rs`, `uninstall.rs` and tests (the event name).

No entry builder or `GameInfo` type contains it, and `src/common` has no hits. The plan's decision holds.

## RED messages

- Task 1 (replay, before `reconcile.rs`/`sink.rs` changed): 9 passed, 1 failed:
  `assertion left == right failed: poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits` with
  `left: []`, `right: [("pushGameToLibrary", [{"app_name":"480", ... "is_installed":true ...}])]`.
- Task 2 (deferral pin, before the observe-op change): golden_write_sites 5 passed, 1 failed:
  `Bottle: a deferred observation pushes the entry as held after the clear` with `left: []`, `right:
  [("pushGameToLibrary", [{"app_name":"1000", ... "platform":"Windows" ...}])]`. golden_poll_events 11 passed (the
  no-entry pin passed as written).

## Post-fix counts

- lib 39, golden_poll_events 11 (`compared 62 floor 62`), golden_write_sites 6 (install 6, uninstall 11), dispatch 20.
- Whole crate: 175 passed, 0 failed (the 173 baseline plus the two new tests).
- clippy `-D warnings` clean, scoped rustfmt clean, jest port gate 62/62.
- `git diff --name-only 8e09aaf01 -- .../golden` lists only `poll_events/deltas.json`.

## Mutations (scratch copies, each restored, `git diff --quiet` exit 0 after each)

| | Mutation | Target | Result |
|-|----------|--------|--------|
| M1 | sink: clear, no push | golden_poll_events | FAILED replay: `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits` |
| M2 | sink: push whatever the clear answered | golden_poll_events | FAILED replay: `poll_events--forcedWindowsViaBottleCleared-flag-false: step 0: emits` |
| M3 | reconcile: deferral push deleted | golden_write_sites | FAILED deferral pin: `Bottle: a deferred observation pushes the entry as held after the clear` |
| M4 | reconcile: push after every clear | golden_write_sites | FAILED uninstall replay: `write_sites--poll-uninstall-forced-windows-cleared: pushes, status and notification in order`. Also FAILED the deferral pin (two pushes) |

## Commits

- 1dfc9228c test(quick-261204-nnf): golden poll_events names the forced-Windows clears that push the entry (RED)
- b5f7deb20 fix(quick-261204-nnf): a forced-Windows clear from the poll pushes the library entry as held
- f41c01eea test(quick-261204-nnf): a deferred uninstall observation after a forced-Windows clear pushes the entry (RED)
- 183186572 fix(quick-261204-nnf): a deferred uninstall observation pushes the entry after a forced-Windows clear
- 30ae457dd docs(quick-261204-nnf): close the forced-Windows clear push todo; file the route-row refetch todo

## Statements

- No TS file changed (`git diff --name-only 8e09aaf01..HEAD -- src/` is empty), and `metadata.rs` is unchanged.
- `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` were never staged. No nnf commit names either one.
- No recording, `cases.json` or MANIFEST changed.
- The renderer claim was confirmed: `AppleWikiInfo.tsx`'s effect is keyed on `[gameInfo.runner, gameInfo.app_name]`.
  `TabPanel` renders only the active tab, so the row refetches on a tab switch but not on a push while the tab is
  open. No other game-page `getSteamBridgeRoute` caller exists (the other callers are `reportProblem.ts`, the console
  install overlay and the SteamDialog). Filed as
  `2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md` (minor/any/code).
  `pnpm planning-gates` passed 12/12.
- Formatter: every path in this plan is either a `.rs` file with no prettier parser or prettier-ignored (`.planning`,
  `deltas.json`), so scoped `rustfmt --check` was the formatter check.
- Not claimed: no live run on a Mac.

## Deviations from Plan

- The mirror grep hit gamelib-steamcm and gamelib-steampoll as well as the files the plan listed. Every hit is on
  the metadata side or is the event name, so the plan's stop condition (an entry builder or a `GameInfo` type) did
  not trigger. Recorded here and in the Resolution.
- `clear_forced_windows` returns the `Ok(bool)` value from `set_metadata_subkey`, not a literal `true`. That function
  answers `Ok(false)` when there is no metadata store, which is what the plan meant by "true exactly when it answered
  `Ok(true)`". Both log lines are unchanged.
- `graphify update .` was started after the last commit, and the harness moved it to the background.

Otherwise the plan was executed as written.

## Self-Check: PASSED

All five commits exist in `git log`. Both todo paths exist (completed and new pending), the pending original is gone,
and the four `.rs` files and `deltas.json` contain the plan's `contains:` markers (`fn push_held`, `push_held`,
`PUSH_DELTAS`, `AcfState::Unknown`, `poll_events--forcedWindowsViaBottleCleared-corpus`, `## Resolution (`).
