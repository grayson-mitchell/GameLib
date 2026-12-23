//! The tracked registry (D-07): every runner call that spawned a process GameLib must be able to find again
//! is registered under `{ runner, key }` while it runs and unregistered when it ends. A game entry holds the
//! run's `GameHandle` and is what `games_running` reads; a helper entry holds the run's cancel token.
//!
//! The handle is shared (`Arc<Mutex<GameHandle>>`): the run that owns the game watches it without holding
//! the lock across a wait, so a kill through the registry can take the lock and end the tree while the run
//! is still waiting.
//!
//! Kills (D-06 as amended by D-27, prohibition 5): a game is ended only through its own
//! `GameHandle::kill_tree`, whose leader stays unreaped until the run reaps it under the same lock, and
//! never once the run has reaped it (the pid and its group id could be anyone's by then). A helper is ended
//! through its run's cancel token, which the spec runner answers by ending the child's group through the
//! child it owns. A run ended by a kill reads as a cancellation (`killed_by_us`, the TS `killedByUs`).
//!
//! **Adopted games (88.3-09, D-08).** A game that outlived a GameLib crash has no handle any more: the next start
//! proves it again from its launch record (`game::readopt`) and registers an [`AdoptedEntry`] that holds the proof.
//! It counts for `games_running`, `games` and `contains`, so the quit dialog asks about it, and the kills reach it
//! only through `gamelib_proc::kill_tree::kill_adopted_tree` over that proof, which proves the tree again before
//! it signals (prohibition 5). An adopted game is never signalled by pid alone.
//!
//! **Apps macOS started (quick 261224-eqy).** A run that starts an app with `/usr/bin/open` tracks `open`, and the
//! app is no part of `open`'s tree. The entry remembers the app's bundle and its kill ends the app too, after the
//! tracked tree (`gamelib_proc::end_opened_app`). This lives here and not in a store's own stop because the quit, the
//! abort id and a stream kill end games through this registry and never reach a store.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_proc::adopt::{AdoptProof, Member};
use gamelib_proc::kill_tree::kill_adopted_tree;
use gamelib_proc::{end_opened_app, GameHandle, KillOutcome};
use tokio_util::sync::CancellationToken;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// How long a quit-kill (or any registry kill) gives a game tree between SIGTERM and SIGKILL (D-16).
pub const KILL_GRACE: Duration = ExitBudget::DEFAULT.child_grace;

/// How much longer than [`KILL_GRACE`] a kill waits for the killers to report, so one that is stuck cannot
/// hold the quit.
const KILL_SLACK: Duration = Duration::from_millis(500);

/// A game's handle as the registry and the run that owns it share it.
pub type SharedGame = Arc<Mutex<GameHandle>>;

/// Why a registry kill ran (88.3-07, D-31): the quit's Yes (`launch_tracked_kill_all`) is the only one that
/// means GameLib is on its way out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillCause {
    /// `kill_all`: the quit.
    QuitAll,
    /// `kill_tracked`: a manager's Stop, or any filter (the TS `killTracked`).
    Filtered,
    /// `kill_stream`: the call that watches a stream asked.
    Stream,
    /// `abort_game`: the abort id of the run.
    Abort,
}

/// Told, once per game a kill ended, why. It runs while the killed game's own handle lock is still held (never
/// the registry's own lock), so it has finished before the run that owns the game can reap it and carry on, and
/// it must be bounded: file and store writes, nothing that waits on another process.
pub type KillObserver = Arc<dyn Fn(KillCause, &RunIds) + Send + Sync>;

/// One registration. Unique per registration within a registry, so two runs under one key (single flight
/// is the TS's until 88.3) never unregister each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryId(pub u64);

/// What a run is known by. A kill filter and the ops that end a run read these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunIds {
    /// The runner's name as the renderer spells it (`gog`, `legendary`, ...).
    pub runner: String,
    /// The key the caller tracks the run under (its `trackKey`, or its abort id).
    pub key: String,
    /// The abort id the run answers to (`launch_runner_abort`).
    pub abort_id: String,
    /// The stream id of a call that watches the stream; empty when it has none ([`TrackedRegistry::kill_stream`]).
    pub stream_id: String,
}

