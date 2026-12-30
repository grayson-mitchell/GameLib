//! The per-appId registry of live sessions (96.2-01, D-05: "the session registry"; 96.3-02 adds the bottled kind).
//!
//! **Two kinds of session (96.3-02, PD-01, add-alongside).** A record is [`Kind::Bridged`] (a bridged Play, the 96.2
//! session) or [`Kind::Bottled`] (a bottled Steam Play, the narrow CEG-only fallback of 96.3 D-04). [`Registry::begin`]
//! keeps beginning a bridged session, so every 96.2 caller is unchanged; [`Registry::begin_bottled`] begins a bottled
//! one. The bridge-only questions ([`Registry::has_live`] for the quit dialog, [`Registry::live_app_ids`],
//! [`Registry::exit_targets`]) answer for [`Kind::Bridged`] only: the quit dialog and the quit's kill are about bridged
//! games (D-07), and a bottled game and its Windows Steam client are not GameLib's to end at quit (OD-D, RESEARCH A1).
//! [`Registry::phase`], [`Registry::monitor_phase`], [`Registry::take`] and [`Registry::take_all`] answer for both, so
//! the double-launch guard sees a bottled monitor and the quit drain holds no `steambridge-session` registrant.
//!
//! One record per appId, two appIds at once, no lock between them (D-51-01, D-51-03). The map holds a
//! [`SessionRecord`] per appId, each with a [`Generation`] and the one `steambridge-session` [`Registrant`] the
//! session holds on the app-wide shutdown for exactly as long as its record lives: taking, ending or superseding
//! the record drops it.
//!
//! **Generations, never object identity (Pitfall 7).** Beginning a session for an appId that already has one
//! supersedes it: the new record gets a new generation, and the old session's late end, phase change or pid record
//! names the old generation, so [`Registry::is_current`] refuses it. Which session a late event belongs to is
//! decided by the id alone, whatever order the two sessions' events arrive in.
//!
//! **The lock is never held across an await, a spawn, a sleep or an engine call.** Every method takes it, reads or
//! edits the map, and lets go before it does anything else. In particular the [`Registrant`] of a record leaving
//! the map is dropped after the lock is released (the drop takes the shutdown registry's own lock and wakes the
//! drain), and the new session's [`Registrant`] is taken before the lock is.
//!
//! Secret hygiene (T-28-04): a record carries paths in its [`BottleFacts`], so neither it nor [`Ended`] derives a
//! formatting trait.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_proc::kill_tree::StampedPid;
use tokio::time::Instant;

use crate::bottle::BottleFacts;
use crate::session::monitor::MonitorHandle;
use crate::session::ports::QuitKill;

/// The name every live session holds on the app-wide shutdown.
const REGISTRANT_NAME: &str = "steambridge-session";

/// Which session of an appId an event belongs to. Ids only grow, so a later session always compares greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Generation(u64);

impl Generation {
    /// The generation of a spawn that belongs to no session (the bottled-Steam setup's installer, 96.3-08). The registry's
    /// counter starts at 1, so no session ever holds it.
    pub const UNTRACKED: Generation = Generation(0);

    /// The id as a number (for a log line or a wire answer).
    pub fn value(self) -> u64 {
        self.0
    }
}

/// How far a session has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The launch op has begun and nothing is running yet.
    Launching,
    /// The game's process is being started.
    Starting,
    /// The game is running.
    Running,
}

impl Phase {
    /// The word of the phase.
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Launching => "launching",
            Phase::Starting => "starting",
            Phase::Running => "running",
        }
    }
}

/// Which kind of session a record is (96.3-02, PD-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A bridged Play: the game runs in its own per-game bottle with GameLib's `steam_api` shim.
    Bridged,
    /// A bottled Steam Play: `steam.exe -applaunch` in the shared `GameLibSteam` bottle.
    Bottled,
}

/// What a recorded pid is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PidKind {
    /// A process the wine launch spawned.
    WineChild,
    /// The bottle's wineserver.
    WineServer,
    /// The game itself.
    Game,
}

/// One pid of a session, with the stamp that keeps a later signal off a reused pid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPid {
    pub kind: PidKind,
    pub pid: StampedPid,
}

/// Which arm of the launch a session is (the head's decisions, kept with the record, 96.2-09).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionArms {
    /// The without-Steam arm.
    pub without_steam: bool,
    /// The DRM-mode arm.
    pub drm: bool,
    /// The overlay arm.
    pub overlay: bool,
}

impl SessionArms {}

/// How the wine launcher ended, when it settled (96.2-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrapperEnd {
    /// The exit code; `None` when a signal ended the process.
    pub code: Option<i32>,
}

/// What the run showed about the game itself (quick 261224-e7i): the failure notices read it beside the run's length.
/// The default (nothing recorded) is the rule by run length and wrapper code alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunEvidence {
    /// The window raiser raised a window of the game, so the game put one on screen.
    pub window_seen: bool,
    /// The launcher's output carried Wine's own crash line.
    pub crash_logged: bool,
}

impl RunEvidence {
    /// `true` when Wine reported a crash, or nothing says the game got as far as running: a quick exit is then a failure
    /// to report.
    pub fn looks_failed(self) -> bool {
        self.crash_logged || !self.window_seen
    }
}

/// What the session learned as it went (96.2-09): the exit reactions read it back. Times are milliseconds on the
/// session's own clock, from the instant its record began.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionNotes {
    /// The arm of the launch.
    pub arms: SessionArms,
    /// A process monitor watches the game.
    pub monitored: bool,
    /// The wine launcher was spawned.
    pub spawned_ms: Option<u64>,
    /// The monitor's first sighting of a game process.
    pub first_match_ms: Option<u64>,
    /// The wine launcher's end, once it settled.
    pub wrapper: Option<WrapperEnd>,
    /// What the run showed about the game itself.
    pub evidence: RunEvidence,
}

