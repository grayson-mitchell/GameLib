//! The per-appId registry of running helpers (`helperRegistry.ts` twin, D-51-01, D-51-03).
//!
//! One helper per appId, two appIds at once, no lock between them. The map holds an `Arc<Entry>` per appId;
//! the check-and-insert is one critical section ([`Registry::insert_if_absent`]), and the lock is never held
//! across a wait or a spawn (RESEARCH, line 295): every method takes it, reads or edits the map, and lets go
//! before it does anything slow (cancelling a token, logging).
//!
//! An [`Entry`] is the spawn's own: the spawner's line handler holds the `Arc` it was started with, so a LISTEN,
//! READY or INIT line updates THIS spawn's entry and never a newer entry that took the same appId's slot (the
//! own-stream rule, T-51-05, T-k6o-01), and an INIT text flushed after the entry left the map still lands on it
//! (B-WR-1). [`Registry::remove_if_same`] is the matching guard on exit.
//!
//! Stop generations (WR-03): an ensure that is already running when the user stops its game would otherwise spawn
//! and register a fresh helper after the stop (a "playing" claim with nobody left to end it). So an outside stop
//! ([`Registry::stop`]) advances that appId's generation in the same critical section that removes the entry, an
//! ensure takes a [`StopStamp`] when it starts, and [`Registry::insert_if_absent_at`] refuses, under the lock and
//! before it inserts anything, a stamp the generation has moved past. A stale ensure answers without spawning. The
//! machine's own replacement of a helper it is done with ([`Registry::retire`]) does not advance a generation, or a
//! call would stop itself.
//!
//! Secret hygiene (T-28-04): the entry holds the per-spawn secret and derives no formatting trait.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_steaminstall::plan::CancelToken;
use tokio_util::sync::CancellationToken;

use super::cloud_sync::CloudVerdict;
use super::lines::InitOutcome;
use super::secret::Secret;

/// What the helper's stderr has said so far, written by the spawn's line handler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryState {
    /// The loopback port of its LISTEN line.
    pub port: Option<u16>,
    /// The outcome of its READY line.
    pub init_outcome: Option<InitOutcome>,
    /// The `err=` text of its `InitFlat failed` line.
    pub init_error: Option<String>,
    /// The child is gone.
    pub exited: bool,
}

/// One spawned helper. It derives no formatting trait: it holds the per-spawn secret.
pub struct Entry {
    /// The appId this helper was started for (the registry key).
    pub app_id: String,
    /// It is the identity-only (480) fallback.
    pub identity_only: bool,
    /// The per-spawn secret (env only, never argv).
    secret: Secret,
    /// What the Steam Cloud download said for this play session (261230-vn4, D-05): the helper was spawned with
    /// `--cloud ready` exactly when it is ready, and a later launch that reuses the entry keeps it.
    pub cloud: CloudVerdict,
    /// Fires to end the child (the spawner kills the group through `gamelib-proc`).
    pub stop: CancellationToken,
    /// What the stderr lines have said.
    state: Mutex<EntryState>,
}

impl Entry {
    /// A fresh entry with nothing seen and an unfired stop token.
    pub fn new(app_id: &str, identity_only: bool, secret: Secret) -> Entry {
        Entry {
            app_id: app_id.to_string(),
            identity_only,
            secret,
            cloud: CloudVerdict::NOT_ASKED,
            stop: CancellationToken::new(),
            state: Mutex::new(EntryState::default()),
        }
    }

    /// The entry with the Steam Cloud verdict its helper is spawned under.
    pub fn with_cloud(mut self, cloud: CloudVerdict) -> Entry {
        self.cloud = cloud;
        self
    }

    /// The per-spawn secret, for the env var, the cfg file and the HELLO frame.
    pub fn secret(&self) -> &str {
        self.secret.as_str()
    }

    fn lock(&self) -> MutexGuard<'_, EntryState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A copy of the state.
    pub fn snapshot(&self) -> EntryState {
        self.lock().clone()
    }

    /// Records the LISTEN port.
    pub fn set_port(&self, port: u16) {
        self.lock().port = Some(port);
    }

    /// Records the READY outcome.
    pub fn set_init_outcome(&self, outcome: InitOutcome) {
        self.lock().init_outcome = Some(outcome);
    }

    /// Records the `InitFlat failed` err text.
    pub fn set_init_error(&self, text: String) {
        self.lock().init_error = Some(text);
    }

    /// Marks the child gone.
    pub fn mark_exited(&self) {
        self.lock().exited = true;
    }
}

/// The stop generation an ensure started under (WR-03). It names no helper and holds no secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopStamp {
    /// This appId's generation, advanced by [`Registry::stop`].
    app: u64,
}

