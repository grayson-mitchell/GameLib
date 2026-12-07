---
phase: quick-261204-oyh
plan: 01
subsystem: shortcuts
status: complete
tags: [shortcuts, rust, gamelib-shortcuts, golden, proof]
requires: []
provides:
  - "exists::shortcuts_proven_at / shortcut_proven: shortcut presence judged by the creation proofs removal uses"
  - "golden/exists/proof-deltas.json: the recorded 45-case delta against the TS presence answers"
affects:
  - "shortcuts_exist (mount probe), shortcuts_add and shortcuts_remove existsAfter, remove's macOS Desktop notice wording"
tech-stack:
  added: []
  patterns:
    - "one verdict function (exists::judge) shared by presence and removal"
    - "golden replay arm kept on the TS oracle, plus a rule-gated delta replayed through the production function"
key-files:
  created:
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/proof-deltas.json
    - .planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/exists.rs
    - src-tauri/crates/gamelib-shortcuts/src/add.rs
    - src-tauri/crates/gamelib-shortcuts/src/remove.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/remove.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs
    - src-tauri/src/shortcuts_dispatch.rs
    - src/backend/sidecar/shortcutsResolvers.ts
    - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
    - src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts
  deleted:
    - .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
decisions:
  - "Shortcut presence (shortcuts_exist, add/remove existsAfter) is judge == Ours, the verdict removal deletes by: an item reads present exactly when Remove would delete it (quick 261204-oyh)"
  - "Remove's macOS Desktop notice wording counts only a Desktop item GameLib wrote (shortcut_proven), since a foreign one is left in place"
  - "golden/exists arm 1 keeps replaying the TS bare-presence answers; the changed answers are a rule-gated proof-deltas.json (45 entries)"
metrics:
  duration: "~40 min"
  completed: 2026-12-04
estimate:
  tokens: 95000
  tasks: 3
actuals:
  tokens: 21500
  tasks: 3
  commits: 4
plan_head_before: 2f65fb0c465ad28c938a4aff99fbf7e47cb2ce8b
plan_head_after: d6b005f7a2da35c1493425b8f4cf01a30d3035fa
---

# Phase quick-261204-oyh Plan 01: Shortcut presence judged by the creation proofs Summary

`shortcuts_exist` and both ops' `existsAfter` now answer from `exists::shortcuts_proven_at`, built on the one `judge`
removal deletes by. A same-named item GameLib did not write no longer reads as a GameLib shortcut, on Linux, Windows or
macOS. The TS presence answers stay pinned by the `golden/exists` replay, and the 45 changed answers are a rule-gated
delta.

## What changed

- **exists.rs.** `Verdict` and `judge` moved here from `remove.rs` as `pub(crate)`, with no change to their logic.
  - New `shortcut_proven` is `judge == Ours`.
  - New `shortcuts_proven_at` is `shortcuts_exist_at` with a predicate that judges the Desktop path against the menu
    path as its bundle, and the menu path against none. That is the pairing removal uses.
  - `shortcuts_exist` answers from `shortcuts_proven_at`.
  - The module doc is rewritten. `shortcut_path_present` is documented as the TS's bare test, kept only for the
    replays.
- **remove.rs.** `existsAfter` is `shortcuts_proven_at`, and `had_desktop_item` is `shortcut_proven` on the Desktop
  path. The `RemoveOutcome` doc is updated and unused imports are dropped.
- **add.rs.** `existsAfter` is `shortcuts_proven_at`, and the `AddOutcome` doc is updated. A refused macOS add now
  answers false, which agrees with `ADD_FAILED`.
- **TS.** Doc comments in `shortcutsResolvers.ts` and `shortcutsToggle.ts`, plus one named jest case for the refused
  macOS add (the switch goes off and `setFailed(true)` is called). No logic changed.
- **The todo** moved to `completed/` with a Resolution.

## Task commits

