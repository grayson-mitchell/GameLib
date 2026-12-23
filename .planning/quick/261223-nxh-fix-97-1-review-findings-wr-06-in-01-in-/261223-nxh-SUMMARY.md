---
phase: quick-261223-nxh
plan: 01
subsystem: gamelib-steambridge
tags: [rust, single-flight, drm, review-fix]
requires: []
provides:
  - "SharedFlights<T>: the one async single-flight table of the crate, every caller a counted holder"
affects: [clone, drm]
key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/shared_flight.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/src/clone/flights.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/setup.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/valve_client.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/component.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/stage_log.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/stage.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/restore_originals.rs
requirements-completed: [97.1-REVIEW-WR-06, 97.1-REVIEW-IN-01, 97.1-REVIEW-IN-02, 97.1-REVIEW-IN-03]
duration: ~10min
completed: 2026-12-23
status: complete
commits: 4
plan_head_before: f7d239618db803d1e11c3dd5c97a1eeee50b108f
plan_head_after: 318721323f653589b4018f46cfb7f21bd305f4dd
actuals:
  tokens: 9579
  tasks: 2
  commits: 4
---

# Quick task 261223-nxh: 97.1 review findings WR-06, IN-01, IN-02, IN-03

One single-flight table with counted holders replaces the four leader-only copies, and the three small DRM findings are
fixed, one commit each.

## Commits

| Finding | Commit     | Subject                                                              |
| ------- | ---------- | -------------------------------------------------------------------- |
| WR-06   | b86e9c1fea | fix(97.1): WR-06 keep a flight's key while any caller still holds it |
| IN-01   | fc9ee87734 | fix(97.1): IN-01 cut a capped stage log at a character boundary      |
| IN-02   | 14d1344876 | fix(97.1): IN-02 never take two unreadable files for equal           |
| IN-03   | 318721323f | fix(97.1): IN-03 hash the bytes the restored backup is written from  |

## Red runs

**WR-06, the four short tests against the old code** (`a_key_stays_listed_while_any_caller_still_waits`), all four failed
with `left: []  right: ["a"]`:

- `clone/flights.rs:248`
- `drm/setup.rs:973`
- `drm/valve_client.rs:1054`
- `drm/component.rs:1036`

**WR-06, takeover test on the old mechanism moved unchanged into the generic table:**

```
shared_flight::tests::a_takeover_is_joined_by_the_next_caller ... FAILED
panicked at crates/gamelib-steambridge/src/shared_flight.rs:136:9:  left: 3  right: 2
```

`a_settled_flight_is_over_at_once` was green from the start, as planned. Under each mutation it failed:

- answered-cell condition removed: `shared_flight.rs:188:9: assertion failed: flights.in_flight_keys().is_empty()`
- `ptr_eq` guard removed: `shared_flight.rs:196:9: assertion left == right failed  left: []  right: ["a"]`

Both were undone; the file compared byte for byte with its pre-mutation copy.

**IN-01** (`a_capped_log_is_cut_at_a_character_boundary`):

```
panicked at crates/gamelib-steambridge/src/drm/stage_log.rs:382:9:
rooms that left half a character  left: [1, 3, 4, 6, 7, 8]  right: []
```

**IN-02** (`two_files_are_the_same_only_when_both_were_read_and_match`, helper carrying the old expression):

```
panicked at crates/gamelib-steambridge/src/drm/stage.rs:853:13:
assertion left == right failed: two missing  left: true  right: false
```

A second run with that row moved last failed only on it, so the other four rows passed on the old expression.

**IN-03: no test seen red, by decision 5.** It is a race between two reads in one synchronous function with no seam
between them. `sha1_hex_is_the_lowercase_hex_sha1_of_the_bytes` was added together with the helper and was only run green.
The existing restore tests and the `golden_drm_restore` / `golden_drm_stage` goldens hold the answers and their order.

## Checks

- Full crate suite: 90 targets, 1793 passed, 0 failed, 1 ignored. One run; the known `golden_launch_flow` flake did not fire.
- `cargo clippy -p gamelib-steambridge --all-targets --no-deps -- -D warnings`: exit 0.
- `cargo fmt -p gamelib-steambridge -- --check`: exit 0.
- Files under `src/` holding `OnceCell`: 1 (`shared_flight.rs`). `sha1_hex(&bytes)` count in `restore_originals.rs`: 1.
- No file under `tests/` changed.

## Deviations from Plan

- Imports: `drm/setup.rs` still uses `Mutex` in production (`Progress`), so its import became `std::sync::Mutex`; the
  `drm/component.rs` test module, which had `Mutex` through `use super::*`, got its own import. `drm/valve_client.rs` keeps
  `HashMap`, which `check_listing` uses.
- A process slip, fixed before anything was compiled or committed: the edit script's end marker for `drm/valve_client.rs`
  removed the code between `share` and `ensure_valve_client`. The file was rewritten from HEAD (`git show HEAD:<path>`, no
  checkout or restore) and the edits re-applied; the resulting diff was read and holds only the intended change.
- The pre-commit hook reported `prettier not found, skipping the prettier check` (the worktree has no `node_modules`). Only
  `.rs` files were committed, which prettier does not parse.

No ledger, todo, STATE or ROADMAP change. `graphify update .` is left to the orchestrator after the merge.

## Self-Check: PASSED

- `src-tauri/crates/gamelib-steambridge/src/shared_flight.rs` exists and is tracked.
- b86e9c1fea, fc9ee87734, 14d1344876 and 318721323f are on the branch, in that order, on top of f7d239618d.
