//! The shell's side of the sidecar's store writes (Phase 85 plan 10, FND-06): the `kind:"store"`
//! frame arm of the stdout reader, the one worker that applies the frames, and every
//! `storeMirrorEvent` the shell sends the sidecar.
//!
//! Every store Rust owns (every table row but the `excluded` one, D-03) is mirrored in the sidecar
//! (`mirrorCell.ts`), which sends one ordered frame per write. They travel on stdout, read by the shell's single in-order
//! reader, because `rustInvoke` runs one worker thread per call with no order (Pitfall 7). The
//! reader arm only validates and enqueues: it never blocks and never writes a file (the 2026-10-05
//! send-queue freeze). One `store-frames` worker applies the frames in arrival order through
//! [`StoreHost::apply`] with `Origin::Sidecar { seq }`, then answers each with a `storeMirrorEvent`
//! (`applied`, `refused` or `flushed`) written to the sidecar in the same order (85-SPIKES.md S1
//! rules 1, 3, 6 and 7: persist before emit, one FIFO, `originSeq` acks, a nack on a failed persist).
//!
//! One ordered event stream (85-17, S1 rules 2, 3 and 8). Every event the sidecar's mirror receives
//! leaves from the host's one dispatcher thread, in the order the host queued it under each store's
//! lock: a change the sidecar made is acked `applied` by a host listener this dispatcher registers,
//! with the change's own `rev`, and a change another origin made (the renderer through a native
//! handler, a Rust module) is sent as `changed {store, rev, key?, valueJson?}`, so TS readers see
//! renderer writes. The worker's own answers, which consume no rev (`refused`, `flushed`, a no-op
//! `applied`), are posted to the same queue ([`StoreHost::post`]), so none overtakes an earlier
//! change. Without that, an `applied` written by the worker could reach the mirror after a later
//! renderer `changed` and fold an older value over a newer one.
//!
//! The queued-writes fence (quick 261205-3bv). A Rust reader that must see every TypeScript write the
//! shell has already received (the Refresh's `steam_metadata` apply, before its compare-and-set) asks
//! [`Dispatcher::wait_received`], registered on the host as its `QueuedWritesFence`: it waits until
//! the worker has finished every frame received when the call began. [`StoreHost::post`] cannot do
//! this: it orders behind the events of changes already applied, and a received frame is not applied
//! yet. The residual is a frame still in the sidecar's stdout pipe, which has no order with the reader
//! and lands after it. The wait is bounded by its caller, holds no registrant of its own, and spawns
//! nothing.
//!
//! Values cross as `valueJson` TEXT and are parsed only by `gamelib_store::json`, the ordered
//! parser, so a nested object keeps the key order the sidecar held and the bytes written equal what
//! the TS store would have written.
//!
//! The queue is unbounded and never drops a frame: a store write is not lost to pressure. Crossing
//! [`STORE_QUEUE_HIGH_WATER`] logs one counted warning. Rejections are logged by category only
//! (`store frame rejected: <reason>`): a key or a value can be a token and `gamelib.log` is the file
//! users upload.
//!
//! Rust shutdown contract: the worker holds a `store` registrant from the first enqueued frame until
//! its queue is empty and nothing is being applied, so exit waits for queued writes inside the one
//! 5 s budget (`store_boot::drain` bounds the same wait). The worker is a plain `std` thread that
//! sleeps on a condvar; it spawns no process.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_store::host::{
    runtime_cache_row, ApplyError, OpSummary, Origin, StoreChange, StoreHost,
};
use gamelib_store::json::{self, Json, Obj};
use gamelib_store::ops::{Op, OpReject};
use gamelib_store::table::{row_for_key, Family, TableRow};
use serde_json::{json, Value};

use crate::shell_state::SidecarState;
use crate::store_boot;
use crate::SidecarRpcRequest;

pub(crate) use crate::ipc_contract::{STORE_FRAME_KIND, STORE_MIRROR_EVENT_CHANNEL};

/// The queue depth at which one counted warning is logged. From 85-SPIKES.md "Constants" (S3): the
/// worst measured burst (50 frames of 600 KB, `sync_all` per frame) peaked at 44 queued; 4 x 44 =
/// 176, rounded up to 256. A warning only: the queue stays unbounded and no write is dropped.
pub(crate) const STORE_QUEUE_HIGH_WATER: usize = 256;

/// A frame line longer than this is rejected whole (`maxFrameBytes` of the shared frame vectors).
pub(crate) const MAX_FRAME_BYTES: usize = 10 * 1024 * 1024;

/// Why a frame was rejected. The strings are the shared vectors' reason categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoreFrameReject {
    UnknownField,
    Shape,
    Seq,
    Op,
    StoreKey,
    KeyPath,
    ReservedKey,
    ValueJson,
    TooLarge,
}

impl StoreFrameReject {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            StoreFrameReject::UnknownField => "unknown-field",
            StoreFrameReject::Shape => "shape",
            StoreFrameReject::Seq => "seq",
            StoreFrameReject::Op => "op",
            StoreFrameReject::StoreKey => "store-key",
            StoreFrameReject::KeyPath => "key-path",
            StoreFrameReject::ReservedKey => "reserved-key",
            StoreFrameReject::ValueJson => "value-json",
            StoreFrameReject::TooLarge => "too-large",
        }
    }
}

/// What a frame asks for, with its value already parsed by the ordered parser.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FrameOp {
    Set { key: String, value: Json },
    Delete { key: String },
    Clear,
    Replace(Obj),
    Flush,
}

/// One validated `kind:"store"` frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StoreFrame {
    pub(crate) seq: u64,
    pub(crate) store: String,
    pub(crate) op: FrameOp,
}

const FRAME_FIELDS: [&str; 6] = ["kind", "seq", "store", "op", "key", "valueJson"];

/// A path segment dot-prop refuses, because it would reach the prototype chain in JS.
fn disallowed_segment(segment: &str) -> bool {
    matches!(segment, "__proto__" | "prototype" | "constructor")
}

/// A plain file name: what `GamesConfig/<app>` may name (never a path). The boot sweep skips a
/// `GamesConfig` file whose stem is not one (no frame could ever name it). One definition, shared
/// with the store host, so the two cannot drift (B-WR-07).
pub(crate) fn plain_name(name: &str) -> bool {
    gamelib_store::host::plain_segment(name)
}

/// A runtime cache name: `CACHE_STORE_NAME_PATTERN` of `storePolicy.ts` (`^[A-Za-z0-9_-]{1,64}$`).
fn cache_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The table's answer alone for a store key: a listed row with a file name, `settings/global`, or
/// `GamesConfig/<app>` (the `settings/game` pattern row). Anything else, including a runtime
/// `store_cache/<name>` the table does not list, is `None`. Ownership uses this.
fn table_row_for_store_key(key: &str) -> Option<TableRow> {
    if let Some(app) = key.strip_prefix("GamesConfig/") {
        return if plain_name(app) {
            row_for_key("settings/game").cloned()
        } else {
            None
        };
    }
    let row = row_for_key(key)?;
    row.name.is_some().then(|| row.clone())
}

/// The table row a store key names: a listed row with a file name, `settings/global`,
/// `GamesConfig/<app>` (the `settings/game` pattern row) or a runtime `store_cache/<name>`. Anything
/// else (an unknown directory, a path escape, the pattern row's own key) is `None`. The runtime
/// branch is a shape check (the frame parser and the shared vectors), not ownership: see
/// [`owned_row`].
fn row_for_store_key(key: &str) -> Option<TableRow> {
    if key.starts_with("GamesConfig/") || row_for_key(key).is_some() {
        return table_row_for_store_key(key);
    }
    let name = key.strip_prefix("store_cache/")?;
    cache_name(name).then(|| runtime_cache_row(key.to_string(), "store_cache", name))
}

/// The row of a store this shell owns, or `None`: the key names no store the table lists, or the
/// store cannot be opened by a frame (`native` and `excluded` rows). The store table alone decides
/// ownership. A `store_cache/<name>` the table does not list is shape-valid (it parses, as the
/// shared vectors require) but is refused `not-owned` and never gets a file (T-85-30). Every
/// recognised cache name in `storeChannels.json` is a table row (a test pins it), which is also
/// what the native storeNew path in `store_native.rs` relies on; a future runtime cache is added as
/// a table row.
fn owned_row(key: &str) -> Option<TableRow> {
    let row = table_row_for_store_key(key)?;
    (row.store_kind().is_some() && store_boot::is_rust_owned(&row)).then_some(row)
}

