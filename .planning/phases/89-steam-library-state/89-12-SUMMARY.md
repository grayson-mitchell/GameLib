---
phase: 89-steam-library-state
plan: 12
subsystem: steam-library-state
tags: [rust, owner, mirror, writer-queue, ipc-contract, rustinvoke, dispatch, shutdown-contract, steam]
status: complete

requires:
  - phase: 89-07
    provides: the owner, the install group and D-12 persistence
  - phase: 89-09
    provides: Owner::reconcile (async, bridge_allowlist), uninstall_observe (bridge_authoritative)
  - phase: 89-10
    provides: session flags, the update cache, update_needs_pics
  - phase: 89-11
    provides: OwnerHost::send_frame and report_known_fix, the Mac arch group
provides:
  - "gamelib-steamlib mirror.rs: MirrorFrame, UpdateChange, Snapshot, MIRROR_QUEUE_CAP (64), MIRROR_FRAME_CHANNEL, the writer thread, Owner::snapshot, resend_full, wait_mirror_idle, mirror_queued, mirror_overflows"
  - "gamelib-steamlib dispatch.rs: OPS (17 ops), dispatch, facade::{install, current, install_for_test, reset_for_test}"
  - "Seventeen native channels steamlib_* with RUST_STEAMLIB_* constants, RUST_STEAMLIB_CHANNELS, strict zod schemas, the regenerated Rust Args, one shell arm and rpc fn each (src-tauri/src/steamlib_dispatch.rs)"
  - "Owner::runtime_handle(): the runtime the owner was opened on, which the async reconcile op blocks on"
affects: [89-13, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19, 89-21]

actuals:
  tokens: 34000
  tasks: 3
  commits: 4
plan_head_before: a452fe9affbfc5c77362525d2bfb1c6d639d450a
plan_head_after: f51d721f1555d218d3c80ba91e84878da7bd47c8

tech-stack:
  added: []
  patterns:
    - "an op appends its mirror frame under the owner lock into a queue with its own mutex (always taken second); one writer thread sends off every lock, so rev order is queue order and a blocked pipe stops no op"
    - "overflow replaces the whole queue with one full frame at the current rev (latest wins), so the queue is bounded and a mirror that lost frames resyncs from the next one"
    - "a writer registrant is held only while frames are queued or being written; a cancelled token closes the queue so a late op registers nothing"
    - "args are validated before the owner is looked up (bad-args beats no-owner), bounded in zod by refine because the contract generator takes no pattern or length keyword"
    - "an entry on the wire is the strict Steam GameInfo zod schema at the sender and an opaque Value in the generated Args"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/src/mirror.rs
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/tests/mirror.rs
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
    - src-tauri/src/steamlib_dispatch.rs
    - src/backend/__tests__/steamLibChannelParity.test.ts
  modified:
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/refresh.rs
    - src-tauri/crates/gamelib-steamlib/src/session.rs
    - src-tauri/crates/gamelib-steamlib/src/updates.rs
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/main.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts

key-decisions:
  - "Frames are appended inside the op, under the owner lock, into a queue guarded by its own mutex that is always taken after the owner's; the writer takes only that one, so a blocked send_frame can never stop an op"
  - "Every rev bump sends a frame, including a native in-flight flag change (an empty frame), so the revs of consecutive frames are gapless and a gap means a lost frame"
  - "Frame fields: upserts are whole entries; removed are appIds; bridgeFailed is the whole set when it changed; updates is a list of { appId, state } where a null state drops it; a full frame carries everything (entries in order, syncedAt, bridgeFailed, every update state). Snapshot.updates is the plain list of UpdateState. 89-15 builds its strict schema from these"
  - "replace_entries sends one full frame; apply_refresh sends one non-full frame (upserts in result order, removed, syncedAt); install, resume, enrichment and mac_arch ops send one frame with the one entry"
  - "Owner::snapshot() now returns Snapshot, not (entries, rev); the ten call sites moved to .games"
  - "seventeen channels, not sixteen: steamlib_update_needs_pics is added from 89-10's handoff (Owner::update_needs_pics, wanted by 89-19's batched PICS shim); steamlib_reconcile carries bridgeAllowlist and steamlib_uninstall_observe a bridgeAuthoritative flag, from 89-09's"
  - "install_set also accepts an optional buildid (max 256): without it the wire could never write install.version"
  - "a run token on the wire is 1 to Number.MAX_SAFE_INTEGER; 0 is bad-args (the owner ignores it)"
  - "steamlib_reconcile blocks on Owner::runtime_handle() from a worker thread and answers wrong-thread inside a runtime; the handle 89-13 opens the owner on must be a multi-thread runtime"

