//! The shared-redistributable runner (Phase 95.1, STM-03): the context the runner's ops run against.
//!
//! The runner downloads a game's declared shared redistributables (the 228980 depots) into a shared cache and
//! runs each component's installer inside the game's bridge bottle. This module holds its seams only; 95.1-03
//! lays them and the later plans fill the ops.
//!
//! Layering. Ports only, and Rust never calls TS (D-03). Everything the runner needs from outside the crate is
//! a port the shell fills at boot, with no I/O: the wine step ([`WineRunner`], gamelib-proc's helper class
//! through gamelib-wine), the engine's string ops ([`BridgeEngine`]), the in-process download
//! ([`RedistDownload`]), the known-fix opt-in ([`RedistOptIn`]), the install crate's [`Frontend`] for progress
//! and a core [`Clock`]. The cache directory, the user home and the platform are plain facts.
//!
//! The context lives in its own slot, not in [`crate::ports::BridgeCtx`]: that struct is built as a literal in
//! eleven places, and a runner that only the redist ops use does not belong in all of them. Before
//! [`install`] ran, a redist op answers [`crate::ops::NOT_READY`].
//!
//! The op (95.1-07). `steambridge_redist_install` decodes [`RedistInstallArgs`] strictly (`ops.rs`), then
//! [`install_op`] applies the entry rules in order: the per-game rule (the bottle is the one
//! `bridge_bottle_name_for(appId)` names and `bottleSettings.wineCrossoverBottle` must say the same, so the bare
//! shared bottle can never be addressed, T-95.1-12; on a non-CrossOver wine, where `WINEPREFIX` selects the bottle,
//! a non-empty `bottleSettings.winePrefix` must be that bottle's folder too, 95.1 IN-04), the platform gate (off macOS the op answers `skipped` and
//! touches nothing, A6), `track_op` for the whole run (so `steaminstall_cancel` by app id and a quit reach it,
//! before any read or spawn, T-95.1-14), and the single-flight for the app's bottle ([`single_flight`]) around the
//! pass ([`run::run_pass`]).
//!
//! The single-flight (95.1-08). One pass per app id is in flight at a time, as the TypeScript's in-flight map
//! was, and it is also the bottle's write lock: a pass writes the ledger through a fixed-name temp file, so two
//! passes on one bottle never overlap. A caller whose needs the in-flight pass covers waits and gets that
//! pass's answer. A caller that needs `allowLogon` when the in-flight pass lacks it waits for that pass, then
//! runs its own (Q6: the TypeScript handed such a caller the first pass's answer, so a logon-allowed
//! install-time call silently got a play-time pass that could not open Steam).
//!
//! Secret hygiene (T-28-04): no port derives `Debug`, and nothing here formats an argument, a path or a record.

pub mod ledger;
pub mod pure;
pub mod run;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};
use gamelib_steaminstall::ops::track_op;
use gamelib_steaminstall::ports::Frontend;
use serde::Deserialize;
use serde_json::Value;

use crate::ops::{ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::{BridgeEngine, RedistDownload, RedistOptIn, WineRunner};
use run::{PassOutcome, PassStatus};

/// Everything a redist op runs against.
#[derive(Clone)]
pub struct RedistCtx {
    /// One wine step in a bottle, bounded and cancellable.
    pub wine: Arc<dyn WineRunner>,
    /// The engine's string ops (the session end).
    pub engine: Arc<dyn BridgeEngine>,
    /// The shared-redist depot download, in process.
    pub download: Arc<dyn RedistDownload>,
    /// The known-fix `steamSharedRedists` opt-in.
    pub opt_in: Arc<dyn RedistOptIn>,
    /// What the renderer and the app-runtime bus see (progress, the install log).
    pub frontend: Arc<dyn Frontend>,
    pub clock: Arc<dyn Clock>,
    /// The shared cache's `steamapps` directory: `<userData>/steam_store/sharedRedist/steamapps`.
    pub cache_steamapps_dir: PathBuf,
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// `darwin`, `linux` or `win32`, as the install crate's context carries it.
    pub platform: &'static str,
    /// The app-wide shutdown a redist op registers with, as [`crate::ports::BridgeCtx::shutdown`] does.
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<RedistCtx>>> = RwLock::new(None);

/// Installs the process's one redist context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<RedistCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<RedistCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<RedistCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `steambridge_redist_install`'s one argument object. The bottle is not an argument: it is derived from the
/// numeric app id, and `bottleSettings.wineCrossoverBottle` is only checked against it.
///
/// The `Debug` derive is deliberately absent (T-28-04): `bottleSettings` can carry paths.
///
/// There is no wire member for a runner's wineserver: since 97.3-11 Rust reads the registered runner from its own
/// registry ([`crate::head::runner_for`]) and a request that carries `wineserverBinDir` is refused as an unknown member.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RedistInstallArgs {
    pub app_id: String,
    /// The game's bottle settings, an object. Opaque but for `wineCrossoverBottle`.
    pub bottle_settings: Value,
    /// This pass may open a Steam logon for the depot keys. Absent means no.
    #[serde(default)]
    pub allow_logon: Option<bool>,
    /// The registered runner's wineserver bin directory for the session end. Never on the wire: the op fills it from
    /// the runner registry ([`install_op_with_runner`]).
    #[serde(skip)]
    pub runner_bin_dir: Option<String>,
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

impl RedistInstallArgs {
    /// Every string within its bound (UTF-16 code units, as zod counts).
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
    }

    /// The per-game rule: the per-game bottle name the numeric app id names, `None` unless
    /// `bottleSettings.wineCrossoverBottle` is exactly that name. A non-numeric app id names no bottle.
    pub fn per_game_bottle(&self) -> Option<String> {
        let name = bridge_bottle_name_for(&self.app_id)?;
        let given = self
            .bottle_settings
            .as_object()?
            .get("wineCrossoverBottle")?
            .as_str()?;
        (given == name).then_some(name)
    }

    /// The prefix half of the per-game rule: whether wine run with these settings stays in `name`'s own folder.
    /// On a CrossOver wine `CX_BOTTLE` selects the bottle and the prefix is inert, as
    /// `session::launch::prefix_confined` reads it. On any other wine a non-empty `winePrefix` must be the bottle's
    /// folder, compared lexically. An absent or empty prefix is accepted: recorded payloads carry none, and the
    /// production fallback settings always set the bottle's folder.
    pub fn prefix_is_own_bottle(&self, user_home: &Path, name: &str) -> bool {
        let kind = self
            .bottle_settings
            .get("wineVersion")
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str);
        if kind == Some("crossover") {
            return true;
        }
        match self.bottle_settings.get("winePrefix") {
            None | Some(Value::Null) => true,
            Some(Value::String(prefix)) => {
                prefix.is_empty() || Path::new(prefix) == bottle_dir(user_home, name)
            }
            Some(_) => false,
        }
    }
}

const OP: &str = "steambridge_redist_install";

fn bad_args() -> String {
    format!("{OP}:bad-args")
}

/// What a pass answers to its caller: the op's wire answer, or the op's own error word.
type Answer = Result<Value, String>;

/// One pass in flight for one app id (one bottle per app id).
struct Flight {
    /// The leader's `allowLogon`: whether a joiner that needs logon is covered.
    allow_logon: bool,
    /// The leader's answer, set once when it ends (a panic included).
    answer: Mutex<Option<Answer>>,
    done: Condvar,
    /// How many callers joined this pass (a test waits on it).
    joined: AtomicUsize,
}

