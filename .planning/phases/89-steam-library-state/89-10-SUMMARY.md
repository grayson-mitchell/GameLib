---
phase: 89-steam-library-state
plan: 10
subsystem: steam-library-state
tags: [rust, owner, session-flags, run-ledger, update-detection, golden, steam]
status: complete

requires:
  - phase: 89-06
    provides: golden/session (19 cases) and golden/updates (45 cases)
  - phase: 89-09
    provides: the owner with its reconcile, the crate this plan extends
provides:
  - "Owner::session_native(app_id, token, op) and native_in_flight: the native in-flight flags as three max registers, convergent under any delivery order"
  - "Owner::bridge_failed and bridge_failed_ids: the insertion-ordered bridgeFailedThisSession set"
  - "RunLedger and Owner::begin_run, begin_run_with, run_status, current_run: forward-only status ordering per run token, public for Phase 90"
  - "updates.rs: UpdateState and UpdateEstimate (the TS shapes), the pure decide over the updateDetection.ts tree, STEAM_UPDATE_PICS_TTL_MS, the per-boot cache and Owner::update_observe, update_needs_pics, update_invalidate, update_set_estimate, update_state, update_pics_at"
affects: [89-12, 89-14, 89-18, 89-19, 89-21, 90]

actuals:
  tokens: 21000
  tasks: 3
  commits: 3
plan_head_before: 554688c7daac2c7c1a9b669e5297b02aa7edb64b
plan_head_after: 110e99abcadf21377c64329467d5450991ab74af

tech-stack:
  added: []
  patterns:
    - "an ordering rule that lives in the receiver: per-key max registers instead of a serialised send chain, so any delivery order converges"
    - "a pure decision function over (prior cache entry, observation, ttl) with the cache beside it and the owner op a thin wrapper that bumps rev only when the cache changed"
    - "a replay that derives the new call shape (token, op) from the recorded old one by running the old structure's own rules, then checks the derivation against the recorded pushes so the translation cannot drift"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/src/session.rs
    - src-tauri/crates/gamelib-steamlib/src/runs.rs
    - src-tauri/crates/gamelib-steamlib/src/updates.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_session.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs
    - src-tauri/crates/gamelib-steamlib/tests/run_ledger.rs
    - .planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md
  modified:
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/Cargo.toml
    - src-tauri/Cargo.lock

key-decisions:
  - "The native flags are three max registers per appId (begun, ended, aborted); in flight is begun > ended and aborted is aborted == begun while in flight. Registers are never dropped, because dropping one would forget the End that makes a late Begin harmless"
  - "Session and update ops bump the owner rev only when the observable value changed, matching edit_existing_when: a stale or repeated op moves no rev"
  - "Bridge-failed Mark and Clear do not commute and keep recorded order; the permutation replay covers the native deliveries only"
  - "decide takes the app's recorded PICS time beside the prior state, because the TTL reuse test needs it, and returns the time to record (None leaves the old one, as the TS cache.set(s, undefined) does)"
  - "The owner tells the TS which apps need PICS (update_needs_pics) because it now owns the cache the TS used to consult before making its one batched call"
  - "The ledger treats a status the run's kind has no rank for as unranked: it passes and moves nothing"

patterns-established:
  - "a token of 0 is no token: it cannot raise a register and is ignored"
  - "begin_run_with raises the ledger's own generation counter past any adopted generation, so poll-supplied and ledger-supplied tokens do not collide"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "The native in-flight flag is order-insensitive: all 19 golden/session cases replay in recorded order (flags equal rustView after every step), reversed through the owner, and in every permutation of their native deliveries (798 orders), with bridge-failed and aborted flags matching"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_session (golden session: compared 19 floor 19; delivery orders replayed 798; a mutation that overwrote registers instead of raising them failed on session--native-two-apps-interleaved, one that reset ended on Begin failed the tracer)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The run ledger drops a status from a non-current token and a backward rank within a run; a repeat at the same rank passes; a new run after done is accepted; the late launching after playing is dropped"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test run_ledger (12 tests, including late_launching_after_playing_is_dropped)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The update-state cache and decide reproduce every recorded TS decision: all 45 golden/updates cases (64 decisions) match the decided state, the cache and the PICS time after each step, and the owner's needs-PICS answer equals the apps the TS asked about"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_updates (golden updates: compared 45 floor 45; decisions replayed 64; mutations of the TTL comparison, the estimate carry and the force bypass each failed a named test)"
        status: pass
      - kind: unit
        ref: "cargo test -p gamelib-steamlib --lib updates (20 tests, one per branch of decide, by name)"
        status: pass
    human_judgment: false

