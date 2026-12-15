---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 04
subsystem: steam-launch-route
tags: [rust, route, golden-deltas, bottled-steam, widening-gate]
requires:
  - phase: 90.2
    provides: the Rust route verdict (route.rs) and the route golden family
  - phase: 96.3
    provides: bottled_no_widening.rs (the widening gate)
provides:
  - "resolve_bridge_route with the D-12 rows (failed-this-session and win64-no-shim answer the bridge) and D-16 (no stale knownBadReason on a forced bridge)"
  - "bottle_eligibility_verdict nesting the bridge verdict read with the forced-Windows choice (D-10(c))"
  - "nine documented route deltas (eight new, one extended), each derived from its recording, with a reason in route/deltas.json"
  - "bottled_no_widening pinned at three Route::Bottle sites (UserForcedBottle, KnownBad, the WR-08 keep)"
affects: [97-05, 97-06, 97.3 bridge head]
actuals:
  tokens: 11800
  tasks: 2
  commits: 2
plan_head_before: c189385e8796a46abb0e6f56737c0713de7dfbb8
plan_head_after: 586ba557b404072743428eeb674e0c425727466d
tech-stack:
  added: []
  patterns:
    - "A route delta is an id in DELTAS plus an assert-then-patch derivation in expected_case and a reason in deltas.json; install cases share one derivation through tests/common"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/bottled_no_widening.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/common/mod.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json
key-decisions:
  - "D-12: row 2 (failed this session) is checked after rows 3 and 4 and answers the bridge; row 5 (win64 without the 64-bit shim) answers the bridge. Only CEG and the player's own bottle choice reach bottled Steam (plus the WR-08 keep for a title with bits already in the bottle)."
  - "D-16 / D-10(b): known_bad_reason is computed as None whenever the user forced the bridge, so no row a forced bridge reaches carries drm-wrapped; row 4 fires only when the bridge was not forced and keeps it."
  - "D-10(c): the eligibility answer reads its nested verdict with windows_build_chosen = true when the copy is forced to Windows through the bottle."
requirements-completed: [STM-05]
coverage:
  - id: D1
    description: "A failed-this-session title retries the bridge while the player's bottle choice and CEG still answer first"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch --lib route::tests::route_failed_this_session"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch --test golden_route (route--row2-* deltas)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A 64-bit title without the 64-bit shim routes to the bridge with its one-time notice naming the missing symbols"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch --lib route::tests::route_win64_without_the_shim_answers_the_bridge"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch --test golden_route --test golden_install_route (route--row5-*, route--install-prescreen-x64-no-shim-notice)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A user-forced bridge carries knownBadReason null; the forced-Windows eligibility answer never nests a not-eligible verdict"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch --lib route::tests::route_user_forced_bridge_carries_no_known_bad_reason"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlaunch --test golden_route (route--row4-ceg-user-forced-bridge-falls-to-row6, route--bottle-eligible-forced-windows)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The widening gate pins the narrowed bottle set"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch --test bottled_no_widening"
        status: pass
    human_judgment: false
duration: 40min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 04: Route verdict D-10, D-12, D-16 Summary

**The Rust route verdict now sends a failed-this-session title and a 64-bit title without the 64-bit shim to the bridge instead of bottled Steam, drops the stale `drm-wrapped` reason from a user-forced bridge, and nests a consistent verdict in the forced-Windows eligibility answer, each changed case a documented delta and the widening gate narrowed to three sites.**

## Performance

- **Duration:** about 40 min
- **Tasks:** 2 of 2
- **Files modified:** 6

## Accomplishments

