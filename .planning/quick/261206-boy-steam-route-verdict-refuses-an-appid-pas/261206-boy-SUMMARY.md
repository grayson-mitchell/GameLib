---
phase: quick-261206-boy
plan: 01
status: complete
subsystem: steam-launch-route
tags: [steam, route, appid, u32, golden-replay, rust]
requires: []
provides:
  - "route::u32_app_id: the crate's one u32 appId predicate (route, ops, play)"
  - "bridge_route_verdict refuses an appId past u32 before any read"
  - "route/deltas.json + DELTAS/expected_case in golden_route.rs"
affects:
  - src-tauri/src/steamlaunch_dispatch.rs (bridge_route_reply reaches the guard; call site unchanged)
tech-stack:
  added: []
  patterns:
    - "Documented golden deltas, derived from the recording (mirrors golden_stop.rs, quick 261205-u22)"
    - "World read recorder for a no-read proof, with a live control"
key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
    - src-tauri/crates/gamelib-steamlaunch/src/play.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
    - .planning/todos/completed/2026-12-05-steam-route-accepts-an-app-id-past-u32.md (moved from pending/)
decisions:
  - "bridge_route_verdict refuses on route::u32_app_id (ASCII digits, at most ten, fits a u32) as its first statement; the digit-only numeric_app_id is unchanged at every other caller"
  - "The two route--bridge-route-u32-overflow-* recordings are kept as the TS wrote them; route/deltas.json documents the difference and expected_case derives the expectation (recorder deleted in 90.2-25)"
metrics:
  duration: "~10 min"
  completed: 2026-12-06
estimate:
  tokens: 60000
  tasks: 3
actuals:
  tokens: 7300
  tasks: 3
  commits: 5
plan_head_before: ba3d051311afda76d9d3d05e2a5f6d46a7754056
plan_head_after: 121a6b4ac141ed7db32b5753a8cf5a042b15ac8f
---

# Quick 261206-boy: the Steam route verdict refuses an appId past u32 Summary

`bridge_route_verdict` now refuses any appId that is not a u32 written in at most ten decimal digits. It does this as its first statement, through the new shared `route::u32_app_id`, so it reads nothing and makes no `steamlib_mac_arch` call. `ops::valid_app_id` and `play::protocol_url` now call the same predicate. Only Rust changed. The TS route verdict (`bridgeRouteVerdict.ts`) was deleted in 90.2-25.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 (RED) | `51253e0da` | test(quick-261206-boy): route replay expects an appId past u32 refused before any read |
| 1 (GREEN) | `090ea35f7` | fix(quick-261206-boy): route verdict refuses an appId past u32 before any read |
| 2 | `bc3a42f69` | refactor(quick-261206-boy): one u32 appId predicate for route, ops and play |
| 3 | `121a6b4ac` | docs(quick-261206-boy): close the route u32-overflow todo |

`commits: 5` is the count measured from the plan ledger (`ba3d05131..HEAD`). It includes `b0f4e08ee` "fix(steam-drm): stop the bottle's stock wineserver ...". That commit was made on `main` by another session while this plan ran, and it is **not** this plan's. This plan made 4 commits.

## What changed

- **`route.rs`**:
  - New `pub fn u32_app_id` and a private `APP_ID_MAX_DIGITS = 10`. The rule is the old `ops::valid_app_id`: non-empty, ASCII digits, at most 10 bytes, and `parse::<u32>()` succeeds.
  - `bridge_route_verdict`'s first statement now filters on `u32_app_id`. Its warn line is now `rejected non-string, non-numeric or past-u32 appId (D-51-09, T-90.2-38)`, which still names no value.
  - `numeric_app_id` gets one doc line pointing to `u32_app_id`. Its body and its callers are unchanged.
  - New unit test `route_u32_app_id_is_a_u32_in_at_most_ten_digits`.