/// A registered game run.
#[derive(Clone)]
pub struct GameEntry {
    pub id: EntryId,
    pub ids: RunIds,
    /// The game leader's pid.
    pub pid: u32,
    /// The leader's start stamp read at spawn (`None` when it had already exited).
    pub stamp: Option<u64>,
    /// When the run registered, in the context clock's milliseconds.
    pub started_at: u64,
    pub handle: SharedGame,
    /// Set (under the handle's lock) by a kill that ended the tree, read by the run after it has waited:
    /// the run then answers `{ abort: true }`.
    pub killed_by_us: Arc<AtomicBool>,
    /// Set (under the handle's lock) by the run when it has reaped the leader: nothing may be signalled
    /// after that.
    pub ended: Arc<AtomicBool>,
    /// The run's abort token: an abort cancels it, a tracked kill does not.
    pub cancel: CancellationToken,
    /// The bundle of the app this run had macOS start, when the tracked program is `open` or a wrapper around it.
    pub opened_app: Option<PathBuf>,
}

impl GameEntry {
    /// Whether a kill ended this game tree (the run reads it once it has waited).
    pub fn was_killed(&self) -> bool {
        self.killed_by_us.load(Ordering::SeqCst)
    }

    /// Ends the game's tree through its own handle (blocking: it polls the group up to `grace`), and then the app
    /// macOS started for it, within what is left of `grace`. `true` when this call ended the tree; `false` when the
    /// run had already reaped the leader or the tree was already gone, and then no app is looked for either: `open`
    /// stays for as long as its app does.
    fn kill(&self, grace: Duration, observer: Option<(KillCause, &KillObserver)>) -> bool {
        let mut handle = lock(&self.handle);
        if self.ended.load(Ordering::SeqCst) {
            return false;
        }
        let before = self.killed_by_us.swap(true, Ordering::SeqCst);
        let began = Instant::now();
        match handle.kill_tree(grace) {
            KillOutcome::Killed => {
                // The tracked tree goes first: `open` may still be about to start the app. The handle stays locked,
                // so the run cannot report the game as over while the app is still there.
                if let (Some(app), Some(stamp)) = (&self.opened_app, self.stamp) {
                    end_opened_app(app, stamp, grace.saturating_sub(began.elapsed()));
                }
                // Still under this game's handle lock: the run cannot reap the leader, and so cannot carry on
                // to the end of its launch, until the observer has finished (D-31).
                if let Some((cause, observer)) = observer {
                    observer(cause, &self.ids);
                }
                true
            }
            KillOutcome::Gone | KillOutcome::NotOurs => {
                self.killed_by_us.store(before, Ordering::SeqCst);
                false
            }
        }
    }
}

/// A registered helper run (a store CLI, a prefix command): it is ended through its cancel token.
#[derive(Clone)]
pub struct HelperEntry {
    pub id: EntryId,
    pub ids: RunIds,
    pub cancel: CancellationToken,
}

/// A registered re-adopted game (88.3-09): the proof the next start made of a game GameLib no longer holds a
/// handle for.
#[derive(Clone)]
pub struct AdoptedEntry {
    pub id: EntryId,
    pub ids: RunIds,
    /// What `adopt::identify` was run over and what `kill_adopted_tree` proves again before it signals. Its
    /// members are kept current by the exit watch ([`AdoptedEntry::set_members`]), so a leader that exits while
    /// the game's children live on still leaves a proof a Stop can act on (88.3 WR-01).
    proof: Arc<Mutex<AdoptProof>>,
    /// When the game was adopted, in the context clock's milliseconds.
    pub started_at: u64,
    /// Held for a whole kill and its observer, and taken by the exit watch before it finishes the session, so the
    /// watch cannot start its tail between the kill and the quit-kill bookkeeping (the handle lock's job for a
    /// live game).
    gate: Arc<Mutex<()>>,
    /// Set (under the gate) by the exit watch once it has decided the game is over: nothing is signalled after.
    ended: Arc<AtomicBool>,
    /// The bundle of the app macOS started for the run, as its launch record names it ([`GameEntry::opened_app`]).
    opened_app: Option<PathBuf>,
}

impl AdoptedEntry {
    /// The proof as it stands now.
    pub fn proof(&self) -> AdoptProof {
        lock(&self.proof).clone()
    }

    /// Replaces the proof's member list with the tree's members as last seen.
    pub fn set_members(&self, members: Vec<Member>) {
        lock(&self.proof).members = members;
    }

