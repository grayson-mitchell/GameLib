---
phase: quick-261129-cn8
plan: 01
subsystem: known-fix tier-1 env (Rust gamelib-launch, TS settle, Steam bridge)
tags: [known-fix, envVariables, shape-rule, golden-delta]
status: complete
commits: 4
plan_head_before: 5a32214504f5ef545fa0b0fa3753b5054c19fe2c
plan_head_after: 5d0ecd4a2
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/builders/known_fix_env.rs
    - src-tauri/crates/gamelib-launch/src/builders/mod.rs
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/src/prepare/wine_finish.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
    - src-tauri/src/launch_dispatch.rs
    - src/backend/launchBuilderReply.ts
    - src/backend/__tests__/launchBuilderReply.test.ts
    - src/backend/launchrust/builders.ts
    - src/common/types/sidecarTransport.ts
    - src/backend/storeManagers/steam/bridgeKnownFixes.ts
    - src/backend/__tests__/steamBridgeKnownFixes.test.ts
  moved:
    - .planning/todos/pending/2026-11-25-known-fix-env-variables-shape-is-never-checked.md -> completed/
---

# Phase quick-261129-cn8 Plan 01: The tier-1 known-fix envVariables shape is checked

A tier-1 known fix can no longer put index keys, `null`, `1,two` or `[object Object]` into a game's environment through `launch_known_fix_env`, `prepare_wine_finish` or the Steam bridge. The answer is always an object of string values.

## Commits

- `ffe53b7bf` fix: `known_fix_env` returns `BTreeMap<String, String>` under the shape rule; `prepare_wine_finish` reads it (`tier1_entries` removed); 10 golden/builders `replace` deltas
- `b947373b7` fix: `settleKnownFixEnv` narrows through `settleEnvMap`; shim, transport and rpc docs state the rule
- `844b62220` fix: the Steam bridge applies the same rule to its tier-1 entries
- `5d0ecd4a2` docs(todo): todo moved to `completed/` with its Resolution

## The rule

Non-object `envVariables` gives `{}` and one warning. Inside an object a string is kept, a number or boolean is kept as its JavaScript `String()` text (WR-06; the unix-only prepare_wine golden's `named-tier1-env-variables` case pins `ORACLE_COUNT=3`), and a null, list or object value is dropped with one warning for its key. Warnings name the app, layer, key (escaped, cut at 64) and JSON kind, never a value.

## Merge with cn3 / cn4

Re-read `deltas.json` at HEAD: cn3's `known-fix-env-runner-sideload` replace delta is kept. The array was not strictly id-sorted before (cn3's entry was appended last), so the whole array was re-sorted by id then file (events before result); a round trip of the untouched file was byte-identical first. `knownFixTwins.ts` was not edited here.

## Checks run here (Windows)

- Baseline on HEAD before edit: `cargo test -p gamelib-launch -p gamelib-launch-cli --no-fail-fast`: 28 result lines, 0 failed.
- After: same command, 28 result lines, 0 failed. `golden_builders` 5 passed; the first run differed in exactly the 6 rows (10 files) the plan listed and each `got` matched the plan's table and warning templates.
- New lib tests `the_known_fix_env_op_keeps_the_oracle_seed_the_prepare_wine_replay_relies_on` and `..._drops_values_that_are_not_strings_and_non_object_shapes` pass; the existing empty-map test and `prepare::wine_finish` tests pass.
- `cargo fmt -p gamelib-launch --check` clean; `cargo +1.99.1 clippy -p gamelib-launch --all-targets -D warnings` clean.
- `cargo test --bin gamelib-shell`: 1025 passed, 0 failed, 4 ignored.
- jest, suite set 1 (launchBuilderReply, launcher.builderShims, builders.shims, launchPortComplete, gogImportGame, nile launchExeOverride): before 1 failed suite (gogImportGame, 3 comet tests), 385 passed; after the same failing suite and tests, 386 passed.
- jest, suite set 2 (steamBridgeKnownFixes, steam games, engineWineShimSchedule): before 1 failed (`runs runInPrefix entries through runWineCommand under the install root`), 749 passed; after the same single failure, 752 passed (3 new bridge cases).
- `pnpm codecheck`, eslint and `npx prettier --check` over the six TS paths, `pnpm check:ipc-contract`, `pnpm planning-gates` (12/12): green. `graphify update .` ran.

## Pre-existing, left alone

- jest: gogImportGame (3 comet tests) and the steamBridgeKnownFixes runInPrefix test fail identically before and after (Windows-local reds).
- `cargo fmt -p gamelib-shell --check` reports many diffs, all in the generated `src-tauri/src/ipc_contract.rs`, untouched here; `launch_dispatch.rs` has no diff.

## Owed to CI

- The `#[cfg(unix)]` `golden/prepare_wine` replay in `golden_launch.rs` (Linux and macOS legs); the ORACLE-seed lib test is the local proof its tier-1 input is unchanged.
- The ubuntu jest run of every suite in the local failing baseline.
- The clippy ratchet on the Windows and macOS legs.

## Deviations from Plan

None - plan executed as written. Two notes: the lib tests assert answers only (the `ctx(home)` helper has no recording log; the goldens pin the warning texts), and `prettier --write` was run before the `--check` on the four Task 2 paths and the two Task 3 paths (no changes resulted).

## Known Stubs

None.

## Self-Check: PASSED

Commits `ffe53b7bf`, `b947373b7`, `844b62220`, `5d0ecd4a2` exist on main; the completed todo exists and the pending one is gone; STATE.md, ROADMAP.md, PLAN.md and this SUMMARY.md were not committed by this item.
