//! The GOG library's frame feed for the sidecar's read-only mirror (92-18, D-14, RESEARCH Headline 5).
//!
//! The in-memory library ([`crate::library::LibraryInner`]) has one writer, Rust. Every write goes through [`commit`], which
//! bumps `rev` and queues one `gogLibraryChanged` frame ([`GogMirrorFrame`]) naming what the write changed. A write that changed
//! nothing moves nothing and queues nothing. The frame has no reader until 92.1 builds the TS `GogLibraryMirror` on it (which
//! replaces the `gog_library` and `gogInstalledGamesStore` cells); the TS library state keeps running until then.
//!
//! # Frames
//!
//! `{ rev, full, games, installed, removedGames, removedInstalled }`:
//! - `games` are whole `GogGameInfo` entries **as a read answers them**: the installed overlay is computed when the frame is
//!   built, never stored, so a frame and a read agree. `installed` are `{ appName, info }` pairs (the installed map's key and the
//!   whole `installed.json` entry), `removed*` are app names;
//! - `full: true` means the frame is the whole picture and the mirror replaces what it holds.
//!
//! `missingInstallFolders` (D-09) is the app names of the installed games whose install folder is not on disk, the whole set:
//! a full frame and the snapshot always carry it, an incremental frame carries it when the set moved.
//!
//! An installed entry that is not a JSON object is left out of frames and the snapshot (the strict mirror schema cannot admit it,
//! and one such entry must not get the whole frame refused).
//!
//! # The writer queue (Pitfall 7, D-02 of Phase 89, the Steam analog)
//!
//! Frames are queued under the library lock, so in `rev` order, and written by one thread that holds no library lock while it
//! writes (`send_shell_frame` can block on a pipe whose reader stalled; a blocked write under the lock would stop every library
//! op). The queue holds at most [`GOG_MIRROR_QUEUE_CAP`] frames. When one more would not fit, the queue is dropped and ONE
//! resend-full flag is set: the writer then builds one full frame from the state as it is when it gets to it (latest wins), and a
//! write made while the flag is set queues nothing, because that frame will say it. The writer holds a `gog-mirror` shutdown
//! registrant only while frames are queued or being written, drops what is queued when the shutdown token is cancelled, and ends
//! when the queue is empty (the next frame starts it again), so an idle context owns no thread and building one spawns nothing
//! (D-17). A context with no UI (a CLI run) bumps `rev` and queues nothing: nobody is listening. If the writer thread cannot be
//! spawned, what was queued collapses to the resend-full flag, nothing is held, and the next write retries the spawn.
//!
//! Each time the writer hands a FULL frame to the UI it logs one Info line under the `Gog` prefix,
//! `gog library mirror: full frame sent rev=<n> games=<n>` ([`FULL_FRAME_LOG`]): counts only, so the live gate can check there is
//! exactly one full frame after the sidecar's READY line. A delta logs nothing.

use std::collections::{HashSet, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::Registrant;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::ctx::GogCtx;
use crate::library::LibraryInner;

/// The sidecar channel every frame goes out on.
pub const GOG_MIRROR_FRAME_CHANNEL: &str = "gogLibraryChanged";

/// The most frames the queue holds before it collapses to one resend-full flag.
pub const GOG_MIRROR_QUEUE_CAP: usize = 64;

/// The start of the line the writer logs each time it hands a full frame to the UI; `rev=<n> games=<n>` follows.
pub const FULL_FRAME_LOG: &str = "gog library mirror: full frame sent";

/// The registrant the writer holds while frames are queued or being written.
const REGISTRANT_NAME: &str = "gog-mirror";

/// What one library write changed, by app name. Built by each writer and handed to [`commit`].
#[derive(Debug, Default)]
pub(crate) struct Change {
    /// Library entries added or replaced (and library entries whose installed overlay moved).
    pub games: Vec<String>,
    pub removed_games: Vec<String>,
    /// Installed entries added or replaced.
    pub installed: Vec<String>,
    pub removed_installed: Vec<String>,
    /// D-09: the set of installed games whose folder is missing changed, so the frame carries it.
    pub missing: bool,
    /// The write moved things an incremental frame cannot say (the installed map's order): send the whole picture.
    pub full: bool,
}

fn push_unique(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|n| n == name) {
        list.push(name.to_string());
    }
}