patterns-established:
  - "the test recorder keeps steamLibraryChanged frames apart from the owner's ordered effects (they come from the writer thread)"
  - "a test that drains a Shutdown at a zero deadline waits for Owner::wait_mirror_idle first, because a queued frame holds the steamlib-mirror registrant"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "Every op that moves rev appends one frame under the owner lock; frames reach the host in rev order, a Refresh is one frame, and a Refresh, a replace, a session flag, the bridge-failed set and an update state each put their change in the frame"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test mirror#frames_arrive_in_rev_order, a_refresh_is_one_frame, replacing_the_library_is_one_full_frame, session_and_update_ops_put_their_changes_in_the_frame"
        status: pass
    human_judgment: false
  - id: D2
    description: "The writer never blocks an op and the queue is bounded: a host whose send_frame is parked does not stop an op on another thread; 100 ops against it leave one full frame and at most MIRROR_QUEUE_CAP queued; a cancelled token drops the queue and releases the registrant"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test mirror#a_blocked_host_does_not_block_an_op_on_another_thread, a_hundred_ops_against_a_stalled_host_leave_one_full_frame_and_a_bounded_queue, a_cancelled_shutdown_drops_what_is_queued_and_releases_the_registrant"
        status: pass
    human_judgment: false
  - id: D3
    description: "Eight threads x 200 ops: every rev appears exactly once, no op is lost, and after any full frame no gap in the frame revs (STM-01 'parallel' probe)"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test mirror#eight_threads_get_strictly_increasing_revs_and_a_gapless_frame_sequence (6 runs, 0 failures)"
        status: pass
    human_judgment: false
  - id: D4
    description: "All seventeen ops are typed native channels with no sidecar fallback: OPS equals RUST_STEAMLIB_CHANNELS, every op has one shell arm and rpc fn into gamelib_steamlib::dispatch, the generated contract is current"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "pnpm exec jest src/backend/__tests__/steamLibChannelParity.test.ts"
        status: pass
      - kind: command
        ref: "pnpm check:ipc-contract"
        status: pass
      - kind: integration
        ref: "cargo test --bin gamelib-shell (1065 passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "V5 validation: an unknown field, a missing or non-numeric appId, an over-long string or list and a zero token answer {op}:bad-args before the owner is looked up and before any state moves; with no owner every op answers {op}:no-owner"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test dispatch#every_op_answers_bad_args_on_an_unknown_field_or_no_argument, every_op_checks_its_app_id, lists_and_strings_are_bounded, every_op_answers_no_owner_without_an_owner, a_bad_argument_leaves_the_owner_untouched"
        status: pass
      - kind: unit
        ref: "pnpm exec jest src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts (an accept and a reject case per channel)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Every write op's reply carries { rev, entry } (or its group's reply) equal to the rev of the frame it queued, so the TS shim can apply it before it resolves"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test dispatch#install_set_replies_with_the_rev_and_the_entry_and_queues_one_frame, the_install_and_resume_ops_answer_the_rev_and_the_entry_and_each_queues_a_frame"
        status: pass
    human_judgment: false

duration: 60 min
completed: 2026-11-29
---

# Phase 89 Plan 12: The mirror protocol and the owner's op table as native channels Summary

**The owner now tells the sidecar what changed. Every op that moves `rev` queues one `steamLibraryChanged` frame under the owner lock, one writer thread sends it with no lock held, and a stalled pipe collapses the queue to one full frame instead of stopping an op. All seventeen owner ops are strict, bounded native `rustInvoke` channels the shell routes into `gamelib_steamlib::dispatch`; until 89-13 installs the owner each answers `{op}:no-owner`.**

## Performance

- **Duration:** about 60 min (the first file was written at 15:16 and the last commit made at 16:01 by the machine clock; the start time was not captured at the start of the run)
- **Tasks:** 3 (a tracer and two auto tasks), 4 commits (a small fix landed between the last two)
- **Files:** 6 created and 14 modified, plus the deferred-items note

## Accomplishments

