//! Replays `golden/redeem` (90-04, recorded from the TypeScript `redeemKey` and the registered `redeemSteamKey`
//! handler) against [`gamelib_steamsvc::redeem`] (90-12, D-11, SC1).
//!
//! The replay drives the Rust redeem over the scripted ports (`tests/common`): a [`SessionPolicy`] over a scripted
//! CM that answers what the recording answered and asserts each call's channel and arguments, a scripted keyring
//! and a real `steam_store/config` row. Per step it compares the answer the renderer would receive and the config
//! document after it; at the end it requires every recorded CM and keyring call to have been made, in order, and no
//! other.
//!
//! The key never appears in a log line, an error or a `Debug` output (T-90-36, Pitfall 7): a capturing logger is
//! installed for this test binary and the whole capture is searched for the synthetic key after every case.
//!
//! Cases replayed as documented deltas (quick 261203-nwy, `redeem/deltas.json`, the table [`DELTAS`]). The
//! recordings stay as the TypeScript wrote them. Four cases hold a `redeemSteamKey.handlerOnly` step: the TS handler
//! checked the payload a second time after the inbound schema and answered `invalid-request`, an answer reachable
//! only by calling the handler directly. The Rust has one check, [`RedeemPayload::validate`], which the native
//! `redeemSteamKey` channel applies once (`decode_redeem`, `src-tauri/src/steamsvc_dispatch.rs`). So the replay
//! expects that step to be refused by `validate` with exactly the refusal the same case's own `validateInbound`
//! step recorded for the same input, never a refusal written by hand. The TS handler was deleted in 90-15, so a
//! case is never re-recorded and `deltas.json` is the record of how the Rust differs.

mod common;

use std::path::Path;

use std::sync::{Arc, Mutex, Once};

use common::*;
use gamelib_steamsvc::ports::Clock;
use gamelib_steamsvc::redeem::{redeem, RedeemPayload, RedeemReply};
use gamelib_steamsvc::session::SessionPolicy;
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::{json, Value};

/// Cases whose behaviour is not implemented yet: none.
const PENDING: &[&str] = &[];

/// The cases replayed against a documented difference from the recording (`redeem/deltas.json`): each holds a
/// `redeemSteamKey.handlerOnly` step, the TS handler's repeat check, which the Rust does not have.
const DELTAS: &[&str] = &[
    "redeem--empty-key",
    "redeem--malformed-store",
    "redeem--non-string-key",
    "redeem--null-payload",
];

/// The quick task whose reasons in `deltas.json` name the differences.
const DELTA_QUICK: &str = "261203-nwy";

/// The op of the TS handler's own check, called directly past the schema.
const HANDLER_ONLY: &str = "redeemSteamKey.handlerOnly";

/// The refusal an earlier `validateInbound` step of the same case recorded for `input`, if any.
fn recorded_refusal_for(steps: &[Step], input: &Value) -> Option<String> {
    steps
        .iter()
        .filter(|step| step.op() == "validateInbound" && step.input() == input)
        .find(|step| step.result()["verdict"]["ok"] == json!(false))
        .and_then(|step| step.result()["verdict"]["rejection"].as_str())
        .map(str::to_string)
}

/// The synthetic key every case sends. No log line, error or `Debug` output may hold it.
const KEY: &str = "AAAAA-BBBBB-CCCCC";

/// A secret the keyring script answers with; it must not surface either.
const SYNTHETIC_TOKEN_MARK: &str = "fake-refresh-token";

// ---------------------------------------------------------------------------------------------
// The log capture (T-90-36)
// ---------------------------------------------------------------------------------------------

struct CaptureLogger {
    lines: Mutex<Vec<String>>,
}

impl log::Log for CaptureLogger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("{} {}", record.level(), record.args()));
    }
    fn flush(&self) {}
}

static LOGGER: CaptureLogger = CaptureLogger {
    lines: Mutex::new(Vec::new()),
};
static INSTALL: Once = Once::new();

/// Installs the capturing logger once for this binary and returns every line captured so far.
fn captured() -> Vec<String> {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(log::LevelFilter::Trace);
    });
    LOGGER
        .lines
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

