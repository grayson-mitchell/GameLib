//! The DRM log contract (97.1-02, SC2): every line the DRM mode writes to `gamelib.log` is read back by `drm::trace`'s own
//! readers, so the writer and the reader cannot drift apart. The `[bridge-drm]` launch anchor and each `bridge drm [<appId>]:`
//! relog line are passed through the real `gamelib-log` line format (the `[Steam]` prefix, the `(HH:MM:SS) [LEVEL]:` header)
//! and must be found by `app_log_payload` plus `parse_drm_launch_anchor`, by the relog-prefix parse, and by
//! `extract_drm_evidence` over the whole log text.
//!
//! Also the hygiene of what the relog writer writes (T-97.1-04, T-97.1-05): it never copies raw trace-file bytes, so a game
//! cannot forge a `[bridge-drm]` anchor or a `role=game` event, and no line carries the trace file's path.
//!
//! The census patterns for the DRM lines are no longer in `meta/bridgeCensus.ts` (it reads them through the `drm_evidence`
//! CLI op), so unlike `helper_log_contract.rs` the readers under test are this crate's own.

use std::path::Path;

use gamelib_log::format::format_line;
use gamelib_log::{Level, Prefix};
use gamelib_steambridge::drm::trace::{
    app_log_payload, drm_app_log_segment_for, drm_relog_prefix, extract_drm_evidence,
    parse_drm_launch_anchor, parse_drm_trace_line, relog_drm_trace, AppLogText,
};

/// A fixed instant and zone: the header is `(HH:MM:SS) [`, whatever they are.
const TS_MS: u64 = 1_795_133_109_000;
const TZ_MIN: i32 = 780;

const APP_ID: &str = "219990";

const ANCHOR: &str = "[bridge-drm] appId=219990 mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/g/a b/Library/Application Support/GameLib/steam-bridge/drm/trace/219990-1.log";

/// The line `gamelib-log` writes for `body` at info level under the bridge crate's `[Steam]` prefix.
fn log_line(body: &str) -> String {
    format_line(TS_MS, TZ_MIN, Level::Info, Prefix::Steam, body).expect("a non-empty body")
}

fn write_trace(dir: &Path, text: &str) -> std::path::PathBuf {
    let path = dir.join("219990-1.log");
    std::fs::write(&path, text).expect("write the trace file");
    path
}

#[test]
fn the_anchor_line_is_read_back_through_the_logger_header() {
    let line = log_line(ANCHOR);
    assert!(
        line.contains("[Steam]"),
        "the anchor reads under [Steam]: `{line}`"
    );
    assert_eq!(
        app_log_payload(&line),
        ANCHOR,
        "the header strips to the anchor body"
    );
    let anchor = parse_drm_launch_anchor(app_log_payload(&line)).expect("the anchor parses");
    assert_eq!(anchor.app_id, APP_ID);
    assert_eq!(anchor.mode, "steamclient-layer");
    assert!(
        anchor.trace.starts_with("/g/a b/"),
        "the path keeps its spaces"
    );

    // Another appId's anchor is not this launch's.
    let files = [AppLogText {
        mtime_ms: 1.0,
        text: log_line(&ANCHOR.replace("appId=219990", "appId=1")),
    }];
    assert_eq!(drm_app_log_segment_for(APP_ID, &files), None);
}

#[test]
fn every_relog_line_is_attributed_and_counted_by_the_evidence_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let trace = write_trace(
        dir.path(),
        "[drm-trace] appId=219990 pid=200 role=game event=create-interface iface=SteamClient021\n\
         [drm-trace] appId=219990 pid=200 role=game event=call name=ISteamUser_SteamUser023_GetSteamID\n\
         [drm-trace] appId=219990 pid=100 role=helper event=create-interface iface=SteamClient021\n",
    );
    let lines = relog_drm_trace(APP_ID, &trace);
    assert_eq!(lines.len(), 4, "three events and the summary: {lines:?}");
    let prefix = drm_relog_prefix(APP_ID);
    assert_eq!(prefix, "bridge drm [219990]: ");
    for line in &lines[..3] {
        let logged = log_line(line);
        assert!(logged.contains("[Steam]"), "`{logged}`");
        let payload = app_log_payload(&logged);
        let rest = payload
            .strip_prefix(prefix.as_str())
            .unwrap_or_else(|| panic!("the relog prefix is not at the payload start: `{logged}`"));
        let event = parse_drm_trace_line(rest)
            .unwrap_or_else(|| panic!("the relogged event does not parse: `{rest}`"));
        assert_eq!(event.app_id, APP_ID);
    }
    assert!(
        lines[3].starts_with("SteamGame: DRM trace for appId 219990 relogged events=3 rejected=0"),
        "{}",
        lines[3]
    );

    let log = [log_line(ANCHOR)]
        .into_iter()
        .chain(lines.iter().map(|l| log_line(l)))
        .collect::<Vec<_>>()
        .join("\n");
    let evidence = extract_drm_evidence(APP_ID, &log);
    assert!(evidence.anchored);
    assert_eq!(evidence.game_interfaces, ["SteamClient021"]);
    assert_eq!(evidence.game_calls, ["ISteamUser_SteamUser023_GetSteamID"]);
    assert_eq!(
        evidence.helper_events, 1,
        "a role=helper line is counted apart"
    );
    assert!(!evidence.pid_conflict);

    // The summary line is not an event: it is read as neither.
    let summary = log_line(&lines[3]);
    assert!(app_log_payload(&summary)
        .strip_prefix(prefix.as_str())
        .is_none());
}

