//! The bridged launch session, in Rust (Phase 96.2, STM-04).
//!
//! A **session** is one bridged Play, from the Rust launch op to its end. Phase 96.2 owns it: the registry in
//! [`registry`] is the one Rust answer to "which bridged session is live" (D-05, "the session registry"), and in
//! later plans it replaces the TypeScript `bridgeLaunchBottles`, the session half of `bridgeLaunchesInFlight` and
//! `NoLiveBottleMonitors` for the bridge. D-07: the quit dialog still asks first through `isBridgeHosting`, which is
//! now answered from helpers or sessions ([`crate::helper::ops::hosting_op`], 96.2 plan-time decision Q4).
//!
//! The context is a slot like the bottle context's ([`crate::bottle::install`]): [`SessionCtx::new`] and
//! [`install`] do no I/O, start no task and build no runtime. Later plans add ports to [`SessionCtx`] as fields
//! with `with_*` overrides, as `BottleCtx` does.
//!
//! **The lock rule.** The registry lock is never held across an await, a spawn, a sleep or an engine call, and two
//! appIds share no lock while they run (D-51-01, D-51-03).
//!
//! **Session tasks** run on the dedicated, lazily built `steambridge-session` runtime ([`runtime`], 96.2 plan-time
//! decision Q7), never at boot and never on the two-worker helper runtime. A session task never calls
//! `BridgeEngine::op` on a thread with a runtime entered (Pitfall 5: `dispatch_sync` answers `wrong-thread` there, and
//! that includes a `spawn_blocking` pool thread, 96.1 CR-01): it goes through a plain OS thread of its own, as
//! [`server_watch::BridgeServerWatch`] does.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::ports::Frontend;
use tokio::runtime::Handle;

use crate::ports::BridgeEngine;

/// Picking a bridged game up again that a crashed GameLib left open (quick 261229-o4a).
pub mod adopt;
/// The `gamelib_bridge.cfg` writer: byte-equal to the TypeScript, contained, atomic, mode 0600 (96.2-02).
pub mod cfg;
/// What a fired launch deadline does, the session's end that is the same for every exit, and the callbacks that wire
/// the monitor to the deadline (96.2-05).
pub mod effects;
/// The launch op: the input it takes as data, the helper ensure, the cfg write and every refusal (96.2-07), then the
/// deadline arm, the shared-redist step, the ledger mark, the monitor and the wine spawn (96.2-08).
pub mod launch;
/// The bridge arm of the process monitor: polls `ps` for the game's own processes and reports their start and end
/// (96.2-03).
pub mod monitor;
/// The session's wire ops: the launch, the Stop and the phase query (96.2-11).
pub mod ops;
/// The ports the monitor runs against: the process listing, the window raiser and the play-session record (96.2-03).
pub mod ports;
/// The bridge session reactions: the port of `createReactions`, as a state machine over an effect port (97.2-07).
pub mod reactions;
/// The per-appId registry of live sessions, with a generation id and a registrant each (96.2-01).
pub mod registry;
/// The dedicated, lazily built runtime session tasks run on (96.2 plan-time decision Q7).
pub mod runtime;
/// The dead-wineserver watch: the monitor's tick counting and the bridge's lookup and gone action (96.2-04).
pub mod server_watch;
/// The user's Stop of a bridged session: the own-bottle stop, the helper, the flag and the monitor (96.2-06).
pub mod stop;

