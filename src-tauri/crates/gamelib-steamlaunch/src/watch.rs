//! The per-launch watch (90.2-10): the port of `steamLaunchWatch.ts`, the Playing signal for a game
//! launched through Steam (`steam://rungameid` on macOS and Linux, `steam://launch` on Windows).
//!
//! macOS `registry.vdf` carries no RunningAppID, so this watch is what moves a Steam launch from
//! `launching` to `playing` to `done` and keeps Stop reachable. It reads the install folder and, on macOS,
//! Steam's own game log ([`crate::steam_log`]), which also lists a game whose own launcher runs outside that
//! folder. It is the only status sender for a Steam launch between the click and these frames (Steam
//! launches bypass the launcher), and it holds Launching.
//!
//! - posix (darwin, linux): every `pollMs` it asks the RunningAppID poller whether it reports the appId
//!   (the hand-back), then scans the install folder ([`procscan::pids_running_from_folder_within`]). It
//!   sends `playing` when pids appear and one `done` once `goneScans` scans in a row find none. A watch
//!   that has sent nothing when the poller first reports the appId (the game was already running at Play)
//!   does not hand back: it follows the game through the folder the same way, and ends silently at the
//!   start window when the game is never seen up.
//! - darwin, the second source: given the launch's mark, each look also reads Steam's game log. The game is
//!   up when pids run under the folder, or when the log has a run of the app open and Steam still runs.
//!   `done` needs `goneScans` looks in a row that are not up. One case waits longer: when the log closed a
//!   run Steam's launch line opened and nothing attached to, inside the start window, it may be handing over
//!   to a launcher, so `done` waits for `noSuccessorGraceMs` from the first of those looks (the end of the
//!   start window ends the wait). A look that is up also clears the failed-scan count, and a run open in the
//!   log is never a launch that did not start. With no log to read, the folder alone decides. Known limit:
//!   Stop ends only processes under the install folder, so with only a launcher open it signals nothing,
//!   and its `done` puts the button back to Play while the launcher stays open.
//! - win32, Searching: every `pollMs` it reads Steam's RunningAppID (`steampoll_read_running_app_id`) and
//!   runs one CIM scan only once Steam reports the appId. `maxEmptyWhileReported` empty scans while Steam
//!   reports it end the watch with no status of its own (the game lives outside the install folder).
//! - win32, Tracking: every `alivePollMs` it probes the tracked pids in process
//!   ([`StampedKill::stamp_of`](crate::ports::StampedKill::stamp_of) against the stamp the scan found each
//!   with). When all are gone, one confirm scan finds a successor (a launcher chain, a self-restart) or the
//!   watch sends `done`.
//!
//! The wire (D-15: the `gameStatusUpdate` name and payload, to the frontend and the app-runtime bus):
//! normal `[launching, playing, done]`; Stop during Launching `[launching]` and Stop's own `done`; never
//! detected (the start window, no install folder, an unexpected failure, the win32 bail with the poller
//! not reading the appId) `[launching, done]`, and when it is the start window that ended the search, one
//! `steamRequestNotice` after the `done` ([`crate::launch_miss`]; no other end gives one, and neither does a
//! game Steam reports running); already running at Play (the poller reports the appId) no
//! `launching`, then `[playing, done]` on posix when the game is under the install folder (nothing at all
//! when it is not) and on win32 as ever; the hand-back `[launching, playing]` on posix, `[launching]` and the poller's own `playing`
//! on win32, where the watch holds the poller's claim ([`RunningClaims`]) until it ends.
//!
//! The direct launch's follow ([`FollowHooks`]) takes Steam's claim from two places: the RunningAppID
//! poller (the only signal on Windows and Linux) and, on macOS only, Steam's own game log
//! ([`crate::steam_log`]), because Mac Steam writes no RunningAppID. The watch reads the same log by its own
//! rule: there any tracked-process line opens a run, while the follow claims only on Steam's launch line.
//!
//! A restart (quick 261231-fqv). A watch or follow that sees its game up leaves a record of it: the appId and the
//! pids it saw under the install folder, under the launcher root or named by Steam's log, each with its start stamp
//! ([`crate::resume`]). [`WatchRegistry`] is the one owner of the record's write and removal. The end of the watch
//! or follow removes it, a Stop included. Exit keeps it, and so does a quit that cancels the watch, so the next
//! start can follow the game again: [`crate::resume::resume_games`] starts a [`FollowKind::Resumed`] follow when a
//! recorded process is proven to be the same one. That follow sends `playing` itself, holds the poller's claim, and
//! counts the game as up while a proven pid lives, the folder or the launcher root shows a process, or Steam's log,
//! read from the resume on by the watch's rule, has a run open. It brings no offer, notice or after script. Known
//! limits: Stop reaches the install folder and the launcher the game declares, so with only another launcher open it
//! signals nothing; and a game whose every recorded process ended while GameLib was closed is not found,
//! even when it runs on in a new one.
//!
//! `launching` is decided once: as the watch starts on posix, once the claim has landed on win32 (after
//! the install folder is resolved). [`WatchStart::wait_decided`] lets the launch op wait for that
//! decision, bounded by `decideWaitMs`, so Play never blocks past it.
//!
//! Exit (D-19). The watch runs on its own thread (`steamlaunch-watch-<appId>`), holds a `Shutdown`
//! [`Registrant`] for its whole life and never waits on anything but its own naps, which run in slices of
//! at most [`CANCEL_SLICE`] on the ctx's [`Clock`]: a slice ends at once when the
//! shutdown token fires, and a cancel ([`cancel_watch`]) is seen at the next slice. Every process run is a
//! `Helper` spawn inside `procscan`; the watch signals nothing. At exit the thread is detached: it drops
//! its registrant within one slice of the token, well inside `ExitBudget::DEFAULT`, and leaves its record.
//!
//! 90.2-11 put the registry here first, because Stop cancels a watch: [`WatchRegistry`] holds one
//! [`WatchHandle`] per appId (the TS `SteamLaunchWatchRegistry`), and [`cancel_watch`] is
//! `cancelSteamLaunchWatch`. The registry is the per-boot one in [`StopHost`], shared by Stop and the
//! watch ([`WatchHost`] wraps that host).
//!
//! Recorded TS behaviours kept (D-18, 90.2-02's quirks 8 to 10): a claim that lands after the decide
//! wait still sends `launching`; a posix relaunch while playing sends a second `playing`. (A game
//! already running at Play on posix used to end the watch at its first look and send nothing; 90.3-09
//! follows it instead.) (261220-kcl: a win32 watch whose install folder does not resolve now decides as
//! the claim lands, so it sends `[launching, done]` like posix; it used to send nothing.)

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::shutdown::Registrant;
use gamelib_launch::game::followed::{
    followed_games, remove_followed, write_followed, FollowedGame, FOLLOWED_VERSION,
};
use gamelib_launch::game::record::RecordMember;
use serde_json::{json, Value};

pub use gamelib_launch::CancellationToken;

use crate::direct::{send_status, NoticeSeq};
use crate::launch_miss::{LaunchMisses, MissNotice};
use crate::ports::{Clock, LaunchCtx};
use crate::procscan::{self, StampedPid};
use crate::resume::{recorded_pid, Kept};
use crate::steam_log::SteamLaunchLog;
use crate::stop::{self, StopHost, GAME_STATUS_UPDATE};

/// The longest one nap slice: a cancel is seen within this, a shutdown at once (the ctx's clock races
/// the token).
pub const CANCEL_SLICE: Duration = Duration::from_millis(100);
/// How often [`WatchStart::wait_decided`] looks at the clock while it waits.
const DECIDE_SLICE: Duration = Duration::from_millis(20);
/// The registrant every running watch holds.
pub const WATCH_REGISTRANT: &str = "steamlaunch-watch";

const LAST_APP_ID: &str = "steampoll_running_last_app_id";
pub(crate) const READ_RUNNING_APP_ID: &str = "steampoll_read_running_app_id";
const RUNNING_HOLD: &str = "steampoll_running_hold";
const RUNNING_RELEASE: &str = "steampoll_running_release";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The registry (90.2-11) and the per-watch state
// ---------------------------------------------------------------------------------------------

/// What one watch has done so far (the TS closure's flags).
#[derive(Default)]
struct RunState {
    /// The start of the start window: the watch's start, moved by a relaunch (`origin`).
    origin_ms: u64,
    /// A relaunch while playing: send `playing` again at the next look.
    reassert: bool,
    launching_sent: bool,
    playing_sent: bool,
    done_sent: bool,
    /// The follow offered to play with Steam and ended Playing with it. It looks on until its window ends, and what it
    /// finds then is Playing again.
    offered: bool,
    /// The start window ended the search with no game seen: the fallback `done` also gives a notice.
    window_ended: bool,
    /// The run has ended: nothing may send `launching` from now on.
    finished: bool,
    /// `launching` was sent or decided against, or the watch ended (`launchingDecided`).
    decided: bool,
    /// The watch has finished, its fallback frame and its claim release included (`settled`).
    settled: bool,
}

/// One running launch watch: its cancel token, whether it has shown `launching`, and its run state.
#[derive(Default)]
pub struct WatchHandle {
    token: CancellationToken,
    shown: AtomicBool,
    /// GameLib's quit cancelled the watch: its record stays for the next start.
    quit: AtomicBool,
    /// The earliest start stamp known of this launch's processes. A declared launcher's process that started at or
    /// after it belongs to the launch, so a Stop closes it (quick 261231-j1q).
    launch_stamp: Mutex<Option<u64>>,
    state: Mutex<RunState>,
    changed: Condvar,
}

impl WatchHandle {
    pub fn new() -> Arc<WatchHandle> {
        Arc::new(WatchHandle::default())
    }

    /// A handle for a run that is already shown playing, as a direct launch's follow starts ([`start_follow`]):
    /// decided, `playing` sent, shown, its start window beginning at `now_ms`.
    pub fn playing(now_ms: u64) -> Arc<WatchHandle> {
        let handle = WatchHandle::new();
        {
            let mut st = handle.state();
            st.origin_ms = now_ms;
            st.decided = true;
            st.playing_sent = true;
        }
        handle.mark_shown();
        handle
    }

    /// Whether the run has shown the game running and is still following it: `playing` sent, no `done`, not
    /// finished and not cancelled.
    pub fn is_playing(&self) -> bool {
        self.if_playing(|| ())
    }

    /// Runs `send` when [`Self::is_playing`], under the run's lock, so the watch's `done` cannot go out first.
    /// Answers whether it ran.
    fn if_playing(&self, send: impl FnOnce()) -> bool {
        let st = self.state();
        let playing = st.playing_sent && !st.done_sent && !st.finished && !self.is_cancelled();
        if playing {
            send();
        }
        playing
    }

    /// The watch's cancel token: the watch stops at its next look once this is cancelled.
    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    /// Records that the watch sent `launching` (the TS `entry.shown = true`).
    pub fn mark_shown(&self) {
        self.shown.store(true, Ordering::SeqCst);
    }

    pub fn shown(&self) -> bool {
        self.shown.load(Ordering::SeqCst)
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Whether the watch has sent `launching` or decided not to (the flag only; [`WatchStart::decided`]
    /// adds the decide-wait bound).
    pub fn decided(&self) -> bool {
        self.state().decided
    }

    /// Whether the watch has finished.
    pub fn settled(&self) -> bool {
        self.state().settled
    }

    /// A second Play while this watch runs (`noteRelaunch`): the start window restarts at `now_ms`, and
    /// a watch already playing sends `playing` again at its next look.
    pub fn note_relaunch(&self, now_ms: u64) {
        let mut st = self.state();
        st.origin_ms = now_ms;
        if st.playing_sent {
            st.reassert = true;
        }
    }

    /// A Play that joins a follow whose offer has ended Playing (quick 261231-jk8): the launch is on again, so `send`
    /// sends its `launching`. The follow's next frame is `playing`, or `done` when its window ends.
    fn relaunch_after_offer(&self, send: impl FnOnce()) {
        let mut st = self.state();
        if st.offered && !st.finished && !self.is_cancelled() {
            st.offered = false;
            st.done_sent = false;
            st.launching_sent = true;
            self.mark_shown();
            send();
        }
    }

    /// Notes start stamps of this launch's processes; the earliest stays.
    fn note_launch_stamps(&self, stamps: impl IntoIterator<Item = u64>) {
        let mut earliest = locked(&self.launch_stamp);
        *earliest = stamps.into_iter().chain(*earliest).min();
    }

    fn state(&self) -> MutexGuard<'_, RunState> {
        locked(&self.state)
    }

    fn notify(&self) {
        self.changed.notify_all();
    }
}

/// The running launch watches by appId.
#[derive(Default)]
pub struct WatchRegistry {
    watches: Mutex<HashMap<String, Arc<WatchHandle>>>,
    /// The games a posix watch handed to the RunningAppID poller (98.5-32): the watch ended because the poller reports
    /// the game, which then runs with no watch. Each stays here while the poller still reports it.
    handed_over: Mutex<BTreeSet<String>>,
    /// Where the records of followed games are kept (quick 261231-fqv); `None` keeps nothing.
    records: Option<Records>,
}

/// The records of followed games. The one owner of their write and removal is the [`WatchRegistry`].
struct Records {
    app_folder: PathBuf,
    /// Held over every write and removal, so two watches never fight over a file. Nothing takes it while it holds the
    /// map of watches.
    state: Mutex<RecordsState>,
}

#[derive(Default)]
struct RecordsState {
    /// The apps a watch or launch of this start has kept a record for.
    written: BTreeSet<String>,
    /// The apps whose last write failed, so that a failure is one line.
    failed: BTreeSet<String>,
}

impl WatchRegistry {
    pub fn new() -> WatchRegistry {
        WatchRegistry::default()
    }

    /// The production registry, which keeps a record of each followed game under `app_folder`.
    pub fn keeping(app_folder: PathBuf) -> WatchRegistry {
        WatchRegistry {
            records: Some(Records {
                app_folder,
                state: Mutex::new(RecordsState::default()),
            }),
            ..WatchRegistry::default()
        }
    }

    /// Whether this registry keeps records.
    pub(crate) fn keeps(&self) -> bool {
        self.records.is_some()
    }

    /// The records an earlier run of GameLib left.
    pub(crate) fn recorded(&self) -> Vec<FollowedGame> {
        self.records
            .as_ref()
            .map_or_else(Vec::new, |records| followed_games(&records.app_folder))
    }

    /// Whether this start has kept a record for `app_id`.
    pub(crate) fn wrote(&self, app_id: &str) -> bool {
        self.records
            .as_ref()
            .is_some_and(|records| locked(&records.state).written.contains(app_id))
    }

    /// Writes `app_id`'s record, only when the app's registered watch is `owner` (`None`: a launch with no watch yet).
    pub fn keep(&self, app_id: &str, owner: Option<&Arc<WatchHandle>>, pids: &[RecordMember]) {
        let Some(records) = &self.records else {
            return;
        };
        let mut state = locked(&records.state);
        let registered = self.get(app_id);
        if registered.as_ref().map(Arc::as_ptr) != owner.map(Arc::as_ptr) {
            return;
        }
        state.written.insert(app_id.to_string());
        let followed = FollowedGame {
            version: FOLLOWED_VERSION,
            app_id: app_id.to_string(),
            pids: pids.to_vec(),
        };
        match write_followed(&records.app_folder, &followed) {
            Ok(()) => {
                state.failed.remove(app_id);
            }
            Err(e) => {
                if state.failed.insert(app_id.to_string()) {
                    log::warn!(
                        "SteamGame.follow: appId {app_id}: could not keep its record ({})",
                        e.word()
                    );
                }
            }
        }
    }