duration: 35 min
completed: 2026-11-29
---

# Phase 89 Plan 10: Session flags, the run ledger and the update-state cache Summary

**The owner now holds the native in-flight flags as max registers that converge under any delivery order, the bridge-failed set, a run-token ledger that only lets a status move its run forward, and the update-badge cache with the TS decision tree ported as a pure `decide`. All 19 session cases (798 delivery orders) and all 45 update cases (64 decisions) replay.**

## Performance

- **Duration:** about 35 min (the start time was not captured at the start of the run; first commit 14:20, last 14:36)
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 6 created under `gamelib-steamlib` plus one todo, 3 modified plus `Cargo.lock`

## Accomplishments

- **Session flags (`session.rs`).** `Owner::session_native(app_id, token, op)` raises one of three registers to `max(register, token)`; in flight is `begun > ended`, aborted is `aborted == begun` while in flight. A register only rises, so any delivery order of one TS sequence reaches the same flags: an `End` that arrives before its `Begin` still wins, which is the C-WR-06 shape closed in the receiver with no serialised send chain. `native_in_flight` is a cheap read under the owner lock for the poll's per-tick check. `bridge_failed` and `bridge_failed_ids` keep the JS-`Set` insertion order.
- **The replay (`golden_session.rs`).** The oracle recorded the TS pushes `{appId, inFlight}`, not `(appId, token, op)`. Each case is translated by running the TS map's own rules over the recorded ops (a set of an absent appId is a `Begin` with the next token from a per-case counter, a delete or a held appId of a clear is an `End` with that run's token, a `stop` or a set carrying `aborted` is an `Aborted`), and the derived pushes are asserted equal to the recorded `sent` events. A push the oracle recorded as rejected is not delivered, so the two rejected-push cases land on `rustView` exactly. Every case runs in order (flags equal `rustView` after each step), reversed through the owner, and in every permutation of its native deliveries.
- **The run ledger (`runs.rs`).** `RunKind`, `RunToken { kind, gen }`, `RunLedger::begin_run`, `begin_run_with` (a poll's own `Slot.gen`; the ledger's counter stays above every adopted generation) and `status`, with ranks `installing < done`, `updating < done`, `uninstalling < done`, `launching < playing < done`. Public for Phase 90; no TS emitter is routed through it in 89 (D-29), the Rust poll statuses are wired in 89-14.
- **The update cache (`updates.rs`).** `UpdateState` and `UpdateEstimate` serialise to the TS `SteamUpdateState` and `SteamUpdateEstimate` (camelCase, an absent option is an absent key). `decide` ports every branch of `detectSteamUpdates` in order: the registered pending-ACF stale case, the TTL reuse (`now - at < 600_000`, same branch and kind, not forced), the PICS answer with `resolveBuild` (gated branches, `0`, non-numeric and over-long ids unresolved, numeric ids read), the PICS timeout and failure that never invent a state, the three registered failure cases (unchanged build keeps the prior whole, ACF reached the known target is `current`, ACF moved elsewhere keeps state and fixes the build), and the estimate carried only to the target it was computed for. `update_observe`, `update_invalidate` and `update_set_estimate` are the only writers.
- **Goldens.** `golden session: compared 19 floor 19` (798 delivery orders), `golden updates: compared 45 floor 45` (64 decisions). The updates replay also asserts the owner's `update_needs_pics` equals the recorded `pics.requested` for every candidate, so the owner and the TS agree on which apps PICS is asked about.
- **Mutation checks.** Overwriting a register instead of raising it failed the permutation replay on `session--native-two-apps-interleaved`; resetting `ended` on a `Begin` failed the tracer and both session tests; `<=` for the TTL comparison failed `an_answer_at_the_ttl_is_asked_again` and the `ttl-boundary` golden; carrying the estimate unconditionally and ignoring `force` each failed a named unit test. Each was reverted.