/// One live session. It derives no formatting trait: the facts hold paths.
pub struct SessionRecord {
    /// The appId (the registry key).
    pub app_id: String,
    /// The session's id.
    pub generation: Generation,
    /// Which kind of session this is.
    pub kind: Kind,
    /// The bottle the session runs in: `GameLibSteamBridge-<appId>` for a bridged session, the shared Steam bottle for
    /// a bottled one.
    pub bottle_name: String,
    /// How far the session has got.
    pub phase: Phase,
    /// The launch op's input data kept with the record (96.2 plan-time decision Q6): Stop and the deadline kill
    /// read the registered wineserver from here, never from a registry read.
    pub facts: BottleFacts,
    /// The pids recorded so far, in the order they were recorded.
    pub pids: Vec<SessionPid>,
    /// The session's process monitor, once the launch attached it ([`Registry::attach_monitor`], 96.2-05). The
    /// handle holds the session context, which holds this registry: the cycle is broken when the record leaves the
    /// map (end, take or supersede), which every session does.
    pub monitor: Option<MonitorHandle>,
    /// The launch deadline is armed and not yet cancelled or stood down. A cancel claims this flag
    /// ([`Registry::disarm_deadline`]), so a second cancel of the same deadline makes no engine call.
    pub deadline_armed: bool,
    /// The launch deadline fired for this session (96.2-08, T-96.2-18). Set by the engine's callback itself, at the
    /// instant it wins, before its effects have been handed to the session runtime and long before they end the
    /// record: the launch op reads it after each step, so a deadline that fired during a step stops the launch where it
    /// stands, with no ledger mark, no launch record and no spawn after it ([`Registry::deadline_fired`]).
    pub deadline_fired: bool,
    /// The launch holds its record: the TypeScript `bridgeLaunchBottles` entry (96.2-06). Stop reads it to tell a launch
    /// it must end (the bottle, the helper, the flag) from a monitor alone ([`Registry::hold_launch_record`],
    /// [`Registry::release_launch_record`]).
    pub launch_held: bool,
    /// What the quit runs to end this session's whole per-game bottle (96.4-15, D-964-07): `None` until the launch
    /// resolved it, and always `None` for a bottled record.
    pub quit_kill: Option<QuitKill>,
    /// When the record began: the zero of every time the session reports.
    began_at: Instant,
    /// What the session learned as it went.
    pub notes: SessionNotes,
    /// The session's hold on the app-wide shutdown; it drops with the record.
    _registrant: Registrant,
}

/// What a caller needs after a record is gone. Its [`Registrant`] has already been dropped.
pub struct Ended {
    pub app_id: String,
    pub generation: Generation,
    /// Which kind of session the record was.
    pub kind: Kind,
    pub bottle_name: String,
    pub facts: BottleFacts,
    pub pids: Vec<SessionPid>,
    /// The record held the launch ([`SessionRecord::launch_held`]) when it was taken.
    pub launch_held: bool,
    /// The quit kill the session carried ([`SessionRecord::quit_kill`]).
    pub quit_kill: Option<QuitKill>,
    /// The launch deadline had fired for the session when its record was taken.
    pub deadline_fired: bool,
    /// What the session learned as it went.
    pub notes: SessionNotes,
    /// The session's own clock when its record was taken.
    pub ended_ms: u64,
}

/// What [`Registry::begin`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Begun {
    /// The new session's id.
    pub generation: Generation,
    /// The id of the session this one took the appId's slot from, if there was one.
    pub superseded: Option<Generation>,
}

