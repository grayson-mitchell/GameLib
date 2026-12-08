//! `disk::third_party`, the list of games a third-party launcher owns (91.1-18). The golden replays pin what the TS
//! recorded and where the Rust deliberately differs (`golden/library/deltas.json`, `golden/flows/deltas.json`); these
//! tests pin the fixed behaviour directly, byte for byte, on a real file.

#[allow(dead_code)]
mod common;

use common::Rig;
use gamelib_legendary::disk::third_party;

const TWO: &[u8] = br#"[["ThirdA","Windows"],["ThirdB","Mac"]]"#;

fn rig_with(list: Option<&[u8]>) -> Rig {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.ctx.paths.config_dir).unwrap();
    if let Some(bytes) = list {
        std::fs::write(&rig.ctx.paths.third_party_installed_json, bytes).unwrap();
    }
    rig
}

fn file(rig: &Rig) -> Option<Vec<u8>> {
    std::fs::read(&rig.ctx.paths.third_party_installed_json).ok()
}

#[test]
fn removing_an_app_that_is_not_listed_leaves_the_file_byte_equal() {
    let rig = rig_with(Some(TWO));
    third_party::remove_installed_game(&rig.ctx, "NotThere").unwrap();
    assert_eq!(file(&rig).as_deref(), Some(TWO));
}

#[test]
fn removing_a_listed_app_removes_only_that_entry() {
    for (app, want) in [
        ("ThirdA", &br#"[["ThirdB","Mac"]]"#[..]),
        ("ThirdB", &br#"[["ThirdA","Windows"]]"#[..]),
    ] {
        let rig = rig_with(Some(TWO));
        third_party::remove_installed_game(&rig.ctx, app).unwrap();
        assert_eq!(file(&rig).as_deref(), Some(want), "{app}");
    }
}

#[test]
fn removing_from_a_file_that_cannot_be_read_does_not_rewrite_it() {
    let rig = rig_with(Some(b"{not json"));
    third_party::remove_installed_game(&rig.ctx, "ThirdA").unwrap();
    assert_eq!(file(&rig).as_deref(), Some(&b"{not json"[..]));
    // An absent file stays absent.
    let rig = rig_with(None);
    third_party::remove_installed_game(&rig.ctx, "ThirdA").unwrap();
    assert_eq!(file(&rig), None);
}