    /// Ends the adopted tree through its proof (blocking: it polls up to `grace`), and then the app macOS started
    /// for it, within what is left of `grace`. `true` when this call ended the tree; `false` when the proof no
    /// longer held (the game was gone or the pid is someone else's) or the watch had already finished the session,
    /// and then no app is looked for either.
    fn kill(&self, grace: Duration, observer: Option<(KillCause, &KillObserver)>) -> bool {
        let _gate = lock(&self.gate);
        if self.ended.load(Ordering::SeqCst) {
            return false;
        }
        let began = Instant::now();
        let proof = self.proof();
        match kill_adopted_tree(&proof, grace) {
            KillOutcome::Killed => {
                // As a live game's kill, under the gate: the app has to have started after the proven leader.
                if let Some(app) = &self.opened_app {
                    end_opened_app(
                        app,
                        proof.leader_stamp,
                        grace.saturating_sub(began.elapsed()),
                    );
                }
                if let Some((cause, observer)) = observer {
                    observer(cause, &self.ids);
                }
                true
            }
            KillOutcome::Gone | KillOutcome::NotOurs => false,
        }
    }

    /// The exit watch's side of the gate: waits (without blocking a worker) until no kill is in progress, then
    /// marks the entry ended so no later kill signals anything. `false` when `shutdown` fired first.
    pub async fn finish_session(&self, shutdown: &CancellationToken, poll: Duration) -> bool {
        loop {
            // A poisoned gate (a panic inside a kill or its observer) is acquired, as `lock()` and
            // `end.rs::try_lock_game` treat it: otherwise the watch would spin until shutdown.
            match self.gate.try_lock() {
                Ok(_gate) => {
                    self.ended.store(true, Ordering::SeqCst);
                    return true;
                }
                Err(std::sync::TryLockError::Poisoned(_)) => {
                    self.ended.store(true, Ordering::SeqCst);
                    return true;
                }
                Err(std::sync::TryLockError::WouldBlock) => {}
            }
            tokio::select! {
                biased;
                _ = shutdown.cancelled() => return false,
                _ = tokio::time::sleep(poll) => {}
            }
        }
    }
}

/// What 88.3 shows of a running game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSummary {
    pub runner: String,
    pub key: String,
    pub abort_id: String,
    pub pid: u32,
    pub stamp: Option<u64>,
    pub started_at: u64,
}

#[derive(Default)]
struct Inner {
    next: u64,
    games: BTreeMap<u64, GameEntry>,
    helpers: BTreeMap<u64, HelperEntry>,
    adopted: BTreeMap<u64, AdoptedEntry>,
}

/// What a context keeps of the runs that spawned a process it must be able to find again.
#[derive(Default)]
pub struct TrackedRegistry {
    inner: Mutex<Inner>,
    /// Told of each game a kill ended (88.3-07). Its own lock: it is read before a kill and never held across
    /// one.
    observer: Mutex<Option<KillObserver>>,
}

/// Which registered runs a kill reaches.
enum Select<'a> {
    /// The TS filter: no field is everything, `runner` alone is every run of it, both is one key.
    Filter {
        runner: Option<&'a str>,
        key: Option<&'a str>,
    },
    /// The runs of the call that watches this stream.
    Stream(&'a str),
    /// The run that answers to this abort id.
    Abort(&'a str),
}

impl Select<'_> {
    fn matches(&self, ids: &RunIds) -> bool {
        match self {
            Select::Filter { runner, key } => {
                runner.map_or(true, |r| ids.runner == r) && key.map_or(true, |k| ids.key == k)
            }
            Select::Stream(stream) => !stream.is_empty() && ids.stream_id == *stream,
            Select::Abort(abort) => ids.abort_id == *abort,
        }
    }
}

impl TrackedRegistry {
    pub fn new() -> TrackedRegistry {
        TrackedRegistry::default()
    }

    /// Sets who is told of each game a kill ended (the context installs the funnel's quit-kill bookkeeping).
    pub fn set_kill_observer(&self, observer: KillObserver) {
        *lock(&self.observer) = Some(observer);
    }

