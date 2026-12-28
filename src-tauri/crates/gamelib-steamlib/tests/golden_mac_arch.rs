//! Replays `golden/mac_arch` against the owner: the check's truth table, the verdict, the known-fix seed
//! and the dual-writer ordering on `steam_metadata`, each against the entry, the metadata entry, the bytes
//! of the three files and the emits the TS produced.
//!
//! Three things differ from the TS by design (D-04, D-28), and each is checked against the golden rather
//! than waved through:
//!
//! - The i386 prompt (`dialog:showMessageBox`) stays TS. Rust sends the one-way `steamMacArchVerdict` frame
//!   the TS listener starts it from, so the golden's dialog emit is replaced by a frame: one frame per
//!   verdict, and a dialog in the golden exactly when the frame says `32`.
//! - The known-fix report is handed to the shell, which owns the `shareDetectedFixes` check, so the
//!   golden's `enabled` flag is not Rust's to compare; the appId, key, op and detector are.
//! - `verifyMacArchGroundTruth` is the TS's glue between the check and the probe; here it is the check, the
//!   probe's recorded reply, and the verdict apply.
//!
//! Quick 261229-c3h adds a fourth: a `32` verdict whose recorded entry before the step is absent or not
//! installed expects the recorded entry, emits and file bytes, and neither the `32` frame nor the `add`
//! report. A case has such a step exactly when it is in `NOT_INSTALLED_DELTAS`.
//!
//! Every case is also replayed a second time with the known-fix seed's answer taken from a read that
//! predates the metadata it meets, as if a verdict landed between the TS's read and the op. The op must
//! still answer as recorded (quick 261204-bjv); `STALE_SEED_CASES` names the cases where that answer
//! differs from a fresh one.

mod common;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_core::clock::Clock;
use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::mac_arch::{MacArch, MAC_ARCH_VERDICT_FRAME};
use gamelib_steamlib::owner::{HostPlatform, KnownFixOp, Owner};
use gamelib_store::json::Json;
use serde_json::{json, Value};

/// A shrunken corpus fails the test. Equal to the manifest's floor (golden/mac_arch/MANIFEST.json).
const MAC_ARCH_FLOOR: usize = 31;

/// The cases whose seed answer, read before a verdict landed, differs from a fresh read (quick 261204-bjv).
const STALE_SEED_CASES: [&str; 1] = ["mac_arch--seed-known-fix-verified-no-write"];

/// The cases with a `32` verdict for a game that is not there: no frame and no `add` report (quick
/// 261229-c3h). `golden/mac_arch/deltas.json` carries the reason.
const NOT_INSTALLED_DELTAS: [&str; 1] = ["mac_arch--verdict-32-absent-library-entry"];

const META: CacheParams = CacheParams {
    store: "steam_metadata",
    lifespan_min: None,
    invalidate: InvalidateCheck::Never,
};

const PROBE_CHANNEL: &str = "steampoll_mac_arch_verdict";
const DIALOG_CHANNEL: &str = "dialog:showMessageBox";

fn platform_of(case: &Json) -> HostPlatform {
    if jstr(case, "tag") == "mac-steam-managed" {
        HostPlatform::Mac
    } else {
        HostPlatform::Linux
    }
}

fn flag(case: &Json, key: &str) -> bool {
    case.get(key) == Some(&Json::Bool(true))
}

fn meta_flag(entry: &Option<Json>, key: &str) -> bool {
    entry.as_ref().and_then(|e| e.get(key)) == Some(&Json::Bool(true))
}

/// The verdict the probe's recorded reply carried, when it carried one.
fn probe_verdict(step: &Json) -> Option<MacArch> {
    jarr(step, "rust")
        .iter()
        .find(|r| jstr(r, "channel") == PROBE_CHANNEL)
        .and_then(|r| r.get("reply"))
        .and_then(Json::as_str)
        .and_then(MacArch::parse)
}

struct Replay<'a> {
    owner: &'a Owner,
    view: &'a CacheView,
    platform: HostPlatform,
    /// The seed's answer leaves out the verified term, as a TS read taken before a verdict would.
    stale_seed_read: bool,
    /// Set when a seed step's stale answer differed from the fresh one.
    raced: Cell<bool>,
}

