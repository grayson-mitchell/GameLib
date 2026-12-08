---
phase: 95-steam-bridge-install
plan: 10
subsystem: steam-bridge
tags: [shim-placement, drm-stamp, golden-replay, rust, rustinvoke]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 the crate, BridgeCtx and the first op wiring; 95-06 the place goldens; 95-07 coverage tables and the PeScans port; 95-08 the walks and the original-file rules; 95-09 the verdict reader and the launch-target write
provides:
  - gamelib_steambridge::place (place_shim, PlaceArgs, PlaceResult, PlaceVerdict) in the TS branch order
  - gamelib_steambridge::drm_stamp (detect_launch_drm_wrapper, contained_game_exe_real, detect_drm_wrapper, detect_exe_steam_drm, stamp_for)
  - op steambridge_place_shim, shell rpc_steambridge_place_shim, channel RUST_STEAMBRIDGE_PLACE_SHIM
  - TS steambridgePlaceShim, parsePlaceShimReply and type PlaceShimReply, scheduled with deletedBy 96
  - tests golden_place (83 cases replayed)
affects: [95-11, 95-12, 95-13, 96]

actuals:
  tokens: 35000
  tasks: 3
  commits: 3
plan_head_before: 04f91aa6f84d43ec08f55d802a00eb5d8f9aee47
plan_head_after: dee19897698d6a1bac97aef8e1498a07455d1e3c

tech-stack:
  added: []
  patterns:
    - "A replay's scan port answers each call from the recorded entry with the same channel and arguments wherever it sits, and the order is compared after the oracle's own sort of a same-channel run"
    - "A placement result is built typed in Rust and serialised once (to_json); a path that is not UTF-8 answers an error result, never a lossy path"
    - "A narrower validates every member a caller reads and fails closed to the op's own typed error status, never to a thrown error"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/place.rs
    - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_place.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/storeManagers/steam/session/bridgeShims.ts
    - src/backend/storeManagers/steam/session/bridgeReplies.ts
    - src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts

key-decisions:
  - "place_shim returns the verdict and never persists it: the TS caller (writeBridgeScanVerdict) did, and the scan-verdict writer stays in golden_verdict's DEFERRED_OPS (24 steps, unchanged)"
  - "Containment of the exe and of every copy target is lexical (is_contained_within), as the goldens and 95-08 record it; a canonical-path check against the bottle would refuse a legitimately symlinked library. The write itself is what is hardened: a symlink at a target is refused"
  - "The built shim paths are BridgePaths from the shell, and the zod and serde decodes are strict, so a shim path in the arguments is refused as bad-args"
  - "appId on the place channel is bounded text, not the u32 refine of the steamlaunch ops, because a non-numeric id is a typed error result of the placement (T-24-06), not a refused call"
  - "The TS no-bottle fallback of placeShimForGame (containedGameExeReal when no bottle name sanitised) is not ported: it ran only for a bottle name the placement had already refused"

requirements-completed: []
---

# Phase 95 Plan 10: Shim placement and the DRM stamp Summary

**`placeShimForGame` in Rust: the guards, the import scan, the runtime-loaded and Unreal arms, the withhold rules, the coverage verdict, the backup-then-copy and the SteamStub/CEG/arch stamp, replayed against all 83 place goldens and reachable from TS through one scheduled shim, `steambridgePlaceShim`.**

## Performance

- **Tasks:** 3 of 3
- **Files:** 16 (3 created, 13 modified)
- **Commits:** 3 task commits (`575a2ece6`, `b4a1498c1`, `dee198976`)

## Accomplishments

