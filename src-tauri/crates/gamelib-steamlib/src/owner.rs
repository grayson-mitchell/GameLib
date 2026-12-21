//! The owner: entries, one `rev`, and the ordered effect queue (D-03).

use std::collections::{HashSet, VecDeque};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::{global, Registrant, Shutdown};
use gamelib_steampoll::host::Notification;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{Json, Obj};
use indexmap::IndexMap;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use crate::entry::{app_id_of, clamp_entry};
use crate::metadata::rewrite_stale_art;
use crate::persist::{run_coalescer, Persist, PersistClass};
use crate::runs::RunLedger;
use crate::session::SessionFlags;
use crate::updates::{UpdateCache, UpdateState};

/// The OS the install group reports for a native install (`hostInstallPlatform` in the TS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    Mac,
    Linux,
    Windows,
}

impl HostPlatform {
    /// The platform this build runs on.
    pub fn current() -> HostPlatform {
        if cfg!(target_os = "macos") {
            HostPlatform::Mac
        } else if cfg!(target_os = "windows") {
            HostPlatform::Windows
        } else {
            HostPlatform::Linux
        }
    }

    /// The `install.platform` text the frontend matches on.
    pub fn install_label(self) -> &'static str {
        match self {
            HostPlatform::Mac => "Mac",
            HostPlatform::Linux => "linux",
            HostPlatform::Windows => "Windows",
        }
    }
}

/// What a known-fix report does to the shared catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFixOp {
    Add,
    Remove,
}

impl KnownFixOp {
    /// The report's `op` text.
    pub fn as_str(self) -> &'static str {
        match self {
            KnownFixOp::Add => "add",
            KnownFixOp::Remove => "remove",
        }
    }
}

/// One detected-fix report the owner asks the shell to send (Phase 57 detectors). It carries the appId,
/// the key, the op and the detector, and nothing else (T-89-17): whether it leaves the machine is the
/// shell's `shareDetectedFixes` check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFixReport {
    pub app_id: String,
    pub key: &'static str,
    pub op: KnownFixOp,
    pub detector: &'static str,
}

/// What the owner needs from the shell. Effects reach it in order, never under the owner's lock.
pub trait OwnerHost: Send + Sync + 'static {
    /// Emit a webview message on `channel` (`pushGameToLibrary`, `gameStatusUpdate`).
    fn emit_frontend(&self, channel: &str, args: Vec<Value>);
    /// Show a notification.
    fn notify(&self, n: Notification);
    /// Send a one-way frame on `channel` (`steamMacArchVerdict`, which the shell's host takes in process since
    /// 98.3-11; `steamAdoptionState`, which it hands to the steamlaunch slice since 90.2-25): no ack, no retry, no
    /// outbox (D-27).
    fn send_frame(&self, channel: &str, args: Vec<Value>);
    /// Hand the shell a detected-fix report. Fire and forget: the shell gates it on the user's setting.
    fn report_known_fix(&self, report: KnownFixReport);
    /// The OS a native install is reported for.
    fn host_platform(&self) -> HostPlatform {
        HostPlatform::current()
    }
    /// One log line. AppId, field, kind and counts only: never a path, a title or an argument
    /// (T-28-04).
    fn log(&self, line: &str) {
        eprintln!("gamelib-steamlib: {line}");
    }
}

/// What `steamlib_snapshot` answers: the whole library and what rides with it, at one `rev`.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub rev: u64,
    /// Every entry, in order.
    pub games: Vec<Json>,
    pub synced_at: Option<u64>,
    pub bridge_failed: Vec<String>,
    /// Every update state the owner holds, by appId.
    pub updates: Vec<UpdateState>,
}

impl Snapshot {
    /// The snapshot's wire form. `syncedAt` is `null` when no Refresh is recorded. Entries travel as
    /// `serde_json::Value`, so the key order inside one entry is by key; the order of `games` is kept.
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "syncedAt": self.synced_at,
            "bridgeFailed": self.bridge_failed,
            "updates": self.updates,
        })
    }
}

