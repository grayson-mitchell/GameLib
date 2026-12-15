//! `gog_setup`'s app name is a path segment (the manifest `gog_store/installed/<app>.json`, the support folder, the redist
//! folder), so the op refuses one that is not plain before any of them is built (92-33, review WR-05, D-13; 92.1 may give the
//! op a channel). The proof goes through the crate's `dispatch`, as a caller reaches the op.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::Rig;
use gamelib_gog::dispatch;
use serde_json::{json, Value};

const BAD_ARGS: &str = "gog_setup:bad-args";

/// Every path under `root`, relative, with directories marked, so a test can say nothing was created or removed.
fn tree(root: &Path) -> BTreeSet<String> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let is_dir = path.is_dir();
            out.insert(format!(
                "{}{}",
                rel.to_string_lossy(),
                if is_dir { "/" } else { "" }
            ));
            if is_dir {
                walk(&path, root, out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

fn setup_args(rig: &Rig, app_name: &str) -> Vec<Value> {
    vec![
        json!({
            "appName": app_name,
            "gameInfo": { "title": "Some Game", "install": {} },
        }),
        rig.host(&rig.tmp.path().join("case.json")),
    ]
}

#[tokio::test]
async fn a_name_that_is_not_plain_is_refused_before_anything_is_built_or_read() {
    for name in [
        "..\\..\\x",
        "../x",
        "a/b",
        "/abs",
        "C:\\x",
        "",
        "-x",
        ".",
        "..",
        "a b",
        "x\0y",
    ] {
        let (rig, log) = Rig::logged();
        let before = tree(rig.home.root());
        let answer = dispatch("gog_setup", &setup_args(&rig, name), &rig.ctx).await;
        assert_eq!(answer, Err(BAD_ARGS.to_string()), "name {name:?}");
        assert_eq!(
            tree(rig.home.root()),
            before,
            "name {name:?} changed the profile"
        );
        assert!(!rig.spawns().exists(), "name {name:?} started a process");
        let logged = log.all();
        assert!(
            logged.iter().all(|line| !line.contains("Setup:")),
            "name {name:?} started the setup: {logged:?}"
        );
    }
}

#[tokio::test]
async fn a_plain_name_passes_the_check() {
    for name in ["1207658930", "gog-redist", "some_game-2"] {
        let (rig, _log) = Rig::logged();
        let answer = dispatch("gog_setup", &setup_args(&rig, name), &rig.ctx).await;
        assert_ne!(answer, Err(BAD_ARGS.to_string()), "name {name:?}");
    }
}
