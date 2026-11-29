//! Replays the install-kind cases of `golden/poll_events` against the owner: the entry, the emits and
//! the bytes of the files the TS handler produced. An install-kind case is one whose every step is an
//! `installed`, `uninstalled` or `bridgeUninstalled` event; the other kinds belong to the plans that
//! port their groups (89-10, 89-11). A case that also holds an `installIncomplete` event is replayed by
//! its own test, through the resume group (`ResumeOp::MarkIncomplete`, 89-08).
//!
//! `reply` is not compared: `macArchCheck` and `bridgeAuthoritative` are answers the polls will get
//! in process once the sink is wired, not state the owner writes. A case in `deltas.json` is the TS
//! state truncated at the entry bound (D-08), checked against an independent reference.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::*;
use gamelib_steamlib::entry::STRING_MAX_CODE_POINTS;
use gamelib_steamlib::groups::{AcfSource, InstallFields, ResumeOp};
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::StateSink;
use gamelib_store::json::{Json, Obj};
use serde_json::Value;

const INSTALL_KINDS: [&str; 3] = ["installed", "uninstalled", "bridgeUninstalled"];

/// What the resume replay is known to cover today: `edge-04`, `installIncomplete-corpus`,
/// `installIncomplete-no-entry`, `installIncomplete-not-installed-entry` and the lifecycle case.
const RESUME_CASE_FLOOR: usize = 5;

/// What the install-kind replay is known to cover today. A shrunken corpus fails the test.
const INSTALL_CASE_FLOOR: usize = 31;

fn fields_of(event: &Json) -> InstallFields {
    InstallFields {
        install_path: jstr(event, "installPath").to_string(),
        size_on_disk: jstr(event, "sizeOnDisk").to_string(),
        buildid: jopt_str(event, "buildid").map(str::to_string),
        source: AcfSource::parse(jstr(event, "source")),
    }
}

