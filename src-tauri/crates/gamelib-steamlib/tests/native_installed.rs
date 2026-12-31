//! `StateSink::is_native_installed` as the library owner answers it (quick 261231-gjo): an install in
//! Steam's own library on this host, never a bottle or bridge one on a Mac.

mod common;

use common::Fixture;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steampoll::host::StateSink;
use gamelib_store::json::Json;
use serde_json::json;
use tokio::runtime::Handle;

fn entry(app_id: &str, is_installed: bool, platform: Option<&str>) -> Json {
    let install = match platform {
        Some(platform) => json!({"install_path": "/g", "platform": platform}),
        None => json!({}),
    };
    Json::from(json!({
        "app_name": app_id,
        "runner": "steam",
        "title": "Game",
        "is_installed": is_installed,
        "install": install,
    }))
}

/// What the owner of a `host` library holding `entries` answers for each of `asked`.
fn answers(host: HostPlatform, entries: &[Json], asked: &[&str]) -> Vec<bool> {
    let fixture = Fixture::new(host);
    fixture.seed(entries, None);
    let owner = fixture.open(Handle::current());
    asked
        .iter()
        .map(|app_id| StateSink::is_native_installed(&owner, app_id))
        .collect()
}

#[tokio::test]
async fn an_installed_entry_of_the_hosts_platform_is_a_native_install() {
    let entries = [
        entry("1", true, Some("Mac")),
        // A bottle or bridge install on a Mac.
        entry("2", true, Some("Windows")),
        entry("3", false, None),
        entry("4", false, Some("Mac")),
        entry("5", true, None),
    ];
    assert_eq!(
        answers(HostPlatform::Mac, &entries, &["1", "2", "3", "4", "5", "6"]),
        [true, false, false, false, false, false]
    );
}

#[tokio::test]
async fn the_label_is_the_one_a_native_install_is_written_with() {
    for (host, label) in [
        (HostPlatform::Mac, "Mac"),
        (HostPlatform::Linux, "linux"),
        (HostPlatform::Windows, "Windows"),
    ] {
        assert_eq!(
            answers(host, &[entry("1", true, Some(label))], &["1"]),
            [true],
            "{label}"
        );
    }
}