    /// Removes `app_id`'s record unless a watch other than `owner` is registered for the app.
    pub fn forget(&self, app_id: &str, owner: Option<&Arc<WatchHandle>>) {
        if let Some(records) = &self.records {
            let state = locked(&records.state);
            self.forget_under(records, &state, app_id, owner);
        }
    }

    /// [`Self::forget`] for a record the boot step cannot prove: one this start has written since is left. Answers
    /// whether the record was removed.
    pub(crate) fn forget_unproven(&self, app_id: &str) -> bool {
        let Some(records) = &self.records else {
            return false;
        };
        let state = locked(&records.state);
        !state.written.contains(app_id) && self.forget_under(records, &state, app_id, None)
    }

    fn forget_under(
        &self,
        records: &Records,
        _held: &MutexGuard<'_, RecordsState>,
        app_id: &str,
        owner: Option<&Arc<WatchHandle>>,
    ) -> bool {
        let another = self
            .get(app_id)
            .is_some_and(|running| !owner.is_some_and(|owner| Arc::ptr_eq(owner, &running)));
        if another {
            return false;
        }
        match remove_followed(&records.app_folder, app_id) {
            Ok(()) => true,
            Err(e) => {
                log::warn!(
                    "SteamGame.follow: appId {app_id}: could not remove its record ({})",
                    e.word()
                );
                false
            }
        }
    }

    /// Registers `handle` as `app_id`'s watch, answering the one it replaced.
    pub fn insert(&self, app_id: &str, handle: Arc<WatchHandle>) -> Option<Arc<WatchHandle>> {
        locked(&self.handed_over).remove(app_id);
        locked(&self.watches).insert(app_id.to_string(), handle)
    }

    /// Registers `handle` as `app_id`'s watch unless one is running, in one step: `None` when it was
    /// registered, else the running watch (left in place).
    pub fn insert_new(&self, app_id: &str, handle: Arc<WatchHandle>) -> Option<Arc<WatchHandle>> {
        let mut watches = locked(&self.watches);
        if let Some(running) = watches.get(app_id) {
            return Some(running.clone());
        }
        watches.insert(app_id.to_string(), handle);
        // A new watch owns the game from here: it is no longer one handed to the poller.
        locked(&self.handed_over).remove(app_id);
        None
    }

    /// Records that `app_id`'s watch ended because the RunningAppID poller reports the game (a posix watch hands a
    /// running game over, see `Watch::run_posix`): the game still counts as followed while the poller reports it.
    fn hand_over(&self, app_id: &str) {
        locked(&self.handed_over).insert(app_id.to_string());
    }

    /// The games GameLib launched through Steam and still follows as playing, sorted (98.5-32): the ids whose
    /// watch has sent `playing` and not `done`, has not finished and was not cancelled, and the ids a posix watch
    /// handed to the RunningAppID poller while the poller still reports them. A Steam game the user started
    /// outside GameLib has no watch and was never handed over, so it is never listed.
    ///
    /// `poller` reads the id the poller reports now (`steampoll_running_last_app_id`, see [`poller_app_id`]); it is
    /// called only when a game is handed over, so a quit with no such game asks nothing. An id is dropped for good once
    /// the poller reports another id or none; a read that fails keeps every handed-over id (fail closed, D-03).
    /// Otherwise one look at the maps under their locks: no scan and no wait.
    pub fn playing_app_ids(&self, poller: impl FnOnce() -> Result<String, String>) -> Vec<String> {
        // The handles are cloned out first so the map's lock is not held while a run's state is locked.
        let handles: Vec<(String, Arc<WatchHandle>)> = locked(&self.watches)
            .iter()
            .map(|(id, handle)| (id.clone(), handle.clone()))
            .collect();
        let mut ids: BTreeSet<String> = handles
            .into_iter()
            .filter(|(_, handle)| handle.is_playing())
            .map(|(id, _)| id)
            .collect();
        let handed: Vec<String> = locked(&self.handed_over).iter().cloned().collect();
        if !handed.is_empty() {
            match poller() {
                Ok(current) => {
                    let mut set = locked(&self.handed_over);
                    set.retain(|id| *id == current);
                    ids.extend(set.iter().cloned());
                }
                Err(_) => ids.extend(handed),
            }
        }
        ids.into_iter().collect()
    }

    /// `app_id`'s running watch.
    pub fn get(&self, app_id: &str) -> Option<Arc<WatchHandle>> {
        locked(&self.watches).get(app_id).cloned()
    }

    /// Removes `app_id`'s watch only when it is still `handle` (the TS
    /// `if (registry.get(appId) === entry) registry.delete(appId)`). `true` when it was removed.
    pub fn remove_if(&self, app_id: &str, handle: &Arc<WatchHandle>) -> bool {
        let mut watches = locked(&self.watches);
        if watches.get(app_id).is_some_and(|h| Arc::ptr_eq(h, handle)) {
            watches.remove(app_id);
            return true;
        }
        false
    }
}

/// What [`cancel_watch`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchCancel {
    /// A watch was running and is now cancelled.
    pub cancelled: bool,
    /// That watch had shown `launching`, so the frontend holds a Playing state only a `done` ends.
    pub shown: bool,
    /// The earliest start stamp known of the launch's processes, for the stop of its declared launcher.
    pub launch_stamp: Option<u64>,
}

/// `cancelSteamLaunchWatch`: cancels `app_id`'s running watch, if any, and drops it from the registry.
/// The watch sends nothing more; Stop owns the terminal frame.
pub fn cancel_watch(registry: &WatchRegistry, app_id: &str) -> WatchCancel {
    cancel(registry, app_id, false)
}

/// [`cancel_watch`] as GameLib's quit does it (quick 261231-fqv): the watch keeps its record, because the quit may leave
/// something of the game open, and a game it did end fails the proof at the next start.
pub(crate) fn cancel_watch_for_quit(registry: &WatchRegistry, app_id: &str) -> WatchCancel {
    cancel(registry, app_id, true)
}

fn cancel(registry: &WatchRegistry, app_id: &str, quit: bool) -> WatchCancel {
    // A Stop ends the game, so it is no longer one handed to the poller either.
    locked(&registry.handed_over).remove(app_id);
    let Some(handle) = locked(&registry.watches).remove(app_id) else {
        return WatchCancel {
            cancelled: false,
            shown: false,
            launch_stamp: None,
        };
    };
    let shown = handle.shown();
    // Set before the token, so a watch that sees the cancel sees it.
    handle.quit.store(quit, Ordering::SeqCst);
    handle.token.cancel();
    handle.notify();
    let launch_stamp = *locked(&handle.launch_stamp);
    WatchCancel {
        cancelled: true,
        shown,
        launch_stamp,
    }
}

// ---------------------------------------------------------------------------------------------
// The poller claim (win32)
// ---------------------------------------------------------------------------------------------

type OnLand = Box<dyn FnOnce(Option<u64>) + Send + 'static>;

enum ClaimState {
    /// The hold has been sent and has not answered: what to run once it does, in order.
    Pending(Vec<OnLand>),
    /// The claim id the hold answered, `None` for a failed or empty hold (nothing to release).
    Landed(Option<u64>),
}

/// The RunningAppID poller's claim on one appId (`PollerRelease`). The watch decides on `launching` and
/// sends the release only once the claim has landed, in that order.
#[derive(Clone)]
pub struct ClaimTicket {
    cell: Arc<Mutex<ClaimState>>,
}

impl ClaimTicket {
    /// A claim that has landed with `claim_id`.
    pub fn landed(claim_id: Option<u64>) -> ClaimTicket {
        ClaimTicket {
            cell: Arc::new(Mutex::new(ClaimState::Landed(claim_id))),
        }
    }

    /// A claim still in flight; [`ClaimTicket::land`] settles it.
    pub fn pending() -> ClaimTicket {
        ClaimTicket {
            cell: Arc::new(Mutex::new(ClaimState::Pending(Vec::new()))),
        }
    }

    /// Settles a pending claim with `claim_id` and runs what waited for it, on this thread, in order. A
    /// claim that has already landed keeps its first id.
    pub fn land(&self, claim_id: Option<u64>) {
        let queued = {
            let mut state = locked(&self.cell);
            match &mut *state {
                ClaimState::Landed(_) => return,
                ClaimState::Pending(queued) => {
                    let queued = std::mem::take(queued);
                    *state = ClaimState::Landed(claim_id);
                    queued
                }
            }
        };
        for then in queued {
            then(claim_id);
        }
    }

    /// Whether the claim has landed.
    pub fn is_landed(&self) -> bool {
        matches!(*locked(&self.cell), ClaimState::Landed(_))
    }

    /// Runs `then` with the claim id now when the claim has landed, else once it does.
    fn when_landed(&self, then: OnLand) {
        let claim_id = {
            let mut state = locked(&self.cell);
            match &mut *state {
                ClaimState::Pending(queued) => {
                    queued.push(then);
                    return;
                }
                ClaimState::Landed(claim_id) => *claim_id,
            }
        };
        then(claim_id);
    }
}

/// How a win32 watch takes the poller's claim (`pollerHold`): `steampoll_running_hold` through
/// [`LaunchCtx::poll`]. ports.rs is frozen, so this narrow seam lives here.
pub trait RunningClaims: Send + Sync + 'static {
    /// Sends the hold for `app_id` and answers its ticket.
    fn hold(&self, ctx: &LaunchCtx, app_id: &str) -> ClaimTicket;
}

/// The production claim: the steampoll hold is an in-process call, so the ticket has landed when it is
/// answered. A failed hold is logged and leaves nothing to release (the TS `rustPollerHold`).
pub struct PollRunningClaims;

impl RunningClaims for PollRunningClaims {
    fn hold(&self, ctx: &LaunchCtx, app_id: &str) -> ClaimTicket {
        match ctx
            .poll
            .op(RUNNING_HOLD, json!({ "appId": app_id_number(app_id) }))
        {
            Ok(claim_id) => ClaimTicket::landed(claim_id.as_u64()),
            Err(e) => {
                log::warn!("SteamGame.watch: running poll claim for {app_id} failed: {e}");
                ClaimTicket::landed(None)
            }
        }
    }
}

/// `Number(appId)` on the wire: the number, or `null` for a non-numeric appId.
fn app_id_number(app_id: &str) -> Value {
    app_id
        .parse::<u64>()
        .map(Value::from)
        .unwrap_or(Value::Null)
}

/// JavaScript's `String(value)` for a poller reply.
fn js_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The id the RunningAppID poller reports now, as JavaScript's `String(value)` prints it (`0`, `null` or empty when no game
/// runs, which no appId equals). The read [`WatchRegistry::playing_app_ids`] takes as its `poller`.
pub fn poller_app_id(ctx: &LaunchCtx) -> Result<String, String> {
    ctx.poll.op(LAST_APP_ID, Value::Null).map(|v| js_string(&v))
}

/// Sends `playing` again for every game a watch follows as playing, for a page that has just loaded. The games handed to
/// the RunningAppID poller are the poller's to announce. Answers how many it sent.
pub fn announce_playing(ctx: &LaunchCtx, watches: &WatchRegistry) -> usize {
    let handles: Vec<(String, Arc<WatchHandle>)> = locked(&watches.watches)
        .iter()
        .map(|(id, handle)| (id.clone(), handle.clone()))
        .collect();
    handles
        .iter()
        .filter(|(app_id, handle)| {
            handle.if_playing(|| {
                ctx.frontend.emit(
                    GAME_STATUS_UPDATE,
                    json!([{ "appName": app_id, "runner": "steam", "status": "playing" }]),
                );
            })
        })
        .count()
}

// ---------------------------------------------------------------------------------------------
// Options, the host and the start answer
// ---------------------------------------------------------------------------------------------

/// The watch's options (`SteamLaunchWatchOptions`), each with its TS default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchOptions {
    /// `pollMs`: the search interval (2000).
    pub poll: Duration,
    /// `startWindowMs`: how long a watch looks for the game before it gives up (90000).
    pub start_window: Duration,
    /// `psTimeoutMs`: the bound of each scan's listings; `None` is 5000 on posix, 15000 on win32.
    pub ps_timeout: Option<Duration>,
    /// `goneScans`: empty posix scans in a row that end a playing game (2).
    pub gone_scans: u32,
    /// `maxScanFailures`: failed scans in a row that end a playing game (10).
    pub max_scan_failures: u32,
    /// `alivePollMs`: the win32 tracking interval (500).
    pub alive_poll: Duration,
    /// `maxEmptyWhileReported`: empty win32 scans tolerated while Steam reports the appId (5).
    pub max_empty_while_reported: u32,
    /// `decideWaitMs`: the bound on [`WatchStart::wait_decided`] (1000).
    pub decide_wait: Duration,
    /// `noSuccessorGraceMs`: how long a follow with no declared launcher looks for a successor before the
    /// early exit's offer to play goes out (90.5-10, D-07: 10000). A game that declares a launcher waits for
    /// the whole start window instead (D-10). The posix watch of a Steam launch waits this long for a
    /// successor when Steam's game log closed a run that may be handing over, inside the start window.
    pub no_successor_grace: Duration,
}

impl Default for WatchOptions {
    fn default() -> WatchOptions {
        WatchOptions {
            poll: Duration::from_millis(2_000),
            start_window: Duration::from_millis(90_000),
            ps_timeout: None,
            gone_scans: 2,
            max_scan_failures: 10,
            alive_poll: Duration::from_millis(500),
            max_empty_while_reported: 5,
            decide_wait: Duration::from_millis(1_000),
            no_successor_grace: Duration::from_millis(10_000),
        }
    }
}

impl WatchOptions {
    /// The options from the wire object (`{pollMs, startWindowMs, ...}`): a member that is absent or
    /// not a non-negative integer keeps its default (the TS `??`).
    pub fn from_json(opts: &Value) -> WatchOptions {
        let ms = |key: &str| opts.get(key).and_then(Value::as_u64);
        let count = |key: &str| {
            opts.get(key)
                .and_then(Value::as_u64)
                .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        };
        let d = WatchOptions::default();
        WatchOptions {
            poll: ms("pollMs").map_or(d.poll, Duration::from_millis),
            start_window: ms("startWindowMs").map_or(d.start_window, Duration::from_millis),
            ps_timeout: ms("psTimeoutMs").map(Duration::from_millis),
            gone_scans: count("goneScans").unwrap_or(d.gone_scans),
            max_scan_failures: count("maxScanFailures").unwrap_or(d.max_scan_failures),
            alive_poll: ms("alivePollMs").map_or(d.alive_poll, Duration::from_millis),
            max_empty_while_reported: count("maxEmptyWhileReported")
                .unwrap_or(d.max_empty_while_reported),
            decide_wait: ms("decideWaitMs").map_or(d.decide_wait, Duration::from_millis),
            no_successor_grace: ms("noSuccessorGraceMs")
                .map_or(d.no_successor_grace, Duration::from_millis),
        }
    }

    fn ps_timeout_for(&self, win: bool) -> Duration {
        self.ps_timeout
            .unwrap_or(Duration::from_millis(if win { 15_000 } else { 5_000 }))
    }
}

/// What a watch reads beyond the [`LaunchCtx`]: the per-boot [`StopHost`] (its Steam libraries, its
/// process facts and the one [`WatchRegistry`] Stop cancels through), the poller claim and what hears of
/// a launch that ended with no game.
#[derive(Clone)]
pub struct WatchHost {
    pub stop: StopHost,
    pub claims: Arc<dyn RunningClaims>,
    pub misses: Arc<dyn LaunchMisses>,
}