/// What an op reports: the owner's `rev` after it, and the entry it left (read-your-writes).
#[derive(Debug, Clone, PartialEq)]
pub struct OpReply {
    pub rev: u64,
    /// `None` when the op named an entry the owner does not hold (it never fabricates one).
    pub entry: Option<Json>,
}

/// One thing to deliver once the lock is released.
pub(crate) enum Effect {
    Emit {
        channel: &'static str,
        args: Vec<Value>,
    },
    Notify(Notification),
    /// A one-way frame to the sidecar.
    Frame {
        channel: &'static str,
        args: Vec<Value>,
    },
    KnownFix(KnownFixReport),
}

pub(crate) struct Slot {
    pub(crate) entry: Json,
    /// The owner `rev` of the op that last wrote this entry.
    pub(crate) rev: u64,
}

/// Bounds the (appId, field) pairs remembered for the one-line-per-pair truncation log.
const CLAMP_LOG_CAP: usize = 4_096;

pub(crate) struct State {
    /// Insertion order is the order `games` is written in.
    pub(crate) entries: IndexMap<String, Slot>,
    pub(crate) rev: u64,
    /// The last Refresh time, as `steam_sync.json` holds it.
    pub(crate) synced_at: Option<u64>,
    pub(crate) effects: VecDeque<Effect>,
    /// Some thread is delivering `effects` right now.
    pub(crate) draining: bool,
    /// Bumped by every change that has to reach the disk; the file is current when it equals
    /// `persisted_gen`. The sync stamp has its own pair.
    pub(crate) change_gen: u64,
    pub(crate) persisted_gen: u64,
    pub(crate) sync_gen: u64,
    pub(crate) sync_persisted_gen: u64,
    /// Held while a write is pending (D-12): the exit waits for it.
    pub(crate) pending: Option<Registrant>,
    /// Error kinds already logged since the last successful write.
    pub(crate) failure_logged: HashSet<io::ErrorKind>,
    /// (appId, field) pairs already logged as truncated.
    pub(crate) clamp_logged: HashSet<(String, String)>,
    /// Writes that put bytes on disk.
    pub(crate) writes: u64,
    /// The native in-flight flags and the bridge-failed set (D-26).
    pub(crate) session: SessionFlags,
    /// The current run of every app, and the rule that a status only moves its run forward (D-11).
    pub(crate) runs: RunLedger,
    /// The update-state cache and the estimates (D-03 group 3, D-24).
    pub(crate) updates: UpdateCache,
}

pub(crate) struct Inner {
    pub(crate) state: Mutex<State>,
    pub(crate) host: Arc<dyn OwnerHost>,
    pub(crate) persist: Persist,
    pub(crate) shutdown: Shutdown,
    /// The runtime the owner was opened on: the async ops (`reconcile`) are driven from it.
    pub(crate) handle: Handle,
    /// Held by a Mac arch verdict and by the known-fix seed from their metadata read to their return, so
    /// two verdicts for one app cannot both find the arch unsettled (quick 261204-9na), and a seed cannot
    /// write over a verdict that landed after the TS's read (quick 261204-bjv). Taken before `state`, never
    /// while `state` is held.
    pub(crate) mac_arch_op: Mutex<()>,
}