impl Flight {
    /// Blocks until the leader answered.
    fn wait(&self) -> Answer {
        let mut slot = self.answer.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(answer) = slot.as_ref() {
                return answer.clone();
            }
            slot = self.done.wait(slot).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The passes in flight, by app id. An entry lives exactly as long as its leader's [`Lead`] guard.
static FLIGHTS: Mutex<BTreeMap<String, Arc<Flight>>> = Mutex::new(BTreeMap::new());

/// The leader's guard. On drop (a return or an unwind) it removes the flight, so nobody arriving later joins a
/// finished pass, then publishes the answer and wakes every joiner. A pass that panicked publishes an error
/// word, so no joiner waits forever.
struct Lead<'a> {
    app_id: &'a str,
    flight: Arc<Flight>,
    answer: Option<Answer>,
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        {
            let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
            if table
                .get(self.app_id)
                .is_some_and(|f| Arc::ptr_eq(f, &self.flight))
            {
                table.remove(self.app_id);
            }
        }
        let answer = self
            .answer
            .take()
            .unwrap_or_else(|| Err(format!("{OP}:panic")));
        *self.flight.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
        self.flight.done.notify_all();
    }
}

/// Runs `pass` as the one pass in flight for `app_id`, or joins the one that is (Q6, see the module docs).
/// `allow_logon` is this caller's need. `pass` runs at most once, and only on the caller that leads.
fn single_flight(app_id: &str, allow_logon: bool, pass: impl FnOnce() -> Answer) -> Answer {
    let mut pass = Some(pass);
    loop {
        let flight = {
            let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(app_id).cloned() {
                Some(flight) => {
                    flight.joined.fetch_add(1, Ordering::SeqCst);
                    flight
                }
                None => {
                    let flight = Arc::new(Flight {
                        allow_logon,
                        answer: Mutex::new(None),
                        done: Condvar::new(),
                        joined: AtomicUsize::new(0),
                    });
                    table.insert(app_id.to_string(), flight.clone());
                    drop(table);
                    let mut lead = Lead {
                        app_id,
                        flight,
                        answer: None,
                    };
                    let answer = pass.take().map_or_else(|| Err(bad_args()), |run| run());
                    lead.answer = Some(answer.clone());
                    return answer;
                }
            }
        };
        let answer = flight.wait();
        if flight.allow_logon || !allow_logon {
            return answer;
        }
        // The pass that ended could not open Steam and this caller may: lead, or join, the next one.
    }
}

/// How many callers joined the pass in flight for `app_id`, `None` when nothing is in flight. A test that
/// replays a join waits on it (the golden replay of `joinedFirstCall` steps); it carries no wire meaning.
#[doc(hidden)]
pub fn flight_joiners(app_id: &str) -> Option<usize> {
    FLIGHTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(app_id)
        .map(|f| f.joined.load(Ordering::SeqCst))
}

/// Tests that install or empty the process-wide slot take turns on this.
#[cfg(test)]
pub(crate) static SLOT_TURN: Mutex<()> = Mutex::new(());

/// `steambridge_redist_install` over the installed redist context (`NOT_READY` before the shell's boot). The
/// per-game rule runs first, so a payload naming another bottle is `bad-args` whether or not a context exists.
pub fn install_op(args: &RedistInstallArgs) -> Result<Value, String> {
    args.per_game_bottle().ok_or_else(bad_args)?;
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    install_op_with(&ctx, args)
}

/// [`install_op`] over an explicit context (a test's own).
pub fn install_op_with(ctx: &RedistCtx, args: &RedistInstallArgs) -> Result<Value, String> {
    let runner = crate::head::runner_for(&args.app_id);
    install_op_with_runner(ctx, args, runner.as_ref())
}