- `place_shim` keeps the TS order: numeric app id, bottle name (the per-game bridge bottle by default, sanitised), exe contained in the bottle by resolve-and-relative, all before any read; then the import scan; an exe that imports nothing walks the install tree (runtime-loaded dlls, the Unreal Steamworks folder, the x86 runner-gap withhold, the importer PEs, the managed Mono scan with its per-arch family partition); an exe that imports `steam_api` gets the identity guard, the merged importers, the interface versions read from the original before it is overwritten, the coverage verdict and the withhold rules. The copy follows a `.gamelib-orig` backup, and a backup carrying shim bytes is never restored from.
- `drm_stamp` reports `exeArch`, `drmWrapper` and `drm` without editing a byte of any exe: the launch exe's SteamStub section through `scan_contained_real`'s real path, an Unreal title's Shipping exes in path order, CEG markers from the exe the resolver chose (CR-02), the effective arch through `gamelib_scan::managed::read_pe_effective_arch`.
- `golden_place` replays all 83 cases: the answer (`scannedAt` masked), the tree manifest with the sha1 of the placed shim and of the backup, the files created and removed, and the scan calls in the oracle's order. The guard edges (non-numeric id, unsafe bottle name, exe outside the bottle, `..` escape, backup that is a symlink, a backup carrying shim bytes) are replayed by name; the compared count must equal the manifest count; there is no skip list.
- The shell arm decodes twice (generated, then the crate strictly), answers `steambridge:not-ready` before boot and takes the built shim paths from its own `BridgePaths`. A shell test places a real shim over a temp bottle.
- `parsePlaceShimReply` passes a known status with its members and a stamp of the documented shapes, and fails every other shape (a rejection included) closed to `{ status: 'error', error: 'steambridge_place_shim answered a malformed reply' }` with one warning.

## Task Commits

1. **Task 1 (tracer): `steambridge_place_shim` end to end, with the whole of `place_shim` and the DRM stamp replayed against the 83 goldens** - `575a2ece6`
2. **Task 2: never write the shim, or restore an original, over a symbolic link** - `b4a1498c1`
3. **Task 3: the DRM stamp's Unreal candidate order, the contained real path, every place case replayed** - `dee198976`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The plan's task split did not hold: Tasks 2 and 3 were already in Task 1's commit**
- **Found during:** Task 1 (reading the goldens)
- **Issue:** the plain x86 golden already records the four DRM scan calls and the stamp, and the placement paths share one function, so a tracer that replays even one golden needs the stamp and the guards in place. Writing `place_shim` as a stub and then widening it would have meant three commits of throwaway code.
- **Fix:** Task 1 carries the whole of `place.rs` and `drm_stamp.rs` and replays all 83 cases (they were green on the first full run). Task 2 and Task 3 are the real additions that remained: the symlink hardening with its tests, and the Unreal-candidate and manifest-count tests. The tracer gate held: the full verify ran end to end before Task 2 began.
- **Commit:** `575a2ece6`

**2. [Rule 3 - Blocking] A 95-09 shell test reached the real Steam network**
- **Found during:** Task 1 (`cargo test --bin gamelib-shell steambridge`)
- **Issue:** `steambridge_dispatch_answers_a_null_exe_without_a_stored_target` builds its context over `ServicesInstallCm`; once 95-09's anonymous PICS arm landed, a title with no stored target logged on anonymously and answered Half-Life's exe, so the plan's own verify failed.
- **Fix:** the test module carries a `DownCm` (every read down, no session) and the tests use it.
- **Files modified:** src-tauri/src/steambridge_dispatch.rs. **Commit:** `575a2ece6`

**3. [Rule 2 - Missing critical functionality] A write over a symbolic link**
- **Found during:** Task 2 (reading the copy and restore sites against T-95-27)
- **Issue:** the TS copied through a link at `steam_api(64).dll`, and `restoreOriginalIfBackedUp` copied the backup through one too, so a link out of the bottle sent the write to whatever it pointed at. The threat register says only `steam_api(64).dll` is ever overwritten.
- **Fix:** the exe-imports target, every runtime-loaded copy target and a withhold restore answer a typed error and write nothing; a link to a byte-identical file is still the no-op. No recorded case seeds a link at a target, so no golden changes (the 83 stay green) and four unit tests carry it.
- **Files modified:** place.rs. **Commit:** `b4a1498c1`

