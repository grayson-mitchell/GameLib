//! Replays every `golden/launch` case against `gamelib_app::launch` (98.2-05).
//!
//! The goldens were recorded from the real TypeScript `launch` handler, which went with its recorder in 98.2-06 (the
//! channel is native). A launch
//! case holds the renderer's args, the hide settings, the raw reply (or rejection) the recorder fed in, every Rust
//! request and window hide in order, and the answer the renderer got. A `hides-*` case is one row of the hide
//! decision's matrix.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use gamelib_app::launch::{
    decide, hides_on_launch, run, Decision, Failure, HideSettings, LaunchPort,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 59;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/launch")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn settings_of(golden: &Value) -> HideSettings {
    let flag = |name: &str| golden["settings"][name].as_bool().unwrap();
    HideSettings {
        minimize_on_launch: flag("minimizeOnLaunch"),
        no_tray_icon: flag("noTrayIcon"),
    }
}

/// Answers the case's recorded reply and records every request and hide as the recorder wrote them.
struct Scripted<'a> {
    golden: &'a Value,
    is_mac: bool,
    calls: RefCell<Vec<Value>>,
}

impl Scripted<'_> {
    fn answer(&self, channel: &str, request: Value) -> Result<Value, String> {
        self.calls
            .borrow_mut()
            .push(json!({ "channel": channel, "args": [request] }));
        let script = &self.golden["crate"];
        match script.get("error") {
            Some(error) => Err(error.as_str().unwrap().to_string()),
            None => Ok(script["reply"].clone()),
        }
    }
}

impl LaunchPort for Scripted<'_> {
    fn hide_settings(&self) -> HideSettings {
        settings_of(self.golden)
    }

    fn is_mac(&self) -> bool {
        self.is_mac
    }

    fn hide_window(&self) {
        self.calls.borrow_mut().push(json!({ "channel": "hide" }));
    }

    fn run_funnel(&self, request: Value) -> Result<Value, String> {
        self.answer("launch_run", request)
    }

    fn play_steam(&self, app_id: &str) -> Result<Value, String> {
        self.answer("steamlaunch_play", json!({ "appId": app_id }))
    }
}

/// One launch case on one platform: the answer, the calls in order, and a decision and failure that match them.
fn replay(name: &str, golden: &Value, is_mac: bool) {
    let args = golden["args"].as_array().unwrap();
    let port = Scripted {
        golden,
        is_mac,
        calls: RefCell::new(Vec::new()),
    };
    let launched = run(args.first(), &port);
    assert_eq!(launched.answer, golden["answer"], "{name}");
    let calls = golden["calls"].as_array().unwrap();
    assert_eq!(&*port.calls.borrow(), calls, "{name}");

    let hides = calls.iter().any(|call| call["channel"] == "hide");
    match decide(args.first(), || hides) {
        Decision::Refuse => {
            assert!(calls.is_empty(), "{name}");
            assert_eq!(launched.failure, Some(Failure::Refused), "{name}");
        }
        Decision::Funnel { runner, request } => {
            assert_eq!(calls[0]["channel"], "launch_run", "{name}");
            assert_eq!(calls[0]["args"][0], request, "{name}");
            assert_eq!(request["runner"], runner, "{name}");
        }
        Decision::Steam { app_id, .. } => {
            let play = calls.last().unwrap();
            assert_eq!(play["channel"], "steamlaunch_play", "{name}");
            assert_eq!(play["args"][0]["appId"], app_id.as_str(), "{name}");
        }
    }
    // A rejected call is always reported; a Play that answered `false` is not a failed call.
    if !calls.is_empty() {
        if let Some(error) = golden["crate"].get("error") {
            let Some(Failure::Failed {
                error: reported, ..
            }) = launched.failure
            else {
                panic!("{name}: the failed call is not reported");
            };
            assert_eq!(reported, error.as_str().unwrap(), "{name}");
        } else if golden["answer"]["status"] == "done" {
            assert_eq!(launched.failure, None, "{name}");
        }
    }
}

#[test]
fn golden_launch_replays_every_case() {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "MANIFEST.json" && name.ends_with(".json"))
        .collect();
    names.sort();
    assert!(
        names.len() >= CASE_FLOOR,
        "{} golden cases, below the floor {CASE_FLOOR}",
        names.len()
    );
    assert_eq!(manifest["count"], names.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);

    let mut matrix = 0;
    for name in names {
        let golden = read_json(&dir.join(&name));
        if let Some(hides) = golden.get("hides") {
            matrix += 1;
            let is_mac = golden["isMac"].as_bool().unwrap();
            assert_eq!(
                hides_on_launch(settings_of(&golden), is_mac),
                hides.as_bool().unwrap(),
                "{name}"
            );
            continue;
        }
        // No launch case depends on the platform, so each is held on both.
        for is_mac in [false, true] {
            replay(&name, &golden, is_mac);
        }
    }
    assert_eq!(matrix, 8, "both platforms of the hide matrix");
}