struct PausedClock {
    start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

/// T-90-36: no captured line holds the key or a token, and the capture is live (the outcome line of a replayed
/// redeem is in it, so an empty capture cannot pass for a clean one).
fn log_problems() -> Vec<String> {
    let lines = captured();
    let mut problems: Vec<String> = lines
        .iter()
        .filter(|line| line.contains(KEY) || line.contains(SYNTHETIC_TOKEN_MARK))
        .map(|line| format!("a log line holds a secret: {line}"))
        .collect();
    if !lines
        .iter()
        .any(|l| l.contains("redeemKey: store=steam outcome="))
    {
        problems.push("the log capture saw no redeem outcome line".to_string());
    }
    problems
}

/// The recorded CM calls, as the Rust sees them. One recording is translated:
/// `redeem--rejection-with-purchase-result` is a TypeScript `Error` carrying `purchaseResultDetails` as a property
/// (the oracle sets 53, which the recorded answer `rate-limited` confirms), a shape the golden stores only as the
/// message. The Rust has no exceptions: the same verdict is the non-OK reply the CM sends, so the scripted CM
/// answers that.
fn script_of(case: &Case) -> Vec<Value> {
    let mut calls = case.rust_calls();
    if case.id == "redeem--rejection-with-purchase-result" {
        for call in calls.iter_mut() {
            if call["channel"] == "steamcm_redeem_key" && call.get("reject").is_some() {
                call.as_object_mut()
                    .expect("a call is an object")
                    .remove("reject");
                call["reply"] = json!({
                    "ok": true,
                    "result": { "eresult": 2, "purchaseResultDetails": 53, "packageList": {} }
                });
            }
        }
    }
    calls
}

/// The `steamcm_redeem_key` calls a recording holds.
fn redeem_calls(case: &Case) -> usize {
    case.rust_calls()
        .iter()
        .filter(|call| call["channel"] == "steamcm_redeem_key")
        .count()
}

/// The sidecar's `IPC_INVALID_ARGS` text for a refusal, the form the oracle recorded.
fn rejection_text(rejection: &gamelib_steamsvc::redeem::PayloadRejection) -> String {
    format!(
        "[sidecarRpc] IPC_INVALID_ARGS kind=invoke channel=redeemSteamKey paths={} codes={}",
        rejection.paths().join(","),
        rejection.codes().join(",")
    )
}

async fn replay(case: &Case) -> Vec<String> {
    let id = case.id.as_str();
    let start = tokio::time::Instant::now();
    let mut problems = Vec::new();

    let cm = Arc::new(ScriptedCm::new(script_of(case)));
    let source = Arc::new(ScriptedTokenSource::for_case(case, start));
    let token = Arc::new(CachedToken::new(
        source.clone(),
        Arc::new(PausedClock { start }),
    ));
    let config = Arc::new(RecordingConfig::seeded(case.seed_config()));
    let policy = SessionPolicy::new(
        cm.clone(),
        config.clone(),
        token,
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    );

    let steps = case.steps();
    for (index, step) in steps.iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        match step.op() {
            "redeemSteamKey" => {
                // A validated call: the schema admits it, then the handler runs.
                if step.result()["validated"] != json!(true) {
                    problems.push(format!("{at}: the recording does not say validated"));
                }
                match RedeemPayload::validate(step.input()) {
                    Ok(payload) => {
                        let debug = format!("{payload:?}");
                        if debug.contains(KEY) {
                            problems
                                .push(format!("{at}: the payload's Debug output holds the key"));
                        }
                        let reply = redeem(&policy, &*cm, payload).await;
                        check_answer(&at, &reply, step.result(), &mut problems);
                    }
                    Err(rejection) => problems.push(format!(
                        "{at}: the schema refused a payload the recording admitted: {}",
                        rejection_text(&rejection)
                    )),
                }
            }
            "validateInbound" => {
                // The schema's verdict, before any handler or acquire.
                let verdict = &step.result()["verdict"];
                match RedeemPayload::validate(step.input()) {
                    Ok(_) => {
                        if verdict["ok"] != json!(true) {
                            problems.push(format!(
                                "{at}: the schema admitted what the recording refused"
                            ));
                        }
                    }
                    Err(rejection) => {
                        if verdict["ok"] != json!(false)
                            || verdict["rejection"] != json!(rejection_text(&rejection))
                        {
                            problems.push(format!(
                                "{at}: the refusal was `{}`, the recording says {verdict}",
                                rejection_text(&rejection)
                            ));
                        }
                        let debug = format!("{rejection:?}");
                        if debug.contains(KEY) {
                            problems
                                .push(format!("{at}: the refusal's Debug output holds the key"));
                        }
                    }
                }
            }
            HANDLER_ONLY => {
                // A documented delta (quick 261203-nwy): the one check, `validate`, refuses the payload with the
                // refusal this case's own schema step recorded for the same input.
                if !DELTAS.contains(&id) {
                    problems.push(format!(
                        "{at}: a handler-only step in a case outside the delta table"
                    ));
                } else {
                    match (
                        RedeemPayload::validate(step.input()),
                        recorded_refusal_for(&steps[..index], step.input()),
                    ) {
                        (_, None) => problems.push(format!(
                            "{at}: no earlier validateInbound step refused the same input"
                        )),
                        (Ok(_), Some(want)) => problems.push(format!(
                            "{at}: validate admitted the payload, the recording refused it with `{want}`"
                        )),
                        (Err(rejection), Some(want)) => {
                            if rejection_text(&rejection) != want {
                                problems.push(format!(
                                    "{at}: the refusal was `{}`, the recording says `{want}`",
                                    rejection_text(&rejection)
                                ));
                            }
                        }
                    }
                }
            }
            other => problems.push(format!("{at}: an op the replay does not drive: {other}")),
        }
        let document = config.document();
        if document.as_ref() != step.config() {
            problems.push(format!(
                "{at}: the config document was {document:?}, the recording says {:?}",
                step.config()
            ));
        }
    }
    // T-90-35: an ambiguous redeem is verified, never resent. The recording holds exactly one
    // `steamcm_redeem_key`, and `finish` below fails on any call the recording does not hold, so the Rust made
    // exactly that one.
    if id.starts_with("redeem--ambiguous-") && redeem_calls(case) != 1 {
        problems.push(format!(
            "{id}: the recording holds {} steamcm_redeem_key calls, the never-resend rule needs one",
            redeem_calls(case)
        ));
    }
    if let Err(left) = cm.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    if let Err(left) = source.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    problems
}