impl Inner {
    /// Poison-tolerant: a panic in one op must not wedge the library for the rest of the session.
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Inner {
    /// The metadata half of the art-URL migration, and the dirty mark for the library half already
    /// applied to the entries. Nothing is pushed: the renderer hydrates from the store.
    fn migrate_stale_art(&self, rewrote_library: bool) {
        match &self.persist.metadata {
            Some(meta) => {
                let mut failed = 0usize;
                for (app_id, entry) in meta.entries() {
                    let new = match entry.get("art_square") {
                        Some(Json::Str(url)) => rewrite_stale_art(url),
                        _ => None,
                    };
                    if let Some(new) = new {
                        if meta
                            .set_subkey(&app_id, "art_square", Json::Str(new))
                            .is_err()
                        {
                            failed += 1;
                        }
                    }
                }
                if failed > 0 {
                    self.host.log(&format!(
                        "art-URL migration could not rewrite {failed} steam_metadata entries"
                    ));
                }
            }
            None => self
                .host
                .log("steam_metadata is not readable; its art-URL migration was skipped"),
        }
        if rewrote_library {
            let mut st = self.lock();
            self.mark_library_changed(&mut st, PersistClass::Coalesced);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Lets an idle coalescer see its `Weak` is gone and end.
        self.persist.wake.notify_one();
    }
}

/// The Steam library owner. Cheap to clone: every clone is the same owner.
#[derive(Clone)]
pub struct Owner {
    pub(crate) inner: Arc<Inner>,
}

/// Clears `draining` if the drainer unwinds, so one panicking host call cannot stop every later effect.
struct DrainGuard<'a> {
    inner: &'a Inner,
    done: bool,
}

impl Drop for DrainGuard<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.inner.lock().draining = false;
        }
    }
}

impl Owner {
    /// Opens `steam_library` and `steam_sync` under `user_data`, loads `games` into the entries and
    /// spawns the persistence coalescer on `handle`. A missing file is an empty library; a file that is
    /// not a JSON object is `InvalidData` and is never overwritten. Pending writes register with
    /// `gamelib_core::shutdown::global()`.
    pub fn open(
        host: Arc<StoreHost>,
        user_data: &Path,
        clock: Arc<dyn Clock>,
        owner_host: Arc<dyn OwnerHost>,
        handle: Handle,
    ) -> io::Result<Owner> {
        Owner::open_with_shutdown(host, user_data, clock, owner_host, handle, global().clone())
    }

    /// [`Owner::open`] against an explicit shutdown registry (the tests give each owner its own, so
    /// cancelling one never reaches another).
    pub fn open_with_shutdown(
        host: Arc<StoreHost>,
        user_data: &Path,
        clock: Arc<dyn Clock>,
        owner_host: Arc<dyn OwnerHost>,
        handle: Handle,
        shutdown: Shutdown,
    ) -> io::Result<Owner> {
        let persist = Persist::open(&host, user_data, clock)?;
        Owner::open_over(persist, owner_host, handle, shutdown)
    }

    /// An owner for a `steam_library` (or `steam_sync`) file that is not a readable store: it starts
    /// with an empty library, serves and changes it in memory, and writes nothing, so the file on disk is
    /// never overwritten. The shell opens this when [`Owner::open`] answers `InvalidData`; the next boot
    /// over a repaired file opens normally.
    pub fn open_read_only(
        clock: Arc<dyn Clock>,
        owner_host: Arc<dyn OwnerHost>,
        handle: Handle,
        shutdown: Shutdown,
    ) -> io::Result<Owner> {
        // A location nothing is ever written to (the inert persist refuses every write), on a host of
        // its own, so the shared host never holds an entry for it.
        let scratch =
            std::env::temp_dir().join(format!("gamelib-steamlib-read-only-{}", std::process::id()));
        let persist = Persist::open_inert(&StoreHost::new(), &scratch, clock)?;
        Owner::open_over(persist, owner_host, handle, shutdown)
    }

