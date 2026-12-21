//! The Epic library's frame feed for the sidecar's read-only mirror (91.1-14, D-23, RESEARCH Pattern 6).
//!
//! The in-memory library ([`crate::ctx::LibraryState`]) has one writer, Rust. Every write goes through
//! [`commit`], which bumps the state's `rev` and queues one `legendaryLibraryChanged` frame
//! ([`LegendaryMirrorFrame`]) naming what the write changed. A write that changed nothing moves nothing and
//! queues nothing. The frame has no reader until 91.1-17 builds the TS mirror on it, and no TS consumer until
//! 91.2; the TS library state and watcher keep running until then.
//!
//! # Frames
//!
//! `{ rev, full, games, installed, removedGames, removedInstalled, allGames? }`:
//! - `games` are whole `LegendaryGameInfo` entries, `installed` are `{ appName, info }` pairs (the installed map's
//!   key and the whole `installed.json` entry), `removed*` are app names;
//! - `allGames`, when present, is the whole account set (a set sent whole needs no merge rule). A full frame
//!   always carries it; an incremental one carries it when the account set changed. The plan named it "only on a
//!   full frame", which would leave a mirror unable to learn a title `loadGamesInAccount` added without a full
//!   frame, so it rides whenever it moved (Rule 2, recorded in the SUMMARY);
//! - `full: true` means the frame is the whole picture and the mirror replaces what it holds.
//!
//! An installed entry that is not a JSON object (an `installed.json` that is an array of strings, the quirk
//! `disk/installed.rs` copies) is left out of frames and the snapshot: the strict schema cannot admit it, and one
//! such entry must not get the whole frame refused. An object entry is projected to the keys legendary writes
//! ([`INSTALLED_INFO_KEYS`]), so a key a later legendary adds cannot get a frame refused either, and a key whose value is
//! `null` (legendary's "unset") is left out, so a null cannot either (91.2-32).
//!
//! # The writer queue (Pitfall 7, D-02 of Phase 89, the Steam analog)
//!
//! Frames are queued under the library lock, so in `rev` order, and written by one thread that holds no library
//! lock while it writes (`send_shell_frame` can block on a pipe whose reader stalled; a blocked write under the lock
//! would stop every library op). The queue holds at most [`LEGENDARY_MIRROR_QUEUE_CAP`] frames. When one more would
//! not fit, the queue is dropped and ONE resend-full flag is set: the writer then builds one full frame from the
//! state as it is when it gets to it (latest wins), and a write made while the flag is set queues nothing, because
//! that frame will say it. The writer holds a `legendary-mirror` shutdown registrant only while frames are queued
//! or being written, drops what is queued when the shutdown token is cancelled, and ends when the queue is empty
//! (the next frame starts it again), so an idle context owns no thread and building one spawns nothing (D-17).
//! A context with no UI (a CLI run) bumps `rev` and queues nothing: nobody is listening. If the writer thread cannot
//! be spawned, what was queued collapses to the resend-full flag, nothing is held, and the next write retries the spawn.
//!
//! Each time the writer hands a FULL frame to the UI it logs one Info line under the `Legendary` prefix,
//! `legendary library mirror: full frame sent rev=<n> games=<n>` ([`FULL_FRAME_LOG`], 91.2-05, D-53): counts only, so
//! the live gate can check there is exactly one full frame after the sidecar's READY line. A delta logs nothing.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Obj};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::ctx::{LegendaryCtx, LibraryState};

/// The sidecar channel every frame goes out on.
pub const LEGENDARY_MIRROR_FRAME_CHANNEL: &str = "legendaryLibraryChanged";

/// The most frames the queue holds before it collapses to one resend-full flag.
pub const LEGENDARY_MIRROR_QUEUE_CAP: usize = 64;

/// The start of the line the writer logs each time it hands a full frame to the UI (91.2-05, D-53); `rev=<n> games=<n>` follows.
pub const FULL_FRAME_LOG: &str = "legendary library mirror: full frame sent";