- **`ops.rs`**: `valid_app_id` is a one-line delegate to `route::u32_app_id`, and ops's `APP_ID_MAX_DIGITS` is deleted. `an_app_id_is_a_u32_in_ascii_digits` is unchanged and passes, which shows the behaviour is the same.
- **`play.rs`**: `protocol_url` now refuses on `!route::u32_app_id(app_id)`. The warn text is unchanged, and `4294967296` was added to the test's bad list.
  - The one difference from the old inline check is a zero-padded id of 11 or more digits that fits a u32 (for example `00000000070`). It is now refused, and it cannot reach `protocol_url` anyway: `play::play` is called only from `ops`, after `ops::app_id` has refused anything over ten digits. No recorded launch case holds one either. The only 11-digit recorded appId is `12345678901`, in `adoption--status-bad-appid`.
- **`golden_route.rs`**:
  - A module-doc paragraph explains the deltas.
  - New `Delta` struct and `DELTAS` table holding the two overflow cases.
  - `expected_case` first asserts that the recording shows the quirk: one `bridge-route` step, appId `4294967296`, exactly one `steamlib_mac_arch` call, and no emits, bus events, opens, spawns or kills. It then swaps in the recorded answer of `route--bridge-route-read-rejects-signed` and clears `rust`.
  - A World read recorder covers:
    - the owner: `entry`, `metadata`, `bridge_failed`, `running_bridged_app_id`
    - the store: `get`, `keys`, `global_settings`, `game_settings`, `bridge_record`
    - the known-fix layer: `mac_arch`, `drm`
    - the bottle: `is_ready`, `crossover_installed`, and the monitor `phase`
  - `replay` is split into `replay_case` plus a `replay` wrapper that applies `expected_case`.
  - Two new tests: `bridge_route_refuses_a_u32_overflow_app_id_before_any_read`, with a live control on `route--row7-covered-miss-falls-to-pending-scan`, and `the_documented_route_deltas_are_exactly_those_this_replay_treats_differently`.
- **`route/deltas.json`**: new file. It names the two overflow cases, and each reason cites 261206-boy and 90.2-25. The two recordings and `route/MANIFEST.json` are byte-for-byte untouched (the git diff gate passed).

## Evidence

- **RED** (after `51253e0da`, before the fix): `test result: FAILED. 4 passed; 3 failed`. The three failing tests were `bridge_route_refuses_a_u32_overflow_app_id_before_any_read`, `bridge_route_every_read_does_what_the_typescript_did` and `every_route_case_does_what_the_typescript_did`. The failure lines were only for the two overflow cases:
  - both made an unrecorded `steamlib_mac_arch` `seedKnownFix` call
  - windows-only also answered `bridge`
- **GREEN**: `golden_route` passed 7, failed 0, with `golden route bridge-route: compared 53 floor 53` and `golden route: compared 105 floor 105`.
- **Whole crate** (`cargo test -p gamelib-steamlaunch --no-fail-fast`): 14 result lines, 127 passed (lib 71, golden_route 7), 0 failed. It was 124 before.
- `cargo +1.99.1 clippy -j 2 -p gamelib-steamlaunch --all-targets` reported nothing in `gamelib-steamlaunch`, and `cargo fmt -p gamelib-steamlaunch --check` exited 0.
- The todo gate printed `OK: 142 pending todo(s)`. The sibling enrich todo is still pending.
- No prettier check was run: prettier has no parser for `.rs` files, and `deltas.json` and `.planning` are prettier-ignored, as the plan measured.

## Deviations from Plan

**1. [Rule 2 - Completeness] The read recorder also covers the bottle and monitor reads**
- **Found during:** Task 1
- **Issue:** The plan's list of read methods left out `WorldBottle::{is_ready, crossover_installed}` and `BottleMonitors::phase`, which are also World reads the route could make.
- **Fix:** Those three are recorded as well, so "no read at all" covers them. The live control still reads.
- **Files modified:** `tests/golden_route.rs`
- **Commit:** `51253e0da`

**2. A shared `load(case_id)` helper in golden_route.rs**
- `one` and the new no-read test share it. This does not change behaviour.

No other deviations. TS is unchanged.

## TDD Gate Compliance

RED `test(...)` `51253e0da` came before GREEN `fix(...)` `090ea35f7`. RED failed for the intended reason: the unrecorded owner call and the wrong answer, on the overflow cases only.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json
- FOUND: .planning/todos/completed/2026-12-05-steam-route-accepts-an-app-id-past-u32.md
- FOUND commits: 51253e0da, 090ea35f7, bc3a42f69, 121a6b4ac (all ancestors of HEAD)
