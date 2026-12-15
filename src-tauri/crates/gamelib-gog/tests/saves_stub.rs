//! The tracer of the cloud saves (92-22, D-20): one native location resolves through `gog_default_save_paths`, `gog_sync_saves`
//! hands it to a real `gamelib-gog-stub` process through the production seam (`CallRunnerSeam` over `call_runner`), and the
//! trimmed stdout is stored as the location's timestamp.
//!
//! The stub is the user's alternative binary, as in `install_stub.rs`; the case it replays reaches it through the runner host's
//! environment. A test `GogRunner` answers `auth` from 92-05's real `auth-cached` transcript and hands every other run to the
//! real seam, so the only spawn is the save-sync. The remote-config GET is `golden/saves/path--darwin--app-support`'s exchange,
//! replayed.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::http::Replay;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{golden_dir, plain_root};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

const APP: &str = "1313144493";
const TIMESTAMP: &str = "1767225600.000000";

/// Answers `auth` from the real transcript (the credentials every sync asks first) and runs everything else for real.
struct AuthThenStub {
    real: CallRunnerSeam,
}

impl GogRunner for AuthThenStub {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        if args.command_parts.get(2).map(String::as_str) == Some("auth") {
            return Box::pin(async {
                let chunks: Value = serde_json::from_str(
                    &std::fs::read_to_string(transcript("auth-cached").join("chunks.json"))
                        .unwrap(),
                )
                .unwrap();
                let stdout: String = chunks
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|c| c["pipe"] == "stdout")
                    .map(|c| c["text"].as_str().unwrap())
                    .collect();
                ExecResult {
                    stdout: stdout.trim().to_string(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                }
            });
        }
        self.real.run(args, host, sink)
    }
}

struct World {
    rig: Rig,
    log: Arc<RecordingLog>,
}

/// The remote-config exchange `path--darwin--app-support` recorded, as a `Replay` over files in `dir` (each recorded body in a
/// file beside the list, as `Replay` reads it).
fn replay_of_app_support(dir: &Path) -> Arc<Replay> {
    let case: Value = serde_json::from_str(
        &std::fs::read_to_string(golden_dir("saves").join("path--darwin--app-support.json"))
            .unwrap(),
    )
    .unwrap();
    let mut exchanges = case["http"].as_array().unwrap().clone();
    for exchange in &mut exchanges {
        let id = exchange["id"].as_str().unwrap().to_string();
        let body = exchange["response"]["body"].as_str().unwrap().to_string();
        let file = format!("{id}.body");
        std::fs::write(dir.join(&file), body).unwrap();
        exchange["response"]["bodyFile"] = json!(file);
        exchange["response"].as_object_mut().unwrap().remove("body");
    }
    std::fs::write(
        dir.join("exchanges.json"),
        serde_json::to_vec(&exchanges).unwrap(),
    )
    .unwrap();
    Arc::new(Replay::from_case(dir).expect("the recorded exchange loads"))
}

fn world() -> World {
    let home = FakeHome::new("gog-saves-stub-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altGogdlBin": STUB } }).to_string(),
    )
    .unwrap();
    let log = Arc::new(RecordingLog::default());
    let launch = launch_ctx(
        &root,
        Shutdown::new(),
        Some(log.clone() as Arc<dyn LaunchLogSink>),
    );
    let tmp = tempfile::tempdir().unwrap();
    let replay = replay_of_app_support(tmp.path());
    let ctx = GogCtx::new(
        launch.clone(),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    )
    .with_runner(Arc::new(AuthThenStub {
        real: CallRunnerSeam::new(launch),
    }))
    .with_http(replay);
    World {
        rig: Rig { home, tmp, ctx },
        log,
    }
}

/// An installed `osx` title with a v2 gogdl manifest naming the client id, and the folder its one save location names.
fn seed(world: &World) -> PathBuf {
    let ctx = &world.rig.ctx;
    let root = world.rig.home.root();
    let install = root.join("Games").join("Capture Title");
    std::fs::create_dir_all(&install).unwrap();
    let entry = Json::from(json!({
        "runner": "gog",
        "app_name": APP,
        "title": "Capture Title",
        "art_cover": "",
        "art_square": "",
        "folder_name": "Capture Title",
        "install": {},
        "is_installed": false,
        "canRunOffline": false
    }));
    cache(ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::Arr(vec![entry]))
        .unwrap();
    let record = Json::from(json!({
        "platform": "osx",
        "executable": "",
        "install_path": install.to_string_lossy(),
        "install_size": "1 GB",
        "is_dlc": false,
        "version": "1.0.12",
        "appName": APP,
        "installedDLCs": [],
        "language": "en-US",
        "buildId": "59717408887793011",
        "pinnedVersion": false
    }));
    store(ctx, GogStore::Installed)
        .unwrap()
        .set("installed", Json::Arr(vec![record]))
        .unwrap();
    refresh_installed(ctx);
    std::fs::create_dir_all(&ctx.paths.manifests_dir).unwrap();
    std::fs::write(
        ctx.paths.manifests_dir.join(APP),
        json!({ "version": 2, "clientId": "10000000000000001" }).to_string(),
    )
    .unwrap();
    let saves = root.join("Library/Application Support/Oracle Saves");
    std::fs::create_dir_all(&saves).unwrap();
    // Canonical, then plain: Windows canonicalisation answers the verbatim `\\?\C:\...` form, while `gog_default_save_paths`
    // answers the plain path (D-15, windows-latest run 49049417490). Every expectation below is built from this one plain
    // form, so the assertions are the same shape on every host; production's answer is unchanged.
    PathBuf::from(plain_root(
        &std::fs::canonicalize(saves).unwrap().to_string_lossy(),
    ))
}

