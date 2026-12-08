---
phase: 95-steam-bridge-install
fixed_at: 2026-12-08T12:00:00Z
review_path: .planning/phases/95-steam-bridge-install/95-REVIEW.md
iteration: 1
findings_in_scope: 5
fixed: 5
skipped: 0
status: all_fixed
---

# Phase 95: Code Review Fix Report

**Fixed at:** 2026-12-08
**Source review:** .planning/phases/95-steam-bridge-install/95-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 5 (WR-02, WR-04, WR-06, WR-07, WR-08)
- Fixed: 5
- Skipped: 0

Round-1 entries marked resolved and the Info findings were not touched. `workflow.use_worktrees` is `false`, so the fixes were edited and committed in this checkout (no temp worktree, no recovery sentinel). Verification ran in this checkout.

## Fixed Issues

### WR-02: The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-steamsvc/src/refresh.rs`, `src-tauri/src/steamsvc_dispatch.rs`, `src-tauri/crates/gamelib-steambridge/src/launch_exe.rs`, `src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs`
**Commit:** 28e1ad921
**Applied fix:** Three parts, per the Rust shutdown contract.
- `ShellBridgeBackfill` now takes a `global()` Registrant (`steam-bridge-backfill`) before queueing the blocking worker and moves it into the worker, so it is held exactly while the worker runs (a panic included) and the exit drain waits for it or names it at the deadline.
- `backfill_launch_targets` checks the shutdown token before its PICS read and before each `.bridge` write. The review's "check a cancellation flag" was not already true of this function; only `resolve_launch_exe` had it.
- `Refresh::backfill_bridge` no longer drops the backfill future when the token wins. It keeps polling the same future for up to `BACKFILL_CANCEL_GRACE` (1.5 s, inside the 3.5 s drain budget), so the lease is released only after the worker ends. A worker that does not stop in the grace is abandoned, the lease goes back anyway (bounded), and the worker's Registrant names it at exit. A read already in flight is bounded by the PICS bulk timeout, not interruptible.
**Tests (fail before, pass after):** `a_backfill_worker_still_running_at_shutdown_keeps_the_lease_until_it_ends` and `a_backfill_worker_that_never_ends_cannot_hold_the_lease_past_the_grace` (`golden_refresh.rs`; the first failed before the change); `a_cancelled_backfill_makes_no_pics_read_and_an_uncancelled_one_does` (`launch_exe.rs`); `the_bridge_backfill_worker_holds_a_shutdown_registrant_until_it_ends` (`steamsvc_dispatch.rs`, did not compile before). `cargo test` on `gamelib-steamsvc` and `gamelib-steambridge` pass, `cargo clippy --all-targets -D warnings` clean on both, `cargo fmt --check` clean on both.

