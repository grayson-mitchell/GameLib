---
phase: 89-steam-library-state
plan: 11
subsystem: steam-library-state
tags: [rust, owner, state-sink, mac-arch, steam-metadata, one-way-frames, golden, steam]
status: complete

requires:
  - phase: 89-06
    provides: golden/mac_arch (31 cases), including the steam_metadata dual-writer ordering
  - phase: 89-01
    provides: golden/poll_events (62 cases, all eight StateEvent kinds)
  - phase: 89-10
    provides: session flags, the run ledger, the update cache and update_invalidate
provides:
  - "gamelib-steampoll host.rs: StateSink (apply, emit_status, native_in_flight), ApplyOutcome, PollRun, PollRunKind; PollHost unchanged"
  - "gamelib-steamlib sink.rs: impl StateSink for Owner, applying all eight StateEvent kinds in process, one arm per kind and no catch-all"
  - "gamelib-steamlib mac_arch.rs: MacArch, mac_arch_check_needed, apply_mac_arch_verdict, seed_known_fix"
  - "metadata.rs: Owner::write_metadata_entry_or_subkeys (dot-path sub-keys in TS spread order, the fabricated base when absent) and remove_metadata_subkey"
  - "owner.rs: OwnerHost::send_frame and report_known_fix, KnownFixReport, KnownFixOp; Owner::send_frame and report_known_fix queue them as ordered effects"
  - "Frames: steamMacArchVerdict [{appId, verdict}] and steamAdoptionState [{appId, adopted, signedIn}]"
affects: [89-12, 89-13, 89-14, 89-15, 89-21]

actuals:
  tokens: 19900
  tasks: 3
  commits: 3
plan_head_before: 961554e942cf4e9599020656eed826818cb2fa76
plan_head_after: c327d6298c5b5fc8d2a7429331f29a4bc9b0e1a2

tech-stack:
  added: []
  patterns:
    - "an outbound frame or report is an ordered Effect in the owner's queue, not a direct host call, so it follows the push it explains whatever thread is draining"
    - "a sink method does its work when called and returns a ready future: an event applied and dropped is still applied, and the push precedes the await the poll's own status follows"
    - "a replay that drops the TS-only emits (the dialog, the adoption status push) and instead derives the frames the owner must send from the event alone, then checks the golden's dialog count equals the number of 32 frames"
    - "a mutation of an arm (the completed push, the forced-windows clear, the Mach-O check; the source/verified key order) fails a named replay"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/src/sink.rs
    - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs
  modified:
    - src-tauri/crates/gamelib-steampoll/src/host.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/metadata.rs
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs

key-decisions:
  - "A frame and a known-fix report are Effects in the owner's queue (Effect::Frame, Effect::KnownFix), so a verdict goes out as push, report, frame in that order even when another thread is draining; a direct host call after edit_existing could overtake the push"
  - "emit_status adopts a poll's run only when its generation is newer than the app's current run (the generations come from one counter); begin_run_with unconditionally would let a late older poll replace the run that superseded it and pass its stale status"
  - "StateSink::apply does the work when called and returns a ready future; the owner has no seq (the polls call it in process), so the TS handler's seq guard is not carried and the replay keeps it only to know which recorded steps the TS consumed"
  - "The owner never writes the TS's separate Mac arch store (D-28): a test lists store_cache after a verdict and a seed and finds only steam_library, steam_metadata and steam_sync"
  - "seed_known_fix takes the TS's knownFixSaysMac32 answer as a bool; the third TS branch that only logs a warning (a verified verdict that disagrees with a curated 32) needs the catalogue's raw value, which the bool does not carry, so it stays TS"
  - "The Rust log for a 32 verdict omits the title the TS paste-ready line carried (T-28-04: appId and counts only)"

