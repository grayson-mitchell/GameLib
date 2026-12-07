---
phase: 94-humble-bundle-and-shortcuts
plan: 25
subsystem: backend
tags: [rust, humble, library, sync, ownership, single-flight, fence, golden-replay, d-06, d-17, d-21]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-23 the adapter (get_library_orders, ActionSessionGuard, split_recorded); 94-15 the app-id resolver; 94-17 the expiry digest; 94-19 the typed stores; 94-08 the library goldens and recordings
provides:
  - "gamelib-humble::library::sync: sync, sync_with (SyncHooks), run_app_id_pass, SyncOutcome, SyncStatus, AppIdPass, HUMBLE_SYNC_CONCURRENCY, HUMBLE_COOLDOWN_MS"
  - "gamelib-humble::library::ownership::recompute_ownership, library::keys::{get_keys, get_sync_state}"
  - "gamelib-humble::sync_fence::SyncFence (generation, single flight, one app-id pass slot) on HumbleCtx.sync_fence"
  - "ops humble_get_keys, humble_get_sync_state, humble_recompute_ownership, humble_sync (OPS stays sorted), spawn_app_id_pass"
  - "HumbleCtx is Clone; HumbleUi gains notify_humble_expirations and steam_deck_game_mode (default false)"
  - "tests/golden_library.rs (9 tests, 20 goldens) and a sync-level case in tests/state_roundtrip.rs"
affects: [94-27, 94-28, 94-29, 94-32]

requirements-completed: [SVC-04]

actuals:
  tokens: 26086
  tasks: 3
  commits: 3

plan_head_before: 5e57ec3d0cd6bc079653bd2900edc878c76edf69
plan_head_after: a392672a97009e0bb2f133166b03ed77aa3e4d5b

coverage:
  - id: C1
    description: "The library sync runs in the crate and replays the 14 sync goldens, the 5 Steam goldens and the recompute golden: same results, same three events in the same order with the same payloads, the same digest calls, byte-identical humble_library and humble_sync, and the recorded wire in order across both seams"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test -p gamelib-humble --test golden_library (every_runnable_golden_replays, the_fresh_sync_of_three_pages_replays_the_golden; mutation-checked: a changed syncError word fails two cases)"
        status: pass
    human_judgment: false
  - id: C2
    description: "One action session per sync that reaches the page, closed on every path (ok, failed, expired, denied, cancelled); a sync that makes no post (cooldown, no credentials, fenced, open redirected off www) opens none"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: replay_case asserts opens == recorded POST /home/library count and opens == closes for every golden; an_open_that_lands_off_its_origin_*, a_shutdown_at_the_first_post_*, a_shutdown_between_two_orders_*"
        status: pass
    human_judgment: false
  - id: C3
    description: "Single flight and the fence: three concurrent syncs share one run, a second sync leads after the first, a disconnect landing mid-sync commits and writes nothing, a cancel leaves only whole writes"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: sync-single-flight-*, sync-fenced-off-*, a_second_sync_after_the_first_finished_leads_again_*, a_shutdown_between_two_orders_keeps_whole_writes_*; sync_fence unit tests (5)"
        status: pass
    human_judgment: false
  - id: C4
    description: "recompute_ownership is a no-op behind the closed Steam gate, recomputes and auto-settles an exact-owned REVEALED key (local_redeemed, audit, allTerminal/freezeEligible recomputed), and pushes one humbleKeysUpdated"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: recompute-ownership-after-the-steam-library-arrives, steam-exact-owned-revealed-key-auto-settles-to-redeemed, steam-signed-in-with-an-empty-library-is-a-closed-gate, steam-signed-out-never-sets-ownership"
        status: pass
    human_judgment: false
  - id: C5
    description: "The digest runs inside the sync (after recompute and the stale check, suppressed on the first sync); the app-id pass is started but driven by the caller, and its patch plus recompute match the goldens"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: the_digest_runs_before_the_app_id_pass_which_the_caller_drives; steam-* goldens (settleAppIdPass calls)"
        status: pass
    human_judgment: false
  - id: C6
    description: "D-07 at the sync level: seeding the 11 no-op before files and running the Rust sync over the recorded final-sync posts leaves the ten user-state files byte-identical (within a second) and moves exactly the files the golden says (a minute later: library and sync)"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "state_roundtrip: a_whole_rust_sync_over_the_recorded_state_moves_only_what_the_typescript_moved (both noop-sync goldens)"
        status: pass
    human_judgment: false
  - id: C7
    description: "No log line carries a cookie, a gamekey, a URL or a key value (T-94-24); the ops refuse an argument with a fixed word"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "golden_library: assert_no_secret_in after every replayed case and the rust-only cases; the_ops_dispatch_to_the_same_library"
        status: pass
    human_judgment: false
  - id: C8
    description: "A real sync against Humble through the shell's webview transport, and the renderer receiving the pushes"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "owed to 94-29 (the one-commit switch) and 94-32 (live); nothing here is wired to a renderer channel or a TypeScript caller"
        status: pending
    human_judgment: true