### WR-04: `find_runtime_runner_gaps` reads whole executables into memory

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-steambridge/src/place.rs`
**Commit:** 6bad644b4
**Applied fix:** Both `fs::read` calls now go through `read_capped(path, RUNNER_READ_MAX)` with the crate's 512 MiB `DEFAULT_MAX_BYTES`. The cap applies to the bytes actually read (`take(max + 1)`), so a file that grows after a metadata check cannot slip past it. An over-cap file is unreadable, which the function already answers with "no gaps".
**Tests:** `a_capped_read_refuses_a_file_over_the_cap_and_reads_one_at_it` (failed to compile before) and `a_runner_over_the_read_cap_is_unreadable_not_loaded_whole`. Crate tests, clippy and fmt clean.

### WR-06: The backup-keep rule refuses a legitimate smaller Steam update, so the stale original becomes the restore source and the new dll is lost

**Status:** fixed
**Files modified:** `src-tauri/crates/gamelib-steambridge/src/originals.rs`, `src-tauri/crates/gamelib-steambridge/tests/golden_originals.rs`, `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/originals/deltas.json`
**Commit:** b2d13d026
**Applied fix:** Dropped the `target_len < meta.len()` clause. `is_plausible_pe_file` is now the only "not a real original" test, so a smaller but complete PE replaces the backup. Module and function docs updated; the kept-backup trade-off paragraph is replaced by the WR-06 reasoning. The `originals--backup-existing-differing-backup-overwritten` recording is unchanged: its target is 42 bytes of text, not a PE, so the backup is still kept and the replay result is identical. Only the delta's reason text (`deltas.json`) and the replay's doc comment were rewritten to say the Rust keeps the backup because the target is not a complete PE, not because it is smaller. The case file itself was not edited.
**Not done:** the review's optional "report that the original was not backed up when the backup is kept" was not added. Keeping the backup still returns `Ok(())`; adding a result variant would change the golden-recorded `{ ok: true }` answer and every caller.
**Tests:** `an_existing_backup_is_kept_unless_the_target_is_a_complete_pe` (renamed) gained a smaller-complete-PE case that failed before. All 87 lib tests and the golden suites pass; clippy and fmt clean.

### WR-07: Two TS writers into the bottle still bypass the atomic write, the real-parent check and the placement lock

**Status:** fixed (placement-lock part not done, see below)
**Files modified:** `src/backend/storeManagers/steam/bridge/containedWrite.ts` (new), `src/backend/storeManagers/steam/bridge/originalRestore.ts`, `src/backend/storeManagers/steam/bridge/bridgeConfig.ts`, `src/backend/storeManagers/steam/bridge/__tests__/originalRestore.test.ts`, `src/backend/storeManagers/steam/bridge/__tests__/bridgeConfig.test.ts`
**Commit:** 5362bbedc
**Applied fix:** Took the review's "if it must stay in TS" route. One new helper, `writeFileAtomicallyWithin`, resolves the target's parent with `realpathSync` against the bottle's own `realpathSync` (strictly inside, no `mkdir`), removes a stale temp (a link included), opens the temp `wx`, applies the mode to the open descriptor (`fchmod`), `fsync`s and renames. `originalRestore.ts` uses it with `replace: false` (an existing backup of any kind is refused, as the old `wx` did) and drops its `mkdirSync`; a refusal is a `backup-refused` outcome. `bridgeConfig.ts` uses it with mode 0600 and its existing `.tmp` suffix, so the launch secret is never written through a link and the file stays private.
**Not done:** the Rust `PlacementLock` is in-process Rust state and the TS writers cannot take it. Temp-then-rename keeps each write whole, so the truncated-backup failure is closed, but a DRM restore and a `place_shim` on one bottle can still interleave two whole files. Moving the `.gamelib-orig` write into a Rust channel (the review's first option) would remove that and is a larger change than this fix.
**Tests (failed before):** `bridgeConfig.test.ts` "a planted .tmp link is replaced, its target is never written", "a directory link that leaves the bottle is refused", "a shim directory that is a link out of the bottle is refused" (plus a passing guard for a link at the cfg path); `originalRestore.test.ts` "refuses a dll whose folder is a link out of the bottle and writes nothing outside" and "writes the backup through a temp and leaves none behind, replacing a planted temp link". The `steam` jest tree passes (154 suites), `tsc --noEmit`, eslint and `prettier --check` clean on every path written.

### WR-08: The shared-bottle gate cannot see most Rust production code

**Status:** fixed
**Files modified:** `src/backend/__tests__/sharedBridgeBottleRetired.test.ts`
**Commit:** b9727b82e
**Applied fix:** `cutRustTests` now removes only each `#[cfg(test)]`-decorated item. A small scanner (`endOfRustItem`) finds the item's end at the first `;` or the closing `}` that balances every bracket, skipping comments, strings, raw strings, char literals and lifetimes. An item that never closes throws, so the gate fails loudly rather than cutting to end of file. Verified over the real tree: the gate still finds no hit, and 187,549 Rust lines across 637 files are scanned now.
**Tests:** planted cases for an early `#[cfg(test)]` helper fn, `use`, `impl` (with braces in a string and char literal), `const`, an attributed struct, a nested `mod tests` and a raw-string helper, each followed by a bare-name hit that must fire, and each test-only body holding the name that must not; two test-only items around production code; the unclosed-item throw. Anti-vacuity: `fn run_send_job` (`native_router.rs`) and `fn log_run_failed` (`steaminstall_dispatch.rs`) must be in the scanned text, and a new `RUST_LINES_FLOOR` of 180,000 scanned Rust lines (the old first-`#[cfg(test)]` cut scans about 23,000 fewer, so it fails the floor). The existing file-count floor is unchanged. `prettier --check` and eslint clean.

## Skipped Issues

None.

---

_Fixed: 2026-12-08_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
