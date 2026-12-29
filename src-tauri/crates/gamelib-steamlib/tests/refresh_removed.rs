//! Which of the entries a Refresh removes the owner reports as in use (quick 261229-c3h). The caller keeps
//! the `steam_metadata` of those.

mod common;

use common::*;
use gamelib_steamlib::groups::ResumeOp;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_store::json::Json;

/// [`game`] with `is_installed` and `install` replaced.
fn held(app_id: &str, is_installed: bool, install: Option<&str>) -> Json {
    let mut entry = game(app_id);
    if let Json::Obj(o) = &mut entry {
        o.insert_js("is_installed", Json::Bool(is_installed));
        match install {
            Some(text) => {
                o.insert_js("install", parse_text(text));
            }
            None => {
                o.remove("install");
            }
        }
    }
    entry
}

#[tokio::test]
async fn a_removed_entry_is_in_use_when_it_is_installed_or_holds_an_install_record() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[
            held("1", false, Some("{}")),
            held("2", false, None),
            held("3", true, Some(r#"{"platform":"Mac"}"#)),
            game("4"),
            game("5"),
            held("6", true, Some("{}")),
        ],
        Some(PINNED_NOW_MS),
    );
    let owner = fx.open(tokio::runtime::Handle::current());
    // A resume marker and an install-start record, as the installer writes them.
    owner.resume("4", ResumeOp::MarkIncomplete);
    owner.resume(
        "5",
        ResumeOp::MarkStarted {
            target_steamapps_dir: "/fake/steamapps".to_string(),
            installdir: "G5".to_string(),
            installed_at_start: false,
        },
    );

    // The result lists 6 alone.
    let reply: RefreshReply = owner.apply_refresh(RefreshInput {
        entries: vec![game("6")],
        synced_at_ms: PINNED_NOW_MS,
    });

    assert_eq!(reply.removed, ["1", "2", "3", "4", "5"]);
    assert_eq!(reply.removed_in_use, ["3", "4", "5"]);
}
