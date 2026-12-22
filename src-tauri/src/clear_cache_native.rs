//! The production Rust Clear Cache (98.2-23, ROADMAP 98.2 SC3): `gamelib_app::clear_cache` over the shell's ports.
//!
//! The router's native `clearCache` send (the `app-shell` slice) lands on [`clear_cache_in_process`], which returns at once. The work runs on one plain thread (the store clears drive the runtime
//! themselves) holding a `Shutdown` registrant until it returns. `legendary cleanup` gets a thread and a registrant of
//! its own, and nothing waits for it; the crate ends the run on the shutdown token.
//!
//! The clears are the bodies the `rustInvoke` arms run, called in process over the installed store contexts, so the
//! wiki, GOG and Epic caches are emptied the same way by either route. No log line carries a path or a title.

use super::*;

use gamelib_app::clear_cache::{
    cleanup_failed, clear_cache, ClearCachePorts, Deferred, Line, Text, DIALOG,
};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_gog::ctx::GogCtx;
use gamelib_info::ctx::InfoCtx;
use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_log::{Level, Prefix};
use gamelib_nile::ctx::NileCtx;
use serde_json::{json, Map, Value};
use std::time::Duration;

use crate::in_app_dialog::{self, DialogButton, DialogFrame, RaisePolicy};
use crate::native_router::SendPayload;

/// The registrant one clear holds from before its thread starts until the thread returns.
const REGISTRANT: &str = "app-clear-cache";

/// The registrant held while `legendary cleanup` runs.
const CLEANUP_REGISTRANT: &str = "app-clear-cache-cleanup";

/// The registrant held while the version-change clear waits for a connection and runs.
const WAIT_REGISTRANT: &str = "app-clear-cache-wait";

/// How long the version-change clear waits for a connection. The TypeScript waited for the rest of the session, and the
/// renderer sends that clear only once, at the first launch of a new version, so the bound is one day: longer than an
/// offline stretch of a running launcher, and no wait is left without a limit. A clear that is dropped leaves the caches
/// as they were, and the next online refresh rewrites them. Exit never waits for it (the shutdown token ends the wait).
const ONLINE_WAIT_BOUND: Duration = Duration::from_secs(24 * 60 * 60);

/// What a thread that could not start is reported as.
const NO_THREAD: &str = "could not start a thread";

/// What Clear Cache calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and clears
/// stores of its own under a temporary directory.
pub(crate) trait ClearCacheShell: Send + Sync {
    fn clear_wiki(&self) -> Result<(), String>;
    fn clear_gog(&self, keep_installed: bool) -> Result<(), String>;
    fn clear_epic(&self) -> Result<(), String>;
    fn clear_amazon(&self, keep_installed: bool) -> Result<(), String>;
    /// `legendary cleanup`, run to its end.
    fn legendary_cleanup(&self) -> Result<(), String>;
    /// Runs `work` once the app is online.
    fn wait_online(&self, work: Deferred);
    /// Brings the main window back for a dialog, when GameLib hid it.
    fn raise_window(&self);
}

// ---------------------------------------------------------------------------------------------
// The clears, over a given context
// ---------------------------------------------------------------------------------------------

fn wiki_over(ctx: Option<&InfoCtx>) -> Result<(), String> {
    let ctx = ctx.ok_or("info_wiki_cache_clear:not-ready")?;
    info_dispatch::wiki_cache_clear_with(ctx, &[json!({})]).map(drop)
}

fn gog_over(ctx: Option<&Arc<GogCtx>>, keep_installed: bool) -> Result<(), String> {
    gog_dispatch::rpc_gog_op_over(
        ctx,
        "gog_clear_cache",
        &[json!({ "keepInstalled": keep_installed })],
        launch_dispatch::runner_host,
    )
    .map(drop)
}

fn epic_over(ctx: Option<&Arc<LegendaryCtx>>) -> Result<(), String> {
    legendary_dispatch::rpc_legendary_op_over(
        ctx,
        "legendary_clear_cache",
        &[json!("all")],
        launch_dispatch::runner_host,
    )
    .map(drop)
}

fn amazon_over(ctx: Option<&Arc<NileCtx>>, keep_installed: bool) -> Result<(), String> {
    let ctx = ctx.ok_or("nile_clear_cache:not-ready")?;
    match gamelib_nile::library::stores::clear_cache(ctx, keep_installed) {
        true => Ok(()),
        false => Err("nile_clear_cache:failed".to_string()),
    }
}

/// The shell's own contexts and bodies.
struct ProdShell {
    engine: Arc<EngineCtx>,
}

