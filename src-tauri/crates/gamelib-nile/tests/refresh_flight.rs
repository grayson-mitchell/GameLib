//! The Amazon library refresh end to end through the production runner seam against `gamelib-nile-stub` (92.2-17, D-13,
//! T-92.2-39): what `golden/library` cannot reach because its runner is scripted, and what no recording holds.
//!
//! - `refresh` is single flight: two callers that overlap start one `library sync`, write one list, send one verdict and both
//!   get the answer; a caller after the flight ended syncs anew (delta `nile-refresh-is-single-flight`);
//! - a sync that logs an ERROR line and exits 0 is `unknown`: the latch stays set and the list is still published, even when
//!   the output also holds the success line (delta `nile-sync-error-line-is-not-a-proven-session`); a clean sync that
//!   carries `Successfully synced the library` clears the latch;
//! - a `library.json` that is not a list loads nothing and logs a fixed line (delta
//!   `nile-corrupt-library-json-is-logged-not-thrown`);
//! - an update list that is not a JSON list is the fixed `nile_list_updates:bad-output` (delta
//!   `nile-list-updates-errors-are-fixed-words`);
//! - a `fuel.json` that is not valid JSON5 answers null and a fixed line, and one with comments and trailing commas parses
//!   (T-92.2-38).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_engine::sinks::EngineUi;
use gamelib_nile::dispatch;
use gamelib_nile::library::stores;
use gamelib_store::json::Json;
use serde_json::{json, Value};

const SYNCED: &str =
    "INFO [LIBRARY]:\t Synchronizing library\nINFO [LIBRARY]:\t Successfully synced the library\n";

/// `<md5("synthetic-user")>.enc`, where nile keeps the encrypted token.
const TOKEN_FILE: &str = "5a2d80ca57ea2ebdfb8b521cbba19dd5.enc";

#[derive(Default)]
struct Frames {
    sent: Mutex<Vec<Value>>,
}

impl EngineUi for Frames {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.sent.lock().unwrap().push(json!([
            channel,
            args.first().cloned().unwrap_or(Value::Null)
        ]));
    }
}

impl Frames {
    fn verdicts(&self) -> Vec<Value> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|frame| frame[0] == "nileSignInChanged")
            .map(|frame| frame[1].clone())
            .collect()
    }
}

fn observed() -> (Rig, Arc<RecordingLog>, Arc<Frames>) {
    let frames = Arc::new(Frames::default());
    let ui: Arc<dyn EngineUi> = frames.clone();
    let (rig, log) = Rig::observed(ui);
    (rig, log, frames)
}

fn signed_in_with_a_library(rig: &Rig) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(
        &rig.ctx.paths.user_json,
        r#"{"user_id":"synthetic-user","name":"Synthetic User"}"#,
    )
    .unwrap();
    std::fs::write(rig.ctx.paths.nile_config.join(TOKEN_FILE), "never read").unwrap();
    std::fs::write(
        &rig.ctx.paths.library_json,
        json!([{ "id": "app-1", "product": { "id": "app-1", "title": "App One", "productDetail": {
            "iconUrl": "https://example.invalid/icon.png", "details": {} } } }])
        .to_string(),
    )
    .unwrap();
}

fn latch(rig: &Rig) {
    stores::config_store(&rig.ctx)
        .unwrap()
        .set(stores::EXPIRED_KEY, Json::Bool(true))
        .unwrap();
}

fn script(rig: &Rig, name: &str, stdout: &str, stderr: &str, code: i64) -> std::path::PathBuf {
    scripted(rig.tmp.path(), name, stdout, stderr, code)
}

async fn op(rig: &Rig, name: &str, args: Vec<Value>, script: &Path) -> Result<Value, String> {
    let mut all = args;
    all.push(rig.host(script));
    dispatch(name, &all, &rig.ctx).await
}

fn count(log: &RecordingLog, text: &str) -> usize {
    log.all().iter().filter(|line| line.contains(text)).count()
}

fn empty_run() -> Value {
    json!({ "stderr": "", "stdout": "" })
}

#[tokio::test]
async fn two_callers_that_overlap_share_one_sync() {
    let (rig, log, frames) = observed();
    signed_in_with_a_library(&rig);
    let ok = script(&rig, "sync-ok", "", SYNCED, 0);

    let (a, b) = tokio::join!(
        op(&rig, "nile_refresh", vec![], &ok),
        op(&rig, "nile_refresh", vec![], &ok)
    );

    assert_eq!(a, Ok(empty_run()));
    assert_eq!(b, Ok(empty_run()));
    assert_eq!(rig.spawn_count(), 1, "one `library sync` for the burst");
    assert_eq!(count(&log, "Game list updated, got 1 games"), 1);
    assert_eq!(count(&log, "Refreshing library..."), 1);
    assert_eq!(
        frames.verdicts(),
        vec![json!({ "kind": "verdict", "outcome": "healthy" })]
    );
    assert_eq!(stores::stored_library(&rig.ctx).len(), 1);
}