impl WatchHost {
    /// The production host over the per-boot `stop` host and the shared notice seq.
    pub fn new(stop: StopHost, notice_seq: Arc<NoticeSeq>) -> WatchHost {
        WatchHost {
            stop,
            claims: Arc::new(PollRunningClaims),
            misses: Arc::new(MissNotice::new(
                notice_seq,
                Arc::new(crate::prod::persisted_steam_id64),
            )),
        }
    }
}

/// How [`start_watch`] began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchStatus {
    /// A new watch runs.
    Started,
    /// A watch for the appId was already running; it took the relaunch (`noteRelaunch`).
    AlreadyWatching,
    /// The watch thread could not be started; nothing watches the launch.
    NotStarted,
}

impl WatchStatus {
    /// The TS status (`started`, `already-watching`), and `not-started`.
    pub fn as_str(self) -> &'static str {
        match self {
            WatchStatus::Started => "started",
            WatchStatus::AlreadyWatching => "already-watching",
            WatchStatus::NotStarted => "not-started",
        }
    }
}

/// What [`start_watch`] answers (`StartSteamLaunchWatchResult`).
pub struct WatchStart {
    pub status: WatchStatus,
    handle: Option<Arc<WatchHandle>>,
    clock: Arc<dyn Clock>,
    /// When the decide wait ends (the ctx clock's ms), for a started watch.
    decide_by_ms: Option<u64>,
}

impl WatchStart {
    /// The watch this start began or joined.
    pub fn handle(&self) -> Option<&Arc<WatchHandle>> {
        self.handle.as_ref()
    }

    /// `launchingDecided` has settled: the watch sent `launching` or decided not to, was cancelled or
    /// ended, or the decide wait has passed. Always `true` for a start that began no watch.
    pub fn decided(&self) -> bool {
        let (Some(handle), Some(by)) = (&self.handle, self.decide_by_ms) else {
            return true;
        };
        handle.decided() || handle.is_cancelled() || self.clock.now_ms() >= by
    }

    /// `settled`: the watch has finished. A start that joined a running watch answers that watch's.
    pub fn settled(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.settled())
    }

    /// Blocks until [`WatchStart::decided`], so the launch op returns only once the watch has decided on
    /// `launching`; never past the decide wait.
    pub fn wait_decided(&self) {
        let Some(handle) = &self.handle else {
            return;
        };
        let mut st = handle.state();
        loop {
            if st.decided || handle.is_cancelled() {
                return;
            }
            let Some(by) = self.decide_by_ms else {
                return;
            };
            let now = self.clock.now_ms();
            if now >= by {
                return;
            }
            let left = Duration::from_millis(by - now).min(DECIDE_SLICE);
            st = handle
                .changed
                .wait_timeout(st, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The watch
// ---------------------------------------------------------------------------------------------

/// `startSteamLaunchWatch`: starts the per-launch watch for `app_id`, or hands a second Play to the one
/// already running. Never blocks: the watch runs on its own thread; [`WatchStart::wait_decided`] waits
/// for its `launching` decision. `log` is the launch's mark on Steam's game log ([`crate::steam_log::begin`],
/// macOS only), which the posix watch reads beside the folder; a Play that joins a running watch drops its own,
/// because the running watch reads on from its mark.
pub fn start_watch(
    ctx: &LaunchCtx,
    host: &WatchHost,
    app_id: &str,
    opts: WatchOptions,
    log: Option<SteamLaunchLog>,
) -> WatchStart {
    let clock = ctx.clock.clone();
    let now = clock.now_ms();
    let handle = WatchHandle::new();
    handle.state().origin_ms = now;
    if let Some(running) = host.stop.watches.insert_new(app_id, handle.clone()) {
        running.note_relaunch(now);
        running.relaunch_after_offer(|| send_status(ctx, app_id, "launching"));
        return WatchStart {
            status: WatchStatus::AlreadyWatching,
            handle: Some(running),
            clock,
            decide_by_ms: None,
        };
    }
    let registrant = ctx.register(WATCH_REGISTRANT);
    let watch = Arc::new(Watch {
        ctx: ctx.clone(),
        host: host.clone(),
        app_id: app_id.to_string(),
        opts,
        handle: handle.clone(),
        win: ctx.platform == "win32",
    });
    let name: String = app_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(24)
        .collect();
    let spawned = std::thread::Builder::new()
        .name(format!("steamlaunch-watch-{name}"))
        .spawn(move || watch.run(registrant, log));
    if let Err(e) = spawned {
        log::warn!("SteamGame.watch: could not start for {app_id}: {e}");
        host.stop.watches.remove_if(app_id, &handle);
        let mut st = handle.state();
        st.finished = true;
        st.decided = true;
        st.settled = true;
        drop(st);
        handle.notify();
        return WatchStart {
            status: WatchStatus::NotStarted,
            handle: None,
            clock,
            decide_by_ms: None,
        };
    }
    WatchStart {
        status: WatchStatus::Started,
        handle: Some(handle),
        clock,
        decide_by_ms: Some(now.saturating_add(opts.decide_wait.as_millis() as u64)),
    }
}

/// The two shapes of look [`start_follow`] takes for the process that took a direct launch over, by when
/// the leader exited (90.2-34).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowKind {
    /// The leader exited inside the early-exit window: look for a successor for the whole start window
    /// (a Steam relaunch or a launcher hand-off takes a moment to start the game).
    Early,
    /// The leader exited after the early window: one confirm scan, then follow what it finds or end.
    Late,
    /// A game followed again at boot (quick 261231-fqv).
    Resumed,
}

impl FollowKind {
    fn as_str(self) -> &'static str {
        match self {
            FollowKind::Early => "early",
            FollowKind::Late => "late",
            FollowKind::Resumed => "resumed",
        }
    }
}

/// Why a follow ended, for its one end line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FollowEnd {
    /// The pids under the folder were gone for `goneScans` scans in a row.
    Gone,
    /// The RunningAppID poller stopped reporting the appId, and no pid is left under the folder.
    ClaimEnded,
    /// Nothing took the game over inside the start window.
    WindowEnded,
    /// The confirm scan of a late exit found no successor.
    NoSuccessor,
    /// Too many scans in a row failed while a successor was followed.
    ScanFailures,
    /// Stop (or exit) ended the follow; it sends nothing.
    Cancelled,
}

impl FollowEnd {
    fn why(self) -> &'static str {
        match self {
            FollowEnd::Gone => "the game is gone",
            FollowEnd::ClaimEnded => "the RunningAppID claim ended",
            FollowEnd::WindowEnded => "no successor within the start window",
            FollowEnd::NoSuccessor => "no successor at the confirm scan",
            FollowEnd::ScanFailures => "the scans kept failing",
            FollowEnd::Cancelled => "cancelled by Stop or exit",
        }
    }
}

/// A launcher root the game's own files declare (quick 261206-shw): a folder outside the install folder
/// that a launched game hands over to (Paradox's `~/Library/Application Support/Paradox Interactive/`).
/// `name` is the launcher's table name for the log; the `root` path is never logged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LauncherRoot {
    pub name: &'static str,
    pub root: String,
}

/// The longest a stopped follow waits for the game's processes to be gone before it calls [`Handoff::on_end`].
const STOPPED_WAIT: Duration = Duration::from_secs(15);

/// What a direct launch hands the follow besides the install folder (quick 261206-shw). The default means
/// no launcher, no start stamp and no owed notice, which is the follow as 90.2-34 built it.
#[derive(Default)]
pub struct Handoff {
    /// The launcher the game declares, followed alongside the install folder.
    pub launcher: Option<LauncherRoot>,
    /// The launch process's start stamp: only a launcher process stamped at or after it is a successor.
    /// Both stamps come from the same source (`StampedKill::stamp_of`), so the units match.
    pub after_stamp: Option<u64>,
    /// The offer to play the early exit owes. Called by the follow, at most once and before its `done`,
    /// when no successor has shown by the grace (no declared launcher) or by the start window's end (a
    /// declared launcher, D-10); never after a Stop. Dropped uncalled on every other end, including when
    /// Steam attached to the launched process (the launch worked, 90.5-20).
    pub on_no_successor: Option<Box<dyn FnOnce() + Send + 'static>>,
    /// Called at most once, on the first pass whose RunningAppID claim is true, whether or not the game's
    /// processes showed first (90.5-12, D-07). Only for a follow the caller armed; never after a Stop.
    pub on_claim: Option<Box<dyn FnOnce() + Send + 'static>>,
    /// Called at most once, on the first pass where a follow that has seen no successor sees the game's
    /// (or the declared launcher's) processes with no claim: another process took the launch over (90.5-12,
    /// D-07). Only for a follow the caller armed; never after a Stop.
    pub on_other_successor: Option<Box<dyn FnOnce() + Send + 'static>>,
    /// The launch's mark on Steam's game log, macOS only (90.5-15, D-11). The follow reads it once per pass
    /// and a Steam launch seen there is a claim, because Mac Steam writes no RunningAppID. It is read for
    /// the attach too (Steam attaching to the pid GameLib spawned): evidence the launch ran, never a claim
    /// (90.5-20).
    pub claim_log: Option<SteamLaunchLog>,
    /// Called once when the follow is over and the game with it, a Stop included (quick 261229-txd: the after
    /// script). Not called when GameLib is quitting, nor by a follow that never started.
    pub on_end: Option<Box<dyn FnOnce() + Send + 'static>>,
    /// The processes a resumed follow has proven ([`FollowKind::Resumed`]); empty for every other follow.
    pub known: Vec<RecordMember>,
}

/// What the follow itself calls, taken out of the [`Handoff`] so the loop owns it (90.5-10).
struct FollowHooks {
    on_no_successor: Option<Box<dyn FnOnce() + Send + 'static>>,
    on_claim: Option<Box<dyn FnOnce() + Send + 'static>>,
    on_other_successor: Option<Box<dyn FnOnce() + Send + 'static>>,
    claim_log: Option<SteamLaunchLog>,
}

/// The follow (90.2-34, G-90.2-4-WATCH): after a game launched without Steam has lost its leader process
/// while GameLib did not kill it, this follows what took the game over, a Steam relaunch (the RunningAppID
/// poller reports the appId, or pids appear under `install_folder`) or a launcher hand-off (the game's pids
/// appear under the folder). The direct launch already sent `playing`; the follow sends no `launching`, no
/// second `playing`, and one `done` when the successor is gone (or when [`FollowKind::Early`]'s window ends
/// with nothing found, or [`FollowKind::Late`]'s confirm scan finds nothing).
///
/// It registers in the per-appId [`WatchRegistry`] as a shown watch, so Stop's [`cancel_watch`] ends it, the
/// stamped kill of the stop takes the successor and the stop sends its own single `done`; a cancelled
/// follow sends nothing. It runs on a thread named `steamlaunch-watch-<appId>` holding a [`Registrant`] for
/// its whole life and napping in [`CANCEL_SLICE`] slices (D-19), so it signals nothing and holds no exit.
///
/// A [`Handoff`] with a declared launcher and the launch process's stamp adds one look: when the claim and
/// the install folder show nothing, the launcher's root is scanned too, and a process there that started at
/// or after the launch process counts as the successor (an already-open launcher has an earlier stamp and
/// never does). An owed offer to play ([`Handoff::on_no_successor`]) is dropped when any successor shows
/// (or Steam attached to the launched process) before it is due and is called once, from inside the follow loop, when it is due with none seen: at
/// `noSuccessorGraceMs` for a game with no declared launcher (the follow then keeps looking), at the start
/// window's end for a game that declares one (D-10). A Stop or cancel calls nothing. The other two hooks
/// ([`Handoff::on_claim`], [`Handoff::on_other_successor`], 90.5-12) are called from the same loop, each at
/// most once and never after a Stop: the claim's on the first claimed pass (even when pids showed first),
/// the takeover's on the first unclaimed pass that sees pids with nothing seen before. An owed offer is
/// also dropped when Steam's game log shows it attached to the launched process (90.5-20, D-12 case (b):
/// the launch worked), without counting as a claim (D-11).
///
/// The offer ends Playing with it (quick 261231-jk8): its `done` goes out right after the notice, not at the window's end.
/// A successor that shows after that is Playing again, and a Play that joins the follow then sends `launching`.
///
/// A [`FollowKind::Resumed`] follow has no direct launch before it (quick 261231-fqv): it sends `playing` itself,
/// holds the poller's claim, starts as seen with the proven pids of [`Handoff::known`], and names no folder in its
/// lines.
///
/// `AlreadyWatching` (a watch for the appId is running, left in place) and `NotStarted` mean no follow runs
/// and the caller owes the `done` (and any notice it deferred into the [`Handoff`]).
pub fn start_follow(
    ctx: &LaunchCtx,
    host: &WatchHost,
    app_id: &str,
    install_folder: &str,
    kind: FollowKind,
    opts: WatchOptions,
    handoff: Handoff,
) -> WatchStart {
    let clock = ctx.clock.clone();
    let now = clock.now_ms();
    let handle = WatchHandle::playing(now);
    handle.note_launch_stamps(handoff.after_stamp);
    if let Some(running) = host.stop.watches.insert_new(app_id, handle.clone()) {
        log::info!("SteamGame.follow: a watch already runs for appId {app_id}; not following");
        return WatchStart {
            status: WatchStatus::AlreadyWatching,
            handle: Some(running),
            clock,
            decide_by_ms: None,
        };
    }
    let registrant = ctx.register(WATCH_REGISTRANT);
    let watch = Arc::new(Watch {
        ctx: ctx.clone(),
        host: host.clone(),
        app_id: app_id.to_string(),
        opts,
        handle: handle.clone(),
        win: ctx.platform == "win32",
    });
    let name: String = app_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(24)
        .collect();
    let folder = install_folder.to_string();
    let spawned = std::thread::Builder::new()
        .name(format!("steamlaunch-watch-{name}"))
        .spawn(move || watch.run_follow(registrant, &folder, kind, handoff));
    if let Err(e) = spawned {
        log::warn!("SteamGame.follow: could not start for {app_id}: {e}");
        host.stop.watches.remove_if(app_id, &handle);
        let mut st = handle.state();
        st.finished = true;
        st.settled = true;
        drop(st);
        handle.notify();
        return WatchStart {
            status: WatchStatus::NotStarted,
            handle: None,
            clock,
            decide_by_ms: None,
        };
    }
    WatchStart {
        status: WatchStatus::Started,
        handle: Some(handle),
        clock,
        decide_by_ms: None,
    }
}

/// One running watch, shared by its thread and the claim's callbacks.
struct Watch {
    ctx: LaunchCtx,
    host: WatchHost,
    app_id: String,
    opts: WatchOptions,
    handle: Arc<WatchHandle>,
    win: bool,
}

