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
//! shared bottle can never be addressed, T-95.1-12), the platform gate (off macOS the op answers `skipped` and
//! touches nothing, A6), `track_op` for the whole run (so `steaminstall_cancel` by app id and a quit reach it,
//! before any read or spawn, T-95.1-14), and the per-bottle lock for the pass ([`run::run_pass`]).
//!
//! Secret hygiene (T-28-04): no port derives `Debug`, and nothing here formats an argument, a path or a record.

pub mod ledger;
pub mod pure;
pub mod run;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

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
/// The `Debug` derive is deliberately absent (T-28-04): `bottleSettings` and `wineserverBinDir` can carry paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RedistInstallArgs {
    pub app_id: String,
    /// The game's bottle settings, an object. Opaque but for `wineCrossoverBottle`.
    pub bottle_settings: Value,
    /// This pass may open a Steam logon for the depot keys. Absent means no.
    #[serde(default)]
    pub allow_logon: Option<bool>,
    /// The wineserver's bin directory for the session end (the engine hint), absolute.
    #[serde(default)]
    pub wineserver_bin_dir: Option<String>,
}

/// The longest `wineserverBinDir`, in UTF-16 code units (zod's `.length`).
pub const BIN_DIR_MAX: usize = 4096;

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

impl RedistInstallArgs {
    /// Every string within its bound (UTF-16 code units, as zod counts) and `wineserverBinDir`, when sent,
    /// absolute and free of NUL.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
            && self.wineserver_bin_dir.as_deref().is_none_or(|dir| {
                utf16_len(dir) <= BIN_DIR_MAX && !dir.contains('\0') && Path::new(dir).is_absolute()
            })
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
}

const OP: &str = "steambridge_redist_install";

fn bad_args() -> String {
    format!("{OP}:bad-args")
}

/// One lock per app id (one bottle per app id): a pass holds it for its whole run, so two passes on one bottle
/// never write the ledger's fixed-name temp file at once. Entries are never removed: one per game the user
/// runs a pass for.
static BOTTLE_LOCKS: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

fn bottle_lock(app_id: &str) -> Arc<Mutex<()>> {
    let mut table = BOTTLE_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    table.entry(app_id.to_string()).or_default().clone()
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
    // The per-game rule first, on every platform: a payload naming any other bottle is refused the same way
    // everywhere, and the refusal touches nothing.
    let Some(bottle_name) = args.per_game_bottle() else {
        return Err(bad_args());
    };
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ctx.platform != "darwin" {
        return Ok(PassOutcome::bare(PassStatus::Skipped).to_json());
    }
    // Registered before any read or spawn: a cancel by app id and a quit both reach the run from here.
    let tracked = track_op(&ctx.shutdown, "shared redist run", &args.app_id);
    let lock = bottle_lock(&args.app_id);
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    // Cancelled while waiting for another pass on the bottle: nothing is read or written.
    if tracked.token().is_cancelled() {
        return Ok(PassOutcome::bare(PassStatus::Cancelled).to_json());
    }
    let dir = bottle_dir(&ctx.user_home, &bottle_name);
    Ok(run::run_pass(ctx, args, &dir, tracked.token()).to_json())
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
    fn a_stale_settled_is_cleared_and_the_pass_stops_at_the_download_boundary() {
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
        assert_eq!(counts.download.load(Ordering::SeqCst), 0);
        assert_eq!(counts.wine.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_ledger_with_nothing_settled_is_unsettled_and_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510704");
        let out = install_op_with(&ctx, &args_for("9510704"));
        assert_eq!(status_of(&out), "unsettled");
        assert!(!bottle.join(LEDGER_FILE).exists(), "no ledger is created");
        assert_eq!(counts.download.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_leftover_display_marker_stops_the_pass_before_the_fast_path_and_keeps_the_ledger() {
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = ctx_over(home.path(), "darwin", counts.clone(), &counts);
        let bottle = bottle_of(home.path(), "9510705");
        let mut ledger = Ledger::empty();
        ledger.settled = Some(settled_at(&[]));
        ledger.display_driver = Some(super::ledger::DisplayDriver {
            prior: None,
            at: "2026-11-29T12:00:00.000Z".to_string(),
        });
        write_ledger(&bottle, &ledger).unwrap();
        let before = std::fs::read(bottle.join(LEDGER_FILE)).unwrap();
        assert_eq!(
            status_of(&install_op_with(&ctx, &args_for("9510705"))),
            "unsettled"
        );
        assert_eq!(std::fs::read(bottle.join(LEDGER_FILE)).unwrap(), before);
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

    #[test]
    fn the_bounds_refuse_an_over_long_id_and_a_bad_bin_dir() {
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
        assert!(mk(json!({ "wineserverBinDir": "/opt/cx/bin" })).within_bounds());
        for bad in [
            "relative/bin".to_string(),
            "".to_string(),
            "/opt/cx\0/bin".to_string(),
            format!("/{}", "a".repeat(BIN_DIR_MAX)),
        ] {
            assert!(
                !mk(json!({ "wineserverBinDir": bad })).within_bounds(),
                "{bad:?}"
            );
        }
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
        let start = Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let (ctx, start) = (ctx.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    install_op_with(&ctx, &args_for("9510711"))
                })
            })
            .collect();
        for w in workers {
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
    fn a_cancel_by_app_id_reaches_a_pass_that_is_waiting_for_its_bottle() {
        use gamelib_steaminstall::ops::cancel_tracked_app;
        let home = tempfile::tempdir().unwrap();
        let counts = Counting::new(None);
        let ctx = Arc::new(ctx_over(home.path(), "darwin", counts.clone(), &counts));
        let bottle = bottle_of(home.path(), "9510712");
        seed_ledger(&bottle, Some(settled_at(&["1"])));
        let before = std::fs::read(bottle.join(LEDGER_FILE)).unwrap();
        let lock = bottle_lock("9510712");
        let held = lock.lock().unwrap();
        let worker = {
            let ctx = ctx.clone();
            std::thread::spawn(move || install_op_with(&ctx, &args_for("9510712")))
        };
        // The run registers before it waits for the lock: poll until a cancel finds it.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while cancel_tracked_app("9510712") == 0 {
            assert!(std::time::Instant::now() < deadline, "never registered");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(held);
        let out = worker.join().expect("returned");
        assert_eq!(
            out,
            Ok(json!({ "status": "cancelled", "installed": [], "failed": [] }))
        );
        assert_eq!(counts.opt_in_reads.load(Ordering::SeqCst), 0);
        assert_eq!(std::fs::read(bottle.join(LEDGER_FILE)).unwrap(), before);
    }
}