/// Whether a store key names a settings document (`settings/global`, `GamesConfig/<app>`), which
/// the host opens with [`StoreHost::open_doc`] under the document's own key.
fn is_settings_doc(key: &str) -> bool {
    key == "settings/global" || key.starts_with("GamesConfig/")
}

/// Where a store's file is, under the user-data directory (`store_boot::candidates` agrees). The
/// user-data directory is `gamelib_core::paths::resolve(..).user_data`, which is also TS's
/// `appFolder`, so `settings/global` is that module's `config_path` (`<user_data>/config.json`) and
/// a `GamesConfig/<app>` document is `<user_data>/GamesConfig/<app>.json`; `<app>` has already
/// passed the plain-segment check in [`row_for_store_key`] (a frame naming anything else is refused
/// `store-key` before it is queued, T-85-37).
fn path_for(user_data: &Path, key: &str, row: &TableRow) -> PathBuf {
    if let Some(app) = key.strip_prefix("GamesConfig/") {
        return user_data.join("GamesConfig").join(format!("{app}.json"));
    }
    if key == "settings/global" {
        return user_data.join("config.json");
    }
    user_data
        .join(&row.dir)
        .join(format!("{}.json", row.name.as_deref().unwrap_or_default()))
}

/// Validates one frame the way `validateStoreFrame` (`storeFrames.ts`) does, in the same order, so
/// both sides accept and reject the same shared frame vectors. `line_len` is the
/// length of the line the frame arrived on. The result never carries a key or a value.
pub(crate) fn parse_store_frame(
    line_len: usize,
    value: &Value,
) -> Result<StoreFrame, StoreFrameReject> {
    use StoreFrameReject as R;
    let Some(frame) = value.as_object() else {
        return Err(R::Shape);
    };
    if line_len > MAX_FRAME_BYTES {
        return Err(R::TooLarge);
    }
    if frame.get("kind").and_then(Value::as_str) != Some(STORE_FRAME_KIND) {
        return Err(R::Shape);
    }
    if frame.keys().any(|k| !FRAME_FIELDS.contains(&k.as_str())) {
        return Err(R::UnknownField);
    }
    let seq = match frame.get("seq") {
        Some(Value::Number(n)) => n.as_u64().filter(|s| (1..=(1u64 << 53) - 1).contains(s)),
        _ => return Err(R::Shape),
    }
    .ok_or(R::Seq)?;
    let (Some(Value::String(store)), Some(Value::String(op))) =
        (frame.get("store"), frame.get("op"))
    else {
        return Err(R::Shape);
    };
    if !matches!(
        op.as_str(),
        "set" | "delete" | "clear" | "replace" | "flush"
    ) {
        return Err(R::Op);
    }
    if row_for_store_key(store).is_none() {
        return Err(R::StoreKey);
    }

    let needs_key = matches!(op.as_str(), "set" | "delete");
    let needs_value = matches!(op.as_str(), "set" | "replace");
    let key = match frame.get("key") {
        None => None,
        Some(Value::String(k)) => Some(k.as_str()),
        Some(_) => return Err(R::Shape),
    };
    let value_json = match frame.get("valueJson") {
        None => None,
        Some(Value::String(v)) => Some(v.as_str()),
        Some(_) => return Err(R::Shape),
    };
    if needs_key != key.is_some() || needs_value != value_json.is_some() {
        return Err(R::Shape);
    }

    if let Some(key) = key {
        let mut segments = key.split('.');
        if segments.next() == Some("__internal__") {
            return Err(R::ReservedKey);
        }
        if key
            .split('.')
            .any(|segment| segment.is_empty() || disallowed_segment(segment))
        {
            return Err(R::KeyPath);
        }
    }
    let parsed = match value_json {
        Some(text) => Some(json::parse(text.as_bytes()).map_err(|_| R::ValueJson)?),
        None => None,
    };

    let op = match (op.as_str(), key, parsed) {
        ("set", Some(key), Some(value)) => FrameOp::Set {
            key: key.to_string(),
            value,
        },
        ("delete", Some(key), None) => FrameOp::Delete {
            key: key.to_string(),
        },
        ("clear", None, None) => FrameOp::Clear,
        ("replace", None, Some(Json::Obj(obj))) => FrameOp::Replace(obj),
        ("replace", None, Some(_)) => return Err(R::ValueJson),
        ("flush", None, None) => FrameOp::Flush,
        _ => return Err(R::Shape),
    };
    Ok(StoreFrame {
        seq,
        store: store.clone(),
        op,
    })
}

