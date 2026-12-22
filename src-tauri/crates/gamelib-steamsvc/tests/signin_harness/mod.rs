//! The pieces the three sign-in replays share (`golden_signin_qr`, `golden_signin_credentials`,
//! `golden_signout`): the ports that keep ONE merged call order the way the TypeScript oracle did, the sign-in
//! probe owner's half, and the step comparison.
//!
//! The oracle records, per step, `result.order`: every Rust channel, keyring call, config write and outcome call
//! in one list. The ports here append to the same kind of list as the Rust calls them, so "the token is written
//! BEFORE the persona logon" is compared as a recorded order and not assumed. Four entries of that list are
//! markers of the TypeScript's own internals with no port behind them in Rust (`resetSignInState`,
//! `resetSteamAuthTrigger`, `generationBump`, `leasesDropped`) and are dropped from the recorded side; the
//! sign-out test asserts the ones that matter by effect instead.
//!
//! Two things the TypeScript harness did not wire are answered here, not by the recording: the sign-in
//! oracles' `SteamUser` had no anonymous client (so `steamcm_anon_close` is not in their lists), and the sign-out
//! oracle's sign-in state had no flow-cancel hook (so `steamcm_signin_cancel` is not in its list). The Rust
//! sign-out issues both in production; a [`HarnessCm`] swallows the channel the recording lacks and keeps a count.
//!
//! Every CM answer is delivered one scheduler turn after the call is recorded (a real CM call is
//! asynchronous), which is what lets two overlapping polls both read a status before either acts on it.
#![allow(dead_code)]

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_steamcm::session::RestoreTrigger;
use gamelib_steamsvc::ports::{
    Clock, CmPort, ConfigPort, Outcome, PortFuture, SignInChange, SignInSink, TokenFailure,
    TokenNotice, TokenSource,
};
use gamelib_steamsvc::session::SessionPolicy;
use gamelib_steamsvc::signin::{SignIn, SignInView};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::common::{
    load_family, outcome_to_change, Case, RecordingConfig, ScriptedCm, ScriptedTokenSource, Step,
    BASE_MS, GOLDEN_ROOT,
};

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Entries of the recorded order that have no Rust port behind them.
pub const TS_MARKERS: &[&str] = &[
    "resetSignInState",
    "resetSteamAuthTrigger",
    "generationBump",
    "leasesDropped",
];

/// Lets every spawned task and every parked call run to its next real wait (a gate, a timer).
pub async fn settle() {
    for _ in 0..200 {
        tokio::task::yield_now().await;
    }
}

pub struct PausedClock {
    pub start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

/// The merged order of calls one step made.
#[derive(Default)]
pub struct OrderLog {
    entries: Mutex<Vec<String>>,
}

impl OrderLog {
    pub fn push(&self, entry: impl Into<String>) {
        locked(&self.entries).push(entry.into());
    }
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *locked(&self.entries))
    }
}

// ---------------------------------------------------------------------------------------------
// Ports
// ---------------------------------------------------------------------------------------------

/// The scripted CM, with calls logged in order, answers delivered a turn late, and the channels the recording
/// lacks swallowed.
pub struct HarnessCm {
    inner: Arc<ScriptedCm>,
    order: Arc<OrderLog>,
    swallow: &'static [&'static str],
    swallowed: Mutex<Vec<String>>,
}

type CmReply<'a> = PortFuture<'a, Result<Value, String>>;

