---
created: 2026-11-27T10:00:00.000Z
title: "runWineCommand shifts the first wrapper off the caller's options.wrappers array, so the caller's list is shorter after the call"
area: launch
files:
  - src/backend/commandRunner.ts:335 (wrappers.shift() on options.wrappers, then commandParts.unshift(...wrappers, runnerBin))
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/expected/wine-launch-pairwise-008/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-04 `wine_launch` golden (D-20: kept as recorded, not fixed there).
`runWineCommand` takes `options.wrappers` by reference and calls `wrappers.shift()` to make the first wrapper the
spawned binary. The caller's array is changed: `['gamemoderun', 'mangohud']` becomes `['mangohud']` after the
call (`wrappersBefore` and `wrappersAfter` in the golden's `result.json`, seven cases). The same function already
mutates the caller's `commandParts` (87's `command-parts-not-mutated` delta). A caller that reuses its wrappers
list for a second call, for instance a launch retried with the same prepared options, would run with the first
wrapper missing and no error.

## Solution

Not part of the port. The Rust `run_wine_command` takes its arguments by value and builds the argv on its own
copy, so it never changes a caller's list. Decide after the port whether to record this as a `deltas.json`
entry for the wine_launch slice, since a comparison on `wrappersAfter` cannot hold on the Rust side.

## Resolution (quick 261129-adu, 2026-11-29)

The defect no longer exists on the live path. Quick 261129-adu added the regression test the todo's own failure mode
needed and recorded where everything else already stood. No production file changed.

**Where the defect went.** `src/backend/commandRunner.ts` was deleted in 88.2-24 (`686537757`), and the in-place removal
of the first wrapper (the `files:` entry above, line 335) went with it. No non-comment line under `src/` removes the
first element of a wrappers array in place now (a grep over `src/*.ts` and `*.tsx` counts 0).

**What the live path does.** The adapter `runWineCommand` in `src/backend/runnerAdapter.ts` (88.2-17) sends a copy of
`options.wrappers` and a copy of `commandParts`, so the caller's lists are only read. The Rust `launch_wine_command` in
`src-tauri/crates/gamelib-launch/src/runner/wine_command.rs` takes `LaunchWineCommandArgs` by value and builds the argv on
its own copy (its module doc says the caller's `commandParts` and `wrappers` lists are only read).

**The decision the Solution deferred.** The `deltas.json` entry is already recorded, as `caller-arrays-mutated`, in
`golden/wine_launch/deltas.json` and also in `golden/script` and `golden/wine_path`. 88.2-04 (`35e93e2cf`) added it, the
commit that filed this todo. `golden_wine_launch.rs` requires its reason, compares `commandPartsAfter` with the spawned
argv, and does not compare `wrappersAfter`. The seven recorded cases whose `wrappersAfter` is shorter than
`wrappersBefore` stay as the TS recorded them. No delta was added and no fixture or Rust file was edited.

**What this quick added.** The test 'sends the whole wrappers list on every call when a caller
reuses one prepared options object' in `src/backend/__tests__/runnerAdapter.test.ts` (commit `f317c0887`). It covers the case the todo names, a launch
retried with the same prepared options: both wire requests carry `['gamemoderun', 'mangohud']`, neither is the caller's
array, the two do not share an array, and the caller's own array is whole afterwards. The older 'leaves the caller
commandParts, wrappers and options untouched' test covers one call only, and checks the copy only for `commandParts`.
Two guard mutations to `runnerAdapter.ts` turned the new test red and were reverted: (a) sending the caller's own
`options.wrappers` array (the identity assertion fails), and (b) taking the first wrapper out of the caller's list in
place before the request is built (the first request already carries `['mangohud']`).

**Measured.** The adapter suite is 36/36 (35 before). `cargo test -p gamelib-launch --test golden_wine_launch` is 14/14
with nothing under `golden/` or the replay edited. ESLint and `prettier --check` are clean on the test file.