fn stored(world: &World, key: &str) -> Option<Json> {
    store(&world.rig.ctx, GogStore::SaveTimestamps)
        .unwrap()
        .get(key)
}

/// The tracer: the native `Application Support` location resolves, the stub's `save-sync` download runs with the argv gogdl is
/// given, and the timestamp it printed is stored at `<app>.<name>`.
#[tokio::test]
async fn tracer_a_native_location_syncs_through_gogdl_and_stores_its_timestamp() {
    let w = world();
    let saves = seed(&w);
    let case = transcript("save-sync-download");
    let host = w.rig.host(&case);

    let paths = dispatch(
        "gog_default_save_paths",
        &[
            json!({ "appName": APP, "alreadyDefined": [], "documents": null }),
            host.clone(),
        ],
        &w.rig.ctx,
    )
    .await
    .expect("the location resolves");
    assert_eq!(
        paths,
        json!([{ "name": "saves", "location": saves.to_string_lossy() }]),
        "log: {:?}",
        w.log.all()
    );
    assert_eq!(
        w.rig.spawn_count(),
        0,
        "resolving a native path runs nothing"
    );

    let answer = dispatch(
        "gog_sync_saves",
        &[
            json!({ "appName": APP, "arg": "--skip-upload", "locations": paths }),
            host,
        ],
        &w.rig.ctx,
    )
    .await
    .expect("the sync answers");
    // The two pipes are read apart, so the order of their lines is the kernel's: the answer is both of them, whole.
    let text = answer.as_str().expect("the answer is text");
    assert!(
        text.contains(&format!("[SAVES] INFO: Downloading saves for {APP}\n"))
            && text.contains(&format!("{TIMESTAMP}\n")),
        "the answer is what gogdl printed: {text:?}"
    );
    assert_eq!(w.rig.spawn_count(), 1, "one location is one run");
    let record = w.rig.recorded();
    let argv: Vec<&str> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let location = saves.to_string_lossy().into_owned();
    assert_eq!(
        argv[2..],
        [
            "save-sync",
            location.as_str(),
            APP,
            "--os",
            "osx",
            "--ts",
            "0",
            "--name",
            "saves",
            "--skip-upload"
        ]
    );
    assert_eq!(
        stored(&w, &format!("{APP}.saves")),
        Some(Json::Str(TIMESTAMP.to_string())),
        "the trimmed stdout is the stored timestamp"
    );
    let lines = w.log.all().join("\n");
    assert!(
        lines.contains("Syncing saves for Capture Title"),
        "the sync is logged: {lines}"
    );
    println!("tracer saves locations=1 stored=1");
}

/// A second sync hands the stored timestamp back to gogdl.
#[tokio::test]
async fn the_stored_timestamp_is_the_next_syncs_ts() {
    let w = world();
    let saves = seed(&w);
    let host = w.rig.host(&transcript("save-sync-download"));
    store(&w.rig.ctx, GogStore::SaveTimestamps)
        .unwrap()
        .set(
            &format!("{APP}.saves"),
            Json::Str("1767139200.000000".into()),
        )
        .unwrap();
    let locations = json!([{ "name": "saves", "location": saves.to_string_lossy() }]);
    dispatch(
        "gog_sync_saves",
        &[
            json!({ "appName": APP, "arg": "--skip-download", "locations": locations }),
            host,
        ],
        &w.rig.ctx,
    )
    .await
    .expect("the sync answers");
    let record = w.rig.recorded();
    let argv = record["argv"].as_array().unwrap();
    assert_eq!(argv[7], "--ts");
    assert_eq!(argv[8], "1767139200.000000");
}

/// A call the op refuses spawns nothing and never echoes what was sent.
#[tokio::test]
async fn a_bad_call_spawns_nothing_and_echoes_nothing() {
    let w = world();
    let saves = seed(&w);
    let host = w.rig.host(&transcript("save-sync-download"));
    let location = json!({ "name": "saves", "location": saves.to_string_lossy() });
    let planted = "../PLANTED-APP";
    for (op, first) in [
        (
            "gog_sync_saves",
            json!({ "appName": planted, "arg": "--skip-upload", "locations": [location] }),
        ),
        (
            "gog_sync_saves",
            json!({ "appName": APP, "arg": "--skip-upload", "locations": [{ "name": "a", "location": "x\u{0}y" }] }),
        ),
        (
            "gog_sync_saves",
            json!({ "appName": APP, "arg": "--skip-upload", "locations": [location], "extra": 1 }),
        ),
        (
            "gog_sync_saves",
            json!({ "appName": APP, "arg": "--anything-at-all", "locations": [location] }),
        ),
        (
            "gog_sync_saves",
            json!({ "appName": APP, "arg": "", "locations": [location] }),
        ),
        (
            "gog_default_save_paths",
            json!({ "appName": planted, "alreadyDefined": [] }),
        ),
        (
            "gog_default_save_paths",
            json!({ "appName": APP, "alreadyDefined": [{ "name": "a" }] }),
        ),
    ] {
        let answer = dispatch(op, &[first, host.clone()], &w.rig.ctx).await;
        assert_eq!(answer, Err(format!("{op}:bad-args")));
    }
    assert_eq!(w.rig.spawn_count(), 0, "a refused call spawns nothing");
    assert!(
        !w.log.all().join("\n").contains("PLANTED"),
        "nothing sent reaches a log line"
    );
}