impl Watch {
    /// The thread: the claim (win32), the search and the tracking, then [`Watch::finish`]. The
    /// registrant is held until the thread ends.
    fn run(self: Arc<Self>, registrant: Registrant, log: Option<SteamLaunchLog>) {
        log::info!(
            "SteamGame.watch: watching Steam-launched appId {}",
            self.app_id
        );
        let ticket = self
            .win
            .then(|| self.host.claims.hold(&self.ctx, &self.app_id));
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.clone().search(ticket.as_ref(), log)
        }));
        if ran.is_err() {
            log::warn!(
                "SteamGame.watch: launch watch for {} failed: it panicked",
                self.app_id
            );
        }
        self.finish(ticket.as_ref());
        drop(registrant);
    }

    fn search(self: Arc<Self>, ticket: Option<&ClaimTicket>, log: Option<SteamLaunchLog>) {
        if ticket.is_none() {
            // posix takes no claim and decides at once.
            self.decide_launching();
        }
        let folder = stop::resolve_install_folder(
            &self.ctx,
            self.host.stop.libraries.as_ref(),
            &self.app_id,
        );
        if let Some(ticket) = ticket {
            // win32 decides as soon as the claim lands, folder or not; a claim that lands after the
            // run has ended sends nothing.
            let me = self.clone();
            ticket.when_landed(Box::new(move |_| me.decide_launching()));
        }
        let Some(folder) = folder else {
            log::info!(
                "SteamGame.watch: no install folder for appId {}; not watching",
                self.app_id
            );
            return;
        };
        if self.stopped() {
            return;
        }
        log::info!(
            "SteamGame.watch: appId {}: looking for its game under {folder} ({})",
            self.app_id,
            if self.win {
                "Steam's RunningAppID, then the folder"
            } else if log.is_some() {
                "the RunningAppID poller, then the folder and Steam's game log"
            } else {
                "the RunningAppID poller, then the folder"
            }
        );
        if self.win {
            self.run_win32(&folder);
        } else {
            self.run_posix(&folder, log);
        }
    }

    /// Cancelled by Stop, or exit has begun.
    fn stopped(&self) -> bool {
        self.handle.is_cancelled() || self.ctx.shutting_down()
    }

    /// Sleeps `duration` on the ctx's clock in slices of at most [`CANCEL_SLICE`]. `false` when the
    /// watch was cancelled or exit began, `true` when the whole duration passed.
    fn nap(&self, duration: Duration) -> bool {
        let deadline = self
            .ctx
            .clock
            .now_ms()
            .saturating_add(duration.as_millis() as u64);
        loop {
            if self.stopped() {
                return false;
            }
            let now = self.ctx.clock.now_ms();
            if now >= deadline {
                return true;
            }
            let left = Duration::from_millis(deadline - now).min(CANCEL_SLICE);
            if !self.ctx.clock.sleep(left) {
                return false;
            }
        }
    }

    /// `sendGameStatusUpdate` for a Steam app (D-15): the frame to the frontend and the event to the bus.
    fn send(&self, status: &str) {
        send_status(&self.ctx, &self.app_id, status);
    }

    /// Runs `step` on the run state under its lock and sends the status it names, still under the lock,
    /// so no other frame of this watch interleaves.
    fn transition(&self, step: impl FnOnce(&mut RunState) -> Option<&'static str>) {
        let mut st = self.handle.state();
        if let Some(status) = step(&mut st) {
            self.send(status);
        }
        drop(st);
        self.handle.notify();
    }

    /// `pollerReports`: the RunningAppID poller reads this appId now. A failed read is `false`. The poller
    /// only: Steam's game log on macOS is read separately, by [`Self::run_posix`] and [`Self::follow`].
    fn poller_reports(&self) -> bool {
        self.ctx
            .poll
            .op(LAST_APP_ID, Value::Null)
            .is_ok_and(|last| js_string(&last) == self.app_id)
    }

    /// `readRunningAppId`: Steam's RunningAppID, 0 when none or unreadable.
    fn read_running_app_id(&self) -> u64 {
        self.ctx
            .poll
            .op(READ_RUNNING_APP_ID, json!({ "strict": false }))
            .ok()
            .and_then(|id| id.as_u64())
            .unwrap_or(0)
    }

    /// `decideLaunching`: send `launching` unless the poller reports the game (it was running before
    /// this Play), or the watch was cancelled, has sent `playing` or `done`, or has finished.
    ///
    /// A decision made at or after `origin + decide_wait` sends nothing (90.5-07, todo 16): Play's wait
    /// for the decision has answered by then, so a `launching` frame would arrive after Play returned.
    /// The recorded TypeScript sent it anyway.
    fn decide_launching(&self) {
        let reports = self.poller_reports();
        let stopped = self.stopped();
        let now = self.ctx.clock.now_ms();
        let decide_wait = self.opts.decide_wait.as_millis() as u64;
        let shown = &self.handle;
        self.transition(|st| {
            st.decided = true;
            let late = now >= st.origin_ms.saturating_add(decide_wait);
            if reports || stopped || late || st.done_sent || st.playing_sent || st.finished {
                return None;
            }
            st.launching_sent = true;
            shown.mark_shown();
            Some("launching")
        });
    }

    fn send_done(&self) {
        self.transition(|st| {
            st.done_sent = true;
            Some("done")
        });
    }

    /// Sends `playing` again after a relaunch (`reassert`).
    fn reassert(&self) {
        self.transition(|st| std::mem::take(&mut st.reassert).then_some("playing"));
    }

    /// `true` once the start window has passed since the origin.
    fn window_passed(&self) -> bool {
        self.since_origin() >= self.opts.start_window.as_millis() as u64
    }

    /// `true` once the no-successor grace has passed since the origin.
    fn grace_passed(&self) -> bool {
        self.since_origin() >= self.opts.no_successor_grace.as_millis() as u64
    }

    fn since_origin(&self) -> u64 {
        let origin = self.handle.state().origin_ms;
        self.ctx.clock.now_ms().saturating_sub(origin)
    }

    fn playing_sent(&self) -> bool {
        self.handle.state().playing_sent
    }

    fn scan(&self, folder: &str) -> Result<Vec<StampedPid>, String> {
        procscan::pids_running_from_folder_within(
            &self.ctx,
            self.host.stop.procs.as_ref(),
            folder,
            Some(self.opts.ps_timeout_for(self.win)),
        )
    }

    fn listed(pids: &[StampedPid]) -> String {
        pids.iter()
            .map(|p| p.pid.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether `done` waits because the run the log just closed may be handing over to another process. On
    /// 2026-11-27 Steam logged `Remove` at :18 and the launcher's attach at :20, wider than two looks. An
    /// ordinary short game writes the same lines, so only time tells them apart: the wait holds for a run
    /// Steam's launch line opened and nothing attached to, until the start window has passed or
    /// `noSuccessorGraceMs` has passed since `down_since`, the first look that saw the game down.
    fn may_be_handing_over(&self, log: Option<&SteamLaunchLog>, down_since: u64) -> bool {
        log.is_some_and(SteamLaunchLog::may_hand_over)
            && !self.window_passed()
            && self.ctx.clock.now_ms().saturating_sub(down_since)
                < self.opts.no_successor_grace.as_millis() as u64
    }

    /// Hands one look that saw the game up to the record.
    fn keep_look(&self, kept: &mut Kept, found: &[RecordMember]) {
        kept.look(
            &self.ctx,
            &self.host.stop.watches,
            &self.app_id,
            Some(&self.handle),
            found,
        );
    }

    /// `runPosix`.
    fn run_posix(&self, folder: &str, mut log: Option<SteamLaunchLog>) {
        let app_id = &self.app_id;
        let mut gone = 0u32;
        let mut fails = 0u32;
        // The clock of the first look in a row that saw the game down.
        let mut down_since = None;
        // The game was already running at Play (the poller reports it and this watch sent nothing): it is
        // followed through the install folder instead of being handed back, so the card shows playing,
        // Stop's cancel finds the handle, and `done` follows the exit.
        let mut running_at_play = false;
        let mut kept = Kept::new(&[]);
        loop {
            if !self.nap(self.opts.poll) {
                return;
            }
            if !running_at_play && self.poller_reports() {
                let (sent_any, running) = {
                    let st = self.handle.state();
                    (
                        st.launching_sent || st.playing_sent || st.done_sent,
                        (st.launching_sent || st.playing_sent) && !st.done_sent,
                    )
                };
                if sent_any {
                    if running && !self.stopped() {
                        // The poller reports the game this watch followed: it keeps counting as followed while the
                        // poller reports it (98.5-32).
                        self.host.stop.watches.hand_over(app_id);
                    }
                    return;
                }
                running_at_play = true;
                log::info!("SteamGame.watch: appId {app_id} was already running at Play; following it through {folder}");
            }
            self.reassert();
            let scanned = self.scan(folder);
            if self.stopped() {
                return;
            }
            // Steam's game log, once per look whatever the scan found, so it is never behind the folder.
            if let Some(log) = log.as_mut() {
                log.poll(self.ctx.files.as_ref());
                let named = kept.name(&self.ctx, log.take_new_pids());
                self.handle.note_launch_stamps(named);
            }
            let in_folder = scanned.as_ref().is_ok_and(|pids| !pids.is_empty());
            // A run the log leaves open (Steam crashed or was force quit, so no `Remove` line came) counts
            // only while Steam still runs; a probe that cannot tell keeps it, as in [`Self::follow`].
            let by_log = !in_folder
                && log.as_ref().is_some_and(SteamLaunchLog::run_open)
                && crate::adoption::mac_steam_running(&self.ctx) != Some(false);
            if self.stopped() {
                return;
            }
            if in_folder || by_log {
                gone = 0;
                fails = 0;
                down_since = None;
                let listed = scanned
                    .as_ref()
                    .map(|pids| Self::listed(pids))
                    .unwrap_or_default();
                let shown = &self.handle;
                self.transition(|st| {
                    if st.playing_sent {
                        return None;
                    }
                    st.playing_sent = true;
                    shown.mark_shown();
                    if in_folder {
                        log::info!(
                            "SteamGame.watch: appId {app_id} running: pids [{listed}] under {folder}"
                        );
                    } else {
                        log::info!(
                            "SteamGame.watch: appId {app_id} running: Steam's game log lists it as running"
                        );
                    }
                    Some("playing")
                });
                let found: Vec<RecordMember> = scanned
                    .as_ref()
                    .map(|pids| pids.iter().map(recorded_pid).collect())
                    .unwrap_or_default();
                self.handle
                    .note_launch_stamps(found.iter().map(|pid| pid.stamp));
                self.keep_look(&mut kept, &found);
                continue;
            }
            match scanned {
                Err(e) => {
                    fails += 1;
                    if self.playing_sent() && fails >= self.opts.max_scan_failures {
                        log::warn!("SteamGame.watch: appId {app_id}: {fails} consecutive scan failures ({e}); ending watch");
                        self.send_done();
                        return;
                    }
                }
                Ok(_) => {
                    fails = 0;
                    if self.playing_sent() {
                        gone += 1;
                        let since = *down_since.get_or_insert_with(|| self.ctx.clock.now_ms());
                        if gone >= self.opts.gone_scans
                            && !self.may_be_handing_over(log.as_ref(), since)
                        {
                            log::info!("SteamGame.watch: appId {app_id} no longer running");
                            self.send_done();
                            return;
                        }
                    }
                }
            }
            if !self.playing_sent() && self.window_passed() {
                log::info!("SteamGame.watch: appId {app_id}: no process within start window");
                if !running_at_play {
                    self.handle.state().window_ended = true;
                }
                return;
            }
        }
    }

    /// `runWin32`: Searching, then Tracking.
    fn run_win32(&self, folder: &str) {
        let app_id = &self.app_id;
        let wanted = app_id.parse::<u64>().ok();
        let mut tracked: Vec<StampedPid>;
        let mut empties = 0u32;
        let mut kept = Kept::new(&[]);

        // Searching: a cheap RunningAppID read gates each CIM scan.
        loop {
            if !self.nap(self.opts.poll) {
                return;
            }
            let running = self.read_running_app_id();
            if self.stopped() {
                return;
            }
            if wanted == Some(running) {
                // A failed scan here is retried at the next look. The TS counted it, but the count was
                // reset by the success that ends Searching, so Tracking always starts from 0.
                let pids = self.scan(folder).ok();
                if self.stopped() {
                    return;
                }
                if let Some(pids) = pids {
                    if !pids.is_empty() {
                        let listed = Self::listed(&pids);
                        tracked = pids;
                        let shown = &self.handle;
                        self.transition(|st| {
                            shown.mark_shown();
                            st.playing_sent = true;
                            st.reassert = false;
                            log::info!(
                                "SteamGame.watch: appId {app_id} running: pids [{listed}] under {folder}"
                            );
                            Some("playing")
                        });
                        let found: Vec<RecordMember> = tracked.iter().map(recorded_pid).collect();
                        self.keep_look(&mut kept, &found);
                        break;
                    }
                    empties += 1;
                    if empties >= self.opts.max_empty_while_reported {
                        log::info!("SteamGame.watch: appId {app_id}: Steam reports it running but no process under {folder}; leaving it to the RunningAppID poller");
                        return;
                    }
                }
            } else {
                empties = 0;
            }
            if self.window_passed() {
                log::info!("SteamGame.watch: appId {app_id}: no process within start window");
                // A look that read this appId, with a failed or empty scan, is not a miss.
                if wanted != Some(running) {
                    self.handle.state().window_ended = true;
                }
                return;
            }
        }

        // Tracking: in-process liveness by start stamp, one confirm scan when every pid is gone.
        let mut fails = 0u32;
        loop {
            if !self.nap(self.opts.alive_poll) {
                return;
            }
            self.reassert();
            tracked.retain(|t| self.ctx.kill.stamp_of(t.pid) == Some(t.stamp));
            if !tracked.is_empty() {
                continue;
            }
            let pids = match self.scan(folder) {
                Ok(pids) => Some(pids),
                Err(e) => {
                    fails += 1;
                    if self.stopped() {
                        return;
                    }
                    if fails >= self.opts.max_scan_failures {
                        log::warn!("SteamGame.watch: appId {app_id}: {fails} consecutive scan failures ({e}); ending watch");
                        self.send_done();
                        return;
                    }
                    None
                }
            };
            if self.stopped() {
                return;
            }
            let Some(pids) = pids else {
                continue;
            };
            fails = 0;
            if !pids.is_empty() {
                log::info!(
                    "SteamGame.watch: appId {app_id}: tracked pids exited; now tracking [{}]",
                    Self::listed(&pids)
                );
                tracked = pids;
                let found: Vec<RecordMember> = tracked.iter().map(recorded_pid).collect();
                self.keep_look(&mut kept, &found);
                continue;
            }
            log::info!("SteamGame.watch: appId {app_id} no longer running");
            self.send_done();
            return;
        }
    }

    /// The follow's thread: [`Watch::follow`], then its one `done` (unless it was cancelled), then
    /// [`Watch::finish`]. The registrant is held until the thread ends.
    fn run_follow(
        self: Arc<Self>,
        registrant: Registrant,
        folder: &str,
        kind: FollowKind,
        handoff: Handoff,
    ) {
        // A resumed follow's lines are its own and name no folder.
        let resumed = kind == FollowKind::Resumed;
        if resumed {
            log::info!(
                "SteamGame.follow: following appId {} again after a restart",
                self.app_id
            );
        } else {
            log::info!(
                "SteamGame.follow: following appId {} after its launch process ended ({} look) under {folder}",
                self.app_id,
                kind.as_str()
            );
        }
        let launcher = handoff
            .launcher
            .as_ref()
            .zip(handoff.after_stamp)
            .map(|(l, stamp)| (l.name, l.root.as_str(), stamp));
        if let Some((name, _, _)) = launcher.filter(|_| !resumed) {
            log::info!(
                "SteamGame.follow: appId {}: also looking for the {name}'s processes started after the launch",
                self.app_id
            );
        }
        if handoff.claim_log.is_some() && !resumed {
            log::info!(
                "SteamGame.follow: appId {}: also watching Steam's game log for a Steam launch",
                self.app_id
            );
        }
        // The claim on every platform: the poller says nothing about a game a follow speaks for, so one `done` goes out.
        let ticket = resumed.then(|| self.host.claims.hold(&self.ctx, &self.app_id));
        if resumed {
            self.transition(|st| (!st.done_sent && !self.stopped()).then_some("playing"));
        }
        let on_end = handoff.on_end;
        let stop_launcher = handoff.launcher.clone().zip(handoff.after_stamp);
        let known = handoff.known;
        let hooks = FollowHooks {
            on_no_successor: handoff.on_no_successor,
            on_claim: handoff.on_claim,
            on_other_successor: handoff.on_other_successor,
            claim_log: handoff.claim_log,
        };
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.follow(folder, kind, launcher, hooks, known)
        }));
        let end = match ran {
            Ok(end) => end,
            Err(_) => {
                log::warn!(
                    "SteamGame.follow: follow for {} failed: it panicked",
                    self.app_id
                );
                FollowEnd::ScanFailures
            }
        };
        log::info!(
            "SteamGame.follow: appId {} follow ended: {}",
            self.app_id,
            end.why()
        );
        if end != FollowEnd::Cancelled {
            self.send_follow_done();
        }
        self.finish(ticket.as_ref());
        if let Some(on_end) = on_end {
            if end == FollowEnd::Cancelled {
                self.wait_until_stopped(folder, stop_launcher.as_ref());
            }
            if !self.ctx.shutting_down() {
                on_end();
            }
        }
        drop(registrant);
    }

    /// Waits, at most [`STOPPED_WAIT`], until a Stop has ended every process under `folder`
    /// and every process of the launch under its declared launcher's root.
    fn wait_until_stopped(&self, folder: &str, launcher: Option<&(LauncherRoot, u64)>) {
        let deadline = self.ctx.clock.now_ms() + STOPPED_WAIT.as_millis() as u64;
        while self.ctx.clock.now_ms() < deadline {
            if self.scan(folder).is_ok_and(|found| found.is_empty())
                && launcher.is_none_or(|(launcher, after)| {
                    self.scan(&launcher.root)
                        .is_ok_and(|found| found.iter().all(|pid| pid.stamp < *after))
                })
                || !self.ctx.clock.sleep(CANCEL_SLICE)
            {
                return;
            }
        }
    }

    /// The follow's one `done`, never after a cancel (Stop owns the terminal frame then) or a second time.
    fn send_follow_done(&self) {
        self.transition(|st| {
            if st.done_sent || self.stopped() {
                return None;
            }
            st.done_sent = true;
            Some("done")
        });
    }

    fn warn_scans_failed(&self, resumed: bool, fails: u32, error: &str) {
        let app_id = &self.app_id;
        if resumed {
            // The error can name the folder.
            log::warn!("SteamGame.follow: appId {app_id}: {fails} consecutive scan failures; ending follow");
        } else {
            log::warn!("SteamGame.follow: appId {app_id}: {fails} consecutive scan failures ({error}); ending follow");
        }
    }

    /// The follow loop (an owed offer to play is dropped when Steam's game log shows it attached to the
    /// launched process, 90.5-20). [`FollowKind::Early`] looks every `poll` until something shows up or the start
    /// window ends; [`FollowKind::Late`] looks once at once. What shows up is Steam's claim (the
    /// RunningAppID poller on Windows and Linux, plus Steam's own game log on macOS, where Mac Steam writes
    /// no RunningAppID: [`crate::steam_log`], D-11), a stamped pid under `folder`, or (a declared `launcher`, `(name, root, after_stamp)`) a pid under the
    /// launcher's root stamped at or after `after_stamp`; once seen, it is followed until `goneScans` looks
    /// in a row see none of them. The launcher root is looked at only when the claim and the folder show
    /// nothing.
    fn follow(
        &self,
        folder: &str,
        kind: FollowKind,
        launcher: Option<(&'static str, &str, u64)>,
        mut hooks: FollowHooks,
        known: Vec<RecordMember>,
    ) -> FollowEnd {
        let app_id = &self.app_id;
        let resumed = kind == FollowKind::Resumed;
        let mut kept = Kept::new(&known);
        let mut seen = resumed;
        let mut by_claim = false;
        let mut by_launcher = false;
        let mut gone = 0u32;
        let mut fails = 0u32;
        let mut first = true;
        loop {
            let at_once = first && kind != FollowKind::Early;
            first = false;
            if !at_once && !self.nap(self.opts.poll) {
                return FollowEnd::Cancelled;
            }
            // The RunningAppID poller, or (macOS) Steam's own game log: a launch Steam logged and has not
            // removed, or one logged since the last look while the claim hook is still owed (a game that
            // exited between two looks still fires it once).
            let by_poller = self.poller_reports();
            let log_state = hooks.claim_log.as_mut().map(|log| {
                let state = log.poll(self.ctx.files.as_ref());
                kept.name(&self.ctx, log.take_new_pids());
                state
            });
            // A run the log leaves open (Steam crashed or was force quit, so no `Remove` line came) is a
            // claim only while Steam still runs; a probe that cannot tell keeps it (90.5 WR-04).
            // A resumed follow reads the run list instead: after a restart there is no launch of its own to claim,
            // and every tracked process of the app is the game.
            let listed = if resumed {
                hooks
                    .claim_log
                    .as_ref()
                    .is_some_and(SteamLaunchLog::run_open)
            } else {
                log_state.is_some_and(|s| s.running)
            };
            let log_running = listed
                && (by_poller || crate::adoption::mac_steam_running(&self.ctx) != Some(false));
            let by_log =
                log_running || log_state.is_some_and(|s| s.launched && hooks.on_claim.is_some());
            let claim = by_poller || by_log;
            if self.stopped() {
                return FollowEnd::Cancelled;
            }
            // 90.5-20 (D-12 case (b)): Steam attached to the process GameLib launched, so the launch ran
            // and a quit is not a failed launch. The offer is dropped uncalled; `by_log` and `claim` are
            // untouched (D-11), and the follow keeps looking to the window end.
            if log_state.is_some_and(|s| s.attached) && hooks.on_no_successor.take().is_some() {
                log::info!(
                    "SteamGame.follow: appId {app_id}: Steam attached to the launched process; no offer"
                );
            }
            // A process the record proved is the game whatever a scan says.
            let proven = known
                .iter()
                .any(|p| self.ctx.kill.stamp_of(p.pid) == Some(p.stamp));
            let mut found_pids: Vec<RecordMember> = Vec::new();
            let mut failed = false;
            let mut launcher_look = false;
            if !claim {
                match self.scan(folder) {
                    Ok(found) => {
                        fails = 0;
                        found_pids = found.iter().map(recorded_pid).collect();
                    }
                    Err(e) => {
                        fails += 1;
                        failed = true;
                        if self.stopped() {
                            return FollowEnd::Cancelled;
                        }
                        if seen && !proven && fails >= self.opts.max_scan_failures {
                            self.warn_scans_failed(resumed, fails, &e);
                            return FollowEnd::ScanFailures;
                        }
                    }
                }
                if self.stopped() {
                    return FollowEnd::Cancelled;
                }
                if let (false, true, Some((_, root, after))) =
                    (failed, found_pids.is_empty(), launcher)
                {
                    match self.scan(root) {
                        Ok(found) => {
                            fails = 0;
                            found_pids = found
                                .iter()
                                .filter(|p| p.stamp >= after)
                                .map(recorded_pid)
                                .collect();
                            launcher_look = !found_pids.is_empty();
                        }
                        Err(e) => {
                            fails += 1;
                            failed = true;
                            if self.stopped() {
                                return FollowEnd::Cancelled;
                            }
                            if seen && !proven && fails >= self.opts.max_scan_failures {
                                self.warn_scans_failed(resumed, fails, &e);
                                return FollowEnd::ScanFailures;
                            }
                        }
                    }
                    if self.stopped() {
                        return FollowEnd::Cancelled;
                    }
                }
            }
            let pids = found_pids.len();
            if claim || pids > 0 || proven {
                gone = 0;
                if proven {
                    fails = 0;
                }
                self.keep_look(&mut kept, &found_pids);
                if resumed {
                    if by_claim != claim || by_launcher != launcher_look {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: still running ({})",
                            if claim {
                                "Steam lists it"
                            } else if launcher_look {
                                "its launcher's processes"
                            } else {
                                "its own processes"
                            }
                        );
                    }
                } else if !seen || by_claim != claim || by_launcher != launcher_look {
                    if claim && !by_poller {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: Steam's game log shows it launched the game; following"
                        );
                    } else if claim {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: Steam reports it running (RunningAppID); following"
                        );
                    } else if let (true, Some((name, _, _))) = (launcher_look, launcher) {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: the {name} took the launch over ({pids} process(es) started after the launch); following"
                        );
                    } else {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: {pids} process(es) running under {folder}; following"
                        );
                    }
                }
                if !seen && hooks.on_no_successor.is_some() {
                    log::info!(
                        "SteamGame.follow: appId {app_id}: a successor took the launch over; no offer to play"
                    );
                    hooks.on_no_successor = None;
                }
                // 90.5-12 (D-07): Steam's claim fires its hook on the first claimed pass (even when pids
                // showed first); a process takeover fires its hook on the first unclaimed pass that sees
                // pids. Each is taken, so it runs at most once; `stopped()` was checked above this pass.
                if claim {
                    hooks.on_other_successor = None;
                    if let Some(on_claim) = hooks.on_claim.take() {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: Steam claimed the launch; reporting it"
                        );
                        on_claim();
                    }
                } else if let Some(other) = hooks.on_other_successor.take() {
                    log::info!(
                        "SteamGame.follow: appId {app_id}: another process took the launch over; reporting it"
                    );
                    other();
                }
                if !seen {
                    // Playing ended with an offer, and the game came after all.
                    self.transition(|st| {
                        if st.playing_sent || self.stopped() {
                            return None;
                        }
                        st.offered = false;
                        st.done_sent = false;
                        st.playing_sent = true;
                        Some("playing")
                    });
                }
                seen = true;
                by_claim = claim;
                by_launcher = launcher_look;
                continue;
            }
            if seen {
                if !failed {
                    gone += 1;
                    if gone >= self.opts.gone_scans {
                        return if by_claim {
                            FollowEnd::ClaimEnded
                        } else {
                            FollowEnd::Gone
                        };
                    }
                }
            } else if kind == FollowKind::Late {
                return FollowEnd::NoSuccessor;
            } else {
                let window = self.window_passed();
                // D-10: a declared launcher holds the offer for the whole window; any other game offers at
                // the grace and keeps looking.
                let due = window || (launcher.is_none() && self.grace_passed());
                if due && !self.stopped() {
                    if let Some(offer) = hooks.on_no_successor.take() {
                        log::info!(
                            "SteamGame.follow: appId {app_id}: no successor seen; offering to play"
                        );
                        offer();
                        // The user was just told that the game did not start, so it is not Playing (quick 261231-jk8).
                        self.transition(|st| {
                            if st.done_sent || self.stopped() {
                                return None;
                            }
                            st.offered = true;
                            st.playing_sent = false;
                            st.done_sent = true;
                            Some("done")
                        });
                    }
                }
                if window {
                    return FollowEnd::WindowEnded;
                }
            }
        }
    }

    /// The TS `finally`: the run is over, its record is removed (unless exit has begun or the quit cancelled it),
    /// the registry forgets it, a watch that showed `launching` and
    /// never resolved it ends Launching (as Playing on posix when the poller already reads the game),
    /// and the claim is released (`true` when the watch sent `done` or was cancelled). A `done` sent here
    /// after the start window ended the search is followed by the miss report.
    fn finish(&self, ticket: Option<&ClaimTicket>) {
        let cancelled = self.handle.is_cancelled();
        let (terminal, fallback, window_ended) = {
            let mut st = self.handle.state();
            st.finished = true;
            st.decided = true;
            (
                st.done_sent || cancelled,
                st.launching_sent
                    && !st.playing_sent
                    && !st.done_sent
                    && !cancelled
                    && !self.ctx.shutting_down(),
                st.window_ended,
            )
        };
        self.handle.notify();
        // The record goes with the watch, unless exit has begun or the quit cancelled it: then the game may run on, and
        // the next start follows it.
        if !self.ctx.shutting_down() && !self.handle.quit.load(Ordering::SeqCst) {
            self.host
                .stop
                .watches
                .forget(&self.app_id, Some(&self.handle));
        }
        self.host.stop.watches.remove_if(&self.app_id, &self.handle);
        let mut not_detected = false;
        if fallback {
            let app_id = &self.app_id;
            if !self.poller_reports() {
                log::info!(
                    "SteamGame.watch: appId {app_id}: not detected running; ending Launching"
                );
                self.send("done");
                not_detected = true;
            } else if !self.win {
                // posix holds no claim, so the poller's own `playing` may predate our `launching`.
                log::info!("SteamGame.watch: appId {app_id}: the RunningAppID poller reports it running; ending Launching as Playing");
                self.host.stop.watches.hand_over(app_id);
                self.send("playing");
            }
        }
        if let Some(ticket) = ticket {
            let poll = self.ctx.poll.clone();
            let app_id = self.app_id.clone();
            ticket.when_landed(Box::new(move |claim_id| {
                let Some(claim_id) = claim_id else {
                    return;
                };
                let release = poll.op(
                    RUNNING_RELEASE,
                    json!({ "claimId": claim_id, "terminalSent": terminal }),
                );
                if let Err(e) = release {
                    log::warn!("SteamGame.watch: running poll release for {app_id} failed: {e}");
                }
            }));
        }
        // Before the run settles, so the watch's registrant is still held.
        if not_detected && window_ended {
            self.host.misses.missed(&self.ctx, &self.app_id);
        }
        self.handle.state().settled = true;
        self.handle.notify();
    }
}

