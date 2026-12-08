---
phase: 95-steam-bridge-install
reviewed: 2026-12-08T00:00:00Z
depth: standard
files_reviewed: 106
files_reviewed_list:
  - .github/workflows/rust-test.yml
  - .prettierignore
  - meta/__tests__/bridgeCensus.test.ts
  - meta/__tests__/fixtures/steambridgeCliReplay.ts
  - meta/__tests__/gamelibSteambridgeCli.test.ts
  - meta/__tests__/gen_vtables.test.ts
  - meta/__tests__/rustTestWorkflow.test.ts
  - meta/bridgeCensus.ts
  - meta/gamelibSteambridgeCli.ts
  - meta/gen_vtables.ts
  - meta/steamLineCeiling.cjs
  - package.json
  - src-tauri/Cargo.toml
  - src-tauri/crates/README.md
  - src-tauri/crates/gamelib-scan/src/interface_versions.rs
  - src-tauri/crates/gamelib-scan/src/lib.rs
  - src-tauri/crates/gamelib-scan/src/managed.rs
  - src-tauri/crates/gamelib-scan/tests/readers.rs
  - src-tauri/crates/gamelib-steambridge-cli/Cargo.toml
  - src-tauri/crates/gamelib-steambridge-cli/src/main.rs
  - src-tauri/crates/gamelib-steambridge-cli/tests/cli.rs
  - src-tauri/crates/gamelib-steambridge/Cargo.toml
  - src-tauri/crates/gamelib-steambridge/src/coverage.rs
  - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steambridge/src/lib.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/originals.rs
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
  - src-tauri/crates/gamelib-steambridge/src/verdict.rs
  - src-tauri/crates/gamelib-steambridge/src/walk.rs
  - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/common/tree.rs
  - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_launch_exe.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_loader.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_originals.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_place.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_walk.rs
  - src-tauri/crates/gamelib-steaminstall/src/install.rs
  - src-tauri/crates/gamelib-steaminstall/src/location.rs
  - src-tauri/crates/gamelib-steamlaunch/Cargo.toml
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
  - src-tauri/crates/gamelib-steamsvc/src/ports.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/src/services.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
  - src-tauri/crates/gamelib-steamsvc/tests/services.rs
  - src-tauri/src/ipc_contract.rs
  - src-tauri/src/main.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/backend/__tests__/cargoFeatures.test.ts
  - src/backend/__tests__/diPhaseGates.test.ts
  - src/backend/__tests__/engineWineShimSchedule.test.ts
  - src/backend/__tests__/oracle/steamBridgeOriginals.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeVerdict.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeWalk.oracle.test.ts
  - src/backend/__tests__/scannerPortComplete.test.ts
  - src/backend/__tests__/steamAuthSessionPolicy.test.ts
  - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
  - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  - src/backend/__tests__/steamLaunchShimSchedule.test.ts
  - src/backend/__tests__/steamLibPortComplete.test.ts
  - src/backend/__tests__/steamLibShimSchedule.test.ts
  - src/backend/__tests__/steamServicesShimSchedule.test.ts
  - src/backend/__tests__/tauriShellSource.test.ts
  - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/bridgeScan.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/bridgeUpdateFollowUps.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe.ts
  - src/backend/storeManagers/steam/bridge/__tests__/importScan.test.ts
  - src/backend/storeManagers/steam/bridge/bridgeRoute.ts
  - src/backend/storeManagers/steam/bridge/bridgeScan.ts
  - src/backend/storeManagers/steam/bridge/bridgeUpdateFollowUps.ts
  - src/backend/storeManagers/steam/bridge/bridgeVerdict.ts
  - src/backend/storeManagers/steam/bridge/directLaunchBridge.ts
  - src/backend/storeManagers/steam/bridge/importScan.ts
  - src/backend/storeManagers/steam/bridge/launchTarget.ts
  - src/backend/storeManagers/steam/bridge/shimDrmWrapper.ts
  - src/backend/storeManagers/steam/bridge/shimOriginals.ts
  - src/backend/storeManagers/steam/gameBridgeLaunch.ts
  - src/backend/storeManagers/steam/gameInstallBridge.ts
  - src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts
  - src/backend/storeManagers/steam/session/bridgeReplies.ts
  - src/backend/storeManagers/steam/session/bridgeShims.ts
  - src/backend/storeManagers/steam/session/refreshShim.ts
  - src/backend/storeManagers/steam/session/steamsvcShims.ts
  - src/backend/storeManagers/steam/stores.ts
  - src/backend/storeManagers/steam/uninstallBridge.ts
  - src/backend/testUtils/steamBridgeOracle/__tests__/fixtureTrees.test.ts
  - src/backend/testUtils/steamBridgeOracle/__tests__/harness.test.ts
  - src/backend/testUtils/steamBridgeOracle/__tests__/treeSpec.test.ts
  - src/backend/testUtils/steamBridgeOracle/fixtureTrees.ts
  - src/backend/testUtils/steamBridgeOracle/harness.ts
  - src/backend/testUtils/steamBridgeOracle/treeSpec.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/sidecarTransport.ts
