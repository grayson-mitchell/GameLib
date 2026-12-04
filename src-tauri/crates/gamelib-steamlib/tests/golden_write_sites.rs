//! Replays the install-group write sites of `golden/write_sites` against the owner: `forceUninstall`
//! (site 4, `install_clear`), `markBridgeGameInstalled` (site 5, `bridge_installed`) and
//! `markBridgeGameUninstalled` (site 6, `bridge_uninstalled`), each with an existing and an absent entry.
//! The entry, the pushes and the bytes of the files are compared; an absent entry is never fabricated.
//!
//! `pollUninstallOnce` (site 14) is `Owner::uninstall_observe`: its eleven cases replay below, each over a
//! reader scripted with the manifest states the oracle scripted, and compare the entry, the pushes, the
//! status and the notification in order, and the bytes of the three store files.
//!
//! The other sites of the slice belong to the plans that port their groups: `findGameInfo` (3) and the
//! known-fix seed (7, 8 mac_arch).
//!
//! A case or rule named in `write_sites/deltas.json` is a deliberate fix of a TS quirk (quick 261203-qap):
//! its expectation is derived here from the recordings, never written by hand, and the recordings stay as
//! the TypeScript wrote them. The recorder (`steamLibWriteSites.oracle.test.ts`) was deleted in 89-19, so no
//! case is ever re-recorded: `deltas.json` is the record of each difference.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::{HostPlatform, KnownFixReport, OwnerHost};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::reconcile::{InstalledMap, ReconcileFs};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_steampoll::host::{Notification, NotifyText};
use gamelib_store::json::Json;
use serde_json::Value;
use tokio::runtime::Handle;

const APP: &str = "1000";
const SITES: [&str; 3] = [
    "forceUninstall",
    "markBridgeGameInstalled",
    "markBridgeGameUninstalled",
];

/// The keys of `write_sites/deltas.json` this file's replays account for (quick 261203-qap).
const DELTAS: [&str; 3] = [SURVIVOR_RULE, NO_ENTRY, SIZE_NOT_NUMERIC];

/// Todo (b): every root confirmed absent and no entry. The TS sent `done` and an untitled
/// `notify.uninstalled`; the owner sends the status alone.
const NO_ENTRY: &str = "write_sites--poll-uninstall-native-no-entry";

/// Todo (c): a surviving copy whose SizeOnDisk is not a number. The TS threw before any effect; the owner
/// coerces the size to 0 bytes and re-points the entry.
const SIZE_NOT_NUMERIC: &str = "write_sites--poll-uninstall-size-not-numeric";

/// The recorded case the size delta is derived from: it differs from [`SIZE_NOT_NUMERIC`] only in SizeOnDisk.
const NATIVE_SURVIVOR: &str = "write_sites--poll-uninstall-native-survivor";

/// The install poll's handler path, which recorded a SizeOnDisk that is not a number as `0 B`.
const EDGE_NON_NUMERIC_SIZE: &str =
    "poll_events--edge-03-installed-non-numeric-size-64-char-buildid";

/// Todo (a): a surviving copy with no entry. No case records it (the oracle was retired in 89-19), so the
/// rule is derived from each recorded survivor case with the library emptied.
const SURVIVOR_RULE: &str = "uninstall-survivor-without-an-entry";
const SURVIVORS: [&str; 3] = [
    "write_sites--poll-uninstall-bottle-survivor",
    "write_sites--poll-uninstall-bridge-survivor",
    NATIVE_SURVIVOR,
];