impl Replay<'_> {
    /// Runs one step's op; returns the reply the golden recorded for it and the frames Rust must have sent.
    fn run(&self, case: &Json, step: &Json, app_id: &str) -> (Json, Vec<Value>) {
        let input = step.get("input").expect("input");
        let verdict_frame = |v: MacArch| json!({"appId": app_id, "verdict": v.as_str()});
        match jstr(input, "op") {
            "macArchCheckNeeded" => {
                let needed = self.owner.mac_arch_check_needed(
                    app_id,
                    AcfSource::parse(jstr(input, "source")),
                    self.platform,
                );
                (Json::Bool(needed), Vec::new())
            }
            "applyMacArchVerdict" => {
                let verdict = MacArch::parse(jstr(input, "verdict")).expect("a verdict");
                self.owner.apply_mac_arch_verdict(app_id, verdict);
                (Json::Null, vec![verdict_frame(verdict)])
            }
            "verifyMacArchGroundTruth" => {
                let needed = self.owner.mac_arch_check_needed(
                    app_id,
                    AcfSource::parse(jstr(input, "source")),
                    self.platform,
                );
                // The TS asks the probe exactly when the check says to.
                assert_eq!(
                    needed,
                    jarr(step, "rust")
                        .iter()
                        .any(|r| jstr(r, "channel") == PROBE_CHANNEL),
                    "the check and the golden's probe call agree"
                );
                let mut frames = Vec::new();
                if needed {
                    if let Some(verdict) = probe_verdict(step) {
                        self.owner.apply_mac_arch_verdict(app_id, verdict);
                        frames.push(verdict_frame(verdict));
                    }
                }
                (Json::Null, frames)
            }
            "seedMacArchFromKnownFix" => {
                // `knownFixSaysMac32`: Apple silicon, not already Mach-O verified, and the curated fix
                // says 32. The TS reads the catalogue; the case records the answer in `knownFix32`.
                // A stale read predates any verdict, so its answer has no verified term.
                let meta = self.owner.metadata_entry(app_id);
                let stale = flag(case, "appleSilicon") && flag(case, "knownFix32");
                let fresh = stale && !meta_flag(&meta, "mac_arch_verified");
                if stale != fresh {
                    self.raced.set(true);
                }
                let says = if self.stale_seed_read { stale } else { fresh };
                self.owner.seed_known_fix(app_id, says);
                (Json::Null, Vec::new())
            }
            "tsMetadataRmw" => {
                let mut entry = self.view.get_opt(app_id).expect("a metadata entry");
                set_forced(&mut entry);
                self.view.set(app_id, entry).expect("TS metadata write");
                (Json::Null, Vec::new())
            }
            "tsMetadataRmwReadBeforeVerdict" => {
                // The TS read, then the verdict landed, then the TS wrote what it had read.
                let mut stale = self.view.get_opt(app_id).expect("a metadata entry");
                let verdict = MacArch::parse(jstr(input, "verdict")).expect("a verdict");
                self.owner.apply_mac_arch_verdict(app_id, verdict);
                set_forced(&mut stale);
                self.view.set(app_id, stale).expect("TS metadata write");
                (Json::Null, vec![verdict_frame(verdict)])
            }
            other => panic!("op `{other}` is not a Mac arch op"),
        }
    }
}

fn set_forced(entry: &mut Json) {
    if let Json::Obj(o) = entry {
        o.insert_js("forcedWindowsViaBottle", Json::Bool(true));
    }
}

/// What one case's replay found.
struct Replayed {
    /// Steps compared.
    compared: usize,
    /// Whether a seed step's stale answer differed from the fresh one.
    raced: bool,
    /// Whether any step was a `32` verdict for a game that was not there.
    held_back: bool,
}