/// An ensure's stamp is older than a stop of its appId: it must not spawn or register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale;

/// Everything the one registry lock guards.
#[derive(Default)]
struct State {
    /// The running helpers in insertion order.
    entries: Vec<(String, Arc<Entry>)>,
    /// Advanced by every outside stop of an appId, present or not (the entry may already be gone: a Steam hold
    /// has none between its spawns).
    app_generations: HashMap<String, u64>,
    /// What ends an appId's Steam Cloud download child early; the next outside stop fires it and drops it.
    downloads: HashMap<String, CancelToken>,
}

impl State {
    fn stamp(&self, app_id: &str) -> StopStamp {
        StopStamp {
            app: self.app_generations.get(app_id).copied().unwrap_or(0),
        }
    }

    fn take(&mut self, app_id: &str) -> Option<Arc<Entry>> {
        let at = self.entries.iter().position(|(id, _)| id == app_id)?;
        Some(self.entries.remove(at).1)
    }
}

/// The map of running helpers, one entry per appId. It keeps insertion order, as the TS `Map` did.
#[derive(Default)]
pub struct Registry {
    state: Mutex<State>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The entry for `app_id`, if one is registered.
    pub fn get(&self, app_id: &str) -> Option<Arc<Entry>> {
        find(&self.lock().entries, app_id).cloned()
    }

    /// The stop generation `app_id` is at now: take it when an ensure starts, hand it to
    /// [`Registry::insert_if_absent_at`] before every spawn.
    pub fn stamp(&self, app_id: &str) -> StopStamp {
        self.lock().stamp(app_id)
    }

    /// `true` while `stamp` is still `app_id`'s generation: no outside stop has happened since it was taken.
    pub fn is_current(&self, app_id: &str, stamp: StopStamp) -> bool {
        self.lock().stamp(app_id) == stamp
    }

    /// The token the next [`Registry::stop`] of `app_id` fires: the download child runs under it (261230-vn4).
    pub fn download_cancel(&self, app_id: &str) -> CancelToken {
        self.lock()
            .downloads
            .entry(app_id.to_string())
            .or_default()
            .clone()
    }

    /// The entry for `app_id`, or the one `make` builds and inserts, as one critical section (D-51-01: a live
    /// entry is reused whatever its identity-only flag). The flag is `true` when `make` ran. `make` runs under
    /// the lock, so it must not wait or spawn.
    pub fn insert_if_absent(
        &self,
        app_id: &str,
        make: impl FnOnce() -> Arc<Entry>,
    ) -> (Arc<Entry>, bool) {
        insert_locked(&mut self.lock(), app_id, make)
    }

    /// [`Registry::insert_if_absent`] for an ensure that holds a [`StopStamp`] (WR-03): the stamp is checked in the
    /// same critical section as the insert, before a live entry is reused or anything is made, and a stamp a stop
    /// has moved past answers [`Stale`] with nothing inserted. The lock is still never held across a spawn: the
    /// caller spawns after this returns.
    pub fn insert_if_absent_at(
        &self,
        app_id: &str,
        stamp: StopStamp,
        make: impl FnOnce() -> Arc<Entry>,
    ) -> Result<(Arc<Entry>, bool), Stale> {
        let mut state = self.lock();
        if state.stamp(app_id) != stamp {
            return Err(Stale);
        }
        Ok(insert_locked(&mut state, app_id, make))
    }

    /// Removes the entry for `app_id` only when the map still holds `entry` itself: a child that exits must not
    /// drop a newer entry for the same appId.
    pub fn remove_if_same(&self, app_id: &str, entry: &Arc<Entry>) -> bool {
        let mut state = self.lock();
        match state.entries.iter().position(|(id, _)| id == app_id) {
            Some(at) if Arc::ptr_eq(&state.entries[at].1, entry) => {
                state.entries.remove(at);
                true
            }
            _ => false,
        }
    }

    /// An outside stop of the helper for `app_id` (the user's Stop): advances `app_id`'s stop generation, ends a
    /// running Steam Cloud download, removes its entry, fires its stop token (the spawner ends the child) and logs it. An ensure already running for the
    /// appId is stale from here on and spawns nothing more (WR-03). `false` for an appId with no entry; the
    /// generation advances either way.
    pub fn stop(&self, app_id: &str) -> bool {
        let (removed, download) = {
            let mut state = self.lock();
            *state.app_generations.entry(app_id.to_string()).or_insert(0) += 1;
            (state.take(app_id), state.downloads.remove(app_id))
        };
        // Outside the lock: a token runs its listeners on this thread.
        if let Some(download) = download {
            download.cancel();
        }
        stop_taken(removed)
    }