/// The registrant the writer holds while frames are queued or being written.
const REGISTRANT_NAME: &str = "legendary-mirror";

/// The keys of an installed entry a frame carries: the fields of `InstalledJsonMetadata` (`legendary.ts`) plus
/// nothing else. The TS schema lists the same keys.
pub const INSTALLED_INFO_KEYS: &[&str] = &[
    "app_name",
    "base_urls",
    "can_run_offline",
    "egl_guid",
    "executable",
    "install_path",
    "install_size",
    "install_tags",
    "is_dlc",
    "launch_parameters",
    "manifest_path",
    "needs_verification",
    "platform",
    "prereq_info",
    "requires_ot",
    "save_path",
    "title",
    "version",
];

/// What one library write changed, by app name. Built by each writer and handed to [`commit`].
#[derive(Debug, Default)]
pub(crate) struct Change {
    /// Library entries added or replaced.
    pub games: Vec<String>,
    pub removed_games: Vec<String>,
    /// Installed entries added or replaced.
    pub installed: Vec<String>,
    pub removed_installed: Vec<String>,
    /// The account set gained a name.
    pub all_games: bool,
    /// The write moved things an incremental frame cannot say (the installed map's order): send the whole picture.
    pub full: bool,
}

impl Change {
    fn is_empty(&self) -> bool {
        self.games.is_empty()
            && self.removed_games.is_empty()
            && self.installed.is_empty()
            && self.removed_installed.is_empty()
            && !self.all_games
            && !self.full
    }
}

/// One `legendaryLibraryChanged` frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LegendaryMirrorFrame {
    /// The library's `rev` after the write the frame carries.
    pub rev: u64,
    /// The frame is the whole picture: the mirror replaces what it holds.
    pub full: bool,
    pub games: Vec<Json>,
    /// `(app name, installed entry)`.
    pub installed: Vec<(String, Json)>,
    pub removed_games: Vec<String>,
    pub removed_installed: Vec<String>,
    pub all_games: Option<Vec<String>>,
}

/// An installed pair on the wire.
fn installed_value(app_name: &str, info: &Json) -> Value {
    json!({ "appName": app_name, "info": info.to_value() })
}

impl LegendaryMirrorFrame {
    /// The frame's wire form. `allGames` is absent, not `null`, when the frame does not carry it.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("rev".to_string(), json!(self.rev));
        m.insert("full".to_string(), json!(self.full));
        m.insert(
            "games".to_string(),
            Value::Array(self.games.iter().map(Json::to_value).collect()),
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
        m.insert("removedGames".to_string(), json!(self.removed_games));
        m.insert(
            "removedInstalled".to_string(),
            json!(self.removed_installed),
        );
        if let Some(all) = &self.all_games {
            m.insert("allGames".to_string(), json!(all));
        }
        Value::Object(m)
    }
}

/// What `legendary_library_snapshot` answers: the whole state at one `rev`, in [`LibraryState`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendarySnapshot {
    pub rev: u64,
    pub all_games: Vec<String>,
    pub games: Vec<Json>,
    pub installed: Vec<(String, Json)>,
}

impl LegendarySnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "allGames": self.all_games,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| installed_value(name, info))
                .collect::<Vec<_>>(),
        })
    }
}

/// An installed entry as a frame carries it: an object cut to [`INSTALLED_INFO_KEYS`], else none. A key whose value is
/// `null` is left out: legendary writes `null` for "unset" (`manifest_path` for an install made without an override
/// manifest, `save_path`, `prereq_info`), the same as an absent key. 91.2-32: a null `manifest_path` the strict TS
/// schema did not take got the whole snapshot and every frame refused on v0.15.4, and the Library showed no Epic titles.
/// The state keeps the file as it is; only the wire leaves the nulls out.
fn project_installed(info: &Json) -> Option<Json> {
    let Json::Obj(fields) = info else {
        return None;
    };
    let mut out = Obj::new();
    for (key, value) in fields.iter() {
        if INSTALLED_INFO_KEYS.contains(&key.as_str()) && !matches!(value, Json::Null) {
            out.insert_js(key.clone(), value.clone());
        }
    }
    Some(Json::Obj(out))
}