/// What a session runs against. Built through [`SessionCtx::new`], never as a literal: later 96.2 plans add ports.
/// It derives no `Debug` (T-28-04): the registry's records hold paths.
#[derive(Clone)]
pub struct SessionCtx {
    /// The app-wide shutdown a session registers with, as [`crate::bottle::BottleCtx::shutdown`] does.
    pub shutdown: Shutdown,
    /// The live sessions, by appId. Shared by every clone.
    pub registry: Arc<registry::Registry>,
    /// The host the session runs on, as `process.platform` spells it (`darwin`, `linux`, `win32`). The bridge monitor
    /// starts nothing off `darwin`, as the TypeScript `isMac` guard did.
    pub platform: &'static str,
    /// Where a session's `gameStatusUpdate` frames go.
    pub frontend: Arc<dyn Frontend>,
    /// One poll's process listing.
    pub lister: Arc<dyn ports::ProcessLister>,
    /// Brings the game's window to the front at its first match.
    pub raiser: Arc<dyn ports::WindowRaiser>,
    /// The runs-for-me record of a long session.
    pub plays: Arc<dyn ports::PlaySessions>,
    /// The game's before and after scripts (quick 261229-txd).
    pub scripts: Arc<dyn ports::GameScripts>,
    /// The runtime a monitor's tasks run on instead of [`runtime::runtime`]: `None` in production, a test's own (a
    /// current-thread runtime on a paused clock).
    pub task_handle: Option<Handle>,
    /// The live monitors, by appId. Shared by every clone.
    pub monitors: Arc<monitor::ActiveMonitors>,
    /// The engine's launch deadline timer (96.2-05).
    pub deadline: Arc<dyn ports::SessionDeadline>,
    /// The 96.1 stop and settle family.
    pub bottle: Arc<dyn ports::BottleControl>,
    /// The native helper's stop.
    pub helper: Arc<dyn ports::HelperControl>,
    /// The bridge-running flag, the game's title and the engine selection.
    pub library: Arc<dyn ports::SessionLibrary>,
    /// The dialog a fired deadline shows.
    pub dialogs: Arc<dyn ports::SessionDialogs>,
    /// Copies the save folders Steam syncs itself (quick 261231-ia7).
    pub saves: Arc<dyn ports::SaveSync>,
    /// The user's home, from which the per-game bottle's folder is derived (the `gamelib_bridge.cfg` writer's
    /// containment root, 96.2-07). Empty in a context nobody filled: the cfg writer then finds every path outside the
    /// bottle and writes nothing.
    pub user_home: PathBuf,
    /// GameLib's app folder (the engine's `EnginePaths::app_folder`), under which the DRM and overlay trace roots live:
    /// the launch op confines the wine log to them ([`crate::head::wine_log::is_confined_wine_log`], D-11). Empty in a
    /// context nobody filled: a launch that names a wine log is then refused.
    pub app_folder: PathBuf,
    /// The engine's string ops a session calls by name: the running-games ledger and the dead-wineserver watch's reap
    /// (96.2-08). Called only on a plain OS thread, never on a runtime thread.
    pub engine: Arc<dyn BridgeEngine>,
    /// The shared-redist pass the launch runs before the game starts.
    pub redist: Arc<dyn ports::RedistRun>,
    /// The wine launcher the launch spawns the game's child through.
    pub wine: Arc<dyn ports::WineLaunch>,
    /// Ends the game processes of a bottled session on Stop (96.3-06, OD-B).
    pub killer: Arc<dyn ports::GameKiller>,
    /// The quit's per-bottle `wineserver -k` (96.4-15, D-964-07): called by the exit drain only.
    pub quit_wineserver: Arc<dyn ports::QuitWineserver>,
    /// The reactions of the in-process launches, by `(app id, generation)` (97.2-08). Always built; a wire launch has no
    /// entry. Shared by every clone.
    pub reactions: Arc<reactions::ReactionsTable>,
    /// What an in-process launch's reactions reach outside themselves for. A no-op until 97.3 fills it (D-13).
    pub reaction_effects: Arc<dyn reactions::ReactionEffects>,
}

impl SessionCtx {
    /// A context with an empty registry, no monitors and no-op ports (a lister that fails by name). Does no I/O.
    pub fn new(shutdown: Shutdown) -> SessionCtx {
        SessionCtx {
            shutdown,
            registry: Arc::new(registry::Registry::new()),
            platform: host_platform(),
            frontend: Arc::new(ports::NoFrontend),
            lister: Arc::new(ports::NoLister),
            raiser: Arc::new(ports::NoRaiser),
            plays: Arc::new(ports::NoPlaySessions),
            scripts: Arc::new(ports::NoGameScripts),
            task_handle: None,
            monitors: Arc::new(monitor::ActiveMonitors::default()),
            deadline: Arc::new(ports::NoDeadline),
            bottle: Arc::new(ports::NoBottleControl),
            helper: Arc::new(ports::NoHelperControl),
            library: Arc::new(ports::NoSessionLibrary),
            dialogs: Arc::new(ports::NoDialogs),
            saves: Arc::new(ports::NoSaveSync),
            user_home: PathBuf::new(),
            app_folder: PathBuf::new(),
            engine: Arc::new(ports::NoEngine),
            redist: Arc::new(ports::NoRedistRun),
            wine: Arc::new(ports::NoWineLaunch),
            killer: Arc::new(ports::NoGameKiller),
            quit_wineserver: Arc::new(ports::NoQuitWineserver),
            reactions: Arc::new(reactions::ReactionsTable::new()),
            reaction_effects: Arc::new(reactions::NoReactionEffects),
        }
    }

    /// The runtime a session's tasks run on: the test's [`SessionCtx::task_handle`], else the session runtime. `None`
    /// when that could not be built.
    pub fn tasks(&self) -> Option<Handle> {
        match &self.task_handle {
            Some(handle) => Some(handle.clone()),
            None => runtime::runtime().ok().map(|rt| rt.handle().clone()),
        }
    }

    /// The host `platform`.
    pub fn with_platform(mut self, platform: &'static str) -> SessionCtx {
        self.platform = platform;
        self
    }

    /// The `frontend` the session's frames go to.
    pub fn with_frontend(mut self, frontend: Arc<dyn Frontend>) -> SessionCtx {
        self.frontend = frontend;
        self
    }

    /// The process `lister` a monitor polls.
    pub fn with_lister(mut self, lister: Arc<dyn ports::ProcessLister>) -> SessionCtx {
        self.lister = lister;
        self
    }

    /// The window `raiser`.
    pub fn with_raiser(mut self, raiser: Arc<dyn ports::WindowRaiser>) -> SessionCtx {
        self.raiser = raiser;
        self
    }