    /// [`Registry::stop`] only when the appId's helper was spawned with Steam Cloud on: the one kind that must not
    /// outlive its session, because a later launch could reuse it without a download (261230-vn4).
    pub fn stop_if_cloud_ready(&self, app_id: &str) -> bool {
        let removed = {
            let mut state = self.lock();
            if find(&state.entries, app_id).is_some_and(|e| e.cloud.is_ready()) {
                *state.app_generations.entry(app_id.to_string()).or_insert(0) += 1;
                state.take(app_id)
            } else {
                None
            }
        };
        stop_taken(removed)
    }

    /// The readiness machine's own replacement of a helper it is done with (a failed InitFlat, the helper that
    /// reported a Steam hold, a helper about to give way to the 480 fallback): [`Registry::stop`] without the
    /// generation advance, because the call doing it must stay current.
    pub fn retire(&self, app_id: &str) -> bool {
        let removed = self.lock().take(app_id);
        stop_taken(removed)
    }

    /// `true` while any helper is registered.
    pub fn has_live(&self) -> bool {
        !self.lock().entries.is_empty()
    }

    /// The port and secret to probe `app_id`'s helper with, only when both are known.
    pub fn connection(&self, app_id: &str) -> Option<(u16, String)> {
        let entry = self.get(app_id)?;
        let port = entry.snapshot().port?;
        Some((port, entry.secret().to_string()))
    }
}

fn find<'a>(map: &'a [(String, Arc<Entry>)], app_id: &str) -> Option<&'a Arc<Entry>> {
    map.iter().find(|(id, _)| id == app_id).map(|(_, e)| e)
}

fn insert_locked(
    state: &mut State,
    app_id: &str,
    make: impl FnOnce() -> Arc<Entry>,
) -> (Arc<Entry>, bool) {
    if let Some(existing) = find(&state.entries, app_id) {
        return (existing.clone(), false);
    }
    let entry = make();
    state.entries.push((app_id.to_string(), entry.clone()));
    (entry, true)
}

/// Fires the stop token of an entry taken out of the map, once the lock is let go.
fn stop_taken(removed: Option<Arc<Entry>>) -> bool {
    match removed {
        Some(entry) => {
            stop_entry(&entry);
            true
        }
        None => false,
    }
}