    /// Registers a running game; the entry's id is the receipt [`unregister`] takes. `cancel` is the run's
    /// abort token.
    ///
    /// [`unregister`]: TrackedRegistry::unregister
    pub fn register_game(
        &self,
        ids: RunIds,
        started_at: u64,
        cancel: CancellationToken,
        handle: GameHandle,
    ) -> EntryId {
        self.register_game_opening(ids, started_at, cancel, handle, None)
    }

    /// [`register_game`] for a run whose `handle` stands for an app macOS started: `opened_app` is its bundle,
    /// which a kill of this entry then ends too.
    ///
    /// [`register_game`]: TrackedRegistry::register_game
    pub fn register_game_opening(
        &self,
        ids: RunIds,
        started_at: u64,
        cancel: CancellationToken,
        handle: GameHandle,
        opened_app: Option<PathBuf>,
    ) -> EntryId {
        let pid = handle.pid;
        let stamp = handle.stamp;
        let mut inner = lock(&self.inner);
        let id = EntryId(inner.next);
        inner.next += 1;
        inner.games.insert(
            id.0,
            GameEntry {
                id,
                ids,
                pid,
                stamp,
                started_at,
                handle: Arc::new(Mutex::new(handle)),
                killed_by_us: Arc::new(AtomicBool::new(false)),
                ended: Arc::new(AtomicBool::new(false)),
                cancel,
                opened_app,
            },
        );
        id
    }

    /// Registers a running helper run, ended through `cancel`.
    pub fn register_helper(&self, ids: RunIds, cancel: CancellationToken) -> EntryId {
        let mut inner = lock(&self.inner);
        let id = EntryId(inner.next);
        inner.next += 1;
        inner.helpers.insert(id.0, HelperEntry { id, ids, cancel });
        id
    }

    /// Registers a re-adopted game (88.3-09) under `ids`, proved by `proof`, with the app its record names, if
    /// any. The entry's id is the receipt [`unregister_adopted`] takes.
    ///
    /// [`unregister_adopted`]: TrackedRegistry::unregister_adopted
    pub fn register_adopted(
        &self,
        ids: RunIds,
        started_at: u64,
        proof: AdoptProof,
        opened_app: Option<PathBuf>,
    ) -> EntryId {
        let mut inner = lock(&self.inner);
        let id = EntryId(inner.next);
        inner.next += 1;
        inner.adopted.insert(
            id.0,
            AdoptedEntry {
                id,
                ids,
                proof: Arc::new(Mutex::new(proof)),
                started_at,
                gate: Arc::new(Mutex::new(())),
                ended: Arc::new(AtomicBool::new(false)),
                opened_app,
            },
        );
        id
    }

    /// Removes the adopted entry, answering it; `None` when it was already removed.
    pub fn unregister_adopted(&self, id: EntryId) -> Option<AdoptedEntry> {
        lock(&self.inner).adopted.remove(&id.0)
    }

    /// The registered adopted entry, if it is still there.
    pub fn adopted_entry(&self, id: EntryId) -> Option<AdoptedEntry> {
        lock(&self.inner).adopted.get(&id.0).cloned()
    }

    /// The adopted games, oldest first: what the announcement walks.
    pub fn adopted(&self) -> Vec<AdoptedEntry> {
        lock(&self.inner).adopted.values().cloned().collect()
    }

    /// Removes the game entry, answering it; `None` when it was already removed.
    pub fn unregister(&self, id: EntryId) -> Option<GameEntry> {
        lock(&self.inner).games.remove(&id.0)
    }

    /// Removes the helper entry; `true` when it was still there.
    pub fn unregister_helper(&self, id: EntryId) -> bool {
        lock(&self.inner).helpers.remove(&id.0).is_some()
    }

    /// The registered game entry, if it is still there.
    pub fn entry(&self, id: EntryId) -> Option<GameEntry> {
        lock(&self.inner).games.get(&id.0).cloned()
    }

    /// Whether a game run (live or re-adopted) is registered under `{ runner, key }`.
    pub fn contains(&self, runner: &str, key: &str) -> bool {
        let inner = lock(&self.inner);
        inner
            .games
            .values()
            .any(|e| e.ids.runner == runner && e.ids.key == key)
            || inner
                .adopted
                .values()
                .any(|e| e.ids.runner == runner && e.ids.key == key)
    }