/// Replays one case. `stale_seed_read` replays the seed from a read taken before a verdict.
async fn replay_case(
    id: &str,
    case: &Json,
    handle: tokio::runtime::Handle,
    stale_seed_read: bool,
) -> Replayed {
    let label = if stale_seed_read {
        format!("{id} (stale seed read)")
    } else {
        id.to_string()
    };
    let id = label.as_str();
    let platform = platform_of(case);
    let fx = Fixture::new(platform);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    fx.seed_metadata(&seed_metadata_of(case));
    let owner = fx.open(handle);
    let clock: Arc<dyn Clock> = fx.clock.clone();
    let view = CacheView::open(&fx.host, &fx.user_data, META, clock).expect("open metadata view");
    let replay = Replay {
        owner: &owner,
        view: &view,
        platform,
        stale_seed_read,
        raced: Cell::new(false),
    };
    // Every case is about app 1000; the `absent-library-entry` cases seed no library entry for it.
    let app_id = "1000".to_string();

    // The recorded entry before each step: the seed, then each previous step's recording.
    let mut recorded = library
        .iter()
        .find(|e| jstr(e, "app_name") == app_id)
        .cloned();
    let mut any_held_back = false;
    let mut compared = 0;
    for (n, step) in jarr(case, "steps").iter().enumerate() {
        let installed_before =
            recorded.as_ref().and_then(|e| e.get("is_installed")) == Some(&Json::Bool(true));
        let (reply, frames) = replay.run(case, step, &app_id);
        assert!(
            owner.flush(Duration::from_secs(10)),
            "{id}: step {n}: flush"
        );

        assert_eq!(
            &reply,
            step.get("reply").expect("reply"),
            "{id}: step {n}: reply"
        );

        match (
            owner.get(&app_id),
            step.get("entryAfter").expect("entryAfter"),
        ) {
            (None, Json::Null) => {}
            (Some(got), want) => assert_eq!(&got, want, "{id}: step {n}: entry"),
            (None, want) => panic!("{id}: step {n}: no entry, golden has {}", text_of(want)),
        }
        match (
            owner.metadata_entry(&app_id),
            step.get("metadataEntryAfter").expect("metadataEntryAfter"),
        ) {
            (None, Json::Null) => {}
            (Some(got), Json::Str(want)) => {
                assert_eq!(&text_of(&got), want, "{id}: step {n}: metadata entry")
            }
            (got, want) => panic!("{id}: step {n}: metadata {got:?} vs golden {want:?}"),
        }

        // The pushes, minus the dialog the TS opened: Rust sends the frame instead (D-04).
        let want_emits: Vec<(String, Vec<Value>)> = golden_events(step)
            .into_iter()
            .filter(|(channel, _)| channel != DIALOG_CHANNEL)
            .collect();
        assert_eq!(
            fx.recording.take_emits(),
            want_emits,
            "{id}: step {n}: emits"
        );
        let golden_dialogs = golden_events(step)
            .iter()
            .filter(|(channel, _)| channel == DIALOG_CHANNEL)
            .count();
        let frames_32 = frames.iter().filter(|f| f["verdict"] == "32").count();
        assert_eq!(
            golden_dialogs, frames_32,
            "{id}: step {n}: the TS opened the prompt exactly for a 32 verdict"
        );

        // Built from the recording alone: a 32 verdict over no entry, or one not installed.
        let held_back = frames_32 > 0 && !installed_before;
        any_held_back |= held_back;
        let mut want_reports = golden_reports(step);
        if held_back {
            let before = want_reports.len();
            want_reports.retain(|report| report.2 != "add");
            assert_eq!(
                want_reports.len() + 1,
                before,
                "{id}: step {n}: the recording reported an add, so the delta is not vacuous"
            );
        }
        assert_eq!(
            fx.recording.take_frames(),
            frames
                .iter()
                .filter(|f| !(held_back && f["verdict"] == "32"))
                .map(|f| (MAC_ARCH_VERDICT_FRAME.to_string(), vec![f.clone()]))
                .collect::<Vec<_>>(),
            "{id}: step {n}: frames"
        );
        assert_eq!(
            reports_of(&fx.recording.take_reports()),
            want_reports,
            "{id}: step {n}: known-fix reports"
        );

        let sha = step.get("fileSha256").expect("fileSha256");
        for name in ["steam_library", "steam_sync", "steam_metadata"] {
            let want = jopt_str(sha, name).map(str::to_string);
            let got = fx.file_text(name).map(|t| sha256_hex(&t));
            assert_eq!(got, want, "{id}: step {n}: bytes of {name}");
        }
        recorded = match step.get("entryAfter").expect("entryAfter") {
            Json::Null => None,
            entry => Some(entry.clone()),
        };
        compared += 1;
    }
    Replayed {
        compared,
        raced: replay.raced.get(),
        held_back: any_held_back,
    }
}

/// The assertion both golden replays make about the delta.
fn assert_delta_applied(id: &str, held_back: bool) {
    assert_eq!(
        held_back,
        NOT_INSTALLED_DELTAS.contains(&id),
        "{id}: the frame and the add report are held back exactly when deltas.json names the case"
    );
}