| Task | Commit | Files |
| ---- | ------ | ----- |
| 1 (tracer): presence is the removal verdict | `2f98042cf` | exists.rs, add.rs, remove.rs, tests/golden_add.rs, tests/remove.rs, src-tauri/src/shortcuts_dispatch.rs |
| 2: the golden/exists proof delta | `ee20815b4` | tests/golden_paths.rs, golden/exists/proof-deltas.json |
| 3a: TS docs and the jest case | `6ff64c719` | shortcutsResolvers.ts, shortcutsToggle.ts, shortcutsToggle.test.ts |
| 3b: close the todo | `d6b005f7a` | the todo (pending to completed) |

## TDD record

**RED** (before the implementation):

- The lib test target failed to compile with `E0425`, because `shortcuts_proven_at` did not exist yet. That covered
  4 new unit tests: Linux, Windows, macOS and the mount probe.
- `golden_add` `darwin_an_existing_applications_bundle_..._refused...` failed at the new `!out.exists_after`.
- The new `tests/remove.rs` `a_foreign_desktop_item_beside_a_gamelib_bundle_..._names_only_applications` failed.

**GREEN:** all three pass after the implementation, and so do the fallout fixes below.

**Tracer gate:** the full Task 1 `<verify>` passed end to end before Task 2 started.

## Test totals (Windows host)

| Suite | Baseline (untouched tree) | After |
| ----- | ------------------------- | ----- |
| `cargo test -p gamelib-shortcuts` | 267 passed, 1 ignored | 274 passed, 1 ignored |
| lib | 137 | 141 |
| tests/remove.rs | 23 | 24 |
| tests/golden_paths.rs | 6 | 8 |
| tests/golden_add.rs | 43 | 43 |
| `cargo test -p gamelib-shell shortcuts_dispatch::` | 24 passed | 24 passed |
| scoped jest (5 suites in the Task 3 verify) | 177 passed | 178 passed |
| `shortcutsFixtureRedaction.test.ts` | 8 passed | 8 passed |

- **Symlink skips:** 0, counted with `--nocapture` over the whole crate.
- **Red at baseline:** none.
- **Lint and format:** clippy `-D warnings`, `cargo fmt --check` and `rustfmt --check src/shortcuts_dispatch.rs` are
  clean. Scoped `npx prettier --check` and eslint pass on the three TS paths. `pnpm planning-gates`: 12/12.
- **Pre-existing warnings:** `gamelib-shell` prints 3 test-build warnings, from `wake_lock_reason` and two snake-case
  names. They are not from this plan.

## Golden delta

- **proof-deltas.json:** 45 entries, 25 of them with `menu: present`. It was generated by a one-off scratchpad node
  script that was not committed. No other file under `golden/exists` changed.
- **Arm 2:** 58 of 58 cases replayed through the production function.
- **Arm 3:** 25 of 25 delta cases with a menu item answer true once that item is written as GameLib writes it.
- **Gate check:** I dropped `linux-plain-desktop-file-menu-none` on purpose. The gate went red, and arm 2 went red
  with `proven false want true`. Restoring the file made both green.

## Deviations from Plan

None in behaviour. These implementation details are within what the plan allowed:

- `tests/remove.rs`: the "no planned item is `shortcut_proven` after removal" check is in the golden `replay`, next to
  the reworded raw disk check.
- `exists.rs` unit tests: they also assert `shortcut_path_present` still sees the foreign Linux item. That pins that
  the item is on disk but not counted.

## Known Stubs

None.

## Threat Flags

None. The verdict adds no log line, and no new process, timer or task.

## Self-Check: PASSED

- All four commits are present in `git log`: `2f98042cf`, `ee20815b4`, `6ff64c719`, `d6b005f7a`.
- `proof-deltas.json` and the completed todo exist, and the pending todo is gone.
- The pre-existing dirty files `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` are still unstaged and appear
  in no commit.