## Task Commits

1. **Task 1 (tracer): the native in-flight flags as three max registers** - `3bc8975f7` (feat). Tracer gate: `<verify>` re-run, green (one test passed, clippy and fmt clean).
2. **Task 2: every session case in every delivery order, bridge-failed and the run ledger** - `2cf90dc8b` (feat)
3. **Task 3: the update-state cache and the pure decision, replaying golden/updates** - `110e99abc` (feat)

**Plan metadata:** the docs commit that follows this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Premise] Cases have up to six native deliveries, not four**
- **Found during:** Task 2
- **Issue:** the plan says cases have at most four pushes. `session--native-two-apps-interleaved` has six (720 orders).
- **Fix:** the permutation replay limit is eight deliveries (40,320 orders) and asserts the order count equals `n!` for every case; the whole slice replays 798 orders.
- **Commit:** `2cf90dc8b`

**2. [Rule 3 - Blocking] `SessionFlags::bridge_failed` is an insertion-ordered set, and the reply says whether the app is marked**
- **Issue:** the plan names a `BTreeSet`; the golden `bridgeFailedThisSession` order is the TS `Set`'s insertion order. `SessionReply { rev, in_flight, aborted }` also has nothing to say for a bridge-failed call.
- **Fix:** an `IndexSet` (indexmap is already a dependency) with `shift_remove`, and a `bridge_failed: bool` field on `SessionReply`.
- **Commit:** `2cf90dc8b`

**3. [Rule 3 - Blocking] `decide` takes the recorded PICS time and returns the one to record**
- **Issue:** the plan's `decide(prior, observation, ttl_ms) -> UpdateState` cannot make the TTL reuse decision, which needs when PICS last answered, and the TS cache keeps that time apart from the state (and leaves it when a decision records none).
- **Fix:** `decide(prior, prior_pics_at, obs, ttl_ms) -> Decision { state, pics_at }`; the cache stores `pics_at` only when it is `Some`.
- **Commit:** `110e99abc`

**4. [Rule 2 - Missing] `Owner::update_needs_pics`**
- **Issue:** the owner now holds the cache the TS consulted to build its one batched PICS call, so the TS has no way left to know which apps need asking. 89-19's shim needs this answer before it calls PICS.
- **Fix:** `needs_pics` (pure) and `Owner::update_needs_pics`, checked against the recorded `requested` list for every candidate in every case. A case whose client was missing records no call, so every candidate of it is required to need PICS.
- **Commit:** `110e99abc`

**5. [Rule 3 - Blocking] `update_observe` is per app, serde added to the crate**
- **Issue:** the plan's `UpdateObservation` is per app, and the golden `observe` is per pass. The per-app shape is kept (each decision is independent given the pass's PICS outcome), and the replay calls it once per candidate. `PicsInput` carries the pass outcome and this app's branches. The state types derive serde, which `gamelib-steamlib` did not yet depend on.
- **Fix:** `serde` (derive) added to the crate; `Cargo.lock` gains one edge to an already locked crate. No package was installed (T-89-SC).
- **Commit:** `110e99abc`

**6. [Minor] Rev movement and unranked statuses**
- Session and update ops move the owner `rev` only when their observable value changed; ledger calls move none. A status the run's kind does not rank (`error`, `abort`, `extracting`, or a launch word on an install run) passes without moving the rank, so the ledger orders only the forward path.
- `session--native-no-rust-no-push` is recognised by its id (the oracle does not record that no Rust requester was behind the map), as earlier plans recognise host cases.

