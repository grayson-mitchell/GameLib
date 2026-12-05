---
phase: quick-261205-3bv
plan: 01
subsystem: steam-refresh / store host
tags: [rust, gamelib-store, store_dispatch, steamsvc, refresh, p-05]
status: complete
requires: []
provides:
  - "QueuedWritesFence, StoreHost::set_queued_writes_fence, Store::wait_queued_writes (gamelib-store)"
  - "Dispatcher::wait_received + received/finished counters, registered in Dispatcher::new via Weak (store_dispatch)"
  - "QUEUED_WRITES_MAX (2 s) and the fence call at the top of apply_metadata_updates (gamelib-steamsvc)"
affects:
  - src-tauri/crates/gamelib-store/src/host.rs
  - src-tauri/src/store_dispatch.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
tech-stack:
  added: []
  patterns:
    - "host-wide fence slot read at call time (fence set after open still reaches the store)"
    - "bounded condvar wait on received/finished counters; answers false on the worker's own thread"
key-files:
  created:
    - .planning/todos/completed/2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame.md
  modified:
    - src-tauri/crates/gamelib-store/src/host.rs
    - src-tauri/src/store_dispatch.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
    - src-tauri/crates/gamelib-store/tests/set_if_unchanged.rs
    - src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs
    - src-tauri/crates/README.md
decisions:
  - "Close the queued-TS-frame window with a bounded fence on the shell's store-frames FIFO (Dispatcher::wait_received), asked once before the Refresh metadata apply's first compare, QUEUED_WRITES_MAX = 2 s; not StoreHost::post (orders only behind applied changes) and not a sidecar round-trip flush (moves the residual, adds a channel Phase 99 deletes)"
metrics:
  duration: "~45 min"
  completed: 2026-12-05
actuals:
  tokens: 9600    # chars/4 over the realized diff f4ba61022..c3be977f0 (38575 chars)
  tasks: 3
  commits: 4
plan_head_before: f4ba610221c0fc8803e240bf09a9831b3e47e756
plan_head_after: c3be977f0bafdb0848ec00e88e4706de92310032
---

# Quick 261205-3bv: Steam Refresh metadata apply waits for received store frames Summary

A TypeScript `steam_metadata` write the shell has received but not yet applied is now visible to the Refresh's
compare-and-set: `apply_metadata_updates` first waits (bounded, 2 s) on a fence over the shell's store-frames
FIFO, so the TS write wins as a stale-skip with no Refresh rev and no `__timestamp` for that entry.

## What was built

- **gamelib-store (`host.rs`).** `pub type QueuedWritesFence = Arc<dyn Fn(Duration) -> bool + Send + Sync>`.
  `StoreHost` holds one `Arc<Mutex<Option<QueuedWritesFence>>>` slot; every `Store` clones the same slot at its one
  construction site, so a fence registered after a store was opened still reaches it.
  `StoreHost::set_queued_writes_fence` replaces any earlier fence. `Store::wait_queued_writes(bound)` clones the
  fence out, releases the slot mutex, then calls it; `true` at once with no fence. `set_if_unchanged`'s doc points
  at it.
- **store_dispatch.rs.** `Queue` gained `received`, `finished`, `fence_waiters`. `push` counts `received` in the
  same locked section as `push_back`; `run` counts `finished` after every frame whatever its outcome and
  notifies `idle`. `wait_received(bound)` answers `false` at once on the `store-frames` thread, otherwise waits on
  `idle` until `finished >= received-at-call` or the deadline. `Dispatcher::new` registers the fence through
  `Arc::downgrade` (a dropped dispatcher answers `true`). A module-doc paragraph explains the fence, why `post`
  cannot do it, the residual, and the bound.
- **refresh_inputs.rs.** `pub const QUEUED_WRITES_MAX: Duration = Duration::from_secs(2)`. The first statement of
  `apply_metadata_updates` calls `store.wait_queued_writes(QUEUED_WRITES_MAX)`; on `false` it logs one fixed-words
  `warn!` (no app id, key or count) and carries on under the compare-and-set. Function and module docs updated; the
  pointer to the pending todo is gone.
- **README P-05.** The Refresh bullet and the P-05 row describe the fence and the residual instead of deferring
  to a todo.
- **Todo** moved to `completed/` with a `## Resolution (quick 261205-3bv, 2026-12-05)` section.

## Step 0 baselines (before any edit, HEAD f4ba61022)

