//! The retired-names source gate (97.3-10, SC4): the hand-off wire, flight adoption and the `launch_flight_end`
//! channel are gone, and no non-test Rust code may name them again.
//!
//! The scan reads the non-test code of `src-tauri/src` and of every crate's `src` under `src-tauri/crates`: the text
//! before the first `#[cfg(test)]`, minus lines whose trimmed start is `//` (a comment may say what was removed). A
//! needle matches on whole-word boundaries, so `Handoff::Bridge` is flagged while the unrelated `watch::Handoff` and
//! `InstallRoute::Handoff` are not.
//!
//! 97.3-12 added the TypeScript live-runner boolean and engine-view arm; 97.3-13 the session-reactions frame names. 97.3-16 added the dead exports and the engine selection view; 97.3-17 the retired rustInvoke channels. Each scan asserts it read at least [`MIN_FILES`] files, so a
//! gate that scanned nothing cannot pass, and a planted fixture proves a retired name in code is caught.

use std::fs;
use std::path::{Path, PathBuf};

/// The retired identifiers (whole-word; a needle may contain `::`).
const RETIRED: &[&str] = &[
    "BridgeHandoff",
    "AdoptedFlights",
    "adopt_guard",
    "NOT_ADOPTED",
    "play_in_adopted_flight",
    "launch_flight_end",
    "LaunchFlightEnd",
    "PlayAnswer",
    "Handoff::Bridge",
    "Handoff::WithoutSteam",
    // 97.3-12: the TypeScript live-runner boolean and engine-view arm of the bridge bottle settings (Rust answers both).
    "hasLiveRunner",
    "fallbackBridgeBottleSettings",
    // 97.3-13: the session-reactions wire. The reactions run in Rust and the session sends the sidecar no frame.
    "SESSION_EVENT_CHANNEL",
    "SidecarFrames",
    "ShellSidecarFrames",
    "steamBridgeSessionEvent",
    // 97.3-16: the TypeScript names deleted with their last callers; Rust owns each behaviour. (`restoreNeedsAbsentPin` and the three
    // `writeBridge*Verdict` names are left out: Rust keeps them as golden field names and log labels.)
    "findRuntimeLoadedSteamApiDlls",
    "findUnrealLayout",
    "resolveWalkRoot",
    "createRustAnonClient",
    "createLiveLeaseClient",
    "acquireOpenAuthenticated",
    "syncBridgeRunning",
    "engineSelectionView",
    "registerEngineSelectionView",
    "dropEngineSelection",
    "setSteamEngineSelection",
    "reconcileBottleEngineMarker",
    "clearEngineSelection",
    "preflightCrossover",
    "isCrossoverMissing",
    "engineLogLabel",
    "offlineLaunchCertainlyBlocked",
    // 97.3-17: the rustInvoke channels the deletions orphaned: the launch op's function and name constant, every retired rpc
    // route and every retired channel variant. The crate ops (but not `steambridge_launch`) stay for in-process callers.
    "launch_op",
    "LAUNCH_OP",
    "rpc_steambridge_launch",
    "rpc_steambridge_place_shim",
    "rpc_steambridge_other_session",
    "rpc_steambridge_resolve_launch_exe",
    "rpc_steambridge_bottle_settle",
    "rpc_run_tool",
    "rpc_wine_winetricks_install",
    "rpc_state_record_decision",
    "rpc_state_publish_overlay_notice",
    "rpc_state_publish_overlay_exit_notice",
    "rpc_steamsvc_session_acquire_open",
    "rpc_steamlib_bridge_running",
    "rpc_bottle_reconcile_marker",
    "rpc_selection_clear",
    "rpc_preflight_crossover",
    "rpc_is_crossover_missing",
    "rpc_steamcm_anon_product_info",
    "rpc_steaminstall_select_files",
    // 97.3-17: the owned-flight table (a leader outside Rust, parked joins, opaque ids) and its two crate ops went with the last wire
    // channel that handed an id out; the shell no longer releases anything at sidecar EOF.
    "begin_owned",
    "release_owned_by_sidecar",
    "release_sidecar_flights",
    "release_sidecar_flights_over",
    "launch_flight_begin",
    "launch_flight_wait",
    "FlightId",
    "JoinId",
    "PARKED_PER_KEY",
    "SteambridgeLaunch",
    "SteambridgePlaceShim",
    "SteambridgeOtherSession",
    "SteambridgeResolveLaunchExe",
    "SteambridgeBottleSettle",
    "EngineRunTool",
    "WineWinetricksInstall",
    "EngineStateRecordDecision",
    "EngineStatePublishOverlayNotice",
    "EngineStatePublishOverlayExitNotice",
    "SteamsvcSessionAcquireOpen",
    "SteamlibBridgeRunning",
    "EngineBottleReconcileMarker",
    "EngineSelectionClear",
    "EnginePreflightCrossover",
    "EngineIsCrossoverMissing",
    "SteamcmAnonProductInfo",
    "SteaminstallSelectFiles",
    // 97.3 security fix (T-97.3-38): `steambridge_bottle_stop`, route, variant and wire op. Its `end-with` mode took the runner
    // directory from the caller. The stop functions stay for in-process callers.
    "rpc_steambridge_bottle_stop",
    "SteambridgeBottleStop",
    "SteambridgeBottleStopArgs",
    "SteambridgeBottleStopArgsMode",
    "BOTTLE_STOP_OP",
    "BottleStopArgs",
    "stop_op_over",
    "stop_op_with",
];

