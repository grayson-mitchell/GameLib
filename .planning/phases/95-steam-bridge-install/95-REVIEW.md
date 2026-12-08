---
phase: 95-steam-bridge-install
reviewed: 2026-12-08T10:45:00Z
depth: standard
files_reviewed: 63
files_reviewed_list:
  - meta/bridgeCensus.ts
  - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/originals.rs
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/ports.rs
  - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/originals/deltas.json
  - src-tauri/crates/gamelib-steambridge/tests/golden_originals.rs
  - src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/deltas.json
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/install_location--bridge-find-per-game-without-manifest.json
  - src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location/install_location--bridge-find-shared-bottle-manifest-is-never-found.json
  - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
  - src-tauri/src/ipc_contract.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/steamlib_dispatch.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/backend/__tests__/dialogOptionForwarding.test.ts
  - src/backend/__tests__/oracle/steamInstallLocation.oracle.test.ts
  - src/backend/__tests__/sharedBridgeBottleRetired.test.ts
  - src/backend/__tests__/steamLibChannelParity.test.ts
  - src/backend/__tests__/steamLibShimSchedule.test.ts
  - src/backend/__tests__/steamServicesShimSchedule.test.ts
  - src/backend/__tests__/tauriShellSource.test.ts
  - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src/backend/storeManagers/steam/__tests__/bridgeBottle.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeBottleLifecycle.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeRemovalSafety.test.ts
  - src/backend/storeManagers/steam/__tests__/bridgeWineTools.test.ts
  - src/backend/storeManagers/steam/__tests__/library.installRoot.test.ts
  - src/backend/storeManagers/steam/__tests__/library.installedMap.test.ts
  - src/backend/storeManagers/steam/__tests__/library.macArch.test.ts
  - src/backend/storeManagers/steam/__tests__/library.test.ts
  - src/backend/storeManagers/steam/__tests__/removeCopies.test.ts
  - src/backend/storeManagers/steam/bottle.ts
  - src/backend/storeManagers/steam/bridge/__tests__/originalRestore.test.ts
  - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
  - src/backend/storeManagers/steam/bridge/drm/__tests__/drmRestore.test.ts
  - src/backend/storeManagers/steam/bridge/drm/__tests__/drmScanExe.test.ts
  - src/backend/storeManagers/steam/bridge/drm/__tests__/stageDrmBottle.test.ts
  - src/backend/storeManagers/steam/bridgeBottle.ts
  - src/backend/storeManagers/steam/bridgeBottleLifecycle.ts
  - src/backend/storeManagers/steam/bridgeInstallState.ts
  - src/backend/storeManagers/steam/bridgeWineTools.ts
  - src/backend/storeManagers/steam/gameBridgeLaunch.ts
  - src/backend/storeManagers/steam/gameInstallBridge.ts
  - src/backend/storeManagers/steam/library/acfState.ts
  - src/backend/storeManagers/steam/library/installRoot.ts
  - src/backend/storeManagers/steam/library/installedMap.ts
  - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.refresh.test.ts
  - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.test.ts
  - src/backend/storeManagers/steam/mirror/libraryShims.ts
  - src/backend/storeManagers/steam/session/__tests__/refreshShim.test.ts
  - src/backend/storeManagers/steam/uninstallBridge.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/sidecarTransport.ts
  - src/frontend/screens/Settings/sections/WinetricksSettings/visibility.ts
findings:
  critical: 0
  warning: 5
  info: 7
  total: 12
  necessity: 1
status: issues_found
---

# Phase 95: Code Review Report (Round 2)

**Reviewed:** 2026-12-08
**Depth:** standard
**Files Reviewed:** 63
**Status:** issues_found

## Summary

This is the round-2 review of the gap-closure plans 95-16 to 95-22 (diff base `2dd17ce45`, the round-1 report commit). `necessity-review.md` was read. One necessity finding (IN-07) is recorded.

