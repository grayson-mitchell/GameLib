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

## Resolution

Closed 2026-11-28 by quick 261128-uwy, no code change.
A wine command call can no longer change the caller's `options.wrappers` or `commandParts`.

The TS runner is gone. `src/backend/commandRunner.ts`, whose `wrappers.shift()` at line 335 the `files:` entry above
names, was deleted in `686537757` (88.2-24, "delete the TS command runner behind commandRunnerPortComplete"). The
`files:` entry now names a deleted file and was left as written.

Its replacement copies both lists. `runWineCommand` in `src/backend/runnerAdapter.ts` sends `[...args.commandParts]`
(line 259) and `[...options.wrappers]` (line 287) in the request, so the caller's arrays are never handed over.

Rust cannot reach the caller's list. `prepare` in `src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs` takes the
first wrapper as the spawned binary with `wrappers.remove(0)` (line 304), but on its own deserialized, by-value
`options.wrappers`, which matches what the Solution expected of the Rust `run_wine_command`.

The proof is the jest test `leaves the caller commandParts, wrappers and options untouched` in
`src/backend/__tests__/runnerAdapter.test.ts` (line 330). It passes `['gamemoderun', 'mangohud']` and asserts the
caller's `commandParts`, `wrappers` and `options` are unchanged after the call.
`npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand` reports 6 passed on 2026-11-28.

The open Solution question is already answered. The wine_launch slice records this as the delta `caller-arrays-mutated`
in `src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json`, covering both `commandPartsAfter`
and `wrappersAfter`. `src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs` lists it among the documented deltas
(about lines 1235 and 2119). The recorded `wine-launch-pairwise-008/result.json` the `files:` entry names is unchanged
and still records the TS behaviour as the oracle. Nothing was re-recorded or edited.

No follow-ups filed.