#[tokio::test]
async fn golden_write_sites_install_group_cases_replay_entry_pushes_and_bytes() {
    let cases = slice_cases("write_sites");
    let (count, floor) = manifest("write_sites");
    assert_eq!(cases.len() as u64, count);
    assert!(cases.len() as u64 >= floor);
    let mut compared = 0;
    for (id, case) in &cases {
        let steps = jarr(case, "steps");
        let site = jstr(steps[0].get("input").expect("input"), "site");
        if !SITES.contains(&site) {
            continue;
        }
        let fx = Fixture::new(HostPlatform::Mac);
        let (library, synced_at) = seed_of(case);
        fx.seed(&library, synced_at);
        let owner = fx.open(Handle::current());
        for (n, step) in steps.iter().enumerate() {
            let input = step.get("input").expect("input");
            match jstr(input, "site") {
                "forceUninstall" => {
                    owner.install_clear(APP, PersistClass::Coalesced);
                }
                "markBridgeGameInstalled" => {
                    owner.bridge_installed(
                        APP,
                        jstr(input, "installPath"),
                        PersistClass::Coalesced,
                    );
                }
                "markBridgeGameUninstalled" => {
                    owner.bridge_uninstalled(APP, PersistClass::Coalesced);
                }
                other => panic!("{id}: {other}"),
            }
            assert!(
                owner.flush(Duration::from_secs(10)),
                "{id}: step {n}: flush"
            );

            let want_after = match step.get("entryAfter").expect("entryAfter") {
                Json::Null => None,
                other => Some(other.clone()),
            };
            assert_eq!(owner.get(APP), want_after, "{id}: step {n}: entry");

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
                "{id}: step {n}: pushes"
            );

            let sha = step.get("fileSha256").expect("fileSha256");
            for name in ["steam_library", "steam_sync"] {
                assert_eq!(
                    fx.file_text(name).map(|t| sha256_hex(&t)),
                    jopt_str(sha, name).map(str::to_string),
                    "{id}: step {n}: bytes of {name}"
                );
            }
        }
        compared += 1;
    }
    assert_eq!(
        compared, 6,
        "force-uninstall, bridge-installed and bridge-uninstalled, each twice"
    );
    report(&format!("golden write_sites(install): compared {compared}"));
}

// ---------------------------------------------------------------------------------------------
// pollUninstallOnce (site 14): Owner::uninstall_observe
// ---------------------------------------------------------------------------------------------

/// The manifest states the oracle scripted for one case, by source; a source it did not script is absent.
struct ScriptedStates {
    states: HashMap<&'static str, AcfState>,
}

impl ScriptedStates {
    fn from_input(input: &Json) -> ScriptedStates {
        let mut states = HashMap::new();
        if let Some(Json::Obj(acf)) = input.get("acf") {
            for (source, state) in acf.iter() {
                let key = match source.as_str() {
                    "native" => "native",
                    "bottle" => "bottle",
                    "bridge" => "bridge",
                    other => panic!("an unknown source {other}"),
                };
                let state: AcfState =
                    serde_json::from_value(state.to_value()).expect("a recorded manifest state");
                states.insert(key, state);
            }
        }
        ScriptedStates { states }
    }
}

impl ReconcileFs for ScriptedStates {
    fn installed(&self, _: &PollRoots, _: AcfSource) -> Result<InstalledMap, String> {
        panic!("an uninstall observation reads no install map");
    }
    fn downloading(&self, _: &PollRoots) -> Option<Vec<String>> {
        panic!("an uninstall observation scans nothing");
    }
    fn breadcrumb_installed(&self, _: &str, _: &str) -> bool {
        panic!("an uninstall observation checks no breadcrumb");
    }
    fn read_state(&self, _: &PollRoots, _: &str, source: AcfSource) -> AcfState {
        let key = match source {
            AcfSource::Native => "native",
            AcfSource::Bottle => "bottle",
            AcfSource::Bridge => "bridge",
        };
        self.states.get(key).cloned().unwrap_or(AcfState::Absent)
    }
}

/// The value writes (not the `__timestamp.` frames of the same write) the TS made to one store.
fn ts_value_writes(step: &Json, store: &str) -> usize {
    jarr(step, "storeWrites")
        .iter()
        .filter(|w| jstr(w, "store") == store && !jstr(w, "key").starts_with("__timestamp."))
        .count()
}

/// Sets the key at the end of `path` on a parsed value, in place: every key along it must exist.
fn set_at(v: &mut Json, path: &[&str], value: Json) {
    let (last, parents) = path.split_last().expect("a path");
    let mut at = v;
    for key in parents {
        at = match at {
            Json::Obj(o) => o.get_mut(key).unwrap_or_else(|| panic!("missing `{key}`")),
            other => panic!("not an object at `{key}`: {other:?}"),
        };
    }
    match at {
        Json::Obj(o) => assert!(
            o.insert_js(*last, value).is_some(),
            "`{last}` is replaced in place"
        ),
        other => panic!("not an object at `{last}`: {other:?}"),
    }
}

/// What [`SIZE_NOT_NUMERIC`] is expected to do (quick 261203-qap, todo c).
struct SizeDelta {
    entry: Json,
    events: Vec<(String, Vec<Value>)>,
    library_sha: String,
    library_writes: usize,
}