#[tokio::test]
async fn golden_mac_arch_replays_every_case() {
    let cases = slice_cases("mac_arch");
    let (count, floor) = manifest("mac_arch");
    assert_eq!(floor as usize, MAC_ARCH_FLOOR, "the manifest floor moved");
    assert_eq!(cases.len() as u64, count, "every case on disk is counted");
    assert!(
        cases.len() >= MAC_ARCH_FLOOR,
        "{} cases, the floor is {MAC_ARCH_FLOOR}",
        cases.len()
    );
    let mut compared = 0;
    for (id, case) in &cases {
        let replayed = replay_case(id, case, tokio::runtime::Handle::current(), false).await;
        assert_eq!(
            replayed.compared,
            jarr(case, "steps").len(),
            "{id}: every step compared"
        );
        assert_delta_applied(id, replayed.held_back);
        compared += 1;
    }
    assert_eq!(compared, cases.len());
    report(&format!(
        "golden mac_arch: compared {compared} floor {MAC_ARCH_FLOOR}"
    ));
}

/// Quick 261204-bjv: a seed whose answer predates a verdict still answers every case as recorded.
#[tokio::test]
async fn golden_mac_arch_replays_a_seed_from_a_stale_read_as_recorded() {
    let cases = slice_cases("mac_arch");
    let mut compared = 0;
    let mut raced = Vec::new();
    for (id, case) in &cases {
        let replayed = replay_case(id, case, tokio::runtime::Handle::current(), true).await;
        assert_eq!(
            replayed.compared,
            jarr(case, "steps").len(),
            "{id} (stale seed read): every step compared"
        );
        assert_delta_applied(id, replayed.held_back);
        if replayed.raced {
            raced.push(id.to_string());
        }
        compared += 1;
    }
    assert_eq!(
        raced, STALE_SEED_CASES,
        "a stale seed read differs from a fresh one exactly in the cases STALE_SEED_CASES names"
    );
    report(&format!(
        "golden mac_arch stale seed read: compared {compared}, raced {}",
        raced.len()
    ));
}

#[test]
fn the_documented_mac_arch_deltas_are_exactly_those_this_replay_treats_differently() {
    let want: BTreeSet<String> = NOT_INSTALLED_DELTAS.iter().map(|s| s.to_string()).collect();
    assert_eq!(delta_ids("mac_arch"), want);
    let cases: BTreeSet<String> = slice_cases("mac_arch")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let path = golden_dir("mac_arch").join("deltas.json");
    let deltas: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("read deltas.json")).expect("parse");
    for id in NOT_INSTALLED_DELTAS {
        assert!(
            cases.contains(id),
            "deltas.json names a case that does not exist: {id}"
        );
        let reason = deltas[id].as_str().unwrap_or_default();
        assert!(reason.len() > 100, "{id}: a delta carries its reason");
        assert!(
            reason.contains("261229-c3h"),
            "{id}: the reason names the quick"
        );
    }
}

/// [`game`], installed.
fn installed_game(app_id: &str) -> Json {
    let mut entry = game(app_id);
    if let Json::Obj(o) = &mut entry {
        o.insert_js("is_installed", Json::Bool(true));
    }
    entry
}

/// Quick 261229-c3h: a `32` verdict for a game that is held and not installed still marks the entry, and
/// offers and reports nothing.
#[tokio::test]
async fn a_32_verdict_for_a_game_that_is_not_installed_pushes_it_and_prompts_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());

    let reply = owner.apply_mac_arch_verdict("1000", MacArch::Bit32);

    assert_eq!(
        reply.entry.expect("the entry is held").get("mac_arch"),
        Some(&Json::Str("32".to_string()))
    );
    assert_eq!(
        fx.recording
            .take_emits()
            .iter()
            .map(|(c, _)| c.as_str())
            .collect::<Vec<_>>(),
        ["pushGameToLibrary"]
    );
    assert_eq!(fx.recording.take_frames(), vec![], "no frame");
    assert!(fx.recording.take_reports().is_empty(), "no report");
    let held_back: Vec<String> = fx
        .recording
        .log_lines()
        .into_iter()
        .filter(|l| l.contains("not installed"))
        .collect();
    assert_eq!(held_back.len(), 1, "one line: {held_back:?}");
    assert!(held_back[0].contains("1000"));
}

