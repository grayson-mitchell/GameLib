//! The owner: entries, one `rev`, and the ordered effect queue (D-03).

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::clock::Clock;
use gamelib_steampoll::host::Notification;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{Json, Obj};
use indexmap::IndexMap;
use serde_json::Value;
use tokio::runtime::Handle;

use crate::entry::app_id_of;
use crate::persist::{Persist, PersistClass};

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

/// What the owner needs from the shell. Effects reach it in order, never under the owner's lock.
pub trait OwnerHost: Send + Sync + 'static {
    /// Emit a webview message on `channel` (`pushGameToLibrary`, `gameStatusUpdate`).
    fn emit_frontend(&self, channel: &str, args: Vec<Value>);
    /// Show a notification.
    fn notify(&self, n: Notification);
    /// The OS a native install is reported for.
    fn host_platform(&self) -> HostPlatform {
        HostPlatform::current()
    }
    /// One log line. AppId, kind and counts only: never a path, a title or an argument (T-28-04).
    fn log(&self, line: &str) {
        eprintln!("gamelib-steamlib: {line}");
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
}

pub(crate) struct Slot {
    pub(crate) entry: Json,
    /// The owner `rev` of the op that last wrote this entry.
    pub(crate) rev: u64,
}

pub(crate) struct State {
    /// Insertion order is the order `games` is written in.
    pub(crate) entries: IndexMap<String, Slot>,
    pub(crate) rev: u64,
    pub(crate) effects: VecDeque<Effect>,
    /// Some thread is delivering `effects` right now.
    pub(crate) draining: bool,
    /// Bumped by every change that has to reach the disk; the file is current when it equals
    /// `persisted_gen`.
    pub(crate) change_gen: u64,
    pub(crate) persisted_gen: u64,
}

pub(crate) struct Inner {
    pub(crate) state: Mutex<State>,
    pub(crate) host: Arc<dyn OwnerHost>,
    pub(crate) persist: Persist,
    #[allow(dead_code)] // the coalescer of the persistence task is spawned on it
    pub(crate) handle: Handle,
}

impl Inner {
    /// Poison-tolerant: a panic in one op must not wedge the library for the rest of the session.
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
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
    /// Opens `steam_library` under `user_data` and loads `games` into the entries. A missing file is an
    /// empty library; a file that is not a JSON object is `InvalidData` and is never overwritten.
    pub fn open(
        host: Arc<StoreHost>,
        user_data: &Path,
        clock: Arc<dyn Clock>,
        owner_host: Arc<dyn OwnerHost>,
        handle: Handle,
    ) -> io::Result<Owner> {
        let persist = Persist::open(&host, user_data, clock)?;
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
        let state = State {
            entries,
            rev: 0,
            effects: VecDeque::new(),
            draining: false,
            change_gen: 0,
            persisted_gen: 0,
        };
        Ok(Owner {
            inner: Arc::new(Inner {
                state: Mutex::new(state),
                host: owner_host,
                persist,
                handle,
            }),
        })
    }

    /// The entry for `app_id`.
    pub fn get(&self, app_id: &str) -> Option<Json> {
        self.inner
            .lock()
            .entries
            .get(app_id)
            .map(|s| s.entry.clone())
    }

    /// Every entry in order, and the `rev` they were read at.
    pub fn snapshot(&self) -> (Vec<Json>, u64) {
        let st = self.inner.lock();
        (
            st.entries.values().map(|s| s.entry.clone()).collect(),
            st.rev,
        )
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

    /// The OS a native install is reported for.
    pub fn host_platform(&self) -> HostPlatform {
        self.inner.host.host_platform()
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

    /// Writes what is pending now. Task 1 of 89-07 writes straight away; the persistence task bounds it.
    pub fn flush(&self) -> io::Result<()> {
        self.inner.write_now().map(|_| ())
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
        let reply = {
            let mut st = self.inner.lock();
            let current = st.entries.get(app_id).map(|s| s.entry.clone());
            let reply = match current {
                Some(mut next) => {
                    if let Json::Obj(o) = &mut next {
                        edit(o);
                    }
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
                    if class != PersistClass::Skip {
                        st.change_gen += 1;
                    }
                    OpReply {
                        rev,
                        entry: Some(next),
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
        // Persist, then push: the TS persistAndPush stores before it sends.
        if class == PersistClass::Immediate {
            self.write_logged();
        }
        self.kick();
        reply
    }

    /// Writes now, logging a failure instead of returning it (the entry stays dirty).
    pub(crate) fn write_logged(&self) {
        if let Err(e) = self.inner.write_now() {
            self.inner
                .host
                .log(&format!("steam_library write failed ({:?})", e.kind()));
        }
    }

    /// Delivers queued effects in order, on the calling thread, unless another thread already is.
    fn kick(&self) {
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
            }
        }
    }
}
