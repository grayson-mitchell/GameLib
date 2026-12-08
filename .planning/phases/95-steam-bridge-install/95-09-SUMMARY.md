---
phase: 95-steam-bridge-install
plan: 09
subsystem: steam-bridge
tags: [launch-exe, pics, verdict, golden-replay, dual-writer, rust]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 the crate, BridgeCtx and the stored arm; 95-06 the launch_exe and verdict goldens; 95-07 the scripted InstallCm, strict loader and cm port
provides:
  - gamelib_steambridge::launch_exe (resolve_launch_exe all arms, pick_windows_launch, contain_working_dir, resolve_launch_working_dir, backfill_launch_targets)
  - gamelib_steambridge::verdict (read_bridge_verdict, read_bridge_mode_verdict, set_launch_target)
  - tests golden_launch_exe (59 cases) and golden_verdict (27 cases, 115 steps replayed), with launch_exe/deltas.json and verdict/deltas.json
affects: [95-10, 95-11, 95-12, 96, 97]

actuals:
  tokens: 22000
  tasks: 2
  commits: 2
plan_head_before: e567a5098a0ce3cac7aa7f24b77473cbb4c489b0
plan_head_after: 5aae1ab163d4bc88634a42520ebc4ff77fa4316d

tech-stack:
  added: []
  patterns:
    - "A PICS answer is recorded in .bridge.launchTarget only after it passed the installdir sanitiser and the executable segment refusals"
    - "A replay derives each documented delta's expected value from the recording (entry before the step, recorded fileText minus fabricated entries) and a deltas.json test pins the delta table to the file"
    - "Dual-writer replay: the owner writes a marker value, then the Rust sub-record write runs; every owner key survives and every non-.bridge key is byte-equal, while the recording still shows the TS loss"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/golden_launch_exe.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_exe/deltas.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/verdict/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
    - src-tauri/crates/gamelib-steambridge/src/verdict.rs
    - src-tauri/crates/gamelib-steambridge/src/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/crates/gamelib-steaminstall/src/install.rs
    - src-tauri/crates/gamelib-steaminstall/src/location.rs

key-decisions:
  - "backfill_launch_targets takes the held lease id (ctx, lease_id, app_ids), not (ctx, app_ids): every backfill golden records one steamcm_product_info on the caller's lease and no acquire_open, as the TS took a client it never acquired"
  - "A refused PICS answer (denylisted installdir, .. executable) is never recorded: the TS wrote the raw values first and so replaced a good stored target with one that could never resolve"
  - "The Rust never fabricates a steam_metadata entry (Pitfall 5); set_launch_target for an app with no entry answers false and the backfill does not count it"
  - "set_launch_target counts the 512 bound in code points through the reader's own zod_len_ok, not UTF-16 units"
  - "The nine other verdict writers have no Rust twin yet; golden_verdict names them in DEFERRED_OPS and holds the deferred step count at 24"

requirements-completed: []
---

# Phase 95 Plan 09: Launch-exe resolution, the launch-target write and the verdict replay Summary

**Windows launch-exe resolution in Rust in the TS arm order (offline stored target, anonymous PICS, an already-open session, the stored target), the launch-target write through the `.bridge` sub-record only, the bulk backfill, and replays of 59 launch_exe and 27 verdict goldens including both dual-writer orderings.**

## Performance

- **Tasks:** 2 of 2
- **Files:** 10 (4 created, 6 modified)
- **Commits:** 2 task commits (`3dac393e1`, `5aae1ab16`)

## Accomplishments

- `resolve_launch_exe` runs the recorded arm order and nothing else: offline with a stored target answers it with no CM call; otherwise anonymous PICS (`PICS_TIMEOUT`), a `public_only` or failed answer falls to `acquire_open("user-install")` with the lease in steaminstall's `LeaseGuard`, never a new logon, and the stored target is the last fallback. Every source goes through the installdir sanitiser and the segment refusals, and a `..` executable segment answers `None`.
- `pick_windows_launch` reproduces every recorded entry choice: integer-like launch keys in numeric order (the parsed `Value` sorts `"10"` before `"2"`, so the order is rebuilt), `betakey` entries skipped, `type: default` preferred, own `oslist == windows` preferred, a single untagged entry accepted, a mac or linux tagged entry never taken.
- `contain_working_dir`, `resolve_launch_working_dir` (the goldens record both ops) and `backfill_launch_targets` (one bulk read on a held lease, the bulk timeout, 0 on a failed read or failure envelope, only ids missing a target).
- `verdict::set_launch_target` reads the `.bridge` record, changes `launchTarget` only and writes through `replace_bridge_record`; an identical target writes nothing. `read_bridge_verdict` and `read_bridge_mode_verdict` are the readers the replay (and the stored arm) use.
- `golden_launch_exe` replays all 59 cases and compares answer, channel calls in order (the scripted CM asserts each call), the whole recorded store document, and the `.bridge` write count. `golden_verdict` replays 27 cases (115 steps), pins the TS dual-writer loss as recorded (todo `2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict`) and holds the Rust write to every owner key and every non-`.bridge` key byte-equal.

## Task Commits

1. **Task 1 (tracer): the full arm order replayed from the launch_exe goldens** - `3dac393e1`
2. **Task 2: the `.bridge` sub-record write and the verdict replay with both dual-writer orderings** - `5aae1ab16`