Both round-1 criticals are fixed in the Rust crate. Every production write in `gamelib-steambridge` now goes through `originals::write_file_atomically` (a same-directory temp created with `create_new`, synced and renamed). The only writers are `place.rs:1174`, `place.rs:1468`, `originals.rs:324` (the backup) and `originals.rs:372` (the restore); a grep for `fs::copy`, `fs::write`, `File::create` and `rename` over the crate's non-test code finds no other. Each write is preceded by `parent_is_within_bottle`, which resolves the target's parent with `contained_real` and requires it strictly inside the bottle's real path (`place.rs:551-561`, `1159`, `1299`; `originals.rs:311`, `359`). The leaf symlink check now lives inside `backup_original_before_overwrite` and `restore_original_if_backed_up`. A per-bottle `PlacementLock` serialises placements. The withhold is two-pass. Each `steambridge` op holds a shutdown Registrant, and `quitting()` checks sit before each write. Both channels are in `LONG_RUST_CHANNELS`. No production code path in the Rust crates or in the TS bridge-bottle resolvers still looks up the bare `GameLibSteamBridge` bottle. `steamlib_bridge_uninstalled` is removed from `ipc_contract.rs`, `rust_dispatch.rs`, `steamlib_dispatch.rs`, `rustInvoke.ts` and `sidecarTransport.ts` with no dangling reference. The crate `OPS` entry stays on purpose, and the tests were updated.

What remains is narrower:
- **Backup-keep rule (WR-06):** the CR-01 backup-keep rule also refuses a legitimate Steam update that ships a smaller `steam_api(64).dll`.
- **TS write paths (WR-07):** two TS write paths were not brought under the atomic write, the real-parent check or the lock.
- **Gate (WR-08):** the new "no bare bottle" gate is blind over much of the Rust source.
- **Open round-1 items:** these were out of the gap scope and are unchanged.

Checked and found sound:
- **PlacementLock:** the waiter blocks only on a holder that is bounded (file reads, a 512-PE cap). A panic releases the lock through `Drop`, and `catch_unwind` in `ops::dispatch` keeps that path live. Different bottles never wait on each other. The unbounded wait is IN-06, not a defect.
- **Registrant:** a Registrant held across `resolve_launch_exe`'s PICS reads is the contract's overrun path. The drain waits for its budget, then abandons the op and names it.
- **Withhold pass 1:** probing every target first fixes the WR-05 case.

## Round-1 findings

| ID | Round-1 title | Status |
|----|---------------|--------|
| CR-01 | A partial shim copy makes the next placement overwrite the game's `.gamelib-orig` backup with the broken shim | resolved. See below. |
| CR-02 | Symlink and containment defence is leaf-only, so a directory symlink inside the bottle redirects writes outside it | resolved for the Rust crate. See below. The TS writers that remain are WR-07. |
| WR-01 | `steambridge_*` ops skip the Rust shutdown contract and write files with no Registrant | resolved. See below. |
| WR-02 | The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease | still open. `refresh.rs` and `steamsvc_dispatch.rs` are unchanged by this round. |
| WR-03 | `steambridge_resolve_launch_exe` can exceed the generic 60 s rustInvoke ceiling, and the channel is documented as a file read | resolved. See below. |
| WR-04 | `find_runtime_runner_gaps` reads whole executables into memory | still open. `place.rs:608` and `624` still call `fs::read(exe)` and `fs::read(original)` with no size cap. |
| WR-05 | `withhold` restores targets one by one and can leave a mixed state on failure | resolved. See below. |
| IN-01 | DRM stamp scans use the unresolved exe path although the module doc says only the contained real path is opened | still open. `drm_stamp.rs:204-214` is unchanged. |
| IN-02 | CLI and census edges | still open. The CLI is unchanged. The census change in `meta/bridgeCensus.ts` is only the bottle-name predicate. |
| IN-03 | Error text returned to TS echoes the raw exe path and bottle name | still open, narrowed. The new 95-16 refusals name no path. `place.rs:672-675` and `place.rs:1149-1152` still echo the exe and dll path. |

Where the resolved fixes live:

- **CR-01:** `originals.rs:174-200` is the atomic helper. It removes a stale temp, including a link, before `create_new`, and it renames only after `sync_all`. `originals.rs:268-330` is the guarded backup. It keeps a regular non-shim backup when the target is byte-identical to it, smaller than it or not a complete PE. It re-runs the shim check immediately before the write. `place.rs:683-748` is the per-bottle lock, taken after the guards and held to the end of the DRM stamp. The new keep rule has its own defect, WR-06.
- **CR-02:** `originals.rs:149-165` is `parent_is_within_bottle`, built on `gamelib_scan::contain::contained_real`. That function canonicalises both the parent and the bottle. It rejects the root itself and any non-`Normal` component, so a legitimately symlinked `Bottles` directory still passes. It is applied at `place.rs:1159` (runtime-loaded), `place.rs:1299` (imported), `place.rs:551-561` (withhold pass 1) and inside `backup_original_before_overwrite` and `restore_original_if_backed_up`.
- **WR-01:** `ops.rs:71-79` refuses once the token is cancelled, then holds a `steambridge` Registrant for the op, a panic included. `steambridge_dispatch.rs:60` passes `global().clone()`, which shares the app-wide `Arc`. `quitting()` is checked at `place.rs:739`, `1140` and `1457`, and in `withhold` between the probe pass and the restore pass. `launch_exe.rs` skips a PICS read, a lease read and the `.bridge` write once the token is cancelled.
- **WR-03:** `sidecarRpc.ts:431-437` adds both channels to `LONG_RUST_CHANNELS`. The doc comments in `sidecarTransport.ts` no longer call either a bounded file read.
- **WR-05:** `place.rs:530-597` probes every target (symlink, parent containment, restorable backup) before restoring any. Pass 2 restores each target atomically. A real I/O failure in the middle of pass 2 can still leave a partial restore, and the doc says so.

