---
phase: quick-261206-dgv
plan: 01
subsystem: launch
tags: [prepare-wine, crossover, golden, app-log]
requires: []
provides:
  - "prepare_wine_begin reply field updatedFolder { path, crossoverBottle? }"
  - "adapter app-log line naming the CrossOver bottle and its folder"
  - "golden delta crossover-bottle-line-names-the-bottle (42 recorded cases)"
affects: [src-tauri/crates/gamelib-launch, src/backend/launchAdapters.ts]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
    - src/backend/launchAdapters.ts
    - src/backend/__tests__/launchAdapters.test.ts
    - src/backend/launchrust/prepare.ts
    - src/common/types/sidecarTransport.ts
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json
  moved:
    - .planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md -> completed/
decisions:
  - "Rust is the source of truth for which folder was written; the adapter only formats the line"
metrics:
  tasks: 3
status: complete
actuals:
  tasks: 3
  commits: 3
commits_note: "git rev-list over the plan ledger counts 6 because other sessions committed to main meanwhile; this plan's commits are d9c181f8c, c49c384da, b68d2ebe9"
plan_head_before: 61f824b8bb42be9ea2687b548da88003c7a31d2b
---

# Quick 261206-dgv: prepareWineLaunch logs the folder it wrote, not the stored prefix

On a macOS CrossOver launch the app-log line now reads `Updated CrossOver bottle "<name>" at <bottle folder>`. It no longer names the stored wine prefix, which CrossOver never uses. For every other wine the line is unchanged.

**Not live-verified: no live CrossOver launch was run in the app.** The 42 recorded CrossOver golden cases, replayed through the Rust step, stand in for it.

## What changed

- **Rust** (`wine_begin.rs`): the begin reply gains `updatedFolder { path, crossoverBottle? }`. It is present exactly when `prefixUpdated` is true. `path` is the folder `installed_games::update` wrote. `crossoverBottle` is set only on macOS with a CrossOver wine. Module doc updated. Three new unit tests (7 pass in total, up from 4).
- **Adapter** (`launchAdapters.ts`): new `settleUpdatedFolder` narrowing. A missing or malformed folder throws `prepareWineLaunch: updatedFolder was not a folder` before the store hook and the finish call. The line is built from the folder, and no code line reads `launchSettings.winePrefix` any more. Doc comments in `launchrust/prepare.ts` and `sidecarTransport.ts` list the new field.
- **Golden** (`golden_launch.rs`, `deltas.json`): `CROSSOVER_BOTTLE_LINE_DELTA`, `CROSSOVER_BOTTLE_LINE_CASES = 42`, and `recorded_bottle_line`. It parses each recording's own `whoami` spawn (`--bottle` argument and `WINEPREFIX = "..."` stderr line) and does not call production code. The replay's got-line comes from `reply.updated_folder`, and a case with `updated_folder.is_some() != prefix_updated` fails. `DELTAS` goes from 11 to 12. A new platform-independent deltas test was added, and the two existing deltas tests assert the three-key set. `deltas.json` gains one key and the two old reasons are byte-identical. No recording was edited.
- **Todo**: moved to `completed/` by `git mv`, with a `## Resolution (quick 261206-dgv, 2026-12-06)` section.

## Verification

- `cargo test -p gamelib-launch --lib prepare::wine_begin::`: 7 passed, 0 failed.
- `cargo test -p gamelib-launch --test golden_launch`: 10 passed, 0 failed (includes the three deltas-file tests).
- `jest launchAdapters.test.ts`: 48 passed (45 before, 3 added).
- `pnpm codecheck`: exit 0.
- `cargo clippy --all-targets -D warnings` and `cargo fmt --check`: clean.
- `prettier --check` on the four TS paths: clean.
- `pnpm planning-gates`: 12/12.
- The fixtures git-diff gate is clean: no recording changed.

## Deviations from Plan

None. The plan was executed as written. The Task 1 commit ran the repo's IPC-contract pre-commit hook, which reported the contract unchanged.

## Commits

- d9c181f8c fix(quick-261206-dgv): prepare-wine begin reply names the folder that gained the game
- c49c384da test(quick-261206-dgv): golden replay builds the app-log line from the reply's folder
- b68d2ebe9 docs(quick-261206-dgv): close the CrossOver bottle prefix-line todo

## Known Stubs

None.

## Self-Check: PASSED

The three commits are on main. The changed files exist, and the todo is in `completed/` and gone from `pending/`.