patterns-established:
  - "the TS prompt is the frame's listener: a golden dialog:showMessageBox is expected exactly when the frame's verdict is 32"
  - "a retraction is a remove of one sub-key then a set of another, which equals the TS spread that leaves a key out"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "StateSink is in steampoll without touching PollHost, and the owner implements it: apply returns the entry title and, for installed, the Mach-O check answer, after the push; emit_status is ordered by the run ledger; native_in_flight reads the session flags"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_poll_events (apply_has_pushed_the_entry_before_its_future_is_awaited, emit_status_drops_a_late_status_and_a_superseded_run, native_in_flight_reads_the_session_flags); cargo test -p gamelib-steampoll unchanged and green"
        status: pass
    human_judgment: false
  - id: D2
    description: "The Mac arch group: mac_arch_check_needed reproduces the six-row truth table; apply_mac_arch_verdict writes steam_metadata sub-keys in TS order (fabricated base when absent), pushes the entry, reports the known fix and sends the frame; seed_known_fix seeds and retracts; mac_arch is written only by these ops"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_mac_arch (golden mac_arch: compared 31 floor 31; swapping the mac_arch_source and mac_arch_verified write order failed it)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test field_groups#mac_arch_ops_touch_only_mac_arch_key (600 rounds)"
        status: pass
    human_judgment: false
  - id: D3
    description: "All of golden/poll_events replays through StateSink::apply: reply, entry, emits, frames, known-fix reports and the bytes of steam_library, steam_sync and steam_metadata equal the TS handler's for every case, all eight kinds, with the two named truncation deltas checked against an independent reference"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_poll_events (golden poll_events: compared 62 floor 62; dropping the completed-update push, the forced-windows clear and the Mach-O check each failed it)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The bridge-bottle rows (forcedWindows on bridge, bridgeUninstalled) are pinned by these goldens only; their live proof waits for 95-97 (D-15)"
    requirement: STM-01
    verification: []
    human_judgment: true
    rationale: "D-15: the live bridge-bottle behaviour is proved in phases 95-97, not here"

duration: 80 min
completed: 2026-11-29
---

# Phase 89 Plan 11: Mac arch group and the in-process StateSink Summary

**The owner now stands in for the whole Phase 80 TS handler: `impl StateSink for Owner` applies all eight poll events in process through the field-group ops, the Mac arch verdict is written in Rust (entry and `steam_metadata` sub-keys) and announced by one frame, and all 62 `golden/poll_events` and all 31 `golden/mac_arch` cases replay byte for byte.**

## Performance

- **Duration:** about 80 min (the start time was not captured at the start of the run; the first commit landed 14:52 and the last about 15:10, after a long first-compile and the polls' own suite)
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 3 created, 9 modified, all under `src-tauri/crates/gamelib-steamlib` and `gamelib-steampoll`

## Accomplishments

- **The trait (`host.rs`).** `StateSink` with `apply(ev) -> BoxFuture<ApplyOutcome>`, `emit_status(run, args)` and `native_in_flight(app_id)`, plus `ApplyOutcome { title, mac_arch_check }`, `PollRun { kind, gen }` and `PollRunKind`. `PollHost` is untouched and no poll path changed (89-14 switches them). `bridge_authoritative` is not carried; the crate never reads it.
- **The sink (`sink.rs`).** One arm per `StateEvent` kind, no `_ =>`. `installed` -> `install_set` and the Mach-O check on the owner host's platform; `installIncomplete` -> `resume(MarkIncomplete)`; `updateDone` -> `update_invalidate`, then the existing entry pushed when `completed`; `uninstalled` -> `install_survivor` or `install_clear`; `bridgeUninstalled`; `forcedWindowsViaBottleCleared` -> the sub-key clear 89-09 wrote; `macArchVerdict` -> `apply_mac_arch_verdict`; `adoptionState` -> one `steamAdoptionState` frame with no ack, retry or outbox. `emit_status` drops a status of a superseded run or one ranked below what its run already reported.
- **The Mac arch group (`mac_arch.rs`).** `mac_arch_check_needed` is the TS truth table over `steam_metadata`. `apply_mac_arch_verdict` writes `mac_arch`, `mac_arch_source: 'macho'`, `mac_arch_verified: true` as dot-path sub-keys in that order on an existing entry (the fabricated `{art_cover, art_square, extra:{reqs:[]}}` base plus the keys when absent), then the entry's `mac_arch` and its push, then the known-fix report (remove on a contradicted curated 32, add on 32), then the `steamMacArchVerdict` frame. An absent library entry skips the push, logs once by appId, and still reports and frames. `seed_known_fix(app_id, says_mac32)` seeds, leaves an already-seeded app alone, and retracts an unverified seed to `unknown`.
- **Goldens.** `golden mac_arch: compared 31 floor 31`; `golden poll_events: compared 62 floor 62`. Each step compares the entry, the metadata entry, emits, frames, reports and the sha of all three store files. `verdict-then-ts-metadata-rmw` and `ts-metadata-rmw-read-before-verdict-loses-verdict` replay the recorded TS read-modify-write against the Rust verdict, so the dual-writer hazard is pinned in both orders.
- **Mutation checks.** Swapping the `mac_arch_source` and `mac_arch_verified` write order failed `golden_mac_arch`; dropping the completed-update push, the forced-windows clear and the Mach-O check each failed `golden_poll_events`. Each was reverted.

## Task Commits

1. **Task 1 (tracer): StateSink in steampoll, and `installed` applied through it on the owner** - `8640ccf02` (feat). Tracer gate: `<verify>` re-run, green (`cargo test -p gamelib-steamlib --test golden_poll_events`, `cargo test -p gamelib-steampoll`, clippy and fmt clean).
2. **Task 2: the Mac arch group, the verdict apply and golden/mac_arch** - `1491aa45c` (feat)
3. **Task 3: every StateSink arm, the adoption frame, and all of golden/poll_events through the trait** - `c327d6298` (feat)

**Plan metadata:** the docs commits that follow this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `emit_status` does not call `begin_run_with` unconditionally**
- **Found during:** Task 1
- **Issue:** the plan maps a `PollRun` to a token "through `begin_run_with`". `begin_run_with` replaces the app's current run whenever the token differs, so a late status from an older poll would replace the newer run that superseded it and then pass its own rank check, which is the C-WR-01 shape the ledger exists to stop.
- **Fix:** the run is adopted only when its generation is newer than the current run's (the polls' generations come from one counter); an older one is offered to `status`, which drops it because its token is no longer current. `emit_status_drops_a_late_status_and_a_superseded_run` covers it.
- **Files modified:** `sink.rs`
- **Commit:** `8640ccf02`