#[cfg(test)]
mod tests {
    //! The registry, the decide-wait bound and the shutdown race over real threads and the production
    //! [`SystemClock`](crate::prod::SystemClock).

    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicU64;
    use std::time::Instant;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;

    use super::*;
    use crate::direct::{ACF_READ_UPDATE, NEXT_NOTICE_SEQ, STEAM_REQUEST_NOTICE};
    use crate::ports::{
        AuthTrigger, EngineOps, FileStat, Files, FlightBegin, Flights, Frontend, GameSpawn,
        GameStarted, InstallOps, LaunchOwner, LaunchPaths, LaunchStore, LaunchStoreName,
        NetworkState, Notifier, OnGameExit, Opener, PollOps, ProcSpawn, Recent, Signal, Signalled,
        SpawnOutput, SpawnRequest, StampedKill, SteamWindow, StoreEnrich,
    };
    use crate::procscan::ProcFacts;
    use crate::prod::{StdFiles, SteampollOps, SystemClock};
    use crate::stop::{SteamLibraries, TrackedRuns};

    #[test]
    fn cancel_answers_shown_and_drops_the_watch() {
        let registry = WatchRegistry::new();
        assert_eq!(
            cancel_watch(&registry, "1"),
            WatchCancel {
                cancelled: false,
                shown: false,
                launch_stamp: None
            }
        );
        let handle = WatchHandle::new();
        handle.mark_shown();
        registry.insert("1", handle.clone());
        let got = cancel_watch(&registry, "1");
        assert!(got.cancelled && got.shown && handle.is_cancelled());
        assert!(registry.get("1").is_none());
        assert!(!registry.remove_if("1", &handle));
    }

    /// Quick 261231-fqv: the record is written only for the registered watch, and no other watch removes it.
    #[test]
    fn only_the_registered_watch_writes_and_removes_the_record() {
        let dir = tempfile::tempdir().unwrap();
        let registry = WatchRegistry::keeping(dir.path().to_path_buf());
        let kept = || followed_games(dir.path()).len();
        let pids = [RecordMember { pid: 7, stamp: 9 }];
        let old = WatchHandle::new();
        let new = WatchHandle::new();
        registry.keep("1", Some(&old), &pids);
        assert_eq!(kept(), 0, "a handle that is not registered writes nothing");
        registry.insert("1", new.clone());
        registry.keep("1", None, &pids);
        assert_eq!(kept(), 0, "nor does a launch beside a watch");
        registry.keep("1", Some(&new), &pids);
        assert_eq!(kept(), 1);
        registry.forget("1", Some(&old));
        registry.forget("1", None);
        assert_eq!(kept(), 1, "left while another watch is registered");
        registry.forget("1", Some(&new));
        assert_eq!(kept(), 0);
    }

