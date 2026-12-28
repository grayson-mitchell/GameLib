//! Replays all of `golden/poll_events` against the owner through `StateSink::apply`, the trait the polls
//! call in 89-14: the entry, the emits, the one-way frames, the known-fix reports, the reply the poll reads
//! and the bytes of the three store files the TS handler produced.
//!
//! The TS handler is the oracle for every kind. Where the owner differs by design the difference is checked
//! against the golden, not skipped:
//!
//! - D-04: the i386 prompt (`dialog:showMessageBox`) stays TS. The owner sends the one-way
//!   `steamMacArchVerdict` frame the TS listener starts it from, so a golden dialog is replaced by a frame:
//!   one frame per applied verdict, and a dialog in the golden exactly when that frame says `32`.
//! - D-27: the adoption record and the page status (`steamAdoptionStatusChanged`, the unwatch) are TS state
//!   until Phase 90. The owner sends one `steamAdoptionState` frame for every `adoptionState` event, and
//!   writes nothing and emits nothing itself.
//! - The shell, not the owner, decides whether a known-fix report leaves the machine, so the golden's
//!   `enabled` flag is not compared; the appId, key, op and detector are.
//! - D-08: a case in `TRUNCATION_DELTAS` is the TS state truncated at the entry bound, checked against an
//!   independent reference.
//! - Quick 261204-5kw: an applied `installed` step whose recorded `entryAfter` is null expects
//!   `macArchCheck` false, whatever the recording says: the owner asks for no Mach-O probe for an app the
//!   library does not hold. The expectation comes from the recording's `entryAfter`, an independent
//!   reference, never from the owner. A case whose expected reply differs from its recording is exactly a
//!   case in `REPLY_DELTAS`.
//! - Quick 261204-9na: an applied `macArchVerdict` step whose recorded metadata before it is settled
//!   (verified, or a Mach-O `'32'`, by this file's own `settled` reference) is refused: it expects the
//!   recorded entry before the step, no emits, no frames, no reports, the same `rev` and persist count, and
//!   the library and metadata bytes as they were before it. The before-state comes from the recording (the
//!   seed, then each previous step's `entryAfter` and `files.steam_metadata`), never from the owner. A case
//!   has a refused step exactly when it is in `REFUSAL_DELTAS`.
//! - Quick 261204-nnf: an applied `forcedWindowsViaBottleCleared` step whose recorded metadata before it
//!   holds `forcedWindowsViaBottle` exactly `true`, over a recorded entry, expects the recorded emits followed
//!   by one `pushGameToLibrary` of the recorded entry before the step: the flag is not in the entry, so the
//!   owner pushes the entry as held. The recorded `entryAfter` must equal that entry, and `rev`, the persist
//!   count and the bytes of all three files are the recorded ones. The before-state comes from the recording
//!   (the seed, then each previous step's `entryAfter` and `files.steam_metadata`), never from the owner. A
//!   case has a pushing step exactly when it is in `PUSH_DELTAS`.
//! - Quick 261204-qz4: an applied `installed` step, or an applied `uninstalled` step with a survivor, whose
//!   SizeOnDisk this file's own `unreadable_size` reference reads as unreadable, over a recorded entry,
//!   expects the recorded entry and push with `install.install_size` removed (the recording says `0 B`,
//!   which is asserted), and the library bytes of `library_text_after` over that entry. The expectation comes
//!   from the recording, never from the owner. A case withholds a size exactly when it is in `SIZE_DELTAS`.
//! - Quick 261229-c3h: an applied `32` `macArchVerdict` step that was not refused, whose recorded entry before
//!   the step is absent or not installed, expects the recorded entry, emits and file bytes, and neither the
//!   `32` frame nor the `add` report. The recording opened the prompt there, which is asserted. A case has
//!   such a step exactly when it is in `NOT_INSTALLED_DELTAS`.
//!
//! The TS handler drops an event whose seq is not newer than the last applied one. The owner has no seq (the
//! polls call it in process), so the replay keeps the guard here to know which recorded steps the TS never
//! applied.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use common::*;
use gamelib_steamlib::entry::STRING_MAX_CODE_POINTS;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::mac_arch::{MacArch, MAC_ARCH_VERDICT_FRAME};
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::runs::RunKind;
use gamelib_steamlib::session::NativeOp;
use gamelib_steamlib::sink::ADOPTION_STATE_FRAME;
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::{PollRun, PollRunKind, StateSink};
use gamelib_store::json::{Json, Obj};
use serde_json::{json, Value};

/// What the replay is known to cover today: the 89-01 manifest's count. A shrunken corpus fails the test.
const POLL_EVENT_CASE_FLOOR: usize = 62;

/// The channels the TS emitted and the owner replaces with a frame (D-04, D-27).
const TS_ONLY_CHANNELS: [&str; 2] = ["dialog:showMessageBox", "steamAdoptionStatusChanged"];