    /// How many game runs (live and re-adopted) are registered.
    pub fn len(&self) -> usize {
        let inner = lock(&self.inner);
        inner.games.len() + inner.adopted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether a game run is registered: the answer the quit check reads (D-07).
    pub fn games_running(&self) -> bool {
        !self.is_empty()
    }

    /// The running games, oldest registration first, for 88.3: the live runs, then the re-adopted games.
    pub fn games(&self) -> Vec<GameSummary> {
        let inner = lock(&self.inner);
        let live = inner.games.values().map(|e| GameSummary {
            runner: e.ids.runner.clone(),
            key: e.ids.key.clone(),
            abort_id: e.ids.abort_id.clone(),
            pid: e.pid,
            stamp: e.stamp,
            started_at: e.started_at,
        });
        let adopted = inner.adopted.values().map(|e| {
            // One read of the proof: two `lock` calls in one struct literal would hold the first guard to the end
            // of the statement and deadlock on the second.
            let (pid, stamp) = {
                let proof = lock(&e.proof);
                (proof.leader_pid, proof.leader_stamp)
            };
            GameSummary {
                runner: e.ids.runner.clone(),
                key: e.ids.key.clone(),
                abort_id: e.ids.abort_id.clone(),
                pid,
                stamp: Some(stamp),
                started_at: e.started_at,
            }
        });
        live.chain(adopted).collect()
    }

    /// Ends the runs the TS filter selects (`killTracked`): `None` for a field matches every run. Answers how
    /// many were ended. A run ended this way reads as a cancellation.
    pub async fn kill_tracked(
        &self,
        shutdown: &Shutdown,
        runner: Option<&str>,
        key: Option<&str>,
    ) -> usize {
        self.kill(
            shutdown,
            Select::Filter { runner, key },
            KillCause::Filtered,
            false,
        )
        .await
    }

    /// Ends every registered run (`killAllTracked`): the quit's Yes. Holds a shutdown registrant for the kill
    /// only and is bounded by [`KILL_GRACE`] (plus a short slack for the killers to report).
    pub async fn kill_all(&self, shutdown: &Shutdown) -> usize {
        self.kill(
            shutdown,
            Select::Filter {
                runner: None,
                key: None,
            },
            KillCause::QuitAll,
            false,
        )
        .await
    }

    /// Ends the runs of the call that watches `stream_id`.
    pub async fn kill_stream(&self, shutdown: &Shutdown, stream_id: &str) -> usize {
        self.kill(
            shutdown,
            Select::Stream(stream_id),
            KillCause::Stream,
            false,
        )
        .await
    }

    /// Ends the run that answers to `abort_id` and cancels its token (the TS `abortController.abort()`),
    /// for a game run (helper runs have their abort table). `true` when a run was found.
    pub async fn abort_game(&self, shutdown: &Shutdown, abort_id: &str) -> bool {
        let found = {
            let inner = lock(&self.inner);
            inner
                .games
                .values()
                .any(|e| Select::Abort(abort_id).matches(&e.ids))
                || inner
                    .adopted
                    .values()
                    .any(|e| Select::Abort(abort_id).matches(&e.ids))
        };
        if !found {
            return false;
        }
        self.kill(shutdown, Select::Abort(abort_id), KillCause::Abort, true)
            .await;
        true
    }

    async fn kill(
        &self,
        shutdown: &Shutdown,
        select: Select<'_>,
        cause: KillCause,
        cancel: bool,
    ) -> usize {
        let (games, adopted, helpers): (Vec<GameEntry>, Vec<AdoptedEntry>, Vec<HelperEntry>) = {
            let inner = lock(&self.inner);
            let games = inner
                .games
                .values()
                .filter(|e| select.matches(&e.ids))
                .cloned();
            let adopted = inner
                .adopted
                .values()
                .filter(|e| select.matches(&e.ids))
                .cloned();
            let helpers = inner
                .helpers
                .values()
                .filter(|e| !matches!(select, Select::Abort(_)) && select.matches(&e.ids))
                .cloned();
            (games.collect(), adopted.collect(), helpers.collect())
        };
        let mut killed = 0;
        for helper in &helpers {
            helper.cancel.cancel();
            killed += 1;
        }
        if games.is_empty() && adopted.is_empty() {
            return killed;
        }
        // Held for the kill only: dropped when this function returns, whatever the games do after.
        let _registrant = shutdown.register("game-kill");
        let observer = lock(&self.observer).clone();
        let mut killers = tokio::task::JoinSet::new();
        for game in games {
            if cancel {
                game.cancel.cancel();
            }
            let observer = observer.clone();
            killers.spawn_blocking(move || {
                game.kill(KILL_GRACE, observer.as_ref().map(|o| (cause, o)))
            });
        }
        for game in adopted {
            // An adopted game is ended only through its proof, which `kill_adopted_tree` proves again.
            let observer = observer.clone();
            killers.spawn_blocking(move || {
                game.kill(KILL_GRACE, observer.as_ref().map(|o| (cause, o)))
            });
        }
        let drain = async {
            let mut ended = 0;
            while let Some(done) = killers.join_next().await {
                if matches!(done, Ok(true)) {
                    ended += 1;
                }
            }
            ended
        };
        killed
            + tokio::time::timeout(KILL_GRACE + KILL_SLACK, drain)
                .await
                .unwrap_or(0)
    }
}

/// Unregisters its entry when dropped, so a run that is dropped (the shutdown token fired) or panics
/// still leaves the registry clean. Unregistering is idempotent.
pub struct GameGuard {
    registry: Arc<TrackedRegistry>,
    id: EntryId,
    helper: bool,
}

impl GameGuard {
    pub fn new(registry: Arc<TrackedRegistry>, id: EntryId) -> GameGuard {
        GameGuard {
            registry,
            id,
            helper: false,
        }
    }