/// Quick 261229-c3h: only the `32` verdict's frame and report wait for an installed game. A contradicted
/// curated `32` is still reported for removal, and the `64` frame still goes out.
#[tokio::test]
async fn a_64_verdict_reports_and_frames_whether_or_not_the_game_is_installed() {
    for entry in [game("1000"), installed_game("1000")] {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&[entry], Some(PINNED_NOW_MS));
        fx.seed_metadata(&[(
            "1000".to_string(),
            parse_text(
                r#"{"art_cover":"","art_square":"","extra":{"reqs":[]},"mac_arch":"32","mac_arch_source":"known-fix"}"#,
            ),
        )]);
        let owner = fx.open(tokio::runtime::Handle::current());

        owner.apply_mac_arch_verdict("1000", MacArch::Bit64);

        assert_eq!(
            reports_of(&fx.recording.take_reports()),
            vec![(
                "1000".to_string(),
                "macArch".to_string(),
                "remove".to_string(),
                "macho".to_string()
            )]
        );
        assert_eq!(
            fx.recording.take_frames(),
            vec![(
                MAC_ARCH_VERDICT_FRAME.to_string(),
                vec![json!({"appId": "1000", "verdict": "64"})]
            )]
        );
    }
}

#[tokio::test]
async fn the_verdict_is_pushed_then_reported_then_framed_in_that_order() {
    for (verdict, known_fix, want_report) in [
        ("32", false, Some(KnownFixOp::Add)),
        ("64", true, Some(KnownFixOp::Remove)),
        ("64", false, None),
    ] {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&[installed_game("1000")], Some(PINNED_NOW_MS));
        let mut meta = r#"{"art_cover":"","art_square":"","extra":{"reqs":[]}"#.to_string();
        if known_fix {
            meta.push_str(r#","mac_arch":"32","mac_arch_source":"known-fix""#);
        }
        meta.push('}');
        fx.seed_metadata(&[("1000".to_string(), parse_text(&meta))]);
        let timeline = Timeline::new(HostPlatform::Mac);
        let owner = fx.open_with_host(tokio::runtime::Handle::current(), timeline.clone());

        owner.apply_mac_arch_verdict("1000", MacArch::parse(verdict).expect("verdict"));

        let channels: Vec<String> = timeline.take().into_iter().map(|(c, _)| c).collect();
        let mut want = vec!["pushGameToLibrary".to_string()];
        if want_report.is_some() {
            want.push("knownFixReport".to_string());
        }
        want.push(format!("frame:{MAC_ARCH_VERDICT_FRAME}"));
        assert_eq!(channels, want, "verdict {verdict} known_fix {known_fix}");
    }
}

#[tokio::test]
async fn an_unknown_verdict_text_is_not_a_verdict() {
    for text in ["", "16", "128", "unknown", "32 ", "64.0"] {
        assert_eq!(MacArch::parse(text), None, "{text:?}");
    }
    assert_eq!(MacArch::parse("32"), Some(MacArch::Bit32));
    assert_eq!(MacArch::parse("64"), Some(MacArch::Bit64));
}

/// D-28: Rust writes the library and `steam_metadata`, and no other store (the separate Mac arch store the
/// TS keeps is still the TS's).
#[tokio::test]
async fn the_verdict_and_the_seed_write_no_other_store() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    owner.apply_mac_arch_verdict("1000", MacArch::Bit32);
    owner.seed_known_fix("1000", true);
    owner.seed_known_fix("1000", false);
    assert!(owner.flush(Duration::from_secs(10)));

    let mut names: Vec<String> = std::fs::read_dir(fx.user_data.join("store_cache"))
        .expect("store_cache")
        .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "steam_library.json",
            "steam_metadata.json",
            "steam_sync.json"
        ]
    );
}

#[tokio::test]
async fn a_verdict_for_an_app_the_library_does_not_hold_pushes_nothing_and_logs_once() {
    // No metadata file exists, and the verdict creates the entry, as the TS does for an app it has not
    // fetched; with the library entry absent nothing else goes out (quick 261229-c3h).
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let reply = owner.apply_mac_arch_verdict("999", MacArch::Bit32);
    assert_eq!(reply.entry, None, "never fabricated");
    assert!(owner.get("999").is_none());
    assert_eq!(
        fx.recording.take_emits(),
        vec![],
        "no push for an absent entry"
    );
    assert_eq!(fx.recording.take_frames(), vec![], "no frame");
    assert!(fx.recording.take_reports().is_empty(), "no report");
    assert_eq!(
        owner
            .metadata_entry("999")
            .and_then(|m| m.get("mac_arch").cloned()),
        Some(Json::Str("32".to_string())),
        "the verdict is stored"
    );
    let logs = fx.recording.log_lines();
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("no library entry to update"))
            .count(),
        1
    );
    // A second verdict for the same app does not repeat the line. The first verdict settled the arch, so
    // reopen it first, or the second would be refused before it reached the log.
    for key in ["mac_arch_verified", "mac_arch"] {
        owner
            .remove_metadata_subkey("999", key)
            .expect("reopen the arch");
    }
    owner.apply_mac_arch_verdict("999", MacArch::Bit64);
    assert_eq!(
        fx.recording.take_frames().len(),
        1,
        "the second verdict applied"
    );
    let logs = fx.recording.log_lines();
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("no library entry to update"))
            .count(),
        1,
        "logged once per app"
    );
}