- **D-12 row 2 (tracer).** `resolve_bridge_route` checks failed-this-session after the user-forced-bottle (3) and CEG (4) rows and answers `Route::Bridge` with `failed-this-session`, no notice owed. A failed CEG title still answers known-bad (`drm-wrapped`, notice from the seed's acknowledgement) and a failed user-forced-bottle title still answers `user-forced-bottle`. Row numbers keep their TS numbering, because the golden ids name them.
- **D-12 row 5.** A 64-bit title without the 64-bit shim answers the bridge with `win64-no-shim`, the still-missing symbols and the one-time notice. The head's `win64-no-shim` frame keeps `fallbackAvailable: true`, so the player may still choose the bottle (research Open Question 4, accepted default).
- **D-16 / D-10(b).** `known_bad_reason` is `None` whenever `user_route == Bridge`, so a forced bridge carries no stale reason on rows 5 to 11; row 4 fires only when the bridge was not forced.
- **D-10(c).** `bottle_eligibility_verdict` passes the forced-Windows choice to the nested `bridge_route_verdict` when `is_forced_windows_via_bottle` holds, so `eligible: true` never nests `not-eligible`.
- **Deltas.** Nine delta ids (eight new, the 95-07 one extended), each asserted against its recording and patched, never typed, with a reason in `route/deltas.json`. No recording was rewritten (the only file changed under `fixtures/golden/route` is `deltas.json`).
- **Widening gate.** `bottled_no_widening.rs` pins `UserForcedBottle`, `KnownBad` and the WR-08 keep (three `Route::Bottle` sites); its doc and self-tests were rewritten for the narrowed set.

### Delta ids

| Delta id | Decision | What changes |
| --- | --- | --- |
| `route--row2-failed-this-session` | D-12 | `answer.route` bottle -> bridge |
| `route--row2-beats-row3-user-forced-bottle` | D-12 | `answer.reason` -> `user-forced-bottle` |
| `route--row2-beats-row4-ceg` | D-12 | `reason` -> `known-bad`, `knownBadReason` -> `drm-wrapped`, `noticeRequired` from the seed's acknowledgement |
| `route--row5-win64-no-shim` | D-12 | `answer.route` bottle -> bridge |
| `route--row5-beats-row6-user-forced-bridge` | D-12 | `answer.route` bottle -> bridge |
| `route--row5-x64-scan-miss-carries-symbols` | D-12 (on 95-07) | `answer.route` bottle -> bridge, composed with the 95-07 `uncovered` derivation |
| `route--row4-ceg-user-forced-bridge-falls-to-row6` | D-16 | `knownBadReason` `drm-wrapped` -> null |
| `route--bottle-eligible-forced-windows` | D-10(c) | nested `bridgeRoute` derived through `resolve_bridge_route` with the forced-Windows input; one more `steamlib_mac_arch` call |
| `route--install-prescreen-x64-no-shim-notice` | D-12 | notice `route` bottle -> bridge, in the answer and the frame sent |

`deltas.json` now holds eleven reasons: the three that pre-date this plan (two u32-overflow ids and the 95-07 id, whose entry now also names 97-04) and the eight this plan adds.

## Task Commits

1. **Task 1 (tracer): row 2, a failed-this-session title retries the bridge** - `d866e01757`
2. **Task 2: row 5, D-16 and D-10(c)** - `586ba557b4`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Shared derivation for the install delta in `tests/common/mod.rs`**
- **Found during:** Task 2
- **Issue:** `route--install-prescreen-x64-no-shim-notice` is replayed by both `golden_route.rs` (every case, every op) and `golden_install_route.rs`; `golden_route`'s test requires `deltas.json` to name exactly its own `DELTAS`, so the case had to be a delta in both binaries.
- **Fix:** One derivation (`derive_install_prescreen_x64_notice`) in `tests/common/mod.rs`, used by both; `tests/common/mod.rs` is not in the plan's `files_modified`.
- **Files modified:** `tests/common/mod.rs`
- **Commit:** `586ba557b4`

**2. [Rule 2 - Missing critical] Delta consistency test in `golden_install_route.rs`**
- **Issue:** the install table's `quick` field was never read (a dead-code warning) and nothing tied its ids to `deltas.json`.
- **Fix:** `every_install_route_delta_is_recorded_and_has_a_reason` checks each install delta has a reason naming its plan and is a recorded case.
- **Commit:** `586ba557b4`

**3. Plan expectation not met, install route cases for row 2.** The plan expected install cases whose verdict reached row 2 to change; none do (no recorded install case reaches failed-this-session), so the install `DELTAS` holds only the row 5 case. Not a defect.

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing-critical), 1 expectation difference. **Impact:** none on behaviour.

## Issues Encountered

None. The `bottle-eligible-forced-windows` nested read makes one extra `steamlib_mac_arch` seedKnownFix call (it captures platforms once more). That is recorded in the delta's reason and answered in the replay as the recording's last call was.

## Known Stubs

None.

## Threat Flags

None. T-97-07 is mitigated (the gate pins three sites in the same plan as the row change); T-97-08 is mitigated (D-16 drops the stale reason; the launch log still records the forced bridge).

## Self-Check: PASSED

- Files exist and are modified as listed; commits `d866e01757` and `586ba557b4` are ancestors of HEAD.
- `golden_route`, `golden_install_route`, `bottled_no_widening`, `golden_launch`, `golden_direct_launch` and the crate's lib tests pass; clippy `-D warnings` and `cargo fmt --check` are clean.
- Acceptance criteria: the `deltas.json` id counts are 1 each for `route--row2-failed-this-session`, `route--row4-ceg-user-forced-bridge-falls-to-row6`, `route--bottle-eligible-forced-windows` and `route--row5-win64-no-shim`; `struct Delta` appears once in `golden_install_route.rs`; no recording under `fixtures/golden/route` other than `deltas.json` changed.
