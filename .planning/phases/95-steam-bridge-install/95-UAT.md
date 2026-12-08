---
status: complete
phase: 95-steam-bridge-install
source: [95-VERIFICATION.md]
started: 2026-12-08T00:00:00Z
updated: 2026-12-08T11:06:36.697Z
---

## Current Test

[testing complete]

## Tests

### 1. Decide the disposition of review findings CR-01 and CR-02 before 95.1 starts (fix in the port now, or accept as inherited from the TS and schedule)
expected: Either the shim copy and the original backup/restore are atomic and the write path resolves the exe's parent directory (not only the leaf) inside the bottle, or each finding is recorded 'skipped: accepted' with a scheduled phase.
result: issue
reported: "fix now"
severity: major

### 2. Decide WR-01 and WR-03 (shutdown Registrant on steambridge_* ops; resolve_launch_exe / place_shim missing from LONG_RUST_CHANNELS)
expected: Each steambridge op holds a gamelib_core::shutdown::global() Registrant; RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in LONG_RUST_CHANNELS.
result: issue
reported: "fix now"
severity: major

### 3. Review the 8 judgment-tier prohibitions flagged unverified in 95-VERIFICATION.md
expected: No Rust-to-TS channel (D-03); only the .bridge sub-record is written (Pitfall 5); no compat alias; no bare spawn or hand-rolled kill in the crate; In-Game never counts as bridge-verified; no known-bad reroute to bottled Steam; no back-compat for retired keys; no test touches the real profile.
result: issue
reported: "drop the legacy bottle"
severity: major

## Summary

total: 3
passed: 0
issues: 3
pending: 0
skipped: 0
blocked: 0

## Gaps

- gap_id: G-95-1
  truth: "The shim copy and the original backup/restore are atomic, and the write path resolves the exe's parent directory (not only the leaf) inside the bottle (review CR-01, CR-02)"
  status: resolved
  resolved_by: 95-16-PLAN.md
  resolved_at: 2026-12-09
  reason: "User reported: fix now (decision: fix CR-01 and CR-02 in the port now, not accept/schedule)"
  severity: major
  test: 1
  root_cause: "Shim placement and original restore use a plain in-place fs::copy (no temp+rename), so an interrupted copy leaves a truncated non-shim file that the next placement backs up over the only .gamelib-orig; concurrent place_shim calls for one title race the same way. All containment checks are lexical and symlink checks look only at the leaf, so a directory symlink inside the bottle (Wine CreateSymbolicLink) redirects the shim and backup writes outside it. Inherited from the deleted TS (copyFileSync, lexical isContainedWithin). Full analysis: 95-REVIEW.md CR-01, CR-02."
  artifacts:
    - path: "src-tauri/crates/gamelib-steambridge/src/place.rs"
      issue: "plain fs::copy of the shim at ~1063 and ~1341; leaf-only is_symlink and lexical guard() at ~628-636, 1051, 1187; shim_path = exe.parent().join(...) never resolved; no per-title lock around place_shim"
    - path: "src-tauri/crates/gamelib-steambridge/src/originals.rs"
      issue: "backup_original_before_overwrite overwrites an existing regular backup whatever it holds (~140-159); restore is a plain fs::copy (~195); both follow a symlinked target and rely on callers' leaf checks"
    - path: "src-tauri/crates/gamelib-steambridge/src/walk.rs"
      issue: "is_contained_within is lexical (~113-125); walk_root/game_install_root never lstat'ed"
  missing:
    - "Atomic write helper (same-dir temp then rename, temp removed on error) used for both shim copies and the restore"
    - "backup_original_before_overwrite refuses to replace an existing regular backup with a smaller or non-PE file, and re-runs the shim check immediately before copying"
    - "Per-title (or per-bottle) mutex held for the whole of place_shim"
    - "place_shim resolves the exe's real path via ctx.scans.contained_real(&exe, &bottle_dir) and refuses with a typed error result when it is outside the bottle"
    - "Leaf symlink checks moved inside backup_original_before_overwrite and restore_original_if_backed_up so they are safe on their own"
    - "WR-05 rides along: withhold probes every target before restoring any, then restores atomically"
    - "Golden/unit tests: a truncated-shim target does not clobber the backup; a directory-symlink exe parent is refused"
  debug_session: ""