/// The D-08 deltas: the TS state truncated at the entry bound, and bytes that must differ from the TS's.
const TRUNCATION_DELTAS: [&str; 2] = [
    "poll_events--edge-02-installed-4200-char-path-empty-size-null-buildid",
    "poll_events--edge-07-uninstalled-native-survivor-4200-char-path",
];

/// The reply deltas: an `installed` step with no entry after it expects no Mach-O check (quick 261204-5kw).
const REPLY_DELTAS: [&str; 1] = ["poll_events--installed-native-no-entry"];

/// The refusal deltas: a verdict over an arch already settled changes nothing (quick 261204-9na).
const REFUSAL_DELTAS: [&str; 1] = ["poll_events--macArchVerdict-32-already-verified"];

/// The push deltas: a clear of a true flag over a held entry pushes the entry as held (quick 261204-nnf).
const PUSH_DELTAS: [&str; 3] = [
    "poll_events--edge-09-forcedWindowsViaBottleCleared",
    "poll_events--forcedWindowsViaBottleCleared-bridge-authoritative",
    "poll_events--forcedWindowsViaBottleCleared-corpus",
];

/// The size deltas: an empty or non-numeric SizeOnDisk leaves no `install_size`, never `0 B` (quick
/// 261204-qz4). Edge-02 and edge-07 are truncation deltas too; the two expectations compose.
const SIZE_DELTAS: [&str; 3] = [
    "poll_events--edge-02-installed-4200-char-path-empty-size-null-buildid",
    "poll_events--edge-03-installed-non-numeric-size-64-char-buildid",
    "poll_events--edge-07-uninstalled-native-survivor-4200-char-path",
];

/// The not-installed deltas: a `32` verdict for a game that is not there sends no frame and no `add` report
/// (quick 261229-c3h).
const NOT_INSTALLED_DELTAS: [&str; 3] = [
    "poll_events--edge-10-macArchVerdict-32",
    "poll_events--macArchVerdict-32-corpus",
    "poll_events--macArchVerdict-32-no-library-entry",
];

/// An independent reference for an unreadable SizeOnDisk (not the code under test): after trimming
/// whitespace and U+FEFF, empty, not a number, not finite, or negative. It reads no 0x/0b/0o spelling; the
/// corpus holds none, and the case-level check in the main test would fail if one appeared.
fn unreadable_size(raw: &str) -> bool {
    let t = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return true;
    }
    match t.parse::<f64>() {
        Ok(n) => !n.is_finite() || n < 0.0,
        Err(_) => true,
    }
}

/// The raw SizeOnDisk a step's input carries: an `installed` event's, or an `uninstalled` event's survivor's.
fn input_size(input: &Json) -> Option<&str> {
    match jstr(input, "kind") {
        "installed" => input.get("sizeOnDisk").and_then(Json::as_str),
        "uninstalled" => match input.get("survivor") {
            Some(survivor @ Json::Obj(_)) => survivor.get("sizeOnDisk").and_then(Json::as_str),
            _ => None,
        },
        _ => None,
    }
}

/// An independent reference for a settled Mac arch (not the code under test): verified, or a Mach-O `'32'`.
fn settled(meta: Option<&Json>) -> bool {
    let Some(meta) = meta else {
        return false;
    };
    let verified = meta.get("mac_arch_verified") == Some(&Json::Bool(true));
    let macho_32 = meta.get("mac_arch").and_then(Json::as_str) == Some("32")
        && meta.get("mac_arch_source").and_then(Json::as_str) != Some("known-fix");
    verified || macho_32
}