impl Change {
    pub(crate) fn game(&mut self, name: &str) {
        push_unique(&mut self.games, name);
    }

    pub(crate) fn installed(&mut self, name: &str) {
        push_unique(&mut self.installed, name);
    }

    pub(crate) fn removed_installed(&mut self, name: &str) {
        push_unique(&mut self.removed_installed, name);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.games.is_empty()
            && self.removed_games.is_empty()
            && self.installed.is_empty()
            && self.removed_installed.is_empty()
            && !self.missing
            && !self.full
    }
}

/// One `gogLibraryChanged` frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GogMirrorFrame {
    /// The library's `rev` after the write the frame carries.
    pub rev: u64,
    /// The frame is the whole picture: the mirror replaces what it holds.
    pub full: bool,
    pub games: Vec<Json>,
    /// `(app name, installed entry)`.
    pub installed: Vec<(String, Json)>,
    pub removed_games: Vec<String>,
    pub removed_installed: Vec<String>,
    /// D-09: the app names of the installed games whose folder is missing, the whole set. A full frame always carries it; an
    /// incremental one carries it when the set moved.
    pub missing_install_folders: Option<Vec<String>>,
}

/// An installed pair on the wire.
fn installed_value(app_name: &str, info: &Json) -> Value {
    json!({ "appName": app_name, "info": info.to_value() })
}

impl GogMirrorFrame {
    /// The frame's wire form.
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
        if let Some(missing) = &self.missing_install_folders {
            m.insert("missingInstallFolders".to_string(), json!(missing));
        }
        Value::Object(m)
    }
}

/// What `gog_library_snapshot` answers: the whole state at one `rev`, in [`LibraryInner`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct GogSnapshot {
    pub rev: u64,
    pub games: Vec<Json>,
    pub installed: Vec<(String, Json)>,
    /// D-09: the installed games whose install folder is not on disk.
    pub missing_install_folders: Vec<String>,
}

impl GogSnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| installed_value(name, info))
                .collect::<Vec<_>>(),
            "missingInstallFolders": self.missing_install_folders,
        })
    }
}

/// An installed entry as a frame carries it: an object as the file has it, anything else none.
fn installed_entry(info: &Json) -> Option<Json> {
    matches!(info, Json::Obj(_)).then(|| info.clone())
}

fn installed_pairs(state: &LibraryInner, names: &[String]) -> Vec<(String, Json)> {
    names
        .iter()
        .filter_map(|name| {
            let info = installed_entry(state.installed_games.get(name)?)?;
            Some((name.clone(), info))
        })
        .collect()
}

/// The whole picture at the state's current `rev`.
fn full_frame(state: &LibraryInner) -> GogMirrorFrame {
    GogMirrorFrame {
        rev: state.rev,
        full: true,
        games: state.games_overlaid(),
        installed: state
            .installed_games
            .iter()
            .filter_map(|(name, info)| Some((name.clone(), installed_entry(info)?)))
            .collect(),
        removed_games: Vec::new(),
        removed_installed: Vec::new(),
        missing_install_folders: Some(state.missing.iter().cloned().collect()),
    }
}