tech-stack:
  added: []
  patterns:
    - "a cached key is an ordered Obj, not a struct: every write patches the stored object in place, so key order and unknown fields survive; the typed HumbleKey is only what dedup and the digest read"
    - "a seam (SyncHooks) at the one place the TypeScript's harness mocked (the digest), so the golden's recorded call is compared instead of the digest's own writes"
    - "the sync returns the background pass it started; the op spawns it, a test drives it inline"

key-files:
  created:
    - src-tauri/crates/gamelib-humble/src/sync_fence.rs
    - src-tauri/crates/gamelib-humble/src/library/mod.rs
    - src-tauri/crates/gamelib-humble/src/library/sync.rs
    - src-tauri/crates/gamelib-humble/src/library/ownership.rs
    - src-tauri/crates/gamelib-humble/src/library/keys.rs
    - src-tauri/crates/gamelib-humble/tests/golden_library.rs
  modified:
    - src-tauri/crates/gamelib-humble/src/lib.rs
    - src-tauri/crates/gamelib-humble/src/ctx.rs
    - src-tauri/crates/gamelib-humble/src/stores.rs
    - src-tauri/crates/gamelib-humble/tests/state_roundtrip.rs

key-decisions:
  - "SyncFence holds both the CR-01 generation counter (the TS syncFence.ts) and the single-flight slot (library.ts's syncInFlight). The slot is claimed synchronously before the first await, so three callers polled in turn share one run; the leader's guard carries a ticket so a stale drop never frees a later leader's slot."
  - "run_sync follows the TS order exactly: cookie, state read (hadPrior), cooldown, fetch, initial progress, per-order commit with progress then keys, prune, state write, recompute, app-id pass, digest. Session expiry writes nothing; a shutdown writes nothing; an unexpected store error logs a fixed word and records syncError network unless stale."
  - "The Steam gate reads signed-in from steam_store/config and the games array from store_cache/steam_library through the StoreHost (rows, not file I/O). It sees what the Steam owner has persisted, which can lag its in-memory state by the coalesce window; the TS read the same persisted stores."
  - "HumbleCtx is Clone (action_ids is now an Arc) so the app-id pass can run on a clone after the sync's reply."
  - "The expiry digest's two settings (notifyHumbleExpirations, Steam Deck Game Mode) come from new HumbleUi methods, default false, because the crate reads no settings or environment; the shell implements them when it wires the sync (94-29)."

patterns-established:
  - "a library write after the fence check never repopulates a store a disconnect wiped"

requirements: [SVC-04]
duration: ~190min (approximate: the start time was not recorded before the context was compacted)
completed: 2026-12-07
---

# Phase 94 Plan 25: The Humble library sync in Rust Summary

**The whole library sync now runs in `gamelib-humble`: one single-flight, fenced, cooldown-gated paged sync through the 94-23 adapter and its one action session, classify and dedup with the Steam cross-reference, the three renderer events, the expiry digest and the app-id pass, plus `recompute_ownership`, `get_keys` and `get_sync_state`, replayed against 20 TypeScript goldens byte for byte.**

## What was built

- **Task 1 (tracer, `42d228da0`).** `sync_fence.rs`, `library/{mod,sync,ownership,keys}.rs`, the four ops, the `ctx.rs` and `stores.rs` additions, and `golden_library.rs` replaying `sync-fresh-three-pages`: the result, the 13 progress and 12 key pushes and the state push, the digest call, the bytes of both files, the recorded wire, one session opened and closed. The tracer passed first time and was re-run (test, clippy `-D warnings`, fmt) before expanding.
- **Task 2 (`a621d7a63`).** The other 19 goldens (14 sync, 5 Steam and the recompute case counted with them: 20 in all), plus the Rust-only cases: an open that lands off its origin (zero posts, zero sessions), a cancel at the first post, a cancel between two orders (one whole order, no sync record), a second sync leading after the first, the digest running before the driven app-id pass, and the four ops through `dispatch`. Unit tests for the bounded pool.
- **Task 3 (`a392672a9`).** The reads (`humbleGetKeys` and `humbleGetSyncState` are compared inside the goldens above) and the sync-level no-op round trip in `state_roundtrip.rs`: the 11 `before` files seeded, Steam signed in from the golden, one Rust sync over the recorded final-sync posts at the golden's last `syncedAt`, every file compared to the golden `after` and the moved set to the golden `changed` list. Run for both no-op goldens (within a second, a minute later).

