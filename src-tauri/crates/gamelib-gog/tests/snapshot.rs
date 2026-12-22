//! The library's revision and its snapshot: every write that changes the library moves `rev` once and a write that changes
//! nothing moves none, and `gog_library_snapshot` answers the whole state at one `rev`.

mod library_golden;

use std::sync::Arc;

use gamelib_gog::dispatch;
use gamelib_gog::library::{overlay, snapshot};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_store::json::Json;
use library_golden::{quick, Quick, RecordingUi};
use serde_json::{json, Value};

fn installed_entry(app: &str, version: &str) -> Value {
    json!({
        "appName": app,
        "install_path": std::env::temp_dir().to_string_lossy(),
        "executable": std::env::temp_dir().to_string_lossy(),
        "install_size": "1.00 GB",
        "is_dlc": false,
        "version": version,
        "platform": "osx",
        "buildId": "1",
        "language": "en-US",
        "installedDLCs": [],
        "installedWithDLCs": false
    })
}

fn set_installed(q: &Quick, entries: Vec<Value>) {
    store(&q.ctx, GogStore::Installed)
        .expect("the installed store")
        .set("installed", Json::from(Value::Array(entries)))
        .expect("the write");
}

fn library_entry(app: &str) -> Json {
    Json::from(json!({
        "runner": "gog", "app_name": app, "title": "Alpha", "install": { "is_dlc": false },
        "is_installed": false, "folder_name": ""
    }))
}

fn load(q: &Quick, app: &str) {
    q.ctx
        .library()
        .lock()
        .library
        .insert(app.to_string(), library_entry(app));
}

fn logged(q: &Quick, text: &str) -> usize {
    q.recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text == text)
        .count()
}

#[test]
fn a_change_moves_rev_once_and_a_write_that_changes_nothing_moves_none() {
    let q = quick(None);
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).rev, 1);

    // The same file again: nothing moved.
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).rev, 1);

    set_installed(&q, vec![installed_entry("1000000001", "2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).rev, 2);
}

#[test]
fn an_installed_file_that_only_reordered_moves_rev() {
    let q = quick(None);
    let first = installed_entry("1000000001", "1.0");
    let second = installed_entry("1000000002", "1.0");
    set_installed(&q, vec![first.clone(), second.clone()]);
    overlay::refresh_installed(&q.ctx);
    set_installed(&q, vec![second, first]);
    overlay::refresh_installed(&q.ctx);
    let snap = snapshot(&q.ctx);
    assert_eq!(snap.rev, 2);
    assert_eq!(snap.installed[0].0, "1000000002");
}

#[test]
fn a_missing_install_folder_is_in_the_snapshot_while_it_is_missing_and_warned_once_each_time() {
    let q = quick(None);
    let gone = q.root.path().join("gone");
    let record = |version: &str| {
        let mut entry = installed_entry("1000000001", version);
        entry["install_path"] = json!(gone.to_string_lossy());
        entry
    };
    let warning = "gog library: install folder missing for 1000000001";

    set_installed(&q, vec![record("1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).missing_install_folders, ["1000000001"]);
    assert_eq!(logged(&q, warning), 1, "one Warning when it became missing");

    // The record changes and the set does not: nothing is logged again.
    set_installed(&q, vec![record("2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(logged(&q, warning), 1);

    // The folder comes back: only the set moved, and that is a change.
    std::fs::create_dir_all(&gone).unwrap();
    let before = snapshot(&q.ctx).rev;
    overlay::refresh_installed(&q.ctx);
    let snap = snapshot(&q.ctx);
    assert_eq!(snap.rev, before + 1);
    assert!(snap.missing_install_folders.is_empty());

    // It goes again: a second Warning, because it became missing a second time.
    std::fs::remove_dir_all(&gone).unwrap();
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).missing_install_folders, ["1000000001"]);
    assert_eq!(logged(&q, warning), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_snapshot_op_answers_the_overlaid_games_and_the_installed_records() {
    let q = quick(None);
    load(&q, "1000000001");
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    let answer = dispatch("gog_library_snapshot", &[], &q.ctx).await.unwrap();
    let mut keys: Vec<&String> = answer.as_object().expect("an object").keys().collect();
    keys.sort();
    assert_eq!(keys, ["games", "installed", "missingInstallFolders", "rev"]);
    assert_eq!(answer["rev"], 1);
    assert_eq!(answer["games"][0]["is_installed"], true);
    assert!(answer["games"][0]["app_name"].is_string());
    assert_eq!(answer["installed"][0]["appName"], "1000000001");
    assert_eq!(
        dispatch("gog_library_snapshot", &[json!(1)], &q.ctx).await,
        Err("gog_library_snapshot:bad-args".to_string())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mac_arch_verdict_moves_rev_for_a_loaded_title_and_for_no_other() {
    let ui = Arc::new(RecordingUi::default());
    let q = quick(Some(ui.clone()));
    // A loaded title: in the in-memory library and in the persisted list.
    load(&q, "1000000001");
    cache(&q.ctx, GogCache::Library)
        .unwrap()
        .set(
            "games",
            Json::Arr(vec![
                library_entry("1000000001"),
                library_entry("1000000002"),
            ]),
        )
        .unwrap();
    let apply = |app: &'static str, verdict: &'static str| {
        let ctx = q.ctx.clone();
        async move { dispatch("gog_apply_mac_arch", &[json!(app), json!(verdict)], &ctx).await }
    };
    apply("1000000001", "64").await.unwrap();
    let snap = snapshot(&q.ctx);
    assert_eq!(snap.rev, 1);
    assert_eq!(
        snap.games[0].get("mac_arch").and_then(Json::as_str),
        Some("64")
    );

    // A title only the persisted list has: pushed to the renderer, but the in-memory library did not change. A title
    // neither has: nothing at all.
    apply("1000000002", "32").await.unwrap();
    apply("1000000003", "32").await.unwrap();
    assert_eq!(snapshot(&q.ctx).rev, 1);
    assert_eq!(
        q.emitter.pushed.lock().unwrap().len(),
        2,
        "the two held titles were pushed"
    );
    assert_eq!(
        apply("1000000001", "16").await,
        Err("gog_apply_mac_arch:bad-args".to_string())
    );
    assert!(
        ui.frames.lock().unwrap().is_empty(),
        "no frame for any of it"
    );
}