**2. [Rule 3 - Blocking] The frame and the report are queued effects, not direct host calls**
- **Found during:** Task 1
- **Issue:** the plan names `OwnerHost::send_frame` and `report_known_fix`. Called straight after `edit_existing`, they could reach the shell before the push when another thread was draining the queue, which breaks "push, then report, then frame".
- **Fix:** `Effect::Frame` and `Effect::KnownFix` join the queue (so an op passes them as `extra` effects after its push), with public `Owner::send_frame` and `report_known_fix` for callers outside an op. `OwnerHost`'s two methods are required (no default), so the shell host in 89-13 cannot forget them. `kick` became `pub(crate)`.
- **Files modified:** `owner.rs`
- **Commit:** `8640ccf02`

**3. [Rule 2 - Missing] `Owner::remove_metadata_subkey`**
- **Found during:** Task 2
- **Issue:** the seed's retraction is `{...rest, mac_arch: 'unknown'}` with `mac_arch_source` left out. A dot-path write cannot leave a key out.
- **Fix:** `Metadata::remove_subkey` and `Owner::remove_metadata_subkey`, then the `mac_arch` set; the result equals the TS spread (the golden retraction case passes byte for byte).
- **Files modified:** `metadata.rs`
- **Commit:** `1491aa45c`

**4. [Rule 1 - Premise] `seed_known_fix` cannot reproduce the TS's verified-disagreement warning**
- **Found during:** Task 2
- **Issue:** `seedMacArchFromKnownFix` has a third branch that writes nothing and only logs a warning when the Mach-O verdict is verified non-32 but the curated fix says 32. The answer it needs is the catalogue's raw `macArch`, and the plan's `seed_known_fix(app_id, says_mac32)` carries only the post-gate bool.
- **Fix:** left to the TS caller (it holds the catalogue until Phase 90). The write, the propagate and the retraction are the owner's, and the golden `seed-known-fix-verified-no-write` case (nothing written) passes.
- **Commit:** `1491aa45c`

**5. [Rule 3 - Blocking] `verify-*` goldens replay as check, recorded probe reply, apply**
- **Found during:** Task 2
- **Issue:** `verifyMacArchGroundTruth` is TS glue around the probe, so there is no single Rust op to call. The manifest floor counts all 31 cases and the plan requires `N == M`.
- **Fix:** the five `verify-*` cases replay as `mac_arch_check_needed`, then the golden's recorded probe reply, then `apply_mac_arch_verdict`, and the check is asserted equal to whether the golden recorded a probe call at all, so the composition cannot drift.
- **Commit:** `1491aa45c`

**6. [Rule 1 - Bug] The old replay's seq guard was coarser than the TS's**
- **Found during:** Task 3
- **Issue:** the 89-07 replay kept one last-seq per appId for every kind except `bridgeUninstalled`. The TS handler keys the install-state kinds by appId and every other kind by (appId, kind).
- **Fix:** the replay uses the handler's real key (`guard_key`).
- **Commit:** `c327d6298`

### D-10 / D-27 / D-04 differences, checked rather than skipped

| Difference | Why | How the replay checks it |
|------------|-----|--------------------------|
| the golden `dialog:showMessageBox` is not an owner emit | the i386 prompt stays TS (D-04); the frame starts it | a dialog appears in the golden exactly when the owner's `steamMacArchVerdict` frame says `32` |
| the golden `steamAdoptionStatusChanged` and `steampoll_adoption_unwatch` are not owner effects | the adoption record and page status are Phase 90 state (D-27) | one `steamAdoptionState` frame per event, derived from the event alone; the entry, rev and files are untouched |
| the golden known-fix report `enabled` flag | the shell owns the `shareDetectedFixes` check (T-89-17) | appId, key, op and detector are compared |
| the two truncation cases in `deltas.json` | D-08 | the TS state truncated by an independent reference, and the bytes must differ from the TS bytes |