## Warnings

### WR-02: The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease

**File:** `src-tauri/crates/gamelib-steamsvc/src/refresh.rs:497-514`, `src-tauri/src/steamsvc_dispatch.rs:518-531`
**Issue:** Unchanged from round 1. `backfill_bridge` races `backfill.backfill(...)` against `token.cancelled()`. When the token wins, the future is dropped but the `spawn_blocking` task keeps reading PICS and writing `.bridge` records. `with_lease` meanwhile releases the lease, so the worker uses a released lease. The worker holds no Registrant.
**Fix:** Have the worker check a cancellation flag or hold a Registrant clone. Keep the lease until the worker finishes, bounded.

### WR-04: `find_runtime_runner_gaps` reads whole executables into memory

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:608, 624`
**Issue:** Unchanged from round 1. `fs::read(exe)` and `fs::read(original)` have no size cap, while the rest of the crate streams or caps at 512 MiB.
**Fix:** Stream in overlapping chunks, or check `metadata().len() <= DEFAULT_MAX_BYTES` before reading.

### WR-06: The backup-keep rule refuses a legitimate smaller Steam update, so the stale original becomes the restore source and the new dll is lost

**File:** `src-tauri/crates/gamelib-steambridge/src/originals.rs:298-309` (doc `266-267`); consequences at `src-tauri/crates/gamelib-steambridge/src/place.rs:1347-1369`, `1460-1467`
**Issue:** When a regular, non-shim `.gamelib-orig` exists and the target is a different non-shim file, `backup_original_before_overwrite` keeps the old backup and returns `Ok` if `target_len < meta.len()`. The caller then overwrites the target with the shim. The only copy of the new file is destroyed.

The target is a legitimate game original in this case: Steam updated the game's `steam_api(64).dll` and the new SDK build is smaller than the old one. This is a downgrade, a trimmed build or a different SDK. Nothing marks the target as a truncated shim.

Consequences, traced through `place_imported`:
- `.gamelib-orig` now holds the previous version's dll.
- `dll_versions` (`place.rs:1356-1363`) is read from that stale backup on every later placement, because the target is now a shim. The coverage verdict and the required interface versions are computed from the old dll, not the one the updated game ships.
- A withhold, or any restore, puts the old dll back over the updated game's. That is a version downgrade of a game file.
- The persisted fingerprint is the new original's. The next launch sees a fingerprint mismatch (`backup_fingerprint_changed`) and rescans once. It then re-records the stale backup's fingerprint, so the stale state becomes stable.

The `target_len < backup_len` clause exists to catch a truncated shim prefix from an interrupted placement. After 95-16 that state cannot be produced: the target is only ever replaced by `rename` of a completed temp, and a crashed write leaves a `.gamelib-tmp` file, never a truncated target. `is_plausible_pe_file` already catches truncation through section raw extents. The documented trade-off ("a genuine Steam update that ships a smaller `steam_api` leaves the older original") is therefore paid for a guard against a state that no longer arises.

**Fix:** Drop the `target_len < meta.len()` clause and keep only `!is_plausible_pe_file(target)` as the "not a real original" test. Alternatively, keep the backup only when the target is a byte-prefix of the built shim, which is the one truncation that matters. That check needs the shim path passed in. Update `originals--backup-existing-differing-backup-overwritten` and its delta accordingly. When the backup is kept, the placement should also report that the original was not backed up, rather than silently going on.

### WR-07: Two TS writers into the bottle still bypass the atomic write, the real-parent check and the placement lock

**File:** `src/backend/storeManagers/steam/bridge/originalRestore.ts:267-276` (`restoreBridgeSteamApiOriginals`); `src/backend/storeManagers/steam/bridge/bridgeConfig.ts:185-215, 253-256` (`writeBridgeConfig`)
**Issue:** Neither file was touched by 95-16, and neither is covered by its guarantees.

1. `originalRestore.ts` writes `<dll>.gamelib-orig` with `writeFileSync(backup, bytes, { flag: 'wx' })`, after `mkdirSync(dirname(backup), { recursive: true })`.
   - The write is not atomic. A quit, a crash or ENOSPC mid-write leaves a truncated backup.
   - `backupPathState` and `probeOriginalBackup` only test regular and not-shim, so a truncated backup then reads as `already-backed-up` and `restorable`. It is never repaired. A later withhold or restore copies the truncated file over the game's dll. This is the CR-01 failure again, through the other writer.
   - Containment is lexical (`isContainedWithin`, `relative()`) and `mkdirSync` follows directory links. A directory link inside the bottle redirects the write and the `mkdir` outside it. This is the CR-02 failure again.
   - It takes no part in `PlacementLock`, so a DRM restore and a `place_shim` for one bottle can interleave.
2. `bridgeConfig.ts` guards the exe and shim paths lexically and then calls `writeFileSync(tmpPath, content, { mode: 0o600 })` and `chmodSync(tmpPath, 0o600)` with no `wx`. A `gamelib_bridge.cfg.tmp` link planted beside the exe, or a directory link in the path, makes both calls act on the link target, which can be outside the bottle. The file carries the launch `secret=`.

The threat is the one T-95-27 names: a game in the Wine bottle can create symlinks.

**Fix:** Do the `.gamelib-orig` write in the Rust crate through `write_file_atomically` with `parent_is_within_bottle`, under the placement lock, and have TS call it. If it must stay in TS, write to a temp opened with `wx`, `fsync`, then `rename`, and resolve the target's parent with `realpathSync` against the bottle's `realpathSync` before any `mkdir` or write. In `bridgeConfig.ts`, open the temp with `wx` after removing a stale entry, as `write_file_atomically` does, and apply the same real-parent check.

### WR-08: The shared-bottle gate cannot see most Rust production code

**File:** `src/backend/__tests__/sharedBridgeBottleRetired.test.ts:88-92` (`cutRustTests`) and the Rust half of the scan
**Issue:** The gate is the only enforcement of "no code path looks up the bare bottle" for Rust. It cuts every `.rs` file at its first `#[cfg(test)]` line, whatever that line decorates. In 40 of the 611 files it scans, the first `#[cfg(test)]` is a test-only helper, `use`, `impl` or `const` followed by production code, not `mod tests`. Roughly 23,000 lines after those points are never scanned. Examples:
- `src-tauri/src/native_router.rs:89` (`#[cfg(test)] impl NativeCtx`; production items such as `NativeFuture`, `run_send_job` and `invalid_args` follow)
- `src-tauri/src/steaminstall_dispatch.rs:252` (a test-only `helper_output`; `log_run_failed`, `probe_spec` and `open_store` follow, of 2,039 lines)
- `src-tauri/src/store_dispatch.rs:707`
- `src-tauri/crates/gamelib-steamcm/src/lib.rs:15` (of 567)
- `src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs:10` (of 1,255)