/// Quick 261204-9na: a verdict for an arch already settled (verified, or a Mach-O `'32'`) is refused.
#[tokio::test]
async fn a_verdict_for_an_arch_already_settled_is_refused() {
    let base = r#""art_cover":"","art_square":"","extra":{"reqs":[]}"#;
    let refused = [
        (
            r#","mac_arch":"64","mac_arch_source":"macho","mac_arch_verified":true"#,
            MacArch::Bit32,
        ),
        (
            r#","mac_arch":"32","mac_arch_source":"macho","mac_arch_verified":true"#,
            MacArch::Bit32,
        ),
        (
            r#","mac_arch":"64","mac_arch_source":"macho","mac_arch_verified":true"#,
            MacArch::Bit64,
        ),
        (
            r#","mac_arch":"32","mac_arch_source":"macho""#,
            MacArch::Bit64,
        ),
    ];
    for (row, (meta, verdict)) in refused.into_iter().enumerate() {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
        fx.seed_metadata(&[("1000".to_string(), parse_text(&format!("{{{base}{meta}}}")))]);
        let owner = fx.open(tokio::runtime::Handle::current());
        assert!(owner.flush(Duration::from_secs(10)));
        let rev_before = owner.rev();
        let writes_before = owner.persist_writes();
        let library_before = fx.file_text("steam_library");
        let metadata_before = fx.file_text("steam_metadata");

        let reply = owner.apply_mac_arch_verdict("1000", verdict);
        assert!(owner.flush(Duration::from_secs(10)));

        let entry = reply.entry.expect("the entry is held");
        assert_eq!(Some(&entry), owner.get("1000").as_ref(), "row {row}: entry");
        assert_eq!(
            entry.get("mac_arch"),
            None,
            "row {row}: mac_arch not pushed"
        );
        assert_eq!(reply.rev, rev_before, "row {row}: rev");
        assert_eq!(fx.recording.take_emits(), vec![], "row {row}: emits");
        assert_eq!(fx.recording.take_frames(), vec![], "row {row}: frames");
        assert!(fx.recording.take_reports().is_empty(), "row {row}: reports");
        assert_eq!(owner.persist_writes(), writes_before, "row {row}: writes");
        assert_eq!(
            fx.file_text("steam_library"),
            library_before,
            "row {row}: library bytes"
        );
        assert_eq!(
            fx.file_text("steam_metadata"),
            metadata_before,
            "row {row}: metadata bytes"
        );
        assert_eq!(
            fx.recording
                .log_lines()
                .iter()
                .filter(|l| l.contains("was refused"))
                .count(),
            1,
            "row {row}: one refusal line"
        );
    }

    // Control: a curated known-fix '32' does not settle the arch, so its Mach-O contradiction applies.
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    fx.seed_metadata(&[(
        "1000".to_string(),
        parse_text(&format!(
            r#"{{{base},"mac_arch":"32","mac_arch_source":"known-fix"}}"#
        )),
    )]);
    let owner = fx.open(tokio::runtime::Handle::current());
    let reply = owner.apply_mac_arch_verdict("1000", MacArch::Bit64);
    assert!(owner.flush(Duration::from_secs(10)));
    let pushes = fx
        .recording
        .take_emits()
        .into_iter()
        .filter(|(c, _)| c == "pushGameToLibrary")
        .count();
    assert_eq!(pushes, 1, "control: one push");
    assert_eq!(
        reports_of(&fx.recording.take_reports()),
        vec![(
            "1000".to_string(),
            "macArch".to_string(),
            "remove".to_string(),
            "macho".to_string()
        )],
        "control: the curated '32' is reported for removal"
    );
    assert_eq!(fx.recording.take_frames().len(), 1, "control: one frame");
    assert_eq!(
        reply.entry.expect("the entry is held").get("mac_arch"),
        Some(&Json::Str("64".to_string())),
        "control: the verdict applied"
    );
}

