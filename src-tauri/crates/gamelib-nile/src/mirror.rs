//! The Amazon library's frame feed for the sidecar's read-only mirror (92.2-17, D-14, the gog mirror's twin).
//!
//! The in-memory library ([`crate::library::LibraryInner`]: the entries and the installed records) has one writer, Rust.
//! Every write ends in [`commit`], which bumps `rev` and queues one `nileLibraryChanged` frame ([`NileMirrorFrame`]) naming
//! what the write changed. A write that changed nothing moves nothing and queues nothing. The frame has no reader until 92.3
//! builds the TS mirror on it; the TS library state keeps running until then.
//!
//! # Frames
//!
//! `{ rev, kind, entries, installed, removed }`:
//! - `kind: "full"`: the whole picture. `entries` are every library entry, `installed` every installed record; the mirror
//!   replaces what it holds;
//! - `kind: "entries"`: `entries` (whole `NileGameInfo` entries, as a read answers them) and `installed` (`{ appName, info }`
//!   pairs: the installed map's key and the whole `installed.json` record) were added or replaced, and `removed` (app names)
//!   are installed records that went in the same write. The mirror drops `removed` first, then applies the rest;
//! - `kind: "removed"`: `removed` are the app names whose installed record went; nothing else moved.
//!
//! A write that reorders what is kept (the installed map's order) is a `full` frame: an incremental one cannot say it.
//! `entries` and `installed` are empty in a `removed` frame, and `removed` is empty in a `full` one. An installed record
//! that is not a JSON object is left out of frames and the snapshot (the strict mirror schema cannot admit it, and one such
//! record must not get the whole frame refused).
//!
//! What the mirror carries is the in-memory library, which is what the TS manager's `library` and `installedGames` maps hold.
//! The stored list `nile_library` (what `getListOfGames` answers, and what a sign-out empties down to the installed games) is
//! its own cell: `nile_library_list` reads it, and a sign-out's cache clear is not a mirror frame.
//!
//! # The writer queue (Pitfall 7, D-02 of Phase 89, the Steam analog)
//!
//! Frames are queued under the library lock, so in `rev` order, and written by one thread that holds no library lock while it
//! writes (`send_shell_frame` can block on a pipe whose reader stalled; a blocked write under the lock would stop every library
//! op). The queue holds at most [`NILE_MIRROR_QUEUE_CAP`] frames. When one more would not fit, the queue is dropped and ONE
//! resend-full flag is set: the writer then builds one full frame from the state as it is when it gets to it (latest wins), and
//! a write made while the flag is set queues nothing, because that frame will say it. The writer holds a `nile-mirror` shutdown
//! registrant only while frames are queued or being written, drops what is queued when the shutdown token is cancelled, and
//! ends when the queue is empty (the next frame starts it again), so an idle context owns no thread and building one spawns
//! nothing (D-17). A context with no UI (a CLI run) bumps `rev` and queues nothing: nobody is listening. If the writer thread
//! cannot be spawned, what was queued collapses to the resend-full flag, nothing is held, and the next write retries the spawn.
//!
//! Each time the writer hands a FULL frame to the UI it logs one Info line under the `Nile` prefix,
//! `nile library mirror: full frame sent rev=<n> entries=<n>` ([`FULL_FRAME_LOG`]): counts only.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::Registrant;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::ctx::NileCtx;
use crate::library::{Change, LibraryInner};

/// The sidecar channel every frame goes out on.
pub const NILE_LIBRARY_FRAME_CHANNEL: &str = "nileLibraryChanged";

/// The most frames the queue holds before it collapses to one resend-full flag.
pub const NILE_MIRROR_QUEUE_CAP: usize = 64;

/// The start of the line the writer logs each time it hands a full frame to the UI; `rev=<n> entries=<n>` follows.
pub const FULL_FRAME_LOG: &str = "nile library mirror: full frame sent";

/// The registrant the writer holds while frames are queued or being written.
const REGISTRANT_NAME: &str = "nile-mirror";