impl HarnessCm {
    pub fn new(
        inner: Arc<ScriptedCm>,
        order: Arc<OrderLog>,
        swallow: &'static [&'static str],
    ) -> HarnessCm {
        HarnessCm {
            inner,
            order,
            swallow,
            swallowed: Mutex::new(Vec::new()),
        }
    }

    /// The swallowed channels, in the order they were called.
    pub fn swallowed(&self) -> Vec<String> {
        locked(&self.swallowed).clone()
    }

    fn wrap<'a, F>(&'a self, channel: &'static str, call: F) -> CmReply<'a>
    where
        F: FnOnce(&'a ScriptedCm) -> CmReply<'a> + Send + 'a,
    {
        Box::pin(async move {
            if self.swallow.contains(&channel) {
                locked(&self.swallowed).push(channel.to_string());
                return Ok(json!({ "ok": true }));
            }
            self.order.push(channel);
            let reply = call(&self.inner).await;
            tokio::task::yield_now().await;
            reply
        })
    }
}

impl CmPort for HarnessCm {
    fn configure(&self, app_folder: String) -> CmReply<'_> {
        self.wrap("steamcm_configure", move |cm| cm.configure(app_folder))
    }
    fn session_acquire(&self, refresh_token: String, reason: String, logon_id: u32) -> CmReply<'_> {
        self.wrap("steamcm_session_acquire", move |cm| {
            cm.session_acquire(refresh_token, reason, logon_id)
        })
    }
    fn session_acquire_open(&self, reason: String) -> CmReply<'_> {
        self.wrap("steamcm_session_acquire_open", move |cm| {
            cm.session_acquire_open(reason)
        })
    }
    fn session_release(&self, lease_id: u32) -> CmReply<'_> {
        self.wrap("steamcm_session_release", move |cm| {
            cm.session_release(lease_id)
        })
    }
    fn session_ensure_connected(&self) -> CmReply<'_> {
        self.wrap("steamcm_session_ensure_connected", move |cm| {
            cm.session_ensure_connected()
        })
    }
    fn session_logout(&self) -> CmReply<'_> {
        self.wrap("steamcm_session_logout", move |cm| cm.session_logout())
    }
    fn session_status(&self) -> CmReply<'_> {
        self.wrap("steamcm_session_status", move |cm| cm.session_status())
    }
    fn licenses(&self, lease_id: u32) -> CmReply<'_> {
        self.wrap("steamcm_licenses", move |cm| cm.licenses(lease_id))
    }
    fn personas(&self, lease_id: u32, steam_ids: Vec<u64>) -> CmReply<'_> {
        self.wrap("steamcm_personas", move |cm| {
            cm.personas(lease_id, steam_ids)
        })
    }
    fn redeem_key(&self, lease_id: u32, key: String) -> CmReply<'_> {
        self.wrap("steamcm_redeem_key", move |cm| cm.redeem_key(lease_id, key))
    }
    fn anon_close(&self, reason: String) -> CmReply<'_> {
        self.wrap("steamcm_anon_close", move |cm| cm.anon_close(reason))
    }
    fn signin_qr_start(&self) -> CmReply<'_> {
        self.wrap("steamcm_signin_qr_start", move |cm| cm.signin_qr_start())
    }
    fn signin_credentials_start(&self, account_name: String, password: String) -> CmReply<'_> {
        self.wrap("steamcm_signin_credentials_start", move |cm| {
            cm.signin_credentials_start(account_name, password)
        })
    }
    fn signin_guard_submit(&self, flow_id: String, code: String) -> CmReply<'_> {
        self.wrap("steamcm_signin_guard_submit", move |cm| {
            cm.signin_guard_submit(flow_id, code)
        })
    }
    fn signin_status(&self, flow_id: String) -> CmReply<'_> {
        self.wrap("steamcm_signin_status", move |cm| cm.signin_status(flow_id))
    }
    fn signin_cancel(&self, flow_id: String) -> CmReply<'_> {
        self.wrap("steamcm_signin_cancel", move |cm| cm.signin_cancel(flow_id))
    }
    fn wrap_restore_if_owed(&self, trigger: RestoreTrigger) -> CmReply<'_> {
        self.wrap("steamcm_wrap_restore_if_owed", move |cm| {
            cm.wrap_restore_if_owed(trigger)
        })
    }
    fn refresh(&self, args: Value) -> CmReply<'_> {
        self.wrap("steamcm_refresh", move |cm| cm.refresh(args))
    }
    fn shutdown_all(&self, bound: Duration) -> CmReply<'_> {
        self.wrap("steamcm_session_shutdown", move |cm| cm.shutdown_all(bound))
    }
}