- **`mirror.rs`.** `MirrorFrame { rev, full, upserts, removed, syncedAt?, bridgeFailed?, updates? }`, `Snapshot { rev, games, syncedAt, bridgeFailed, updates }` and `MIRROR_QUEUE_CAP = 64`. The queue has its own mutex, taken only after the owner's (an op holds the owner lock while it appends) and alone by the writer. The writer is a `steamlib-mirror` thread that pops a frame, calls `OwnerHost::send_frame("steamLibraryChanged", [frame])` with nothing locked, and holds a shutdown registrant only while frames are queued or being written. A cancelled token closes the queue for good, drops what is queued and releases the registrant, so a late op registers nothing no one would release. `Owner::snapshot`, `resend_full` (89-13 calls it on sidecar READY), `wait_mirror_idle`, `mirror_queued` and `mirror_overflows`.
- **Frames at every rev bump.** `edit_existing_when` (so every install, resume, enrichment and Mac arch op) sends the one entry; `apply_refresh` sends one frame whatever it touched; `replace_entries` sends one full frame; a native-flag change sends an empty frame so revs stay gapless; the bridge-failed set travels whole; an update state travels as `{ appId, state }` with `null` for an invalidation.
- **`dispatch.rs`.** `OPS` (sorted, 17), `dispatch` (camelCase, `deny_unknown_fields`, appId `^\d{1,10}$`, bounded strings and lists, `{op}:bad-args` before `{op}:no-owner`, `{op}:wrong-thread`, `{op}:panic`), and the facade. Replies are `{ rev, entry }` for the group ops, the Rust reply structs for Refresh, reconcile, session and update ops, `{ needed }` for the arch check and `{ needsPics }` for the PICS question. `steamlib_reconcile` blocks on `Owner::runtime_handle()` from a worker thread.
- **The IPC chain.** Seventeen `RUST_STEAMLIB_*` constants and `RUST_STEAMLIB_CHANNELS` in `sidecarTransport.ts`; strict zod tuples in `rustInvoke.ts` (an entry is the strict `steamGameInfoSchema`, an opaque `Value` in the generated Args; bounds are refinements because `genIpcContract` accepts neither a pattern nor a length keyword); the regenerated `ipc_contract.rs`; `steamlib_dispatch.rs` with one `rpc_*` per channel; one arm each in `rust_dispatch.rs`.
- **Tests.** `tests/mirror.rs` (11) and `tests/dispatch.rs` (19) in the crate; `steamLibChannelParity.test.ts` pins arms == crate `OPS` == `RUST_STEAMLIB_CHANNELS`; `rustInvokeSchemas.test.ts` gains an accept and a reject case per channel; `tauriShellSource.test.ts` lists the channels as native and counts 240 arms.

## Task Commits

1. **Task 1 (tracer): `steamlib_install_set` from a shell rustInvoke frame through dispatch to the owner, replying `{rev, entry}` and queuing one frame** - `0e5840825` (feat). Tracer gate: the `<verify>` pieces re-run green (contract check, crate tests, shell build and tests, crate clippy and fmt, prettier) except the two pre-existing failures under Deviations.
2. **Task 2: the mirror tests** - `7cb3872a7` (test)
3. **Fix: the queue closes when the exit begins** - `ed905380c` (fix)
4. **Task 3: the other sixteen channels end to end, the schema tests and the shell source gate** - `f51d721f1` (feat)

**Plan metadata:** the docs commit that follows this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Ordering] The writer queue and every frame append are in Task 1's commit**
- **Found during:** Task 1
- **Issue:** the frame is appended inside `edit_existing_when`, `apply_refresh`, `replace_entries`, the session ops and the update ops, and the tracer's `{rev, entry}` and "one frame is enqueued with that rev" acceptance cannot be shown without the queue and the writer. Splitting the source by task would have meant compiling a stub.
- **Fix:** Task 1's commit holds `mirror.rs` and all the append sites; Task 2's commit is `tests/mirror.rs` (the blocked-host, overflow and eight-thread tests), which exercises them.
- **Commits:** `0e5840825`, `7cb3872a7`

**2. [Rule 3 - Blocking] Seventeen channels, not sixteen**
- **Found during:** Task 3, from the prior-plan handoffs
- **Issue:** 89-10 added `Owner::update_needs_pics`, which 89-19's batched PICS shim needs; the plan's table has no channel for it. 89-09 and 89-10 also changed three signatures the wire must carry.
- **Fix:** added `steamlib_update_needs_pics` (answers `{ needsPics }`, takes the observation of `steamlib_update_observe`); `steamlib_reconcile` takes `bridgeAllowlist` (optional) and `steamlib_uninstall_observe` takes `bridgeAuthoritative` (optional, default false); `steamlib_session_native` refuses token 0; `steamlib_install_set` takes an optional `buildid`, since the install group's `version` is built from it. The acceptance counts ("sixteen") become seventeen: `RUST_STEAMLIB_*` channel constants 17 (18 exports with `RUST_STEAMLIB_CHANNELS`), router arms 224 to 240 (223 before this plan), `OPS` length 17, `RUST_INVOKE_CHANNELS` 240.
- **Files modified:** `dispatch.rs`, `rustInvoke.ts`, `sidecarTransport.ts`, `steamlib_dispatch.rs`, `rust_dispatch.rs`, the three TS tests
- **Commits:** `f51d721f1`