/// What a frame says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NileFrameKind {
    /// The whole picture: the mirror replaces what it holds.
    Full,
    /// Entries and installed records were added or replaced.
    Entries,
    /// Installed records went.
    Removed,
}

impl NileFrameKind {
    /// The word on the wire.
    pub fn word(self) -> &'static str {
        match self {
            NileFrameKind::Full => "full",
            NileFrameKind::Entries => "entries",
            NileFrameKind::Removed => "removed",
        }
    }
}

/// One `nileLibraryChanged` frame.
#[derive(Debug, Clone, PartialEq)]
pub struct NileMirrorFrame {
    /// The library's `rev` after the write the frame carries.
    pub rev: u64,
    pub kind: NileFrameKind,
    /// Whole library entries.
    pub entries: Vec<Json>,
    /// `(app name, installed record)`.
    pub installed: Vec<(String, Json)>,
    /// App names whose installed record went.
    pub removed: Vec<String>,
}

/// An installed pair on the wire.
fn installed_value(app_name: &str, info: &Json) -> Value {
    json!({ "appName": app_name, "info": info.to_value() })
}

impl NileMirrorFrame {
    /// The frame's wire form.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("rev".to_string(), json!(self.rev));
        m.insert("kind".to_string(), json!(self.kind.word()));
        m.insert(
            "entries".to_string(),
            Value::Array(self.entries.iter().map(Json::to_value).collect()),
        );
        m.insert(
            "installed".to_string(),
            Value::Array(
                self.installed
                    .iter()
                    .map(|(name, info)| installed_value(name, info))
                    .collect(),
            ),
        );
        m.insert("removed".to_string(), json!(self.removed));
        Value::Object(m)
    }
}

/// What `nile_library_snapshot` answers: the whole state at one `rev`, in [`LibraryInner`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct NileSnapshot {
    pub rev: u64,
    pub entries: Vec<Json>,
    pub installed: Vec<(String, Json)>,
}

impl NileSnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "entries": self.entries.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| installed_value(name, info))
                .collect::<Vec<_>>(),
        })
    }
}

/// An installed record as a frame carries it: an object as the file has it, anything else none.
fn installed_record(info: &Json) -> Option<Json> {
    matches!(info, Json::Obj(_)).then(|| info.clone())
}

fn installed_pairs(state: &LibraryInner, names: &[String]) -> Vec<(String, Json)> {
    names
        .iter()
        .filter_map(|name| {
            let info = installed_record(state.installed.get(name)?)?;
            Some((name.clone(), info))
        })
        .collect()
}

fn all_installed(state: &LibraryInner) -> Vec<(String, Json)> {
    state
        .installed
        .iter()
        .filter_map(|(name, info)| Some((name.clone(), installed_record(info)?)))
        .collect()
}

/// The whole picture at `rev`.
fn full_frame(state: &LibraryInner, rev: u64) -> NileMirrorFrame {
    NileMirrorFrame {
        rev,
        kind: NileFrameKind::Full,
        entries: state.library.values().cloned().collect(),
        installed: all_installed(state),
        removed: Vec::new(),
    }
}

/// The frame a change makes, at `rev` (already bumped).
fn frame_of(state: &LibraryInner, rev: u64, change: &Change) -> NileMirrorFrame {
    let removes = !change.removed_installed.is_empty();
    let adds = !change.games.is_empty() || !change.installed.is_empty();
    if change.full {
        return full_frame(state, rev);
    }
    if removes && !adds {
        return NileMirrorFrame {
            rev,
            kind: NileFrameKind::Removed,
            entries: Vec::new(),
            installed: Vec::new(),
            removed: change.removed_installed.clone(),
        };
    }
    NileMirrorFrame {
        rev,
        kind: NileFrameKind::Entries,
        entries: change
            .games
            .iter()
            .filter_map(|name| state.library.get(name).cloned())
            .collect(),
        installed: installed_pairs(state, &change.installed),
        removed: change.removed_installed.clone(),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The writer queue
// ---------------------------------------------------------------------------------------------------------

struct Queue {
    frames: VecDeque<NileMirrorFrame>,
    /// The queue overflowed (or a resend was asked for): the writer builds one full frame when it gets to it.
    full_pending: bool,
    /// The writer has taken a frame (or the pending full) and is inside `send_shell_frame`.
    sending: bool,
    /// A writer thread is alive.
    running: bool,
    /// The exit began: nothing more is queued.
    closed: bool,
    /// Held while frames are queued or being written.
    registrant: Option<Registrant>,
    /// How many times the queue collapsed to the resend-full flag (diagnostics and tests).
    overflows: u64,
    /// Set by [`fail_next_writer_spawn`], taken by the next spawn.
    #[cfg(feature = "testing")]
    fail_next_spawn: bool,
}

/// The revision and the queue every clone of one context shares.
pub struct MirrorState {
    /// How many library writes this boot has made; a frame's revision.
    pub rev: AtomicU64,
    q: Mutex<Queue>,
    /// Signalled when the queue has emptied and nothing is being written.
    idle: Condvar,
}

impl std::fmt::Debug for MirrorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MirrorState").finish_non_exhaustive()
    }
}