/// An independent reference for the D-08 truncation (not the code under test).
fn truncated(value: &Json) -> Json {
    match value {
        Json::Str(s) => Json::Str(s.chars().take(STRING_MAX_CODE_POINTS).collect()),
        Json::Arr(items) => Json::Arr(items.iter().map(truncated).collect()),
        Json::Obj(o) => {
            let mut out = Obj::new();
            for (k, v) in o.iter() {
                out.insert_js(k.clone(), truncated(v));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

fn truncated_value(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(s.chars().take(STRING_MAX_CODE_POINTS).collect()),
        Value::Array(items) => Value::Array(items.iter().map(truncated_value).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| (k.clone(), truncated_value(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A case with at least one `installIncomplete` and nothing but install kinds besides.
fn is_resume_case(case: &Json) -> bool {
    let kinds: Vec<&str> = jarr(case, "steps")
        .iter()
        .map(|s| jstr(s.get("input").expect("input"), "kind"))
        .collect();
    kinds.contains(&"installIncomplete")
        && kinds
            .iter()
            .all(|k| *k == "installIncomplete" || INSTALL_KINDS.contains(k))
}

fn is_install_case(case: &Json) -> bool {
    jarr(case, "steps")
        .iter()
        .all(|s| INSTALL_KINDS.contains(&jstr(s.get("input").expect("input"), "kind")))
}

/// The event a step's input is, as the poll sends it.
fn event_of(input: &Json) -> StateEvent {
    serde_json::from_value(input.to_value()).expect("a state event")
}

/// Replays one case. Returns the number of steps compared.
async fn replay_case(
    id: &str,
    case: &Json,
    is_delta: bool,
    handle: tokio::runtime::Handle,
) -> usize {
    let platform = if id.contains("linux-host") {
        HostPlatform::Linux
    } else {
        HostPlatform::Mac
    };
    let fx = Fixture::new(platform);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    let owner = fx.open(handle);
    // The TS handler drops an event whose seq is not newer than the last applied one for the same
    // app. The owner has no seq (the polls call it in process), so the replay keeps the guard here to
    // know which recorded steps the TS never applied.
    let mut last_seq: HashMap<String, u64> = HashMap::new();
    let mut compared = 0;
    for (n, step) in jarr(case, "steps").iter().enumerate() {
        let input = step.get("input").expect("input");
        let app_id = jstr(input, "appId");
        let seq = as_u64(input.get("seq").expect("seq"));
        let kind = jstr(input, "kind");
        let stale = kind != "bridgeUninstalled" && last_seq.get(app_id).is_some_and(|l| seq <= *l);
        if stale {
            assert!(
                jarr(step, "emits").is_empty(),
                "{id}: step {n}: a stale event the TS consumed must have pushed nothing"
            );
        } else {
            if kind != "bridgeUninstalled" {
                last_seq.insert(app_id.to_string(), seq);
            }
            match kind {
                "installed" => {
                    // Through the trait the polls call; the reply is checked in the full replay.
                    let _ = owner.apply(event_of(input)).await;
                }
                "uninstalled" => match input.get("survivor") {
                    Some(survivor @ Json::Obj(_)) => {
                        owner.install_survivor(
                            app_id,
                            &fields_of(survivor),
                            PersistClass::Coalesced,
                        );
                    }
                    _ => {
                        owner.install_clear(app_id, PersistClass::Coalesced);
                    }
                },
                "bridgeUninstalled" => {
                    owner.bridge_uninstalled(app_id, PersistClass::Coalesced);
                }
                "installIncomplete" => {
                    owner.resume(app_id, ResumeOp::MarkIncomplete);
                }
                other => panic!("{id}: step {n}: kind `{other}` is not an install or resume kind"),
            }
        }
        assert!(
            owner.flush(Duration::from_secs(10)),
            "{id}: step {n}: flush"
        );

        let after = step.get("entryAfter").expect("entryAfter");
        let want_after = if is_delta {
            truncated(after)
        } else {
            after.clone()
        };
        match (owner.get(app_id), &want_after) {
            (None, Json::Null) => {}
            (Some(got), want) => assert_eq!(&got, want, "{id}: step {n}: entry"),
            (None, want) => panic!("{id}: step {n}: no entry, golden has {}", text_of(want)),
        }

        let want_emits: Vec<(String, Vec<Value>)> = jarr(step, "emits")
            .iter()
            .map(|e| {
                let args: Vec<Value> = jarr(e, "args").iter().map(Json::to_value).collect();
                let args = if is_delta {
                    args.iter().map(truncated_value).collect()
                } else {
                    args
                };
                (jstr(e, "channel").to_string(), args)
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
            if is_delta && name == "steam_library" {
                assert_ne!(
                    got, want,
                    "{id}: step {n}: a named delta must differ in bytes"
                );
            } else {
                assert_eq!(got, want, "{id}: step {n}: bytes of {name}");
            }
        }
        compared += 1;
    }
    compared
}

#[tokio::test]
async fn golden_poll_events_install_kinds_replay_entry_emits_and_bytes() {
    let cases = slice_cases("poll_events");
    let deltas = delta_ids("poll_events");
    for id in &deltas {
        assert!(
            cases.iter().any(|(c, _)| c == id),
            "deltas.json names a case that does not exist: {id}"
        );
    }
    let install_cases: Vec<&(String, Json)> =
        cases.iter().filter(|(_, c)| is_install_case(c)).collect();
    assert!(
        install_cases.len() >= INSTALL_CASE_FLOOR,
        "{} install-kind cases, the floor is {INSTALL_CASE_FLOOR}",
        install_cases.len()
    );
    // The tracer case is among them.
    assert!(install_cases
        .iter()
        .any(|(id, _)| id == "poll_events--installed-native-existing-entry"));

    let mut compared_cases = 0;
    let mut deltas_seen = 0;
    for (id, case) in &install_cases {
        let is_delta = deltas.contains(id);
        if is_delta {
            deltas_seen += 1;
        }
        let steps = replay_case(id, case, is_delta, tokio::runtime::Handle::current()).await;
        assert_eq!(
            steps,
            jarr(case, "steps").len(),
            "{id}: every step compared"
        );
        compared_cases += 1;
    }
    assert_eq!(
        deltas_seen,
        deltas.len(),
        "every named delta case is an install case"
    );
    assert_eq!(compared_cases, install_cases.len());
    report(&format!(
        "golden poll_events(install): compared {compared_cases}"
    ));
}

#[tokio::test]
async fn golden_poll_events_install_incomplete_cases_replay_through_the_resume_group() {
    let cases = slice_cases("poll_events");
    let resume_cases: Vec<&(String, Json)> =
        cases.iter().filter(|(_, c)| is_resume_case(c)).collect();
    assert!(
        resume_cases.len() >= RESUME_CASE_FLOOR,
        "{} resume cases, the floor is {RESUME_CASE_FLOOR}",
        resume_cases.len()
    );
    for (id, case) in &resume_cases {
        let steps = replay_case(id, case, false, tokio::runtime::Handle::current()).await;
        assert_eq!(
            steps,
            jarr(case, "steps").len(),
            "{id}: every step compared"
        );
    }
    report(&format!(
        "golden poll_events(resume): compared {}",
        resume_cases.len()
    ));
}

fn native(path: &str) -> InstallFields {
    InstallFields {
        install_path: path.to_string(),
        size_on_disk: "1048576".to_string(),
        buildid: Some("100".to_string()),
        source: AcfSource::Native,
    }
}

#[tokio::test]
async fn applying_the_same_installed_event_twice_leaves_the_same_bytes_and_pushes_twice() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let fields = native("/fake/steam/steamapps/common/TestGame");

    owner.install_set("1000", &fields, PersistClass::Coalesced);
    assert!(owner.flush(Duration::from_secs(10)));
    let once = fx.file_text("steam_library").expect("file");
    owner.install_set("1000", &fields, PersistClass::Coalesced);
    assert!(owner.flush(Duration::from_secs(10)));
    let twice = fx.file_text("steam_library").expect("file");

    assert_eq!(once, twice, "the second apply changes no byte");
    let emits = fx.recording.take_emits();
    assert_eq!(
        emits.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
        ["pushGameToLibrary", "pushGameToLibrary"]
    );
    assert_eq!(emits[0], emits[1], "and pushes the same entry");
}

#[tokio::test]
async fn an_event_for_an_app_the_library_does_not_hold_changes_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let before = fx.file_text("steam_library").expect("seeded file");
    let rev = owner.rev();

    let installed = owner.install_set("999", &native("/fake/p"), PersistClass::Immediate);
    let survivor = owner.install_survivor("999", &native("/fake/p"), PersistClass::Coalesced);
    let cleared = owner.install_clear("999", PersistClass::Coalesced);
    for reply in [installed, survivor, cleared] {
        assert_eq!(reply.entry, None, "never fabricated");
        assert_eq!(reply.rev, rev, "and the rev did not move");
    }
    assert!(owner.get("999").is_none());
    assert!(!owner.is_dirty());
    assert_eq!(owner.persist_writes(), 0);
    assert_eq!(fx.file_text("steam_library").expect("file"), before);
    assert!(fx.recording.take_emits().is_empty(), "nothing is pushed");

    // The bridge uninstall still clears the renderer's status pill for an absent app.
    let reply = owner.bridge_uninstalled("999", PersistClass::Coalesced);
    assert_eq!(reply.entry, None);
    let emits = fx.recording.take_emits();
    assert_eq!(emits.len(), 1);
    assert_eq!(emits[0].0, "gameStatusUpdate");
    assert_eq!(
        emits[0].1,
        vec![serde_json::json!({"appName": "999", "runner": "steam", "status": "done"})]
    );
    assert_eq!(fx.file_text("steam_library").expect("file"), before);
}
