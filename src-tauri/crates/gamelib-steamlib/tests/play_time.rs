//! The play time Steam's own file gives after a game ended (quick 261230-tdo): each number only grows, the rest of `extra`
//! stays, and only a change is pushed.

mod common;

use common::*;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_store::json::Json;

#[tokio::test]
async fn a_larger_play_time_is_shown_and_a_smaller_or_equal_one_changes_nothing() {
    let fx = Fixture::new(HostPlatform::Linux);
    let mut played = game("70");
    if let Json::Obj(o) = &mut played {
        let extra = r#"{"reqs":[],"steamPlaytimeMinutes":60,"steamLastPlayed":100}"#;
        o.insert_js("extra", parse_text(extra));
    }
    fx.seed(&[played, game("80")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    fx.recording.take_emits();

    owner.play_time_set("70", Some(60), Some(90));
    owner.play_time_set("70", None, Some(-1));
    // An entry with no store data yet, and an app the library does not hold.
    owner.play_time_set("80", Some(5), Some(5));
    owner.play_time_set("90", Some(5), Some(5));
    assert!(fx.recording.take_emits().is_empty());

    owner.play_time_set("70", Some(75), Some(200));
    let extra = parse_text(r#"{"reqs":[],"steamPlaytimeMinutes":75,"steamLastPlayed":200}"#);
    let emits = fx.recording.take_emits();
    assert_eq!(emits.len(), 1);
    assert_eq!(emits[0].0, "pushGameToLibrary");
    assert_eq!(emits[0].1[0]["extra"], extra.to_value());
    assert_eq!(owner.get("70").unwrap().get("extra"), Some(&extra));
}