The tracer's automated verify (golden_launch_exe, the whole crate, clippy, fmt) passed end to end before Task 2 began.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] backfill_launch_targets takes a lease id**
- **Found during:** Task 1 (reading the backfill goldens)
- **Issue:** the plan's `backfill_launch_targets(ctx, app_ids)` with one `acquire_open` contradicts all six recorded backfill cases: they hold one `steamcm_product_info` on `lease` 7 and no `steamsvc_session_acquire_open`, and the TS says it "never opens or acquires a session itself".
- **Fix:** signature is `(ctx, lease_id: u32, app_ids: &[String]) -> usize`; the caller (Refresh or sign-in) holds the lease and releases it. The plan's own truth ("on an already-open session", "never opening a logon") holds.
- **Files modified:** launch_exe.rs. **Commit:** `3dac393e1`

**2. [Rule 1 - Bug] A refused PICS answer is not recorded**
- **Found during:** Task 1 (the denylist and `..` executable goldens)
- **Issue:** the TS wrote the raw PICS values to `.bridge.launchTarget` before sanitising, so one denylisted answer replaced a good stored target; the `..` executable (95-06 finding, `launch_exe--executable-with-dot-dot-segments-is-not-contained-today`) answered a path outside the install folder.
- **Fix:** record only after the installdir and executable refusals pass; the `..` executable answers `None`. Documented in `launch_exe/deltas.json` (two cases).
- **Commit:** `3dac393e1`

**3. [Rule 2 - Missing critical functionality] No fabricated metadata entry**
- **Found during:** Task 1 and Task 2 (three backfill cases and `verdict--write-launch-target-fabricates-a-minimal-entry-when-none-exists`)
- **Issue:** the TS fabricated a minimal `steam_metadata` entry for an app with none. A Rust write replacing the whole entry is prohibited (Pitfall 5, and the owner creates entries).
- **Fix:** `set_launch_target` answers `Ok(false)` and writes nothing for an app with no entry; the backfill does not count it. Recorded as deltas in both `deltas.json` files (the replay derives the expected count and store from the recording).
- **Commits:** `3dac393e1`, `5aae1ab16`

**4. [Rule 1 - Bug] The writer's 512 bound counts code points**
- **Found during:** Task 2 (95-06's finding: the TS writer counted UTF-16 units and refused 257 astral characters the reader accepts)
- **Fix:** `set_launch_target` uses the reader's `zod_len_ok`. One step of `verdict--write-launch-target-refusals-leave-the-store-alone` is a delta.
- **Commit:** `5aae1ab16`

**5. [Rule 3 - Blocking] Pieces the replay needs that the plan did not list**
- `contain_working_dir` and `resolve_launch_working_dir` (the launch_exe family records 26 steps of them), `read_bridge_verdict` and `read_bridge_mode_verdict` (89 plus 3 verdict steps), and `set_launch_target` in Task 1's commit (the tracer's persist needs it; Task 2 added its unit tests and the replay). Task 2 is `tdd="true"` but its function existed already, so its tests were written after the function, not red first.
- steaminstall: `LeaseGuard`, `LeaseGuard::new`, `OPEN_SESSION_REASON` and `is_public_only_entry` widened from crate-private to `pub` so the bridge crate reuses them instead of copying (plan key_links name the install ports). No behaviour change.
- `ports::test_support::NoCm` (test-only): the unit tests of `launch_exe.rs` and `ops.rs` had used the real `ServicesInstallCm`, which would now be reached by the anonymous arm.

### Flagged gaps

- **The nine other verdict writers are not replayed.** `golden_verdict` records 24 steps for `writeBridgeScanVerdict`, `clearBridgeScanVerdict`, `writeBridgeDrmVerdict`, `writeBridgeModeVerdict`, `setBridgeNoticeAcknowledged`, `markBridgeLimitedNoticeShown`, `setBridgeIdentityFallback`, `setBridgeSteamApiPrescreen` and `setBridgeUserRoute`. No Rust twin exists and no plan I read names which plan adds each (95-10 writes the scan verdict at place). The test names them in `DEFERRED_OPS` and asserts the deferred count is exactly 24, so the gap cannot grow or close silently; whoever ports a writer must move its steps into the replay.
- The entry is compared as a JSON value, not as recorded bytes: `serde_json::Value` sorts members here (`preserve_order` stays off, 95-07), so member order of the stored entry is not asserted.
- Flagged assumption (spec-less edge probe): the STM-03 edge-coverage row is unclassified and unresolved. This plan's explicit edges are the denylisted installdir, the non-numeric appId, the `..` executable and the failed bulk read, all replayed from goldens; not claimed as a verified edge. STM-03 is not marked complete here (no `REQUIREMENTS.md` in this worktree).

## Known Stubs

None.

## Threat Flags

None. T-95-23 (path join) holds: the installdir sanitiser and segment split apply to every source, the denylist golden is replayed, and an answer is always under the bottle's `steamapps/common`. T-95-24: anonymous read first, `acquire_open` only, `LeaseGuard` releases on every exit; `backfill_launch_targets` never acquires. T-95-25: the write is the `.bridge` sub-record only and the dual-writer replay asserts no other key changes. T-95-26: logs carry app ids and counts only. T-95-SC: no new package.

## Self-Check: PASSED

- FOUND: launch_exe.rs, verdict.rs, golden_launch_exe.rs, golden_verdict.rs, launch_exe/deltas.json, verdict/deltas.json
- FOUND commits: 3dac393e1, 5aae1ab16
- `cargo test -p gamelib-steambridge`, `cargo test -p gamelib-steamlaunch`, `cargo test -p gamelib-steaminstall --lib`, `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` and `cargo fmt --check` all pass (prettier is skipped: the fixture JSON is prettier-ignored, the rest is Rust).