- gap_id: G-95-2
  truth: "Each steambridge op holds a gamelib_core::shutdown::global() Registrant; RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in LONG_RUST_CHANNELS (review WR-01, WR-03)"
  status: resolved
  resolved_by: 95-18-PLAN.md
  resolved_at: 2026-12-09
  reason: "User reported: fix now (decision: fix WR-01 and WR-03 in the port now, not accept/schedule)"
  severity: major
  test: 2
  root_cause: "steambridge_dispatch.rs run_op spawns each op on a plain thread with no gamelib_core::shutdown::global() Registrant (steamlaunch_dispatch.rs and steaminstall_dispatch.rs hold one), so quitting kills place_shim mid-fs::copy. RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM are in neither UNBOUNDED_RUST_CHANNELS nor LONG_RUST_CHANNELS, so the generic 60 s RUST_INVOKE_TIMEOUT_MS applies to an op that can make two 25 s PICS reads plus connect/acquire; on timeout parseResolveLaunchExeReply reports 'no exe' and Play fails. Full analysis: 95-REVIEW.md WR-01, WR-03."
  artifacts:
    - path: "src-tauri/src/steambridge_dispatch.rs"
      issue: "run_op (~92-116) holds no shutdown Registrant"
    - path: "src/backend/sidecar/sidecarRpc.ts"
      issue: "LONG_RUST_CHANNELS (~414-427) lacks both steambridge channels"
    - path: "src/common/types/sidecarTransport.ts"
      issue: "~1071 documents resolve_launch_exe as 'Bounded (a file-system read)', which is wrong"
  missing:
    - "Each steambridge op holds a global() Registrant for its duration; place_shim checks token.is_cancelled() between file operations and refuses to start a write once shutdown has begun (exit work within ExitBudget::DEFAULT)"
    - "RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE and RUST_STEAMBRIDGE_PLACE_SHIM added to LONG_RUST_CHANNELS"
    - "Doc comment on the resolve_launch_exe channel corrected"
    - "Tests pinning both channels in LONG_RUST_CHANNELS and that run_op holds a Registrant"
  debug_session: ""

- gap_id: G-95-3
  truth: "No back-compat for retired shapes: launch-exe resolution uses only the per-game bridge bottle (GameLibSteamBridge-<appid>), never the retired shared GameLibSteamBridge bottle"
  status: resolved
  resolved_by: 95-21-PLAN.md
  resolved_at: 2026-12-09
  reason: "User reported: drop the legacy bottle"
  severity: major
  test: 3
  root_cause: "find_bridge_install_bottle (gamelib-steaminstall bridge_facts.rs:96-105) falls back to the retired shared bottle DEFAULT_BRIDGE_BOTTLE_NAME ('GameLibSteamBridge') when the per-game bottle lacks the manifest, ported verbatim from the TS findBridgeInstallBottle. It is the single Rust choke point: launch_exe.rs, steamlaunch direct.rs/ops.rs, and steaminstall opt_in.rs/estimate.rs/update.rs all go through it. TS mirrors of the same fallback remain in gameBridgeLaunch.ts, bridgeInstallState.ts, uninstallBridge.ts and bridgeWineTools.ts. Project rule: no users yet, so no back-compat for retired shapes."
  artifacts:
    - path: "src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs"
      issue: "lines ~101-103 return the shared bottle; DEFAULT_BRIDGE_BOTTLE_NAME doc calls it 'legacy shared'"
    - path: "src-tauri/crates/gamelib-steambridge/src/launch_exe.rs"
      issue: "test the_legacy_shared_bottle_is_used_when_it_holds_the_manifest (~605) pins the fallback"
    - path: "src-tauri/crates/gamelib-steaminstall/tests/golden_install_location.rs"
      issue: "replays TS-recorded findBridgeInstallBottle answers, which may include shared-bottle cases"
    - path: "src/backend/storeManagers/steam/gameBridgeLaunch.ts"
      issue: "~151 per-game else legacy shared bottle"
    - path: "src/backend/storeManagers/steam/bridgeInstallState.ts"
      issue: "~131 getBridgeBottleSettings falls back to the shared bottle"
    - path: "src/backend/storeManagers/steam/uninstallBridge.ts"
      issue: "uninstall handles an install root in the legacy shared bottle"
    - path: "src/backend/storeManagers/steam/bridgeWineTools.ts"
      issue: "~7 targets the legacy shared bottle"
  missing:
    - "find_bridge_install_bottle returns only the per-game bottle; the shared-bottle branch is deleted (the constant survives only as the per-game name prefix, re-documented as such)"
    - "The legacy test in launch_exe.rs replaced by one asserting a manifest only in the shared bottle is not found"
    - "Golden recordings that exercise the shared-bottle case removed or re-expected, MANIFEST floors adjusted honestly"
    - "TS shared-bottle fallbacks removed from the four TS files, even where a file is slated for deletion by 96/97 (no parity-quirk deferral)"
    - "A gate test that no code path looks up the bare shared bottle"
  debug_session: ""
