//! Fakes for the parity harness and the contract tests: `RecordingHost` (the parity stream
//! recorder), `RecordingSink` (the in-process state sink, recording into the same stream),
//! `ScriptedRunner`, `FakeClock`.

use crate::events::StateEvent;
use crate::host::{
    ApplyOutcome, BoxFuture, Clock, Notification, NotifyText, PollHost, PollRun, ProcessRunner,
    RunOutput, StateSink, StreamingChild,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One recorded effect, serialised as `{"frontend":{channel,args}}`, `{"notify":{title,body}}`,
/// or `{"state":{...event}}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamRecord {
    Frontend { channel: String, args: Vec<Value> },
    Notify { title: String, body: String },
    State(StateEvent),
}

type Log = Arc<Mutex<Vec<StreamRecord>>>;

fn push(log: &Log, r: StreamRecord) {
    log.lock().unwrap_or_else(|e| e.into_inner()).push(r);
}

#[derive(Default)]
pub struct RecordingHost {
    records: Log,
    uninstalls_ended: Mutex<Vec<(String, bool)>>,
}

fn text(t: &NotifyText) -> String {
    match t {
        NotifyText::Literal(s) => s.clone(),
        NotifyText::Key { key, .. } => key.clone(),
    }
}

impl RecordingHost {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn records(&self) -> Vec<StreamRecord> {
        self.records
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    /// Every `uninstall_ended` call so far.
    pub fn uninstalls_ended(&self) -> Vec<(String, bool)> {
        self.uninstalls_ended
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn push(&self, r: StreamRecord) {
        push(&self.records, r);
    }
}

impl PollHost for RecordingHost {
    fn uninstall_ended(&self, app_id: &str, gone: bool) {
        self.uninstalls_ended
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((app_id.to_string(), gone));
    }
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        self.push(StreamRecord::Frontend {
            channel: channel.to_string(),
            args,
        });
    }
    fn notify(&self, n: Notification) {
        self.push(StreamRecord::Notify {
            title: text(&n.title),
            body: text(&n.body),
        });
    }
    fn bridge_helper_path(&self) -> Option<PathBuf> {
        None
    }
    fn shell_pid(&self) -> u32 {
        1
    }
}

/// The in-process state sink as a test double. It records into the stream of the host it was made
/// from, in call order, so a timeline keeps its shape: each applied event as a `state` record, each
/// `emit_status` as a `frontend` record on `gameStatusUpdate`. It answers every `apply` with the
/// outcome scripted for the event's kind, else the default one. It applies nothing and keeps no
/// run ledger (the owner's tests own those).
pub struct RecordingSink {
    records: Log,
    default_outcome: Mutex<ApplyOutcome>,
    by_kind: Mutex<HashMap<&'static str, ApplyOutcome>>,
    in_flight: Mutex<HashSet<String>>,
    native_installed: Mutex<HashSet<String>>,
    statuses: Mutex<Vec<(PollRun, Value)>>,
    /// `true` while applies resolve at once; `false` parks each apply's future until it is opened.
    gate: tokio::sync::watch::Sender<bool>,
}

impl RecordingSink {
    /// A sink that answers every apply with the default outcome (empty title, no arch check).
    pub fn new(host: &RecordingHost) -> Self {
        Self::with_outcome(host, ApplyOutcome::default())
    }

    /// A sink that answers every apply with `outcome` until a kind is scripted differently.
    pub fn with_outcome(host: &RecordingHost, outcome: ApplyOutcome) -> Self {
        RecordingSink {
            records: host.records.clone(),
            default_outcome: Mutex::new(outcome),
            by_kind: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(HashSet::new()),
            native_installed: Mutex::new(HashSet::new()),
            statuses: Mutex::new(vec![]),
            gate: tokio::sync::watch::channel(true).0,
        }
    }

    /// Park the future of every later `apply` until [`RecordingSink::release_applies`]. The state
    /// record is still made when `apply` is called, as the owner does its work then; only the
    /// awaiting poll waits. For a test of what the poll re-reads between the apply and its effects.
    pub fn hold_applies(&self) {
        self.gate.send_replace(false);
    }

    /// Let every parked and later `apply` resolve.
    pub fn release_applies(&self) {
        self.gate.send_replace(true);
    }

    /// Script the outcome of every later apply of `kind` (a [`StateEvent::kind`]).
    pub fn script(&self, kind: &'static str, outcome: ApplyOutcome) {
        self.by_kind
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(kind, outcome);
    }

    /// Set what `native_in_flight` answers for `app_id`.
    pub fn set_native_in_flight(&self, app_id: &str, in_flight: bool) {
        let mut set = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        if in_flight {
            set.insert(app_id.to_string());
        } else {
            set.remove(app_id);
        }
    }