/// Derives [`SizeDelta`] from the recordings: [`NATIVE_SURVIVOR`] (the same seed and input but for
/// SizeOnDisk) with its `install_size` replaced by the `0 B` [`EDGE_NON_NUMERIC_SIZE`] recorded, the bytes
/// built from the size case's own recorded file by `library_text_after`.
fn size_not_numeric_expectation(cases: &[(String, Json)], size_case: &Json) -> SizeDelta {
    let native = &cases
        .iter()
        .find(|(id, _)| id == NATIVE_SURVIVOR)
        .expect("the native survivor case is recorded")
        .1;
    assert_eq!(
        size_case.get("seed"),
        native.get("seed"),
        "the two cases have equal seeds"
    );
    let size_step = &jarr(size_case, "steps")[0];
    let native_step = &jarr(native, "steps")[0];
    let mut size_input = size_step.get("input").expect("input").clone();
    let mut native_input = native_step.get("input").expect("input").clone();
    assert_ne!(size_input, native_input, "the inputs differ");
    for input in [&mut size_input, &mut native_input] {
        set_at(input, &["acf", "bottle", "sizeOnDisk"], Json::Null);
    }
    assert_eq!(
        size_input, native_input,
        "the inputs are equal except for acf.bottle.sizeOnDisk"
    );

    let edge = parse_file(&golden_dir("poll_events").join(format!("{EDGE_NON_NUMERIC_SIZE}.json")));
    let zero = jarr(&edge, "steps")[0]
        .get("entryAfter")
        .and_then(|e| e.get("install"))
        .and_then(|i| i.get("install_size"))
        .cloned()
        .expect("the recorded install_size");
    assert_eq!(
        zero,
        Json::Str("0 B".to_string()),
        "the handler path recorded 0 B"
    );
    let mut entry = native_step.get("entryAfter").expect("entryAfter").clone();
    assert_ne!(
        entry.get("install").and_then(|i| i.get("install_size")),
        Some(&zero),
        "the native survivor's recorded size is not 0 B, so the delta is not vacuous"
    );
    set_at(&mut entry, &["install", "install_size"], zero.clone());

    let events = golden_events(native_step)
        .into_iter()
        .map(|(channel, mut args)| {
            if channel == "pushGameToLibrary" {
                args[0]["install"]["install_size"] = zero.to_value();
            }
            (channel, args)
        })
        .collect();
    let library_sha = sha256_hex(&library_text_after(size_step, &[entry.clone()]));
    let library_writes = ts_value_writes(native_step, "store_cache/steam_library").min(1);
    assert_eq!(library_writes, 1, "the native survivor wrote the library");
    SizeDelta {
        entry,
        events,
        library_sha,
        library_writes,
    }
}