/// A step's recorded `steam_metadata`, without the store's `__` keys (empty when the file was absent).
fn recorded_metadata(step: &Json) -> HashMap<String, Json> {
    let files = step.get("files").expect("files");
    match files.get("steam_metadata").expect("files.steam_metadata") {
        Json::Obj(o) => o
            .iter()
            .filter(|(k, _)| !k.starts_with("__"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        Json::Null => HashMap::new(),
        other => panic!("files.steam_metadata is neither an object nor null: {other:?}"),
    }
}

/// What one case's replay found.
struct Replayed {
    /// Steps compared.
    compared: usize,
    /// Whether any applied step's expected reply differed from the recording.
    reply_differs: bool,
    /// Whether any applied step was a verdict over a settled arch.
    refused: bool,
    /// Whether any applied step was a forced-Windows clear of a true flag over a held entry.
    pushed: bool,
    /// Whether any applied step withheld an unreadable size.
    withheld: bool,
    /// Whether any applied step was a `32` verdict for a game that was not there.
    held_back: bool,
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

/// The event a step's input is, as the poll sends it.
fn event_of(input: &Json) -> StateEvent {
    serde_json::from_value(input.to_value()).expect("a state event")
}

/// The TS handler's seq guard: one key per appId for the install-state kinds, else one per (appId, kind).
fn guard_key(input: &Json) -> String {
    let app_id = jstr(input, "appId");
    match jstr(input, "kind") {
        "installed" | "uninstalled" | "installIncomplete" => app_id.to_string(),
        kind => format!("{app_id}:{kind}"),
    }
}

/// The frames the owner must send for `input`, derived from the event and nothing the owner computed.
fn expected_frames(input: &Json) -> Vec<(String, Vec<Value>)> {
    let app_id = jstr(input, "appId");
    match jstr(input, "kind") {
        "macArchVerdict" => match MacArch::parse(jstr(input, "verdict")) {
            Some(verdict) => vec![(
                MAC_ARCH_VERDICT_FRAME.to_string(),
                vec![json!({"appId": app_id, "verdict": verdict.as_str()})],
            )],
            None => Vec::new(),
        },
        "adoptionState" => {
            let adopted = input.get("adopted") == Some(&Json::Bool(true));
            let signed_in = match input.get("signedIn") {
                Some(Json::Bool(b)) => json!(b),
                _ => Value::Null,
            };
            let steam_running = match input.get("steamRunning") {
                Some(Json::Bool(b)) => json!(b),
                _ => Value::Null,
            };
            vec![(
                ADOPTION_STATE_FRAME.to_string(),
                vec![json!({
                    "appId": app_id,
                    "adopted": adopted,
                    "signedIn": signed_in,
                    "steamRunning": steam_running,
                })],
            )]
        }
        _ => Vec::new(),
    }
}

/// Replays one case through the trait.
async fn replay_case(
    id: &str,
    case: &Json,
    truncation: bool,
    handle: tokio::runtime::Handle,
) -> Replayed {
    let platform = if id.contains("linux-host") {
        HostPlatform::Linux
    } else {
        HostPlatform::Mac
    };
    let fx = Fixture::new(platform);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    fx.seed_metadata(&seed_metadata_of(case));
    let owner = fx.open(handle);
    // The recorded state before each step: the seed, then each previous step's recording.
    let mut recorded_entries: HashMap<String, Json> = library
        .iter()
        .map(|e| (jstr(e, "app_name").to_string(), e.clone()))
        .collect();
    let mut recorded_meta: HashMap<String, Json> = seed_metadata_of(case).into_iter().collect();
    let mut last_seq: HashMap<String, u64> = HashMap::new();
    let mut compared = 0;
    let mut differs = false;
    let mut any_refused = false;
    let mut any_pushed = false;
    let mut any_withheld = false;
    let mut any_held_back = false;
    for (n, step) in jarr(case, "steps").iter().enumerate() {
        let input = step.get("input").expect("input");
        let app_id = jstr(input, "appId");
        let seq = as_u64(input.get("seq").expect("seq"));
        let key = guard_key(input);
        let stale = last_seq.get(&key).is_some_and(|l| seq <= *l);
        let reply = step.get("reply").expect("reply");

        let refused = !stale
            && jstr(input, "kind") == "macArchVerdict"
            && MacArch::parse(jstr(input, "verdict")).is_some()
            && settled(recorded_meta.get(app_id));
        any_refused |= refused;
        // Built from the recording alone: a clear of a flag exactly true over a recorded entry pushes it.
        let entry_before = recorded_entries.get(app_id).cloned();
        let pushes_held = !stale
            && jstr(input, "kind") == "forcedWindowsViaBottleCleared"
            && entry_before.is_some()
            && recorded_meta
                .get(app_id)
                .and_then(|m| m.get("forcedWindowsViaBottle"))
                == Some(&Json::Bool(true));
        any_pushed |= pushes_held;
        // Built from the recording alone: an unreadable size over a recorded entry is withheld.
        let withholds = !stale
            && input_size(input).is_some_and(unreadable_size)
            && step.get("entryAfter").expect("entryAfter") != &Json::Null;
        any_withheld |= withholds;
        // Built from the recording alone: an applied 32 verdict over no entry, or one not installed.
        let held_back = !stale
            && !refused
            && jstr(input, "kind") == "macArchVerdict"
            && MacArch::parse(jstr(input, "verdict")) == Some(MacArch::Bit32)
            && entry_before.as_ref().and_then(|e| e.get("is_installed")) != Some(&Json::Bool(true));
        any_held_back |= held_back;
        let texts_before: Vec<Option<String>> = ["steam_library", "steam_sync", "steam_metadata"]
            .iter()
            .map(|name| fx.file_text(name))
            .collect();
        let rev_before = owner.rev();
        let writes_before = owner.persist_writes();

        let mut frames = Vec::new();
        if stale {
            assert!(
                jarr(step, "emits").is_empty(),
                "{id}: step {n}: a stale event the TS consumed must have pushed nothing"
            );
        } else {
            last_seq.insert(key, seq);
            frames = expected_frames(input);
            let outcome = owner.apply(event_of(input)).await;
            // The reply the poll reads is the one the sidecar acked.
            assert_eq!(
                Some(outcome.title.as_str()),
                jopt_str(reply, "title"),
                "{id}: step {n}: reply title"
            );
            // Built from the recording alone: an `installed` step with no entry after it expects no check.
            let recorded = reply.get("macArchCheck") == Some(&Json::Bool(true));
            let no_entry = jstr(input, "kind") == "installed"
                && step.get("entryAfter").expect("entryAfter") == &Json::Null;
            let want = recorded && !no_entry;
            differs |= want != recorded;
            assert_eq!(
                outcome.mac_arch_check, want,
                "{id}: step {n}: reply macArchCheck"
            );
        }
        assert!(
            owner.flush(Duration::from_secs(10)),
            "{id}: step {n}: flush"
        );

        let after = step.get("entryAfter").expect("entryAfter");
        let sized_after = if withholds {
            let mut entry = after.clone();
            let Some(Json::Obj(install)) = (match &mut entry {
                Json::Obj(o) => o.get_mut("install"),
                _ => None,
            }) else {
                panic!("{id}: step {n}: the recorded entry has no install object");
            };
            assert_eq!(
                install.remove("install_size"),
                Some(Json::Str("0 B".to_string())),
                "{id}: step {n}: the recording held 0 B, so the size delta is not vacuous"
            );
            entry
        } else {
            after.clone()
        };
        let want_after = if refused {
            recorded_entries.get(app_id).cloned().unwrap_or(Json::Null)
        } else if truncation {
            truncated(&sized_after)
        } else {
            sized_after.clone()
        };
        match (owner.get(app_id), &want_after) {
            (None, Json::Null) => {}
            (Some(got), want) => assert_eq!(&got, want, "{id}: step {n}: entry"),
            (None, want) => panic!("{id}: step {n}: no entry, golden has {}", text_of(want)),
        }

        let mut want_emits: Vec<(String, Vec<Value>)> = golden_events(step)
            .into_iter()
            .filter(|_| !refused)
            .filter(|(channel, _)| !TS_ONLY_CHANNELS.contains(&channel.as_str()))
            .map(|(channel, mut args)| {
                if withholds && channel == "pushGameToLibrary" {
                    if let Some(install) = args[0].get_mut("install").and_then(Value::as_object_mut)
                    {
                        if let Some(size) = install.remove("install_size") {
                            assert_eq!(size, "0 B", "{id}: step {n}: the recorded push held 0 B");
                        }
                    }
                }
                let args = if truncation {
                    args.iter().map(truncated_value).collect()
                } else {
                    args
                };
                (channel, args)
            })
            .collect();
        if pushes_held {
            let held = entry_before
                .as_ref()
                .expect("a pushing step has an entry before it");
            assert_eq!(
                after, held,
                "{id}: step {n}: a forced-Windows clear leaves the recorded entry as it was"
            );
            want_emits.push(("pushGameToLibrary".to_string(), vec![held.to_value()]));
        }
        assert_eq!(
            fx.recording.take_emits(),
            want_emits,
            "{id}: step {n}: emits"
        );

        // The prompt the TS opened is the frame the TS listener starts it from (D-04).
        let golden_dialogs = golden_events(step)
            .iter()
            .filter(|(channel, _)| channel == "dialog:showMessageBox")
            .count();
        let frames_32 = frames
            .iter()
            .filter(|(_, args)| args[0]["verdict"] == "32")
            .count();
        assert_eq!(
            golden_dialogs, frames_32,
            "{id}: step {n}: the TS opened the prompt exactly for a 32 verdict"
        );
        let want_frames = if refused || held_back {
            Vec::new()
        } else {
            frames
        };
        assert_eq!(
            fx.recording.take_frames(),
            want_frames,
            "{id}: step {n}: frames"
        );
        let mut want_reports = if stale || refused {
            Vec::new()
        } else {
            golden_reports(step)
        };
        if held_back {
            assert_eq!(golden_dialogs, 1, "{id}: step {n}: the recording prompted");
            let before = want_reports.len();
            want_reports.retain(|report| report.2 != "add");
            assert_eq!(
                want_reports.len() + 1,
                before,
                "{id}: step {n}: the recording reported an add, so the delta is not vacuous"
            );
        }
        assert_eq!(
            reports_of(&fx.recording.take_reports()),
            want_reports,
            "{id}: step {n}: known-fix reports"
        );

        let sha = step.get("fileSha256").expect("fileSha256");
        for (name, before) in ["steam_library", "steam_sync", "steam_metadata"]
            .into_iter()
            .zip(&texts_before)
        {
            let want = jopt_str(sha, name).map(str::to_string);
            let text = fx.file_text(name);
            let got = text.as_deref().map(sha256_hex);
            if refused && name != "steam_sync" {
                assert_eq!(
                    &text, before,
                    "{id}: step {n}: a refused verdict leaves {name} as it was"
                );
                assert_ne!(
                    got, want,
                    "{id}: step {n}: a refusal delta must differ in bytes of {name}"
                );
            } else if truncation && name == "steam_library" {
                assert_ne!(
                    got, want,
                    "{id}: step {n}: a named delta must differ in bytes"
                );
            } else if withholds && name == "steam_library" {
                let games: Vec<Json> = step
                    .get("files")
                    .and_then(|f| f.get("steam_library"))
                    .and_then(|l| l.get("games"))
                    .and_then(Json::as_array)
                    .expect("the recorded steam_library games")
                    .iter()
                    .map(|g| {
                        if jstr(g, "app_name") == app_id {
                            sized_after.clone()
                        } else {
                            g.clone()
                        }
                    })
                    .collect();
                let expected = sha256_hex(&library_text_after(step, &games));
                assert_eq!(
                    got.as_deref(),
                    Some(expected.as_str()),
                    "{id}: step {n}: bytes of {name} with the size withheld"
                );
                assert_ne!(
                    got, want,
                    "{id}: step {n}: a size delta must differ in bytes"
                );
            } else {
                assert_eq!(got, want, "{id}: step {n}: bytes of {name}");
            }
        }
        if refused {
            assert_eq!(
                owner.rev(),
                rev_before,
                "{id}: step {n}: a refused verdict leaves rev alone"
            );
            assert_eq!(
                owner.persist_writes(),
                writes_before,
                "{id}: step {n}: a refused verdict persists nothing"
            );
        }
        if pushes_held {
            assert_eq!(
                owner.rev(),
                rev_before,
                "{id}: step {n}: a forced-Windows clear's push leaves rev alone"
            );
            assert_eq!(
                owner.persist_writes(),
                writes_before,
                "{id}: step {n}: a forced-Windows clear's push persists nothing"
            );
        }

        match after {
            Json::Null => {
                recorded_entries.remove(app_id);
            }
            entry => {
                recorded_entries.insert(app_id.to_string(), entry.clone());
            }
        }
        recorded_meta = recorded_metadata(step);
        compared += 1;
    }
    Replayed {
        compared,
        reply_differs: differs,
        refused: any_refused,
        pushed: any_pushed,
        withheld: any_withheld,
        held_back: any_held_back,
    }
}

#[tokio::test]
async fn golden_poll_events_replay_through_the_state_sink() {
    let cases = slice_cases("poll_events");
    let (count, floor) = manifest("poll_events");
    assert_eq!(
        floor as usize, POLL_EVENT_CASE_FLOOR,
        "the manifest floor moved"
    );
    assert_eq!(cases.len() as u64, count, "every case on disk is counted");
    assert!(
        cases.len() >= POLL_EVENT_CASE_FLOOR,
        "{} cases, the floor is {POLL_EVENT_CASE_FLOOR}",
        cases.len()
    );
    let deltas = delta_ids("poll_events");
    for id in &deltas {
        assert!(
            cases.iter().any(|(c, _)| c == id),
            "deltas.json names a case that does not exist: {id}"
        );
    }
    // The tracer case is among them.
    assert!(cases
        .iter()
        .any(|(id, _)| id == "poll_events--installed-native-existing-entry"));

    let mut compared_cases = 0;
    let mut kinds_seen = std::collections::BTreeSet::new();
    let mut deltas_seen = 0;
    for (id, case) in &cases {
        if deltas.contains(id) {
            deltas_seen += 1;
        }
        for step in jarr(case, "steps") {
            kinds_seen.insert(jstr(step.get("input").expect("input"), "kind").to_string());
        }
        let truncation = TRUNCATION_DELTAS.contains(&id.as_str());
        let replayed = replay_case(id, case, truncation, tokio::runtime::Handle::current()).await;
        assert_eq!(
            replayed.compared,
            jarr(case, "steps").len(),
            "{id}: every step compared"
        );
        assert_eq!(
            replayed.refused,
            REFUSAL_DELTAS.contains(&id.as_str()),
            "{id}: a verdict is refused exactly when deltas.json names the case as a refusal delta"
        );
        assert_eq!(
            replayed.pushed,
            PUSH_DELTAS.contains(&id.as_str()),
            "{id}: a forced-Windows clear pushes the entry exactly when deltas.json names the case as a push delta"
        );
        assert_eq!(
            replayed.withheld,
            SIZE_DELTAS.contains(&id.as_str()),
            "{id}: a size is withheld exactly when deltas.json names the case as a size delta"
        );
        assert_eq!(
            replayed.reply_differs,
            REPLY_DELTAS.contains(&id.as_str()),
            "{id}: the expected reply differs from the recording exactly when deltas.json names the case as a reply delta"
        );
        assert_eq!(
            replayed.held_back,
            NOT_INSTALLED_DELTAS.contains(&id.as_str()),
            "{id}: the frame and the add report are held back exactly when deltas.json names the case as a not-installed delta"
        );
        compared_cases += 1;
    }
    assert_eq!(deltas_seen, deltas.len(), "every named delta case replayed");
    assert_eq!(compared_cases, cases.len());
    // All eight kinds are in the corpus, so all eight arms of the sink were replayed.
    assert_eq!(
        kinds_seen.into_iter().collect::<Vec<_>>(),
        [
            "adoptionState",
            "bridgeUninstalled",
            "forcedWindowsViaBottleCleared",
            "installIncomplete",
            "installed",
            "macArchVerdict",
            "uninstalled",
            "updateDone",
        ]
    );
    report(&format!(
        "golden poll_events: compared {compared_cases} floor {floor}"
    ));
}

#[test]
fn the_documented_poll_events_deltas_are_exactly_those_this_replay_treats_differently() {
    let want: BTreeSet<String> = TRUNCATION_DELTAS
        .iter()
        .chain(REPLY_DELTAS.iter())
        .chain(REFUSAL_DELTAS.iter())
        .chain(PUSH_DELTAS.iter())
        .chain(NOT_INSTALLED_DELTAS.iter())
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        want.len(),
        TRUNCATION_DELTAS.len()
            + REPLY_DELTAS.len()
            + REFUSAL_DELTAS.len()
            + PUSH_DELTAS.len()
            + NOT_INSTALLED_DELTAS.len(),
        "no delta is in two lists"
    );
    // Quick 261204-qz4: a size delta may also be a truncation delta (edge-02, edge-07), and no other kind.
    for id in SIZE_DELTAS {
        assert!(
            !REPLY_DELTAS.contains(&id)
                && !REFUSAL_DELTAS.contains(&id)
                && !PUSH_DELTAS.contains(&id)
                && !NOT_INSTALLED_DELTAS.contains(&id),
            "{id}: a size delta is in no reply, refusal, push or not-installed list"
        );
    }
    let size_and_truncation: BTreeSet<&str> = SIZE_DELTAS
        .iter()
        .copied()
        .filter(|id| TRUNCATION_DELTAS.contains(id))
        .collect();
    assert_eq!(
        size_and_truncation,
        BTreeSet::from([
            "poll_events--edge-02-installed-4200-char-path-empty-size-null-buildid",
            "poll_events--edge-07-uninstalled-native-survivor-4200-char-path",
        ]),
        "the size deltas that are truncation deltas too"
    );
    let want: BTreeSet<String> = want
        .into_iter()
        .chain(SIZE_DELTAS.iter().map(|s| s.to_string()))
        .collect();
    assert_eq!(delta_ids("poll_events"), want);
    let cases: BTreeSet<String> = slice_cases("poll_events")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let path = golden_dir("poll_events").join("deltas.json");
    let deltas: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("read deltas.json")).expect("parse");
    for id in TRUNCATION_DELTAS
        .iter()
        .chain(REPLY_DELTAS.iter())
        .chain(REFUSAL_DELTAS.iter())
        .chain(PUSH_DELTAS.iter())
        .chain(SIZE_DELTAS.iter())
        .chain(NOT_INSTALLED_DELTAS.iter())
    {
        assert!(
            cases.contains(*id),
            "deltas.json names a case that does not exist: {id}"
        );
        let reason = deltas[*id].as_str().unwrap_or_default();
        assert!(reason.len() > 100, "{id}: a delta carries its reason");
    }
    for id in SIZE_DELTAS {
        assert!(
            deltas[id]
                .as_str()
                .unwrap_or_default()
                .contains("261204-qz4"),
            "{id}: a size delta's reason names quick 261204-qz4"
        );
    }
    for id in NOT_INSTALLED_DELTAS {
        assert!(
            deltas[id]
                .as_str()
                .unwrap_or_default()
                .contains("261229-c3h"),
            "{id}: a not-installed delta's reason names quick 261229-c3h"
        );
    }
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

/// Quick 261204-nnf: a forced-Windows clear for an app the library does not hold clears the flag and pushes nothing.
#[tokio::test]
async fn a_forced_windows_clear_for_an_app_the_library_does_not_hold_pushes_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[], Some(PINNED_NOW_MS));
    fx.seed_metadata(&[(
        "1000".to_string(),
        parse_text(
            r#"{"art_cover":"","art_square":"","extra":{"reqs":[]},"forcedWindowsViaBottle":true}"#,
        ),
    )]);
    let owner = fx.open(tokio::runtime::Handle::current());
    let rev = owner.rev();
    let clear = || StateEvent::ForcedWindowsViaBottleCleared {
        app_id: "1000".into(),
    };

    owner.apply(clear()).await;
    assert!(owner.flush(Duration::from_secs(10)));
    assert_eq!(
        owner
            .metadata_entry("1000")
            .and_then(|m| m.get("forcedWindowsViaBottle").cloned()),
        Some(Json::Bool(false)),
        "the flag is cleared"
    );
    assert!(fx.recording.take_emits().is_empty(), "nothing is pushed");
    assert!(fx.recording.take_frames().is_empty(), "no frame is sent");
    assert_eq!(owner.rev(), rev, "the rev did not move");
    assert!(owner.get("1000").is_none(), "no entry is fabricated");

    let meta = fx.file_text("steam_metadata");
    owner.apply(clear()).await;
    assert!(owner.flush(Duration::from_secs(10)));
    assert_eq!(
        fx.file_text("steam_metadata"),
        meta,
        "a second clear writes nothing"
    );
    assert!(fx.recording.take_emits().is_empty(), "and pushes nothing");
}