impl ClearCacheShell for ProdShell {
    fn clear_wiki(&self) -> Result<(), String> {
        wiki_over(info_dispatch::info_ctx().map(|ctx| ctx.as_ref()))
    }

    fn clear_gog(&self, keep_installed: bool) -> Result<(), String> {
        gog_over(gog_dispatch::gog_ctx(), keep_installed)
    }

    fn clear_epic(&self) -> Result<(), String> {
        epic_over(legendary_dispatch::legendary_ctx())
    }

    fn clear_amazon(&self, keep_installed: bool) -> Result<(), String> {
        amazon_over(nile_dispatch::nile_ctx(), keep_installed)
    }

    fn legendary_cleanup(&self) -> Result<(), String> {
        legendary_dispatch::rpc_legendary_op("legendary_cleanup", &[]).map(drop)
    }

    fn wait_online(&self, work: Deferred) {
        match connectivity_native::owner() {
            Some(owner) => {
                owner.run_once_when_online(WAIT_REGISTRANT, ONLINE_WAIT_BOUND, work);
            }
            None => gamelib_log::log(
                Prefix::Backend,
                Level::Warning,
                "Clear Cache: no connectivity monitor, the caches were not cleared",
            ),
        }
    }

    fn raise_window(&self) {
        if let Some(ui) = &self.engine.ui {
            ui.raise_main_window();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// What a clear runs over.
pub(crate) struct ClearCacheEnv {
    /// Every call into the shell.
    pub(crate) shell: Arc<dyn ClearCacheShell>,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// The dialog's catalogue.
    pub(crate) engine: Arc<EngineCtx>,
    /// Where the registrants are held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

fn warn(line: &Line) {
    gamelib_log::log(
        Prefix::Backend,
        Level::Warning,
        &format!("{} {}", line.message, line.error),
    );
}

/// `ClearCachePorts` over one env.
struct ProdPorts {
    env: ClearCacheEnv,
}

impl ProdPorts {
    fn text(&self, text: Text) -> String {
        self.env.engine.i18n.t(text.key, text.default, &Map::new())
    }
}

impl ClearCachePorts for ProdPorts {
    fn clear_wiki(&self) -> Result<(), String> {
        self.env.shell.clear_wiki()
    }

    fn clear_gog(&self, keep_installed: bool) -> Result<(), String> {
        self.env.shell.clear_gog(keep_installed)
    }

    fn clear_epic(&self) -> Result<(), String> {
        self.env.shell.clear_epic()
    }

    fn clear_amazon(&self, keep_installed: bool) -> Result<(), String> {
        self.env.shell.clear_amazon(keep_installed)
    }

    fn start_cleanup(&self) {
        let shell = Arc::clone(&self.env.shell);
        let registrant = self.env.shutdown.register(CLEANUP_REGISTRANT);
        let spawned = thread::Builder::new()
            .name("clear-cache-cleanup".to_string())
            .spawn(move || {
                let _held = registrant;
                if let Err(error) = shell.legendary_cleanup() {
                    warn(&cleanup_failed(error));
                }
            });
        if spawned.is_err() {
            warn(&cleanup_failed(NO_THREAD.to_string()));
        }
    }

    fn wait_online(&self, work: Deferred) {
        self.env.shell.wait_online(work);
    }

    fn push(&self, channel: &'static str) {
        self.env.emitter.emit(channel, Vec::new());
    }

    fn show_dialog(&self) {
        let button = DialogButton {
            text: self.text(DIALOG.button),
            action: None,
        };
        let frame = DialogFrame::new(
            &self.text(DIALOG.title),
            &self.text(DIALOG.message),
            DIALOG.kind,
        )
        .with_buttons(vec![button]);
        in_app_dialog::show(
            self.env.emitter.as_ref(),
            &frame,
            RaisePolicy::IfHiddenByGameLib,
            &|| self.env.shell.raise_window(),
        );
    }

    fn log(&self, line: &Line) {
        warn(line);
    }
}

/// Starts one clear over `env` on its own thread, holding a registrant until it returns, and answers that thread's
/// handle. `None` once exit has begun, or when the thread could not start: nothing is cleared then.
pub(crate) fn clear_cache_with(
    env: ClearCacheEnv,
    show_dialog: bool,
    from_version_change: bool,
) -> Option<thread::JoinHandle<()>> {
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return None;
    }
    let spawned = thread::Builder::new()
        .name("clear-cache".to_string())
        .spawn(move || {
            let _held = registrant;
            let ports = Arc::new(ProdPorts { env });
            clear_cache(&ports, show_dialog, from_version_change);
        });
    if spawned.is_err() {
        gamelib_log::log(
            Prefix::Backend,
            Level::Warning,
            "Clear Cache: could not start a thread",
        );
    }
    spawned.ok()
}

/// The native `clearCache` send's arguments: `[showDialog?, fromVersionChange?]`, each a boolean, `null` or absent.
pub(crate) fn parse_clear_cache(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.len() > 2 {
        return Err("too_big");
    }
    let flag = |index: usize| match args.get(index) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err("invalid_type"),
    };
    Ok(SendPayload::ClearCache {
        show_dialog: flag(0)?,
        from_version_change: flag(1)?,
    })
}

/// [`clear_cache_with`] over the running app: the native `clearCache` send. Returns at once.
pub(crate) fn clear_cache_in_process(show_dialog: bool, from_version_change: bool) {
    let Some(engine) = engine_dispatch::engine_ctx().cloned() else {
        gamelib_log::log(
            Prefix::Backend,
            Level::Warning,
            "Clear Cache: the engine is not ready, nothing was cleared",
        );
        return;
    };
    let env = ClearCacheEnv {
        shell: Arc::new(ProdShell {
            engine: Arc::clone(&engine),
        }),
        emitter: Arc::clone(&engine.emitter),
        engine,
        shutdown: gamelib_core::shutdown::global().clone(),
    };
    drop(clear_cache_with(env, show_dialog, from_version_change));
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    use gamelib_nile::library::stores::{self, NileCache, LIBRARY_KEY};
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;

    /// Everything a clear did, in order.
    #[derive(Default)]
    struct Events(Mutex<Vec<Value>>);

    impl Events {
        fn push(&self, event: Value) {
            self.0.lock().unwrap().push(event);
        }

        fn all(&self) -> Vec<Value> {
            self.0.lock().unwrap().clone()
        }
    }

    impl FrontendEmitter for Events {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.push(json!({ "emit": channel, "args": args }));
        }
    }

    /// The real clears over contexts under one temporary directory; the cleanup, the wait and the raise only recorded,
    /// so no runner and no window is reached.
    struct TempShell {
        gog: Arc<GogCtx>,
        legendary: Arc<LegendaryCtx>,
        nile: Arc<NileCtx>,
        events: Arc<Events>,
        waiting: Mutex<Option<Deferred>>,
    }

    impl TempShell {
        fn note(&self, step: &str, result: Result<(), String>) -> Result<(), String> {
            self.events
                .push(json!({ "clear": step, "result": result.clone().err() }));
            result
        }
    }

    impl ClearCacheShell for TempShell {
        fn clear_wiki(&self) -> Result<(), String> {
            self.note("wiki", wiki_over(Some(&self.nile.launch.info)))
        }

        fn clear_gog(&self, keep_installed: bool) -> Result<(), String> {
            self.note("gog", gog_over(Some(&self.gog), keep_installed))
        }

        fn clear_epic(&self) -> Result<(), String> {
            self.note("epic", epic_over(Some(&self.legendary)))
        }

        fn clear_amazon(&self, keep_installed: bool) -> Result<(), String> {
            self.note("amazon", amazon_over(Some(&self.nile), keep_installed))
        }

        fn legendary_cleanup(&self) -> Result<(), String> {
            self.events.push(json!("cleanup"));
            Ok(())
        }

        fn wait_online(&self, work: Deferred) {
            *self.waiting.lock().unwrap() = Some(work);
        }

        fn raise_window(&self) {}
    }

    struct Rig {
        _home: FakeHome,
        shell: Arc<TempShell>,
        events: Arc<Events>,
        shutdown: Shutdown,
    }

    fn rig() -> Rig {
        let home = FakeHome::new("clear-cache-native-");
        let events = Arc::new(Events::default());
        let nile = nile_dispatch::tests::bare_ctx(&home);
        // Both Amazon stores hold something, with one installed entry: a user's clear keeps none.
        stores::write_library(
            &nile,
            vec![Json::from(
                json!({ "app_name": "one", "is_installed": true }),
            )],
        )
        .unwrap();
        stores::cache(&nile, NileCache::InstallInfo)
            .unwrap()
            .set("one", Json::from(json!({ "size": 1 })))
            .unwrap();
        let shell = Arc::new(TempShell {
            gog: gog_dispatch::tests::bare_ctx(&home),
            legendary: legendary_dispatch::tests::bare_ctx(&home),
            nile,
            events: Arc::clone(&events),
            waiting: Mutex::new(None),
        });
        Rig {
            _home: home,
            shell,
            events,
            shutdown: Shutdown::new(),
        }
    }

    impl Rig {
        fn env(&self) -> ClearCacheEnv {
            ClearCacheEnv {
                shell: self.shell.clone(),
                emitter: self.events.clone(),
                engine: Arc::clone(&self.shell.nile.launch.engine),
                shutdown: self.shutdown.clone(),
            }
        }

        /// One clear, waited for, with the cleanup thread it started.
        fn run(&self, show_dialog: bool, from_version_change: bool) {
            clear_cache_with(self.env(), show_dialog, from_version_change)
                .expect("a clear started")
                .join()
                .unwrap();
        }

        /// Waits for every registrant (the cleanup thread's is the one that can still be held).
        fn drained(&self) -> Vec<&'static str> {
            self.shutdown.drain(Duration::from_secs(5))
        }

        fn amazon_is_empty(&self) -> bool {
            stores::stored_library(&self.shell.nile).is_empty()
                && stores::cache(&self.shell.nile, NileCache::Library)
                    .unwrap()
                    .get_opt(LIBRARY_KEY)
                    .is_none()
                && stores::cache(&self.shell.nile, NileCache::InstallInfo)
                    .unwrap()
                    .get_opt("one")
                    .is_none()
        }
    }

