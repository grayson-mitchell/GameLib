//! `Owner::forget_forced_windows` (quick 261230-l5r): the flag a removed bottle or bridge install leaves
//! behind when another install settles the entry.

mod common;

use common::*;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_store::json::Json;
use tokio::runtime::Handle;

const APP: &str = "1000";

fn flag(owner: &gamelib_steamlib::owner::Owner) -> Option<Json> {
    owner
        .metadata_entry(APP)?
        .get("forcedWindowsViaBottle")
        .cloned()
}

#[tokio::test]
async fn a_set_flag_is_cleared_and_the_entry_pushed_once() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game(APP)], Some(PINNED_NOW_MS));
    fx.seed_metadata(&[(
        APP.to_string(),
        parse_text(r#"{"forcedWindowsViaBottle":true}"#),
    )]);
    let owner = fx.open(Handle::current());
    fx.recording.take_emits();

    owner.forget_forced_windows(APP);
    assert_eq!(flag(&owner), Some(Json::Bool(false)));
    let emits = fx.recording.take_emits();
    assert_eq!(emits.len(), 1, "{emits:?}");
    assert_eq!(emits[0].0, "pushGameToLibrary");

    owner.forget_forced_windows(APP);
    assert_eq!(flag(&owner), Some(Json::Bool(false)));
    assert!(fx.recording.take_emits().is_empty(), "nothing was written");
}

#[tokio::test]
async fn an_unset_flag_writes_and_pushes_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game(APP)], Some(PINNED_NOW_MS));
    fx.seed_metadata(&[(APP.to_string(), parse_text(r#"{"art_cover":""}"#))]);
    let owner = fx.open(Handle::current());
    fx.recording.take_emits();
    let before = fx.file_text("steam_metadata");

    owner.forget_forced_windows(APP);
    owner.forget_forced_windows("2000");
    assert_eq!(flag(&owner), None);
    assert_eq!(fx.file_text("steam_metadata"), before);
    assert!(fx.recording.take_emits().is_empty());
}