/// The scripted keyring, logging each call under the TypeScript's channel name, and able to hold the next
/// write's answer (a token write in flight while a sign-out or a newer attempt lands).
pub struct OrderedToken {
    inner: Arc<ScriptedTokenSource>,
    order: Arc<OrderLog>,
    hold_write: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

impl OrderedToken {
    pub fn new(inner: Arc<ScriptedTokenSource>, order: Arc<OrderLog>) -> OrderedToken {
        OrderedToken {
            inner,
            order,
            hold_write: Mutex::new(None),
        }
    }

    /// Holds the next write's answer until the returned notify fires. The call itself is checked and recorded
    /// when it is made.
    pub fn hold_write(&self) -> Arc<tokio::sync::Notify> {
        let notify = Arc::new(tokio::sync::Notify::new());
        *locked(&self.hold_write) = Some(Arc::clone(&notify));
        notify
    }
}

impl TokenSource for OrderedToken {
    fn read(&self, trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.order.push("keyring_get");
            self.inner.read(trigger).await
        })
    }
    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            self.order.push("keyring_set");
            let held = locked(&self.hold_write).take();
            let result = self.inner.write(token).await;
            if let Some(notify) = held {
                notify.notified().await;
            }
            result
        })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            self.order.push("keyring_delete");
            self.inner.clear().await
        })
    }
}

/// The real `steam_store/config` row, logging every write under the TypeScript's names.
pub struct OrderedConfig {
    pub inner: Arc<RecordingConfig>,
    order: Arc<OrderLog>,
}

impl ConfigPort for OrderedConfig {
    fn get(&self, key: &str) -> Option<Json> {
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: Json) -> Result<(), String> {
        self.order.push(format!("config.set:{key}"));
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        self.order.push(format!("config.delete:{key}"));
        self.inner.delete(key)
    }
}

/// The sign-in probe owner, as the TypeScript's `signIn.outcomes` and `applySignInVerdict` are: it logs
/// `noteSignInSucceeded` and `noteSignedOut`, applies a verdict to the config document (`expired` latches
/// `credentialsMissing`, `healthy` clears it) and keeps the changes the TypeScript's outcomes recorded: the two
/// notes, and a verdict only when it moved the flag (`record` is called only then).
pub struct OwnerSink {
    config: Arc<OrderedConfig>,
    order: Arc<OrderLog>,
    effective: Mutex<Vec<SignInChange>>,
    all: Mutex<Vec<SignInChange>>,
    /// The token-store notices, in their own list: they are in neither `order` nor the changes, so no recorded
    /// order and no recorded outcome moves (quick 261203-a4l).
    notices: Mutex<Vec<TokenNotice>>,
}

impl OwnerSink {
    /// Every token-store notice the services sent, in order.
    pub fn notices(&self) -> Vec<TokenNotice> {
        locked(&self.notices).clone()
    }
    /// The changes the recording's `outcomes` stand for.
    pub fn effective(&self) -> Vec<SignInChange> {
        locked(&self.effective).clone()
    }
    /// Every change, including a verdict that moved nothing.
    pub fn all(&self) -> Vec<SignInChange> {
        locked(&self.all).clone()
    }
}