    /// A poller read no test of a registry without a handed-over game may make.
    fn no_poll() -> Result<String, String> {
        panic!("the poller is asked only when a game is handed over")
    }

    #[test]
    fn playing_app_ids_lists_only_runs_shown_playing_and_not_ended() {
        let registry = WatchRegistry::new();
        assert!(registry.playing_app_ids(no_poll).is_empty());
        // Launching only: the game has not shown itself running yet.
        let launching = WatchHandle::new();
        launching.state().launching_sent = true;
        registry.insert("1", launching);
        assert!(registry.playing_app_ids(no_poll).is_empty());
        registry.insert("30", WatchHandle::playing(0));
        registry.insert("2", WatchHandle::playing(0));
        // `done` sent, finished and cancelled runs do not count.
        let done = WatchHandle::playing(0);
        done.state().done_sent = true;
        registry.insert("3", done);
        let finished = WatchHandle::playing(0);
        finished.state().finished = true;
        registry.insert("4", finished);
        let cancelled = WatchHandle::playing(0);
        cancelled.token().cancel();
        registry.insert("5", cancelled);
        assert_eq!(registry.playing_app_ids(no_poll), ["2", "30"]);
        // A Stop's cancel drops the run from the list at once.
        cancel_watch(&registry, "2");
        assert_eq!(registry.playing_app_ids(no_poll), ["30"]);
    }