/// The frame a change makes, at the state's `rev` (already bumped).
fn frame_of(state: &LibraryInner, change: &Change) -> GogMirrorFrame {
    if change.full {
        return full_frame(state);
    }
    GogMirrorFrame {
        rev: state.rev,
        full: false,
        games: change
            .games
            .iter()
            .filter_map(|name| state.game_overlaid(name))
            .collect(),
        installed: installed_pairs(state, &change.installed),
        removed_games: change.removed_games.clone(),
        removed_installed: change.removed_installed.clone(),
        missing_install_folders: change
            .missing
            .then(|| state.missing.iter().cloned().collect()),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The writer queue
// ---------------------------------------------------------------------------------------------------------

struct Queue {
    frames: VecDeque<GogMirrorFrame>,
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

/// The queue every clone of one context shares.
pub struct MirrorState {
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
fn push(ctx: &GogCtx, ui: std::sync::Arc<dyn EngineUi>, frame: Option<GogMirrorFrame>) {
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
        Some(frame) if q.frames.len() < GOG_MIRROR_QUEUE_CAP => q.frames.push_back(frame),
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
                .name("gog-mirror".to_string())
                .spawn(move || run_writer(writer_ctx, ui, log, token))
        };
        if spawned.is_err() {
            // No writer: nothing is sent and nothing is held. One full frame is owed, and the next write or `resend_full`
            // retries the spawn and sends it.
            q.running = false;
            q.frames.clear();
            q.full_pending = true;
            q.registrant = None;
        }
    }
}

fn run_writer(
    ctx: GogCtx,
    ui: std::sync::Arc<dyn EngineUi>,
    log: std::sync::Arc<dyn LaunchLogSink>,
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
                full_frame(&state)
            }
        };
        ui.send_shell_frame(GOG_MIRROR_FRAME_CHANNEL, vec![frame.to_value()]);
        if frame.full {
            // The gate counts these after the sidecar's READY line. Counts and the rev only, never a title or a path.
            log.general(
                Prefix::Gog,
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

/// Every library writer ends here: bumps `rev` and queues the frame naming `change`, or does nothing when the write changed
/// nothing. The caller holds the library lock (`state` is its guard), so a frame is queued in the order the writes happened.
pub(crate) fn commit(ctx: &GogCtx, state: &mut LibraryInner, change: Change) {
    if change.is_empty() {
        return;
    }
    state.rev += 1;
    let Some(ui) = ctx.ui() else {
        return;
    };
    let frame = frame_of(state, &change);
    push(ctx, ui, Some(frame));
}

/// Whether `new` is what applying an incremental frame to `old` would leave: the keys both hold keep their relative order, and
/// every key only `new` holds comes after them. Otherwise the order moved and only a full frame can say so.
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

/// The whole library and what rides with it, at one `rev` (`gog_library_snapshot`).
pub fn snapshot(ctx: &GogCtx) -> GogSnapshot {
    let state = ctx.library().lock();
    GogSnapshot {
        rev: state.rev,
        games: state.games_overlaid(),
        installed: state
            .installed_games
            .iter()
            .filter_map(|(name, info)| Some((name.clone(), installed_entry(info)?)))
            .collect(),
        missing_install_folders: state.missing.iter().cloned().collect(),
    }
}

/// Queues one full frame at the current `rev`, dropping what is queued (it says everything those did). The shell calls it when
/// the sidecar says READY, because a frame sent before the sidecar existed was dropped.
pub fn resend_full(ctx: &GogCtx) {
    let _state = ctx.library().lock();
    if let Some(ui) = ctx.ui() {
        push(ctx, ui, None);
    }
}

/// test seam, 92-REVIEW IN-04: the next writer spawn fails
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn fail_next_writer_spawn(ctx: &GogCtx) {
    ctx.mirror().lock().fail_next_spawn = true;
}

/// Waits until every queued frame has been handed to the UI, or `bound` passes. Returns whether the queue emptied. For tests and
/// for a caller that wants its frames out before it goes on.
pub fn wait_idle(ctx: &GogCtx, bound: Duration) -> bool {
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
pub fn queued(ctx: &GogCtx) -> usize {
    ctx.mirror().lock().frames.len()
}

/// Whether the next frame the writer sends is a full one (an overflow or a resend is pending).
pub fn full_pending(ctx: &GogCtx) -> bool {
    ctx.mirror().lock().full_pending
}

/// How many times the queue collapsed to the resend-full flag.
pub fn overflows(ctx: &GogCtx) -> u64 {
    ctx.mirror().lock().overflows
}
