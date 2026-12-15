---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 34
subsystem: rust-port
tags: [rust, gog, playtime, review-fix, wr-02, d-13, gap-closure]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-29 golden_presence_playtime comparators and floor (65)"
provides:
  - "a playtime session queued while a drain posts survives the drain's final write (WR-02, half 1)"
  - "two drains in one process on one context post each queued session once (WR-02, half 2)"
  - "golden/presence_playtime/deltas.json keys gog-playtime-drain-keeps-late-sessions and gog-playtime-drain-single-flight"
affects: [92.1]

actuals:
  tokens: 4600   # chars/4 over the added lines of the net diff (18.3k chars, about two thirds of it the new test file and delta reasons)
  tasks: 2
  # MEASURED: git rev-list --count 6707475b4d..HEAD is 2, both 92-34 commits. The docs commit follows.
  commits: 2
plan_head_before: 6707475b4d6d3420789886fa67ebb453d47d57f9
plan_head_after: c5efac4e5f4a07edd00208e13375c522e72357f6

tech-stack:
  added: []
  patterns:
    - "A queue file's read-modify-writes go through one process-local std Mutex held across a read and a set, never an await"
    - "An in-process single flight keyed by the launch-context address (the runner.rs ACTIVITY precedent), released by a Drop guard, in front of a persisted lock kept for crash detection"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/playtime_drain.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/playtime.rs
    - src-tauri/crates/gamelib-gog/tests/golden_presence_playtime.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/presence_playtime/deltas.json

key-decisions:
  - "One static QUEUE_WRITE mutex for every context: the queue is a file under the profile and a process has one profile; the guard spans a read and a set only"
  - "The drain keeps late entries by multiset difference by value, after the sessions that failed, so a late session equal to a posted or failed one is its own entry"
  - "The single flight is entered before the persisted lock is looked at, so the lock's check-then-act is no longer the only guard"

requirements-completed: [STO-02]
---

# Phase 92 Plan 34: playtime queue and drain (WR-02) Summary

A session queued while a playtime drain is posting is kept, and two drains started at once on one context post each queued session once.

## Commits

- `75fa46da74` fix(92-34): a playtime session queued during a drain survives the drain's final write (WR-02, Task 1, tracer)
- `c5efac4e5f` fix(92-34): two drains in one process post each session once; both changes named as deltas (WR-02, Task 2)

## Half 1: the late session (Task 1)

`append_to_queue` and the drain's final write both take `QUEUE_WRITE`, a process-local `std::sync::Mutex<()>` held only across a read and a `set`. The drain no longer overwrites the key with `failed`: under the lock it re-reads the queue, drops from it one equal entry per session it read (`sessions_added_since`, a multiset difference by value) and stores `failed` followed by what is left. `tests/playtime_drain.rs` holds a drain's POST open, plays `update_gog_playtime` for a second app inside the window (its own POST answers 500, so it is queued) and releases the held POST. RED at HEAD, all three failed: the queue ended empty after a 201, held only A after a 500, and lost the second of two equal sessions. After the fix: the queue holds only B after a 201, A then B after a 500, and both equal sessions.

## Half 2: single flight (Task 2)

`FlightGuard::enter` inserts the address of `ctx.launch` into a static set under a mutex at the top of `drain`, before `lock_held`; a second drain on the same context answers `Skipped`. The guard leaves the set in `Drop`, so a finished loop, a cancelled one and a dropped future all release it. The persisted `lock` entry is written and removed exactly as before (the 65 recorded presence_playtime cases replay unchanged). No task or timer is added and no std lock spans an `.await`.

The race test is real parallelism: `two_drains_started_at_once_post_each_session_once` releases two `tokio::spawn`ed drains from a `Barrier` on a 4-worker runtime, 200 rounds. The check and the `set("lock")` have no await between them, so a single-threaded interleaving cannot expose the race, and the test needs threads. RED at HEAD: 24 of 400 rounds posted the session twice (a probabilistic RED, not a deterministic one; with the guard it is 0 of 200, and the assertion is exact when it does run). Two companion tests pin that a drain dropped mid-post releases the guard and the persisted lock (the next drain posts), and that the persisted lock is written while a drain posts, a second drain during it is `Skipped`, and the lock is gone after.

## Delta keys (D-13)

Both are in `golden/presence_playtime/deltas.json` and in `DELTAS` (the exact-set test holds; the file has 6 keys, the four earlier ones kept):

- `gog-playtime-drain-keeps-late-sessions`: the TS drain overwrote the queue with the sessions that failed, and the append never looked at the drain, so a session queued during a drain was lost; Rust serialises the read-modify-writes and the drain keeps every entry it did not read.
- `gog-playtime-drain-single-flight`: the TS guard was `has('lock')` then `set('lock')`, two cache operations, so concurrent drains could post the same sessions twice; Rust adds an in-process single flight in front of it and keeps the persisted lock for crash detection.

No recorded case differs for either, so the replay still prints `presence_playtime compared 65 floor 65`; `library init compared 14 floor 14` and the presence_keepalive suite are unchanged.

## Deviations from Plan

### Verify gate scoped (not a code deviation)

`cargo clippy -p gamelib-gog --all-targets ... -D warnings` is red at HEAD for reasons outside this plan: `import.rs:47` (`clippy::enum_variant_names`, in `deferred-items.md`) stops the lib compile, and with that allowed, `tests/http_requests.rs:164` (`field prefix is never read`, dead code in a test this plan does not touch) fails the `--all-targets` build. I ran clippy over `--lib --test playtime_drain --test golden_presence_playtime` with `-A clippy::enum_variant_names`: clean. `cargo fmt --check -p gamelib-gog` is clean. Both are already in `deferred-items.md` (found during 92-27).

Otherwise none: the plan was executed as written. The test file's `Never` answer and `posts()` helper were added in Task 2 (not Task 1) so Task 1's own clippy gate had no dead code.

## Known Stubs

None.

## Threat Flags

None. T-92-165 is closed by Task 1, T-92-166 by Task 2.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-gog/tests/playtime_drain.rs
- FOUND commits 75fa46da74 and c5efac4e5f (ancestors of HEAD)