**Total deviations:** 6 (2 premise or blocking on the plan's shapes, 2 blocking interface additions, 1 missing capability, 1 minor). **Impact:** no plan truth changed; the additions to the plan's interfaces are the PICS time on `decide`, `update_needs_pics`, the `bridge_failed` reply field and the `serde` dependency.

## D-20 filed

| Candidate | File | Copied by Rust |
|-----------|------|----------------|
| a pending-ACF decision leaves an older PICS time beside an ACF-derived target, which the next pass can reuse as a PICS answer | `2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md` | yes (`pics_at: None` leaves the recorded time) |

`updateDone` invalidating the cache whether or not the update completed is recorded by the goldens (`update-done-not-completed-invalidates`) and copied; it is the TS's deliberate behaviour, not a defect.

## Issues Encountered

None open. `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` are the known unrelated failures in `deferred-items.md`; neither was run or touched.

## Known Stubs

None. `ledger.begin_run` has no caller yet by design (D-29: the Rust poll statuses route through it in 89-14, the TS emitters in Phase 90), and `update_needs_pics` has no caller until 89-19; both are public, tested API.

## Threat Flags

None. The crate adds no endpoint, auth path or file access: the new state is in memory and not persisted. Register: T-89-15 (mitigated: max-register tokens; the permutation replay over every golden/session case, mutation-tested), T-89-16 (mitigated: `RunLedger` drops non-current tokens and backward ranks; `late_launching_after_playing_is_dropped`), T-89-SC (no package installed; `Cargo.lock` gained one edge to an already locked crate). A session op ignores an empty appId or one over 64 bytes, so a bad caller cannot grow the registers with arbitrary text.

## Verification

- `cargo test -p gamelib-steamlib`: 34 unit (20 of them `decide` and the cache), `boot_bounds` 6, `field_groups` 4, `golden_persist` 1, `golden_poll_events` 4, `golden_reconcile` 7, `golden_refresh_apply` 3, `golden_resume` 5, `golden_session` 2 (`compared 19 floor 19`, 798 delivery orders), `golden_updates` 1 (`compared 45 floor 45`, 64 decisions), `golden_write_sites` 3, `persist_window` 10, `run_ledger` 12. All green.
- `cargo clippy -p gamelib-steamlib --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamlib --check`: clean.
- Prettier: the `.rs` files are covered by `cargo fmt`; the todo and this file are under `.planning`, which prettier ignores, so no `prettier --check` is carried.
- Not run: the live-app gate (nothing here starts the shell; 89-18 and 89-19 wire the TS side).

## Notes for the next plans

- **89-12 (dispatcher).** `steamlib_session_native { appId, token, op }` maps to `Owner::session_native` (tokens positive; 0 is ignored); `steamlib_bridge_failed { appId, op }` to `Owner::bridge_failed`, whose reply now carries `bridge_failed`. `steamlib_update_observe` is per app (one call per candidate of the pass) with a `PicsInput`, and a new channel (or a field on the pass call) is needed for `Owner::update_needs_pics`, which the TS calls before it makes its batched PICS request. `UpdateState` and `UpdateEstimate` already derive serde in the TS shape; their numbers are `u64`, so the zod schema should be `int().nonnegative()`.
- **89-14 (poll statuses).** Route each poll status through `Owner::run_status`, with `begin_run_with(app_id, RunToken { kind, gen: Slot.gen })` when a poll starts. A `done` closes the run's forward path; the next install, update or launch begins a new run.
- **89-18 (TS session shim).** Give every `Begin` a fresh per-boot token from a monotonic counter and send `End` and `Aborted` with the token of the `Begin` they close. A `set` of an already-held appId sends no `Begin`; a `set` that carries `aborted: true` or a `stop` sends `Aborted`.
- **89-18 (poll flag).** `install_loop.rs` `set_native_in_flight` and `native_in_flight` point at `Owner::native_in_flight`.

## Next

Ready for 89-11.

## Self-Check: PASSED

All created files exist (`session.rs`, `runs.rs`, `updates.rs`, `golden_session.rs`, `golden_updates.rs`, `run_ledger.rs` and the todo); `3bc8975f7`, `2cf90dc8b` and `110e99abc` are reachable from HEAD; `session.rs` holds `pub enum NativeOp`, `runs.rs` holds `pub fn begin_run` and `pub fn begin_run_with`, `updates.rs` holds `STEAM_UPDATE_PICS_TTL_MS: u64 = 600_000` and `pub fn decide`, `run_ledger.rs` holds `late_launching_after_playing_is_dropped`; the two replay lines print with N equal to the floor (`golden session: compared 19 floor 19`, `golden updates: compared 45 floor 45`).