    /// The `plays` record.
    pub fn with_plays(mut self, plays: Arc<dyn ports::PlaySessions>) -> SessionCtx {
        self.plays = plays;
        self
    }

    /// The game's before and after `scripts`.
    pub fn with_scripts(mut self, scripts: Arc<dyn ports::GameScripts>) -> SessionCtx {
        self.scripts = scripts;
        self
    }

    /// The launch `deadline` timer.
    pub fn with_deadline(mut self, deadline: Arc<dyn ports::SessionDeadline>) -> SessionCtx {
        self.deadline = deadline;
        self
    }

    /// The `bottle` control.
    pub fn with_bottle(mut self, bottle: Arc<dyn ports::BottleControl>) -> SessionCtx {
        self.bottle = bottle;
        self
    }

    /// The `helper` control.
    pub fn with_helper(mut self, helper: Arc<dyn ports::HelperControl>) -> SessionCtx {
        self.helper = helper;
        self
    }

    /// The `library` a session reads and writes.
    pub fn with_library(mut self, library: Arc<dyn ports::SessionLibrary>) -> SessionCtx {
        self.library = library;
        self
    }

    /// The `dialogs` a session shows.
    pub fn with_dialogs(mut self, dialogs: Arc<dyn ports::SessionDialogs>) -> SessionCtx {
        self.dialogs = dialogs;
        self
    }

    /// The `saves` copy around a bridged game.
    pub fn with_saves(mut self, saves: Arc<dyn ports::SaveSync>) -> SessionCtx {
        self.saves = saves;
        self
    }

    /// The `user_home` the per-game bottle is under.
    pub fn with_user_home(mut self, user_home: PathBuf) -> SessionCtx {
        self.user_home = user_home;
        self
    }

    /// The `app_folder` the wine log's trace roots are under.
    pub fn with_app_folder(mut self, app_folder: PathBuf) -> SessionCtx {
        self.app_folder = app_folder;
        self
    }

    /// The `engine` a session's string ops go to.
    pub fn with_engine(mut self, engine: Arc<dyn BridgeEngine>) -> SessionCtx {
        self.engine = engine;
        self
    }

    /// The shared-redist `redist` pass.
    pub fn with_redist(mut self, redist: Arc<dyn ports::RedistRun>) -> SessionCtx {
        self.redist = redist;
        self
    }

    /// The `wine` launcher.
    pub fn with_wine(mut self, wine: Arc<dyn ports::WineLaunch>) -> SessionCtx {
        self.wine = wine;
        self
    }

    /// The `killer` a bottled Stop ends the game's processes with.
    pub fn with_killer(mut self, killer: Arc<dyn ports::GameKiller>) -> SessionCtx {
        self.killer = killer;
        self
    }

    /// The `quit_wineserver` the exit drain ends each per-game bottle with.
    pub fn with_quit_wineserver(
        mut self,
        quit_wineserver: Arc<dyn ports::QuitWineserver>,
    ) -> SessionCtx {
        self.quit_wineserver = quit_wineserver;
        self
    }

    /// The `reaction_effects` an in-process launch's reactions run against (97.2-08).
    pub fn with_reaction_effects(
        mut self,
        reaction_effects: Arc<dyn reactions::ReactionEffects>,
    ) -> SessionCtx {
        self.reaction_effects = reaction_effects;
        self
    }

    /// Runs a monitor's tasks on `handle` instead of the session runtime (a test's paused clock).
    pub fn with_task_handle(mut self, handle: Handle) -> SessionCtx {
        self.task_handle = Some(handle);
        self
    }
}

/// The host as `process.platform` spells it.
fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(windows) {
        "win32"
    } else {
        "linux"
    }
}

static SLOT: RwLock<Option<Arc<SessionCtx>>> = RwLock::new(None);

/// Installs the process's one session context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<SessionCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<SessionCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<SessionCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The slot is process-wide: a unit test that installs, resets or reads it takes this turn first and holds it.
#[cfg(test)]
pub(crate) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) mod stand_in;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::registry::Phase;
    use super::*;
    use crate::bottle::BottleFacts;

    /// The slot is process-wide, so every slot assertion lives in this one test.
    #[test]
    fn install_keeps_the_first_and_a_session_runs_through_the_installed_context() {
        let _turn = slot_turn();
        reset_for_test();
        assert!(current().is_none(), "before install there is no context");

        let first = Arc::new(SessionCtx::new(Shutdown::new()));
        assert!(install(first.clone()));
        assert!(!install(Arc::new(SessionCtx::new(Shutdown::new()))));
        let ctx = current().expect("installed");
        assert!(Arc::ptr_eq(&ctx, &first));

        let g = ctx
            .registry
            .begin(
                &ctx.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        assert_eq!(ctx.registry.phase("206060"), Some(Phase::Launching));
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
        assert!(ctx.registry.end_if_current("206060", g).is_some());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());

        let replacement = Arc::new(SessionCtx::new(Shutdown::new()));
        install_for_test(replacement.clone());
        assert!(Arc::ptr_eq(&current().expect("replaced"), &replacement));
        reset_for_test();
        assert!(current().is_none());
    }
}