fn stop_entry(entry: &Entry) {
    log::info!(
        "stopBridgeHelper: terminating the bridge helper for appId {}",
        entry.app_id
    );
    entry.stop.cancel();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::cloud_sync::HasCloud;
    use crate::helper::secret::new_secret;

    fn entry(app_id: &str, identity_only: bool) -> Arc<Entry> {
        Arc::new(Entry::new(app_id, identity_only, new_secret().unwrap()))
    }

    #[test]
    fn insert_if_absent_makes_once_and_reuses_whatever_the_flag() {
        let reg = Registry::new();
        let (first, made) = reg.insert_if_absent("206060", || entry("206060", true));
        assert!(made);
        let (again, made) = reg.insert_if_absent("206060", || panic!("a live entry is reused"));
        assert!(!made);
        assert!(Arc::ptr_eq(&first, &again));
        assert!(again.identity_only, "the live entry keeps its own flag");
    }

    #[test]
    fn two_app_ids_get_two_entries() {
        let reg = Registry::new();
        let (a, _) = reg.insert_if_absent("1", || entry("1", false));
        let (b, _) = reg.insert_if_absent("2", || entry("2", false));
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(reg.has_live());
        assert!(reg.stop("1") && reg.stop("2"));
        assert!(!reg.has_live());
        assert!(a.stop.is_cancelled() && b.stop.is_cancelled());
    }

    #[test]
    fn remove_if_same_leaves_a_newer_entry_in_place() {
        let reg = Registry::new();
        let (old, _) = reg.insert_if_absent("5", || entry("5", false));
        assert!(reg.stop("5"), "stop removes the old entry");
        let (newer, _) = reg.insert_if_absent("5", || entry("5", false));
        assert!(
            !reg.remove_if_same("5", &old),
            "the old child's exit is a no-op"
        );
        assert!(Arc::ptr_eq(&reg.get("5").expect("kept"), &newer));
        assert!(reg.remove_if_same("5", &newer));
        assert!(reg.get("5").is_none());
    }

    #[test]
    fn stop_cancels_the_token_and_an_unknown_app_id_is_a_no_op() {
        let reg = Registry::new();
        let (e, _) = reg.insert_if_absent("206060", || entry("206060", false));
        assert!(!e.stop.is_cancelled());
        assert!(reg.stop("206060"));
        assert!(e.stop.is_cancelled());
        assert!(!reg.has_live());
        assert!(!reg.stop("1"), "no entry, nothing to do");
        assert!(!reg.stop("206060"), "a second stop is a no-op");
    }

    #[test]
    fn a_stop_overtakes_a_stamp_taken_before_it_and_the_insert_refuses_it_under_the_lock() {
        let reg = Registry::new();
        let before_stop = reg.stamp("7");
        assert!(reg.is_current("7", before_stop));
        assert!(
            !reg.stop("7"),
            "nothing registered, the generation still moves"
        );
        assert!(!reg.is_current("7", before_stop));
        let refused =
            reg.insert_if_absent_at("7", before_stop, || panic!("a stale stamp makes nothing"));
        assert_eq!(refused.err(), Some(Stale));
        assert!(!reg.has_live(), "nothing was registered");
        let fresh = reg.stamp("7");
        let (_, made) = reg
            .insert_if_absent_at("7", fresh, || entry("7", false))
            .expect("a stamp taken after the stop is current");
        assert!(made);
    }

    #[test]
    fn a_stop_ends_the_download_of_its_own_app_only_and_the_next_one_gets_a_fresh_token() {
        let reg = Registry::new();
        let (a, b) = (reg.download_cancel("1"), reg.download_cancel("2"));
        reg.retire("1");
        assert!(!a.is_cancelled(), "the machine's own replacement ends none");
        reg.stop("1");
        assert!(a.is_cancelled() && !b.is_cancelled());
        assert!(!reg.download_cancel("1").is_cancelled());
    }

    #[test]
    fn a_stop_of_another_app_overtakes_no_stamp() {
        let reg = Registry::new();
        let (a, b) = (reg.stamp("1"), reg.stamp("2"));
        reg.stop("3");
        assert!(reg.is_current("1", a) && reg.is_current("2", b));
    }

    #[test]
    fn retiring_a_helper_stops_it_without_overtaking_the_call_that_retired_it() {
        let reg = Registry::new();
        let stamp = reg.stamp("5");
        let (e, _) = reg
            .insert_if_absent_at("5", stamp, || entry("5", false))
            .expect("current");
        assert!(reg.retire("5"));
        assert!(e.stop.is_cancelled(), "the child is still ended");
        assert!(reg.get("5").is_none());
        assert!(
            reg.is_current("5", stamp),
            "the call that retired it stays current"
        );
        assert!(!reg.retire("5"), "a second retire is a no-op");
        assert!(reg
            .insert_if_absent_at("5", stamp, || entry("5", false))
            .is_ok());
    }

    #[test]
    fn only_a_cloud_ready_helper_is_stopped_by_the_cloud_stop() {
        let reg = Registry::new();
        let (off, _) = reg.insert_if_absent("1", || entry("1", false));
        let (on, _) = reg.insert_if_absent("2", || {
            Arc::new(Entry::new("2", false, new_secret().unwrap()).with_cloud(
                CloudVerdict::Ready {
                    has_cloud: HasCloud::Yes,
                },
            ))
        });
        let stamp = reg.stamp("2");
        assert!(!reg.stop_if_cloud_ready("1"));
        assert!(!off.stop.is_cancelled() && reg.get("1").is_some());
        assert!(reg.stop_if_cloud_ready("2"));
        assert!(on.stop.is_cancelled() && reg.get("2").is_none());
        assert!(!reg.is_current("2", stamp), "it is an outside stop");
        assert!(!reg.stop_if_cloud_ready("3"));
    }

    #[test]
    fn the_connection_needs_the_port_and_the_secret() {
        let reg = Registry::new();
        let (e, _) = reg.insert_if_absent("9", || entry("9", false));
        assert!(reg.connection("9").is_none(), "no port yet");
        e.set_port(50001);
        let (port, secret) = reg.connection("9").expect("both known");
        assert_eq!(port, 50001);
        assert_eq!(secret, e.secret());
        assert!(reg.connection("10").is_none());
    }

    #[test]
    fn an_entry_records_what_its_lines_say() {
        let e = entry("9", false);
        assert_eq!(e.snapshot(), EntryState::default());
        e.set_init_outcome(InitOutcome::Failed);
        e.set_init_error("ConnectToGlobalUser failed".to_string());
        e.mark_exited();
        let s = e.snapshot();
        assert_eq!(s.init_outcome, Some(InitOutcome::Failed));
        assert_eq!(s.init_error.as_deref(), Some("ConnectToGlobalUser failed"));
        assert!(s.exited);
    }
}