/// [`install_op_with`] over an explicit runner (what the head's registry holds for the app, a test's own). A registered
/// DRM or overlay runner wins, as the TypeScript `getBridgeBottleSettings` had it: the pass runs with the runner's wine
/// (every spawn of the title shares one wineserver) and the session end stops the runner's own wineserver first
/// (T-97.1-47). Only `wineVersion` is the runner's: the rest of the caller's settings stands, so a launch's pass keeps
/// the game's per-game environment and the bottle the caller named is still held to the per-game rule.
pub fn install_op_with_runner(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    runner: Option<&crate::head::settings::RunnerEntry>,
) -> Result<Value, String> {
    let resolved;
    let args = match runner {
        Some(entry) => {
            let mut own = args.clone();
            if let Some(settings) = own.bottle_settings.as_object_mut() {
                let mut runners = crate::head::known_fixes::settings_value(&entry.settings);
                settings.insert("wineVersion".to_string(), runners["wineVersion"].take());
            }
            own.runner_bin_dir = crate::head::settings::runner_bin_dir(entry);
            resolved = own;
            &resolved
        }
        None => args,
    };
    // The per-game rule first, on every platform: a payload naming any other bottle is refused the same way
    // everywhere, and the refusal touches nothing.
    let Some(bottle_name) = args.per_game_bottle() else {
        return Err(bad_args());
    };
    if !args.prefix_is_own_bottle(&ctx.user_home, &bottle_name) {
        return Err(bad_args());
    }
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ctx.platform != "darwin" {
        return Ok(PassOutcome::bare(PassStatus::Skipped).to_json());
    }
    // Registered before any read or spawn: a cancel by app id and a quit both reach the run from here.
    let tracked = track_op(&ctx.shutdown, "shared redist run", &args.app_id);
    single_flight(&args.app_id, args.allow_logon == Some(true), || {
        // Cancelled while waiting for another pass on the bottle: nothing is read or written.
        if tracked.token().is_cancelled() {
            return Ok(PassOutcome::bare(PassStatus::Cancelled).to_json());
        }
        let dir = bottle_dir(&ctx.user_home, &bottle_name);
        Ok(run::run_pass(ctx, args, &dir, tracked.token()).to_json())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::WineOutcome;
    use gamelib_core::clock::SystemClock;
    use gamelib_steaminstall::plan::CancelToken;
    use std::time::Duration;

    struct Nothing;

    impl WineRunner for Nothing {
        fn run(&self, _: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            WineOutcome::default()
        }
    }

    impl BridgeEngine for Nothing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Err("not-ready".to_string())
        }
    }

    impl RedistDownload for Nothing {
        fn download(&self, _: &Value, _: &CancelToken, _: &dyn Fn(&str)) -> Result<Value, String> {
            Err("download-failed".to_string())
        }
    }

    impl RedistOptIn for Nothing {
        fn steam_shared_redists(&self, _: &str) -> Option<Value> {
            None
        }
    }

    impl Frontend for Nothing {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    fn ctx() -> Arc<RedistCtx> {
        Arc::new(RedistCtx {
            wine: Arc::new(Nothing),
            engine: Arc::new(Nothing),
            download: Arc::new(Nothing),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: PathBuf::from("/cache/steamapps"),
            user_home: PathBuf::from("/home/u"),
            platform: "darwin",
            shutdown: Shutdown::new(),
        })
    }

    /// The slot is process-wide: tests that touch it take turns (`ops.rs`'s tests share the one turn).
    use super::SLOT_TURN as GUARD;

    #[test]
    fn the_slot_is_empty_until_installed_and_the_first_install_stays() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert!(current().is_none());
        assert!(install(ctx()));
        let first = current().expect("installed");
        assert!(!install(ctx()), "a second install is refused");
        assert!(Arc::ptr_eq(&first, &current().expect("still installed")));
        reset_for_test();
        assert!(current().is_none());
    }

    #[test]
    fn install_for_test_replaces_the_context() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        install_for_test(ctx());
        let replaced = ctx();
        install_for_test(replaced.clone());
        assert!(Arc::ptr_eq(&current().expect("installed"), &replaced));
        reset_for_test();
    }

    // ---- 95.1-07: the op's entry rules and the pass up to the download ----

    use super::ledger::{read_ledger, write_ledger, Ledger, Settled, LEDGER_FILE};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts every wine step and every download, and answers the known-fix opt-in it was given.
    struct Counting {
        wine: AtomicUsize,
        download: AtomicUsize,
        opt_in_reads: AtomicUsize,
        opt_in: Option<Value>,
    }

    impl Counting {
        fn new(opt_in: Option<Value>) -> Arc<Counting> {
            Arc::new(Counting {
                wine: AtomicUsize::new(0),
                download: AtomicUsize::new(0),
                opt_in_reads: AtomicUsize::new(0),
                opt_in,
            })
        }
    }

    impl WineRunner for Counting {
        fn run(&self, _: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            self.wine.fetch_add(1, Ordering::SeqCst);
            WineOutcome::default()
        }
    }

    impl RedistDownload for Counting {
        fn download(&self, _: &Value, _: &CancelToken, _: &dyn Fn(&str)) -> Result<Value, String> {
            self.download.fetch_add(1, Ordering::SeqCst);
            Err("download-failed".to_string())
        }
    }

    impl RedistOptIn for Counting {
        fn steam_shared_redists(&self, _: &str) -> Option<Value> {
            self.opt_in_reads.fetch_add(1, Ordering::SeqCst);
            self.opt_in.clone()
        }
    }

    fn ctx_over(
        home: &Path,
        platform: &'static str,
        opt_in: Arc<dyn RedistOptIn>,
        counts: &Arc<Counting>,
    ) -> RedistCtx {
        RedistCtx {
            wine: counts.clone(),
            engine: Arc::new(Nothing),
            download: counts.clone(),
            opt_in,
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.join("cache/steamapps"),
            user_home: home.to_path_buf(),
            platform,
            shutdown: Shutdown::new(),
        }
    }

    fn args_for(app_id: &str) -> RedistInstallArgs {
        serde_json::from_value(json!({
            "appId": app_id,
            "bottleSettings": { "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}") }
        }))
        .expect("decodes")
    }

    fn bottle_of(home: &Path, app_id: &str) -> PathBuf {
        bottle_dir(home, &format!("GameLibSteamBridge-{app_id}"))
    }

    fn settled_at(opt_in: &[&str]) -> Settled {
        Settled {
            opt_in: opt_in.iter().map(|s| s.to_string()).collect(),
            depot_ids: vec!["228990".to_string()],
            skipped: Vec::new(),
            rejected: None,
            at: "2026-11-29T12:00:00.000Z".to_string(),
        }
    }

    fn seed_ledger(bottle: &Path, settled: Option<Settled>) {
        let mut ledger = Ledger::empty();
        ledger.done.insert("key|dxsetup", "gid-228990".to_string());
        ledger.settled = settled;
        std::fs::create_dir_all(bottle).expect("a bottle folder");
        write_ledger(bottle, &ledger).expect("seeds the ledger");
    }

    fn status_of(out: &Result<Value, String>) -> String {
        out.as_ref().expect("answered")["status"]
            .as_str()
            .expect("a status")
            .to_string()
    }

    #[test]
    fn a_settled_ledger_answers_settled_with_no_download_and_no_wine_step() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510701");
        seed_ledger(&bottle, Some(settled_at(&[])));
        let before = std::fs::read(bottle.join(LEDGER_FILE)).unwrap();
        let out = install_op_with(&ctx, &args_for("9510701"));
        assert_eq!(
            out,
            Ok(json!({ "status": "settled", "installed": [], "failed": [] }))
        );
        assert_eq!(counts.download.load(Ordering::SeqCst), 0);
        assert_eq!(counts.wine.load(Ordering::SeqCst), 0);
        assert_eq!(std::fs::read(bottle.join(LEDGER_FILE)).unwrap(), before);
    }

    #[test]
    fn a_settled_opt_in_equal_in_any_order_is_settled() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(Some(json!(["1", "2", "2", "x"])));
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        seed_ledger(
            &bottle_of(home.path(), "9510702"),
            Some(settled_at(&["2", "1"])),
        );
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510702"))),
            "settled"
        );
    }

    #[test]
    fn a_stale_settled_is_cleared_and_a_failed_download_leaves_the_pass_unsettled() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(Some(json!(["228991"])));
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510703");
        seed_ledger(&bottle, Some(settled_at(&[])));
        let out = install_op_with(&ctx, &args_for("9510703"));
        assert_eq!(
            out,
            Ok(json!({ "status": "unsettled", "installed": [], "failed": [] }))
        );
        let ledger = read_ledger(&bottle).expect("readable");
        assert!(ledger.settled.is_none(), "the stale mark is cleared");
        assert!(ledger.done.contains_key("key|dxsetup"), "the rest is kept");
        assert_eq!(counts.download.load(Ordering::SeqCst), 1);
        assert_eq!(counts.wine.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_download_error_leaves_the_pass_unsettled_and_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510704");
        let out = install_op_with(&ctx, &args_for("9510704"));
        assert_eq!(status_of(&out), "unsettled");
        assert!(!bottle.join(LEDGER_FILE).exists(), "no ledger is created");
        assert_eq!(counts.download.load(Ordering::SeqCst), 1);
    }

    // ---- 95.1-08: the display-driver marker repair and the session end ----

    use super::ledger::DisplayDriver;

    /// A wine step and an engine that behave like a bottle: `reg add` / `reg delete` change a simulated Graphics
    /// value (unless `ignore_writes`), `reg query` reads it, and every call is recorded in order.
    struct Rig {
        calls: Mutex<Vec<String>>,
        kill_args: Mutex<Vec<Value>>,
        graphics: Mutex<Option<String>>,
        ignore_writes: bool,
        kill_answer: bool,
        bin_dir: Option<String>,
        /// The `gameSettings` of every wine step, in order.
        settings: Mutex<Vec<Value>>,
    }

    impl Rig {
        fn new(graphics: Option<&str>) -> Rig {
            Rig {
                calls: Mutex::new(Vec::new()),
                kill_args: Mutex::new(Vec::new()),
                graphics: Mutex::new(graphics.map(str::to_string)),
                ignore_writes: false,
                kill_answer: true,
                settings: Mutex::new(Vec::new()),
                bin_dir: Some(
                    "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin".to_string(),
                ),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl WineRunner for Rig {
        fn run(&self, command: &Value, bound: Duration, _: &CancelToken) -> WineOutcome {
            assert_eq!(
                bound,
                Duration::from_secs(15),
                "a reg step is bounded at 15 s"
            );
            assert_eq!(command["wait"], json!(false));
            self.settings
                .lock()
                .unwrap()
                .push(command["gameSettings"].clone());
            let parts: Vec<&str> = command["commandParts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap())
                .collect();
            self.calls
                .lock()
                .unwrap()
                .push(format!("wine:{}", parts[..2].join(" ")));
            let mut graphics = self.graphics.lock().unwrap();
            let mut stdout = String::new();
            match parts[1] {
                "add" if !self.ignore_writes => *graphics = Some(parts[8].to_string()),
                "delete" if !self.ignore_writes => *graphics = None,
                "query" => {
                    if let Some(value) = graphics.as_ref() {
                        stdout = format!(
                            "HKEY_CURRENT_USER\\Software\\Wine\\Drivers\r\n    Graphics    REG_SZ    {value}\r\n"
                        );
                    }
                }
                _ => {}
            }
            WineOutcome {
                code: Some(0),
                stdout,
                ..WineOutcome::default()
            }
        }
    }

    impl BridgeEngine for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.calls.lock().unwrap().push(format!("engine:{op}"));
            match op {
                "engine_cx_resolve_bin_dir" => {
                    Ok(self.bin_dir.clone().map_or(Value::Null, Value::String))
                }
                "engine_bottle_kill_wineserver" => {
                    self.kill_args.lock().unwrap().push(args);
                    Ok(Value::Bool(self.kill_answer))
                }
                "engine_bottle_reap_survivors" => {
                    assert_eq!(args["scope"], json!("all"));
                    Ok(json!({ "found": [], "terminated": 0, "killed": 0, "kept": [] }))
                }
                _ => Err("unknown".to_string()),
            }
        }
    }

    fn ctx_with_rig(home: &Path, rig: &Arc<Rig>) -> RedistCtx {
        let counts = Counting::new(None);
        RedistCtx {
            wine: rig.clone(),
            engine: rig.clone(),
            ..ctx_over(home, "darwin", counts.clone(), &counts)
        }
    }

    fn seed_marker(bottle: &Path, prior: Option<&str>, settled: Option<Settled>) {
        let mut ledger = Ledger::empty();
        ledger.done.insert("key|dxsetup", "gid-228990".to_string());
        ledger.settled = settled;
        ledger.display_driver = Some(DisplayDriver {
            prior: prior.map(str::to_string),
            at: "2026-11-29T12:00:00.000Z".to_string(),
        });
        std::fs::create_dir_all(bottle).unwrap();
        write_ledger(bottle, &ledger).unwrap();
    }

    const CX_BIN: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin";

    #[test]
    fn a_leftover_display_marker_is_restored_before_the_fast_path_then_cleared() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510705");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510705"))),
            "settled"
        );
        assert_eq!(
            rig.calls(),
            [
                "wine:reg add",
                "wine:reg query",
                "engine:engine_cx_resolve_bin_dir",
                "engine:engine_bottle_kill_wineserver",
                "engine:engine_bottle_reap_survivors",
            ]
        );
        assert_eq!(rig.graphics.lock().unwrap().as_deref(), Some("mac"));
        let kill = rig.kill_args.lock().unwrap()[0].clone();
        assert_eq!(
            kill,
            json!({
                "bottleName": "GameLibSteamBridge-9510705",
                "wineserverBin": format!("{CX_BIN}/wineserver"),
                "extraEnv": { "CX_ROOT": "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver" },
                "timeoutMs": 20000,
            })
        );
        let ledger = read_ledger(&bottle).expect("readable");
        assert!(ledger.display_driver.is_none(), "the marker is cleared");
        assert!(ledger.settled.is_some() && ledger.done.contains_key("key|dxsetup"));
    }

    #[test]
    fn a_marker_with_no_prior_value_deletes_the_graphics_value() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510713");
        seed_marker(&bottle, None, Some(settled_at(&[])));
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510713"))),
            "settled"
        );
        assert_eq!(rig.calls()[..2], ["wine:reg delete", "wine:reg query"]);
        assert!(rig.graphics.lock().unwrap().is_none());
        assert!(read_ledger(&bottle).unwrap().display_driver.is_none());
    }

    #[test]
    fn a_restore_that_never_verifies_tries_twice_ends_the_session_and_keeps_the_marker() {
        let home = tempfile::tempdir().unwrap();
        let mut rig = Rig::new(Some("null"));
        rig.ignore_writes = true;
        let rig = Arc::new(rig);
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510714");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        let before = std::fs::read(bottle.join(LEDGER_FILE)).unwrap();
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510714"))),
            "settled"
        );
        let calls = rig.calls();
        assert_eq!(
            calls.iter().filter(|c| c.starts_with("wine:")).count(),
            4,
            "two attempts of a write and a read-back"
        );
        assert!(calls.contains(&"engine:engine_bottle_kill_wineserver".to_string()));
        assert_eq!(
            std::fs::read(bottle.join(LEDGER_FILE)).unwrap(),
            before,
            "the marker stays for the next launch"
        );
    }

    #[test]
    fn a_session_end_that_did_not_complete_keeps_the_marker_though_the_restore_verified() {
        let home = tempfile::tempdir().unwrap();
        let mut rig = Rig::new(Some("null"));
        rig.kill_answer = false;
        let rig = Arc::new(rig);
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510715");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        install_op_with(&ctx, &args_for("9510715")).unwrap();
        assert_eq!(rig.graphics.lock().unwrap().as_deref(), Some("mac"));
        assert!(rig
            .calls()
            .contains(&"engine:engine_bottle_reap_survivors".to_string()));
        assert!(read_ledger(&bottle).unwrap().display_driver.is_some());
    }

    #[test]
    fn the_repair_runs_before_the_stale_settled_clear_and_the_clear_keeps_no_marker() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let counts = Counting::new(Some(json!(["228991"])));
        let ctx = RedistCtx {
            wine: rig.clone(),
            engine: rig.clone(),
            ..ctx_over(home.path(), "darwin", counts.clone(), &counts)
        };
        let bottle = bottle_of(home.path(), "9510716");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510716"))),
            "unsettled"
        );
        let ledger = read_ledger(&bottle).unwrap();
        assert!(ledger.display_driver.is_none() && ledger.settled.is_none());
        assert_eq!(counts.download.load(Ordering::SeqCst), 1);
    }

    fn args_with(app_id: &str, extra: Value) -> RedistInstallArgs {
        let mut v = json!({
            "appId": app_id,
            "bottleSettings": { "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}") }
        });
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).expect("decodes")
    }

    fn kill_of(rig: &Rig) -> Value {
        rig.kill_args.lock().unwrap()[0].clone()
    }

    /// A registered DRM runner whose wineserver is `<dir>/wineserver` and whose settings name the per-game bottle.
    fn runner_at(dir: &str, app_id: &str) -> crate::head::settings::RunnerEntry {
        crate::head::settings::RunnerEntry {
            kind: crate::head::settings::RunnerKind::Drm,
            settings: serde_json::from_value(json!({
                "wineVersion": { "bin": format!("{dir}/wine"), "name": "runner", "type": "crossover",
                                 "wineserver": format!("{dir}/wineserver") },
                "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}"),
                "enviromentOptions": [],
            }))
            .unwrap(),
        }
    }

    #[test]
    fn a_registered_runners_wineserver_ends_first_from_the_registry_and_crossover_is_not_asked() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510717");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        let args = args_with("9510717", json!({}));
        let runner = runner_at("/opt/drm/runner/bin", "9510717");
        install_op_with_runner(&ctx, &args, Some(&runner)).unwrap();
        let calls = rig.calls();
        assert!(!calls.contains(&"engine:engine_cx_resolve_bin_dir".to_string()));
        let kill = kill_of(&rig);
        assert_eq!(
            kill["wineserverBin"],
            json!("/opt/drm/runner/bin/wineserver")
        );
        assert_eq!(kill["extraEnv"], json!({ "CX_ROOT": "/opt/drm/runner" }));
        // The runner's wineserver stop is the pass's first engine step: it never trails a redist or wine step that
        // would run beside it, because the display restore ends the session before it touches the bottle's Wine.
        let stop = calls
            .iter()
            .position(|c| c == "engine:engine_bottle_kill_wineserver")
            .expect("the session end ran");
        assert!(
            calls[..stop].iter().all(|c| c.starts_with("wine:")),
            "{calls:?}"
        );
    }

    #[test]
    fn a_registered_runner_replaces_only_the_wine_and_keeps_the_callers_per_game_environment() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        seed_marker(
            &bottle_of(home.path(), "9510792"),
            Some("mac"),
            Some(settled_at(&[])),
        );
        let env = json!([{ "key": "WINEMSYNC", "value": "0" }]);
        let args = args_with(
            "9510792",
            json!({ "bottleSettings": {
                "wineCrossoverBottle": "GameLibSteamBridge-9510792",
                "wineVersion": { "type": "crossover", "bin": "/stock/bin/wine" },
                "enviromentOptions": env,
            } }),
        );
        let runner = runner_at("/opt/env/bin", "9510792");
        install_op_with_runner(&ctx, &args, Some(&runner)).unwrap();
        let steps = rig.settings.lock().unwrap().clone();
        assert!(!steps.is_empty(), "the display restore ran wine steps");
        for settings in &steps {
            assert_eq!(settings["enviromentOptions"], env);
            assert_eq!(settings["wineVersion"]["bin"], json!("/opt/env/bin/wine"));
            assert_eq!(
                settings["wineVersion"]["wineserver"],
                json!("/opt/env/bin/wineserver")
            );
        }
    }

    #[test]
    fn a_registered_runner_does_not_admit_a_caller_naming_another_bottle() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        let args = args_with(
            "9510793",
            json!({ "bottleSettings": { "wineCrossoverBottle": "GameLibSteam" } }),
        );
        let runner = runner_at("/opt/env/bin", "9510793");
        assert_eq!(
            install_op_with_runner(&ctx, &args, Some(&runner)),
            Err(bad_args())
        );
        assert!(rig.calls().is_empty(), "the refusal touches nothing");
    }

    #[test]
    fn a_registered_runners_settings_win_over_the_callers_and_a_wire_dir_is_refused() {
        // Its own app id: the pass is single-flight per app id, so two tests sharing one would join each other's run.
        let home = tempfile::tempdir().unwrap();
        let engine_bin = home.path().join("engine-wineserver");
        std::fs::write(&engine_bin, b"").unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        seed_marker(
            &bottle_of(home.path(), "9510791"),
            Some("mac"),
            Some(settled_at(&[])),
        );
        // The caller names an engine wineserver; the registered runner's own wineserver wins over it.
        let args = args_with(
            "9510791",
            json!({ "bottleSettings": {
                "wineCrossoverBottle": "GameLibSteamBridge-9510791",
                "wineVersion": { "type": "wine", "wineserver": engine_bin.to_string_lossy() }
            } }),
        );
        let runner = runner_at("/opt/ov/bin", "9510791");
        install_op_with_runner(&ctx, &args, Some(&runner)).unwrap();
        assert_eq!(
            kill_of(&rig)["wineserverBin"],
            json!("/opt/ov/bin/wineserver")
        );
        // With no runner the caller's engine wineserver is used, as before.
        let rig2 = Arc::new(Rig::new(Some("null")));
        let ctx2 = ctx_with_rig(home.path(), &rig2);
        seed_marker(
            &bottle_of(home.path(), "9510791"),
            Some("mac"),
            Some(settled_at(&[])),
        );
        install_op_with_runner(&ctx2, &args, None).unwrap();
        assert_eq!(
            kill_of(&rig2)["wineserverBin"],
            json!(engine_bin.to_string_lossy())
        );
        // The retired wire member is an unknown member now.
        let refused = serde_json::from_value::<RedistInstallArgs>(json!({
            "appId": "9510791",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-9510791" },
            "wineserverBinDir": "/opt/cx/bin"
        }));
        assert!(refused.is_err());
    }

    #[test]
    fn the_session_end_uses_a_non_crossover_engine_wineserver_with_user_crossover() {
        let home = tempfile::tempdir().unwrap();
        let engine_bin = home.path().join("engine-wineserver");
        std::fs::write(&engine_bin, b"").unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510718");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        let args = args_with(
            "9510718",
            json!({ "bottleSettings": {
                "wineCrossoverBottle": "GameLibSteamBridge-9510718",
                "wineVersion": { "type": "wine", "wineserver": engine_bin.to_string_lossy() }
            } }),
        );
        install_op_with(&ctx, &args).unwrap();
        assert!(!rig
            .calls()
            .contains(&"engine:engine_cx_resolve_bin_dir".to_string()));
        let kill = kill_of(&rig);
        assert_eq!(kill["wineserverBin"], json!(engine_bin.to_string_lossy()));
        assert_eq!(kill["extraEnv"], json!({ "USER": "crossover" }));
    }

    #[test]
    fn an_unusable_engine_wineserver_falls_back_to_crossovers_own() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(Some("null")));
        let ctx = ctx_with_rig(home.path(), &rig);
        for (id, wineserver) in [
            ("9510719", "/no/such/wineserver"),
            ("9510720", "relative/wineserver"),
        ] {
            seed_marker(
                &bottle_of(home.path(), id),
                Some("mac"),
                Some(settled_at(&[])),
            );
            let args = args_with(
                id,
                json!({ "bottleSettings": {
                    "wineCrossoverBottle": format!("GameLibSteamBridge-{id}"),
                    "wineVersion": { "type": "wine", "wineserver": wineserver }
                } }),
            );
            install_op_with(&ctx, &args).unwrap();
        }
        let kills = rig.kill_args.lock().unwrap().clone();
        assert_eq!(kills.len(), 2);
        for kill in kills {
            assert_eq!(kill["wineserverBin"], json!(format!("{CX_BIN}/wineserver")));
        }
    }

    #[test]
    fn no_crossover_install_skips_the_kill_but_still_reaps() {
        let home = tempfile::tempdir().unwrap();
        let mut rig = Rig::new(Some("null"));
        rig.bin_dir = None;
        let rig = Arc::new(rig);
        let ctx = ctx_with_rig(home.path(), &rig);
        // Its own app id: the op single-flights by app id process-wide, so a test sharing one can join this pass.
        let bottle = bottle_of(home.path(), "9510794");
        seed_marker(&bottle, Some("mac"), Some(settled_at(&[])));
        install_op_with(&ctx, &args_for("9510794")).unwrap();
        let calls = rig.calls();
        assert!(!calls.contains(&"engine:engine_bottle_kill_wineserver".to_string()));
        assert!(calls.contains(&"engine:engine_bottle_reap_survivors".to_string()));
        assert!(read_ledger(&bottle).unwrap().display_driver.is_some());
    }

    #[test]
    fn a_session_end_over_a_missing_bottle_folder_ends_nothing() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(None));
        let ctx = ctx_with_rig(home.path(), &rig);
        let args = args_for("9510722");
        let missing = bottle_of(home.path(), "9510722");
        assert!(!run::end_session(
            &ctx,
            &args,
            "GameLibSteamBridge-9510722",
            &missing
        ));
        assert!(rig.calls().is_empty());
    }

    #[test]
    fn a_newer_ledger_answers_skipped_and_is_never_written() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510706");
        std::fs::create_dir_all(&bottle).unwrap();
        let newer = br#"{"version":99,"done":{},"timedOut":{},"settled":{"optIn":["1"],"depotIds":[],"skipped":[],"at":"x"}}"#;
        std::fs::write(bottle.join(LEDGER_FILE), newer).unwrap();
        let out = install_op_with(&ctx, &args_for("9510706"));
        assert_eq!(
            out,
            Ok(json!({ "status": "skipped", "installed": [], "failed": [] }))
        );
        assert_eq!(std::fs::read(bottle.join(LEDGER_FILE)).unwrap(), newer);
        assert_eq!(std::fs::read_dir(&bottle).unwrap().count(), 1, "no backup");
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn off_macos_the_op_answers_skipped_and_touches_nothing() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let bottle = bottle_of(home.path(), "9510707");
        // An unreadable ledger would be copied aside by a read: its bytes and the folder prove no read happened.
        std::fs::create_dir_all(&bottle).unwrap();
        std::fs::write(bottle.join(LEDGER_FILE), b"not json").unwrap();
        for platform in ["linux", "win32"] {
            let ctx = ctx_over(home.path(), platform, counts.clone(), &counts);
            let out = install_op_with(&ctx, &args_for("9510707"));
            assert_eq!(
                out,
                Ok(json!({ "status": "skipped", "installed": [], "failed": [] })),
                "{platform}"
            );
        }
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
        assert_eq!(std::fs::read_dir(&bottle).unwrap().count(), 1);
        assert_eq!(
            std::fs::read(bottle.join(LEDGER_FILE)).unwrap(),
            b"not json"
        );
    }

    #[test]
    fn with_no_redist_context_the_op_answers_not_ready() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert_eq!(install_op(&args_for("9510708")), Err(NOT_READY.to_string()));
    }

    #[test]
    fn the_op_over_the_installed_context_answers_through_the_slot() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        install_for_test(Arc::new(ctx_over(
            home.path(),
            "darwin",
            counts.clone(),
            &counts,
        )));
        seed_ledger(&bottle_of(home.path(), "9510709"), Some(settled_at(&[])));
        assert_eq!(status_of(&install_op(&args_for("9510709"))), "settled");
        reset_for_test();
    }

    #[test]
    fn a_call_once_shutdown_began_is_refused_and_touches_nothing() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
        assert_eq!(
            install_op_with(&ctx, &args_for("9510710")),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn the_per_game_rule_refuses_every_other_bottle_before_anything_runs() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let with = |app_id: &str, settings: Value| -> RedistInstallArgs {
            serde_json::from_value(json!({ "appId": app_id, "bottleSettings": settings }))
                .expect("decodes")
        };
        let refused = [
            with(
                "70",
                json!({ "wineCrossoverBottle": "GameLibSteamBridge-71" }),
            ),
            with("70", json!({ "wineCrossoverBottle": "GameLibSteamBridge" })),
            with("70", json!({ "wineCrossoverBottle": "Steam" })),
            with(
                "70",
                json!({ "wineCrossoverBottle": "../GameLibSteamBridge-70" }),
            ),
            with(
                "70",
                json!({ "wineCrossoverBottle": " GameLibSteamBridge-70" }),
            ),
            with("70", json!({ "wineCrossoverBottle": 70 })),
            with("70", json!({})),
            with("70", json!(null)),
            with("70", json!([])),
            with("70", json!("GameLibSteamBridge-70")),
            with(
                "7x",
                json!({ "wineCrossoverBottle": "GameLibSteamBridge-7x" }),
            ),
            with("", json!({ "wineCrossoverBottle": "GameLibSteamBridge-" })),
        ];
        for args in &refused {
            assert_eq!(
                install_op_with(&ctx, args),
                Err("steambridge_redist_install:bad-args".to_string())
            );
        }
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
        assert!(std::fs::read_dir(home.path()).unwrap().next().is_none());
    }

    // ---- 95.1 IN-04: on a non-CrossOver wine the prefix selects where the pass runs ----

    fn with_wine(app_id: &str, kind: &str, prefix: Option<&Path>) -> RedistInstallArgs {
        let mut settings = json!({
            "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}"),
            "wineVersion": { "type": kind },
        });
        if let Some(prefix) = prefix {
            settings["winePrefix"] = json!(prefix.to_string_lossy());
        }
        args_with(app_id, json!({ "bottleSettings": settings }))
    }

    #[test]
    fn a_wine_engine_prefix_that_is_not_the_games_bottle_is_refused_before_anything_runs() {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(None));
        let ctx = ctx_with_rig(home.path(), &rig);
        let bottle = bottle_of(home.path(), "9510841");
        std::fs::create_dir_all(&bottle).unwrap();
        let other = home.path().join("someone-elses-prefix");
        let out = install_op_with_runner(&ctx, &with_wine("9510841", "wine", Some(&other)), None);
        assert_eq!(out, Err("steambridge_redist_install:bad-args".to_string()));
        assert!(rig.calls().is_empty());
        assert!(!bottle.join(LEDGER_FILE).exists());
        assert!(!other.exists());
    }

    fn allowed(app_id: &str, kind: &str, prefix: impl FnOnce(&Path) -> Option<PathBuf>) {
        let home = tempfile::tempdir().unwrap();
        let rig = Arc::new(Rig::new(None));
        let ctx = ctx_with_rig(home.path(), &rig);
        seed_ledger(&bottle_of(home.path(), app_id), Some(settled_at(&[])));
        let prefix = prefix(home.path());
        let args = with_wine(app_id, kind, prefix.as_deref());
        assert_eq!(
            status_of(&install_op_with_runner(&ctx, &args, None)),
            "settled"
        );
    }

    #[test]
    fn a_wine_engine_prefix_that_is_the_games_bottle_runs() {
        allowed("9510842", "wine", |home| Some(bottle_of(home, "9510842")));
    }

    #[test]
    fn a_crossover_wine_runs_whatever_the_prefix_says() {
        allowed("9510843", "crossover", |home| Some(home.join("unrelated")));
    }

    #[test]
    fn a_wine_engine_with_no_prefix_runs() {
        allowed("9510844", "wine", |_| None);
    }

    #[test]
    fn the_bounds_refuse_an_over_long_id() {
        let mk = |extra: Value| -> RedistInstallArgs {
            let mut v = json!({
                "appId": "70",
                "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" }
            });
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value(v).expect("decodes")
        };
        assert!(mk(json!({})).within_bounds());
        let long = "9".repeat(ID_MAX + 1);
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": long,
            "bottleSettings": {}
        }))
        .unwrap();
        assert!(!args.within_bounds());
    }

    /// Reads the opt-in slowly and records how many passes were inside at once.
    struct Slow {
        inside: AtomicUsize,
        most: AtomicUsize,
        reads: AtomicUsize,
    }

    impl RedistOptIn for Slow {
        fn steam_shared_redists(&self, _: &str) -> Option<Value> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let now = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(150));
            self.inside.fetch_sub(1, Ordering::SeqCst);
            Some(json!(["228991"]))
        }
    }

    #[test]
    fn two_passes_on_one_bottle_serialise_their_ledger_writes() {
        // A play-time pass (no logon) is in flight; an install-time call that needs logon arrives, so it runs
        // its own pass after it (Q6). The two never overlap on the bottle.
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let slow = Arc::new(Slow {
            inside: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
        });
        let ctx = Arc::new(ctx_over(home.path(), "darwin", slow.clone(), &counts));
        let bottle = bottle_of(home.path(), "9510711");
        seed_ledger(&bottle, Some(settled_at(&[])));
        let first = {
            let ctx = ctx.clone();
            std::thread::spawn(move || install_op_with(&ctx, &args_for("9510711")))
        };
        wait_until(|| slow.inside.load(Ordering::SeqCst) == 1);
        let second = {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                install_op_with(&ctx, &args_with("9510711", json!({ "allowLogon": true })))
            })
        };
        for w in [first, second] {
            assert_eq!(status_of(&w.join().expect("returned")), "unsettled");
        }
        assert_eq!(slow.reads.load(Ordering::SeqCst), 2, "both passes ran");
        assert_eq!(
            slow.most.load(Ordering::SeqCst),
            1,
            "never two passes inside one bottle at once"
        );
        let ledger = read_ledger(&bottle).expect("the ledger is intact");
        assert!(ledger.settled.is_none());
        assert!(ledger.done.contains_key("key|dxsetup"));
        let tmp = std::fs::read_dir(&bottle)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".gamelib-tmp"))
            .count();
        assert_eq!(tmp, 0, "no temp file is left");
    }

    #[test]
    fn two_calls_with_the_same_needs_share_one_pass_and_one_answer() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let slow = Arc::new(Slow {
            inside: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
        });
        let ctx = Arc::new(ctx_over(home.path(), "darwin", slow.clone(), &counts));
        seed_ledger(&bottle_of(home.path(), "9510723"), Some(settled_at(&[])));
        let first = {
            let ctx = ctx.clone();
            std::thread::spawn(move || install_op_with(&ctx, &args_for("9510723")))
        };
        wait_until(|| slow.inside.load(Ordering::SeqCst) == 1);
        let second = {
            let ctx = ctx.clone();
            std::thread::spawn(move || install_op_with(&ctx, &args_for("9510723")))
        };
        let (a, b) = (first.join().unwrap(), second.join().unwrap());
        assert_eq!(a, b);
        assert_eq!(slow.reads.load(Ordering::SeqCst), 1, "one pass for both");
    }

    // ---- the single-flight itself, over a pass that blocks until released ----

    use std::sync::mpsc;

    /// The joiners the flight of `app_id` has counted, `None` when nothing is in flight.
    fn joined(app_id: &str) -> Option<usize> {
        flight_joiners(app_id)
    }

    fn wait_until(mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "timed out waiting");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A leader that reports it started, then blocks until released, then answers `answer`.
    fn blocked_leader(
        app_id: &'static str,
        allow_logon: bool,
        answer: &'static str,
    ) -> (
        std::thread::JoinHandle<Answer>,
        mpsc::Sender<()>,
        Arc<AtomicUsize>,
    ) {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        let handle = std::thread::spawn(move || {
            single_flight(app_id, allow_logon, || {
                counted.fetch_add(1, Ordering::SeqCst);
                started_tx.send(()).unwrap();
                let _ = release_rx.recv();
                Ok(json!(answer))
            })
        });
        started_rx.recv().unwrap();
        (handle, release_tx, runs)
    }

    #[test]
    fn a_joiner_the_leader_covers_gets_the_leaders_answer_and_runs_nothing() {
        for (leader_logon, joiner_logon) in [(false, false), (true, true), (true, false)] {
            let app = "single-flight-covered";
            let (leader, release, runs) = blocked_leader(app, leader_logon, "leader");
            let joiner_runs = Arc::new(AtomicUsize::new(0));
            let joiner = {
                let counted = joiner_runs.clone();
                std::thread::spawn(move || {
                    single_flight(app, joiner_logon, || {
                        counted.fetch_add(1, Ordering::SeqCst);
                        Ok(json!("joiner"))
                    })
                })
            };
            wait_until(|| joined(app).is_some_and(|n| n >= 1));
            release.send(()).unwrap();
            assert_eq!(leader.join().unwrap(), Ok(json!("leader")));
            assert_eq!(joiner.join().unwrap(), Ok(json!("leader")));
            assert_eq!(runs.load(Ordering::SeqCst), 1);
            assert_eq!(joiner_runs.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn a_joiner_that_needs_allow_logon_waits_for_a_leader_without_it_then_runs_its_own_pass() {
        let app = "single-flight-q6";
        let (leader, release, _) = blocked_leader(app, false, "leader");
        let own_runs = Arc::new(AtomicUsize::new(0));
        let joiner = {
            let counted = own_runs.clone();
            std::thread::spawn(move || {
                single_flight(app, true, || {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok(json!("own"))
                })
            })
        };
        wait_until(|| joined(app).is_some_and(|n| n >= 1));
        assert_eq!(
            own_runs.load(Ordering::SeqCst),
            0,
            "it waits for the leader"
        );
        release.send(()).unwrap();
        assert_eq!(leader.join().unwrap(), Ok(json!("leader")));
        assert_eq!(joiner.join().unwrap(), Ok(json!("own")));
        assert_eq!(own_runs.load(Ordering::SeqCst), 1);
        assert!(joined(app).is_none(), "nothing is left in flight");
    }

    #[test]
    fn two_joiners_that_need_allow_logon_share_the_one_own_pass() {
        let app = "single-flight-q6-two";
        let (leader, release, _) = blocked_leader(app, false, "leader");
        let own_runs = Arc::new(AtomicUsize::new(0));
        let spawn_joiner = |id: &'static str| {
            let counted = own_runs.clone();
            std::thread::spawn(move || {
                single_flight(app, true, || {
                    counted.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(100));
                    Ok(json!(id))
                })
            })
        };
        let first = spawn_joiner("own");
        let second = spawn_joiner("own");
        wait_until(|| joined(app).is_some_and(|n| n >= 2));
        release.send(()).unwrap();
        leader.join().unwrap().unwrap();
        assert_eq!(first.join().unwrap(), Ok(json!("own")));
        assert_eq!(second.join().unwrap(), Ok(json!("own")));
        assert_eq!(
            own_runs.load(Ordering::SeqCst),
            1,
            "the second joined the first's pass"
        );
    }

    #[test]
    fn a_leader_that_panics_releases_its_joiners_and_leaves_nothing_in_flight() {
        let app = "single-flight-panic";
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let leader = std::thread::spawn(move || {
            single_flight(app, false, || -> Answer {
                started_tx.send(()).unwrap();
                let _ = release_rx.recv();
                panic!("the pass failed");
            })
        });
        started_rx.recv().unwrap();
        let joiner = std::thread::spawn(move || single_flight(app, false, || Ok(json!("never"))));
        wait_until(|| joined(app).is_some_and(|n| n >= 1));
        release_tx.send(()).unwrap();
        assert!(
            leader.join().is_err(),
            "the leader's panic propagates to its own caller"
        );
        assert_eq!(
            joiner.join().unwrap(),
            Err("steambridge_redist_install:panic".to_string())
        );
        assert!(joined(app).is_none());
        assert_eq!(
            single_flight(app, false, || Ok(json!("next"))),
            Ok(json!("next"))
        );
    }

    #[test]
    fn a_cancel_by_app_id_reaches_a_pass_that_is_waiting_for_the_flight() {
        use gamelib_steaminstall::ops::cancel_tracked_app;
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = Arc::new(ctx_over(home.path(), "darwin", counts.clone(), &counts));
        let bottle = bottle_of(home.path(), "9510712");
        seed_ledger(&bottle, Some(settled_at(&["1"])));
        let before = std::fs::read(bottle.join(LEDGER_FILE)).unwrap();
        // A pass without logon is in flight; the call under test needs logon, so it waits for it.
        let (leader, release, _) = blocked_leader("9510712", false, "leader");
        let worker = {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                install_op_with(&ctx, &args_with("9510712", json!({ "allowLogon": true })))
            })
        };
        // The run registers before it waits for the flight: poll until a cancel finds it.
        wait_until(|| cancel_tracked_app("9510712") > 0);
        release.send(()).unwrap();
        leader.join().unwrap().unwrap();
        let out = worker.join().expect("returned");
        assert_eq!(
            out,
            Ok(json!({ "status": "cancelled", "installed": [], "failed": [] }))
        );
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
        assert_eq!(std::fs::read(bottle.join(LEDGER_FILE)).unwrap(), before);
    }

    // ---- 95.1-12: the download, the entry loop and the settle ----

    /// A download that answers a fixed reply, cancelling the run of `cancel_app` first when told to.
    struct Replying {
        reply: Value,
        cancel_app: Option<&'static str>,
        calls: AtomicUsize,
        most: AtomicUsize,
        inside: AtomicUsize,
        args: Mutex<Vec<Value>>,
    }

    impl Replying {
        fn new(reply: Value, cancel_app: Option<&'static str>) -> Arc<Replying> {
            Arc::new(Replying {
                reply,
                cancel_app,
                calls: AtomicUsize::new(0),
                most: AtomicUsize::new(0),
                inside: AtomicUsize::new(0),
                args: Mutex::new(Vec::new()),
            })
        }
    }

    impl RedistDownload for Replying {
        fn download(
            &self,
            args: &Value,
            _: &CancelToken,
            _: &dyn Fn(&str),
        ) -> Result<Value, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.args.lock().unwrap().push(args.clone());
            let now = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            if let Some(app) = self.cancel_app {
                gamelib_steaminstall::ops::cancel_tracked_app(app);
            }
            std::thread::sleep(Duration::from_millis(60));
            self.inside.fetch_sub(1, Ordering::SeqCst);
            Ok(self.reply.clone())
        }
    }

    /// A wine step that answers like a bottle with nothing installed and no Graphics value that parses (so the
    /// display is never switched): the HasRunKey query is not marked, every other step succeeds. An installer
    /// (the 300 s bound) answers `installer_code`.
    struct Bottle {
        runs: Mutex<Vec<Vec<String>>>,
        installer_code: i32,
    }

    impl Bottle {
        fn new(installer_code: i32) -> Arc<Bottle> {
            Arc::new(Bottle {
                runs: Mutex::new(Vec::new()),
                installer_code,
            })
        }
    }

    impl WineRunner for Bottle {
        fn run(&self, command: &Value, bound: Duration, _: &CancelToken) -> WineOutcome {
            let parts: Vec<String> = command["commandParts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_string())
                .collect();
            let query = parts.get(1).map(String::as_str) == Some("query");
            let graphics = query && parts.get(2).is_some_and(|k| k.contains("Drivers"));
            self.runs.lock().unwrap().push(parts);
            let code = if bound == super::run::REDIST_PROCESS_TIMEOUT {
                self.installer_code
            } else if query && !graphics {
                1
            } else {
                0
            };
            WineOutcome {
                code: Some(code),
                ..WineOutcome::default()
            }
        }
    }

    fn vcredist_reply() -> Value {
        json!({
            "status": "ok",
            "depots": [{
                "depotId": "228983",
                "gid": "gid-228983",
                "kind": "vcredist",
                "label": "vcredist 2010",
                "installDirHost": "/cache/steamapps/common/Steamworks Shared",
                "entries": [{
                    "name": "x86",
                    "hasRunKey": "HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2010",
                    "minimumHasRunValue": 1,
                    "processes": [{
                        "process": "%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\vcredist_x86.exe",
                        "command": "/quiet /norestart"
                    }],
                    "requirementOs": null
                }]
            }],
            "failed": [],
            "skipped": []
        })
    }

    fn ctx_downloading(
        home: &Path,
        download: &Arc<Replying>,
        bottle: &Arc<Bottle>,
        counts: &Arc<Counting>,
    ) -> RedistCtx {
        RedistCtx {
            wine: bottle.clone(),
            download: download.clone(),
            ..ctx_over(home, "darwin", counts.clone(), counts)
        }
    }

    #[test]
    fn a_download_that_answers_aborted_is_cancelled_when_the_run_was_cancelled_else_unsettled() {
        let aborted =
            json!({ "status": "aborted", "depots": [], "failed": ["228983"], "skipped": [] });
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let bottle = Bottle::new(0);

        // The op's own token fired during the plan-build reads.
        let cancelled = Replying::new(aborted.clone(), Some("9510731"));
        let ctx = ctx_downloading(home.path(), &cancelled, &bottle, &counts);
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510731"))),
            "cancelled"
        );

        // Aborted with nothing cancelled on our side: retry next launch, and never `offline`.
        let plain = Replying::new(aborted, None);
        let ctx = ctx_downloading(home.path(), &plain, &bottle, &counts);
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510732"))),
            "unsettled"
        );

        assert!(bottle.runs.lock().unwrap().is_empty(), "nothing ran");
        for app in ["9510731", "9510732"] {
            assert!(
                !bottle_of(home.path(), app).join(LEDGER_FILE).exists(),
                "nothing settled or was written"
            );
        }
    }

    #[test]
    fn the_download_call_carries_the_run_and_a_malformed_reply_is_offline() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(Some(json!(["228991", "x"])));
        let bottle = Bottle::new(0);
        let download = Replying::new(json!({ "status": "ok", "depots": [{ "id": 1 }] }), None);
        let ctx = ctx_downloading(home.path(), &download, &bottle, &counts);
        let out = install_op_with(&ctx, &args_with("9510733", json!({ "allowLogon": true })));
        assert_eq!(status_of(&out), "offline");
        let sent = download.args.lock().unwrap()[0].clone();
        assert_eq!(sent["gameAppId"], json!("9510733"));
        assert_eq!(sent["optInDepotIds"], json!(["228991"]));
        assert_eq!(sent["allowLogon"], json!(true));
        assert!(sent["cacheSteamappsDir"]
            .as_str()
            .unwrap()
            .ends_with("cache/steamapps"));
        assert!(bottle.runs.lock().unwrap().is_empty(), "nothing ran");

        // No `allowLogon` asked for: none in the download call.
        install_op_with(&ctx, &args_for("9510734")).unwrap();
        assert!(download.args.lock().unwrap()[1].get("allowLogon").is_none());
    }

    #[test]
    fn an_install_writes_its_ledger_inside_the_flight_and_a_waiting_call_finds_it_settled() {
        // The pass's entry-loop writes (the done record, the settle) happen only while the app id's flight is
        // held: a second call that needs logon waits for it, then reads the finished ledger.
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let bottle = Bottle::new(0);
        let download = Replying::new(vcredist_reply(), None);
        std::fs::create_dir_all(bottle_of(home.path(), "9510735")).unwrap();
        let ctx = Arc::new(ctx_downloading(home.path(), &download, &bottle, &counts));
        let first = {
            let ctx = ctx.clone();
            std::thread::spawn(move || install_op_with(&ctx, &args_for("9510735")))
        };
        wait_until(|| download.inside.load(Ordering::SeqCst) == 1);
        let second = {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                install_op_with(&ctx, &args_with("9510735", json!({ "allowLogon": true })))
            })
        };
        let first = first.join().unwrap().unwrap();
        assert_eq!(first["status"], json!("settled"));
        assert_eq!(first["installed"], json!(["vcredist 2010"]));
        assert_eq!(status_of(&second.join().unwrap()), "settled");
        assert_eq!(
            download.calls.load(Ordering::SeqCst),
            1,
            "the second call found the ledger settled"
        );
        assert_eq!(download.most.load(Ordering::SeqCst), 1);
        let dir = bottle_of(home.path(), "9510735");
        let ledger = read_ledger(&dir).expect("the ledger is intact");
        assert_eq!(ledger.done.len(), 1);
        assert_eq!(ledger.settled.expect("settled").depot_ids, vec!["228983"]);
        let tmp = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".gamelib-tmp"))
            .count();
        assert_eq!(tmp, 0, "no temp file is left");
    }

    #[test]
    fn an_installer_that_does_not_succeed_never_settles_and_is_answered_as_failed() {
        // 95.1-13 records the failure; until then the pass still must not settle what did not install.
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let bottle = Bottle::new(5);
        let download = Replying::new(vcredist_reply(), None);
        let ctx = ctx_downloading(home.path(), &download, &bottle, &counts);
        let out = install_op_with(&ctx, &args_for("9510736")).unwrap();
        assert_eq!(out["status"], json!("unsettled"));
        assert_eq!(out["installed"], json!([]));
        assert_eq!(out["failed"].as_array().unwrap().len(), 1);
        let ledger = read_ledger(&bottle_of(home.path(), "9510736")).unwrap();
        assert!(ledger.settled.is_none() && ledger.done.is_empty());
    }
}