/// Quick 261204-9na: eight verdicts for one unsettled app, released together, apply exactly once.
#[tokio::test(flavor = "multi_thread")]
async fn racing_verdicts_for_one_app_apply_exactly_once_under_the_verdict_lock() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[installed_game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let barrier = std::sync::Barrier::new(8);
    std::thread::scope(|s| {
        for n in 0..8 {
            let owner = &owner;
            let barrier = &barrier;
            s.spawn(move || {
                let verdict = if n % 2 == 0 {
                    MacArch::Bit32
                } else {
                    MacArch::Bit64
                };
                barrier.wait();
                owner.apply_mac_arch_verdict("1000", verdict);
            });
        }
    });
    assert!(owner.flush(Duration::from_secs(10)));

    let frames = fx.recording.take_frames();
    assert_eq!(
        frames.len(),
        1,
        "exactly one verdict was framed: {frames:?}"
    );
    let winner = frames[0].1[0]["verdict"]
        .as_str()
        .expect("a verdict")
        .to_string();
    let pushes = fx
        .recording
        .take_emits()
        .into_iter()
        .filter(|(c, _)| c == "pushGameToLibrary")
        .count();
    assert_eq!(pushes, 1, "exactly one verdict was pushed");
    let entry = owner.get("1000").expect("the entry is held");
    assert_eq!(
        entry.get("mac_arch").and_then(Json::as_str),
        Some(winner.as_str()),
        "the entry carries the winner"
    );
    let meta = owner.metadata_entry("1000").expect("the metadata entry");
    assert_eq!(
        meta.get("mac_arch").and_then(Json::as_str),
        Some(winner.as_str()),
        "the metadata carries the winner"
    );
    assert_eq!(meta.get("mac_arch_verified"), Some(&Json::Bool(true)));
    let want_reports = usize::from(winner == "32");
    assert_eq!(fx.recording.take_reports().len(), want_reports, "reports");
    assert_eq!(
        fx.recording
            .log_lines()
            .iter()
            .filter(|l| l.contains("was refused"))
            .count(),
        7,
        "the seven losers were refused"
    );
}