findings:
  critical: 2
  warning: 5
  info: 3
  total: 10
  necessity: 0
status: issues_found
---

# Phase 95: Code Review Report

**Reviewed:** 2026-12-08
**Depth:** standard
**Files Reviewed:** 106
**Status:** issues_found

## Summary

I prioritised the non-test Rust crate sources (`gamelib-steambridge`, `-cli`, the `gamelib-scan` readers), the shell dispatch and the TS shims and callers. I skimmed the tests and the oracle harness. `necessity-review.md` was read and I found no necessity candidates.

The parsing and verdict layers are careful. The `gamelib-scan` PE and managed readers are bounded and use checked offsets. The zod/serde verdict twin is consistent. The TS and Rust arg schemas line up: both count UTF-16 for `steamsvcText`, and the verdict uses code points as zod 4 does. The panic net in `ops::dispatch` is sound. The documented deltas were not re-reported.

The write path is the weak part. The shim copy is non-atomic. It can leave a truncated "non-shim" file that makes the next placement destroy the game's backed-up original. The symlink defence (T-95-27) covers only the leaf file, so a directory symlink inside the bottle still redirects writes outside it. The new shell ops also skip the shutdown contract and the long-op ceiling their siblings follow.

## Critical Issues

### CR-01: A partial shim copy makes the next placement overwrite the game's `.gamelib-orig` backup with the broken shim

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:1334-1347` (also `1054-1069`), `src-tauri/crates/gamelib-steambridge/src/originals.rs:140-159`
**Issue:** Placement writes the shim with a plain `fs::copy(shim_source, target)`. This truncates the target and streams into it, with no temp file and no rename. If the copy stops partway, the target holds a truncated shim. Three causes are realistic:
- ENOSPC.
- The app quitting. `steambridge_place_shim` holds no shutdown Registrant (see WR-01).
- A crash.

On `Err`, `place_imported` returns "Failed to place shim" and leaves the partial file behind.

On the next placement the target exists but is a truncated shim. If the cut is before the `GameLibSteamBridgeShim` marker and before the `127.0.0.1` literal, `is_gamelib_shim_file` is false, so `target_is_shim = false`. Control then reaches `backup_original_before_overwrite(bottle_dir, &shim_path)`. Its `is_gamelib_shim_file(target)` check is also false. The existing backup is a regular file, so it passes the `BackupNotRegular` guard. The function then runs `fs::copy(target, &backup)`, and the doc comment says an existing regular backup is overwritten "whatever it holds". The only copy of the game's original `steam_api(64).dll` is replaced by a truncated shim. Probing it later also reports `Refused` or `NoBackup`, so the withhold/restore path can no longer recover the game.

A second route reaches the same loss. Two concurrent `place_shim` calls for one title (install follow-up and launch) run on separate spawned threads with no lock. A passes the shim check, B copies the shim over the target, then A copies the now-shim target over B's backup.

**Fix:**
```rust
// originals.rs: write atomically (same-dir temp, then rename)
pub fn write_file_atomically(src: &Path, dst: &Path) -> io::Result<()> {
    let mut tmp = dst.as_os_str().to_os_string();
    tmp.push(".gamelib-tmp");
    let tmp = PathBuf::from(tmp);
    fs::copy(src, &tmp).and_then(|_| fs::rename(&tmp, dst)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e
    })
}
```
- Use it for the shim copy at `place.rs:1063` and `1341`, and for the restore in `originals.rs:195`.
- In `backup_original_before_overwrite`, never replace an existing regular backup with a file that is smaller or fails a PE sanity check.
- Re-run the shim check immediately before the backup copy.
- Hold a per-bottle (or per-app) mutex for the whole of `place_shim`.

### CR-02: Symlink and containment defence is leaf-only, so a directory symlink inside the bottle redirects writes outside it

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:628-636, 1051, 1187`; `src-tauri/crates/gamelib-steambridge/src/originals.rs:129-206`; `src-tauri/crates/gamelib-steambridge/src/walk.rs:113-125`
**Issue:** T-95-27 and the originals module doc promise that nothing is written over or through a link out of the bottle. The checks only inspect the final path component:
- `guard()` and every `is_contained_within` call are lexical (`walk.rs` says so explicitly).
- `is_symlink(&target)` and `symlink_metadata(backup)` test only the last segment.
- The exe's parent directory is never resolved. `shim_path = exe.parent().join("steam_api(64).dll")`, so a symlinked `Game/bin -> /Users/x/Library/...` passes every check.