/// The map of live sessions, one record per appId.
#[derive(Default)]
pub struct Registry {
    records: Mutex<HashMap<String, SessionRecord>>,
    counter: AtomicU64,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, SessionRecord>> {
        self.records.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Begins a bridged session for `app_id` in `bottle_name`, in [`Phase::Launching`]. A record already held for the
    /// appId is superseded: it is replaced in the same critical section, and its [`Registrant`] drops after the lock is
    /// released. The new session's registrant is taken before the lock.
    pub fn begin(
        &self,
        shutdown: &Shutdown,
        app_id: &str,
        bottle_name: &str,
        facts: BottleFacts,
    ) -> Begun {
        self.begin_kind(shutdown, app_id, bottle_name, facts, Kind::Bridged)
    }

    /// Begins a bottled Steam session for `app_id` in the Steam bottle `bottle_name` (96.3-02, PD-01): the same
    /// critical section as [`Registry::begin`], with no bottle facts (nothing here stops the shared bottle) and
    /// [`Kind::Bottled`].
    pub fn begin_bottled(&self, shutdown: &Shutdown, app_id: &str, bottle_name: &str) -> Begun {
        self.begin_kind(
            shutdown,
            app_id,
            bottle_name,
            BottleFacts::default(),
            Kind::Bottled,
        )
    }

    /// Begins a bridged session for `app_id` only when it holds none (a game picked up at boot, quick 261229-o4a). `None`,
    /// and nothing changed, when one is live: a launch that came first is never superseded.
    pub fn begin_if_vacant(
        &self,
        shutdown: &Shutdown,
        app_id: &str,
        bottle_name: &str,
        facts: BottleFacts,
    ) -> Option<Generation> {
        let record = self.new_record(shutdown, app_id, bottle_name, facts, Kind::Bridged);
        let generation = record.generation;
        let refused = {
            let mut records = self.lock();
            if records.contains_key(app_id) {
                Some(record)
            } else {
                records.insert(app_id.to_string(), record)
            }
        };
        // A refused record's registrant drops here, after the lock.
        refused.is_none().then_some(generation)
    }

    fn begin_kind(
        &self,
        shutdown: &Shutdown,
        app_id: &str,
        bottle_name: &str,
        facts: BottleFacts,
        kind: Kind,
    ) -> Begun {
        let record = self.new_record(shutdown, app_id, bottle_name, facts, kind);
        let generation = record.generation;
        let replaced = self.lock().insert(app_id.to_string(), record);
        let superseded = replaced.as_ref().map(|old| old.generation);
        drop(replaced);
        Begun {
            generation,
            superseded,
        }
    }

    /// A fresh record with its own generation and registrant, not yet in the map.
    fn new_record(
        &self,
        shutdown: &Shutdown,
        app_id: &str,
        bottle_name: &str,
        facts: BottleFacts,
        kind: Kind,
    ) -> SessionRecord {
        let registrant = shutdown.register(REGISTRANT_NAME);
        SessionRecord {
            app_id: app_id.to_string(),
            generation: Generation(self.counter.fetch_add(1, Ordering::Relaxed) + 1),
            kind,
            bottle_name: bottle_name.to_string(),
            phase: Phase::Launching,
            facts,
            pids: Vec::new(),
            monitor: None,
            deadline_armed: false,
            deadline_fired: false,
            launch_held: false,
            quit_kill: None,
            began_at: Instant::now(),
            notes: SessionNotes::default(),
            _registrant: registrant,
        }
    }

    /// The kind of the session `app_id` holds now, `None` with no session.
    pub fn kind_of(&self, app_id: &str) -> Option<Kind> {
        self.lock().get(app_id).map(|r| r.kind)
    }

    /// The monitor of the session `app_id` holds now, whatever its generation (a superseding launch cancels it).
    pub fn current_monitor(&self, app_id: &str) -> Option<MonitorHandle> {
        self.lock().get(app_id).and_then(|r| r.monitor.clone())
    }

    /// Keeps the launch's arm and whether a monitor watches on `generation`'s record. `false`, and nothing changed,
    /// when the generation is not current.
    pub fn note_launch(
        &self,
        app_id: &str,
        generation: Generation,
        arms: SessionArms,
        monitored: bool,
    ) -> bool {
        self.edit_notes(app_id, generation, |notes, _| {
            notes.arms = arms;
            notes.monitored = monitored;
        })
        .is_some()
    }

    /// Notes that the wine launcher was spawned, answering the session's clock then. `None` when not current.
    pub fn note_spawned(&self, app_id: &str, generation: Generation) -> Option<u64> {
        self.edit_notes(app_id, generation, |notes, now| {
            notes.spawned_ms = Some(now);
            now
        })
    }

    /// Notes the monitor's first sighting of a game process, answering the session's clock then: `Some` only for the
    /// first sighting of a current session.
    pub fn note_first_match(&self, app_id: &str, generation: Generation) -> Option<u64> {
        self.edit_notes(app_id, generation, |notes, now| {
            if notes.first_match_ms.is_some() {
                return None;
            }
            notes.first_match_ms = Some(now);
            Some(now)
        })
        .flatten()
    }

    /// Notes that the wine launcher settled with `code` (`None`: a signal), answering the session's clock then.
    pub fn note_wrapper_settled(
        &self,
        app_id: &str,
        generation: Generation,
        code: Option<i32>,
    ) -> Option<u64> {
        self.edit_notes(app_id, generation, |notes, now| {
            notes.wrapper = Some(WrapperEnd { code });
            now
        })
    }

    /// Notes that a window of the game was raised. A late note for another generation or an ended session changes
    /// nothing.
    pub fn note_window_seen(&self, app_id: &str, generation: Generation) {
        self.edit_notes(app_id, generation, |notes, _| {
            notes.evidence.window_seen = true;
        });
    }

    /// Notes that Wine reported a crash. A late note for another generation or an ended session changes nothing.
    pub fn note_crash_logged(&self, app_id: &str, generation: Generation) {
        self.edit_notes(app_id, generation, |notes, _| {
            notes.evidence.crash_logged = true;
        });
    }

    /// What `generation`'s session has learned, `None` when the generation is not current.
    pub fn notes_of(&self, app_id: &str, generation: Generation) -> Option<SessionNotes> {
        self.edit_notes(app_id, generation, |notes, _| *notes)
    }

    /// The session's own clock in milliseconds, `None` when `generation` is not current.
    pub fn elapsed_ms(&self, app_id: &str, generation: Generation) -> Option<u64> {
        self.edit_notes(app_id, generation, |_, now| now)
    }

    /// Runs `edit` over `generation`'s notes with the session's clock; `None` when the generation is not current.
    fn edit_notes<T>(
        &self,
        app_id: &str,
        generation: Generation,
        edit: impl FnOnce(&mut SessionNotes, u64) -> T,
    ) -> Option<T> {
        let mut records = self.lock();
        let record = records
            .get_mut(app_id)
            .filter(|r| r.generation == generation)?;
        let now = elapsed_ms_of(record.began_at);
        Some(edit(&mut record.notes, now))
    }

    /// `true` while `generation` is the session `app_id` holds now.
    pub fn is_current(&self, app_id: &str, generation: Generation) -> bool {
        self.lock()
            .get(app_id)
            .is_some_and(|r| r.generation == generation)
    }

    /// The game processes the monitor of `app_id`'s bridged session has matched, empty with no such session.
    pub fn game_pids(&self, app_id: &str) -> Vec<StampedPid> {
        self.lock()
            .get(app_id)
            .filter(|r| r.kind == Kind::Bridged)
            .map(|r| {
                r.pids
                    .iter()
                    .filter(|p| p.kind == PidKind::Game)
                    .map(|p| p.pid)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The generation of the session `app_id` holds now, `None` with no session.
    pub fn generation_of(&self, app_id: &str) -> Option<Generation> {
        self.lock().get(app_id).map(|r| r.generation)
    }

    /// Moves `generation`'s session to `phase`. `false`, and nothing changed, when the generation is not the one
    /// `app_id` holds (a superseded or ended session's late event).
    pub fn set_phase(&self, app_id: &str, generation: Generation, phase: Phase) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                r.phase = phase;
                true
            }
            _ => false,
        }
    }

    /// Ends `generation`'s session and answers what it held. `None`, and nothing changed, when the generation is not
    /// the one `app_id` holds: a superseded session's late end must not end its successor.
    pub fn end_if_current(&self, app_id: &str, generation: Generation) -> Option<Ended> {
        let removed = {
            let mut records = self.lock();
            match records.get(app_id) {
                Some(r) if r.generation == generation => records.remove(app_id),
                _ => None,
            }
        };
        removed.map(into_ended)
    }

    /// Takes whatever session `app_id` holds, whatever its generation (Stop, and the deadline).
    pub fn take(&self, app_id: &str) -> Option<Ended> {
        let removed = self.lock().remove(app_id);
        removed.map(into_ended)
    }

    /// Takes every session, bridged and bottled, in appId order (the quit drain: no `steambridge-session` registrant
    /// may outlive it). The registrants are dropped after the lock is released. The caller decides which kinds to
    /// signal: [`Ended::kind`] says.
    pub fn take_all(&self) -> Vec<Ended> {
        let mut removed: Vec<SessionRecord> = {
            let mut records = self.lock();
            records.drain().map(|(_, record)| record).collect()
        };
        removed.sort_by(|a, b| a.app_id.cmp(&b.app_id));
        removed.into_iter().map(into_ended).collect()
    }

    /// Takes `app_id`'s session only while it holds the launch record (Stop's bridge arm, 96.2-06). `None`, and
    /// nothing changed, for a session that holds none and for no session: that session is a monitor alone, whose Stop
    /// kills nothing.
    pub fn take_launch_held(&self, app_id: &str) -> Option<Ended> {
        let removed = {
            let mut records = self.lock();
            match records.get(app_id) {
                Some(r) if r.launch_held => records.remove(app_id),
                _ => None,
            }
        };
        removed.map(into_ended)
    }

    /// Marks `generation`'s record as holding the launch (`holdLaunchRecord`). `false`, and nothing changed, when the
    /// generation is not the one `app_id` holds.
    pub fn hold_launch_record(&self, app_id: &str, generation: Generation) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                r.launch_held = true;
                true
            }
            _ => false,
        }
    }

    /// Releases the launch record of `generation`'s session (`clearLaunchRecord`): the session and its monitor go on,
    /// the launch no longer is held. `false` when the generation is not current or held nothing.
    pub fn release_launch_record(&self, app_id: &str, generation: Generation) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation && r.launch_held => {
                r.launch_held = false;
                true
            }
            _ => false,
        }
    }

    /// The bottle name the launch record of `app_id` holds, `None` when the session holds none.
    pub fn launch_bottle(&self, app_id: &str) -> Option<String> {
        self.lock()
            .get(app_id)
            .filter(|r| r.launch_held)
            .map(|r| r.bottle_name.clone())
    }

    /// The phase of `app_id`'s session, `None` with no session.
    pub fn phase(&self, app_id: &str) -> Option<Phase> {
        self.lock().get(app_id).map(|r| r.phase)
    }

    /// The phase the TypeScript monitor reported: `None` until the monitor starts, so [`Phase::Launching`] reads
    /// `None`, then `"starting"` and `"running"`.
    pub fn monitor_phase(&self, app_id: &str) -> Option<&'static str> {
        match self.phase(app_id)? {
            Phase::Launching => None,
            other => Some(other.as_str()),
        }
    }

    /// `true` while any bridged session is live. A bottled session never counts: the quit dialog asks about bridged
    /// games only (D-07, Pitfall 1).
    pub fn has_live(&self) -> bool {
        self.lock().values().any(|r| r.kind == Kind::Bridged)
    }

    /// The appIds of the live bridged sessions, sorted. A bottled session is not listed (Pitfall 1).
    pub fn live_app_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .lock()
            .values()
            .filter(|r| r.kind == Kind::Bridged)
            .map(|r| r.app_id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Records `pid` for `generation`'s session. `false`, and nothing recorded, when the generation is not the one
    /// `app_id` holds. A pid already recorded (same pid and stamp) is not recorded twice.
    pub fn record_pid(&self, app_id: &str, generation: Generation, pid: SessionPid) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                if !r.pids.iter().any(|p| p.pid == pid.pid) {
                    r.pids.push(pid);
                }
                true
            }
            _ => false,
        }
    }

    /// Attaches the session's process monitor. `false`, and nothing attached, when the generation is not the one
    /// `app_id` holds.
    pub fn attach_monitor(
        &self,
        app_id: &str,
        generation: Generation,
        handle: MonitorHandle,
    ) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                r.monitor = Some(handle);
                true
            }
            _ => false,
        }
    }

    /// The monitor attached to `generation`'s session, `None` when none is attached or the generation is not current.
    pub fn monitor_of(&self, app_id: &str, generation: Generation) -> Option<MonitorHandle> {
        self.lock()
            .get(app_id)
            .filter(|r| r.generation == generation)
            .and_then(|r| r.monitor.clone())
    }

    /// The facts kept on `generation`'s record (96.2 plan-time decision Q6), `None` when the generation is not current.
    pub fn facts_of(&self, app_id: &str, generation: Generation) -> Option<BottleFacts> {
        self.lock()
            .get(app_id)
            .filter(|r| r.generation == generation)
            .map(|r| r.facts.clone())
    }

    /// Keeps the quit kill on `generation`'s record (96.4-15, D-964-07). `false`, and nothing stored, for a generation
    /// that is not current and for a bottled record: only a bridged session's per-game bottle is ever `wineserver -k`'d.
    pub fn note_quit_kill(&self, app_id: &str, generation: Generation, kill: QuitKill) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation && r.kind == Kind::Bridged => {
                r.quit_kill = Some(kill);
                true
            }
            _ => false,
        }
    }

    /// The quit kill on `generation`'s record, `None` when none is noted or the generation is not current.
    pub fn quit_kill_of(&self, app_id: &str, generation: Generation) -> Option<QuitKill> {
        self.lock()
            .get(app_id)
            .filter(|r| r.generation == generation)
            .and_then(|r| r.quit_kill.clone())
    }

    /// Marks the launch deadline armed on `generation`'s record. The selection label seen at arm time travels in the
    /// deadline's own effect, not on the record.
    /// `false`, and nothing changed, when the generation is not current.
    pub fn arm_deadline(&self, app_id: &str, generation: Generation) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                r.deadline_armed = true;
                true
            }
            _ => false,
        }
    }

    /// Claims the armed flag: `true` for the one caller that finds it set, `false` for every later one and for a
    /// generation that is not current. The claim is what keeps a deadline cancelled once.
    pub fn disarm_deadline(&self, app_id: &str, generation: Generation) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation && r.deadline_armed => {
                r.deadline_armed = false;
                true
            }
            _ => false,
        }
    }

    /// Records that `generation`'s launch deadline has fired. `false`, and nothing changed, when the generation is not
    /// current.
    pub fn mark_deadline_fired(&self, app_id: &str, generation: Generation) -> bool {
        match self.lock().get_mut(app_id) {
            Some(r) if r.generation == generation => {
                r.deadline_fired = true;
                true
            }
            _ => false,
        }
    }

    /// `true` when `generation`'s launch deadline has fired and the record is still there; `false` for a deadline
    /// that did not fire and for a generation that is not current.
    pub fn deadline_fired(&self, app_id: &str, generation: Generation) -> bool {
        self.lock()
            .get(app_id)
            .is_some_and(|r| r.generation == generation && r.deadline_fired)
    }

    /// A snapshot of every pid every live bridged session has recorded: sessions in appId order, each session's pids
    /// in recorded order. Empty with no bridged session; a bottled session's pids are never listed (the quit does not
    /// signal a bottled game, OD-D). Read by tests only (unit and integration: hence not `cfg(test)`); the quit drain
    /// takes the records themselves.
    pub fn exit_targets(&self) -> Vec<StampedPid> {
        let records = self.lock();
        let mut ids: Vec<&String> = records
            .iter()
            .filter(|(_, r)| r.kind == Kind::Bridged)
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        ids.into_iter()
            .flat_map(|id| records[id].pids.iter().map(|p| p.pid))
            .collect()
    }
}