/// Quick 261204-5kw: an `installed` event for an app the library does not hold changes nothing, so it asks
/// the poll for no Mach-O probe, whose verdict would write `steam_metadata` and start the i386 prompt for it.
#[tokio::test]
async fn an_installed_event_for_an_app_the_library_does_not_hold_asks_for_no_mac_arch_check() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let before = fx.file_text("steam_library").expect("seeded file");
    let rev = owner.rev();
    let installed = |app_id: &str| {
        event_of(&parse_text(&format!(
            r#"{{"kind":"installed","appId":"{app_id}","seq":1,"source":"native","installPath":"/fake/p","sizeOnDisk":"1048576","buildid":"100"}}"#
        )))
    };

    let outcome = owner.apply(installed("999")).await;
    assert!(
        !outcome.mac_arch_check,
        "no Mach-O check for an app the library does not hold"
    );
    assert_eq!(outcome.title, "");
    assert!(fx.recording.take_emits().is_empty(), "nothing is pushed");
    assert!(fx.recording.take_frames().is_empty(), "no frame");
    assert!(fx.recording.take_reports().is_empty(), "no report");
    assert_eq!(owner.rev(), rev, "the rev did not move");
    assert!(owner.flush(Duration::from_secs(10)));
    assert_eq!(owner.persist_writes(), 0);
    assert_eq!(fx.file_text("steam_library").expect("file"), before);
    assert_eq!(fx.file_text("steam_metadata"), None, "no metadata written");

    // Control: the same event on the same Mac host for a held entry asks for the check and pushes it.
    let outcome = owner.apply(installed("1000")).await;
    assert!(outcome.mac_arch_check, "a held native entry is checked");
    let emits = fx.recording.take_emits();
    assert_eq!(
        emits.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
        ["pushGameToLibrary"]
    );
}