I grepped the same trees for the bare literal and found no hit today, so the code is clean. The gate would still not catch a regression there, and its anti-vacuity checks only prove that a few named files were read.
**Fix:** Cut only at a `#[cfg(test)]` that is followed (ignoring other attributes) by `mod <ident>`, or strip balanced `#[cfg(test)]` items instead of truncating. Add a planted case with an early `#[cfg(test)] fn helper() {}` followed by a bare-name hit, so the gate has to fail on it.

## Info

### IN-01: DRM stamp scans use the unresolved exe path although the module doc says only the contained real path is opened

**File:** `src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs:204-214`
**Issue:** Unchanged from round 1. `stamp_for` passes the plain exe path to `detect_exe_steam_drm` and `read_file_effective_arch`. The results are a boolean and an arch, so the impact is small.
**Fix:** Pass the `contained_real` path to both calls, or soften the module doc.

### IN-02: CLI and census edges

**File:** `src-tauri/crates/gamelib-steambridge-cli/src/main.rs:440, 447`; `meta/gamelibSteambridgeCli.ts:196-214`
**Issue:** Unchanged from round 1. `serde_json::to_string(...).unwrap_or_default()` exits 0 with an empty line on a serialisation failure. The TS spawn passes the whole argument as one argv string, with no timeout.
**Fix:** Exit 2 with a fixed word on a serialisation error. Pass the argument on stdin, or add `timeout` to `spawnSync`.