**3. [Rule 1 - Bug] The mirror registrant raced two existing zero-deadline drains**
- **Found during:** Task 1 (`cargo test -p gamelib-steamlib`)
- **Issue:** `persist_window::a_pending_write_holds_a_registrant_until_it_lands` expects `drain(ZERO)` to name only `steamlib-persist`; for an instant after an op the new `steamlib-mirror` registrant is held too. `boot_bounds` had two such drains.
- **Fix:** those tests call `Owner::wait_mirror_idle` before they drain (the same three drain sites in persist_window, two in boot_bounds). The shared test recorder keeps `steamLibraryChanged` frames in `mirror_frames`, apart from the owner's ordered `frames`, so `golden_poll_events` and `golden_mac_arch` still compare exactly what they did.
- **Files modified:** `tests/persist_window.rs`, `tests/boot_bounds.rs`, `tests/common/mod.rs`
- **Commit:** `0e5840825`

**4. [Rule 1 - Bug] A late op registered a mirror holder after the writer had gone**
- **Found during:** review of the cancel path, before Task 3
- **Issue:** after a cancelled token ended the writer, `mirror_push` would still register `steamlib-mirror` and nothing would release it, so the exit would wait out its deadline on a name.
- **Fix:** the writer marks the queue closed when it sees the token cancelled; a push to a closed queue is a no-op; a test drains after a late op.
- **Commit:** `ed905380c`

**5. [Rule 2 - Missing] `Owner::snapshot()` changed shape**
- **Issue:** the plan asks `snapshot()` to answer `{ rev, games, syncedAt, bridgeFailed, updates }`; the old `(entries, rev)` tuple was read at ten call sites.
- **Fix:** `snapshot()` returns `Snapshot`; the call sites read `.games`.

**6. [Plan wording] Entry key order on the wire is by key**
- **Issue:** the plan says `upserts` are "serialised in entry key order". The seam is `OwnerHost::send_frame(channel, Vec<Value>)` (set in 89-11), and a `serde_json::Value` object, built without `preserve_order`, sorts its keys. The order that matters, the order of `upserts` and of a full frame's entries, is kept.
- **Same on the way in:** an entry arriving on `steamlib_apply_refresh` or `steamlib_apply_enrichment` is a `Value`, so its keys arrive sorted; the owner's own order is what `steam_library.json` is written in. 89-18 and 89-19 should know this if they ever compare bytes.

### Verify-line items that cannot go green (pre-existing, filed in `deferred-items.md`)

- `cargo clippy --bin gamelib-shell -- -D warnings` exits non-zero at HEAD with 12 errors in `login_window/*`, `store_embed/state.rs`, `native_gamepad_shape.rs` and `shell_state.rs`, none in a file this plan touched.
- `cargo fmt --check` from `src-tauri/` exits non-zero at HEAD on the generated `ipc_contract.rs` alone. `cargo fmt -p gamelib-steamlib --check` and `rustfmt --check` on `steamlib_dispatch.rs` and `rust_dispatch.rs` pass, and `pnpm check:ipc-contract` is the real gate for that file.
- `ipcSchemaSnapshot.json` is listed in the plan's files but does not change: it snapshots the sidecar-owned channels only, and `pnpm gen:ipc-contract` leaves it as it was.

**Total deviations:** 4 auto-fixed (1 ordering, 1 blocking, 2 bugs), 1 missing-functionality, 1 wording note. **Impact:** none on the goal; the channel count and the `Snapshot` signature are what 89-13 to 89-19 build on, and are recorded above.

## Handoff to later plans

- **89-13:** install the owner with `dispatch::facade::install`; open it on a multi-thread runtime (`steamlib_reconcile` blocks on that handle); call `Owner::resend_full()` on sidecar READY (the sidecar has no listener until 89-15, so a frame sent now is dropped there); the shell host's `send_frame` writes the ack-less frame.
- **89-15:** build the strict `steamLibraryChanged` schema from the frame shape in key-decisions; a full frame may repeat the rev of the last frame sent; a non-full frame is always the previous rev plus one.
- **89-16 to 89-19:** a write op's reply `rev` equals the rev of the frame it queued, so `applyReply(rev, appId, entry)` and a later frame with that rev are the same state.

## Known Stubs

None.

## Threat Flags

None. The new surface is the channel set in the plan's threat model (T-89-19, T-89-20, T-89-21); each has its mitigation and its test.

## Next Phase Readiness

Ready for 89-13 (install the owner, the READY resend, the exit drain).

## Self-Check: PASSED

- Files: `mirror.rs`, `dispatch.rs`, `tests/mirror.rs`, `tests/dispatch.rs`, `steamlib_dispatch.rs`, `steamLibChannelParity.test.ts` all present.
- Commits `0e5840825`, `7cb3872a7`, `ed905380c`, `f51d721f1` are on HEAD's history.
- `cargo test -p gamelib-steamlib` (all 17 binaries), `cargo test --bin gamelib-shell` (1065 passed), `pnpm check:ipc-contract`, `pnpm codecheck`, eslint and prettier on the touched TS, and the 35 jest suites matching the channel and schema names pass; the mirror, persist_window and boot_bounds tests were repeated 6 and 3 times without a failure.