/// D-05: the entry is pushed by the time `apply` returns, whether or not the future is ever polled, so the
/// poll's own status and notification (sent after the await) follow it.
#[tokio::test]
async fn apply_has_pushed_the_entry_before_its_future_is_awaited() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let ev = event_of(&parse_text(
        r#"{"kind":"installed","appId":"1000","seq":1,"source":"native","installPath":"/fake/p","sizeOnDisk":"1048576","buildid":"100"}"#,
    ));
    let pending = owner.apply(ev);
    let emits = fx.recording.take_emits();
    assert_eq!(emits.len(), 1, "pushed before the future is polled");
    assert_eq!(emits[0].0, "pushGameToLibrary");
    let outcome = pending.await;
    assert_eq!(outcome.title, "Test Game 1000");
}

/// D-27: an adoption reading is one frame, whatever the entry, and the owner writes and emits nothing.
#[tokio::test]
async fn an_adoption_event_is_one_frame_and_touches_nothing_else() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let before = fx.file_text("steam_library").expect("seeded file");
    let rev = owner.rev();
    // `steamRunning` as the event carries it: true, false, null, or no member at all (absent).
    for (app_id, adopted, signed_in, steam_running) in [
        ("1000", true, "null", Some("true")),
        ("1000", false, "true", Some("true")),
        ("1000", false, "false", Some("false")),
        ("1000", false, "null", Some("false")),
        ("999", false, "null", Some("null")),
        ("999", false, "null", None),
    ] {
        let running_member = steam_running
            .map(|v| format!(r#","steamRunning":{v}"#))
            .unwrap_or_default();
        let text = format!(
            r#"{{"kind":"adoptionState","appId":"{app_id}","seq":1,"adopted":{adopted},"signedIn":{signed_in}{running_member}}}"#
        );
        let outcome = owner.apply(event_of(&parse_text(&text))).await;
        assert!(!outcome.mac_arch_check);
        let signed_in: Value = serde_json::from_str(signed_in).expect("json");
        let steam_running: Value =
            serde_json::from_str(steam_running.unwrap_or("null")).expect("json");
        assert_eq!(
            fx.recording.take_frames(),
            vec![(
                "steamAdoptionState".to_string(),
                vec![json!({
                    "appId": app_id,
                    "adopted": adopted,
                    "signedIn": signed_in,
                    "steamRunning": steam_running,
                })]
            )]
        );
    }
    assert!(fx.recording.take_emits().is_empty());
    assert_eq!(owner.rev(), rev);
    assert_eq!(fx.file_text("steam_library").expect("file"), before);
}

#[tokio::test]
async fn a_verdict_that_is_not_32_or_64_is_ignored() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let rev = owner.rev();
    let text = r#"{"kind":"macArchVerdict","appId":"1000","seq":1,"verdict":"unknown"}"#;
    let outcome = owner.apply(event_of(&parse_text(text))).await;
    assert_eq!(outcome.title, "Test Game 1000");
    assert!(fx.recording.take_emits().is_empty());
    assert!(fx.recording.take_frames().is_empty());
    assert!(fx.recording.take_reports().is_empty());
    assert_eq!(owner.rev(), rev);
    assert!(fx
        .recording
        .log_lines()
        .iter()
        .any(|l| l.contains("not 32 or 64")));
}