/// Compares the answer the renderer would receive with the recorded one, and keeps the key out of its `Debug`.
fn check_answer(at: &str, reply: &RedeemReply, recorded: &Value, problems: &mut Vec<String>) {
    let want = &recorded["answer"];
    if &reply.to_wire() != want {
        problems.push(format!(
            "{at}: the answer was {}, the recording says {want}",
            reply.to_wire()
        ));
    }
    let debug = format!("{reply:?}");
    if debug.contains(KEY) || debug.contains(SYNTHETIC_TOKEN_MARK) {
        problems.push(format!("{at}: the reply's Debug output holds a secret"));
    }
}

#[tokio::test(start_paused = true)]
async fn redeem_classifies_and_answers_what_the_typescript_did() {
    // Installed before the first case so every line of every replay is captured.
    captured();
    let (cases, manifest) = load_family("redeem").expect("golden/redeem loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "redeem");
        if PENDING.contains(&case.id.as_str()) {
            continue;
        }
        problems.extend(replay(case).await);
        compared += 1;
    }
    problems.extend(log_problems());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        compared + PENDING.len(),
        manifest.count,
        "every manifest case ran or is pending"
    );
    report(&format!(
        "golden redeem: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(GOLDEN_ROOT)
            .join("redeem")
            .join("deltas.json"),
    )
    .expect("redeem/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = DELTAS.to_vec();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");

    let (cases, _) = load_family("redeem").expect("golden/redeem loads");
    let mut holding: Vec<&str> = cases
        .iter()
        .filter(|case| case.steps().iter().any(|step| step.op() == HANDLER_ONLY))
        .map(|case| case.id.as_str())
        .collect();
    holding.sort_unstable();
    assert_eq!(
        holding, wanted,
        "the cases holding a handler-only step are the delta table"
    );

    for id in DELTAS {
        let why = deltas[*id].as_str().unwrap_or_default();
        assert!(why.len() > 150, "{id}: the reason is too short");
        assert!(
            why.contains(DELTA_QUICK),
            "{id}: the reason names no quick {DELTA_QUICK}"
        );
        assert!(
            !why.contains("/Users/"),
            "{id}: the reason holds a home path"
        );

        // Not vacuous: the recorded handler answer differs from what the replay expects (a refusal, no answer),
        // and the expectation has a recorded source.
        let case = cases.iter().find(|c| c.id == *id).expect("the case exists");
        let steps = case.steps();
        let (index, step) = steps
            .iter()
            .enumerate()
            .find(|(_, step)| step.op() == HANDLER_ONLY)
            .expect("a handler-only step");
        assert_eq!(
            step.result()["answer"]["outcome"],
            "error",
            "{id}: the recorded handler answer is an error answer"
        );
        assert!(
            recorded_refusal_for(&steps[..index], step.input()).is_some(),
            "{id}: an earlier validateInbound step with an equal input recorded ok: false"
        );
    }
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("redeem").expect("golden/redeem loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}

// ---------------------------------------------------------------------------------------------
// What the goldens cannot reach
// ---------------------------------------------------------------------------------------------

/// T-90-36: whatever text a port error carries, no log line holds it (the module prints a kind word only), and
/// the answer is `redeem-failed`, not an invalid key (WR-01).
#[tokio::test(start_paused = true)]
async fn a_transport_error_text_is_never_logged() {
    captured();
    let (cases, _) = load_family("redeem").expect("golden/redeem loads");
    let case = cases
        .iter()
        .find(|c| c.id == "redeem--rejection-without-purchase-result")
        .expect("the case exists");
    let mut calls = case.rust_calls();
    for call in calls.iter_mut() {
        if call["channel"] == "steamcm_redeem_key" {
            call["reject"] = json!(format!("boom LEAKMARK-4471 {KEY}"));
        }
    }
    let start = tokio::time::Instant::now();
    let cm = Arc::new(ScriptedCm::new(calls));
    let source = Arc::new(ScriptedTokenSource::for_case(case, start));
    let policy = SessionPolicy::new(
        cm.clone(),
        Arc::new(RecordingConfig::seeded(case.seed_config())),
        Arc::new(CachedToken::new(source, Arc::new(PausedClock { start }))),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    );
    let payload =
        RedeemPayload::validate(case.steps()[0].input()).expect("the schema admits the payload");
    let reply = redeem(&policy, &*cm, payload).await;
    assert_eq!(
        reply.to_wire(),
        json!({ "store": "steam", "outcome": "error", "message": "redeem-failed" })
    );
    cm.finish().expect("the scripted calls were made");
    for line in captured() {
        assert!(
            !line.contains("LEAKMARK-4471"),
            "a log line echoes the error: {line}"
        );
        assert!(!line.contains(KEY), "a log line holds the key: {line}");
    }
}

/// The session recordings a refused `redeem` lease is driven from (quick 261203-nwy), each with the word its
/// remedy gives: signing in for a missing or refused credential, retrying for a failed read or a client that is
/// not ready. Each recording's step 0 is one `acquireAuthenticated` (`reason: user-install`) refused with the
/// refusal word in `result.reason`; the replay sends that word through the map, never a word written here alone.
const REFUSED_LEASES: &[&str] = &[
    "session--token-absent-sets-credentials-missing",
    "session--logon-rejected-credential",
    "session--token-unreadable-timeout",
    "session--acquire-rejects-client-not-ready",
];

/// The answer's `message` for a recorded refusal word (D-01 of quick 261203-nwy).
fn message_for_recorded_refusal(word: &str) -> &'static str {
    match word {
        "token-absent" | "logon-rejected" => "sign-in-expired",
        "token-unreadable" | "client-not-ready" => "session-unavailable",
        other => panic!("no recording of this test refuses with {other}"),
    }
}

/// Quick 261203-nwy: a refused `redeem` lease answers the word of its remedy, not `not-connected` for every
/// refusal. Each case is the session recording's step 0 alone (its seed, keyring and CM calls), driven through a
/// real [`SessionPolicy`] by `redeem`: the acquire's `reason` is the only difference, and the scripted CM rewrites
/// it back to the recorded `user-install` before comparing. No redeem reaches the CM, and no log line holds the
/// key or the token.
#[tokio::test(start_paused = true)]
async fn a_refused_lease_answers_the_cause_and_never_the_key() {
    captured();
    let (cases, _) = load_family("session").expect("golden/session loads");
    let mut problems = Vec::new();
    for id in REFUSED_LEASES {
        let case = cases
            .iter()
            .find(|c| c.id == *id)
            .unwrap_or_else(|| panic!("golden/session has no case {id}"));
        let steps = case.steps();
        let step = &steps[0];
        assert_eq!(step.op(), "acquireAuthenticated", "{id}: step 0");
        assert_eq!(step.input()["reason"], "user-install", "{id}: step 0 input");
        assert_eq!(step.result()["ok"], false, "{id}: step 0 was refused");
        let word = step.result()["reason"]
            .as_str()
            .unwrap_or_else(|| panic!("{id}: step 0 names no refusal"));

        let start = tokio::time::Instant::now();
        let cm = Arc::new(ScriptedCm::new(step.rust_main()).with_arg_map(|mut arg| {
            if arg.get("refreshToken").is_some() && arg["reason"] == "redeem" {
                arg["reason"] = json!("user-install");
            }
            arg
        }));
        let source = Arc::new(ScriptedTokenSource::new(step.keyring(), start));
        let policy = SessionPolicy::new(
            cm.clone(),
            Arc::new(RecordingConfig::seeded(case.seed_config())),
            Arc::new(CachedToken::new(
                source.clone(),
                Arc::new(PausedClock { start }),
            )),
            Arc::new(AuthTriggerState::new()),
            Arc::new(RecordingSink::new()),
        );
        let reply = redeem(&policy, &*cm, RedeemPayload::new(KEY.to_string())).await;
        let want = json!({
            "store": "steam",
            "outcome": "error",
            "message": message_for_recorded_refusal(word)
        });
        if reply.to_wire() != want {
            problems.push(format!(
                "{id} ({word}): the answer was {}, expected {want}",
                reply.to_wire()
            ));
        }
        if let Err(left) = cm.finish() {
            problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
        }
        if let Err(left) = source.finish() {
            problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
        }
        let refused_line = format!("session refused ({word})");
        if !captured().iter().any(|line| line.contains(&refused_line)) {
            problems.push(format!("{id}: no log line names `{refused_line}`"));
        }
    }
    for line in captured() {
        if line.contains(KEY) || line.contains(SYNTHETIC_TOKEN_MARK) {
            problems.push(format!("a log line holds a secret: {line}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every purchase result outside the four named buckets is `invalid`; the three named ones are not.
#[test]
fn every_purchase_result_has_the_bucket_the_typescript_gave_it() {
    use gamelib_steamsvc::redeem::{classify_purchase_result, EPurchaseResult, RedeemOutcome};
    use std::collections::BTreeMap;
    let bucket = |details: i64| classify_purchase_result(details, BTreeMap::new()).outcome;
    assert_eq!(bucket(EPurchaseResult::OK), RedeemOutcome::Success);
    assert_eq!(
        bucket(EPurchaseResult::ALREADY_OWNED),
        RedeemOutcome::AlreadyOwned
    );
    assert_eq!(
        bucket(EPurchaseResult::ON_COOLDOWN),
        RedeemOutcome::RateLimited
    );
    for invalid in [
        EPurchaseResult::UNKNOWN,
        EPurchaseResult::REGION_LOCKED_KEY,
        EPurchaseResult::INVALID_KEY,
        EPurchaseResult::DUPLICATED_KEY,
        EPurchaseResult::BASE_GAME_REQUIRED,
        2,
        84,
        i64::MAX,
    ] {
        assert_eq!(bucket(invalid), RedeemOutcome::Invalid, "{invalid}");
    }
}

/// The schema refuses what the recorded oracle refused, by path and code, without echoing a value, and admits a
/// well-formed payload.
#[test]
fn the_schema_names_paths_and_codes_and_no_value() {
    let refused = |value: Value| RedeemPayload::validate(&value).expect_err("refused");
    let both = refused(json!({ "store": "gog", "key": 7 }));
    assert_eq!(both.paths(), ["0.store", "0.key"]);
    assert_eq!(both.codes(), ["invalid_value", "invalid_type"]);
    assert_eq!(refused(json!({ "key": KEY })).paths(), ["0.store"]);
    assert_eq!(
        refused(json!({ "store": "steam" })).codes(),
        ["invalid_type"]
    );
    assert_eq!(refused(json!([KEY])).paths(), ["0"]);
    assert_eq!(
        refused(json!({ "store": "steam", "key": "a".repeat(64) + "b" })).codes(),
        ["too_big"]
    );
    assert!(RedeemPayload::validate(&json!({ "store": "steam", "key": "a".repeat(64) })).is_ok());
    assert!(format!(
        "{:?}",
        refused(json!({ "store": "steam", "key": "", "x": KEY }))
    )
    .find("AAAAA")
    .is_none());
}