| Measure | Baseline |
| --- | --- |
| `cargo test -p gamelib-shell --bin gamelib-shell store_dispatch::` | 25 passed |
| `cargo test -p gamelib-store` (all targets) | 173 passed (lib 141, `set_if_unchanged` 10) |
| `cargo test -p gamelib-steamsvc --test refresh_inputs --test golden_refresh` | 15 + 9 passed |
| `cargo test -p gamelib-steamsvc --no-fail-fast` (crate) | 173 passed |
| clippy 1.99.1 `-p gamelib-store -p gamelib-steamsvc` hits on host.rs / refresh_inputs.rs | 0 |
| clippy 1.99.1 `-p gamelib-shell` hits on store_dispatch.rs | 0 |

## TDD: RED then GREEN

RED (edits 1 and 2 plus the regression test, no call in `apply_metadata_updates`):

```
test store_dispatch::tests::store_frame_a_refresh_metadata_apply_waits_for_a_received_frame_before_its_compare ... FAILED
thread '...' panicked at src\store_dispatch.rs:1200:17:
the metadata apply compared while a received frame was still queued: MetadataApply { applied: 1, stale: 0, refused: 0 }
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1092 filtered out
```

GREEN (edit 3 added): `test result: ok. 1 passed; 0 failed`. The test asserts `(0, 1, 0)`, the store holds the TS
value, `__timestamp.10` is absent, and the only event after seeding is
`{"store":"store_cache/steam_metadata","rev":2,"op":"applied","originSeq":1}` (no `changed`).

## Final counts

| Measure | Final | vs step 0 |
| --- | --- | --- |
| `store_dispatch::` | 28 passed, 0 failed | +3 (regression + 2 edge) |
| gamelib-store (crate) | 177 passed, 0 failed | +4 (`set_if_unchanged` 10 -> 14) |
| gamelib-steamsvc (crate) | 175 passed, 0 failed | +2 (`refresh_inputs` 15 -> 17) |
| `golden_refresh` | 9 passed | unchanged |
| clippy hits (host.rs, refresh_inputs.rs, set_if_unchanged.rs / store_dispatch.rs) | 0 / 0 | unchanged |
| `rustfmt --edition 2021 --check` on all six Rust paths | exit 0 | |
| `npx prettier --check src-tauri/crates/README.md` | clean (file-info `ignored: false`, markdown) | |
| awk order check in `apply_metadata_updates` | `fence cas ` | |
| `set_queued_writes_fence` code lines in store_dispatch.rs | 1 | |
| `residual window (is\|has) a todo` in README / todo slug in refresh_inputs.rs | 0 / 0 | |

## Commits

| Task | Commit | Message |
| --- | --- | --- |
| 1 | 5fc53d21b | fix(quick-261205-3bv): the Refresh metadata apply waits for received store frames before its compare |
| 2 | 9a18319be | test(quick-261205-3bv): edge coverage for the queued-writes fence |
| 2 | f610a4936 | docs(quick-261205-3bv): P-05 describes the received-frame fence and its residual |
| 3 | c3be977f0 | docs(quick-261205-3bv): close the queued-frame metadata apply todo |

## Deviations from Plan

None in behaviour. Two small shape notes:

- `Store`/`StoreHost` hold the slot through a private alias `type FenceSlot = Arc<Mutex<Option<QueuedWritesFence>>>`
  (the plan's exact type, named once).
- Task 2's README edit and tests went in as two commits (`test(...)` then `docs(...)`), which the plan allows.

The tracer gate (interactive, `end-of-phase`, automated-only verify) re-ran Task 1's verify block green before Task 2.

## Known Stubs

None.

## Threat Flags

None. The new surface is an in-process counter read and one fixed-words log line, both in the plan's threat model
(T-3bv-01..05).

## Verification notes

- `pnpm -s planning-gates`: 12/12 passed.
- `graphify update .`: code graph updated (graphify-out is gitignored).
- `git status --short` over every path this plan wrote: empty after the last commit. The pre-existing dirty files
  (`gamelib-steamlib/tests/boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`, untracked `.planning/` dirs) were
  never staged.
- The todo commit shows one intended deletion: the `pending/` path, moved to `completed/` by `git mv`.

## Self-Check: PASSED

- FOUND: commits 5fc53d21b, 9a18319be, f610a4936, c3be977f0
- FOUND: .planning/todos/completed/2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame.md
- `git rev-list --count f4ba61022..HEAD` = 4 (measured from the plan ledger)