/// What a rejected frame can still be answered with: its `seq` and store, when both are readable.
/// A frame the shell refuses should not leave an op pending in the sidecar's mirror forever (S1
/// rule 7), so a refusal is nacked when it says who to nack.
fn nack_target(value: &Value) -> Option<(u64, String)> {
    let frame = value.as_object()?;
    let seq = frame
        .get("seq")?
        .as_u64()
        .filter(|s| (1..=(1u64 << 53) - 1).contains(s))?;
    let store = frame.get("store")?.as_str()?;
    (!store.is_empty() && store.len() <= 128).then(|| (seq, store.to_string()))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The `storeMirrorEvent` a host change becomes, if the sidecar's mirror needs one: `applied` for a
/// change the sidecar's own frame made (its `originSeq` and the change's `rev`), `changed` for a
/// change from the renderer or a Rust module to a store the mirror can hold. A `native` row (Rust
/// writes it and the sidecar never mirrors it) gets nothing. The value crosses as compact JSON text,
/// which the mirror parses the way it parses its own frames.
pub(crate) fn mirror_event_for(change: &StoreChange) -> Option<Value> {
    if let Origin::Sidecar { seq } = change.origin {
        return Some(json!({
            "store": change.store,
            "rev": change.rev,
            "op": "applied",
            "originSeq": seq,
        }));
    }
    let row = row_for_store_key(&change.store)?;
    if row.family == Family::Native {
        return None;
    }
    let mut event = json!({ "store": change.store, "rev": change.rev, "op": "changed" });
    let map = event.as_object_mut()?;
    if let OpSummary::Set { key } | OpSummary::Delete { key } = &change.op {
        map.insert("key".to_string(), Value::String(key.clone()));
    }
    if matches!(change.op, OpSummary::Set { .. } | OpSummary::Replace) {
        let text = change.value.as_deref().map_or_else(
            || "null".to_string(),
            |v| String::from_utf8_lossy(&json::to_compact_bytes(v)).into_owned(),
        );
        map.insert("valueJson".to_string(), Value::String(text));
    }
    Some(event)
}

/// Where the shell writes a `storeMirrorEvent` payload: the sidecar's stdin as a `send` frame.
pub(crate) type EventSink = Arc<dyn Fn(Value) + Send + Sync>;

/// One line into the shell log (a test captures them).
pub(crate) type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// What the worker needs to resolve a frame to a file.
#[derive(Clone)]
pub(crate) struct Config {
    pub(crate) user_data: PathBuf,
}

struct Queue {
    items: VecDeque<StoreFrame>,
    /// A frame has been taken and is being applied.
    busy: bool,
    /// Held from the first enqueued frame until the queue is empty and nothing is being applied.
    registrant: Option<Registrant>,
    worker_started: bool,
    /// The depth has crossed [`STORE_QUEUE_HIGH_WATER`] and not yet fallen back: one warning per
    /// crossing.
    above_high_water: bool,
    /// How many [`PauseGuard`]s are held: while any is, the worker takes no frame.
    paused: usize,
    /// The `seq`s of queued frames whose file was deleted under them (85-15 eviction): each is
    /// answered `refused` (`evicted`) when the worker reaches it, and never applied.
    doomed: Vec<u64>,
    /// Frames queued since the dispatcher was built (every validated frame, counted as it is queued).
    received: u64,
    /// Frames the worker has finished handling, whatever the outcome (applied, refused, doomed,
    /// not-owned, flushed or panicked). [`Dispatcher::wait_received`] compares it with `received`.
    finished: u64,
    /// How many callers are waiting in [`Dispatcher::wait_received`] (a test reads it).
    fence_waiters: usize,
}

/// The queue, its worker and what the worker needs. One per process in production ([`global`]);
/// a test builds its own over a throwaway host.
pub(crate) struct Dispatcher {
    host: Arc<StoreHost>,
    config: Config,
    shutdown: Shutdown,
    events: EventSink,
    log: LogSink,
    queue: Mutex<Queue>,
    /// Wakes the worker when a frame is queued.
    work: Condvar,
    /// Wakes `wait_idle` when the queue empties.
    idle: Condvar,
}

impl Dispatcher {
    pub(crate) fn new(
        host: Arc<StoreHost>,
        config: Config,
        shutdown: Shutdown,
        events: EventSink,
        log: LogSink,
    ) -> Arc<Dispatcher> {
        // The ordered half of the stream: every change of this host, in its `rev` order, on the host's
        // dispatcher thread. Registered once per dispatcher (one per process in production, built at
        // `configure`, so a renderer write before the first frame is still announced).
        let sink = Arc::clone(&events);
        host.on_any_change(Box::new(move |change| {
            if let Some(event) = mirror_event_for(change) {
                sink(event);
            }
        }));
        let dispatcher = Arc::new(Dispatcher {
            host,
            config,
            shutdown,
            events,
            log,
            queue: Mutex::new(Queue {
                items: VecDeque::new(),
                busy: false,
                registrant: None,
                worker_started: false,
                above_high_water: false,
                paused: 0,
                doomed: Vec::new(),
                received: 0,
                finished: 0,
                fence_waiters: 0,
            }),
            work: Condvar::new(),
            idle: Condvar::new(),
        });
        // The queued-writes fence (the Refresh metadata apply asks it before its compare). A `Weak`, so
        // the host and the dispatcher form no cycle; a dropped dispatcher has nothing queued.
        let weak = Arc::downgrade(&dispatcher);
        dispatcher
            .host
            .set_queued_writes_fence(Arc::new(move |bound| {
                weak.upgrade().map_or(true, |d| d.wait_received(bound))
            }));
        dispatcher
    }

    /// Validates one frame line's value and queues it. A rejected frame is logged by category and,
    /// when it says who sent it, answered `refused` so the sidecar's mirror drops the op.
    pub(crate) fn enqueue(self: &Arc<Self>, line_len: usize, value: Value) {
        match parse_store_frame(line_len, &value) {
            Ok(frame) => self.push(frame),
            Err(reject) => {
                (self.log)(&format!("WARN: store frame rejected: {}", reject.as_str()));
                if let Some((seq, store)) = nack_target(&value) {
                    self.reply(&store, 0, "refused", seq, Some("rejected"));
                }
            }
        }
    }

    /// Queues a frame and makes sure the worker is running. Never blocks and never writes a file.
    fn push(self: &Arc<Self>, frame: StoreFrame) {
        let (start_worker, crossed) = {
            let mut q = lock(&self.queue);
            if q.registrant.is_none() {
                q.registrant = Some(self.shutdown.register("store"));
            }
            q.items.push_back(frame);
            q.received += 1;
            let depth = q.items.len();
            let crossed = (depth > STORE_QUEUE_HIGH_WATER && !q.above_high_water).then(|| {
                q.above_high_water = true;
                depth
            });
            (!std::mem::replace(&mut q.worker_started, true), crossed)
        };
        if let Some(depth) = crossed {
            // A count only, once per crossing: the queue stays unbounded and nothing is dropped.
            (self.log)(&format!(
                "WARN: store queue high-water: {depth} frames queued"
            ));
        }
        if start_worker {
            let worker = Arc::clone(self);
            let spawned = std::thread::Builder::new()
                .name("store-frames".into())
                .spawn(move || worker.run());
            if spawned.is_err() {
                lock(&self.queue).worker_started = false;
                (self.log)("WARN: store frame worker could not start");
            }
        }
        self.work.notify_one();
    }

    /// The worker: applies queued frames in arrival order and sleeps when there are none.
    fn run(self: Arc<Self>) {
        loop {
            let frame = {
                let mut q = lock(&self.queue);
                loop {
                    if q.paused == 0 {
                        if let Some(frame) = q.items.pop_front() {
                            q.busy = true;
                            if q.above_high_water && q.items.len() <= STORE_QUEUE_HIGH_WATER / 2 {
                                q.above_high_water = false;
                            }
                            break frame;
                        }
                    }
                    // Empty (or paused) and nothing in flight. Empty: the exit drain has nothing
                    // left to wait for. Paused with frames queued: the registrant stays held, so
                    // exit still waits for them.
                    q.busy = false;
                    if q.items.is_empty() {
                        q.registrant = None;
                    }
                    self.idle.notify_all();
                    q = self.work.wait(q).unwrap_or_else(|e| e.into_inner());
                }
            };
            // A bug in one frame's handling must not strand the queue (and the registrant) forever.
            // The frame is moved into `handle`, so what answers it is kept: without a reply the
            // sidecar's mirror would hold that `seq` pending for good (B-WR-09).
            let (seq, store) = (frame.seq, frame.store.clone());
            if catch_unwind(AssertUnwindSafe(|| self.handle(frame))).is_err() {
                (self.log)("WARN: store frame worker recovered from a panic");
                self.reply(&store, 0, "refused", seq, Some("rejected"));
            }
            // Whatever the outcome, this frame is done: a fence waiting on it may go on.
            lock(&self.queue).finished += 1;
            self.idle.notify_all();
        }
    }

    /// Applies one frame and answers it.
    fn handle(&self, frame: StoreFrame) {
        let StoreFrame { seq, store, op } = frame;
        let doomed = {
            let mut q = lock(&self.queue);
            let at = q.doomed.iter().position(|d| *d == seq);
            at.map(|i| q.doomed.swap_remove(i)).is_some()
        };
        if doomed {
            // Its file was deleted after it was queued (a reset or an uninstall): never recreated.
            self.reply(&store, 0, "refused", seq, Some("evicted"));
            return;
        }
        let target = owned_row(&store);
        let Some(row) = target else {
            self.reply(&store, 0, "refused", seq, Some("not-owned"));
            return;
        };
        if matches!(op, FrameOp::Flush) {
            // Every earlier frame was applied before the worker reached this one.
            self.reply(&store, 0, "flushed", seq, None);
            return;
        }
        let path = path_for(&self.config.user_data, &store, &row);
        let opened = if is_settings_doc(&store) {
            self.host.open_doc(&store, path)
        } else {
            self.host.open_row(&row, path)
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(_) => {
                self.reply(&store, 0, "refused", seq, Some("io"));
                return;
            }
        };
        let op = match op {
            FrameOp::Set { key, value } => Op::Set { key, value },
            FrameOp::Delete { key } => Op::Delete { key },
            FrameOp::Clear => Op::Clear,
            FrameOp::Replace(obj) => Op::Replace(obj),
            FrameOp::Flush => return,
        };
        match opened.apply_reporting(op, Origin::Sidecar { seq }) {
            // A change is acked by the host listener, in `rev` order with every other change.
            Ok((_, true)) => {}
            // A no-op consumed no rev and queued no change: the worker acks it itself.
            Ok((rev, false)) => self.reply(&store, rev, "applied", seq, None),
            Err(refusal) => {
                let reason = match refusal {
                    ApplyError::ReadOnly(_) => "read-only",
                    ApplyError::Evicted => "evicted",
                    ApplyError::Rejected(
                        OpReject::ReservedKey | OpReject::KeyPath | OpReject::NotReplace,
                    ) => "rejected",
                    ApplyError::Io(_) => "io",
                };
                self.reply(&store, opened.rev(), "refused", seq, Some(reason));
            }
        }
    }

    /// Sends one `storeMirrorEvent` that consumes no rev (`refused`, `flushed`, a no-op `applied`).
    /// It is posted to the host's event queue, so it leaves after every change queued before it: a
    /// `flushed` after the `applied` of each earlier frame, a no-op ack after any change it raced.
    fn reply(&self, store: &str, rev: u64, op: &str, seq: u64, reason: Option<&str>) {
        let mut event = json!({ "store": store, "rev": rev, "op": op, "originSeq": seq });
        if let (Some(reason), Some(map)) = (reason, event.as_object_mut()) {
            map.insert("reason".to_string(), Value::String(reason.to_string()));
        }
        let events = Arc::clone(&self.events);
        self.host.post(Box::new(move || events(event)));
    }

    /// Stops the worker taking frames until the guard is dropped, after waiting up to `bound` for
    /// the frame being applied to finish. Frames keep queuing meanwhile. The safety removal holds
    /// it across the delete and the eviction, so no queued write lands between the two (85-15).
    pub(crate) fn pause(&self, bound: Duration) -> PauseGuard<'_> {
        let deadline = Instant::now() + bound;
        let mut q = lock(&self.queue);
        q.paused += 1;
        while q.busy {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                (self.log)("WARN: store frame worker still busy at the removal pause deadline");
                break;
            }
            q = self
                .idle
                .wait_timeout(q, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        PauseGuard { dispatcher: self }
    }

    /// Marks every queued frame whose store file is at or under `removed` doomed: the worker
    /// answers each `refused` (`evicted`) and writes nothing, so a write queued before a reset or an
    /// uninstall never recreates the deleted file, the exit drain included. A frame queued after
    /// this call is applied as usual (a new write over a now-missing file). Returns how many.
    pub(crate) fn evict_queued(&self, removed: &Path) -> usize {
        let mut q = lock(&self.queue);
        let doomed: Vec<u64> = q
            .items
            .iter()
            .filter(|f| {
                row_for_store_key(&f.store).is_some_and(|row| {
                    path_for(&self.config.user_data, &f.store, &row).starts_with(removed)
                })
            })
            .map(|f| f.seq)
            .collect();
        let n = doomed.len();
        q.doomed.extend(doomed);
        n
    }

    /// Waits up to `bound` for the queue to empty and the frame being applied to finish. `true`
    /// when nothing is left, `false` when frames remain at the deadline.
    pub(crate) fn wait_idle(&self, bound: Duration) -> bool {
        let deadline = Instant::now() + bound;
        let mut q = lock(&self.queue);
        while !q.items.is_empty() || q.busy {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            q = self
                .idle
                .wait_timeout(q, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }

    /// The queued-writes fence: waits up to `bound` until the worker has finished every frame received
    /// before this call. `true` when it has, `false` at the deadline (the worker is paused for a safety
    /// removal, or slow). Frames received after the call do not extend the wait. On the worker's own
    /// thread it answers `false` at once: the worker cannot wait for itself.
    pub(crate) fn wait_received(&self, bound: Duration) -> bool {
        if std::thread::current().name() == Some("store-frames") {
            return false;
        }
        let deadline = Instant::now() + bound;
        let mut q = lock(&self.queue);
        let target = q.received;
        q.fence_waiters += 1;
        while q.finished < target {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            q = self
                .idle
                .wait_timeout(q, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        q.fence_waiters -= 1;
        q.finished >= target
    }

    /// How many callers are waiting in [`Dispatcher::wait_received`].
    #[cfg(test)]
    pub(crate) fn fence_waiters(&self) -> usize {
        lock(&self.queue).fence_waiters
    }
}

/// Held while the worker must take no frame ([`Dispatcher::pause`]); dropping it lets it resume.
pub(crate) struct PauseGuard<'a> {
    dispatcher: &'a Dispatcher,
}

impl Drop for PauseGuard<'_> {
    fn drop(&mut self) {
        let mut q = lock(&self.dispatcher.queue);
        q.paused = q.paused.saturating_sub(1);
        drop(q);
        self.dispatcher.work.notify_one();
    }
}

// ---- the process-wide dispatcher ------------------------------------------------------------

static CONFIG: OnceLock<Config> = OnceLock::new();
static SIDECAR: OnceLock<Arc<SidecarState>> = OnceLock::new();
static GLOBAL: OnceLock<Arc<Dispatcher>> = OnceLock::new();

/// Tells the dispatcher where the stores live. Called once from `run_setup`, with the directory the
/// boot open used. First call wins.
pub(crate) fn configure(user_data: PathBuf) {
    let _ = CONFIG.set(Config { user_data });
    // Built now rather than on the first frame: its host listener must hear a renderer write that
    // comes before any sidecar frame (85-17). It spawns no worker until a frame is queued.
    let _ = global();
}

/// Hands the dispatcher the sidecar's state, so it can answer frames. Installed before the stdout
/// reader starts, so no frame can arrive before there is somewhere to answer.
pub(crate) fn install_sidecar(state: &Arc<SidecarState>) {
    let _ = SIDECAR.set(Arc::clone(state));
}

/// The sidecar's state once [`install_sidecar`] has run: how a Rust sink (the engine UI, 87-18) writes
/// a frame to the sidecar. `None` before the sidecar is spawned.
pub(crate) fn sidecar_state() -> Option<&'static Arc<SidecarState>> {
    SIDECAR.get()
}

fn global() -> Option<&'static Arc<Dispatcher>> {
    if let Some(d) = GLOBAL.get() {
        return Some(d);
    }
    let config = CONFIG.get()?.clone();
    let events: EventSink = Arc::new(|payload| {
        let Some(state) = SIDECAR.get() else {
            return;
        };
        let req = SidecarRpcRequest {
            id: state.next_id(),
            kind: "send",
            channel: STORE_MIRROR_EVENT_CHANNEL.to_string(),
            args: vec![payload],
        };
        // A dead pipe just means the sidecar is gone; EOF handling owns that.
        let _ = state.write_frame(&req);
    });
    let log: LogSink = Arc::new(crate::shell_log);
    let created = Dispatcher::new(
        Arc::clone(store_boot::host()),
        config,
        gamelib_core::shutdown::global().clone(),
        events,
        log,
    );
    Some(GLOBAL.get_or_init(|| created))
}

/// The reader's store arm: validates one `kind:"store"` frame and queues it. Never blocks, never
/// writes a file. With the dispatcher unconfigured (no home directory) the frame is dropped with one
/// line.
pub(crate) fn enqueue(line_len: usize, value: Value) {
    match global() {
        Some(dispatcher) => dispatcher.enqueue(line_len, value),
        None => {
            crate::shell_log("WARN: store frame dropped: the store dispatcher is not configured")
        }
    }
}

/// The longest a safety removal waits for the frame being applied before it deletes anything.
/// One store write (a `sync_all`ed file of at most [`MAX_FRAME_BYTES`]) is far inside it; it is the
/// exit budget's total so a stuck write cannot hold an uninstall longer than an exit would wait.
pub(crate) const REMOVAL_PAUSE_MAX: Duration = Duration::from_secs(5);

/// Pauses the process-wide frame worker for a safety removal ([`Dispatcher::pause`]); `None` when
/// the dispatcher is not configured (no home directory, or a unit test of another module).
pub(crate) fn pause_for_removal() -> Option<PauseGuard<'static>> {
    global().map(|d| d.pause(REMOVAL_PAUSE_MAX))
}