#[tokio::test]
async fn golden_write_sites_uninstall_cases_replay_entry_pushes_notifications_and_bytes() {
    let cases = slice_cases("write_sites");
    let expected = cases
        .iter()
        .filter(|(id, _)| id.starts_with("write_sites--poll-uninstall-"))
        .count();
    // The one recorded TS throw is the size case's, which is now a delta: no other case had an assertion on
    // a throw to lose.
    let threw: Vec<&str> = cases
        .iter()
        .filter(|(_, case)| {
            jarr(case, "steps")
                .iter()
                .any(|s| s.get("reply").is_some_and(|r| r.get("threw").is_some()))
        })
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(threw, [SIZE_NOT_NUMERIC], "the recorded throws");
    let mut compared = 0;
    for (id, case) in &cases {
        let step = &jarr(case, "steps")[0];
        let input = step.get("input").expect("input");
        if jstr(input, "site") != "pollUninstallOnce" {
            continue;
        }
        assert_eq!(jarr(case, "steps").len(), 1, "{id}: one observation");

        let counts = Arc::new(Counts::default());
        let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
        let (library, synced_at) = seed_of(case);
        fx.seed(&library, synced_at);
        let metadata = seed_metadata_of(case);
        if !metadata.is_empty() {
            fx.seed_metadata(&metadata);
        }
        let before = ["steam_library", "steam_sync", "steam_metadata"]
            .map(|name| (name, fx.file_text(name)));
        counts.reset();
        let timeline = Timeline::new(HostPlatform::Mac);
        let owner = fx.open_with_host(Handle::current(), timeline.clone());

        let source = AcfSource::parse(jstr(input, "source"));
        let roots = PollRoots {
            steam_root: "<HOME>/Steam".to_string(),
            bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
            bridge_steamapps_root: Some("/fake/bridge/steamapps".to_string()),
        };
        // Not allowlisted, so not bridge-authoritative: the oracle's cases never set it.
        let bridge_authoritative = owner.is_bridge_authoritative(APP, false);
        assert!(!bridge_authoritative);
        let fs = ScriptedStates::from_input(input);
        owner.uninstall_observe_with(&fs, APP, source, &roots, bridge_authoritative);
        assert!(owner.flush(Duration::from_secs(10)), "{id}: flush");

        let size_delta =
            (id == SIZE_NOT_NUMERIC).then(|| size_not_numeric_expectation(&cases, case));
        let want_after = match (&size_delta, step.get("entryAfter").expect("entryAfter")) {
            (Some(d), _) => Some(d.entry.clone()),
            (None, Json::Null) => None,
            (None, other) => Some(other.clone()),
        };
        assert_eq!(owner.get(APP), want_after, "{id}: entry");
        let recorded = golden_events(step);
        let want_events = if let Some(d) = &size_delta {
            d.events.clone()
        } else if id == NO_ENTRY {
            // Quick 261203-qap, todo (b): the recorded untitled "Game Uninstalled" is not sent. The recording
            // held exactly that one notification, so the delta cannot pass vacuously.
            let shows: Vec<&Vec<Value>> = recorded
                .iter()
                .filter(|(c, _)| c == "notification:show")
                .map(|(_, args)| args)
                .collect();
            assert_eq!(
                shows,
                [&vec![
                    serde_json::json!({"title": "", "body": "notify.uninstalled"})
                ]],
                "{id}: the recording held one untitled uninstalled toast"
            );
            recorded
                .into_iter()
                .filter(|(c, _)| c != "notification:show")
                .collect()
        } else {
            recorded
        };
        assert_eq!(
            timeline.take(),
            want_events,
            "{id}: pushes, status and notification in order"
        );

        let sha = step.get("fileSha256").expect("fileSha256");
        for name in ["steam_library", "steam_sync", "steam_metadata"] {
            let now = fx.file_text(name);
            let want_sha = match &size_delta {
                Some(d) if name == "steam_library" => Some(d.library_sha.clone()),
                _ => jopt_str(sha, name).map(str::to_string),
            };
            assert_eq!(
                now.as_deref().map(sha256_hex),
                want_sha,
                "{id}: bytes of {name}"
            );
            let was = before
                .iter()
                .find(|(n, _)| *n == name)
                .expect("before")
                .1
                .clone();
            let want_writes = match &size_delta {
                Some(d) if name == "steam_library" => d.library_writes,
                _ if now == was => 0,
                _ => ts_value_writes(step, &format!("store_cache/{name}")).min(1),
            };
            assert_eq!(counts.of(name), want_writes, "{id}: writes of {name}");
        }

        if size_delta.is_some() {
            assert!(
                !timeline
                    .log_lines()
                    .iter()
                    .any(|l| l.contains("not a number")),
                "{id}: the size is coerced, not refused: {:?}",
                timeline.log_lines()
            );
        }
        compared += 1;
    }
    assert_eq!(
        compared, expected,
        "every poll-uninstall case is replayed (a case with another site name would be skipped)"
    );
    assert_eq!(compared, 11, "the recorded poll-uninstall cases");
    report(&format!(
        "golden write_sites(uninstall): compared {compared}"
    ));
}

/// A host that forwards every call to a [`Timeline`] and also keeps each whole [`Notification`], params and
/// all (the timeline keeps only the title and the body key).
struct Capturing {
    timeline: Arc<Timeline>,
    notes: Mutex<Vec<Notification>>,
}

impl OwnerHost for Capturing {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        self.timeline.emit_frontend(channel, args);
    }
    fn notify(&self, n: Notification) {
        self.notes.lock().unwrap().push(n.clone());
        self.timeline.notify(n);
    }
    fn send_frame(&self, channel: &str, args: Vec<Value>) {
        self.timeline.send_frame(channel, args);
    }
    fn report_known_fix(&self, report: KnownFixReport) {
        self.timeline.report_known_fix(report);
    }
    fn host_platform(&self) -> HostPlatform {
        self.timeline.host_platform()
    }
    fn log(&self, line: &str) {
        self.timeline.log(line);
    }
}