**Total deviations:** 6 (2 bugs in the plan's shape, 2 blocking interface changes, 1 missing capability, 1 premise). **Impact:** no plan truth changed. The additions to the plan's interfaces are `Effect::Frame` / `Effect::KnownFix`, `Owner::send_frame` / `report_known_fix`, `remove_metadata_subkey` and `pub(crate) clear_forced_windows`.

## Issues Encountered

None open. `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` are the known unrelated failures in `deferred-items.md`; neither was run or touched.

## Known Stubs

None. `Owner::send_frame` and `report_known_fix` have no shell implementation until 89-13, and `StateSink` has no poll caller until 89-14; both are public, tested API.

## Threat Flags

None. No endpoint, auth path or new file access: the crate writes the library and `steam_metadata` it already wrote, and sends two frames over the existing sidecar channel. Register: T-89-17 (mitigated: `KnownFixReport` carries appId, key, op and detector only; whether it leaves the machine stays the shell's `shareDetectedFixes` check in 89-13), T-89-18 (mitigated: dot-path sub-key writes in the TS spread order; `verdict-then-ts-metadata-rmw` and the read-before case replay byte for byte), T-89-SC (no package installed). The Rust log for a verdict carries the appId and the verdict only, never the title the TS line carried.

## Verification

- `cargo test -p gamelib-steamlib`: 34 unit, `boot_bounds` 6, `field_groups` 5 (incl. `mac_arch_ops_touch_only_mac_arch_key`), `golden_mac_arch` 5 (`compared 31 floor 31`), `golden_persist` 1, `golden_poll_events` 8 (`compared 62 floor 62`), `golden_reconcile` 7, `golden_refresh_apply` 3, `golden_resume` 5, `golden_session` 2, `golden_updates` 1, `golden_write_sites` 3, `persist_window` 10, `run_ledger` 12. All green.
- `cargo test -p gamelib-steampoll`: unchanged and green (run after Task 1; `host.rs` has not changed since).
- `cargo clippy -p gamelib-steamlib -p gamelib-steampoll --all-targets -- -D warnings` and `cargo fmt ... --check`: clean.
- Acceptance greps: `pub trait StateSink` and `pub struct ApplyOutcome` once each in `host.rs`; `git grep -n 'mac-arch' -- src-tauri/crates/gamelib-steamlib/src` returns nothing (D-28); `sink.rs` has eight `StateEvent::` arms and no `_ =>`.
- Prettier: the `.rs` files are covered by `cargo fmt`; this file is under `.planning`, which prettier ignores, so no `prettier --check` is carried.
- Not run: the live-app gate (nothing here starts the shell; 89-13 wires the shell host, 89-14 the polls, 89-15 the TS listeners).

## Notes for the next plans

- **89-12 (dispatcher).** Ops to expose: `mac_arch_check_needed(appId, source, platform)`, `apply_mac_arch_verdict(appId, verdict)` (verdict is `"32"` or `"64"`; `MacArch::parse` returns `None` for anything else) and `seed_known_fix(appId, saysMac32)`. The owner op reply is an `OpReply`.
- **89-13 (shell host).** Implement `OwnerHost::send_frame` (the two channels above, one-way, no ack) and `report_known_fix` (gate on the user's `shareDetectedFixes` and hand the report to the known-fix client with that flag as `enabled`, as the TS `reportDetectedFix` call did, fire and forget).
- **89-14 (polls).** Switch the polls from `PollHost::state_event` to `StateSink::apply`; `Continuation::resolve` and `wants_mac_arch_probe` read `ApplyOutcome` instead of `AckReply`. A poll's status goes through `emit_status` with its slot generation.
- **89-15 (TS listeners).** `steamMacArchVerdict` starts `promptI386Recovery` on `32` (the prompt and its reinstall stay TS); `steamAdoptionState` does what the old handler's `adoptionState` branch did (`clearAndUnwatchPendingAdoption` when adopted, else `noteAdoptionSignedIn`).

## Next

Ready for 89-12.

## Self-Check: PASSED

All created files exist (`sink.rs`, `mac_arch.rs`, `golden_mac_arch.rs`); `8640ccf02`, `1491aa45c` and `c327d6298` are reachable from HEAD; `host.rs` holds `pub trait StateSink` and `pub struct ApplyOutcome`, `sink.rs` holds `impl StateSink for Owner`, `field_groups.rs` holds `mac_arch_ops_touch_only_mac_arch_key`; the replay lines print with N equal to the floor (`golden mac_arch: compared 31 floor 31`, `golden poll_events: compared 62 floor 62`).