/// The fewest `.rs` files a scan of the tree may read.
const MIN_FILES: usize = 50;

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether `line` holds `needle` with a non-word byte (or the line's edge) on both sides.
fn names(line: &str, needle: &str) -> bool {
    let bytes = line.as_bytes();
    line.match_indices(needle).any(|(at, _)| {
        let before = at == 0 || !is_word_byte(bytes[at - 1]);
        let end = at + needle.len();
        let after = end >= bytes.len() || !is_word_byte(bytes[end]);
        before && after
    })
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Scans the non-test code under `roots`: the `file:line` of every hit and how many files it read.
fn scan(roots: &[PathBuf]) -> (Vec<String>, usize) {
    let mut files = Vec::new();
    for root in roots {
        rust_files(root, &mut files);
    }
    files.sort();
    let mut flagged = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).expect("a source file");
        let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for (n, line) in code.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for needle in RETIRED {
                if names(line, needle) {
                    flagged.push(format!("{}:{}: {needle}", path.display(), n + 1));
                }
            }
        }
    }
    (flagged, files.len())
}

/// `src-tauri/src` and every `src-tauri/crates/*/src`.
fn tree_roots() -> Vec<PathBuf> {
    let tauri = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../");
    let mut roots = vec![tauri.join("src")];
    for entry in fs::read_dir(tauri.join("crates")).expect("the crates directory") {
        let src = entry.expect("a crate").path().join("src");
        if src.is_dir() {
            roots.push(src);
        }
    }
    roots
}

#[test]
fn no_retired_hand_off_or_flight_name_is_in_non_test_rust_code() {
    let (flagged, checked) = scan(&tree_roots());
    assert!(
        checked >= MIN_FILES,
        "{checked} files were read: the scan found too few"
    );
    assert!(
        flagged.is_empty(),
        "retired names are back in non-test code:\n{}",
        flagged.join("\n")
    );
}

#[test]
fn the_scan_catches_a_planted_name_and_skips_comments_and_tests() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(
        dir.path().join("planted.rs"),
        "// BridgeHandoff in a comment is fine\nfn a() { adopt_guard(); }\n#[cfg(test)]\nmod t { fn b() { NOT_ADOPTED; } }\n",
    )
    .expect("write");
    fs::write(
        dir.path().join("clean.rs"),
        "struct Handoff;\nfn c() { let adopt_guard_not = 1; }\n",
    )
    .expect("write");
    let (flagged, checked) = scan(&[dir.path().to_path_buf()]);
    assert_eq!(checked, 2);
    assert_eq!(flagged.len(), 1, "{flagged:?}");
    assert!(
        flagged[0].ends_with("planted.rs:2: adopt_guard"),
        "{flagged:?}"
    );
}

#[test]
fn the_scan_catches_the_session_event_frame_names() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fs::write(
        dir.path().join("frame.rs"),
        "pub const SESSION_EVENT_CHANNEL: &str = \"steamBridgeSessionEvent\";\nstruct ShellSidecarFrames;\n",
    )
    .expect("write");
    let (flagged, _) = scan(&[dir.path().to_path_buf()]);
    assert_eq!(flagged.len(), 3, "{flagged:?}");
}