    /// Set what `is_native_installed` answers for `app_id`.
    pub fn set_native_installed(&self, app_id: &str, installed: bool) {
        let mut set = self
            .native_installed
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if installed {
            set.insert(app_id.to_string());
        } else {
            set.remove(app_id);
        }
    }

    /// Every `emit_status` call so far: the run it came with and its first argument.
    pub fn statuses(&self) -> Vec<(PollRun, Value)> {
        self.statuses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl StateSink for RecordingSink {
    fn apply(&self, ev: StateEvent) -> BoxFuture<ApplyOutcome> {
        let outcome = self
            .by_kind
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(ev.kind())
            .cloned()
            .unwrap_or_else(|| {
                self.default_outcome
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            });
        push(&self.records, StreamRecord::State(ev));
        let mut gate = self.gate.subscribe();
        Box::pin(async move {
            let _ = gate.wait_for(|open| *open).await;
            outcome
        })
    }

    fn emit_status(&self, run: PollRun, args: Vec<Value>) {
        self.statuses
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((run, args.first().cloned().unwrap_or(Value::Null)));
        push(
            &self.records,
            StreamRecord::Frontend {
                channel: "gameStatusUpdate".to_string(),
                args,
            },
        );
    }

    fn native_in_flight(&self, app_id: &str) -> bool {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(app_id)
    }

    fn is_native_installed(&self, app_id: &str) -> bool {
        self.native_installed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(app_id)
    }
}

#[derive(Default)]
pub struct ScriptedRunner {
    runs: Mutex<HashMap<String, Vec<RunOutput>>>,
    streams: Mutex<HashMap<String, Vec<String>>>,
    calls: Mutex<Vec<String>>,
}

fn call_key(program: &str, argv: &[String]) -> String {
    std::iter::once(program)
        .chain(argv.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Map key for scripted outputs: path separators are folded to `/` on both the scripting and
/// the lookup side, so a test that builds its expected path with a different mix of separators
/// than the code under test (e.g. `join("a/b")` vs `join("a").join("b")` on Windows) still matches.
fn script_key(key: &str) -> String {
    key.replace('\\', "/")
}

impl ScriptedRunner {
    /// Script outputs for `program argv...`; they are consumed in order, the last one repeats.
    pub fn on(&self, key: &str, outputs: Vec<RunOutput>) {
        self.runs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(script_key(key), outputs);
    }
    pub fn on_stream(&self, key: &str, lines: Vec<String>) {
        self.streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(script_key(key), lines);
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl ProcessRunner for ScriptedRunner {
    fn run(&self, program: &str, argv: Vec<String>, _timeout: Duration) -> BoxFuture<RunOutput> {
        let key = call_key(program, &argv);
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(key.clone());
        let mut runs = self.runs.lock().unwrap_or_else(|e| e.into_inner());
        let out = match runs.get_mut(&script_key(&key)) {
            Some(v) if v.len() > 1 => v.remove(0),
            Some(v) => v.first().cloned().unwrap_or_default(),
            None => RunOutput::default(),
        };
        Box::pin(async move { out })
    }

    fn spawn_streaming(&self, program: &str, argv: Vec<String>) -> std::io::Result<StreamingChild> {
        let key = call_key(program, &argv);
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(key.clone());
        let lines = self
            .streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&script_key(&key))
            .cloned()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "unscripted"))?;
        let (tx, rx) = tokio::sync::mpsc::channel(lines.len().max(1));
        for l in lines {
            let _ = tx.try_send(l);
        }
        Ok(StreamingChild {
            lines: rx,
            kill: tokio_util::sync::CancellationToken::new(),
        })
    }
}

/// A one-shot callback armed by [`FakeClock::on_next_read`].
type ReadHook = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub struct FakeClock {
    ms: AtomicU64,
    hook: Mutex<Option<ReadHook>>,
}

impl FakeClock {
    pub fn new(ms: u64) -> Self {
        FakeClock {
            ms: AtomicU64::new(ms),
            hook: Mutex::new(None),
        }
    }
    pub fn set(&self, ms: u64) {
        self.ms.store(ms, Ordering::Relaxed);
    }
    pub fn advance(&self, ms: u64) {
        self.ms.fetch_add(ms, Ordering::Relaxed);
    }

    /// Run `hook` once, inside the next [`Clock::now_ms`] call, before it answers. The poll machines
    /// read the clock between observing the world and taking their state lock, so a hook armed here
    /// lands another caller (a `stop`, a `start`, a retarget) exactly there, deterministically. The
    /// hook runs with nothing of the clock locked and may read it itself.
    pub fn on_next_read(&self, hook: impl FnOnce() + Send + 'static) {
        *self.hook.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(hook));
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        let hook = self.hook.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(hook) = hook {
            hook();
        }
        self.ms.load(Ordering::Relaxed)
    }
}