    fn cleared(step: &str) -> Value {
        json!({ "clear": step, "result": null })
    }

    fn position(events: &[Value], wanted: &Value) -> usize {
        events
            .iter()
            .position(|event| event == wanted)
            .unwrap_or_else(|| panic!("{wanted} did not happen: {events:?}"))
    }

    fn refresh_push() -> Value {
        json!({ "emit": "refreshLibrary", "args": [] })
    }

    #[test]
    fn clear_cache_native_clears_in_rust_then_pushes_and_shows_the_dialog() {
        let rig = rig();
        assert!(!rig.amazon_is_empty(), "the fixture holds something");

        rig.run(true, false);
        assert!(rig.drained().is_empty());

        assert!(rig.amazon_is_empty());
        let events = rig.events.all();
        let push = position(&events, &refresh_push());
        for step in ["wiki", "gog", "epic", "amazon"] {
            assert!(position(&events, &cleared(step)) < push, "{step}");
        }
        let dialog = json!({ "emit": "showDialog", "args": [
            "Cache Cleared", "GameLib Cache Was Cleared!", "MESSAGE", [{ "text": "OK" }]
        ] });
        assert!(position(&events, &dialog) < push);
        assert!(events.contains(&json!("cleanup")));
    }

    #[test]
    fn clear_cache_native_the_send_decodes_two_optional_flags() {
        let decoded = |show_dialog, from_version_change| {
            Ok(SendPayload::ClearCache {
                show_dialog,
                from_version_change,
            })
        };
        assert_eq!(parse_clear_cache(&[]), decoded(false, false));
        assert_eq!(parse_clear_cache(&[json!(true)]), decoded(true, false));
        assert_eq!(
            parse_clear_cache(&[json!(false), json!(true)]),
            decoded(false, true)
        );
        assert_eq!(
            parse_clear_cache(&[Value::Null, Value::Null]),
            decoded(false, false)
        );
        for args in [
            vec![json!(1)],
            vec![json!("true")],
            vec![json!(true), json!("true")],
            vec![json!(true), json!(false), json!(true)],
        ] {
            assert!(parse_clear_cache(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn clear_cache_native_a_version_change_clear_waits_and_shows_no_dialog() {
        let rig = rig();
        rig.run(false, true);
        assert_eq!(rig.events.all(), Vec::<Value>::new());
        assert!(!rig.amazon_is_empty());

        let work = rig.shell.waiting.lock().unwrap().take().expect("a wait");
        work();
        assert!(rig.drained().is_empty());

        assert!(rig.amazon_is_empty());
        let events = rig.events.all();
        assert!(position(&events, &cleared("amazon")) < position(&events, &refresh_push()));
        assert!(events.iter().all(|event| event["emit"] != "showDialog"));
    }

    #[test]
    fn clear_cache_native_nothing_starts_once_exit_has_begun() {
        let rig = rig();
        rig.shutdown.token().cancel();
        assert!(clear_cache_with(rig.env(), true, false).is_none());
        assert_eq!(rig.events.all(), Vec::<Value>::new());
        assert!(!rig.amazon_is_empty());
        assert!(rig.drained().is_empty(), "no registrant is left held");
    }
}