impl SignInSink for OwnerSink {
    fn changed(&self, change: SignInChange) {
        locked(&self.all).push(change);
        match change {
            SignInChange::SignedIn => {
                self.order.push("noteSignInSucceeded");
                locked(&self.effective).push(change);
            }
            SignInChange::SignedOut => {
                self.order.push("noteSignedOut");
                locked(&self.effective).push(change);
            }
            SignInChange::Verdict(outcome) => {
                let latched = self.config.get("credentialsMissing").is_some();
                let moved = match (outcome, latched) {
                    (Outcome::Unknown, _) => false,
                    (Outcome::Expired, true) | (Outcome::Healthy, false) => false,
                    (Outcome::Expired, false) => {
                        let _ = self.config.set("credentialsMissing", Json::Bool(true));
                        true
                    }
                    (Outcome::Healthy, true) => {
                        let _ = self.config.delete("credentialsMissing");
                        true
                    }
                };
                if moved {
                    locked(&self.effective).push(change);
                }
            }
        }
    }

    fn token_notice(&self, notice: TokenNotice) {
        locked(&self.notices).push(notice);
    }
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

pub struct Harness {
    pub cm: Arc<ScriptedCm>,
    pub hcm: Arc<HarnessCm>,
    pub source: Arc<ScriptedTokenSource>,
    pub tokens: Arc<OrderedToken>,
    pub config: Arc<OrderedConfig>,
    pub sink: Arc<OwnerSink>,
    pub trigger: Arc<AuthTriggerState>,
    pub cached: Arc<CachedToken>,
    pub policy: Arc<SessionPolicy>,
    pub signin: Arc<SignIn>,
    pub order: Arc<OrderLog>,
    pub start: tokio::time::Instant,
}

impl Harness {
    /// A rig over every call `case` records. `swallow` are the channels the Rust makes that the recording lacks.
    pub fn new(case: &Case, swallow: &'static [&'static str]) -> Harness {
        Harness::with_entries(case, swallow, case.rust_calls())
    }

    /// [`Harness::new`] over `entries` instead of the case's own recorded CM calls (see [`answer_held_call`]).
    pub fn with_entries(
        case: &Case,
        swallow: &'static [&'static str],
        entries: Vec<Value>,
    ) -> Harness {
        let start = tokio::time::Instant::now();
        let order = Arc::new(OrderLog::default());
        let cm = Arc::new(ScriptedCm::new(entries));
        let hcm = Arc::new(HarnessCm::new(cm.clone(), order.clone(), swallow));
        let source = Arc::new(ScriptedTokenSource::for_case(case, start));
        let tokens = Arc::new(OrderedToken::new(source.clone(), order.clone()));
        let cached = Arc::new(CachedToken::new(
            tokens.clone(),
            Arc::new(PausedClock { start }),
        ));
        let raw = Arc::new(RecordingConfig::seeded(case.seed_config()));
        let config = Arc::new(OrderedConfig {
            inner: raw,
            order: order.clone(),
        });
        let sink = Arc::new(OwnerSink {
            config: config.clone(),
            order: order.clone(),
            effective: Mutex::new(Vec::new()),
            all: Mutex::new(Vec::new()),
            notices: Mutex::new(Vec::new()),
        });
        let trigger = Arc::new(AuthTriggerState::new());
        let policy = Arc::new(SessionPolicy::new(
            hcm.clone(),
            config.clone(),
            cached.clone(),
            trigger.clone(),
            sink.clone(),
        ));
        let signin = SignIn::new(
            policy.clone(),
            cached.clone(),
            trigger.clone(),
            config.clone(),
            sink.clone(),
            hcm.clone(),
        );
        Harness {
            cm,
            hcm,
            source,
            tokens,
            config,
            sink,
            trigger,
            cached,
            policy,
            signin,
            order,
            start,
        }
    }

    /// The elapsed paused time, as a recorded `atMs`.
    pub fn at_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// The end of a case: every recorded CM and keyring call was made, in order, and nothing else was.
    pub fn finish(&self, id: &str, problems: &mut Vec<String>) {
        if let Err(left) = self.cm.finish() {
            problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
        }
        if let Err(left) = self.source.finish() {
            problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
        }
    }
}