Wine supports `CreateSymbolicLink` and maps it to a real unix symlink. So a malicious or buggy game running in the bottle can plant such a directory link. The next launch or update places the shim there and copies the original dll into `<dir>/steam_api.dll.gamelib-orig`. The write lands outside the bottle, which is the exact harm the threat model names.

`backup_original_before_overwrite` and `restore_original_if_backed_up` also follow a symlinked target for the read and write. They rely on every caller having called `is_symlink` first, which contradicts the module doc ("Nothing here ... follows a link out of the bottle"). The `walk_root` and `game_install_root` directories are likewise never `lstat`ed.

**Fix:**
- Before any write, resolve the real path of the target's parent and require it to sit inside the real path of the bottle. The `PeScans::contained_real` port already does this, as `drm_stamp` uses it.
- In `place_shim`, call `ctx.scans.contained_real(&exe, &bottle_dir)`. Refuse with a typed `error` result when it does not resolve inside the bottle.
- Move the leaf `is_symlink` check inside `backup_original_before_overwrite` and `restore_original_if_backed_up` so they are safe on their own.

## Warnings

### WR-01: `steambridge_*` ops skip the Rust shutdown contract and write files with no Registrant

**File:** `src-tauri/src/steambridge_dispatch.rs:92-116`
**Issue:** `steamlaunch_dispatch.rs` and `steaminstall_dispatch.rs` hold `gamelib_core::shutdown::global()` for their in-flight work. The new `run_op` holds none. `steambridge_place_shim` copies files, restores originals and writes backups on a plain spawned thread. `steambridge_resolve_launch_exe` can block for two 25 s PICS reads. Quitting mid-op therefore kills the thread mid-`fs::copy`, which is the first trigger of CR-01. The project convention requires a Registrant for in-flight work.
**Fix:** Take a `global()` Registrant for the duration of each op. Have `place_shim` check `token.is_cancelled()` between its file operations and refuse to start a write once shutdown has begun.

### WR-02: The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease

**File:** `src-tauri/crates/gamelib-steamsvc/src/refresh.rs:497-514`, `src-tauri/src/steamsvc_dispatch.rs:518-531`
**Issue:** `backfill_bridge` races `backfill.backfill(...)` against `token.cancelled()` in a `select!`. When the token wins, the backfill future is dropped, but the `spawn_blocking` task is not cancelled. It keeps reading PICS via `product_info(lease_id, ...)` and writing `.bridge` records. Meanwhile `with_lease` returns and calls `policy.release(lease.lease_id)`, so the worker uses a lease that has been released. The worker is also an in-flight task started with no Registrant. The doc says the bulk timeout bounds it, but the bulk timeout was not shown to fit the 5 s exit budget.
**Fix:**
- Have the worker check a cancellation flag, or hold a Registrant clone, so exit waits for it within the `ExitBudget`.
- Keep the lease held until the worker finishes (await the `JoinHandle` after cancellation, bounded).

### WR-03: `steambridge_resolve_launch_exe` can exceed the generic 60 s rustInvoke ceiling, and the channel is documented as a file read