/// Quick 261204-bjv: a known-fix hint for an arch already verified is refused.
#[tokio::test]
async fn a_known_fix_seed_for_a_verified_arch_is_refused() {
    let base = r#""art_cover":"","art_square":"","extra":{"reqs":[]}"#;
    let refused = [
        r#","mac_arch":"64","mac_arch_source":"macho","mac_arch_verified":true"#,
        r#","mac_arch":"32","mac_arch_source":"macho","mac_arch_verified":true"#,
        // The shape this bug left behind: the verified check runs before the seeded check.
        r#","mac_arch":"32","mac_arch_source":"known-fix","mac_arch_verified":true"#,
    ];
    for (row, meta) in refused.into_iter().enumerate() {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
        fx.seed_metadata(&[("1000".to_string(), parse_text(&format!("{{{base}{meta}}}")))]);
        let owner = fx.open(tokio::runtime::Handle::current());
        assert!(owner.flush(Duration::from_secs(10)));
        let rev_before = owner.rev();
        let writes_before = owner.persist_writes();
        let library_before = fx.file_text("steam_library");
        let metadata_before = fx.file_text("steam_metadata");

        let reply = owner.seed_known_fix("1000", true);
        assert!(owner.flush(Duration::from_secs(10)));

        let entry = reply.entry.expect("the entry is held");
        assert_eq!(Some(&entry), owner.get("1000").as_ref(), "row {row}: entry");
        assert_eq!(
            entry.get("mac_arch"),
            None,
            "row {row}: mac_arch not pushed"
        );
        assert_eq!(reply.rev, rev_before, "row {row}: rev");
        assert_eq!(fx.recording.take_emits(), vec![], "row {row}: emits");
        assert_eq!(fx.recording.take_frames(), vec![], "row {row}: frames");
        assert!(fx.recording.take_reports().is_empty(), "row {row}: reports");
        assert_eq!(owner.persist_writes(), writes_before, "row {row}: writes");
        assert_eq!(
            fx.file_text("steam_library"),
            library_before,
            "row {row}: library bytes"
        );
        assert_eq!(
            fx.file_text("steam_metadata"),
            metadata_before,
            "row {row}: metadata bytes"
        );
        assert_eq!(
            fx.recording
                .log_lines()
                .iter()
                .filter(|l| l.contains("known-fix seed was refused"))
                .count(),
            1,
            "row {row}: one refusal line"
        );
    }

    // Control: with no metadata entry the hint seeds.
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    let reply = owner.seed_known_fix("1000", true);
    assert!(owner.flush(Duration::from_secs(10)));
    let pushes = fx
        .recording
        .take_emits()
        .into_iter()
        .filter(|(c, _)| c == "pushGameToLibrary")
        .count();
    assert_eq!(pushes, 1, "control: one push");
    assert_eq!(
        reply.entry.expect("the entry is held").get("mac_arch"),
        Some(&Json::Str("32".to_string())),
        "control: the hint seeded the entry"
    );
    let meta = owner.metadata_entry("1000").expect("the metadata entry");
    assert_eq!(
        meta.get("mac_arch").and_then(Json::as_str),
        Some("32"),
        "control: metadata mac_arch"
    );
    assert_eq!(
        meta.get("mac_arch_source").and_then(Json::as_str),
        Some("known-fix"),
        "control: metadata source"
    );
    assert_eq!(
        meta.get("mac_arch_verified"),
        None,
        "control: a seed never verifies"
    );
    assert!(
        !fx.recording
            .log_lines()
            .iter()
            .any(|l| l.contains("was refused")),
        "control: nothing refused"
    );

    // Control: no hint over a verified arch retracts nothing.
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    fx.seed_metadata(&[(
        "1000".to_string(),
        parse_text(&format!(
            r#"{{{base},"mac_arch":"64","mac_arch_source":"macho","mac_arch_verified":true}}"#
        )),
    )]);
    let owner = fx.open(tokio::runtime::Handle::current());
    let reply = owner.seed_known_fix("1000", false);
    assert!(owner.flush(Duration::from_secs(10)));
    assert_eq!(
        reply.entry.expect("the entry is held").get("mac_arch"),
        None,
        "control: nothing retracted"
    );
    assert!(
        !fx.recording
            .log_lines()
            .iter()
            .any(|l| l.contains("was refused")),
        "control: nothing refused"
    );
}

/// Quick 261204-bjv: a seed (hint or retraction) and a `64` verdict for one app, released together, always
/// end on the verdict's arch.
#[tokio::test(flavor = "multi_thread")]
async fn a_seed_and_a_verdict_released_together_end_on_the_verdicts_arch() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(tokio::runtime::Handle::current());
    for round in 0..64 {
        for key in ["mac_arch_verified", "mac_arch", "mac_arch_source"] {
            owner
                .remove_metadata_subkey("1000", key)
                .expect("reset the arch");
        }
        // Even rounds race a hint; odd rounds plant a known-fix '32' first, then race its retraction.
        let hint = round % 2 == 0;
        if !hint {
            owner.seed_known_fix("1000", true);
            let planted = owner.metadata_entry("1000").expect("the metadata entry");
            assert_eq!(
                (
                    planted.get("mac_arch").and_then(Json::as_str),
                    planted.get("mac_arch_source").and_then(Json::as_str)
                ),
                (Some("32"), Some("known-fix")),
                "round {round}: the seed is planted"
            );
        }
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            let owner = &owner;
            let barrier = &barrier;
            s.spawn(move || {
                barrier.wait();
                owner.seed_known_fix("1000", hint);
            });
            s.spawn(move || {
                barrier.wait();
                owner.apply_mac_arch_verdict("1000", MacArch::Bit64);
            });
        });

        let meta = owner.metadata_entry("1000").expect("the metadata entry");
        assert!(
            meta.get("mac_arch").and_then(Json::as_str) == Some("64")
                && meta.get("mac_arch_source").and_then(Json::as_str) == Some("macho")
                && meta.get("mac_arch_verified") == Some(&Json::Bool(true)),
            "round {round}: the seed and the verdict ended on {meta:?}"
        );
        assert_eq!(
            owner
                .get("1000")
                .expect("the entry is held")
                .get("mac_arch")
                .and_then(Json::as_str),
            Some("64"),
            "round {round}: the seed and the verdict ended on {meta:?}"
        );
        fx.recording.take_emits();
        fx.recording.take_frames();
        fx.recording.take_reports();
    }
    assert!(owner.flush(Duration::from_secs(10)));
}