/// [`Dispatcher::evict_queued`] on the process-wide dispatcher; 0 when it is not configured.
pub(crate) fn evict_queued(removed: &Path) -> usize {
    global().map_or(0, |d| d.evict_queued(removed))
}

/// `true` when no frame is queued or being applied (and when no frame ever arrived).
pub(crate) fn wait_idle(bound: Duration) -> bool {
    // A `match`, not `Option::is_none_or`: that is stable since 1.82 and the crate MSRV is 1.77.2.
    match GLOBAL.get() {
        Some(d) => d.wait_idle(bound),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Everything a test needs: a dispatcher over a throwaway user-data directory, the events it
    /// sent the sidecar and the lines it logged.
    struct Rig {
        home: FakeHome,
        host: Arc<StoreHost>,
        shutdown: Shutdown,
        dispatcher: Arc<Dispatcher>,
        events: Arc<Mutex<Vec<Value>>>,
        logs: Arc<Mutex<Vec<String>>>,
    }

    const TRACER: &str = "store_cache/wikigameinfo";

    fn rig_over(host: Arc<StoreHost>) -> Rig {
        let home = FakeHome::new("store-dispatch-");
        let shutdown = Shutdown::new();
        let events = Arc::new(Mutex::new(Vec::new()));
        let logs = Arc::new(Mutex::new(Vec::new()));
        let (e, l) = (Arc::clone(&events), Arc::clone(&logs));
        let dispatcher = Dispatcher::new(
            Arc::clone(&host),
            Config {
                user_data: home.root().to_path_buf(),
            },
            shutdown.clone(),
            Arc::new(move |event| lock(&e).push(event)),
            Arc::new(move |line| lock(&l).push(line.to_string())),
        );
        Rig {
            home,
            host,
            shutdown,
            dispatcher,
            events,
            logs,
        }
    }

    /// A writer that waits at a gate before writing, so a test can hold the worker mid-apply with
    /// frames queued behind it. `fail_first` makes the first write fail (after the gate opens).
    struct Gate {
        open: Mutex<bool>,
        cv: Condvar,
        entered: Mutex<usize>,
        entered_cv: Condvar,
    }

    impl Gate {
        fn new(open: bool) -> Arc<Gate> {
            Arc::new(Gate {
                open: Mutex::new(open),
                cv: Condvar::new(),
                entered: Mutex::new(0),
                entered_cv: Condvar::new(),
            })
        }

        fn release(&self) {
            *lock(&self.open) = true;
            self.cv.notify_all();
        }

        /// Waits until the writer has been entered `n` times (the worker is held at the gate).
        fn wait_entered(&self, n: usize) {
            let mut entered = lock(&self.entered);
            let deadline = Instant::now() + Duration::from_secs(10);
            while *entered < n {
                let left = deadline.saturating_duration_since(Instant::now());
                assert!(!left.is_zero(), "the worker never reached the writer");
                entered = self
                    .entered_cv
                    .wait_timeout(entered, left)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
    }

    fn gated_host(gate: &Arc<Gate>, fail_first: bool) -> Arc<StoreHost> {
        let gate = Arc::clone(gate);
        let failed = Arc::new(AtomicBool::new(!fail_first));
        Arc::new(StoreHost::with_writer(Arc::new(move |path, bytes, dur| {
            *lock(&gate.entered) += 1;
            gate.entered_cv.notify_all();
            let mut open = lock(&gate.open);
            while !*open {
                open = gate.cv.wait(open).unwrap_or_else(|e| e.into_inner());
            }
            drop(open);
            if !failed.swap(true, Ordering::SeqCst) {
                return Err(std::io::Error::other("disk full"));
            }
            gamelib_store::atomic::write_atomic(path, bytes, dur)
        })))
    }

    fn rig() -> Rig {
        rig_over(Arc::new(StoreHost::new()))
    }

    fn frame(
        seq: u64,
        store: &str,
        op: &str,
        key: Option<&str>,
        value_json: Option<&str>,
    ) -> Value {
        let mut f = json!({ "kind": "store", "seq": seq, "store": store, "op": op });
        if let Some(key) = key {
            f["key"] = json!(key);
        }
        if let Some(value) = value_json {
            f["valueJson"] = json!(value);
        }
        f
    }

    fn send(rig: &Rig, value: Value) {
        let len = serde_json::to_string(&value).unwrap().len();
        rig.dispatcher.enqueue(len, value);
    }

    fn settle(rig: &Rig) {
        assert!(rig.dispatcher.wait_idle(Duration::from_secs(10)));
        delivered(&rig.host);
    }

    /// Waits until the host's event queue has run everything queued so far (events leave from the
    /// host's dispatcher thread, 85-17): a post runs after every earlier change and post.
    fn delivered(host: &StoreHost) {
        let (tx, rx) = std::sync::mpsc::channel();
        host.post(Box::new(move || {
            let _ = tx.send(());
        }));
        rx.recv_timeout(Duration::from_secs(10))
            .expect("the host's event queue drained");
    }

    #[test]
    fn store_frame_kind_and_event_channel_match_the_ts_transport_constants() {
        assert_eq!(STORE_FRAME_KIND, "store");
        assert_eq!(STORE_MIRROR_EVENT_CHANNEL, "storeMirrorEvent");
        let ts = include_str!("../../src/common/types/sidecarTransport.ts");
        assert!(ts.contains("export const STORE_FRAME_KIND = 'store' as const"));
        assert!(
            ts.contains("export const STORE_MIRROR_EVENT_CHANNEL = 'storeMirrorEvent' as const")
        );
    }

    #[test]
    fn store_frame_golden_ops_write_the_bytes_ts_wrote_and_are_acked_in_order() {
        let rig = rig();
        // The ops of the 85-01 golden `cache-ops-dotpath-intkey`, as the sidecar's mirror sends them.
        let frames = [
            frame(
                1,
                TRACER,
                "set",
                Some("480"),
                Some(r#"{"title":"Half-Life","score":96,"tags":["fps","classic"]}"#),
            ),
            frame(2, TRACER, "set", Some("480.title"), Some(r#""x""#)),
            frame(
                3,
                TRACER,
                "set",
                Some("__timestamp.480"),
                Some("1700000000000"),
            ),
            frame(4, TRACER, "delete", Some("480.title"), None),
        ];
        for f in frames {
            send(&rig, f);
        }
        settle(&rig);

        let written = fs::read(rig.home.root().join("store_cache/wikigameinfo.json")).unwrap();
        let expected = fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/gamelib-store/tests/fixtures/golden/expected/cache-ops-dotpath-intkey/store_cache/wikigameinfo.json"
        ))
        .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&written),
            String::from_utf8_lossy(&expected),
            "the file Rust wrote differs from the bytes the TS store wrote for the same ops"
        );
        assert_eq!(written, expected);

        let events = lock(&rig.events);
        let seqs: Vec<(u64, u64, &str)> = events
            .iter()
            .map(|e| {
                (
                    e["originSeq"].as_u64().unwrap(),
                    e["rev"].as_u64().unwrap(),
                    e["op"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            seqs,
            vec![
                (1, 1, "applied"),
                (2, 2, "applied"),
                (3, 3, "applied"),
                (4, 4, "applied")
            ]
        );
        assert!(events.iter().all(|e| e["store"] == TRACER));
        assert!(lock(&rig.logs).is_empty(), "{:?}", lock(&rig.logs));
    }

    #[test]
    fn store_frame_for_a_store_rust_does_not_own_is_refused_not_owned_and_writes_nothing() {
        // Every table row but the native and excluded ones is Rust's (85-21): an unrecognised
        // runtime cache, the logger's native store and store/migrations (D-07) are not.
        let rig = rig();
        send(
            &rig,
            frame(1, "store_cache/custom_cache", "set", Some("k"), Some("1")),
        );
        send(
            &rig,
            frame(2, "store/uploadedLogs", "set", Some("k"), Some("1")),
        );
        send(
            &rig,
            frame(3, "store/migrations", "set", Some("k"), Some("1")),
        );
        settle(&rig);
        let events = lock(&rig.events);
        assert_eq!(events.len(), 3);
        for (i, event) in events.iter().enumerate() {
            assert_eq!(event["op"], "refused");
            assert_eq!(event["reason"], "not-owned");
            assert_eq!(event["originSeq"], i as u64 + 1);
        }
        assert!(!rig.home.root().join("store").exists());
        assert!(!rig.home.root().join("store_cache").exists());
    }

    #[test]
    fn store_frame_rejected_is_logged_by_category_only_and_nacked() {
        let rig = rig();
        send(
            &rig,
            frame(
                7,
                TRACER,
                "set",
                Some("__internal__.gamelib"),
                Some(r#""SECRET-TOKEN""#),
            ),
        );
        delivered(&rig.host);
        let logs = lock(&rig.logs);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0], "WARN: store frame rejected: reserved-key");
        assert!(!logs[0].contains("SECRET"));
        let events = lock(&rig.events);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["op"], "refused");
        assert_eq!(events[0]["reason"], "rejected");
        assert_eq!(events[0]["originSeq"], 7);
        // Nothing was queued, so no worker ran and nothing was written.
        assert!(!rig.home.root().join("store_cache").exists());
    }

    #[test]
    fn store_frame_without_a_readable_seq_is_logged_and_not_nacked() {
        let rig = rig();
        send(
            &rig,
            json!({ "kind": "store", "store": TRACER, "op": "clear" }),
        );
        send(
            &rig,
            json!({ "kind": "store", "seq": 0, "store": TRACER, "op": "clear" }),
        );
        delivered(&rig.host);
        assert_eq!(lock(&rig.logs).len(), 2);
        assert!(lock(&rig.events).is_empty());
    }

    #[test]
    fn store_frame_apply_failures_are_refused_with_their_reason() {
        let rig = rig();
        // A newer-than-supported file opens read-only: the apply is refused and the file untouched.
        let dir = rig.home.root().join("store_cache");
        fs::create_dir_all(&dir).unwrap();
        let newer = br#"{"a":1,"__internal__":{"gamelib":{"schemaVersion":999}}}"#;
        fs::write(dir.join("wikigameinfo.json"), newer).unwrap();
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("2")));
        settle(&rig);
        let events = lock(&rig.events);
        assert_eq!(events[0]["op"], "refused");
        assert_eq!(events[0]["reason"], "read-only");
        assert_eq!(fs::read(dir.join("wikigameinfo.json")).unwrap(), newer);
    }

    #[test]
    fn store_frame_worker_holds_the_store_registrant_until_the_queue_is_empty() {
        let rig = rig();
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        settle(&rig);
        // Everything applied: the registrant is released, so a drain returns at once.
        assert!(rig.shutdown.drain(Duration::from_millis(500)).is_empty());
        let _ = &rig.host;
    }

    /// The tracer store, opened on the rig's host as a native handler or a Rust module would.
    fn tracer_store(rig: &Rig) -> Arc<gamelib_store::host::Store> {
        let row = row_for_store_key(TRACER).unwrap();
        rig.host
            .open_row(&row, path_for(rig.home.root(), TRACER, &row))
            .unwrap()
    }

    fn parse_value(text: &str) -> Json {
        json::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn store_frame_the_received_fence_waits_for_queued_frames_and_counts_every_outcome() {
        let rig = rig();
        // Nothing received: nothing to wait for.
        let started = Instant::now();
        assert!(rig.dispatcher.wait_received(Duration::from_secs(10)));
        assert!(started.elapsed() < Duration::from_millis(100));

        // Paused with a frame queued: the bound runs out.
        let guard = rig.dispatcher.pause(Duration::from_secs(5));
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        assert!(!rig.dispatcher.wait_received(Duration::from_millis(40)));
        assert_eq!(rig.dispatcher.fence_waiters(), 0);
        drop(guard);
        assert!(rig.dispatcher.wait_received(Duration::from_secs(10)));

        // A not-owned frame and a flush frame write nothing, and still count as finished.
        let guard = rig.dispatcher.pause(Duration::from_secs(5));
        send(
            &rig,
            frame(2, "store_cache/custom_cache", "set", Some("k"), Some("1")),
        );
        send(&rig, frame(3, TRACER, "flush", None, None));
        drop(guard);
        assert!(rig.dispatcher.wait_received(Duration::from_secs(10)));
        settle(&rig);
        let ops: Vec<String> = lock(&rig.events)
            .iter()
            .map(|e| e["op"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ops, vec!["applied", "refused", "flushed"]);
    }

    #[test]
    fn store_frame_the_received_fence_never_waits_on_the_worker_thread() {
        let rig = rig();
        let guard = rig.dispatcher.pause(Duration::from_secs(5));
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        let dispatcher = Arc::clone(&rig.dispatcher);
        let answered = std::thread::Builder::new()
            .name("store-frames".into())
            .spawn(move || {
                let started = Instant::now();
                let answer = dispatcher.wait_received(Duration::from_secs(10));
                (answer, started.elapsed())
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(!answered.0, "the worker's thread cannot wait for itself");
        assert!(answered.1 < Duration::from_secs(1), "{:?}", answered.1);
        drop(guard);
        settle(&rig);
    }

    const METADATA: &str = "store_cache/steam_metadata";

    /// `steam_metadata`, opened on the rig's host as the Refresh opens it (the same `Arc<Store>` the
    /// frame worker applies to).
    fn metadata_store(rig: &Rig) -> Arc<gamelib_store::host::Store> {
        let row = row_for_store_key(METADATA).unwrap();
        rig.host
            .open_row(&row, path_for(rig.home.root(), METADATA, &row))
            .unwrap()
    }

    #[test]
    fn store_frame_a_refresh_metadata_apply_waits_for_a_received_frame_before_its_compare() {
        let rig = rig();
        let store = metadata_store(&rig);
        let e0 = json!({"art_cover": "a", "metacritic_score": 1});
        store.set("10", Json::from(e0.clone())).unwrap();
        delivered(&rig.host);
        lock(&rig.events).clear();

        let sent = gamelib_steamsvc::refresh_inputs::snapshot_metadata(&store);
        let guard = rig.dispatcher.pause(Duration::from_secs(5));
        // The TypeScript read-merge-write of bridgeVerdict.ts: received by the shell, not yet applied.
        let ts = json!({"art_cover": "a", "metacritic_score": 1, "bridgeVerdict": "ok"});
        send(
            &rig,
            frame(
                1,
                METADATA,
                "set",
                Some("10"),
                Some(&serde_json::to_string(&ts).unwrap()),
            ),
        );

        let (tx, rx) = std::sync::mpsc::channel();
        let applying = Arc::clone(&store);
        std::thread::spawn(move || {
            let update = Json::from(json!({"10": {"art_cover": "b", "metacritic_score": 2}}));
            let done = gamelib_steamsvc::refresh_inputs::apply_metadata_updates(
                &applying,
                &gamelib_core::clock::SystemClock,
                &sent,
                &update,
            );
            let _ = tx.send(done);
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(result) = rx.try_recv() {
                panic!(
                    "the metadata apply compared while a received frame was still queued: {result:?}"
                );
            }
            if rig.dispatcher.fence_waiters() == 1 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the apply neither finished nor waited"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(guard);

        let done = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the apply finished once the frame was applied");
        assert_eq!((done.applied, done.stale, done.refused), (0, 1, 0));
        assert_eq!(store.get("10"), Some(Json::from(ts)));
        assert_eq!(store.get("__timestamp.10"), None);
        settle(&rig);
        let events = lock(&rig.events).clone();
        assert_eq!(
            events,
            vec![json!({"store": METADATA, "rev": 2, "op": "applied", "originSeq": 1})],
            "the TS write is acked and the Refresh sent no change for the entry"
        );
    }

    #[test]
    fn store_frame_a_change_from_another_origin_reaches_the_sidecar_as_changed() {
        let rig = rig();
        let store = tracer_store(&rig);
        store
            .apply(
                Op::Set {
                    key: "480.title".to_string(),
                    value: parse_value(r#"{"b":1,"a":[true,null]}"#),
                },
                Origin::Renderer,
            )
            .unwrap();
        store
            .apply(
                Op::Delete {
                    key: "480.title".to_string(),
                },
                Origin::Rust,
            )
            .unwrap();
        let Json::Obj(doc) = parse_value(r#"{"z":2}"#) else {
            unreachable!()
        };
        store.apply(Op::Replace(doc), Origin::Renderer).unwrap();
        store.apply(Op::Clear, Origin::Rust).unwrap();
        delivered(&rig.host);
        let events = lock(&rig.events).clone();
        assert_eq!(
            events,
            vec![
                // The value as compact text in the order it was written (not serde's sorted order).
                json!({"store": TRACER, "rev": 1, "op": "changed", "key": "480.title", "valueJson": r#"{"b":1,"a":[true,null]}"#}),
                json!({"store": TRACER, "rev": 2, "op": "changed", "key": "480.title"}),
                json!({"store": TRACER, "rev": 3, "op": "changed", "valueJson": r#"{"z":2}"#}),
                json!({"store": TRACER, "rev": 4, "op": "changed"}),
            ]
        );
    }

    #[test]
    fn store_frame_acks_and_changes_leave_in_rev_order_and_a_no_op_ack_after_the_change_it_raced() {
        let rig = rig();
        // A renderer write, then a sidecar frame that writes the value already held (a no-op), then
        // a sidecar frame that changes it.
        tracer_store(&rig)
            .apply(
                Op::Set {
                    key: "k".to_string(),
                    value: parse_value("2"),
                },
                Origin::Renderer,
            )
            .unwrap();
        send(&rig, frame(1, TRACER, "set", Some("k"), Some("2")));
        send(&rig, frame(2, TRACER, "set", Some("k"), Some("3")));
        settle(&rig);
        let order: Vec<(String, u64, Option<u64>)> = lock(&rig.events)
            .iter()
            .map(|e| {
                (
                    e["op"].as_str().unwrap().to_string(),
                    e["rev"].as_u64().unwrap(),
                    e["originSeq"].as_u64(),
                )
            })
            .collect();
        assert_eq!(
            order,
            vec![
                ("changed".to_string(), 1, None),
                // The no-op consumed no rev: acked with the rev it saw, after the change before it.
                ("applied".to_string(), 1, Some(1)),
                ("applied".to_string(), 2, Some(2)),
            ]
        );
    }

    #[test]
    fn store_frame_a_change_to_a_native_store_is_not_sent_to_the_sidecar() {
        let rig = rig();
        let row = row_for_key("store/uploadedLogs").unwrap();
        rig.host
            .open_row(row, rig.home.root().join("store/uploadedLogs.json"))
            .unwrap()
            .set("https://dpaste.com/x", parse_value("1"))
            .unwrap();
        delivered(&rig.host);
        assert!(lock(&rig.events).is_empty());
    }

    const VECTORS: &str = include_str!("../../src/common/__fixtures__/storeFrameVectors.json");

    fn vectors() -> Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    /// The frame a vector names: a `generate` stanza is expanded into a `set` whose `valueJson` is
    /// that many ASCII bytes (a JSON string).
    fn frame_of(vector: &Value) -> Value {
        let frame = &vector["frame"];
        match frame.get("generate") {
            Some(g) => {
                let n = usize::try_from(g["valueJsonBytes"].as_u64().unwrap()).unwrap();
                let text = format!("\"{}\"", "a".repeat(n - 2));
                frame_value(1, "store/config", "set", Some("k"), Some(&text))
            }
            None => frame.clone(),
        }
    }

    fn frame_value(
        seq: u64,
        store: &str,
        op: &str,
        key: Option<&str>,
        value_json: Option<&str>,
    ) -> Value {
        frame(seq, store, op, key, value_json)
    }

    #[test]
    fn store_frame_every_valid_vector_parses() {
        let doc = vectors();
        assert_eq!(doc["maxFrameBytes"], MAX_FRAME_BYTES);
        let valid = doc["valid"].as_array().unwrap();
        assert!(valid.len() >= 16, "the vectors cannot pass vacuously");
        for vector in valid {
            let frame = frame_of(vector);
            let len = serde_json::to_string(&frame).unwrap().len();
            let parsed = parse_store_frame(len, &frame);
            assert!(
                parsed.is_ok(),
                "{}: {:?}",
                vector["name"].as_str().unwrap(),
                parsed.err()
            );
        }
    }

    #[test]
    fn store_frame_every_invalid_vector_is_rejected_with_exactly_its_reason() {
        let doc = vectors();
        let invalid = doc["invalid"].as_array().unwrap();
        assert!(invalid.len() >= 31, "the vectors cannot pass vacuously");
        let mut seen = std::collections::BTreeSet::new();
        for vector in invalid {
            let frame = frame_of(vector);
            let len = serde_json::to_string(&frame).unwrap().len();
            let want = vector["reason"].as_str().unwrap();
            let got = parse_store_frame(len, &frame)
                .map(|_| "accepted")
                .map_err(|r| r.as_str());
            assert_eq!(got, Err(want), "{}", vector["name"].as_str().unwrap());
            seen.insert(want.to_string());
        }
        // All nine reason categories are exercised, including the generated oversized frame.
        assert_eq!(seen.len(), 9, "{seen:?}");
        assert!(seen.contains("too-large"));
    }

    #[test]
    fn store_frame_a_valid_vector_keeps_nested_key_order_and_big_numbers_as_text() {
        let doc = vectors();
        let first = &doc["valid"][0];
        let text = first["frame"]["valueJson"].as_str().unwrap();
        let parsed = parse_store_frame(text.len(), &first["frame"]).unwrap();
        let FrameOp::Set { value, .. } = parsed.op else {
            panic!("a set vector")
        };
        // The ordered parser keeps the order serde_json::Value would sort away.
        assert_eq!(
            String::from_utf8(gamelib_store::json::to_compact_bytes(&value)).unwrap(),
            text
        );
    }

    #[test]
    fn store_frame_a_panic_while_applying_is_answered_refused_and_the_worker_goes_on() {
        let panicked = Arc::new(AtomicBool::new(false));
        let once = Arc::clone(&panicked);
        let rig = rig_over(Arc::new(StoreHost::with_writer(Arc::new(
            move |path, bytes, dur| {
                if !once.swap(true, Ordering::SeqCst) {
                    panic!("a writer bug");
                }
                gamelib_store::atomic::write_atomic(path, bytes, dur)
            },
        ))));
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        send(&rig, frame(2, TRACER, "set", Some("b"), Some("2")));
        settle(&rig);
        let events = lock(&rig.events).clone();
        let first = events
            .iter()
            .find(|e| e["originSeq"] == 1)
            .expect("the panicked frame is answered");
        assert_eq!(first["op"], "refused");
        assert_eq!(first["reason"], "rejected");
        assert!(
            events
                .iter()
                .any(|e| e["originSeq"] == 2 && e["op"] == "applied"),
            "the worker applied the next frame: {events:?}"
        );
        assert!(lock(&rig.logs)
            .iter()
            .any(|l| l.contains("recovered from a panic")));
    }

    #[test]
    fn store_frame_the_queue_flush_is_answered_only_after_every_earlier_frame_is_applied() {
        let gate = Gate::new(false);
        let rig = rig_over(gated_host(&gate, false));
        for (i, key) in ["a", "b", "c"].iter().enumerate() {
            send(
                &rig,
                frame(i as u64 + 1, TRACER, "set", Some(key), Some("1")),
            );
        }
        send(&rig, frame(4, TRACER, "flush", None, None));
        gate.wait_entered(1);
        assert!(
            lock(&rig.events).is_empty(),
            "nothing is answered while the first apply is still writing"
        );
        gate.release();
        settle(&rig);
        let events = lock(&rig.events);
        let order: Vec<(u64, &str)> = events
            .iter()
            .map(|e| (e["originSeq"].as_u64().unwrap(), e["op"].as_str().unwrap()))
            .collect();
        assert_eq!(
            order,
            vec![
                (1, "applied"),
                (2, "applied"),
                (3, "applied"),
                (4, "flushed")
            ]
        );
    }

    #[test]
    fn store_frame_a_failed_persist_is_refused_io_consumes_no_rev_and_leaves_no_file() {
        let gate = Gate::new(true);
        let rig = rig_over(gated_host(&gate, true));
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        send(&rig, frame(2, TRACER, "set", Some("b"), Some("2")));
        settle(&rig);
        let events = lock(&rig.events);
        assert_eq!(events[0]["op"], "refused");
        assert_eq!(events[0]["reason"], "io");
        assert_eq!(events[0]["originSeq"], 1);
        // The failed write consumed no rev: the next change is rev 1, not 2 (S1 rule 1).
        assert_eq!(events[1]["op"], "applied");
        assert_eq!(events[1]["rev"], 1);
        let written =
            fs::read_to_string(rig.home.root().join("store_cache/wikigameinfo.json")).unwrap();
        assert!(!written.contains("\"a\""), "{written}");
        assert!(written.contains("\"b\""), "{written}");
    }

    #[test]
    fn store_frame_worker_holds_a_store_registrant_while_frames_are_queued_and_releases_it_when_empty(
    ) {
        let gate = Gate::new(false);
        let rig = rig_over(gated_host(&gate, false));
        send(&rig, frame(1, TRACER, "set", Some("a"), Some("1")));
        send(&rig, frame(2, TRACER, "set", Some("b"), Some("2")));
        gate.wait_entered(1);
        // Held while the queue is non-empty and a frame is mid-apply: a drain names it.
        assert_eq!(rig.shutdown.drain(Duration::from_millis(60)), vec!["store"]);
        // `wait_idle(bound)` reports frames remaining past the bound.
        assert!(!rig.dispatcher.wait_idle(Duration::from_millis(40)));
        gate.release();
        settle(&rig);
        assert!(rig.shutdown.drain(Duration::from_millis(500)).is_empty());
        assert_eq!(rig.host.in_flight(), 0);
        // A later frame takes the registrant again and releases it again.
        send(&rig, frame(3, TRACER, "set", Some("c"), Some("3")));
        settle(&rig);
        assert!(rig.shutdown.drain(Duration::from_millis(500)).is_empty());
    }

    #[test]
    fn store_frame_queue_high_water_is_logged_once_per_crossing_and_never_drops_a_frame() {
        let gate = Gate::new(false);
        let rig = rig_over(gated_host(&gate, false));
        // The first frame is taken by the worker and held at the gate; the rest queue behind it.
        send(&rig, frame(1, TRACER, "set", Some("k0"), Some("0")));
        gate.wait_entered(1);
        let total = STORE_QUEUE_HIGH_WATER + 40;
        for i in 0..total {
            let key = format!("k{}", i + 1);
            send(
                &rig,
                frame(i as u64 + 2, TRACER, "set", Some(&key), Some("1")),
            );
        }
        let lines: Vec<String> = lock(&rig.logs)
            .iter()
            .filter(|l| l.contains("store queue high-water"))
            .cloned()
            .collect();
        assert_eq!(
            lines,
            vec![format!(
                "WARN: store queue high-water: {} frames queued",
                STORE_QUEUE_HIGH_WATER + 1
            )]
        );
        gate.release();
        settle(&rig);
        // Every frame was applied and answered: the queue never drops a store write.
        let events = lock(&rig.events);
        assert_eq!(events.len(), total + 1);
        assert!(events.iter().all(|e| e["op"] == "applied"));
        let seqs: Vec<u64> = events
            .iter()
            .map(|e| e["originSeq"].as_u64().unwrap())
            .collect();
        assert_eq!(seqs, (1..=total as u64 + 1).collect::<Vec<_>>());
    }

    #[test]
    fn store_frame_every_recognised_cache_name_is_an_owned_table_row() {
        // The policy file's recognised cache names are all store-table rows, which is why the shell
        // needs no list of its own; a new recognised name must arrive as a table row.
        let recognised = crate::store_policy::policy().recognized_cache_store_names();
        assert!(!recognised.is_empty());
        for name in recognised {
            // The name pattern this shell checks is the one the sidecar checks.
            assert!(crate::store_policy::is_plausible_cache_name(name), "{name}");
            let key = format!("store_cache/{name}");
            assert!(
                row_for_key(&key).is_some(),
                "{key} is recognised in storeChannels.json but is not a store-table row: add it as one"
            );
            assert!(
                owned_row(&key).is_some(),
                "{key} is recognised in storeChannels.json but the shell does not own it: add it as a store-table row"
            );
        }
    }

    #[test]
    fn store_frame_owned_row_takes_every_openable_row_and_refuses_every_runtime_name_the_table_does_not_list(
    ) {
        let owned = owned_row;
        // A table row is Rust's, in every family (85-21).
        for key in [
            "store_cache/steam_metadata",
            "store/wine-downloader-info",
            "store_cache/gog_library",
            "steam_store/config",
            "store/config",
            "settings/global",
            "GamesConfig/480",
        ] {
            assert!(owned(key).is_some(), "{key}");
        }
        // A runtime name the table does not list is shape-valid (it parses, as the shared vectors
        // need) but is not owned: the split between parsing and ownership.
        let shape = row_for_store_key("store_cache/fresh_runtime_cache").unwrap();
        assert_eq!(shape.family, gamelib_store::table::Family::Cache);
        assert_eq!(shape.dir, "store_cache");
        // The native and excluded rows open by no frame.
        assert!(owned("store/uploadedLogs").is_none());
        assert!(owned("store/migrations").is_none());
        // A name the table does not list, or one that fails the pattern, is not owned.
        for key in [
            "store_cache/fresh_runtime_cache",
            "store_cache/custom_cache",
            "store_cache/brand_new_cache",
            "store_cache/a.b",
            "store_cache/../../etc",
            "store_cache/",
            "store_cache/a/b",
            "elsewhere/fresh_runtime_cache",
        ] {
            assert!(owned(key).is_none(), "{key}");
        }
    }

    #[test]
    fn store_frame_applies_to_every_family_and_refuses_an_unrecognised_runtime_cache() {
        let rig = rig();
        send(
            &rig,
            frame(1, "store_cache/steam_metadata", "set", Some("a"), Some("1")),
        );
        send(
            &rig,
            frame(2, "store/wine-downloader-info", "set", Some("b"), Some("2")),
        );
        // A runtime name the table does not list: shape-valid (the shared vector says so), but not
        // owned, and no file appears.
        send(
            &rig,
            frame(3, "store_cache/custom_cache", "set", Some("c"), Some("3")),
        );
        // A library cache (user-state) and the settings mirror store are Rust's too (85-21).
        send(
            &rig,
            frame(4, "store_cache/gog_library", "set", Some("d"), Some("4")),
        );
        send(&rig, frame(5, "store/config", "set", Some("e"), Some("5")));
        settle(&rig);
        let events = lock(&rig.events);
        let ops: Vec<(&str, Option<&str>)> = events
            .iter()
            .map(|e| (e["op"].as_str().unwrap(), e["reason"].as_str()))
            .collect();
        assert_eq!(
            ops,
            vec![
                ("applied", None),
                ("applied", None),
                ("refused", Some("not-owned")),
                ("applied", None),
                ("applied", None),
            ]
        );
        let root = rig.home.root();
        assert!(root.join("store_cache/steam_metadata.json").is_file());
        assert!(root.join("store/wine-downloader-info.json").is_file());
        assert!(!root.join("store_cache/custom_cache.json").exists());
        assert!(root.join("store_cache/gog_library.json").is_file());
        assert!(root.join("store/config.json").is_file());
    }

    #[test]
    fn store_frame_the_first_write_over_a_corrupt_cache_lands_only_after_its_copy_exists() {
        let copied_at_write = Arc::new(Mutex::new(Vec::<bool>::new()));
        let seen = Arc::clone(&copied_at_write);
        let host = Arc::new(StoreHost::with_writer(Arc::new(
            move |path, bytes, durability| {
                let has_copy = fs::read_dir(path.parent().unwrap())
                    .unwrap()
                    .flatten()
                    .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
                lock(&seen).push(has_copy);
                gamelib_store::atomic::write_atomic(path, bytes, durability)
            },
        )));
        let rig = rig_over(host);
        let dir = rig.home.root().join("store_cache");
        fs::create_dir_all(&dir).unwrap();
        let corrupt = b"{ not json, a cache the sidecar cannot read";
        fs::write(dir.join("steam_metadata.json"), corrupt).unwrap();
        send(
            &rig,
            frame(1, "store_cache/steam_metadata", "set", Some("k"), Some("1")),
        );
        settle(&rig);
        let events = lock(&rig.events);
        assert_eq!(events[0]["op"], "applied");
        // Every store write the host made saw the copy already on disk.
        assert_eq!(*lock(&copied_at_write), vec![true]);
        let copies: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.starts_with("steam_metadata.corrupt.") && n.ends_with(".json")
                })
            })
            .collect();
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert_eq!(fs::read(&copies[0]).unwrap(), corrupt);
        // The original now holds the new, empty-based cache.
        let written = fs::read_to_string(dir.join("steam_metadata.json")).unwrap();
        let parsed: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["k"], 1);
        assert_eq!(
            parsed
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| *k != "__internal__")
                .count(),
            1
        );
    }

    // ---- 85-15: settings documents --------------------------------------------------------

    #[test]
    fn store_frame_a_settings_document_replace_writes_the_two_space_document_and_is_applied() {
        let rig = rig();
        let doc = r#"{"1245620":{"maxSharpness":3,"enviromentOptions":[]},"version":"v0","explicit":true}"#;
        send(
            &rig,
            frame(1, "GamesConfig/1245620", "replace", None, Some(doc)),
        );
        let global = r#"{"defaultSettings":{"language":"en"},"version":"v0"}"#;
        send(
            &rig,
            frame(2, "settings/global", "replace", None, Some(global)),
        );
        settle(&rig);

        let game = fs::read_to_string(rig.home.root().join("GamesConfig/1245620.json")).unwrap();
        assert_eq!(
            game,
            "{\n  \"1245620\": {\n    \"maxSharpness\": 3,\n    \"enviromentOptions\": []\n  },\n  \"version\": \"v2\",\n  \"explicit\": true\n}"
        );
        let config = fs::read_to_string(rig.home.root().join("config.json")).unwrap();
        assert_eq!(
            config,
            "{\n  \"defaultSettings\": {\n    \"language\": \"en\"\n  },\n  \"version\": \"v2\"\n}"
        );
        let events = lock(&rig.events);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["store"], "GamesConfig/1245620");
        assert_eq!(events[0]["op"], "applied");
        assert_eq!(events[1]["store"], "settings/global");
        assert_eq!(events[1]["op"], "applied");
        // Each document is its own store, named by its document key.
        let keys: Vec<String> = rig
            .host
            .read_only_entries()
            .into_iter()
            .map(|(k, _, _)| k)
            .collect();
        assert!(keys.is_empty(), "{keys:?}");
    }

    #[test]
    fn store_frame_a_set_on_a_settings_document_is_refused_rejected_and_writes_nothing() {
        let rig = rig();
        send(
            &rig,
            frame(1, "GamesConfig/app", "set", Some("app.x"), Some("1")),
        );
        send(&rig, frame(2, "settings/global", "clear", None, None));
        settle(&rig);
        let events = lock(&rig.events);
        assert_eq!(events.len(), 2);
        for e in events.iter() {
            assert_eq!(e["op"], "refused", "{e}");
            assert_eq!(e["reason"], "rejected", "{e}");
        }
        assert!(!rig.home.root().join("GamesConfig/app.json").exists());
        assert!(!rig.home.root().join("config.json").exists());
    }

    #[test]
    fn store_frame_a_games_config_name_that_is_a_path_is_rejected_store_key_and_writes_nothing() {
        let rig = rig();
        for (seq, store) in [
            (1, "GamesConfig/../config"),
            (2, "GamesConfig/a/b"),
            (3, "GamesConfig/a\\b"),
            (4, "GamesConfig/.."),
            (5, "GamesConfig/"),
        ] {
            let value = frame(seq, store, "replace", None, Some(r#"{"version":"v2"}"#));
            assert_eq!(
                parse_store_frame(64, &value),
                Err(StoreFrameReject::StoreKey),
                "{store:?}"
            );
            send(&rig, value);
        }
        settle(&rig);
        let logs = lock(&rig.logs);
        assert_eq!(
            logs.iter()
                .filter(|l| l.as_str() == "WARN: store frame rejected: store-key")
                .count(),
            5
        );
        assert!(logs
            .iter()
            .all(|l| !l.contains("config") && !l.contains("..")));
        // Nothing outside the user-data tree, nor in it, was created.
        assert!(fs::read_dir(rig.home.root()).unwrap().next().is_none());
    }
}