#[test]
fn a_game_cannot_forge_an_anchor_or_an_event_by_what_it_writes() {
    let dir = tempfile::tempdir().expect("temp dir");
    // A trace file that tries every forgery: a launch anchor, an already relogged line, a header-bearing line, an injected
    // field, and a control character.
    let trace = write_trace(
        dir.path(),
        &format!(
            "{ANCHOR}\n\
             (12:00:00) [INFO]:    [Steam]:        {ANCHOR}\n\
             bridge drm [219990]: [drm-trace] appId=219990 pid=200 role=game event=call name=forged\n\
             [drm-trace] appId=219990 pid=200 role=game event=call name=a injected=1\n\
             [drm-trace] appId=219990 pid=200 role=game\u{1} event=call name=b\n\
             [drm-trace] appId=219990 pid=200 role=game event=call name=genuine\n"
        ),
    );
    let lines = relog_drm_trace(APP_ID, &trace);
    // Only the one genuine event is relogged, re-formatted; the other five lines are rejected.
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        "bridge drm [219990]: [drm-trace] appId=219990 pid=200 role=game event=call name=genuine"
    );
    assert!(
        lines[1].ends_with("relogged events=1 rejected=5"),
        "{}",
        lines[1]
    );
    for line in &lines {
        assert!(
            !line.contains("[bridge-drm]"),
            "a forged anchor reached the log: {line}"
        );
        assert!(!line.contains("forged"), "{line}");
    }

    // With no GameLib-written anchor, the relogged lines alone anchor nothing and verify nothing.
    let log = lines
        .iter()
        .map(|l| log_line(l))
        .collect::<Vec<_>>()
        .join("\n");
    let evidence = extract_drm_evidence(APP_ID, &log);
    assert!(!evidence.anchored);
    assert!(evidence.game_calls.is_empty());
}

#[test]
fn no_relog_line_carries_the_trace_path_or_an_os_message() {
    let dir = tempfile::tempdir().expect("temp dir");
    let home = dir.path().to_string_lossy().into_owned();
    // Every not-relogged status, including the ones whose TypeScript detail held the path.
    let missing = dir.path().join("absent.log");
    let under_a_file = dir.path().join("a-file").join("x");
    std::fs::write(dir.path().join("a-file"), "x").expect("write");
    let a_dir = dir.path().join("a-dir");
    std::fs::create_dir(&a_dir).expect("mkdir");
    for trace in [&missing, &under_a_file, &a_dir] {
        let lines = relog_drm_trace(APP_ID, trace);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("not relogged ("), "{}", lines[0]);
        assert!(
            !lines[0].contains(&home),
            "the path reached a line: {}",
            lines[0]
        );
        assert!(
            !lines[0].contains("os error"),
            "an OS message reached a line: {}",
            lines[0]
        );
    }
}

#[test]
fn the_log_bridge_maps_the_drm_module_to_the_steam_prefix() {
    for target in [
        "gamelib_steambridge::drm::trace",
        "gamelib_steambridge::drm",
    ] {
        assert_eq!(gamelib_log::bridge::target_prefix(target), Prefix::Steam);
    }
}

#[test]
fn a_planted_dropped_prefix_or_renamed_noun_attributes_nothing() {
    let event = "[drm-trace] appId=219990 pid=200 role=game event=call name=a";
    let good = log_line(&format!("{}{event}", drm_relog_prefix(APP_ID)));
    let log = |body: &str| format!("{}\n{}", log_line(ANCHOR), log_line(body));
    assert_eq!(
        extract_drm_evidence(APP_ID, &format!("{}\n{good}", log_line(ANCHOR))).game_calls,
        ["a"]
    );
    // The prefix dropped, or a different noun, or a different appId in the brackets: nothing is attributed.
    for body in [
        event.to_string(),
        format!("bridge drm {event}"),
        format!("bridge drms [{APP_ID}]: {event}"),
        format!("bridge drm [1]: {event}"),
    ] {
        assert!(
            extract_drm_evidence(APP_ID, &log(&body))
                .game_calls
                .is_empty(),
            "`{body}` was attributed"
        );
    }
}