**4. [Rule 3 - Blocking] The contract generator takes no `maxLength`**
- **Found during:** Task 1 (`pnpm gen:ipc-contract`)
- **Fix:** the schema bounds strings with the existing `steamsvcText` refine (UTF-16 `.length`, the unit the crate counts); the two persisted maps are `x-rust-value` and strict in the crate; the exe path and install root are `x-secret`, so the generated Debug prints `<redacted>`. `ipcSchemaSnapshot.json` is unchanged (the generator reports it up to date), though the plan listed it.

### Flagged gaps

- **`contained_game_exe_real` has no caller in production.** The plan lists it; its only TS caller was the no-bottle fallback, which cannot be reached for a result that passed validation. The function is public and tested, and `detect_launch_drm_wrapper` carries the same containment through its own private path.
- **Containment is lexical, not canonical.** T-95-28 says "on canonical paths", but the goldens and 95-08 record lexical containment (a symlink inside the bottle reads as contained) and a canonical check would refuse a symlinked Steam library. The mitigation that holds is the write-time symlink refusal above plus the shell-supplied shim paths.
- **Persisted interface versions lose JS insertion order.** The op receives the map as a sorted JSON object, so when an older shim with no restorable backup relies on persisted versions for several families, `missingSymbols` could list unserved versions in a different order than the TS. `required` is an object, so only that list's order is affected. No golden holds two persisted families.
- **Flagged assumption (spec-less edge probe):** the STM-03 edge-coverage row is unclassified and unresolved; this plan's explicit edges are the three error statuses, the `..` escape and the shim-bytes backup refusal replayed from goldens (named in `golden_place.rs`); it is not claimed as a verified edge. STM-03 is not marked complete (no `REQUIREMENTS.md` in this worktree).

## Notes for later plans

- `place_shim(ctx, &PlaceArgs) -> PlaceResult`; `PlaceResult::to_json()` is the wire answer. The verdict is returned, never persisted: 95-11 or 95-13 (whoever wires the caller) writes it through the scan-verdict writer and moves that writer's 24 steps out of `golden_verdict`'s `DEFERRED_OPS`, lowering the asserted count.
- `PlaceArgs::within_bounds` holds the bounds (app id 64, bottle name 256, paths 4096, persisted maps 256 entries of 1024 units); the zod schema mirrors them.
- `scannedAt` is the real clock (`iso_from_millis`, tested against `Date.toISOString`); the replay masks it.
- Replaying a family whose scans the oracle sorted: reuse `Recorded` and `canonical_run` from `tests/golden_place.rs` rather than `Scripted`, which asserts the exact order.
- `parsePlaceShimReply` carries `wiredIn: '95-13'` in the schedule; both new rows are `deletedBy: 96`.

## Known Stubs

None.

## Threat Flags

None. T-95-27: the guards run before any read, only `steam_api(64).dll` is written (after a backup, identity-guarded), a shim-bytes backup is refused, and a symlink at a target is now refused too. T-95-28: the built shim paths are `BridgePaths`, never an argument (a planted `shimSourcePath` answers `bad-args` in the crate, the shell and the zod schema). T-95-29: the stamp only reads through `PeScans`; no exe byte is edited. T-95-30: `deny_unknown_fields`, UTF-16 bounds and `<op>:bad-args`; the narrower fails closed. T-95-SC: no new package.

## Self-Check: PASSED

- FOUND: place.rs, drm_stamp.rs, golden_place.rs
- FOUND commits: 575a2ece6, b4a1498c1, dee198976
- `cargo test -p gamelib-steambridge` (golden place compared 83, floor 83), `cargo test --bin gamelib-shell steambridge` (11 passed), `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings`, `cargo fmt -p gamelib-steambridge --check`, `pnpm check:ipc-contract`, the four jest files (728 passed), `pnpm codecheck` and `npx prettier --check` over the TS paths all pass. The known failure `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` is unchanged.