/// One observation of a recorded case, seeded with `library` instead of the recorded one.
struct Observed {
    entry: Option<Json>,
    events: Vec<(String, Vec<Value>)>,
    notes: Vec<Notification>,
    /// `(file, text before the op, text after it, writes to it)`.
    files: Vec<(&'static str, Option<String>, Option<String>, usize)>,
}

fn observe(case: &Json, library: &[Json]) -> Observed {
    let step = &jarr(case, "steps")[0];
    let input = step.get("input").expect("input");
    let counts = Arc::new(Counts::default());
    let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
    let (_, synced_at) = seed_of(case);
    fx.seed(library, synced_at);
    assert!(
        seed_metadata_of(case).is_empty(),
        "no recorded survivor seeds metadata"
    );
    let names = ["steam_library", "steam_sync", "steam_metadata"];
    let before = names.map(|name| fx.file_text(name));
    counts.reset();
    let host = Arc::new(Capturing {
        timeline: Timeline::new(HostPlatform::Mac),
        notes: Mutex::new(Vec::new()),
    });
    let owner = fx.open_with_host(Handle::current(), host.clone());
    let roots = PollRoots {
        steam_root: "<HOME>/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: Some("/fake/bridge/steamapps".to_string()),
    };
    let fs = ScriptedStates::from_input(input);
    let source = AcfSource::parse(jstr(input, "source"));
    owner.uninstall_observe_with(&fs, APP, source, &roots, false);
    assert!(owner.flush(Duration::from_secs(10)), "flush");
    let files = names
        .iter()
        .zip(before)
        .map(|(name, was)| (*name, was, fx.file_text(name), counts.of(name)))
        .collect();
    let notes = host.notes.lock().unwrap().clone();
    Observed {
        entry: owner.get(APP),
        events: host.timeline.take(),
        notes,
        files,
    }
}

#[tokio::test]
async fn a_surviving_copy_without_an_entry_sends_the_copy_survives_notice_and_writes_nothing() {
    let cases = slice_cases("write_sites");
    for id in SURVIVORS {
        let case = &cases
            .iter()
            .find(|(c, _)| c == id)
            .unwrap_or_else(|| panic!("{id} is recorded"))
            .1;
        let step = &jarr(case, "steps")[0];
        let recorded = golden_events(step);
        let count = |channel: &str, body: Option<&str>| {
            recorded
                .iter()
                .filter(|(c, args)| c == channel && body.is_none_or(|b| args[0]["body"] == b))
                .count()
        };
        assert_eq!(
            count("pushGameToLibrary", None),
            1,
            "{id}: one recorded push"
        );
        assert_eq!(
            count(
                "notification:show",
                Some("gamelib:steam.uninstall.copySurvives")
            ),
            1,
            "{id}: one recorded copy-survives notice"
        );
        // Quick 261203-qap, todo (a): the recorded events without the push (there is no entry to push), and
        // the notice titled with nothing (there is no entry to name).
        let want: Vec<(String, Vec<Value>)> = recorded
            .iter()
            .filter(|(c, _)| c != "pushGameToLibrary")
            .cloned()
            .map(|(channel, mut args)| {
                if channel == "notification:show" {
                    args[0]["title"] = Value::from("");
                }
                (channel, args)
            })
            .collect();

        let (library, _) = seed_of(case);
        let with = observe(case, &library);
        assert_eq!(with.events, recorded, "{id}: with its entry, as recorded");
        let without = observe(case, &[]);
        assert_eq!(without.entry, None, "{id}: no entry is fabricated");
        assert_eq!(
            without.events, want,
            "{id}: status, then the copy-survives notice"
        );
        assert!(
            !without
                .events
                .iter()
                .any(|(_, args)| args[0]["body"] == "notify.uninstalled"),
            "{id}: never Game Uninstalled"
        );
        for (name, was, now, writes) in &without.files {
            assert_eq!(now, was, "{id}: {name} is untouched");
            assert_eq!(*writes, 0, "{id}: no write to {name}");
        }
        assert_eq!(with.notes.len(), 1, "{id}: one notice with the entry");
        assert_eq!(without.notes.len(), 1, "{id}: one notice without it");
        assert_eq!(
            without.notes[0].body, with.notes[0].body,
            "{id}: the same key, default, removed and survivor labels as with the entry"
        );
        assert_eq!(
            without.notes[0].title,
            NotifyText::Literal(String::new()),
            "{id}: an empty title"
        );
        match &without.notes[0].body {
            NotifyText::Key { key, params, .. } => {
                assert_eq!(key, "gamelib:steam.uninstall.copySurvives");
                for label in ["removed", "survivor"] {
                    assert!(
                        params
                            .get(label)
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty()),
                        "{id}: the {label} label is a non-empty string"
                    );
                }
            }
            other => panic!("{id}: not a keyed body: {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_confirmed_absent_bottle_clears_the_forced_windows_flag_and_nothing_else() {
    let cases = slice_cases("write_sites");
    let (_, case) = cases
        .iter()
        .find(|(id, _)| id == "write_sites--poll-uninstall-forced-windows-cleared")
        .expect("the case is recorded");
    let fx = Fixture::new(HostPlatform::Mac);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    fx.seed_metadata(&seed_metadata_of(case));
    let owner = fx.open(Handle::current());
    let keys = |m: &Json| match m {
        Json::Obj(o) => o.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(),
        other => panic!("not an object: {other:?}"),
    };
    let before = owner.metadata_entry(APP).expect("seeded");
    assert_eq!(
        before.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(true))
    );
    let roots = PollRoots {
        steam_root: "<HOME>/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: None,
    };
    let fs = ScriptedStates {
        states: HashMap::new(),
    };
    owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
    let after = owner.metadata_entry(APP).expect("still there");
    assert_eq!(
        after.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(false)),
        "the flag is false, not removed"
    );
    assert_eq!(
        keys(&after),
        keys(&before),
        "the other keys are in place and in order"
    );
    for key in ["art_cover", "art_square", "extra"] {
        assert_eq!(after.get(key), before.get(key), "{key} is untouched");
    }

    // A flag that is already false, or absent, is not written again; a native source never touches it.
    let writes = {
        let counts = Arc::new(Counts::default());
        let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
        fx.seed(&library, synced_at);
        fx.seed_metadata(&[(
            APP.to_string(),
            parse_text(r#"{"art_cover":"","forcedWindowsViaBottle":false}"#),
        )]);
        counts.reset();
        let owner = fx.open(Handle::current());
        owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
        counts.of("steam_metadata")
    };
    assert_eq!(writes, 0, "false stays false without a write");

    let native = {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&library, synced_at);
        fx.seed_metadata(&seed_metadata_of(case));
        let owner = fx.open(Handle::current());
        owner.uninstall_observe_with(&fs, APP, AcfSource::Native, &roots, false);
        owner.metadata_entry(APP).expect("seeded")
    };
    assert_eq!(
        native.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(true)),
        "only a bottle or bridge source clears it"
    );
}