    #[test]
    fn announce_sends_playing_only_for_the_runs_still_playing() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake, "linux");
        let registry = WatchRegistry::new();
        registry.insert("1", WatchHandle::new());
        let done = WatchHandle::playing(0);
        done.state().done_sent = true;
        registry.insert("2", done);
        assert_eq!(announce_playing(&ctx, &registry), 0);
        registry.insert("3", WatchHandle::playing(0));
        assert_eq!(announce_playing(&ctx, &registry), 1);
        assert_eq!(*locked(&fake.statuses), ["playing"]);
    }

    #[test]
    fn a_handed_over_game_counts_while_the_poller_reports_it_and_never_after() {
        let registry = WatchRegistry::new();
        registry.hand_over("22000");
        // The poller reports it: counted, and counted again at the next look.
        for _ in 0..2 {
            assert_eq!(
                registry.playing_app_ids(|| Ok("22000".to_string())),
                ["22000"]
            );
        }
        // A failed poller read keeps it (fail closed).
        assert_eq!(
            registry.playing_app_ids(|| Err("poll:down".to_string())),
            ["22000"]
        );
        // The poller reports another game: dropped, and not back when it reports this one again.
        assert!(registry
            .playing_app_ids(|| Ok("730".to_string()))
            .is_empty());
        assert!(registry
            .playing_app_ids(|| Ok("22000".to_string()))
            .is_empty());
        // The poller reports none: dropped.
        registry.hand_over("22000");
        assert!(registry.playing_app_ids(|| Ok("0".to_string())).is_empty());
        assert!(registry.playing_app_ids(no_poll).is_empty());
    }

    #[test]
    fn a_game_the_user_started_themselves_never_counts_although_the_poller_reports_it() {
        let registry = WatchRegistry::new();
        // No watch, nothing handed over: the poller is not even asked.
        assert!(registry.playing_app_ids(no_poll).is_empty());
        // A different game was handed over: only that one counts.
        registry.hand_over("22000");
        assert!(registry
            .playing_app_ids(|| Ok("730".to_string()))
            .is_empty());
    }

    #[test]
    fn a_new_watch_or_a_stop_ends_the_hand_over_and_a_playing_watch_is_listed_once() {
        let registry = WatchRegistry::new();
        registry.hand_over("1");
        assert!(registry.insert_new("1", WatchHandle::new()).is_none());
        assert!(registry.playing_app_ids(no_poll).is_empty());
        registry.hand_over("2");
        cancel_watch(&registry, "2");
        assert!(registry.playing_app_ids(no_poll).is_empty());
        // A game both playing under a watch and handed over is one id.
        registry.insert("3", WatchHandle::playing(0));
        registry.hand_over("3");
        assert_eq!(registry.playing_app_ids(|| Ok("3".to_string())), ["3"]);
    }

    #[test]
    fn remove_if_keeps_a_newer_watch() {
        let registry = WatchRegistry::new();
        let old = WatchHandle::new();
        let new = WatchHandle::new();
        registry.insert("1", old.clone());
        registry.insert("1", new.clone());
        assert!(!registry.remove_if("1", &old));
        assert!(registry.remove_if("1", &new));
    }

    #[test]
    fn insert_new_leaves_the_running_watch() {
        let registry = WatchRegistry::new();
        let first = WatchHandle::new();
        assert!(registry.insert_new("1", first.clone()).is_none());
        let running = registry.insert_new("1", WatchHandle::new());
        assert!(running.is_some_and(|r| Arc::ptr_eq(&r, &first)));
    }

    #[test]
    fn options_read_the_wire_and_keep_the_defaults() {
        let opts = WatchOptions::from_json(&json!({ "startWindowMs": 6000, "pollMs": "x" }));
        assert_eq!(opts.start_window, Duration::from_millis(6_000));
        assert_eq!(opts.poll, Duration::from_millis(2_000));
        assert_eq!(opts.ps_timeout_for(false), Duration::from_millis(5_000));
        assert_eq!(opts.ps_timeout_for(true), Duration::from_millis(15_000));
    }

    #[test]
    fn a_pending_claim_runs_what_waited_in_order_once_it_lands() {
        let ticket = ClaimTicket::pending();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for n in 0..2 {
            let seen = seen.clone();
            ticket.when_landed(Box::new(move |id| locked(&seen).push((n, id))));
        }
        assert!(locked(&seen).is_empty() && !ticket.is_landed());
        ticket.land(Some(7));
        ticket.land(Some(8));
        assert_eq!(*locked(&seen), vec![(0, Some(7)), (1, Some(7))]);
    }

    const LIMIT: Duration = Duration::from_secs(5);

    /// Every port a posix or win32 watch touches: the poller never reports the app, the folder resolves,
    /// every scan is empty. `pending_claim` makes the win32 hold never land.
    #[derive(Default)]
    struct Fake {
        statuses: Mutex<Vec<String>>,
        pending_claim: bool,
        /// The pending ticket the last `hold` answered, so a test can land it late.
        held: Mutex<Option<ClaimTicket>>,
        /// The appId the RunningAppID poller reports, when a test says so.
        poller: Mutex<Option<String>>,
        /// The RunningAppID poller answers 0 on its first read and 900300 from the second on, so a test
        /// times nothing.
        reports_from_second_read: bool,
        poller_reads: AtomicU64,
        /// Steam's RunningAppID as a fresh read answers it (0: none).
        running: AtomicU64,
        /// The poll crate cannot answer the next notice seq.
        seq_fails: AtomicBool,
        /// Every process listing fails.
        scans_fail: bool,
        /// The `defaultSteamPath` setting, when a test sets one.
        steam_root: Option<PathBuf>,
        /// What the ACF update op answers (`Null`: no manifest).
        acf: Value,
        /// The ACF update op goes to the production poll crate.
        real_acf: bool,
        /// The args of every ACF update op.
        acf_args: Mutex<Vec<Value>>,
        /// Every `steamRequestNotice` payload, with the number of status frames sent before it.
        notices: Mutex<Vec<(usize, Value)>>,
        /// The pids that are alive, each stamped its number plus 1000.
        alive: Vec<u32>,
    }

    impl LaunchOwner for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:owner".to_string())
        }
        fn entry(&self, _app_id: &str) -> Option<Value> {
            Some(json!({ "title": "Fixture Game" }))
        }
        fn metadata(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn bridge_failed(&self, _app_id: &str) -> bool {
            false
        }
        fn running_bridged_app_id(&self) -> Result<u32, String> {
            Ok(0)
        }
    }
    impl PollOps for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            match op {
                RUNNING_HOLD => Ok(json!(7)),
                LAST_APP_ID if self.reports_from_second_read => {
                    Ok(match self.poller_reads.fetch_add(1, Ordering::SeqCst) {
                        0 => json!(0),
                        _ => json!("900300"),
                    })
                }
                LAST_APP_ID => Ok(locked(&self.poller)
                    .clone()
                    .map_or_else(|| json!(0), Value::String)),
                READ_RUNNING_APP_ID => Ok(json!(self.running.load(Ordering::SeqCst))),
                ACF_READ_UPDATE => {
                    locked(&self.acf_args).push(args.clone());
                    if self.real_acf {
                        PollOps::op(&SteampollOps, op, args)
                    } else {
                        Ok(self.acf.clone())
                    }
                }
                NEXT_NOTICE_SEQ if self.seq_fails.load(Ordering::SeqCst) => {
                    Err("fake:seq".to_string())
                }
                NEXT_NOTICE_SEQ => Ok(json!(41)),
                _ => Ok(Value::Null),
            }
        }
    }
    impl InstallOps for Fake {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            match op {
                "steaminstall_read_acf_installdir" => Ok(json!("Game")),
                _ => Err("fake:install".to_string()),
            }
        }
    }
    impl StoreEnrich for Fake {
        fn enrich(&self, _args: Value, _bound: Duration) -> Result<Value, String> {
            Err("fake:enrich".to_string())
        }
    }
    impl EngineOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:engine".to_string())
        }
    }
    impl AuthTrigger for Fake {
        fn note(&self, _trigger: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl Flights for Fake {
        fn begin(&self, _runner: &str, _app_name: &str) -> Result<FlightBegin, String> {
            Err("fake:flights".to_string())
        }
        fn wait(&self, _join_id: &str) -> Result<Value, String> {
            Err("fake:flights".to_string())
        }
        fn end(&self, _flight_id: &str, _result: Value) -> bool {
            false
        }
    }
    impl Recent for Fake {
        fn add(&self, _args: Value) -> Result<(), String> {
            Ok(())
        }
    }
    impl Notifier for Fake {
        fn show(&self, _title: &str, _body: &str) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl SteamWindow for Fake {
        fn raise(&self) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl Frontend for Fake {
        fn emit(&self, channel: &str, payload: Value) {
            if channel == STEAM_REQUEST_NOTICE {
                let before = locked(&self.statuses).len();
                locked(&self.notices).push((before, payload[0].clone()));
                return;
            }
            let status = payload[0]["status"].as_str().unwrap_or("?").to_string();
            locked(&self.statuses).push(status);
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }
    impl Opener for Fake {
        fn open(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl NetworkState for Fake {
        fn offline(&self) -> bool {
            false
        }
    }
    impl ProcSpawn for Fake {
        fn spawn(&self, _req: SpawnRequest) -> SpawnOutput {
            SpawnOutput {
                code: Some(if self.scans_fail { 2 } else { 0 }),
                ..SpawnOutput::default()
            }
        }
        fn spawn_game(
            &self,
            _game: GameSpawn,
            _on_exit: OnGameExit,
        ) -> Result<GameStarted, String> {
            Err("fake:spawn".to_string())
        }
    }
    impl StampedKill for Fake {
        fn stamp_of(&self, pid: u32) -> Option<u64> {
            self.alive.contains(&pid).then(|| u64::from(pid) + 1_000)
        }
        fn signal(&self, _pid: u32, _stamp: u64, _sig: Signal) -> Result<Signalled, String> {
            Ok(Signalled::Gone)
        }
    }
    impl LaunchStore for Fake {
        fn get(&self, _store: LaunchStoreName, _key: &str) -> Option<Value> {
            None
        }
        fn set(&self, _store: LaunchStoreName, _key: &str, _value: Value) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _store: LaunchStoreName, _key: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn keys(&self, _store: LaunchStoreName) -> Vec<String> {
            Vec::new()
        }
        fn global_settings(&self) -> Option<Value> {
            self.steam_root
                .as_ref()
                .map(|root| json!({ "defaultSteamPath": root }))
        }
        fn game_settings(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(
            &self,
            _app_id: &str,
            _record: Option<Value>,
        ) -> Result<bool, String> {
            Ok(false)
        }
        fn set_metadata_subkey(&self, _: &str, _: &str, _: Value) -> Result<bool, String> {
            Ok(false)
        }
    }
    impl Files for Fake {
        fn stat(&self, path: &Path) -> Option<FileStat> {
            StdFiles.stat(path)
        }
        fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String> {
            StdFiles.read(path, max_len)
        }
        fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            StdFiles.read_range(path, offset, len)
        }
        fn list_dir(&self, path: &Path, max_entries: usize) -> Result<Vec<String>, String> {
            StdFiles.list_dir(path, max_entries)
        }
    }
    impl SteamLibraries for Fake {
        fn steam_libraries(&self) -> Result<Vec<String>, String> {
            Ok(vec!["/fake/Steam".to_string()])
        }
    }
    impl ProcFacts for Fake {
        fn read_exe(&self, _pid: u32) -> Option<String> {
            None
        }
        fn realpath(&self, path: &str) -> String {
            path.to_string()
        }
        fn system_root(&self) -> Option<String> {
            None
        }
    }
    impl TrackedRuns for Fake {
        fn kill_tracked(&self, _runner: &str, _key: &str) -> Result<usize, String> {
            Ok(0)
        }
    }
    impl RunningClaims for Fake {
        fn hold(&self, ctx: &LaunchCtx, app_id: &str) -> ClaimTicket {
            if self.pending_claim {
                let ticket = ClaimTicket::pending();
                *locked(&self.held) = Some(ticket.clone());
                ticket
            } else {
                PollRunningClaims.hold(ctx, app_id)
            }
        }
    }

    /// A ctx on `platform` over `fake`, the production clock and its own [`Shutdown`].
    fn ctx(fake: &Arc<Fake>, platform: &'static str) -> LaunchCtx {
        let shutdown = Shutdown::new();
        LaunchCtx {
            owner: fake.clone(),
            poll: fake.clone(),
            install: fake.clone(),
            enrich: fake.clone(),
            auth: fake.clone(),
            engine: fake.clone(),
            flights: fake.clone(),
            recent: fake.clone(),
            notifier: fake.clone(),
            steam_window: fake.clone(),
            frontend: fake.clone(),
            opener: fake.clone(),
            network: fake.clone(),
            spawner: fake.clone(),
            kill: fake.clone(),
            store: fake.clone(),
            clock: Arc::new(SystemClock::new(shutdown.clone())),
            files: fake.clone(),
            paths: LaunchPaths {
                home: PathBuf::new(),
                app_folder: PathBuf::new(),
                user_data: PathBuf::new(),
                fixes: PathBuf::new(),
                bundled_fixes: PathBuf::new(),
                local_fixes: PathBuf::new(),
                built_bridge_shim64: PathBuf::new(),
            },
            catalog: Arc::new(Catalog::default()),
            platform,
            arch: "arm64",
            self_pids: Vec::new(),
            shutdown,
        }
    }

    fn host(fake: &Arc<Fake>) -> WatchHost {
        WatchHost {
            stop: StopHost {
                libraries: fake.clone(),
                procs: fake.clone(),
                tracked: fake.clone(),
                watches: Arc::new(WatchRegistry::new()),
            },
            claims: fake.clone(),
            misses: Arc::new(MissNotice::new(
                Arc::new(NoticeSeq::new()),
                Arc::new(|| None),
            )),
        }
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < LIMIT, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// T-90.2-23: a watch blocked in a one-minute poll sleep ends within 1 s of the shutdown token and
    /// drops its registrant, sending nothing more.
    #[test]
    fn watch_in_a_poll_sleep_ends_within_one_second_of_shutdown() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake, "darwin");
        let host = host(&fake);
        let opts = WatchOptions {
            poll: Duration::from_secs(60),
            decide_wait: LONG,
            ..WatchOptions::default()
        };
        let started = start_watch(&ctx, &host, "900300", opts, None);
        assert_eq!(started.status, WatchStatus::Started);
        started.wait_decided();
        assert_eq!(*locked(&fake.statuses), vec!["launching"]);
        // Past the decision and the folder: the watch is in its first poll sleep.
        std::thread::sleep(Duration::from_millis(150));
        assert!(!started.settled());

        let at = Instant::now();
        let still_held = ctx.shutdown.drain(Duration::from_secs(1));
        let took = at.elapsed();
        assert!(
            still_held.is_empty(),
            "the watch still held its registrant: {still_held:?}"
        );
        assert!(took < Duration::from_secs(1), "exit waited {took:?}");
        wait_until("the watch to settle", || started.settled());
        assert!(host.stop.watches.get("900300").is_none());
        assert_eq!(
            *locked(&fake.statuses),
            vec!["launching"],
            "no frame at exit"
        );
    }

    /// A cancel (Stop) ends a watch in a long poll sleep within a slice, with no frame of its own.
    #[test]
    fn cancel_ends_a_sleeping_watch_within_a_slice() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake, "darwin");
        let host = host(&fake);
        let opts = WatchOptions {
            poll: Duration::from_secs(60),
            decide_wait: LONG,
            ..WatchOptions::default()
        };
        let started = start_watch(&ctx, &host, "900300", opts, None);
        started.wait_decided();
        std::thread::sleep(Duration::from_millis(150));
        let at = Instant::now();
        let got = cancel_watch(&host.stop.watches, "900300");
        assert!(got.cancelled && got.shown);
        wait_until("the watch to settle", || started.settled());
        assert!(at.elapsed() < Duration::from_secs(1));
        assert_eq!(*locked(&fake.statuses), vec!["launching"]);
    }

    /// The decide wait bounds Play: a win32 claim that never lands leaves `launching` undecided, and
    /// `wait_decided` returns once `decideWaitMs` has passed.
    #[test]
    fn wait_decided_is_bounded_by_the_decide_wait() {
        let fake = Arc::new(Fake {
            pending_claim: true,
            ..Fake::default()
        });
        let ctx = ctx(&fake, "win32");
        let host = host(&fake);
        let opts = WatchOptions {
            decide_wait: Duration::from_millis(200),
            ..WatchOptions::default()
        };
        let at = Instant::now();
        let started = start_watch(&ctx, &host, "900300", opts, None);
        started.wait_decided();
        let took = at.elapsed();
        assert!(
            took >= Duration::from_millis(150) && took < Duration::from_secs(1),
            "the decide wait took {took:?}"
        );
        assert!(started.decided() && !started.handle().is_some_and(|h| h.decided()));
        assert!(locked(&fake.statuses).is_empty());
        cancel_watch(&host.stop.watches, "900300");
        wait_until("the watch to settle", || started.settled());
    }

    /// A claim that lands after the decide wait has answered sends no `launching` (90.5-07, todo 16),
    /// and one that lands inside it still does.
    #[test]
    fn a_claim_landing_after_the_decide_wait_sends_no_launching() {
        let late = Arc::new(Fake {
            pending_claim: true,
            ..Fake::default()
        });
        let opts = WatchOptions {
            decide_wait: Duration::from_millis(200),
            ..WatchOptions::default()
        };
        let (ctx_late, host_late) = (ctx(&late, "win32"), host(&late));
        let started = start_watch(&ctx_late, &host_late, "900300", opts, None);
        started.wait_decided();
        std::thread::sleep(Duration::from_millis(50));
        locked(&late.held)
            .as_ref()
            .expect("a held claim")
            .land(Some(7));
        cancel_watch(&host_late.stop.watches, "900300");
        wait_until("the watch to settle", || started.settled());
        assert!(
            locked(&late.statuses).is_empty(),
            "a late claim sent {:?}",
            locked(&late.statuses)
        );

        let early = Arc::new(Fake {
            pending_claim: true,
            ..Fake::default()
        });
        let (ctx_early, host_early) = (ctx(&early, "win32"), host(&early));
        let started = start_watch(&ctx_early, &host_early, "900300", opts, None);
        wait_until("the hold to be taken", || locked(&early.held).is_some());
        locked(&early.held)
            .as_ref()
            .expect("a held claim")
            .land(Some(7));
        started.wait_decided();
        cancel_watch(&host_early.stop.watches, "900300");
        wait_until("the watch to settle", || started.settled());
        assert_eq!(*locked(&early.statuses), vec!["launching"]);
    }

    /// A second Play while a watch runs joins it and is decided at once.
    #[test]
    fn a_second_start_joins_the_running_watch() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake, "darwin");
        let host = host(&fake);
        let opts = WatchOptions {
            poll: Duration::from_secs(60),
            ..WatchOptions::default()
        };
        let first = start_watch(&ctx, &host, "900300", opts, None);
        let second = start_watch(&ctx, &host, "900300", opts, None);
        assert_eq!(second.status, WatchStatus::AlreadyWatching);
        assert!(second.decided());
        assert!(Arc::ptr_eq(
            first.handle().expect("a handle"),
            second.handle().expect("a handle")
        ));
        cancel_watch(&host.stop.watches, "900300");
        wait_until("the watch to settle", || first.settled());
    }

    /// A posix watch that ends because the RunningAppID poller reports its game hands the game over: it counts as followed
    /// while the poller reports it and stops counting once the poller reports none (98.5-32).
    #[test]
    fn a_posix_watch_that_ends_for_the_poller_leaves_its_game_counted() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake, "linux");
        let host = host(&fake);
        let opts = WatchOptions {
            poll: Duration::from_millis(20),
            decide_wait: LONG,
            ..WatchOptions::default()
        };
        let started = start_watch(&ctx, &host, "900300", opts, None);
        started.wait_decided();
        assert_eq!(*locked(&fake.statuses), vec!["launching"]);
        // The poller now reports the game: the watch ends at its next look.
        *locked(&fake.poller) = Some("900300".to_string());
        wait_until("the watch to end", || started.settled());
        let poller = |ctx: &LaunchCtx| poller_app_id(ctx);
        assert_eq!(
            host.stop.watches.playing_app_ids(|| poller(&ctx)),
            ["900300"]
        );
        // The game ends: the poller reports none and the game no longer counts.
        *locked(&fake.poller) = None;
        assert!(host
            .stop
            .watches
            .playing_app_ids(|| poller(&ctx))
            .is_empty());
    }

    // Quick 261227-hqg: the notice after a start window that ended with no game.

    /// Counts the misses a watch reports, without deciding anything about them.
    #[derive(Default)]
    struct CountedMisses(Mutex<Vec<String>>);

    impl LaunchMisses for CountedMisses {
        fn missed(&self, _ctx: &LaunchCtx, app_id: &str) {
            locked(&self.0).push(app_id.to_string());
        }
    }

    const SHORT: Duration = Duration::from_millis(300);
    /// A bound that a stalled machine does not reach, for what a test must not race.
    const LONG: Duration = Duration::from_secs(10);

    /// The options of a watch run to its end. `launching` must be decided however late the watch thread
    /// runs: past `decide_wait` it is not sent.
    fn whole_watch(start_window: Duration) -> WatchOptions {
        WatchOptions {
            poll: Duration::from_millis(20),
            start_window,
            decide_wait: LONG,
            ..WatchOptions::default()
        }
    }

    /// Runs one watch of 900300 to its end over `host`, calling `meanwhile` once `launching` has been
    /// decided. A `meanwhile` that must act before the start window ends passes [`LONG`].
    fn watch_to_end(
        fake: &Arc<Fake>,
        host: &WatchHost,
        platform: &'static str,
        start_window: Duration,
        meanwhile: impl FnOnce(),
    ) {
        let ctx = ctx(fake, platform);
        let started = start_watch(&ctx, host, "900300", whole_watch(start_window), None);
        assert_eq!(started.status, WatchStatus::Started);
        started.wait_decided();
        meanwhile();
        wait_until("the watch to settle", || started.settled());
    }

    /// The frames and notices of one watch run to its end with the production miss notice.
    fn run_short(fake: Fake, platform: &'static str) -> (Vec<String>, Vec<(usize, Value)>) {
        let fake = Arc::new(fake);
        watch_to_end(&fake, &host(&fake), platform, SHORT, || {});
        let out = (
            locked(&fake.statuses).clone(),
            locked(&fake.notices).clone(),
        );
        out
    }

    fn manifest_fields(state_flags: u32) -> Value {
        json!({
            "steamappsDir": "/fake/Steam/steamapps",
            "buildid": "100",
            "targetBuildId": null,
            "stateFlags": state_flags,
            "bytesToDownload": 0,
            "bytesDownloaded": 0,
            "scheduledAutoUpdate": 0,
            "betaKey": null,
        })
    }

    fn assert_one_notice(statuses: &[String], notices: &[(usize, Value)], kind: &str) {
        assert_eq!(statuses, ["launching", "done"]);
        assert_eq!(notices.len(), 1, "one notice: {notices:?}");
        let (frames_before, payload) = &notices[0];
        assert_eq!(*frames_before, 2, "the notice follows the done");
        assert_eq!(
            *payload,
            json!({ "appId": "900300", "title": "Fixture Game", "kind": kind, "seq": 41 })
        );
    }

    #[test]
    fn a_window_that_ends_during_an_update_says_so() {
        for platform in ["darwin", "win32"] {
            let fake = Arc::new(Fake {
                steam_root: Some(PathBuf::from("/fake/Steam")),
                acf: manifest_fields(1026),
                ..Fake::default()
            });
            watch_to_end(&fake, &host(&fake), platform, SHORT, || {});
            assert_one_notice(
                &locked(&fake.statuses),
                &locked(&fake.notices),
                "launch-steam-updating",
            );
            assert_eq!(
                *locked(&fake.acf_args),
                [json!({
                    "roots": {
                        "steamRoot": "/fake/Steam",
                        "bottleSteamappsRoot": null,
                        "bridgeSteamappsRoot": null,
                    },
                    "appId": "900300",
                    "source": "native",
                })]
            );
        }
    }

    /// The same over a real manifest and the production poll op, so the args and the reply are the ones
    /// that crate reads and writes.
    #[test]
    fn the_update_is_read_from_the_manifest_under_the_steam_root() {
        let root = tempfile::tempdir().expect("a temp Steam root");
        let steamapps = root.path().join("steamapps");
        std::fs::create_dir_all(&steamapps).expect("steamapps");
        std::fs::write(
            steamapps.join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                root.path().display().to_string().replace('\\', "\\\\")
            ),
        )
        .expect("libraryfolders.vdf");
        std::fs::write(
            steamapps.join("appmanifest_900300.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"900300\"\n\t\"buildid\"\t\"100\"\n\t\"StateFlags\"\t\"1026\"\n}\n",
        )
        .expect("appmanifest");
        let (statuses, notices) = run_short(
            Fake {
                steam_root: Some(root.path().to_path_buf()),
                real_acf: true,
                ..Fake::default()
            },
            "darwin",
        );
        assert_one_notice(&statuses, &notices, "launch-steam-updating");
    }

    #[test]
    fn a_window_that_ends_with_no_manifest_says_the_game_did_not_start() {
        for platform in ["darwin", "win32"] {
            let (statuses, notices) = run_short(Fake::default(), platform);
            assert_one_notice(&statuses, &notices, "launch-not-started");
        }
    }

    #[test]
    fn a_stop_during_the_window_gives_no_notice() {
        for platform in ["darwin", "win32"] {
            let fake = Arc::new(Fake::default());
            let host = host(&fake);
            // The cancel ends the watch at once, so the long window costs nothing.
            watch_to_end(&fake, &host, platform, LONG, || {
                assert!(cancel_watch(&host.stop.watches, "900300").cancelled);
            });
            assert_eq!(*locked(&fake.statuses), ["launching"]);
            assert!(locked(&fake.notices).is_empty());
        }
    }

    #[test]
    fn a_game_the_poller_reports_as_the_window_ends_gives_no_notice() {
        for (platform, frames) in [
            ("darwin", vec!["launching", "playing"]),
            ("win32", vec!["launching"]),
        ] {
            let fake = Arc::new(Fake {
                reports_from_second_read: true,
                ..Fake::default()
            });
            watch_to_end(&fake, &host(&fake), platform, SHORT, || {});
            assert_eq!(*locked(&fake.statuses), frames, "{platform}");
            assert!(locked(&fake.notices).is_empty(), "{platform}");
        }
    }

    #[test]
    fn a_game_steam_reports_running_gives_no_notice() {
        // win32: every read names the game, every scan fails, the poller still answers 0.
        let (statuses, notices) = run_short(
            Fake {
                running: AtomicU64::new(900_300),
                scans_fail: true,
                ..Fake::default()
            },
            "win32",
        );
        assert_eq!(statuses, ["launching", "done"]);
        assert!(notices.is_empty(), "{notices:?}");
        // linux: the watch asks only the poller; the fresh read names the game.
        let (statuses, notices) = run_short(
            Fake {
                running: AtomicU64::new(900_300),
                ..Fake::default()
            },
            "linux",
        );
        assert_eq!(statuses, ["launching", "done"]);
        assert!(notices.is_empty(), "{notices:?}");
    }

    /// The win32 search loop itself does not count a look that read this game as a miss, so the report
    /// is never asked for; a look that read no game does.
    #[test]
    fn a_win32_look_that_read_the_game_is_not_reported_as_a_miss() {
        for (running, scans_fail, expected) in
            [(900_300, true, 0), (900_300, false, 0), (0, false, 1)]
        {
            let fake = Arc::new(Fake {
                running: AtomicU64::new(running),
                scans_fail,
                ..Fake::default()
            });
            let counted = Arc::new(CountedMisses::default());
            let host = WatchHost {
                misses: counted.clone(),
                ..host(&fake)
            };
            // Enough looks cannot pass to reach `maxEmptyWhileReported`: the window ends first.
            let ctx = ctx(&fake, "win32");
            let opts = WatchOptions {
                max_empty_while_reported: u32::MAX,
                ..whole_watch(SHORT)
            };
            let started = start_watch(&ctx, &host, "900300", opts, None);
            wait_until("the watch to settle", || started.settled());
            assert_eq!(*locked(&fake.statuses), ["launching", "done"]);
            assert_eq!(
                locked(&counted.0).len(),
                expected,
                "running {running}, scans fail {scans_fail}"
            );
        }
    }

    // Another account: every name and id below is made up.

    /// Every log record of this test binary, at every level and from every thread.
    static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct Capture;

    impl log::Log for Capture {
        fn enabled(&self, _metadata: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            locked(&RECORDS).push(record.args().to_string());
        }
        fn flush(&self) {}
    }

    fn install_logger() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            static CAPTURE: Capture = Capture;
            log::set_logger(&CAPTURE).expect("install the capture logger");
            log::set_max_level(log::LevelFilter::Trace);
        });
    }

    const OWN_ID: u64 = 76_561_197_960_266_839;
    const CLIENT_ID: u64 = 76_561_197_960_267_950;
    const MARKERS: [&str; 4] = [
        "marker-owner-account",
        "marker-owner-persona",
        "marker-client-account",
        "marker-client-persona",
    ];

    /// A Steam root whose `loginusers.vdf` has GameLib's user and, most recent, the client's.
    fn root_signed_in_to_another_account() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("a temp Steam root");
        std::fs::create_dir_all(root.path().join("config")).expect("config");
        let user = |id: u64, account: &str, persona: &str, most_recent: u8| {
            format!(
                "\"{id}\" {{ \"AccountName\" \"{account}\" \"PersonaName\" \"{persona}\" \"MostRecent\" \"{most_recent}\" }}"
            )
        };
        let text = format!(
            "\"users\" {{ {} {} }}",
            user(OWN_ID, MARKERS[0], MARKERS[1], 0),
            user(CLIENT_ID, MARKERS[2], MARKERS[3], 1),
        );
        std::fs::write(root.path().join("config").join("loginusers.vdf"), text)
            .expect("loginusers.vdf");
        root
    }

    /// One watch of 900300 to its end, GameLib's own id being `own`.
    fn run_with_own_id(root: &Path, own: Option<u64>) -> (Vec<String>, Vec<(usize, Value)>) {
        let fake = Arc::new(Fake {
            steam_root: Some(root.to_path_buf()),
            ..Fake::default()
        });
        let host = WatchHost {
            misses: Arc::new(MissNotice::new(
                Arc::new(NoticeSeq::new()),
                Arc::new(move || own),
            )),
            ..host(&fake)
        };
        watch_to_end(&fake, &host, "darwin", SHORT, || {});
        let out = (
            locked(&fake.statuses).clone(),
            locked(&fake.notices).clone(),
        );
        out
    }

    #[test]
    fn another_account_is_said_without_a_name_or_an_id() {
        install_logger();
        let root = root_signed_in_to_another_account();
        let (statuses, notices) = run_with_own_id(root.path(), Some(OWN_ID));
        assert_one_notice(&statuses, &notices, "launch-steam-other-account");

        let payload = notices[0].1.to_string();
        let records = locked(&RECORDS).clone();
        assert!(
            records
                .iter()
                .any(|r| r.contains("launch notice launch-steam-other-account")),
            "the logger saw this watch"
        );
        let secrets = MARKERS
            .iter()
            .map(|m| m.to_string())
            .chain([OWN_ID.to_string(), CLIENT_ID.to_string()]);
        for secret in secrets {
            assert!(
                !payload.contains(&secret),
                "the payload carries an identity"
            );
            assert!(
                !records.iter().any(|r| r.contains(&secret)),
                "a log record carries an identity"
            );
        }
    }

    #[test]
    fn an_account_that_cannot_be_read_gives_the_plain_notice() {
        let root = root_signed_in_to_another_account();
        let (statuses, notices) = run_with_own_id(root.path(), None);
        assert_one_notice(&statuses, &notices, "launch-not-started");

        let empty = tempfile::tempdir().expect("a Steam root with no loginusers.vdf");
        let (statuses, notices) = run_with_own_id(empty.path(), Some(OWN_ID));
        assert_one_notice(&statuses, &notices, "launch-not-started");
    }

    /// The hosts as [`Hosts::assemble`] wires them for the production boot. Every test above builds its own
    /// [`WatchHost`], so only these see the own-account source and the notice seq the app runs with.
    mod production_wiring {
        use super::*;

        use std::time::Duration;

        use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
        use gamelib_knownfix::ctx::KnownFixCtx;
        use gamelib_steamcm::session::RestoreTrigger;
        use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileReply};
        use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
        use gamelib_steamsvc::client_setup::{ClientPlatform, SteamPathSetting};
        use gamelib_steamsvc::ports::{
            BridgeBackfill, CmPort, ConfigPort, HelperExit, OwnerPort, PortFuture, SignInChange,
            SignInSink, SpawnPort, TokenNotice, UnavailableTokenSource,
        };
        use gamelib_steamsvc::refresh::RefreshHost;
        use gamelib_steamsvc::services::{
            install_for_test, reset_for_test, ClientConfig, Services, ServicesConfig,
        };
        use gamelib_store::host::StoreHost;
        use gamelib_store::json::Json;

        use gamelib_launch::game::followed::{write_followed, FollowedGame, FOLLOWED_VERSION};

        use crate::adoption::AcfParse;
        use crate::ctx::{bind_shutdown_only, HostParts, Hosts, Installed};
        use crate::direct::{
            push_notice, DirectGames, DirectHost, DirectRun, KnownFixDrm, LaunchPics, OnDirectExit,
            SteamBottle,
        };
        use crate::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
        use crate::launch_miss::NOTICE_OTHER_ACCOUNT;
        use crate::ops::OpRegistry;
        use crate::route::{AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts};

        /// The host ports a miss notice never reaches.
        struct Unreached;

        impl LaunchPics for Unreached {
            fn launch_product_info(&self, _app_id: u32) -> Result<Option<Value>, String> {
                unreachable!("launch_product_info")
            }
        }
        impl DirectGames for Unreached {
            fn start(
                &self,
                _ctx: &LaunchCtx,
                _run: DirectRun,
                _on_exit: OnDirectExit,
            ) -> Result<GameStarted, String> {
                unreachable!("start")
            }
        }
        impl SteamBottle for Unreached {
            fn stored_name(&self) -> Option<String> {
                unreachable!("stored_name")
            }
        }
        impl KnownFixDrm for Unreached {
            fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
                unreachable!("drm")
            }
        }
        impl SteamBottleFacts for Unreached {
            fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
                unreachable!("is_ready")
            }
            fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
                unreachable!("crossover_installed")
            }
            fn wine_bin_hints(&self) -> Vec<String> {
                unreachable!("wine_bin_hints")
            }
            fn wine_version(&self) -> Option<Value> {
                unreachable!("wine_version")
            }
        }
        impl BottleMonitors for Unreached {
            fn phase(&self, _app_id: &str) -> Option<String> {
                unreachable!("phase")
            }
        }
        impl AuthLease for Unreached {
            fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
                unreachable!("acquire")
            }
        }
        impl MetadataWrite for Unreached {
            fn set_if_unchanged(
                &self,
                _app_id: &str,
                _expected: Option<&Value>,
                _entry: Value,
                _now_ms: u64,
            ) -> Result<bool, String> {
                unreachable!("set_if_unchanged")
            }
        }
        impl KnownFixMacArch for Unreached {
            fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
                unreachable!("mac_arch")
            }
        }
        impl AcfParse for Unreached {
            fn parse(&self, _content: &[u8]) -> Result<(Option<u32>, String), String> {
                unreachable!("parse")
            }
        }

        fn assembled(fake: &Arc<Fake>) -> Hosts {
            assembled_over(fake, host(fake).stop)
        }

        fn assembled_over(fake: &Arc<Fake>, stop: StopHost) -> Hosts {
            let stubs = Arc::new(Unreached);
            Hosts::assemble(HostParts {
                enricher: Enricher::new(stubs.clone(), stubs.clone()),
                stop,
                direct: DirectHost {
                    pics: stubs.clone(),
                    known_fix: stubs.clone(),
                    steam_bottle: stubs.clone(),
                    games: stubs.clone(),
                    notice_seq: Arc::new(NoticeSeq::new()),
                    follow: None,
                    bridge: None,
                    scripts: Arc::new(gamelib_steambridge::session::ports::NoGameScripts),
                    pe_scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
                    libraries: host(fake).stop.libraries,
                },
                route: RouteHost {
                    known_fix_drm: stubs.clone(),
                    steam_bottle: stubs.clone(),
                    bottle: stubs.clone(),
                    monitors: stubs.clone(),
                    lease: stubs.clone(),
                    shim64_path: PathBuf::new(),
                },
                acf: stubs,
                system_root: None,
                watch_options: WatchOptions::default(),
            })
        }

        /// A stored sign-in of [`OWN_ID`].
        struct SignedIn;

        impl ConfigPort for SignedIn {
            fn get(&self, key: &str) -> Option<Json> {
                (key == "userData").then(|| Json::from(json!({ "steamId": OWN_ID.to_string() })))
            }
            fn set(&self, _key: &str, _value: Json) -> Result<(), String> {
                unreachable!("set")
            }
            fn delete(&self, _key: &str) -> Result<(), String> {
                unreachable!("delete")
            }
        }

        /// The services ports that reading the stored sign-in never reaches.
        struct Offline;

        macro_rules! no_cm {
            ($($name:ident($($arg:ty),*);)*) => {
                $(fn $name(&self, $(_: $arg),*) -> PortFuture<'_, Result<Value, String>> {
                    unreachable!(stringify!($name))
                })*
            };
        }

        impl CmPort for Offline {
            no_cm! {
                configure(String);
                session_acquire(String, String, u32);
                session_acquire_open(String);
                session_release(u32);
                session_ensure_connected();
                session_logout();
                session_status();
                licenses(u32);
                personas(u32, Vec<u64>);
                redeem_key(u32, String);
                anon_close(String);
                signin_qr_start();
                signin_credentials_start(String, String);
                signin_guard_submit(String, String);
                signin_status(String);
                signin_cancel(String);
                wrap_restore_if_owed(RestoreTrigger);
                refresh(Value);
                shutdown_all(Duration);
            }
        }
        impl SignInSink for Offline {
            fn changed(&self, _change: SignInChange) {
                unreachable!("changed")
            }
            fn token_notice(&self, _notice: TokenNotice) {
                unreachable!("token_notice")
            }
        }
        impl gamelib_steamsvc::ports::Emitter for Offline {
            fn emit(&self, _channel: &str, _args: Vec<Value>) {
                unreachable!("emit")
            }
        }
        impl OwnerPort for Offline {
            fn apply_refresh(&self, _input: RefreshInput) -> Result<RefreshReply, String> {
                unreachable!("apply_refresh")
            }
            fn reconcile(&self, _input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
                unreachable!("reconcile")
            }
            fn synced_at(&self) -> Option<u64> {
                unreachable!("synced_at")
            }
            fn game_ids(&self) -> Vec<String> {
                unreachable!("game_ids")
            }
            fn games(&self) -> Vec<Json> {
                unreachable!("games")
            }
            fn metadata_store(&self, _app_id: &str) -> Option<Json> {
                unreachable!("metadata_store")
            }
            fn verify_flipped_native(&self, _app_ids: Vec<String>) -> PortFuture<'_, ()> {
                unreachable!("verify_flipped_native")
            }
        }
        impl BridgeBackfill for Offline {
            fn backfill(&self, _lease_id: u32, _app_ids: Vec<String>) -> PortFuture<'_, usize> {
                unreachable!("backfill")
            }
        }
        impl SpawnPort for Offline {
            fn open_url(&self, _url: &str) -> Result<(), String> {
                unreachable!("open_url")
            }
            fn spawn_helper<'a>(
                &'a self,
                _program: &'a str,
                _argv: &'a [String],
            ) -> PortFuture<'a, Result<HelperExit, String>> {
                unreachable!("spawn_helper")
            }
            fn download<'a>(
                &'a self,
                _url: &'a str,
                _dest: &'a Path,
                _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
            ) -> PortFuture<'a, Result<(), String>> {
                unreachable!("download")
            }
        }

        /// The Steam services over [`SignedIn`], every path under `dir`.
        fn signed_in_services(dir: &Path) -> Arc<Services> {
            let clock = Arc::new(gamelib_core::clock::SystemClock);
            let engine = EngineCtx::new(
                Arc::new(StoreHost::new()),
                clock.clone(),
                Platform::Mac,
                EnginePaths {
                    app_folder: dir.join("app"),
                    user_data: dir.join("app"),
                    tools_path: dir.join("app").join("tools"),
                    user_home: dir.to_path_buf(),
                    temp: dir.join("tmp"),
                },
                Shutdown::new(),
            );
            let known_fix = KnownFixCtx::new(Arc::new(engine), None, "https://relay.test", "0");
            let metadata = StoreHost::new()
                .open_cache(&dir.join("store_cache"), "steam_metadata")
                .expect("metadata store");
            let default_steam_path: SteamPathSetting = Arc::new(|| None);
            let offline = Arc::new(Offline);
            Arc::new(Services::new(ServicesConfig {
                cm: offline.clone(),
                config: Arc::new(SignedIn),
                token_source: Arc::new(UnavailableTokenSource),
                clock,
                sink: offline.clone(),
                emitter: offline.clone(),
                owner: offline.clone(),
                backfill: offline.clone(),
                spawn: offline,
                app_folder: dir.join("app").to_string_lossy().into_owned(),
                metadata,
                shutdown: Shutdown::new(),
                host: RefreshHost {
                    is_mac: false,
                    apple_silicon: false,
                    mac_path_enabled: false,
                    helper_path: None,
                    known_fix: Arc::new(known_fix),
                },
                client: ClientConfig {
                    platform: ClientPlatform::Linux,
                    home: dir.to_path_buf(),
                    support_dir: dir.join("steam_store"),
                    default_steam_path,
                },
            }))
        }

        fn notice_field(fake: &Fake, field: &str) -> Vec<Value> {
            locked(&fake.notices)
                .iter()
                .map(|(_, payload)| payload[field].clone())
                .collect()
        }

        /// Quick 261231-fqv: the boot pass follows a recorded game again, over the hosts the app runs with.
        #[test]
        fn the_boot_pass_follows_a_recorded_game_again() {
            let dir = tempfile::tempdir().expect("a temp app folder");
            let fake = Arc::new(Fake {
                alive: vec![4321],
                ..Fake::default()
            });
            write_followed(
                dir.path(),
                &FollowedGame {
                    version: FOLLOWED_VERSION,
                    app_id: "900300".to_string(),
                    pids: vec![RecordMember {
                        pid: 4321,
                        stamp: 5321,
                    }],
                },
            )
            .expect("a record");
            let mut stop = host(&fake).stop;
            stop.watches = Arc::new(WatchRegistry::keeping(dir.path().to_path_buf()));
            let installed = Installed {
                base: ctx(&fake, "darwin"),
                hosts: assembled_over(&fake, stop),
                bind: Arc::new(bind_shutdown_only),
            };
            let registry = OpRegistry::new(Shutdown::new());
            assert_eq!(crate::ops::boot(&installed, &registry), Ok(0));
            assert!(installed.hosts.watch.stop.watches.get("900300").is_some());
            assert_eq!(
                registry.exit_drain(Duration::from_secs(5)),
                Vec::<&str>::new()
            );
        }

        /// The only test of this binary that installs the process's Steam services.
        #[test]
        fn the_assembled_watch_compares_the_client_with_the_stored_sign_in() {
            let root = root_signed_in_to_another_account();
            let dir = tempfile::tempdir().expect("a temp app folder");
            install_for_test(signed_in_services(dir.path()));
            let fake = Arc::new(Fake {
                steam_root: Some(root.path().to_path_buf()),
                ..Fake::default()
            });
            assembled(&fake)
                .watch
                .misses
                .missed(&ctx(&fake, "darwin"), "900300");
            reset_for_test();
            assert_eq!(notice_field(&fake, "kind"), [NOTICE_OTHER_ACCOUNT]);
        }

        #[test]
        fn the_assembled_watch_and_direct_launch_share_one_notice_seq() {
            let fake = Arc::new(Fake::default());
            let hosts = assembled(&fake);
            let ctx = ctx(&fake, "darwin");
            push_notice(&ctx, &hosts.direct, "900300", "a-direct-launch-kind");
            // The poll crate cannot answer: the seq now follows the highest one this boot handed out.
            fake.seq_fails.store(true, Ordering::SeqCst);
            hosts.watch.misses.missed(&ctx, "900300");
            assert_eq!(notice_field(&fake, "seq"), [json!(41), json!(41.5)]);
        }
    }
}
