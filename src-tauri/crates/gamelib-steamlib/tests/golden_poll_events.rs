//! Replays the install-kind cases of `golden/poll_events` against the owner: the entry, the emits and
//! the bytes of the files the TS handler produced.

mod common;

use std::time::Duration;

use common::*;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_store::json::Json;
use serde_json::Value;

fn fields_of(event: &Json, source_key: &str) -> InstallFields {
    InstallFields {
        install_path: jstr(event, "installPath").to_string(),
        size_on_disk: jstr(event, "sizeOnDisk").to_string(),
        buildid: jopt_str(event, "buildid").map(str::to_string),
        source: AcfSource::parse(jstr(event, source_key)),
    }
}

/// Replays one case. Returns the number of steps compared.
fn replay_case(id: &str, case: &Json, handle: tokio::runtime::Handle) -> usize {
    let platform = if id.contains("linux-host") {
        HostPlatform::Linux
    } else {
        HostPlatform::Mac
    };
    let fx = Fixture::new(platform);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    let owner = fx.open(handle);
    let mut compared = 0;
    for (n, step) in jarr(case, "steps").iter().enumerate() {
        let input = step.get("input").expect("input");
        let app_id = jstr(input, "appId");
        match jstr(input, "kind") {
            "installed" => {
                owner.install_set(app_id, &fields_of(input, "source"), PersistClass::Coalesced);
            }
            other => panic!("{id}: step {n}: kind `{other}` is not replayed yet"),
        }
        assert!(
            owner.flush(Duration::from_secs(10)),
            "{id}: step {n}: flush"
        );

        let after = step.get("entryAfter").expect("entryAfter");
        match (owner.get(app_id), after) {
            (None, Json::Null) => {}
            (Some(got), want) => assert_eq!(&got, want, "{id}: step {n}: entry"),
            (None, want) => panic!("{id}: step {n}: no entry, golden has {}", text_of(want)),
        }

        let want_emits: Vec<(String, Vec<Value>)> = jarr(step, "emits")
            .iter()
            .map(|e| {
                (
                    jstr(e, "channel").to_string(),
                    jarr(e, "args").iter().map(Json::to_value).collect(),
                )
            })
            .collect();
        assert_eq!(
            fx.recording.take_emits(),
            want_emits,
            "{id}: step {n}: emits"
        );

        let sha = step.get("fileSha256").expect("fileSha256");
        for name in ["steam_library", "steam_sync"] {
            let want = jopt_str(sha, name).map(str::to_string);
            let got = fx.file_text(name).map(|t| sha256_hex(&t));
            assert_eq!(got, want, "{id}: step {n}: bytes of {name}");
        }
        compared += 1;
    }
    compared
}

#[tokio::test]
async fn tracer_installed_native_existing_entry() {
    let cases = slice_cases("poll_events");
    let (id, case) = cases
        .iter()
        .find(|(id, _)| id == "poll_events--installed-native-existing-entry")
        .expect("the tracer case");
    let steps = replay_case(id, case, tokio::runtime::Handle::current());
    assert_eq!(steps, 1);
}