/// Quick 261204-nnf: when the survivor probe defers after a forced-Windows clear, no uninstall edit follows to
/// push the entry, so the observation pushes it as held; a clear that wrote nothing pushes nothing.
#[tokio::test]
async fn a_deferred_observation_pushes_the_entry_after_the_forced_windows_clear() {
    let cases = slice_cases("write_sites");
    let (_, case) = cases
        .iter()
        .find(|(id, _)| id == "write_sites--poll-uninstall-forced-windows-cleared")
        .expect("the case is recorded");
    let (library, synced_at) = seed_of(case);
    let seeded_meta = seed_metadata_of(case);
    assert!(
        library.iter().any(|e| jstr(e, "app_name") == APP),
        "the case seeds the entry"
    );
    let roots = PollRoots {
        steam_root: "<HOME>/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: Some("/fake/bridge/steamapps".to_string()),
    };
    // The observed source reads absent; the native root, always the first candidate, cannot be read.
    let fs = ScriptedStates {
        states: HashMap::from([("native", AcfState::Unknown)]),
    };
    let flag = |owner: &gamelib_steamlib::owner::Owner| {
        owner
            .metadata_entry(APP)
            .and_then(|m| m.get("forcedWindowsViaBottle").cloned())
    };

    // A: a clear that wrote, over a held entry, from either source that clears.
    for source in [AcfSource::Bottle, AcfSource::Bridge] {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&library, synced_at);
        fx.seed_metadata(&seeded_meta);
        let owner = fx.open(Handle::current());
        assert_eq!(flag(&owner), Some(Json::Bool(true)), "{source:?}: seeded");
        let entry_before = owner.get(APP).expect("seeded entry");
        let rev = owner.rev();
        let writes = owner.persist_writes();
        let library_text = fx.file_text("steam_library");

        let reply = owner.uninstall_observe_with(&fs, APP, source, &roots, false);
        assert!(owner.flush(Duration::from_secs(10)), "{source:?}: flush");

        assert_eq!(
            flag(&owner),
            Some(Json::Bool(false)),
            "{source:?}: the flag is cleared"
        );
        assert_eq!(
            fx.recording.take_emits(),
            vec![(
                "pushGameToLibrary".to_string(),
                vec![entry_before.to_value()]
            )],
            "{source:?}: a deferred observation pushes the entry as held after the clear"
        );
        assert_eq!(
            owner.get(APP).as_ref(),
            Some(&entry_before),
            "{source:?}: the entry is unchanged"
        );
        assert_eq!(reply.rev, rev, "{source:?}: the rev did not move");
        assert_eq!(
            reply.entry.as_ref(),
            Some(&entry_before),
            "{source:?}: the reply is the entry as held"
        );
        assert_eq!(
            owner.persist_writes(),
            writes,
            "{source:?}: nothing is persisted"
        );
        assert_eq!(
            fx.file_text("steam_library"),
            library_text,
            "{source:?}: steam_library is byte-identical"
        );
        assert_eq!(
            fx.recording
                .log_lines()
                .iter()
                .filter(|l| l.contains("deferring"))
                .count(),
            1,
            "{source:?}: the deferral is logged once"
        );
    }

    // B: a flag already false is not written, so nothing is pushed.
    {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&library, synced_at);
        let meta: Vec<(String, Json)> = seeded_meta
            .iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                if let Json::Obj(o) = &mut v {
                    o.insert_js("forcedWindowsViaBottle", Json::Bool(false));
                }
                (k.clone(), v)
            })
            .collect();
        fx.seed_metadata(&meta);
        let owner = fx.open(Handle::current());
        assert_eq!(flag(&owner), Some(Json::Bool(false)), "B: seeded false");
        let meta_text = fx.file_text("steam_metadata");
        owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
        assert!(owner.flush(Duration::from_secs(10)), "B: flush");
        assert!(fx.recording.take_emits().is_empty(), "B: nothing is pushed");
        assert_eq!(
            fx.file_text("steam_metadata"),
            meta_text,
            "B: steam_metadata is unchanged"
        );
    }

    // C: a clear over no entry writes the flag and fabricates nothing.
    {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&[], synced_at);
        fx.seed_metadata(&seeded_meta);
        let owner = fx.open(Handle::current());
        assert_eq!(flag(&owner), Some(Json::Bool(true)), "C: seeded");
        owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
        assert!(owner.flush(Duration::from_secs(10)), "C: flush");
        assert_eq!(
            flag(&owner),
            Some(Json::Bool(false)),
            "C: the flag is cleared"
        );
        assert!(fx.recording.take_emits().is_empty(), "C: nothing is pushed");
        assert!(owner.get(APP).is_none(), "C: no entry is fabricated");
    }
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let want: std::collections::BTreeSet<String> = DELTAS.iter().map(|s| s.to_string()).collect();
    assert_eq!(delta_ids("write_sites"), want);
    let case_ids: std::collections::BTreeSet<String> = slice_cases("write_sites")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let deltas = parse_file(&golden_dir("write_sites").join("deltas.json"));
    // The rule names exactly the recorded cases it derives from: the reason is the record of which they are.
    let rule = deltas
        .get(SURVIVOR_RULE)
        .and_then(Json::as_str)
        .unwrap_or_default();
    let named: Vec<&str> = case_ids
        .iter()
        .map(String::as_str)
        .filter(|id| rule.contains(id))
        .collect();
    assert_eq!(
        named, SURVIVORS,
        "{SURVIVOR_RULE} names the cases it covers"
    );
    for id in &want {
        if id.starts_with("write_sites--") {
            assert!(case_ids.contains(id), "{id}: a recorded case");
        } else {
            assert!(!case_ids.contains(id), "{id}: a rule, not a case id");
        }
        // Each names its reason in words: a delta without one is a difference nobody explained.
        let reason = deltas.get(id).and_then(Json::as_str).unwrap_or_default();
        assert!(reason.len() > 150, "{id}: a delta carries its reason");
        assert!(reason.contains("261203-qap"), "{id}: names the quick task");
        assert!(
            !reason.contains("/Users/") && !reason.contains("C:\\Users"),
            "{id}: no local path"
        );
    }
}
