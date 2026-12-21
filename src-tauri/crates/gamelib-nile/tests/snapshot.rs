//! The library's revision and its snapshot: every write that changes the library moves `rev` by one, a write that changes
//! nothing moves none, and `nile_library_snapshot` answers the whole state at one `rev`.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use common::*;
use gamelib_nile::dispatch;
use gamelib_nile::library::{install_info, load, snapshot};
use serde_json::{json, Value};

fn game(id: &str, title: &str) -> Value {
    json!({ "id": id, "product": { "id": id, "title": title, "productDetail": {
        "iconUrl": format!("https://example.invalid/{id}.png"), "details": {} } } })
}

fn seed(rig: &Rig, games: &[(&str, &str)], installed: &[&str]) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    let list: Vec<Value> = games.iter().map(|(id, t)| game(id, t)).collect();
    std::fs::write(&rig.ctx.paths.library_json, json!(list).to_string()).unwrap();
    let records: Vec<Value> = installed
        .iter()
        .map(|id| json!({ "id": id, "version": "1.0.0", "path": format!("/games/{id}"), "size": 1024 }))
        .collect();
    std::fs::write(&rig.ctx.paths.installed_json, json!(records).to_string()).unwrap();
}

#[test]
fn every_writer_moves_rev_by_one_and_a_write_that_changes_nothing_moves_none() {
    let rig = Rig::new();
    seed(&rig, &[("app-1", "One"), ("app-2", "Two")], &["app-1"]);
    let ctx = &rig.ctx;
    let rev = || snapshot(ctx).rev;

    // load: the installed map and the library entries are one write each.
    load::refresh_installed(ctx);
    assert_eq!(rev(), 1, "refreshInstalled");
    load::load_games_in_account(ctx);
    assert_eq!(rev(), 2, "loadGamesInAccount");

    // The same files again move nothing.
    load::refresh_installed(ctx);
    load::load_games_in_account(ctx);
    assert_eq!(rev(), 2);

    // `app-2` is not installed, so the write moves nothing.
    install_info::install_state(ctx, "app-2", false);
    assert_eq!(
        rev(),
        2,
        "installState(false) of a game that is not installed"
    );

    std::fs::write(
        &ctx.paths.installed_json,
        json!([{ "id": "app-1", "version": "1.0.0", "path": "/games/app-1", "size": 1024 },
               { "id": "app-2", "version": "2.0.0", "path": "/games/app-2", "size": 2048 }])
        .to_string(),
    )
    .unwrap();
    install_info::install_state(ctx, "app-2", true);
    assert_eq!(rev(), 3, "installState(true)");

    install_info::change_install_path(ctx, "app-1", "/moved/app-1");
    assert_eq!(rev(), 4, "changeGameInstallPath");

    load::remove_from_installed_config(ctx, "app-1");
    assert_eq!(rev(), 5, "removeFromInstalledConfig");
}

#[test]
fn an_installed_file_that_only_reordered_moves_rev() {
    let rig = Rig::new();
    seed(&rig, &[], &["app-1", "app-2"]);
    load::refresh_installed(&rig.ctx);
    seed(&rig, &[], &["app-2", "app-1"]);
    load::refresh_installed(&rig.ctx);
    let snap = snapshot(&rig.ctx);
    assert_eq!(snap.rev, 2);
    assert_eq!(snap.installed[0].0, "app-2");
}

#[test]
fn the_snapshot_op_answers_the_snapshot() {
    let rig = Rig::new();
    seed(&rig, &[("app-1", "One")], &["app-1"]);
    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);

    let answer = futures_block(dispatch("nile_library_snapshot", &[], &rig.ctx)).unwrap();

    assert_eq!(answer, snapshot(&rig.ctx).to_value());
    assert_eq!(answer["rev"], 2);
    assert_eq!(answer["entries"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["installed"][0]["appName"], "app-1");
    let bad = futures_block(dispatch("nile_library_snapshot", &[json!(1)], &rig.ctx));
    assert_eq!(bad, Err("nile_library_snapshot:bad-args".to_string()));
}

fn futures_block<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}