fn installed_pairs(state: &LibraryState, names: &[String]) -> Vec<(String, Json)> {
    names
        .iter()
        .filter_map(|name| {
            let info = project_installed(state.installed_games.get(name)?)?;
            Some((name.clone(), info))
        })
        .collect()
}

/// The whole picture at the state's current `rev`.
fn full_frame(state: &LibraryState) -> LegendaryMirrorFrame {
    LegendaryMirrorFrame {
        rev: state.rev,
        full: true,
        games: state.library.values().cloned().collect(),
        installed: state
            .installed_games
            .iter()
            .filter_map(|(name, info)| Some((name.clone(), project_installed(info)?)))
            .collect(),
        removed_games: Vec::new(),
        removed_installed: Vec::new(),
        all_games: Some(state.all_games.iter().cloned().collect()),
    }
}

/// The frame a change makes, at the state's `rev` (already bumped).
fn frame_of(state: &LibraryState, change: &Change) -> LegendaryMirrorFrame {
    if change.full {
        return full_frame(state);
    }
    LegendaryMirrorFrame {
        rev: state.rev,
        full: false,
        games: change
            .games
            .iter()
            .filter_map(|name| state.library.get(name).cloned())
            .collect(),
        installed: installed_pairs(state, &change.installed),
        removed_games: change.removed_games.clone(),
        removed_installed: change.removed_installed.clone(),
        all_games: change
            .all_games
            .then(|| state.all_games.iter().cloned().collect()),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The writer queue
// ---------------------------------------------------------------------------------------------------------

struct Queue {
    frames: VecDeque<LegendaryMirrorFrame>,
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

/// The queue every clone of one context shares, with the library it builds full frames from.
pub(crate) struct MirrorShared {
    library: Arc<Mutex<LibraryState>>,
    q: Mutex<Queue>,
    /// Signalled when the queue has emptied and nothing is being written.
    idle: Condvar,
}

impl MirrorShared {
    pub(crate) fn new(library: Arc<Mutex<LibraryState>>) -> MirrorShared {
        MirrorShared {
            library,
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

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.q.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues `frame` (or, over the cap, the resend-full flag) and starts the writer when none is alive. The
    /// caller holds the library lock, so frames are queued in `rev` order.
    fn push(
        self: &Arc<MirrorShared>,
        ui: Arc<dyn EngineUi>,
        log: Arc<dyn LaunchLogSink>,
        shutdown: &Shutdown,
        frame: Option<LegendaryMirrorFrame>,
    ) {
        let mut q = self.lock();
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
            Some(frame) if q.frames.len() < LEGENDARY_MIRROR_QUEUE_CAP => q.frames.push_back(frame),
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
            let shared = Arc::clone(self);
            let token = shutdown.token();
            #[cfg(feature = "testing")]
            let forced_failure = std::mem::take(&mut q.fail_next_spawn);
            #[cfg(not(feature = "testing"))]
            let forced_failure = false;
            let spawned = if forced_failure {
                Err(std::io::Error::other("forced writer spawn failure"))
            } else {
                std::thread::Builder::new()
                    .name("legendary-mirror".to_string())
                    .spawn(move || run_writer(shared, ui, log, token))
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
}

fn run_writer(
    shared: Arc<MirrorShared>,
    ui: Arc<dyn EngineUi>,
    log: Arc<dyn LaunchLogSink>,
    token: CancellationToken,
) {
    loop {
        let frame = {
            let mut q = shared.lock();
            if token.is_cancelled() {
                // The exit began: nothing more is wanted, and a later write must not register a holder nobody
                // would release.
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
                // Library lock first, then the queue's (the order `commit` takes them in). Clearing the flag
                // under the library lock means a write after it queues a frame with a higher `rev`.
                let state = shared.library.lock().unwrap_or_else(|e| e.into_inner());
                shared.lock().full_pending = false;
                full_frame(&state)
            }
        };
        ui.send_shell_frame(LEGENDARY_MIRROR_FRAME_CHANNEL, vec![frame.to_value()]);
        if frame.full {
            // D-53: the gate counts these after the sidecar's READY line. Counts and the rev only, never a title or a path.
            log.general(
                Prefix::Legendary,
                Level::Info,
                &format!(
                    "{FULL_FRAME_LOG} rev={} games={}",
                    frame.rev,
                    frame.games.len()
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

/// Every library writer ends here: bumps `rev` and queues the frame naming `change`, or does nothing when the
/// write changed nothing. The caller holds the library lock (`state` is its guard), so a frame is queued in the
/// order the writes happened.
pub(crate) fn commit(ctx: &LegendaryCtx, state: &mut LibraryState, change: Change) {
    if change.is_empty() {
        return;
    }
    state.rev += 1;
    let Some(ui) = ctx.launch.engine.ui.clone() else {
        return;
    };
    let frame = frame_of(state, &change);
    ctx.mirror().push(
        ui,
        ctx.launch.log_sink.clone(),
        &ctx.launch.engine.shutdown,
        Some(frame),
    );
}

/// Whether `new` is what applying an incremental frame to `old` would leave: the keys both hold keep their
/// relative order, and every key only `new` holds comes after them. Otherwise the order moved and only a full
/// frame can say so.
pub(crate) fn order_survives(old: &[&String], new: &[&String]) -> bool {
    let old_set: HashSet<&String> = old.iter().copied().collect();
    let new_set: HashSet<&String> = new.iter().copied().collect();
    let mut expected: Vec<&String> = old
        .iter()
        .copied()
        .filter(|k| new_set.contains(k))
        .collect();
    expected.extend(new.iter().copied().filter(|k| !old_set.contains(k)));
    expected == new
}

/// The whole library and what rides with it, at one `rev` (`legendary_library_snapshot`).
pub fn snapshot(ctx: &LegendaryCtx) -> LegendarySnapshot {
    let state = ctx.library();
    LegendarySnapshot {
        rev: state.rev,
        all_games: state.all_games.iter().cloned().collect(),
        games: state.library.values().cloned().collect(),
        installed: state
            .installed_games
            .iter()
            .filter_map(|(name, info)| Some((name.clone(), project_installed(info)?)))
            .collect(),
    }
}

/// Queues one full frame at the current `rev`, dropping what is queued (it says everything those did). The shell
/// calls it when the sidecar says READY, because a frame sent before the sidecar existed was dropped.
pub fn resend_full(ctx: &LegendaryCtx) {
    let _state = ctx.library();
    if let Some(ui) = ctx.launch.engine.ui.clone() {
        ctx.mirror().push(
            ui,
            ctx.launch.log_sink.clone(),
            &ctx.launch.engine.shutdown,
            None,
        );
    }
}

/// test seam, 92-REVIEW IN-04: the next writer spawn fails
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn fail_next_writer_spawn(ctx: &LegendaryCtx) {
    ctx.mirror().lock().fail_next_spawn = true;
}

/// Waits until every queued frame has been handed to the UI, or `bound` passes. Returns whether the queue emptied.
/// For tests and for a caller that wants its frames out before it goes on.
pub fn wait_idle(ctx: &LegendaryCtx, bound: Duration) -> bool {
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
pub fn queued(ctx: &LegendaryCtx) -> usize {
    ctx.mirror().lock().frames.len()
}

/// Whether the next frame the writer sends is a full one (an overflow or a resend is pending).
pub fn full_pending(ctx: &LegendaryCtx) -> bool {
    ctx.mirror().lock().full_pending
}

/// How many times the queue collapsed to the resend-full flag.
pub fn overflows(ctx: &LegendaryCtx) -> u64 {
    ctx.mirror().lock().overflows
}