/// The token-store notices a case's recording stands for, derived from its keyring entries: a rejected `delete` is
/// one `NotRemoved`, a rejected `set` is one `NotSaved`, and a case with neither has none (quick 261203-a4l). The
/// three golden replays assert the sink heard exactly these at the end of each case.
pub fn expected_notices(case: &Case) -> Vec<TokenNotice> {
    case.keyring_calls()
        .iter()
        .filter(|entry| entry.get("reject").is_some())
        .filter_map(|entry| match entry["op"].as_str() {
            Some("delete") => Some(TokenNotice::NotRemoved),
            Some("set") => Some(TokenNotice::NotSaved),
            _ => None,
        })
        .collect()
}

/// Appends a problem when the notices the sink heard are not the ones the recording's keyring entries say.
pub fn check_notices(h: &Harness, case: &Case, problems: &mut Vec<String>) {
    let want = expected_notices(case);
    let got = h.sink.notices();
    if got != want {
        problems.push(format!(
            "{}: the token notices were {got:?}, the recording's keyring entries say {want:?}",
            case.id
        ));
    }
}

/// The oracle held some calls in flight with a promise it opened by hand, and the recording keeps a held call's
/// reply as `null`: the answer the case opened it with is in the oracle's source, not in the golden. This puts
/// that answer on the first call of `channel` the recording holds with a `null` reply.
pub fn answer_held_call(entries: &mut [Value], channel: &str, reply: Value) {
    let held = entries.iter_mut().find(|entry| {
        entry["channel"].as_str() == Some(channel)
            && entry.get("reject").is_none()
            && entry.get("reply").is_none_or(Value::is_null)
    });
    match held {
        Some(entry) => entry["reply"] = reply,
        None => panic!("no held `{channel}` call in the recording"),
    }
}

// ---------------------------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------------------------

/// The TypeScript config store writes its file (holding only the `__internal__` marker) even for a delete of a key
/// that was never there; the Rust store writes nothing. A file with only the marker reads exactly as an absent one,
/// so the two compare equal.
pub fn normalise_document(document: Option<&Value>) -> Option<Value> {
    let only_marker = |value: &Value| {
        value
            .as_object()
            .is_some_and(|o| o.keys().all(|k| k == "__internal__"))
    };
    document.filter(|value| !only_marker(value)).cloned()
}

/// The state a sign-in step records. A QR case also records `lastChallengeUrl` and `qrLastLogged`.
pub fn state_json(view: &SignInView, qr_family: bool) -> Value {
    let session = view.session.as_ref().map(|slot| {
        let mut out = json!({
            "flowId": slot.flow_id,
            "readFailures": slot.read_failures,
            "finalising": slot.finalising,
        });
        if qr_family {
            out["lastChallengeUrl"] = json!(slot.last_challenge_url);
        }
        out
    });
    let mut out = json!({
        "session": session,
        "qr": view.qr.to_wire(),
        "cred": view.cred.to_wire(),
        "signOutCount": view.sign_out_count,
    });
    if qr_family {
        out["qrLastLogged"] = json!(view.qr_last_logged.map(|s| s.as_str()));
    }
    out
}