/// Whole milliseconds since `began_at`, saturating.
fn elapsed_ms_of(began_at: Instant) -> u64 {
    u64::try_from(began_at.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Builds the answer and lets the record's registrant go. Called with the registry lock already released.
fn into_ended(record: SessionRecord) -> Ended {
    let ended_ms = elapsed_ms_of(record.began_at);
    let SessionRecord {
        app_id,
        generation,
        kind,
        bottle_name,
        facts,
        pids,
        launch_held,
        quit_kill,
        deadline_fired,
        notes,
        _registrant,
        ..
    } = record;
    drop(_registrant);
    Ended {
        app_id,
        generation,
        kind,
        bottle_name,
        facts,
        pids,
        launch_held,
        quit_kill,
        deadline_fired,
        notes,
        ended_ms,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    fn begin(reg: &Registry, shutdown: &Shutdown, app_id: &str) -> Begun {
        reg.begin(
            shutdown,
            app_id,
            &format!("GameLibSteamBridge-{app_id}"),
            BottleFacts::default(),
        )
    }

    fn pid(kind: PidKind, pid: u32) -> SessionPid {
        SessionPid {
            kind,
            pid: StampedPid {
                pid,
                stamp: u64::from(pid) * 10,
            },
        }
    }

    fn held(shutdown: &Shutdown) -> Vec<&'static str> {
        shutdown.drain(Duration::ZERO)
    }

    #[test]
    fn a_fired_deadline_is_marked_on_the_current_generation_only_and_leaves_with_the_record() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let first = begin(&reg, &shutdown, "206060").generation;
        assert_eq!(reg.generation_of("206060"), Some(first));
        assert!(
            !reg.deadline_fired("206060", first),
            "not fired until marked"
        );
        assert!(reg.arm_deadline("206060", first));
        assert!(reg.mark_deadline_fired("206060", first));
        assert!(reg.deadline_fired("206060", first));
        assert!(
            reg.disarm_deadline("206060", first),
            "a fire does not claim the armed flag: a later cancel still finds it"
        );

        // A newer launch replaces the record: the old generation neither marks nor reads as fired, and the new one is clean.
        let second = begin(&reg, &shutdown, "206060").generation;
        assert!(!reg.mark_deadline_fired("206060", first));
        assert!(!reg.deadline_fired("206060", first));
        assert!(!reg.deadline_fired("206060", second));
        assert_eq!(reg.generation_of("206060"), Some(second));
        reg.end_if_current("206060", second);
        assert_eq!(reg.generation_of("206060"), None);
        assert!(
            !reg.mark_deadline_fired("206060", second),
            "no record, nothing to mark"
        );
    }

    #[test]
    fn a_session_begins_reads_its_phase_and_ends_holding_its_registrant_only_while_live() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        assert!(held(&shutdown).is_empty());
        let begun = reg.begin(
            &shutdown,
            "206060",
            "GameLibSteamBridge-206060",
            BottleFacts::default(),
        );
        assert_eq!(begun.generation, Generation(1));
        assert_eq!(begun.superseded, None);
        assert_eq!(reg.phase("206060"), Some(Phase::Launching));
        assert_eq!(held(&shutdown), vec!["steambridge-session"]);

        let ended = reg
            .end_if_current("206060", begun.generation)
            .expect("the current generation ends");
        assert_eq!(ended.bottle_name, "GameLibSteamBridge-206060");
        assert_eq!(ended.generation, begun.generation);
        assert_eq!(reg.phase("206060"), None);
        assert!(
            held(&shutdown).is_empty(),
            "the registrant went with the record"
        );
    }

    #[test]
    fn the_monitor_phase_is_null_until_the_monitor_starts() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g1 = begin(&reg, &shutdown, "206060").generation;
        assert_eq!(reg.monitor_phase("206060"), None);
        assert!(reg.set_phase("206060", g1, Phase::Starting));
        assert_eq!(reg.monitor_phase("206060"), Some("starting"));
        assert!(reg.set_phase("206060", g1, Phase::Running));
        assert_eq!(reg.monitor_phase("206060"), Some("running"));
        assert_eq!(reg.monitor_phase("999"), None);
    }

    #[test]
    fn with_no_session_nothing_is_live() {
        let reg = Registry::new();
        assert_eq!(reg.phase("206060"), None);
        assert!(!reg.has_live());
        assert!(reg.live_app_ids().is_empty());
        assert!(reg.exit_targets().is_empty());
        assert!(reg.take("206060").is_none());
    }

    #[test]
    fn the_record_keeps_its_facts_for_stop_and_the_deadline() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let facts = BottleFacts {
            registered_wineserver_bin: Some("/engines/wine/bin/wineserver".to_string()),
            ..BottleFacts::default()
        };
        reg.begin(&shutdown, "206060", "GameLibSteamBridge-206060", facts);
        let ended = reg.take("206060").expect("taken");
        assert_eq!(
            ended.facts.registered_wineserver_bin.as_deref(),
            Some("/engines/wine/bin/wineserver")
        );
    }

    #[test]
    fn a_second_begin_supersedes_and_holds_one_registrant() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g1 = begin(&reg, &shutdown, "206060").generation;
        let second = begin(&reg, &shutdown, "206060");
        assert_eq!(second.generation, Generation(2));
        assert_eq!(second.superseded, Some(g1));
        assert_eq!(
            held(&shutdown),
            vec!["steambridge-session"],
            "named once, not twice"
        );
        assert!(reg.is_current("206060", second.generation));
        assert!(!reg.is_current("206060", g1));
    }

    #[test]
    fn a_superseded_generations_late_events_change_nothing() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g1 = begin(&reg, &shutdown, "206060").generation;
        let g2 = begin(&reg, &shutdown, "206060").generation;
        assert!(reg.record_pid("206060", g2, pid(PidKind::WineServer, 42)));

        assert!(reg.end_if_current("206060", g1).is_none());
        assert!(!reg.set_phase("206060", g1, Phase::Running));
        assert!(!reg.record_pid("206060", g1, pid(PidKind::Game, 7)));

        assert_eq!(reg.phase("206060"), Some(Phase::Launching));
        assert_eq!(
            reg.exit_targets(),
            vec![StampedPid {
                pid: 42,
                stamp: 420
            }]
        );
        assert!(reg.is_current("206060", g2));
        assert_eq!(held(&shutdown), vec!["steambridge-session"]);
    }

    #[test]
    fn an_ended_generation_is_stale_to_every_later_event() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g1 = begin(&reg, &shutdown, "206060").generation;
        assert!(reg.end_if_current("206060", g1).is_some());
        assert!(reg.end_if_current("206060", g1).is_none(), "a second end");
        assert!(!reg.set_phase("206060", g1, Phase::Running));
        assert!(!reg.record_pid("206060", g1, pid(PidKind::Game, 7)));
        assert!(!reg.has_live());
    }

    #[test]
    fn a_window_note_reaches_only_the_current_generation_of_a_live_session() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let seen = |generation| {
            reg.notes_of("206060", generation)
                .map(|notes| notes.evidence.window_seen)
        };
        let g1 = begin(&reg, &shutdown, "206060").generation;
        let g2 = begin(&reg, &shutdown, "206060").generation;
        reg.note_window_seen("206060", g1);
        assert_eq!(seen(g2), Some(false), "a superseded generation's note");
        reg.note_window_seen("206060", g2);
        assert_eq!(seen(g2), Some(true));
        assert!(reg.end_if_current("206060", g2).is_some());
        reg.note_window_seen("206060", g2);
        let g3 = begin(&reg, &shutdown, "206060").generation;
        reg.note_window_seen("206060", g2);
        assert_eq!(seen(g3), Some(false), "an ended session's note");
    }

    #[test]
    fn a_crash_note_reaches_only_the_current_generation_of_a_live_session() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let crashed = |generation| {
            reg.notes_of("206060", generation)
                .map(|notes| notes.evidence.crash_logged)
        };
        let g1 = begin(&reg, &shutdown, "206060").generation;
        let g2 = begin(&reg, &shutdown, "206060").generation;
        reg.note_crash_logged("206060", g1);
        assert_eq!(crashed(g2), Some(false), "a superseded generation's note");
        reg.note_crash_logged("206060", g2);
        assert_eq!(crashed(g2), Some(true));
    }

    #[test]
    fn a_run_looks_failed_with_no_window_or_with_a_crash() {
        let evidence = |window_seen, crash_logged| RunEvidence {
            window_seen,
            crash_logged,
        };
        assert!(RunEvidence::default().looks_failed());
        assert!(!evidence(true, false).looks_failed());
        assert!(evidence(true, true).looks_failed());
        assert!(evidence(false, true).looks_failed());
    }

    #[test]
    fn prefix_sharing_app_ids_are_two_records() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let short = begin(&reg, &shutdown, "206060").generation;
        let long = begin(&reg, &shutdown, "2060600").generation;
        assert_eq!(reg.live_app_ids(), vec!["206060", "2060600"]);
        assert!(reg.set_phase("2060600", long, Phase::Running));

        assert!(reg.take("206060").is_some());
        assert_eq!(reg.phase("2060600"), Some(Phase::Running));
        assert_eq!(reg.live_app_ids(), vec!["2060600"]);
        assert!(reg.is_current("2060600", long));
        assert!(!reg.is_current("206060", short));
        assert_eq!(held(&shutdown), vec!["steambridge-session"]);

        let again = begin(&reg, &shutdown, "206060");
        assert_eq!(again.superseded, None, "the long id never superseded it");
        assert!(reg.end_if_current("206060", again.generation).is_some());
        assert_eq!(reg.live_app_ids(), vec!["2060600"]);
    }

    #[test]
    fn two_threads_begin_and_end_500_times_for_two_app_ids_with_nothing_left() {
        let shutdown = Shutdown::new();
        let reg = Arc::new(Registry::new());
        let workers: Vec<_> = ["206060", "2060600"]
            .into_iter()
            .map(|app_id| {
                let (reg, shutdown) = (reg.clone(), shutdown.clone());
                std::thread::spawn(move || {
                    for _ in 0..500 {
                        let g = begin(&reg, &shutdown, app_id).generation;
                        assert!(reg.set_phase(app_id, g, Phase::Starting));
                        assert!(reg.end_if_current(app_id, g).is_some());
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("no panic, no deadlock");
        }
        assert!(!reg.has_live());
        assert!(held(&shutdown).is_empty(), "no Registrant was lost");
    }

    #[test]
    fn exit_targets_lists_every_sessions_pids_in_app_id_order() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let b = begin(&reg, &shutdown, "2060600").generation;
        let a = begin(&reg, &shutdown, "206060").generation;
        assert!(reg.record_pid("2060600", b, pid(PidKind::WineServer, 2)));
        assert!(reg.record_pid("206060", a, pid(PidKind::WineServer, 1)));
        assert!(reg.record_pid("206060", a, pid(PidKind::Game, 3)));
        assert!(
            reg.record_pid("206060", a, pid(PidKind::Game, 3)),
            "answers current, records once"
        );
        let pids: Vec<u32> = reg.exit_targets().iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![1, 3, 2]);
    }

    #[test]
    fn a_launch_record_is_held_and_released_by_generation_and_only_a_held_one_is_taken_for_stop() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g1 = begin(&reg, &shutdown, "206060").generation;
        assert_eq!(
            reg.launch_bottle("206060"),
            None,
            "a new session holds none"
        );
        assert!(
            reg.take_launch_held("206060").is_none(),
            "a monitor alone is not taken"
        );
        assert!(reg.is_current("206060", g1), "and is left where it was");

        assert!(reg.hold_launch_record("206060", g1));
        assert_eq!(
            reg.launch_bottle("206060").as_deref(),
            Some("GameLibSteamBridge-206060")
        );
        let g2 = begin(&reg, &shutdown, "206060").generation;
        assert!(!reg.hold_launch_record("206060", g1), "a stale hold");
        assert!(!reg.release_launch_record("206060", g1), "a stale release");
        assert_eq!(
            reg.launch_bottle("206060"),
            None,
            "the successor holds none"
        );

        assert!(reg.hold_launch_record("206060", g2));
        assert!(reg.release_launch_record("206060", g2));
        assert!(!reg.release_launch_record("206060", g2), "released once");
        assert!(reg.hold_launch_record("206060", g2));
        let ended = reg.take_launch_held("206060").expect("held, so taken");
        assert!(ended.launch_held);
        assert_eq!(ended.generation, g2);
        assert!(held(&shutdown).is_empty());
    }

    #[test]
    fn take_ends_whatever_generation_is_current_and_returns_its_pids() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g = begin(&reg, &shutdown, "206060").generation;
        assert!(reg.record_pid("206060", g, pid(PidKind::WineChild, 9)));
        let ended = reg.take("206060").expect("taken");
        assert_eq!(ended.generation, g);
        assert_eq!(ended.pids, vec![pid(PidKind::WineChild, 9)]);
        assert!(held(&shutdown).is_empty());
    }

    fn begin_bottled(reg: &Registry, shutdown: &Shutdown, app_id: &str) -> Begun {
        reg.begin_bottled(shutdown, app_id, "GameLibSteam")
    }

    #[test]
    fn begin_keeps_beginning_a_bridged_session_and_begin_bottled_a_bottled_one() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let bottled = begin_bottled(&reg, &shutdown, "200510");
        assert_eq!(reg.kind_of("200510"), Some(Kind::Bottled));
        assert_eq!(reg.phase("200510"), Some(Phase::Launching));
        assert_eq!(held(&shutdown), vec!["steambridge-session"]);
        begin(&reg, &shutdown, "206060");
        assert_eq!(reg.kind_of("206060"), Some(Kind::Bridged));
        assert_eq!(reg.kind_of("999"), None);

        let ended = reg
            .end_if_current("200510", bottled.generation)
            .expect("the bottled session ends");
        assert_eq!(ended.kind, Kind::Bottled);
        assert_eq!(ended.bottle_name, "GameLibSteam");
        assert_eq!(
            held(&shutdown),
            vec!["steambridge-session"],
            "the bridged session still holds its own"
        );
    }

    /// The invariant (Pitfall 1): every bridge-only query answers the same with a bottled session added. `phase` and
    /// `monitor_phase` are the two that answer for both kinds.
    #[test]
    fn every_bridge_only_query_ignores_a_bottled_session() {
        type Answer = (bool, Vec<String>, Vec<u32>);
        fn bridge_only(reg: &Registry) -> Answer {
            (
                reg.has_live(),
                reg.live_app_ids(),
                reg.exit_targets().iter().map(|p| p.pid).collect(),
            )
        }
        let shutdown = Shutdown::new();
        let empty = Registry::new();
        let bridged_only = Registry::new();
        let g = begin(&bridged_only, &shutdown, "206060").generation;
        assert!(bridged_only.record_pid("206060", g, pid(PidKind::WineServer, 5)));

        for (label, reg) in [("empty", &empty), ("bridged", &bridged_only)] {
            let before = bridge_only(reg);
            let b = begin_bottled(reg, &shutdown, "200510").generation;
            assert!(reg.record_pid("200510", b, pid(PidKind::Game, 77)));
            assert_eq!(
                bridge_only(reg),
                before,
                "{label}: a bottled session changed a bridge-only answer"
            );
            assert_eq!(reg.phase("200510"), Some(Phase::Launching), "{label}");
            assert!(reg.set_phase("200510", b, Phase::Running));
            assert_eq!(reg.monitor_phase("200510"), Some("running"), "{label}");
            assert!(reg.take("200510").is_some());
        }
    }

    #[test]
    fn a_bottled_session_alone_is_not_live_and_has_no_exit_targets() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g = begin_bottled(&reg, &shutdown, "200510").generation;
        assert!(reg.record_pid("200510", g, pid(PidKind::Game, 9)));
        assert!(!reg.has_live());
        assert!(reg.live_app_ids().is_empty());
        assert!(reg.exit_targets().is_empty());
        assert_eq!(reg.phase("200510"), Some(Phase::Launching));
    }

    #[test]
    fn take_all_ends_both_kinds_in_app_id_order_and_leaves_nothing_held() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let a = begin(&reg, &shutdown, "206060").generation;
        let b = begin_bottled(&reg, &shutdown, "200510").generation;
        assert!(reg.record_pid("206060", a, pid(PidKind::WineServer, 1)));
        assert!(reg.record_pid("200510", b, pid(PidKind::Game, 2)));
        assert_eq!(
            held(&shutdown),
            vec!["steambridge-session", "steambridge-session"]
        );

        let all = reg.take_all();
        let kinds: Vec<(&str, Kind)> = all.iter().map(|e| (e.app_id.as_str(), e.kind)).collect();
        assert_eq!(
            kinds,
            vec![("200510", Kind::Bottled), ("206060", Kind::Bridged)]
        );
        assert_eq!(all[0].pids, vec![pid(PidKind::Game, 2)]);
        assert!(!reg.has_live());
        assert!(reg.phase("200510").is_none());
        assert!(
            held(&shutdown).is_empty(),
            "no registrant outlived the take"
        );
        assert!(reg.take_all().is_empty(), "a second take finds nothing");
    }

    fn quit_kill(tag: &str) -> QuitKill {
        QuitKill {
            wineserver: format!("/engines/{tag}/wineserver"),
            env: vec![("USER".to_string(), "crossover".to_string())],
            prefix: std::path::PathBuf::from(format!("/bottles/GameLibSteamBridge-{tag}")),
        }
    }

    #[test]
    fn a_quit_kill_is_kept_for_the_current_generation_of_a_bridged_record_and_leaves_with_it() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let g = begin(&reg, &shutdown, "206060").generation;
        assert!(reg.quit_kill_of("206060", g).is_none(), "none until noted");
        assert!(reg.note_quit_kill("206060", g, quit_kill("206060")));
        let kept = reg.quit_kill_of("206060", g).expect("kept");
        assert_eq!(kept.wineserver, "/engines/206060/wineserver");
        let ended = reg.end_if_current("206060", g).expect("ended");
        assert_eq!(
            ended.quit_kill.map(|k| k.wineserver),
            Some("/engines/206060/wineserver".to_string()),
            "the taken record carries it to the drain"
        );
    }

    #[test]
    fn a_quit_kill_is_refused_for_a_superseded_generation_and_a_bottled_record() {
        let shutdown = Shutdown::new();
        let reg = Registry::new();
        let old = begin(&reg, &shutdown, "206060").generation;
        let new = begin(&reg, &shutdown, "206060").generation;
        assert!(
            !reg.note_quit_kill("206060", old, quit_kill("old")),
            "a superseded generation's late note is refused"
        );
        assert!(
            reg.quit_kill_of("206060", new).is_none(),
            "and stores nothing on its successor"
        );
        assert!(reg.quit_kill_of("206060", old).is_none());

        let bottled = begin_bottled(&reg, &shutdown, "200510").generation;
        assert!(!reg.note_quit_kill("200510", bottled, quit_kill("200510")));
        assert!(reg.quit_kill_of("200510", bottled).is_none());
        assert!(
            !reg.note_quit_kill("999", new, quit_kill("999")),
            "no record, no note"
        );
    }
}