**File:** `src/backend/sidecar/sidecarRpc.ts:414-427`, `src/common/types/sidecarTransport.ts:1071`
**Issue:** `resolve_launch_exe` does an anonymous PICS read (`PICS_TIMEOUT` = 25 s) and then, on `public_only` or failure, a second 25 s read on an open session. It adds connect and acquire time on top, so it can run to about 50 s or more. The channel is in neither `UNBOUNDED_RUST_CHANNELS` nor `LONG_RUST_CHANNELS`, so it gets the generic `RUST_INVOKE_TIMEOUT_MS = 60_000`. On a degraded network the TS side times out while Rust keeps going. `parseResolveLaunchExeReply` turns the rejection into "no exe", so Play fails with "could not resolve a Windows launch executable" for a title that would have resolved. The doc comment "Bounded (a file-system read)" is wrong for this op.
**Fix:** Add `RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE` to `LONG_RUST_CHANNELS`. Add `RUST_STEAMBRIDGE_PLACE_SHIM` too, since it walks up to 512 PEs and a 60 s expiry would leave Rust writing while TS has already given up. Correct the doc comment.

### WR-04: `find_runtime_runner_gaps` reads whole executables into memory

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:567-585`
**Issue:** `fs::read(exe)` and `fs::read(original)` load the full launch exe and the original dll with no size cap. The rest of the crate streams (originals.rs: "a file of any size is never held whole") and the readers cap at 512 MiB. A hostile or merely huge x86 exe causes a large allocation inside the shell process on this path. `extract_steam_api_names` then scans it byte by byte.
**Fix:** Stream with chunks and an overlap, as `is_gamelib_shim_file` does. Alternatively cap with `metadata().len() <= DEFAULT_MAX_BYTES` before reading.

### WR-05: `withhold` restores targets one by one and can leave a mixed state on failure

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:518-532`
**Issue:** `withhold` loops over every shim target. If the second restore fails, or the second target is a symlink, it returns an error after the first was already restored from backup. The caller reports a failed placement, but the first dll is now the game's original while the persisted verdict and shim paths still describe a placed shim. The restore is also a non-atomic `fs::copy` (see CR-01).
**Fix:** Probe every target (symlink check and `OriginalProbe::Restorable`) before restoring any. Perform the restores only once all pass, and use the atomic write from CR-01.

## Info

### IN-01: DRM stamp scans use the unresolved exe path although the module doc says only the contained real path is opened

**File:** `src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs:204-214`
**Issue:** `stamp_for` calls `detect_exe_steam_drm(ctx, &launch.drm_exe)` and `read_file_effective_arch(exe)`. Both receive the plain, possibly symlinked path. Only `detect_drm_wrapper` goes through `contained_real`. The module doc (T-95-29) says the exe is "opened only through a real path that `scan_contained_real` confirmed". These are reads whose results are booleans and an arch, so the impact is small.
**Fix:** Pass `contained_game_exe_real(...)` to both calls, or soften the doc claim.

### IN-02: CLI and census edges

**File:** `src-tauri/crates/gamelib-steambridge-cli/src/main.rs:440, 447`; `meta/gamelibSteambridgeCli.ts:196-214`
**Issue:** `serde_json::to_string(...).unwrap_or_default()` prints an empty line and exits 0 on a serialisation failure. The TS side then reports "unparseable output" instead of the real fault. The TS spawn passes the whole argument as one argv string with no timeout. A large `coverage_evaluate` or `importer_pes` argument can hit `MAX_ARG_STRLEN` (128 KiB on Linux), and a hung CLI hangs the census.
**Fix:** Exit 2 with a fixed word on a serialisation error. Pass the argument on stdin, or at least add `timeout` to `spawnSync`.

### IN-03: Error text returned to TS echoes the raw exe path and bottle name

**File:** `src-tauri/crates/gamelib-steambridge/src/place.rs:622-635, 1046-1049`
**Issue:** The crate keeps paths out of its own logs (T-28-04) but returns `Game exe path is outside the bridge bottle: "<path>"` and `Runtime-loaded dll path is outside ...: "<path>"` in the `error` member. `gameBridgeLaunch.ts` logs `shimResult.error` verbatim with `logWarning`, which puts the user's home path into gamelib.log.
**Fix:** Return a fixed phrase, or have the TS caller log only `status`.

---

_Reviewed: 2026-12-08_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