/// The recorded order without the TypeScript's own markers.
pub fn expected_order(step: &Step) -> Vec<String> {
    step.result()["order"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter(|entry| !TS_MARKERS.contains(entry))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The sign-in changes a step's recorded outcomes stand for.
pub fn expected_changes(step: &Step) -> Vec<SignInChange> {
    step.outcomes()
        .iter()
        .filter_map(outcome_to_change)
        .collect()
}

/// Compares one finished sign-in step against its recording: the reply, the merged call order, the sign-in
/// state, the config document, the sign-in changes and the time. Returns the Rust order the step made.
pub fn compare_step(
    h: &Harness,
    at: &str,
    step: &Step,
    reply: &Value,
    changes_before: usize,
    qr_family: bool,
    problems: &mut Vec<String>,
) -> Vec<String> {
    let want_reply = &step.result()["reply"];
    if reply != want_reply {
        problems.push(format!(
            "{at}: the reply was {reply}, the recording says {want_reply}"
        ));
    }
    let order = h.order.take();
    let want_order = expected_order(step);
    if order != want_order {
        problems.push(format!(
            "{at}: the call order was {order:?}, the recording says {want_order:?}"
        ));
    }
    let state = state_json(&h.signin.view(), qr_family);
    let want_state = &step.result()["state"];
    if &state != want_state {
        problems.push(format!(
            "{at}: the sign-in state was {state}, the recording says {want_state}"
        ));
    }
    let document = h.config.inner.document();
    if normalise_document(document.as_ref()) != normalise_document(step.config()) {
        problems.push(format!(
            "{at}: the config document was {document:?}, the recording says {:?}",
            step.config()
        ));
    }
    let got = h.sink.effective()[changes_before..].to_vec();
    let want = expected_changes(step);
    if got != want {
        problems.push(format!(
            "{at}: the sign-in changes were {got:?}, the recording says {want:?}"
        ));
    }
    if h.at_ms() != step.at_ms() {
        problems.push(format!(
            "{at}: the step ended at {} ms, the recording says {} ms",
            h.at_ms(),
            step.at_ms()
        ));
    }
    order
}

// ---------------------------------------------------------------------------------------------
// Documented deltas from the recordings
// ---------------------------------------------------------------------------------------------

/// A case replayed against documented differences from the recording (`<family>/deltas.json`).
pub struct Delta {
    pub id: &'static str,
    /// The quick tasks whose reason in `deltas.json` names a difference of this case; the reason names each.
    pub quicks: &'static [&'static str],
    /// The steps the replay expects differently from the recording, and no others.
    pub steps: &'static [usize],
}

/// The check every replay makes of its delta table: `deltas.json` names exactly the table's cases, each reason is
/// written and names each of its quick tasks, and the case `derive` makes of a recorded one differs from it in the
/// named steps only (not vacuous, and nothing hidden). `derive` gets the case and the family's cases.
pub fn check_documented_deltas(
    family: &str,
    deltas: &[Delta],
    derive: impl Fn(&Case, &[Case]) -> Case,
) {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(GOLDEN_ROOT)
            .join(family)
            .join("deltas.json"),
    )
    .unwrap_or_else(|e| panic!("{family}/deltas.json exists: {e}"));
    let file: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = deltas.iter().map(|delta| delta.id).collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    for delta in deltas {
        let why = file[delta.id].as_str().unwrap_or_default();
        assert!(!why.trim().is_empty(), "{}: the reason is empty", delta.id);
        for quick in delta.quicks {
            assert!(
                why.contains(quick),
                "{}: the reason names no quick {quick}",
                delta.id
            );
        }
    }

    let (cases, _) = load_family(family).unwrap_or_else(|e| panic!("golden/{family} loads: {e}"));
    for case in &cases {
        let derived = derive(case, &cases);
        let differing: Vec<usize> = case
            .steps()
            .iter()
            .zip(derived.steps().iter())
            .enumerate()
            .filter(|(_, (recorded, derived))| recorded.value != derived.value)
            .map(|(index, _)| index)
            .collect();
        let want: &[usize] = deltas
            .iter()
            .find(|delta| delta.id == case.id)
            .map_or(&[], |delta| delta.steps);
        assert_eq!(differing, want, "{}: the steps the replay changes", case.id);
        assert_eq!(case.steps().len(), derived.steps().len(), "{}", case.id);
    }
}