    fn open_over(
        persist: Persist,
        owner_host: Arc<dyn OwnerHost>,
        handle: Handle,
        shutdown: Shutdown,
    ) -> io::Result<Owner> {
        let mut entries: IndexMap<String, Slot> = IndexMap::new();
        if let Some(Json::Arr(items)) = persist.library.get_opt("games") {
            for item in items {
                // A stored item with no appId cannot be addressed; the TS Map load dropped it too.
                let Some(app_id) = app_id_of(&item).map(str::to_string) else {
                    continue;
                };
                if !matches!(item, Json::Obj(_)) {
                    continue;
                }
                // A repeated appId keeps its first position and its last value, as a Map does.
                entries.insert(
                    app_id,
                    Slot {
                        entry: item,
                        rev: 0,
                    },
                );
            }
        }
        // D-13: the idempotent art-URL migration (`migrateStaleArtUrls`) runs on what the store holds,
        // before the first read is served, and persists without a push.
        let mut rewrote_library = false;
        for slot in entries.values_mut() {
            if let Json::Obj(o) = &mut slot.entry {
                let new = match o.get("art_square") {
                    Some(Json::Str(url)) => rewrite_stale_art(url),
                    _ => None,
                };
                if let Some(new) = new {
                    o.insert_js("art_square", Json::Str(new));
                    rewrote_library = true;
                }
            }
        }
        let synced_at = persist
            .sync
            .get_opt("syncedAt")
            .and_then(|j| j.as_f64())
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|f| f as u64);
        let state = State {
            entries,
            rev: 0,
            synced_at,
            effects: VecDeque::new(),
            draining: false,
            change_gen: 0,
            persisted_gen: 0,
            sync_gen: 0,
            sync_persisted_gen: 0,
            pending: None,
            failure_logged: HashSet::new(),
            clamp_logged: HashSet::new(),
            writes: 0,
            session: SessionFlags::new(),
            runs: RunLedger::new(),
            updates: UpdateCache::new(),
        };
        let wake = persist.wake.clone();
        let inner = Arc::new(Inner {
            state: Mutex::new(state),
            host: owner_host,
            persist,
            shutdown: shutdown.clone(),
            handle: handle.clone(),
            mac_arch_op: Mutex::new(()),
        });
        inner.migrate_stale_art(rewrote_library);
        handle.spawn(run_coalescer(
            Arc::downgrade(&inner),
            wake,
            shutdown.token(),
        ));
        Ok(Owner { inner })
    }

    /// The entry for `app_id`.
    pub fn get(&self, app_id: &str) -> Option<Json> {
        self.inner
            .lock()
            .entries
            .get(app_id)
            .map(|s| s.entry.clone())
    }

    /// Every entry, in library order, as copies. The lock is held only for the copy: nothing is awaited and no file is read
    /// under it (T-92.2-49), so a census never stalls a poll or a write behind it.
    pub fn entries(&self) -> Vec<Json> {
        self.inner
            .lock()
            .entries
            .values()
            .map(|slot| slot.entry.clone())
            .collect()
    }

    /// The runtime this owner was opened on.
    pub fn runtime_handle(&self) -> Handle {
        self.inner.handle.clone()
    }

    /// The whole library and what rides with it, at one `rev` (`steamlib_snapshot`).
    pub fn snapshot(&self) -> Snapshot {
        let st = self.inner.lock();
        Snapshot {
            rev: st.rev,
            games: st.entries.values().map(|s| s.entry.clone()).collect(),
            synced_at: st.synced_at,
            bridge_failed: st.session.bridge_failed_ids(),
            updates: st.updates.states(),
        }
    }

    /// The owner's `rev`: it rises with every change.
    pub fn rev(&self) -> u64 {
        self.inner.lock().rev
    }

    pub fn len(&self) -> usize {
        self.inner.lock().entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The last Refresh time, if one is recorded.
    pub fn synced_at(&self) -> Option<u64> {
        self.inner.lock().synced_at
    }

    /// The OS a native install is reported for.
    pub fn host_platform(&self) -> HostPlatform {
        self.inner.host.host_platform()
    }

    /// How many writes have put bytes on disk (diagnostics and the persistence tests).
    pub fn persist_writes(&self) -> u64 {
        self.inner.lock().writes
    }

    /// Whether a change is waiting for a write.
    pub fn is_dirty(&self) -> bool {
        self.inner.is_dirty()
    }

    /// Queues a frontend emit behind every effect already queued (the polls emit `gameStatusUpdate`
    /// after the state it follows has been pushed, D-05).
    pub fn emit(&self, channel: &'static str, args: Vec<Value>) {
        self.inner
            .lock()
            .effects
            .push_back(Effect::Emit { channel, args });
        self.kick();
    }

    /// Queues a notification in the same order.
    pub fn notify(&self, n: Notification) {
        self.inner.lock().effects.push_back(Effect::Notify(n));
        self.kick();
    }

    /// Queues a one-way frame for the host in the same order (a frame follows the push it explains).
    pub fn send_frame(&self, channel: &'static str, args: Vec<Value>) {
        self.inner
            .lock()
            .effects
            .push_back(Effect::Frame { channel, args });
        self.kick();
    }

    /// Queues a detected-fix report in the same order (a report follows the push of the entry that
    /// proved it).
    pub fn report_known_fix(&self, report: KnownFixReport) {
        self.inner
            .lock()
            .effects
            .push_back(Effect::KnownFix(report));
        self.kick();
    }

    /// Records the time of a Refresh. Persisted with the next write, as `steam_sync.json`'s `syncedAt`.
    pub fn set_synced_at(&self, ms: u64) {
        let mut st = self.inner.lock();
        st.synced_at = Some(ms);
        self.inner.mark_sync_changed(&mut st);
    }

    /// Replaces the whole library, in order, as `library.clear()` followed by a `set` per entry does
    /// (Refresh, and the reconcile that restores a library). Every string is truncated to the entry
    /// bound. Nothing is pushed. An entry that is not an object or has no appId is dropped.
    pub fn replace_entries(&self, games: Vec<Json>, class: PersistClass) -> OpReply {
        let mut to_log = Vec::new();
        let reply = {
            let mut st = self.inner.lock();
            st.rev += 1;
            let rev = st.rev;
            let mut next: IndexMap<String, Slot> = IndexMap::with_capacity(games.len());
            for mut game in games {
                let Some(app_id) = app_id_of(&game).map(str::to_string) else {
                    continue;
                };
                if !matches!(game, Json::Obj(_)) {
                    continue;
                }
                let cut = clamp_entry(&mut game);
                Self::note_clamped(&mut st, &app_id, cut, &mut to_log);
                // An entry whose value did not change keeps the rev it had.
                let kept = st
                    .entries
                    .get(&app_id)
                    .filter(|old| old.entry == game)
                    .map(|old| old.rev);
                next.insert(
                    app_id,
                    Slot {
                        entry: game,
                        rev: kept.unwrap_or(rev),
                    },
                );
            }
            st.entries = next;
            self.inner.mark_library_changed(&mut st, class);
            OpReply { rev, entry: None }
        };
        self.after_op(class, to_log);
        reply
    }

    /// Writes what is pending now, and says whether it finished within `bound` (the exit drain's
    /// entry, handed its share of `ExitBudget::DEFAULT`). The write runs on its own thread so a bound
    /// that is short, or zero, returns at once; the write then still lands (the pending registrant is
    /// held until it does).
    pub fn flush(&self, bound: Duration) -> bool {
        if !self.inner.is_dirty() {
            return true;
        }
        let inner = self.inner.clone();
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        let spawned = std::thread::Builder::new()
            .name("steamlib-flush".to_string())
            .spawn(move || {
                let _ = tx.send(inner.write_logged());
            });
        if spawned.is_err() {
            return false;
        }
        rx.recv_timeout(bound).unwrap_or(false)
    }

    /// Edits an existing entry under the lock, pushes it, and persists per `class`. An absent entry is
    /// left absent (the owner never fabricates one): no change, no push; `extra` effects are still
    /// queued (the TS `gameStatusUpdate` of a bridge uninstall goes out either way).
    pub(crate) fn edit_existing(
        &self,
        app_id: &str,
        class: PersistClass,
        extra: Vec<Effect>,
        edit: impl FnOnce(&mut Obj),
    ) -> OpReply {
        self.edit_existing_when(app_id, class, extra, |entry| {
            edit(entry);
            true
        })
    }

    /// [`Owner::edit_existing`] for an op that may find nothing to do: `edit` returns whether it changed
    /// the entry. When it did not, the entry is not touched, `rev` does not move, nothing is pushed and
    /// nothing is persisted, and the reply carries the entry as it is (the TS no-op guards, such as the
    /// breadcrumb clear that returns before it re-persists the whole library).
    pub(crate) fn edit_existing_when(
        &self,
        app_id: &str,
        class: PersistClass,
        extra: Vec<Effect>,
        edit: impl FnOnce(&mut Obj) -> bool,
    ) -> OpReply {
        let mut to_log = Vec::new();
        let reply = {
            let mut st = self.inner.lock();
            let current = st.entries.get(app_id).map(|s| s.entry.clone());
            let reply = match current {
                Some(mut next) => {
                    let changed = match &mut next {
                        Json::Obj(o) => edit(o),
                        _ => false,
                    };
                    if changed {
                        let cut = clamp_entry(&mut next);
                        Self::note_clamped(&mut st, app_id, cut, &mut to_log);
                        st.rev += 1;
                        let rev = st.rev;
                        if let Some(slot) = st.entries.get_mut(app_id) {
                            slot.entry = next.clone();
                            slot.rev = rev;
                        }
                        st.effects.push_back(Effect::Emit {
                            channel: "pushGameToLibrary",
                            args: vec![next.to_value()],
                        });
                        self.inner.mark_library_changed(&mut st, class);
                        OpReply {
                            rev,
                            entry: Some(next),
                        }
                    } else {
                        OpReply {
                            rev: st.rev,
                            entry: Some(next),
                        }
                    }
                }
                None => OpReply {
                    rev: st.rev,
                    entry: None,
                },
            };
            st.effects.extend(extra);
            reply
        };
        self.after_op(class, to_log);
        reply
    }

    /// Records which truncations are new, for one log line per (appId, field).
    pub(crate) fn note_clamped(
        st: &mut State,
        app_id: &str,
        fields: Vec<String>,
        to_log: &mut Vec<String>,
    ) {
        for field in fields {
            if st.clamp_logged.len() >= CLAMP_LOG_CAP {
                st.clamp_logged.clear();
            }
            if st.clamp_logged.insert((app_id.to_string(), field.clone())) {
                to_log.push(format!(
                    "string over the entry bound truncated app {app_id} field {field}"
                ));
            }
        }
    }

    /// What follows an op once the lock is released: the log lines, the `Immediate` write (persist
    /// first, push after, as the TS persistAndPush does), then the queued effects.
    ///
    /// A `Coalesced` change writes before the op returns too when the shutdown token is cancelled: the
    /// coalescer ends with the token, while a source of changes can live until the children
    /// stage of the exit, so a late change would mark the store dirty, hold `steamlib-persist` and have
    /// nobody to write it. The exit would wait out the whole drain budget and lose the bytes. The change is
    /// marked before this check, so a token cancelled after it still has the coalescer's last write ahead
    /// of it; the write goes through `write_logged`, so a store that cannot be written releases the
    /// registrant as it does for every write.
    pub(crate) fn after_op(&self, class: PersistClass, to_log: Vec<String>) {
        for line in to_log {
            self.inner.host.log(&line);
        }
        if class == PersistClass::Immediate
            || (class == PersistClass::Coalesced && self.inner.shutdown.token().is_cancelled())
        {
            self.inner.write_logged();
        }
        self.kick();
    }

    /// Delivers queued effects in order, on the calling thread, unless another thread already is.
    pub(crate) fn kick(&self) {
        {
            let mut st = self.inner.lock();
            if st.draining || st.effects.is_empty() {
                return;
            }
            st.draining = true;
        }
        let mut guard = DrainGuard {
            inner: &self.inner,
            done: false,
        };
        loop {
            let effect = {
                let mut st = self.inner.lock();
                match st.effects.pop_front() {
                    Some(effect) => effect,
                    None => {
                        st.draining = false;
                        guard.done = true;
                        return;
                    }
                }
            };
            match effect {
                Effect::Emit { channel, args } => self.inner.host.emit_frontend(channel, args),
                Effect::Notify(n) => self.inner.host.notify(n),
                Effect::Frame { channel, args } => self.inner.host.send_frame(channel, args),
                Effect::KnownFix(report) => self.inner.host.report_known_fix(report),
            }
        }
    }
}