fn status(app_id: &str, status: &str) -> Vec<Value> {
    vec![json!({"appName": app_id, "runner": "steam", "status": status})]
}

fn statuses(fx: &Fixture) -> Vec<String> {
    fx.recording
        .take_emits()
        .into_iter()
        .map(|(channel, args)| {
            assert_eq!(channel, "gameStatusUpdate");
            args[0]["status"].as_str().expect("status").to_string()
        })
        .collect()
}

/// D-11: a poll's statuses are ordered by the run ledger. A status that moves its run backwards, or belongs
/// to a run a newer one superseded, is dropped; a repeat at the same rank passes.
#[tokio::test]
async fn emit_status_drops_a_late_status_and_a_superseded_run() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(tokio::runtime::Handle::current());
    let install = PollRun {
        kind: PollRunKind::Install,
        gen: 5,
    };
    let sink: &dyn StateSink = &owner;

    sink.emit_status(install, status("1000", "installing"));
    sink.emit_status(install, status("1000", "installing"));
    sink.emit_status(install, status("1000", "done"));
    sink.emit_status(install, status("1000", "installing"));
    assert_eq!(statuses(&fx), ["installing", "installing", "done"]);

    // An older generation never replaces the run that is current.
    sink.emit_status(
        PollRun {
            kind: PollRunKind::Install,
            gen: 3,
        },
        status("1000", "installing"),
    );
    assert!(statuses(&fx).is_empty(), "the older run is dropped");

    // A newer run of another kind supersedes it, and the superseded run's late status is dropped.
    let uninstall = PollRun {
        kind: PollRunKind::Uninstall,
        gen: 9,
    };
    sink.emit_status(uninstall, status("1000", "uninstalling"));
    sink.emit_status(install, status("1000", "done"));
    sink.emit_status(uninstall, status("1000", "done"));
    assert_eq!(statuses(&fx), ["uninstalling", "done"]);
    assert_eq!(
        owner.current_run("1000").map(|t| (t.kind, t.gen)),
        Some((RunKind::Uninstall, 9))
    );

    // Another app has its own run.
    sink.emit_status(install, status("2000", "installing"));
    assert_eq!(statuses(&fx), ["installing"]);
}

#[tokio::test]
async fn native_in_flight_reads_the_session_flags() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(tokio::runtime::Handle::current());
    let sink: &dyn StateSink = &owner;
    assert!(!sink.native_in_flight("1000"));
    owner.session_native("1000", 1, NativeOp::Begin);
    assert!(sink.native_in_flight("1000"));
    assert!(!sink.native_in_flight("2000"));
    owner.session_native("1000", 1, NativeOp::End);
    assert!(!sink.native_in_flight("1000"));
}

#[tokio::test]
async fn native_in_flight_live_excludes_a_stopped_run() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(tokio::runtime::Handle::current());
    assert!(!owner.native_in_flight_live("1000"));
    owner.session_native("1000", 1, NativeOp::Begin);
    assert!(owner.native_in_flight_live("1000"));
    owner.session_native("1000", 1, NativeOp::Aborted);
    assert!(owner.native_in_flight("1000"));
    assert!(!owner.native_in_flight_live("1000"));
    owner.session_native("1000", 2, NativeOp::Begin);
    assert!(owner.native_in_flight_live("1000"));
    owner.session_native("1000", 2, NativeOp::End);
    assert!(!owner.native_in_flight_live("1000"));
}
