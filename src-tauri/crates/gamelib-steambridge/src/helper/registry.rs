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
//! Secret hygiene (T-28-04): the entry holds the per-spawn secret and derives no formatting trait.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio_util::sync::CancellationToken;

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
            stop: CancellationToken::new(),
            state: Mutex::new(EntryState::default()),
        }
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

/// The map of running helpers, one entry per appId. It keeps insertion order, as the TS `Map` did, so
/// [`Registry::stop_all`] stops the helpers in the order they were started (the recorded `shutdownAll` order).
#[derive(Default)]
pub struct Registry {
    map: Mutex<Vec<(String, Arc<Entry>)>>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(String, Arc<Entry>)>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The entry for `app_id`, if one is registered.
    pub fn get(&self, app_id: &str) -> Option<Arc<Entry>> {
        find(&self.lock(), app_id).cloned()
    }

    /// The entry for `app_id`, or the one `make` builds and inserts, as one critical section (D-51-01: a live
    /// entry is reused whatever its identity-only flag). The flag is `true` when `make` ran. `make` runs under
    /// the lock, so it must not wait or spawn.
    pub fn insert_if_absent(
        &self,
        app_id: &str,
        make: impl FnOnce() -> Arc<Entry>,
    ) -> (Arc<Entry>, bool) {
        let mut map = self.lock();
        if let Some(existing) = find(&map, app_id) {
            return (existing.clone(), false);
        }
        let entry = make();
        map.push((app_id.to_string(), entry.clone()));
        (entry, true)
    }

    /// Removes the entry for `app_id` only when the map still holds `entry` itself: a child that exits must not
    /// drop a newer entry for the same appId.
    pub fn remove_if_same(&self, app_id: &str, entry: &Arc<Entry>) -> bool {
        let mut map = self.lock();
        match map.iter().position(|(id, _)| id == app_id) {
            Some(at) if Arc::ptr_eq(&map[at].1, entry) => {
                map.remove(at);
                true
            }
            _ => false,
        }
    }

    /// Stops the helper for `app_id`: removes its entry, fires its stop token (the spawner ends the child) and
    /// logs it. `false` and nothing else for an appId with no entry.
    pub fn stop(&self, app_id: &str) -> bool {
        let removed = {
            let mut map = self.lock();
            map.iter()
                .position(|(id, _)| id == app_id)
                .map(|at| map.remove(at).1)
        };
        match removed {
            Some(entry) => {
                stop_entry(&entry);
                true
            }
            None => false,
        }
    }

    /// `true` while any helper is registered.
    pub fn has_live(&self) -> bool {
        !self.lock().is_empty()
    }

    /// Stops every helper; the number stopped.
    pub fn stop_all(&self) -> usize {
        let drained: Vec<Arc<Entry>> = self.lock().drain(..).map(|(_, e)| e).collect();
        for entry in &drained {
            stop_entry(entry);
        }
        drained.len()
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
        assert_eq!(reg.stop_all(), 2);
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