impl Default for MirrorState {
    fn default() -> MirrorState {
        MirrorState {
            rev: AtomicU64::new(0),
            q: Mutex::new(Queue {
                frames: VecDeque::new(),
                full_pending: false,
                sending: false,
                running: false,
                closed: false,
                registrant: None,
                overflows: 0,
                #[cfg(feature = "testing")]
                fail_next_spawn: false,
            }),
            idle: Condvar::new(),
        }
    }
}

impl MirrorState {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.q.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Queues `frame` (or, over the cap, the resend-full flag) and starts the writer when none is alive. The caller holds the
/// library lock, so frames are queued in `rev` order.
fn push(ctx: &NileCtx, ui: Arc<dyn EngineUi>, frame: Option<NileMirrorFrame>) {
    let shared = ctx.mirror();
    let shutdown = ctx.shutdown();
    let mut q = shared.lock();
    if q.closed || shutdown.token().is_cancelled() {
        return;
    }
    match frame {
        // A pending full frame says everything this one would. With no writer alive (its spawn failed), fall through and
        // retry it.
        Some(_) if q.full_pending => {
            if q.running {
                return;
            }
        }
        Some(frame) if q.frames.len() < NILE_MIRROR_QUEUE_CAP => q.frames.push_back(frame),
        Some(_) => {
            q.frames.clear();
            q.full_pending = true;
            q.overflows += 1;
        }
        None => {
            q.frames.clear();
            q.full_pending = true;
        }
    }
    if q.registrant.is_none() {
        q.registrant = Some(shutdown.register(REGISTRANT_NAME));
    }
    if !q.running {
        q.running = true;
        let writer_ctx = ctx.clone();
        let log = ctx.launch.log_sink.clone();
        let token = shutdown.token();
        #[cfg(feature = "testing")]
        let forced_failure = std::mem::take(&mut q.fail_next_spawn);
        #[cfg(not(feature = "testing"))]
        let forced_failure = false;
        let spawned = if forced_failure {
            Err(std::io::Error::other("forced writer spawn failure"))
        } else {
            std::thread::Builder::new()
                .name("nile-mirror".to_string())
                .spawn(move || run_writer(writer_ctx, ui, log, token))
        };
        if spawned.is_err() {
            // No writer: nothing is sent and nothing is held. One full frame is owed, and the next write or
            // `resend_full` retries the spawn and sends it.
            q.running = false;
            q.frames.clear();
            q.full_pending = true;
            q.registrant = None;
        }
    }
}

fn run_writer(
    ctx: NileCtx,
    ui: Arc<dyn EngineUi>,
    log: Arc<dyn LaunchLogSink>,
    token: CancellationToken,
) {
    let shared = ctx.mirror();
    loop {
        let frame = {
            let mut q = shared.lock();
            if token.is_cancelled() {
                // The exit began: nothing more is wanted, and a later write must not register a holder nobody would
                // release.
                q.closed = true;
                q.frames.clear();
                q.full_pending = false;
                q.sending = false;
                q.running = false;
                q.registrant = None;
                shared.idle.notify_all();
                return;
            }
            if let Some(frame) = q.frames.pop_front() {
                q.sending = true;
                Some(frame)
            } else if q.full_pending {
                q.sending = true;
                None
            } else {
                q.sending = false;
                q.running = false;
                q.registrant = None;
                shared.idle.notify_all();
                return;
            }
        };
        let frame = match frame {
            Some(frame) => frame,
            None => {
                // Library lock first, then the queue's (the order `commit` takes them in). Clearing the flag under the
                // library lock means a write after it queues a frame with a higher `rev`.
                let state = ctx.library().lock();
                shared.lock().full_pending = false;
                full_frame(&state, shared.rev.load(Ordering::SeqCst))
            }
        };
        ui.send_shell_frame(NILE_LIBRARY_FRAME_CHANNEL, vec![frame.to_value()]);
        if frame.kind == NileFrameKind::Full {
            // Counts and the rev only, never a title or a path.
            log.general(
                Prefix::Nile,
                Level::Info,
                &format!(
                    "{FULL_FRAME_LOG} rev={} entries={}",
                    frame.rev,
                    frame.entries.len()
                ),
            );
        }
        let mut q = shared.lock();
        q.sending = false;
        if q.frames.is_empty() && !q.full_pending {
            shared.idle.notify_all();
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The one write path
// ---------------------------------------------------------------------------------------------------------

/// Every library writer ends here, with no library lock held: bumps `rev` and queues the frame naming `change`, or does
/// nothing when the write changed nothing. The frame is built from the state as it is under the library lock, so frames are
/// queued in `rev` order and a frame is never older than the write that made it.
pub(crate) fn commit(ctx: &NileCtx, change: Change) {
    if change.is_empty() {
        return;
    }
    let state = ctx.library().lock();
    let rev = ctx.mirror().rev.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(ui) = ctx.ui() else {
        return;
    };
    let frame = frame_of(&state, rev, &change);
    push(ctx, ui, Some(frame));
}

/// The whole library and what rides with it, at one `rev` (`nile_library_snapshot`).
pub fn snapshot(ctx: &NileCtx) -> NileSnapshot {
    let state = ctx.library().lock();
    NileSnapshot {
        rev: ctx.mirror().rev.load(Ordering::SeqCst),
        entries: state.library.values().cloned().collect(),
        installed: all_installed(&state),
    }
}

/// Queues one full frame at the current `rev`, dropping what is queued (it says everything those did). The shell calls it when
/// the sidecar says READY, because a frame sent before the sidecar existed was dropped.
pub fn resend_full(ctx: &NileCtx) {
    let _state = ctx.library().lock();
    if let Some(ui) = ctx.ui() {
        push(ctx, ui, None);
    }
}

/// test seam, 92-REVIEW IN-04: the next writer spawn fails
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn fail_next_writer_spawn(ctx: &NileCtx) {
    ctx.mirror().lock().fail_next_spawn = true;
}

/// Waits until every queued frame has been handed to the UI, or `bound` passes. Returns whether the queue emptied. For tests
/// and for a caller that wants its frames out before it goes on.
pub fn wait_idle(ctx: &NileCtx, bound: Duration) -> bool {
    let deadline = Instant::now() + bound;
    let shared = ctx.mirror();
    let mut q = shared.lock();
    loop {
        if q.frames.is_empty() && !q.full_pending && !q.sending {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let (guard, _) = shared
            .idle
            .wait_timeout(q, deadline - now)
            .unwrap_or_else(|e| e.into_inner());
        q = guard;
    }
}

/// How many frames wait in the queue (not counting one being written).
pub fn queued(ctx: &NileCtx) -> usize {
    ctx.mirror().lock().frames.len()
}

/// Whether the next frame the writer sends is a full one (an overflow or a resend is pending).
pub fn full_pending(ctx: &NileCtx) -> bool {
    ctx.mirror().lock().full_pending
}

/// How many times the queue collapsed to the resend-full flag.
pub fn overflows(ctx: &NileCtx) -> u64 {
    ctx.mirror().lock().overflows
}