    /// The guard of a helper entry.
    pub fn helper(registry: Arc<TrackedRegistry>, id: EntryId) -> GameGuard {
        GameGuard {
            registry,
            id,
            helper: true,
        }
    }
}

impl Drop for GameGuard {
    fn drop(&mut self) {
        if self.helper {
            self.registry.unregister_helper(self.id);
        } else {
            self.registry.unregister(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(runner: &str, key: &str, stream: &str) -> RunIds {
        RunIds {
            runner: runner.into(),
            key: key.into(),
            abort_id: key.into(),
            stream_id: stream.into(),
        }
    }

    #[tokio::test]
    async fn a_helper_is_ended_through_its_token_and_the_filter_keeps_the_ts_rules() {
        let registry = TrackedRegistry::new();
        let shutdown = Shutdown::new();
        let a = CancellationToken::new();
        let b = CancellationToken::new();
        let c = CancellationToken::new();
        registry.register_helper(ids("gog", "one", "s1"), a.clone());
        registry.register_helper(ids("gog", "two", ""), b.clone());
        registry.register_helper(ids("nile", "one", ""), c.clone());

        // A runner and a key that match nothing end nothing.
        assert_eq!(
            registry
                .kill_tracked(&shutdown, Some("gog"), Some("zzz"))
                .await,
            0
        );
        assert!(!a.is_cancelled() && !b.is_cancelled() && !c.is_cancelled());
        // The runner alone is every run of that runner.
        assert_eq!(registry.kill_tracked(&shutdown, Some("gog"), None).await, 2);
        assert!(a.is_cancelled() && b.is_cancelled() && !c.is_cancelled());
        // No filter is everything.
        assert_eq!(registry.kill_all(&shutdown).await, 3);
        assert!(c.is_cancelled());
    }

    #[tokio::test]
    async fn a_stream_selects_its_own_run_and_an_empty_stream_selects_none() {
        let registry = TrackedRegistry::new();
        let shutdown = Shutdown::new();
        let a = CancellationToken::new();
        let b = CancellationToken::new();
        registry.register_helper(ids("gog", "one", "stream-a"), a.clone());
        registry.register_helper(ids("gog", "two", ""), b.clone());
        assert_eq!(registry.kill_stream(&shutdown, "").await, 0);
        assert_eq!(registry.kill_stream(&shutdown, "stream-a").await, 1);
        assert!(a.is_cancelled() && !b.is_cancelled());
    }

    #[test]
    fn an_unregistered_helper_is_not_reachable() {
        let registry = Arc::new(TrackedRegistry::new());
        let id = registry.register_helper(ids("gog", "one", ""), CancellationToken::new());
        drop(GameGuard::helper(Arc::clone(&registry), id));
        assert!(!registry.unregister_helper(id));
        assert!(!registry.games_running());
    }
}