#[tokio::test]
async fn a_caller_after_the_flight_ended_syncs_again() {
    let (rig, log, _frames) = observed();
    signed_in_with_a_library(&rig);
    let ok = script(&rig, "sync-ok", "", SYNCED, 0);

    assert_eq!(op(&rig, "nile_refresh", vec![], &ok).await, Ok(empty_run()));
    assert_eq!(op(&rig, "nile_refresh", vec![], &ok).await, Ok(empty_run()));

    assert_eq!(rig.spawn_count(), 2);
    assert_eq!(count(&log, "Game list updated, got 1 games"), 2);
}

#[tokio::test]
async fn nobody_signed_in_answers_the_default_and_runs_nothing() {
    let (rig, log, frames) = observed();
    let ok = script(&rig, "sync-ok", "", SYNCED, 0);

    assert_eq!(op(&rig, "nile_refresh", vec![], &ok).await, Ok(empty_run()));

    assert_eq!(rig.spawn_count(), 0);
    assert!(log.all().is_empty());
    assert!(frames.verdicts().is_empty());
}

/// 92.3 CR-01, delta `nile-latch-clear-is-the-shell-owners`: a clean sync sends `healthy` and leaves the latch for the shell's
/// sign-in owner to clear. A crate that cleared it as well made the owner see a flag already gone, answer `unchanged`, and
/// never publish the healthy outcome.
#[tokio::test]
async fn a_clean_sync_sends_healthy_and_leaves_the_latch_to_the_shell_owner() {
    let (rig, _log, frames) = observed();
    signed_in_with_a_library(&rig);
    latch(&rig);
    let ok = script(&rig, "sync-ok", "", SYNCED, 0);

    op(&rig, "nile_refresh", vec![], &ok).await.unwrap();

    assert!(
        stores::expired(&rig.ctx),
        "the crate never writes the latch"
    );
    assert_eq!(
        frames.verdicts(),
        vec![json!({ "kind": "verdict", "outcome": "healthy" })]
    );
}

#[tokio::test]
async fn an_error_line_on_exit_zero_leaves_the_latch_and_still_publishes_the_list() {
    for (name, stderr) in [
        (
            "error-only",
            "INFO [LIBRARY]:\t Synchronizing library\nERROR [LIBRARY]:\t the sync was refused\n",
        ),
        // The success line beside an ERROR line is not a proven session either.
        (
            "error-and-success",
            "ERROR [LIBRARY]:\t one page failed\nINFO [LIBRARY]:\t Successfully synced the library\n",
        ),
    ] {
        let (rig, _log, frames) = observed();
        signed_in_with_a_library(&rig);
        latch(&rig);
        let run = script(&rig, name, "", stderr, 0);

        op(&rig, "nile_refresh", vec![], &run).await.unwrap();

        assert!(stores::expired(&rig.ctx), "{name}: the latch stays set");
        assert_eq!(
            frames.verdicts(),
            vec![json!({ "kind": "verdict", "outcome": "unknown" })],
            "{name}"
        );
        assert_eq!(stores::stored_library(&rig.ctx).len(), 1, "{name}");
    }
}

/// Quick 261223-ne2, delta `nile-sync-undecryptable-token-is-expired`: with no Amazon game installed the sign-in probe never
/// reaches the token (`No games installed`, exit 0), so the sync is the only run that finds out it cannot be decrypted.
#[tokio::test]
async fn a_sync_that_cannot_decrypt_the_token_sends_expired_and_any_other_crash_is_unknown() {
    let trace = "Traceback (most recent call last):\n  File \"cli.py\", line 148, in handle_library\n  File \"nile/api/authorization.py\", line 171, in is_token_expired\n  File \"nile/utils/config.py\", line 152, in get\n";
    for (name, stderr, code, outcome) in [
        (
            "undecryptable",
            format!("{trace}ValueError: Padding is incorrect.\n"),
            1,
            "expired",
        ),
        // The other wording of the same failure (live check, 2026-12-23).
        (
            "undecryptable-pkcs7",
            format!("{trace}ValueError: PKCS#7 padding is incorrect.\n"),
            1,
            "expired",
        ),
        (
            "other-crash",
            format!("{trace}KeyError: 'tokens'\n"),
            1,
            "unknown",
        ),
        // The words without a failed run prove nothing.
        (
            "exit-zero",
            format!("{trace}ValueError: Padding is incorrect.\n"),
            0,
            "unknown",
        ),
    ] {
        let (rig, _log, frames) = observed();
        signed_in_with_a_library(&rig);
        let run = script(&rig, name, "", &stderr, code);

        op(&rig, "nile_refresh", vec![], &run).await.unwrap();

        assert_eq!(
            frames.verdicts(),
            vec![json!({ "kind": "verdict", "outcome": outcome })],
            "{name}"
        );
        assert!(
            !stores::expired(&rig.ctx),
            "{name}: the crate never writes the latch"
        );
        assert_eq!(stores::stored_library(&rig.ctx).len(), 1, "{name}");
    }
}