### IN-03: Error text returned to TS echoes the raw exe path and bottle name

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:663-666, 672-675, 1149-1152`
**Issue:** Still open, narrowed by 95-16: the new refusals name no path. These guard and runtime-loaded refusals still echo the game exe or dll path and the raw bottle name in the `error` member. `gameBridgeLaunch.ts` logs that text verbatim.
**Fix:** Return a fixed phrase, or log only `status` on the TS side.

### IN-04: A quit between two runtime-loaded dlls leaves the batch half placed and reports an error

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:1138-1142`
**Issue:** `place_runtime_loaded` checks `quitting()` at the top of each iteration of the copy loop. A quit after the first dll's backup and copy returns `PlaceResult::error("GameLib is quitting...")`. The first dll is then a shim with its backup, the second is untouched, and no verdict or `shimPaths` are returned. The `withhold` doc says a cancel "never splits the batch", and the same property is not held here. Each write is atomic and the next placement is idempotent, so nothing is corrupted, and the process is exiting. The state is a mixed one that the persisted verdict does not describe until the next launch.
**Fix:** Check once before the loop and not between iterations, as `withhold` does between its two passes. Or finish the batch once it has started, since each write is atomic and bounded.

### IN-05: Wording and doc comments still describe a shared bridge bottle

**File:** `src/backend/storeManagers/steam/library/acfState.ts:52-54`; `src/backend/storeManagers/steam/library/installRoot.ts:16, 118, 161`; `src/backend/storeManagers/steam/bridgeBottleLifecycle.ts:573`; `src/backend/storeManagers/steam/gameEngineDialogs.ts:157`; `src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts:434`
**Issue:** The 95-22 wording sweep missed these. The doc comments still say "the single dedicated bridge bottle (GameLibSteamBridge)" and "Creates the dedicated, SHARED bridge bottle". The two user-facing strings (`gamelib:steam.engine.sharedBottle`) say "installed in GameLib's shared bridge bottle... Uninstall and reinstall it to give it its own bottle". That text is shown for `shared-bottle` and for `bottle-busy` (another game is running). No bridge title can be in a shared bridge bottle any more, because `findBridgeInstallBottle` only answers the per-game bottle. A busy-bottle refusal therefore tells the user to reinstall for a cause that does not apply.
**Fix:** Reword the comments. Give the user-facing message a bottle-busy variant that says another game is running in the bottle, and keep the shared wording only for the non-bridge stores that can have it.

### IN-06: `PlacementLock::acquire` waits with no timeout and does not see a quit

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:704-715`
**Issue:** A waiter blocks in `freed.wait` until the holder finishes. The waiter holds a rustInvoke worker thread and a `steambridge` Registrant while it waits, and it does not look at the shutdown token until after it acquires. The holder is bounded (file reads and a 512-PE walk), so this is not a defect today. If the holder is stuck on a slow or hung volume, every waiter for that bottle is stuck with it until the drain budget abandons them.
**Fix:** Use `wait_timeout` in a loop, and return a "quitting" result when `ctx.shutdown.token().is_cancelled()` while waiting.

### IN-07: Generality without instantiation, the `steamlib_bridge_uninstalled` crate op kept for a caller that does not exist

**File:** `src-tauri/crates/gamelib-steamlib/src/dispatch.rs:49, 554-559`
**Category:** necessity
**Issue:** 95-21 retired the rustInvoke channel but kept the crate `OPS` entry and the `dispatch` arm, with the comment "kept for in-process callers". No in-process caller goes through `dispatch("steamlib_bridge_uninstalled")`. The only non-test references are the arm itself and the `OPS` entry. The in-process callers (`sink.rs:107`, the poll events) call `owner.bridge_uninstalled(...)` directly. The retention rests on a future "95.3 Rust bridge uninstall" that is not in the repo, so this is a judgment call, and it follows the precedent of the other retired steamlib ops (`steamlib_resume` and the rest).
**Fix:** Either drop the arm and the `OPS` entry together with the `RETIRED_OPS` entry in `steamLibChannelParity.test.ts`, or fix the comment to say it is kept only for a planned caller.

---

_Reviewed: 2026-12-08_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