/// Quick 261203-chx: a poll answers `done` only once the sign-in has settled and with the username. The recorded
/// TypeScript answered `done` with no username as soon as the flow was done, before the finalise had succeeded.
/// Derived from the recording and never by hand: in the reply of a poll step (also each of the two replies of
/// the concurrent pair) a `{"status":"done"}` with no username becomes `{"status":"waiting","approved":true}`,
/// and in a step's recorded `qr` and `cred` state a `{"status":"done"}` with no username becomes
/// `{"status":"waiting"}`, because the state moves to `done` only with the username. Nothing else moves; the
/// `qrLastLogged` of a QR step keeps the recorded `done`.
pub fn approved_poll_case(case: &Case) -> Case {
    let bare_done = json!({ "status": "done" });
    let approved = json!({ "status": "waiting", "approved": true });
    let waiting = json!({ "status": "waiting" });
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    for step in steps.iter_mut() {
        let op = step["op"].as_str().unwrap_or_default().to_string();
        let Some(result) = step.get_mut("result") else {
            continue;
        };
        if op.starts_with("pollQRLogin") || op.starts_with("pollCredentialLogin") {
            if let Some(reply) = result.get_mut("reply") {
                match reply {
                    Value::Array(replies) => {
                        for one in replies.iter_mut().filter(|one| **one == bare_done) {
                            *one = approved.clone();
                        }
                    }
                    one if *one == bare_done => *one = approved.clone(),
                    _ => {}
                }
            }
        }
        if let Some(state) = result.get_mut("state") {
            for family in ["qr", "cred"] {
                if state[family] == bare_done {
                    state[family] = waiting.clone();
                }
            }
        }
    }
    Case {
        id: case.id.clone(),
        value,
    }
}

/// Quick 261223-h05 (90 WR-05): the Rust signs out locally before the network logoff. The recorded TypeScript
/// awaited the CM logout and only then removed the token and the session keys, so a quit during the logout left
/// the user signed in. In a `logout` step's recorded order the tail is asserted to be exactly the recorded one
/// and replaced by the Rust one. Nothing before the tail moves.
fn local_first_logout_order(step: &mut Value) {
    const RECORDED: [&str; 6] = [
        "steamcm_session_logout",
        "keyring_delete",
        "config.delete:isLoggedIn",
        "config.delete:userData",
        "config.delete:credentialsMissing",
        "noteSignedOut",
    ];
    const LOCAL_FIRST: [&str; 6] = [
        "config.delete:isLoggedIn",
        "config.delete:userData",
        "config.delete:credentialsMissing",
        "keyring_delete",
        "noteSignedOut",
        "steamcm_session_logout",
    ];
    let order = step["result"]["order"]
        .as_array_mut()
        .expect("a logout step records an order");
    let at = order
        .len()
        .checked_sub(RECORDED.len())
        .expect("the recorded order holds the whole sign-out");
    assert_eq!(
        order[at..],
        RECORDED.map(|entry| json!(entry)),
        "the recorded tail of a logout step"
    );
    order.truncate(at);
    order.extend(LOCAL_FIRST.map(|entry| json!(entry)));
}

/// Quick 261203-chx: after a sign-out both session states are `waiting`, and the TypeScript left the credential
/// state at `error`. Derived from the recording and never by hand, in a sign-in family's case: from a `logout`
/// step on, until a `startCredentialLogin` (which begins a new attempt), a recorded `cred` state
/// `{"status":"error"}` becomes `{"status":"waiting"}`, and so does the reply of a `pollCredentialLogin` that
/// answered that state. A QR start does not touch the credential state, so it does not end the rule. Each
/// `logout` step also gets [`local_first_logout_order`].
pub fn signed_out_credential_case(case: &Case) -> Case {
    let error = json!({ "status": "error" });
    let waiting = json!({ "status": "waiting" });
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    let mut after_logout = false;
    for step in steps.iter_mut() {
        let op = step["op"].as_str().unwrap_or_default().to_string();
        match op.as_str() {
            "logout" => {
                after_logout = true;
                local_first_logout_order(step);
            }
            "startCredentialLogin" => after_logout = false,
            _ => {}
        }
        if !after_logout {
            continue;
        }
        let Some(result) = step.get_mut("result") else {
            continue;
        };
        if let Some(state) = result.get_mut("state") {
            if state["cred"] == error {
                state["cred"] = waiting.clone();
            }
        }
        if op.starts_with("pollCredentialLogin") {
            if let Some(reply) = result.get_mut("reply") {
                if *reply == error {
                    *reply = waiting.clone();
                }
            }
        }
    }
    Case {
        id: case.id.clone(),
        value,
    }
}