/// Delta `nile-sync-missing-token-is-expired`: with no token file the sync sends `expired`, and the stored list is still
/// published. A clean sync stays `healthy`.
#[tokio::test]
async fn a_sync_with_no_token_file_sends_expired_and_a_clean_one_stays_healthy() {
    let crash = "Traceback (most recent call last):\n  File \"cli.py\", line 148, in handle_library\n  File \"nile/api/library.py\", line 1, in sync\nAttributeError: 'NoneType' object has no attribute 'get'\n";
    let error_line = "ERROR [LIBRARY]:\t the sync was refused\n";
    for (name, stderr, code, with_token, outcome) in [
        ("missing-crash", crash, 1, false, "expired"),
        ("present-crash", crash, 1, true, "unknown"),
        ("missing-error-line", error_line, 0, false, "expired"),
        ("missing-clean", SYNCED, 0, false, "healthy"),
    ] {
        let (rig, _log, frames) = observed();
        signed_in_with_a_library(&rig);
        if !with_token {
            std::fs::remove_file(rig.ctx.paths.nile_config.join(TOKEN_FILE)).unwrap();
        }
        let run = script(&rig, name, "", stderr, code);

        op(&rig, "nile_refresh", vec![], &run).await.unwrap();

        assert_eq!(
            frames.verdicts(),
            vec![json!({ "kind": "verdict", "outcome": outcome })],
            "{name}"
        );
        assert!(
            !stores::expired(&rig.ctx),
            "{name}: the crate never writes the latch"
        );
        assert_eq!(stores::stored_library(&rig.ctx).len(), 1, "{name}");
    }
}

#[tokio::test]
async fn a_library_json_that_is_not_a_list_loads_nothing_and_says_so_in_fixed_words() {
    let (rig, log, _frames) = observed();
    signed_in_with_a_library(&rig);
    let ok = script(&rig, "sync-ok", "", SYNCED, 0);
    op(&rig, "nile_refresh", vec![], &ok).await.unwrap();
    std::fs::write(&rig.ctx.paths.library_json, r#"{"not":"a list"}"#).unwrap();

    let loaded = dispatch("nile_library_load", &[], &rig.ctx).await.unwrap();

    // The game already in memory stays; nothing is thrown.
    assert_eq!(loaded.as_array().map(Vec::len), Some(1));
    assert_eq!(
        count(&log, "Could not read library.json: it is not a JSON list"),
        1
    );
    assert!(!log.all().iter().any(|line| line.contains("not a list")));
}

#[tokio::test]
async fn an_update_list_that_is_not_a_list_is_a_fixed_word() {
    let (rig, log, _frames) = observed();
    signed_in_with_a_library(&rig);
    let bad = script(&rig, "bad-list", "{\"planted\": \"secret-text\"}", "", 0);

    let answer = op(&rig, "nile_list_updates", vec![], &bad).await;

    assert_eq!(answer, Err("nile_list_updates:bad-output".to_string()));
    assert!(log.all().iter().all(|line| !line.contains("secret-text")));
}

#[tokio::test]
async fn a_fuel_json_with_comments_and_trailing_commas_parses_and_a_broken_one_is_null() {
    let (rig, log, _frames) = observed();
    let game = rig.home.root().join("Games/App");
    std::fs::create_dir_all(&game).unwrap();
    let path = game.to_string_lossy().into_owned();
    std::fs::write(
        game.join("fuel.json"),
        "// publisher's comment\n{ \"SchemaVersion\": \"2\", /* c */ \"Args\": [1, 2,], }",
    )
    .unwrap();

    let fuel = dispatch("nile_fuel_json", &[json!("app-1"), json!(path)], &rig.ctx).await;
    assert_eq!(fuel, Ok(json!({ "SchemaVersion": "2", "Args": [1, 2] })));

    std::fs::write(game.join("fuel.json"), "{ \"planted\": \"secret-text\", ").unwrap();
    let broken = dispatch("nile_fuel_json", &[json!("app-1"), json!(path)], &rig.ctx).await;
    assert_eq!(broken, Ok(Value::Null));
    assert!(count(&log, ": invalid JSON5") == 1);
    assert!(log.all().iter().all(|line| !line.contains("secret-text")));
}