## Evidence

- `cd src-tauri && cargo test -p gamelib-humble --no-fail-fast`: lib 332, golden_library 9, state_roundtrip 12, http_replay 21 and the other binaries pass. The one failure is the pre-existing `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` (see Deferred issues).
- `cargo clippy -p gamelib-humble --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-humble --check` clean; `cargo check -p gamelib-shortcuts` clean.
- `grep -c 'register("humble-sync")' .../library/sync.rs` is 1.
- Mutation check: changing the sync's clean `syncError` word to `nonex` failed `the_fresh_sync_of_three_pages_replays_the_golden` and `every_runnable_golden_replays` (events mismatch); reverted.

## TDD

Tasks 2 and 3 are `tdd="true"`, but the tracer commit already carried every behaviour they test (the ownership recompute, the hooks, the cancellation paths and the reads are part of the one `library` module the tracer had to build to compile a whole sync). So there is no red commit: the test commits are `test(94-25)` and passed on first run. The tests were therefore proven to bite by mutation (above), not by a red phase. This is the same shape 94-23 recorded for the units its tracer built.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `stores.rs` is not in the plan's file list but had to change**
- **Found during:** Task 1. The sync must remove a stored `cooldownUntil` (`cooldownUntil: undefined` in the TS patch, which `JSON.stringify` drops), delete pruned library entries with their `__timestamp.<key>`, and read the Steam config with the same truthiness the typed reads use.
- **Fix:** `SyncPatch::clear_cooldown_until` (a removal applied in patch order), `Entry::without`, `delete_library_entry`, and `truthy` is `pub(crate)`. Additive; the existing 94-19 tests all pass.
- **Files modified:** `src/stores.rs`. **Commit:** `42d228da0`.

**2. [Rule 3 - Blocking] `HumbleCtx` is Clone and `HumbleUi` has two settings methods**
- **Found during:** Task 1. The app-id pass must run after the sync's reply, on its own task, so the context is cloned (its handles are all shared; `action_ids` became an `Arc`). The digest options (`notifyHumbleExpirations`, Steam Deck Game Mode) live in settings and the environment, which the crate cannot read; they are two `HumbleUi` methods, default false.
- **Files modified:** `src/ctx.rs`. **Commit:** `42d228da0`. The shell's `ShellHumbleUi` needs no change to compile; it implements the two methods when the sync is wired (94-29).

### Behaviour that differs from the TypeScript (named, not hidden)

- **The bounded fan-out is sequential in practice.** `run_bounded` keeps the TS pool's rule (stop dispatching at a denial or expiry, `HUMBLE_SYNC_CONCURRENCY` 3) but the per-order work here is local, synchronous and visits orders in index order, which is the order the TS's three workers resolved them in (the library arrives in one paged fetch). The goldens confirm the order.
- **The app-id pass is returned, not detached, by `sync`.** `humble_sync` spawns it on the crate runtime after the reply; tests drive it inline (the TS harness's `settleAppIdPass`).
- **The Steam gate reads persisted Steam state** through the host, not in-memory state (see key-decisions).

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or file access: the ops are registered in `OPS` but wired to nothing until 94-29, every write goes through the StoreHost by typed Op, and the log lines are fixed text and counts.

## Deferred Issues

- `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` fails on a clean tree (the real capture is not yet recorded); pre-existing, named in the dispatch, not touched.
- The broken-windows ledger (`gsd_run windows append`) was not written to: 94-23 recorded that it refuses appends while `.planning/WINDOWS.md` is out of step with its fenced JSON. Entries owed once it is repaired: `unrun-verify` for `library/sync.rs` (no live sync through the shell's webview transport, 94-29 and 94-32), and `deviation` for the sequential `run_bounded`.

## Self-Check: PASSED

- Files: `sync_fence.rs`, `library/{mod,sync,ownership,keys}.rs`, `tests/golden_library.rs` found; `lib.rs`, `ctx.rs`, `stores.rs`, `state_roundtrip.rs` modified.
- Commits `42d228da0`, `a621d7a63`, `a392672a9` are ancestors of HEAD.