/// [`signed_out_credential_case`] for a `signout` case: the credential state a logout leaves is `waiting`, not
/// `error`. In every logout step the recorded `after.signIn.cred` `{"status":"error"}` becomes
/// `{"status":"waiting"}`, and so does the `before.signIn.cred` of a logout that follows another one (the state
/// the first left). Each logout step also gets [`local_first_logout_order`].
pub fn signed_out_case(case: &Case) -> Case {
    let error = json!({ "status": "error" });
    let waiting = json!({ "status": "waiting" });
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    let mut seen_logout = false;
    for step in steps.iter_mut() {
        if step["op"] != "logout" {
            continue;
        }
        local_first_logout_order(step);
        if seen_logout && step["input"]["before"]["signIn"]["cred"] == error {
            step["input"]["before"]["signIn"]["cred"] = waiting.clone();
        }
        if step["result"]["after"]["signIn"]["cred"] == error {
            step["result"]["after"]["signIn"]["cred"] = waiting.clone();
        }
        seen_logout = true;
    }
    Case {
        id: case.id.clone(),
        value,
    }
}

/// The `steamcm_signin_cancel` entry the case `from` records for `flow_id`: the one a failed start's flow gets.
pub fn recorded_cancel(all: &[Case], from: &str, flow_id: &str) -> Value {
    let case = all
        .iter()
        .find(|c| c.id == from)
        .unwrap_or_else(|| panic!("the recording {from} the cancel is borrowed from"));
    let found = case
        .rust_calls()
        .into_iter()
        .find(|entry| {
            entry["channel"] == "steamcm_signin_cancel" && entry["args"][0]["flowId"] == flow_id
        })
        .unwrap_or_else(|| panic!("{from} records no cancel of {flow_id}"));
    assert!(
        found.get("reject").is_none(),
        "{from}: the borrowed cancel is answered"
    );
    found
}

/// Quick 261203-chx: a failed start whose reply names a flow cancels that flow, once, after the start. `step` is
/// the recorded start step. Asserted first: the start's one recorded call answered `flow_id`; then the borrowed
/// cancel is appended to the step's CM calls and its channel to the recorded order.
pub fn cancel_failed_start_flow(step: &mut Value, flow_id: &str, cancel: Value) {
    let calls = step["rust"]
        .as_array_mut()
        .expect("the step records CM calls");
    assert_eq!(calls.len(), 1, "a failed start made one CM call");
    assert_eq!(
        calls[0]["reply"]["flowId"], flow_id,
        "the recorded start reply names the flow"
    );
    assert_eq!(
        cancel["args"][0]["flowId"], flow_id,
        "the borrowed cancel is for the same flow"
    );
    calls.push(cancel);
    step["result"]["order"]
        .as_array_mut()
        .expect("the step records an order")
        .push(json!("steamcm_signin_cancel"));
}

// ---------------------------------------------------------------------------------------------
// Log capture (T-90-31)
// ---------------------------------------------------------------------------------------------

struct Capture;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        locked(&LINES).push(format!("{}", record.args()));
    }
    fn flush(&self) {}
}

/// Installs a logger that keeps every line this process logs. Idempotent.
pub fn capture_logs() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let _ = log::set_logger(&Capture);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

/// Every line captured so far that holds `secret`.
pub fn lines_holding(secret: &str) -> Vec<String> {
    locked(&LINES)
        .iter()
        .filter(|line| line.contains(secret))
        .cloned()
        .collect()
}

/// How many lines are captured.
pub fn captured_count() -> usize {
    locked(&LINES).len()
}
