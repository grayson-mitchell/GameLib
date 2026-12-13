---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 03
subsystem: steam-bridge
tags: [steam-bridge, verdict, rust, golden, bridge-record]

requires:
  - phase: 95.2
    provides: write_bridge_record and the five install-path verdict writers this plan extends
provides:
  - "gamelib_steambridge::verdict::{clear_scan_verdict, set_notice_acknowledged, mark_limited_notice_shown, set_identity_fallback}"
  - "golden_verdict.rs replaying every recorded step of the verdict family with no deferred writer (140 steps, floor 125)"
affects: [97-08 limited notice, 97-10 head placement, 97.3 cutover]

tech-stack:
  added: []
  patterns:
    - "every .bridge writer is a closure over write_bridge_record: numeric-id refusal first, no write when unchanged, never creates an entry, sub-record only"
    - "js_truthy shared by read_bridge_verdict and clear_scan_verdict (the TS tested `!existing?.bridge?.scan` by truthiness)"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/src/verdict.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs

key-decisions:
  - "No delta recorded in verdict/deltas.json: no recorded step of the four writers differs from what the Rust does, so the table and file are unchanged"
  - "mark_limited_notice_shown does not fabricate an entry for an app with none (the TS did via getOrCreateEntryForWrite); the recording has no such step, and the Rust never creates a steam_metadata entry, as every other .bridge writer here"

patterns-established:
  - "A deferred-writer accounting in a replay test is removed outright once the last writer lands; the replay floor is raised by the steps it covered"

requirements-completed: [STM-05]

duration: 15 min
completed: 2026-12-13
commits: 2
plan_head_before: 2bcb852d4f3f337c47d7e0e352344bc33db68e69
plan_head_after: 94a1444425c9a8c10661291e9ef1cbd94279fd95
status: complete
actuals:
  tokens: 9000
  tasks: 2
  commits: 2

coverage:
  - deliverable: "The four verdict writers with no Rust twin run in Rust, each writing only .bridge"
    verification:
      - kind: test
        ref: "src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs#every_verdict_case_replays_through_the_rust_verdict"
        status: pass
      - kind: test
        ref: "src-tauri/crates/gamelib-steambridge/src/verdict.rs#tests (set_identity_fallback, set_notice_acknowledged/mark_limited_notice_shown, clear_scan_verdict x2)"
        status: pass
    human_judgment: false
  - deliverable: "golden_verdict replays the 10 deferred steps; DEFERRED_OPS and DEFERRED_STEPS are gone"
    verification:
      - kind: test
        ref: "src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs#every_verdict_case_replays_through_the_rust_verdict"
        status: pass
    human_judgment: false
---

# Phase 97 Plan 03: Four verdict writers in Rust Summary

**`clear_scan_verdict`, `set_notice_acknowledged`, `mark_limited_notice_shown` and `set_identity_fallback` now exist in `gamelib-steambridge` over `write_bridge_record`, and `golden_verdict` replays all 140 recorded verdict steps with nothing deferred.**

## Accomplishments

- **Tracer (Task 1):** `set_identity_fallback` ported and wired through the replay first, proving the path end to end (recorded step, store, write count, non-`.bridge` key equality) before the other three.
- **Task 2:** the other three writers. `clear_scan_verdict` removes `scan` and retains a non-empty `interfaceVersions` pool and `originalFingerprints` map at the top level of the `.bridge` record, read from the stored scan, never typed; an empty or absent member leaves a previously retained one in place (both shapes appear in `verdict--write-clear-scan-retains-the-version-pool-and-fingerprints`).
- `golden_verdict.rs`: `DEFERRED_OPS`, `DEFERRED_STEPS`, the `deferred` counter and its assertions are deleted; the replay floor is `replayed >= 125` (140 replay now), `VERDICT_FLOOR` stays 27.
- Unit tests in `verdict.rs` hold the no-write-when-unchanged rule, the non-numeric id refusal and the no-entry `Ok(false)` for each writer.
- Idempotency edge (flagged in the plan): a value already stored writes nothing and answers `Ok(true)` (the shared `write_bridge_record` convention, "the store holds the requested record"); a missing entry, a non-numeric id, or a clear against an entry with no `.bridge` record answers `Ok(false)`.

## Task Commits

1. **Task 1: set_identity_fallback tracer** - `a74030c6c5` (feat)
2. **Task 2: the other three writers, deferred accounting removed** - `94a1444425` (feat)

## Decisions Made

See `key-decisions`. In short: no delta was needed (`verdict/deltas.json` and `DELTAS` untouched), and entry fabrication stays out of the Rust.

## Deviations from Plan

None - plan executed exactly as written. One small in-scope refactor: the JS-truthiness match inlined in `read_bridge_verdict` became the shared `js_truthy` helper so `clear_scan_verdict` tests `scan` by the same rule the TS used; the reader's behaviour is unchanged (its golden cases still replay).

**Total deviations:** 0 auto-fixed.

## Issues Encountered

None. The first full `cargo clippy` after a cold build took about 3 minutes and moved to the background; it passed.

## Verification

- `cargo test -p gamelib-steambridge --test golden_verdict`: 6 passed, "140 steps replayed, none deferred".
- `cargo test -p gamelib-steambridge --lib verdict::`: 17 passed.
- `cargo test -p gamelib-steamlaunch --test golden_route`: 7 passed.
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` and `cargo fmt -p gamelib-steambridge --check`: clean.
- Acceptance greps: `DEFERRED_OPS` 0, the four `pub fn` 4, `replayed >= 125` 1, `DEFERRED_OPS: [&str; 3]` was 1 after Task 1.

## Known Stubs

None.

## Threat Flags

None. T-97-05 (writers go through `write_bridge_record`, replay asserts non-`.bridge` equality on every step) and T-97-06 (numeric-id refusal runs first) are both held by the shared path and the replay.

## Next Phase Readiness

97-08 (limited notice) can call `mark_limited_notice_shown` and `set_identity_fallback`; 97-10's placement reads the top-level pool `clear_scan_verdict` retains. The TS writers stay live until the 97.3 cutover (D-13).

## Self-Check: PASSED

- `src-tauri/crates/gamelib-steambridge/src/verdict.rs` and `tests/golden_verdict.rs` present; commits `a74030c6c5` and `94a1444425` are ancestors of HEAD.
