//! What the store routers did after a finished install or update, for the Rust download manager (Phase 93, STO-04, D-12): the
//! shortcuts add, through the shortcut dispatcher the sideload ports already call, and the arch check of a native Mac GOG build,
//! through the GOG boot sweep's probe and step.
//!
//! [`after_done`] is called once a run's outcome is decided and returns at once: the steps run on the shell runtime under a
//! `Shutdown` registrant (D-15), end when the exit begins, and a failure is a log line with the router's words. Nothing here
//! reaches the sidecar through a frame or an op of its own (D-16): a 32-bit verdict goes to the Windows-reinstall offer through
//! the GOG sweep's existing hand-off.
//!
//! The game's title, art, install path and executable are read from the runner's stored library entry and the settings from the
//! stored global config, never from the queue element (T-93-30).

use std::path::Path;
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::ports::BoxFuture;
use gamelib_engine::config::{self as engine_config, SettingsFacts};
use gamelib_engine::jsutil::js_truthy;
use gamelib_gog::boot::{mac_arch, MacArchVerdict};
use gamelib_gog::ctx::Platform;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::Store;
use crate::sideload_dispatch::{self, PortCall};
use crate::{gog_dispatch, launch_dispatch, legendary_dispatch, nile_dispatch, shortcuts_dispatch};

/// The shutdown registrant held while a finished run's steps run.
const POST_RUN_REGISTRANT: &str = "downloads-post-run";

/// What kind of run finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Install,
    Update,
}

/// The run whose steps are to be done, taken from its queue element before the run starts.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Finished {
    pub(super) store: Store,
    pub(super) kind: Kind,
    pub(super) app: String,
    /// The folder an install was asked to go under; empty for an update.
    pub(super) path: String,
    /// The platform an install was asked for, lower case; empty for an update.
    pub(super) platform: String,
}

impl Finished {
    pub(super) fn of(store: Store, kind: Kind, app: String, element: &Json) -> Finished {
        let params = super::params_of(element);
        let text = |key: &str| {
            let value = params.get(key).and_then(Value::as_str);
            value.unwrap_or_default().to_owned()
        };
        Finished {
            store,
            kind,
            app,
            path: text("path"),
            platform: text("platformToInstall").to_lowercase(),
        }
    }

    /// Whether the store's router had anything to do after a `done` of this kind.
    fn has_steps(&self) -> bool {
        // GOG and Epic after an install, Amazon after an install or an update.
        self.kind == Kind::Install || self.store == Store::Nile
    }
}

/// What the steps ask of the shell. Production is [`ShellPostRunPorts`]; a test records.
pub(crate) trait PostRunPorts: Send + Sync + 'static {
    fn platform(&self) -> Platform;

    /// The game's entry in `store`'s library, `{}` when the library holds none.
    fn entry(&self, store: Store, app: &str) -> Value;

    /// The stored global settings, as the shortcut ops read them.
    fn settings(&self) -> Value;

    /// The GOG install's primary play task, or why there is none.
    fn gog_executable(&self, app: &str) -> Result<String, String>;

    /// The GOG product API's `images.icon`, `None` for none or any failure.
    fn gog_product_icon(&self, app: String) -> BoxFuture<Option<String>>;

    /// Probes, records and applies the arch verdict of the native GOG build at `install_path`; `None` when there is none.
    fn check_mac_arch(
        &self,
        app: String,
        install_path: String,
    ) -> BoxFuture<Option<MacArchVerdict>>;

    /// Offers the Windows version of a GOG title whose native build is 32-bit.
    fn offer_windows_reinstall(&self, app: &str);

    /// The `shortcuts_add` dispatcher. It refuses a tokio thread, so it is called through `call_on_thread`.
    fn shortcuts_add(&self) -> PortCall;

    /// A warning in the general log.
    fn warn(&self, prefix: Prefix, line: &str);
}

fn runner_of(store: Store) -> &'static str {
    match store {
        Store::Gog => "gog",
        Store::Legendary => "legendary",
        Store::Nile => "nile",
    }
}

fn prefix_of(store: Store) -> Prefix {
    match store {
        Store::Gog => Prefix::Gog,
        Store::Legendary => Prefix::Legendary,
        Store::Nile => Prefix::Nile,
    }
}

/// Starts the steps of a run that answered `done` and returns at once. The registrant is taken before the spawn, so an exit
/// that begins now already waits for them.
pub(super) fn after_done(ports: &Arc<dyn PostRunPorts>, shutdown: &Shutdown, done: Finished) {
    if !done.has_steps() {
        return;
    }
    start(shutdown, steps(Arc::clone(ports), shutdown.clone(), done));
}

/// The shortcuts add of a finished import (98.2-12): the store router's `addShortcuts`, started and returned at once, under
/// the same registrant and with the same end at exit. An import has no third-party launcher skip: the router had none.
pub(super) fn after_import(
    ports: &Arc<dyn PostRunPorts>,
    shutdown: &Shutdown,
    store: Store,
    app: String,
) {
    let ports = Arc::clone(ports);
    let held = shutdown.clone();
    start(shutdown, async move {
        let entry = ports.entry(store, &app);
        add_entry_shortcuts(&*ports, &held, store, &app, &entry).await;
    });
}

/// Runs `work` on the shell runtime under the registrant, ending it when the exit begins.
fn start(shutdown: &Shutdown, work: impl std::future::Future<Output = ()> + Send + 'static) {
    let registrant = shutdown.register(POST_RUN_REGISTRANT);
    let exit = shutdown.token();
    drop(tauri::async_runtime::spawn(async move {
        let _held = registrant;
        tokio::select! {
            biased;
            _ = exit.cancelled() => {}
            _ = work => {}
        }
    }));
}

async fn steps(ports: Arc<dyn PostRunPorts>, shutdown: Shutdown, done: Finished) {
    tokio::join!(
        add_shortcuts(&*ports, &shutdown, &done),
        check_mac_arch(&*ports, &done)
    );
}

/// `checkMacArch`: a native Mac build a GOG install put on a Mac. It is at the installed entry's path, else in the game's folder
/// under the path the install was asked for.
async fn check_mac_arch(ports: &dyn PostRunPorts, done: &Finished) {
    let native = done.store == Store::Gog
        && done.kind == Kind::Install
        && matches!(done.platform.as_str(), "mac" | "osx");
    if !native || ports.platform() != Platform::Mac {
        return;
    }
    let entry = ports.entry(Store::Gog, &done.app);
    let install_path = match entry["install"]["install_path"].as_str() {
        Some(path) => path.to_owned(),
        None => Path::new(&done.path)
            .join(entry["folder_name"].as_str().unwrap_or_default())
            .to_string_lossy()
            .into_owned(),
    };
    let verdict = ports.check_mac_arch(done.app.clone(), install_path).await;
    if verdict == Some(MacArchVerdict::Bits32) {
        ports.offer_windows_reinstall(&done.app);
    }
}

async fn add_shortcuts(ports: &dyn PostRunPorts, shutdown: &Shutdown, done: &Finished) {
    let entry = ports.entry(done.store, &done.app);
    // A third-party launcher title (EA App, Ubisoft Connect) is recorded by the install and has no shortcut.
    if done.store == Store::Legendary && entry.get("thirdPartyManagedApp").is_some_and(js_truthy) {
        return;
    }
    add_entry_shortcuts(ports, shutdown, done.store, &done.app, &entry).await;
}

/// The add itself, for the game `entry` of `store`.
async fn add_entry_shortcuts(
    ports: &dyn PostRunPorts,
    shutdown: &Shutdown,
    store: Store,
    app: &str,
    entry: &Value,
) {
    let settings = ports.settings();
    let game = game_input(ports, store, app, entry, &settings).await;
    // `notify: false`: a store's own add shows nothing, and a partial failure is an error.
    let arg = json!({ "game": game, "settings": settings, "notify": false });
    let answer =
        sideload_dispatch::call_on_thread(shutdown, &ports.shortcuts_add(), vec![arg]).await;
    if !matches!(answer, Ok(Ok(_))) {
        // The router's words. The dispatcher's own text is left out: it can name a file.
        ports.warn(
            prefix_of(store),
            &format!("Could not add shortcuts for {app}"),
        );
    }
}

/// `shortcutInputs(..., 'add')`'s game: the stored entry's fields, and for GOG the store executable on Windows and the product
/// API's icon when the add draws an icon and the install ships none.
async fn game_input(
    ports: &dyn PostRunPorts,
    store: Store,
    app: &str,
    entry: &Value,
    settings: &Value,
) -> Value {
    let mut game = sideload_dispatch::shortcut_game(runner_of(store), app, entry);
    if store != Store::Gog {
        return game;
    }
    let windows = ports.platform() == Platform::Windows;
    if windows {
        match ports.gog_executable(app) {
            Ok(executable) => game["gogExecutable"] = Value::String(executable),
            Err(error) => ports.warn(
                Prefix::Backend,
                &format!("Could not read the GOG executable for {app}: {error}"),
            ),
        }
    }
    let draws_icon =
        !windows || (settings["addSteamShortcuts"] == true && game["canAddSteamShortcut"] == true);
    let ships_icon = game["installPath"].as_str().is_some_and(|path| {
        !path.is_empty() && gamelib_shortcuts::icons::gog_local_icon(Path::new(path), app).is_some()
    });
    if draws_icon && !ships_icon {
        if let Some(icon) = ports.gog_product_icon(app.to_owned()).await {
            game["gogProductIcon"] = Value::String(icon);
        }
    }
    game
}

/// [`PostRunPorts`] over the process's installed contexts. A context that is not installed answers nothing: the entry is `{}`,
/// which the shortcut op refuses.
pub(super) struct ShellPostRunPorts;

impl PostRunPorts for ShellPostRunPorts {
    fn platform(&self) -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    fn entry(&self, store: Store, app: &str) -> Value {
        let found = match store {
            Store::Gog => gog_dispatch::gog_ctx()
                .and_then(|ctx| gamelib_gog::library::overlay::game_info(ctx, app)),
            Store::Legendary => legendary_dispatch::legendary_ctx().and_then(|ctx| {
                gamelib_legendary::library::game_info(ctx, app, false)
                    .ok()
                    .flatten()
            }),
            Store::Nile => nile_dispatch::nile_ctx()
                .and_then(|ctx| gamelib_nile::library::load::get_game_info(ctx, app, false)),
        };
        found.map_or_else(|| json!({}), |entry| entry.to_value())
    }

    fn settings(&self) -> Value {
        let Some(launch) = launch_dispatch::launch_ctx() else {
            return sideload_dispatch::shortcut_settings(&serde_json::Map::new());
        };
        let facts = SettingsFacts {
            // The factory default of `defaultSteamPath`, as the sideload ports read it.
            steam_root_default: Some(gamelib_steamfiles::discover::discover_default().path),
            ..legendary_dispatch::settings_facts(&|key| std::env::var(key).ok())
        };
        sideload_dispatch::shortcut_settings(&engine_config::global_settings_merged(
            &launch.engine,
            &facts,
        ))
    }

    fn gog_executable(&self, app: &str) -> Result<String, String> {
        let ctx = gog_dispatch::gog_ctx().ok_or_else(|| "GOG is not ready".to_owned())?;
        gamelib_gog::library::reads::executable(ctx, app)
    }

    fn gog_product_icon(&self, app: String) -> BoxFuture<Option<String>> {
        Box::pin(async move {
            let ctx = gog_dispatch::gog_ctx()?;
            let response = gamelib_gog::library::reads::product_api(ctx, &app, &[], None).await?;
            let icon = response.data.get("images")?.get("icon")?.as_str()?;
            Some(icon.to_owned())
        })
    }

    fn check_mac_arch(
        &self,
        app: String,
        install_path: String,
    ) -> BoxFuture<Option<MacArchVerdict>> {
        Box::pin(async move {
            let ctx = gog_dispatch::gog_ctx()?;
            let probe = gog_dispatch::production_probe(ctx.platform)?;
            mac_arch::check_installed(ctx, &*probe, &app, &install_path).await
        })
    }

    fn offer_windows_reinstall(&self, app: &str) {
        gog_dispatch::offer_windows_reinstall(app);
    }

    fn shortcuts_add(&self) -> PortCall {
        Arc::new(shortcuts_dispatch::rpc_shortcuts_add)
    }

    fn warn(&self, prefix: Prefix, line: &str) {
        if let Some(launch) = launch_dispatch::launch_ctx() {
            launch.log_sink.general(prefix, Level::Warning, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Scripted;
    use super::super::ShellRunner;
    use super::*;
    use gamelib_downloads::element::DmStatus;
    use gamelib_downloads::ports::{CancellationToken, RunOutcome, Runner};
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;
    use std::sync::{mpsc, Mutex};
    use std::time::{Duration, Instant};

    /// Recording ports. The shortcuts call records its argument, waits for the gate when there is one and answers `add`.
    struct Recorder {
        platform: Platform,
        entry: Value,
        settings: Value,
        executable: Result<String, String>,
        icon: Option<String>,
        add: Result<Value, String>,
        gate: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
        asked: Mutex<Vec<(Store, String)>>,
        icon_asks: Mutex<Vec<String>>,
        adds: Arc<Mutex<Vec<Vec<Value>>>>,
        warnings: Mutex<Vec<(Prefix, String)>>,
        verdict: Option<MacArchVerdict>,
        checks: Mutex<Vec<(String, String)>>,
        offers: Mutex<Vec<String>>,
    }

    impl Recorder {
        fn of(platform: Platform, entry: Value) -> Recorder {
            Recorder {
                platform,
                entry,
                settings: settings(false),
                executable: Ok("bin/game.exe".to_owned()),
                icon: Some("//images.gog.example/a_icon.png".to_owned()),
                add: Ok(Value::Null),
                gate: Arc::default(),
                asked: Mutex::default(),
                icon_asks: Mutex::default(),
                adds: Arc::default(),
                warnings: Mutex::default(),
                verdict: None,
                checks: Mutex::default(),
                offers: Mutex::default(),
            }
        }

        fn warned(&self) -> Vec<(Prefix, String)> {
            self.warnings.lock().unwrap().clone()
        }
    }

    impl PostRunPorts for Recorder {
        fn platform(&self) -> Platform {
            self.platform
        }

        fn entry(&self, store: Store, app: &str) -> Value {
            self.asked.lock().unwrap().push((store, app.to_owned()));
            self.entry.clone()
        }

        fn settings(&self) -> Value {
            self.settings.clone()
        }

        fn gog_executable(&self, _app: &str) -> Result<String, String> {
            self.executable.clone()
        }

        fn gog_product_icon(&self, app: String) -> BoxFuture<Option<String>> {
            self.icon_asks.lock().unwrap().push(app);
            Box::pin(std::future::ready(self.icon.clone()))
        }

        fn check_mac_arch(
            &self,
            app: String,
            install_path: String,
        ) -> BoxFuture<Option<MacArchVerdict>> {
            self.checks.lock().unwrap().push((app, install_path));
            Box::pin(std::future::ready(self.verdict))
        }

        fn offer_windows_reinstall(&self, app: &str) {
            self.offers.lock().unwrap().push(app.to_owned());
        }

        fn shortcuts_add(&self) -> PortCall {
            let (adds, gate, answer) = (
                Arc::clone(&self.adds),
                Arc::clone(&self.gate),
                self.add.clone(),
            );
            Arc::new(move |args: &[Value]| {
                let held = gate.lock().unwrap().take();
                if let Some(held) = held {
                    held.recv_timeout(Duration::from_secs(10))
                        .expect("the gate was opened");
                }
                adds.lock().unwrap().push(args.to_vec());
                answer.clone()
            })
        }

        fn warn(&self, prefix: Prefix, line: &str) {
            self.warnings
                .lock()
                .unwrap()
                .push((prefix, line.to_owned()));
        }
    }

    fn settings(steam: bool) -> Value {
        json!({
            "addDesktopShortcuts": true,
            "addStartMenuShortcuts": false,
            "addSteamShortcuts": steam,
        })
    }

    fn gog_entry(install_path: &str) -> Value {
        json!({
            "app_name": "77",
            "runner": "gog",
            "title": "Oracle",
            "art_square": "https://art/square.jpg",
            "art_cover": "https://art/cover.jpg",
            "art_logo": "https://art/logo.png",
            "install": { "install_path": install_path, "executable": "start.sh", "is_dlc": false },
        })
    }

    fn input_of(ports: &Recorder, store: Store) -> Value {
        tauri::async_runtime::block_on(game_input(
            ports,
            store,
            "77",
            &ports.entry.clone(),
            &ports.settings.clone(),
        ))
    }

    #[test]
    fn gog_shortcut_input_is_the_stored_entry_with_the_product_icon() {
        let ports = Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle"));
        assert_eq!(
            input_of(&ports, Store::Gog),
            json!({
                "appName": "77",
                "runner": "gog",
                "title": "Oracle",
                "isDlc": false,
                "artSquare": "https://art/square.jpg",
                "artCover": "https://art/cover.jpg",
                "artLogo": "https://art/logo.png",
                "installPath": "/nowhere/oracle",
                "executable": "start.sh",
                "canAddSteamShortcut": true,
                "gogProductIcon": "//images.gog.example/a_icon.png",
            })
        );
    }

    #[test]
    fn gog_shortcut_input_of_a_missing_entry_has_an_empty_title_and_no_steam() {
        let mut ports = Recorder::of(Platform::Linux, json!({}));
        ports.icon = None;
        assert_eq!(
            input_of(&ports, Store::Gog),
            json!({
                "appName": "77",
                "runner": "gog",
                "title": "",
                "isDlc": false,
                "canAddSteamShortcut": false,
            })
        );
    }

    #[test]
    fn gog_shortcut_input_asks_no_api_for_an_install_that_ships_an_icon() {
        for icon in ["goggame-77.ico", "support/icon.png"] {
            let home = FakeHome::new("downloads-post-run-icon-");
            let file = home.root().join(icon);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, b"icon").unwrap();
            let ports = Recorder::of(Platform::Mac, gog_entry(&home.root().to_string_lossy()));
            let game = input_of(&ports, Store::Gog);
            assert!(game.get("gogProductIcon").is_none(), "{icon}");
            assert!(ports.icon_asks.lock().unwrap().is_empty(), "{icon}");
        }
    }

    #[test]
    fn gog_shortcut_input_on_windows_has_the_executable_and_an_icon_only_for_steam() {
        let mut ports = Recorder::of(Platform::Windows, gog_entry("/nowhere/oracle"));
        let game = input_of(&ports, Store::Gog);
        assert_eq!(game["gogExecutable"], "bin/game.exe");
        assert!(game.get("gogProductIcon").is_none());
        assert!(ports.icon_asks.lock().unwrap().is_empty());

        ports.settings = settings(true);
        let game = input_of(&ports, Store::Gog);
        assert_eq!(game["gogProductIcon"], "//images.gog.example/a_icon.png");
    }

    #[test]
    fn gog_shortcut_input_leaves_out_an_executable_it_cannot_read_and_says_so() {
        let mut ports = Recorder::of(Platform::Windows, gog_entry("/nowhere/oracle"));
        ports.executable = Err("No game metadata, cannot get executable".to_owned());
        let game = input_of(&ports, Store::Gog);
        assert!(game.get("gogExecutable").is_none());
        assert_eq!(
            ports.warned(),
            vec![(
                Prefix::Backend,
                "Could not read the GOG executable for 77: No game metadata, cannot get executable"
                    .to_owned()
            )]
        );
    }

    fn element(runner: &str, kind: &str) -> Json {
        Json::from(json!({
            "type": kind,
            "params": {
                "appName": "77",
                "runner": runner,
                "path": "/games",
                "platformToInstall": "Windows",
                "gameInfo": { "app_name": "77", "title": "From the element", "runner": runner },
            }
        }))
    }

    /// Runs one element through a [`ShellRunner`] whose store op answers `answer`. Answers the outcome and the runner's
    /// shutdown, on which the post-run registrant is held until the steps have ended.
    fn run(
        ports: &Arc<Recorder>,
        runner: &str,
        kind: &str,
        answer: Value,
    ) -> (RunOutcome, Shutdown) {
        let scripted = Arc::new(Scripted::default());
        *scripted.answer.lock().unwrap() = Some(Ok(answer));
        let shutdown = Shutdown::new();
        let shell = ShellRunner::over(Arc::new(scripted), shutdown.clone())
            .with_post_run(Arc::clone(ports) as Arc<dyn PostRunPorts>);
        let element = element(runner, kind);
        let run = match kind {
            "install" => shell.install(element, CancellationToken::new()),
            _ => shell.update(element, CancellationToken::new()),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        (runtime.block_on(run), shutdown)
    }

    /// Waits for `ready`. (`Shutdown::drain` cancels the token, so it cannot be polled while the steps run.)
    fn wait_until(what: &str, ready: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_done_gog_install_answers_first_and_then_adds_the_shortcuts() {
        let ports = Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle"));
        let (open, held) = mpsc::channel();
        *ports.gate.lock().unwrap() = Some(held);
        let ports = Arc::new(ports);

        let (outcome, shutdown) = run(&ports, "gog", "install", json!({ "status": "done" }));
        // The add is held at its gate, and the run has already answered.
        assert_eq!(outcome, RunOutcome::of(DmStatus::Done));
        assert!(ports.adds.lock().unwrap().is_empty());

        wait_until("the add was never called", || {
            ports.gate.lock().unwrap().is_none()
        });
        // The add is running and the steps hold their registrant. (`drain` begins the exit; the add's own thread runs on.)
        assert!(shutdown
            .drain(Duration::ZERO)
            .contains(&POST_RUN_REGISTRANT));
        open.send(()).unwrap();
        wait_until("the add never answered", || {
            !ports.adds.lock().unwrap().is_empty()
        });
        let adds = ports.adds.lock().unwrap().clone();
        assert_eq!(adds.len(), 1);
        assert_eq!(adds[0].len(), 1);
        let arg = &adds[0][0];
        assert_eq!(arg["notify"], false);
        assert_eq!(arg["settings"], settings(false));
        assert_eq!(arg["game"]["runner"], "gog");
        assert_eq!(arg["game"]["title"], "Oracle", "not the element's title");
        assert_eq!(
            *ports.asked.lock().unwrap(),
            vec![(Store::Gog, "77".to_owned())]
        );
        assert!(ports.warned().is_empty());
    }

    #[test]
    fn a_gog_install_that_did_not_finish_and_any_gog_update_add_nothing() {
        for (kind, answer) in [
            (
                "install",
                json!({ "status": "error", "error": "disk full" }),
            ),
            ("install", json!({ "status": "abort" })),
            ("update", json!({ "status": "done" })),
            ("update", json!({ "status": "error" })),
            ("update", json!({ "status": "abort" })),
        ] {
            let ports = Arc::new(Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle")));
            let (_, _shutdown) = run(&ports, "gog", kind, answer.clone());
            // Steps that had been started would have read the entry long before this.
            std::thread::sleep(Duration::from_millis(100));
            assert!(ports.adds.lock().unwrap().is_empty(), "{kind} {answer}");
            assert!(ports.asked.lock().unwrap().is_empty(), "{kind} {answer}");
        }
    }

    #[test]
    fn a_failed_add_is_logged_and_the_run_is_still_done() {
        let mut ports = Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle"));
        ports.add = Err("shortcuts_add:failed".to_owned());
        let ports = Arc::new(ports);
        let (outcome, _shutdown) = run(&ports, "gog", "install", json!({ "status": "done" }));
        assert_eq!(outcome, RunOutcome::of(DmStatus::Done));
        wait_until("the failure was never logged", || {
            !ports.warned().is_empty()
        });
        assert_eq!(
            ports.warned(),
            vec![(Prefix::Gog, "Could not add shortcuts for 77".to_owned())]
        );
    }

    #[test]
    fn a_done_run_nobody_could_confirm_still_gets_its_steps() {
        let ports = Arc::new(Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle")));
        let answer = json!({ "status": "done", "unconfirmed": true });
        let (outcome, _shutdown) = run(&ports, "gog", "install", answer);
        assert_eq!(outcome.status, DmStatus::Done);
        wait_until("the add was never called", || {
            !ports.adds.lock().unwrap().is_empty()
        });
    }

    fn mac_check(ports: &Recorder, store: Store, kind: Kind, platform: &str) {
        let done = Finished {
            store,
            kind,
            app: "77".to_owned(),
            path: "/games".to_owned(),
            platform: platform.to_owned(),
        };
        tauri::async_runtime::block_on(check_mac_arch(ports, &done));
    }

    #[test]
    fn a_native_mac_gog_install_is_checked_at_the_installed_path() {
        for platform in ["osx", "mac"] {
            let ports = Recorder::of(Platform::Mac, gog_entry("/elsewhere/oracle"));
            mac_check(&ports, Store::Gog, Kind::Install, platform);
            assert_eq!(
                *ports.checks.lock().unwrap(),
                vec![("77".to_owned(), "/elsewhere/oracle".to_owned())]
            );
        }
    }

    #[test]
    fn a_native_mac_gog_install_with_no_installed_record_is_checked_in_its_folder() {
        let ports = Recorder::of(Platform::Mac, json!({ "folder_name": "Oracle" }));
        mac_check(&ports, Store::Gog, Kind::Install, "osx");
        let folder = Path::new("/games").join("Oracle");
        assert_eq!(
            *ports.checks.lock().unwrap(),
            vec![("77".to_owned(), folder.to_string_lossy().into_owned())]
        );
    }

    #[test]
    fn a_windows_build_a_host_that_is_not_a_mac_and_an_update_are_not_checked() {
        for (host, store, kind, platform) in [
            (Platform::Mac, Store::Gog, Kind::Install, "windows"),
            (Platform::Linux, Store::Gog, Kind::Install, "osx"),
            (Platform::Windows, Store::Gog, Kind::Install, "osx"),
            (Platform::Mac, Store::Gog, Kind::Update, "osx"),
            (Platform::Mac, Store::Legendary, Kind::Install, "mac"),
            (Platform::Mac, Store::Nile, Kind::Install, "osx"),
        ] {
            let ports = Recorder::of(host, gog_entry("/elsewhere/oracle"));
            mac_check(&ports, store, kind, platform);
            assert!(ports.checks.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn only_a_32_bit_verdict_offers_the_windows_version() {
        for (verdict, offered) in [
            (Some(MacArchVerdict::Bits32), vec!["77".to_owned()]),
            (Some(MacArchVerdict::Bits64), Vec::new()),
            (None, Vec::new()),
        ] {
            let mut ports = Recorder::of(Platform::Mac, gog_entry("/elsewhere/oracle"));
            ports.verdict = verdict;
            mac_check(&ports, Store::Gog, Kind::Install, "osx");
            assert_eq!(*ports.offers.lock().unwrap(), offered);
        }
    }

    #[test]
    fn a_done_mac_gog_install_through_the_runner_reaches_the_check() {
        let ports = Arc::new(Recorder::of(Platform::Mac, gog_entry("/elsewhere/oracle")));
        let scripted = Arc::new(Scripted::default());
        *scripted.answer.lock().unwrap() = Some(Ok(json!({ "status": "done" })));
        let shell = ShellRunner::over(Arc::new(scripted), Shutdown::new())
            .with_post_run(Arc::clone(&ports) as Arc<dyn PostRunPorts>);
        let element = Json::from(json!({ "type": "install", "params": {
            "appName": "77", "runner": "gog", "path": "/games", "platformToInstall": "osx",
        }}));
        let run = shell.install(element, CancellationToken::new());
        let outcome = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(run);
        assert_eq!(outcome, RunOutcome::of(DmStatus::Done));
        wait_until("the check never ran", || {
            !ports.checks.lock().unwrap().is_empty()
        });
    }

    fn store_entry(runner: &str) -> Value {
        let mut entry = gog_entry("/nowhere/oracle");
        entry["runner"] = json!(runner);
        entry
    }

    #[test]
    fn a_legendary_and_a_nile_input_is_the_stored_entry_alone() {
        for (store, runner) in [(Store::Legendary, "legendary"), (Store::Nile, "nile")] {
            let ports = Recorder::of(Platform::Windows, store_entry(runner));
            assert_eq!(
                input_of(&ports, store),
                json!({
                    "appName": "77",
                    "runner": runner,
                    "title": "Oracle",
                    "isDlc": false,
                    "artSquare": "https://art/square.jpg",
                    "artCover": "https://art/cover.jpg",
                    "artLogo": "https://art/logo.png",
                    "installPath": "/nowhere/oracle",
                    "executable": "start.sh",
                    "canAddSteamShortcut": true,
                })
            );
            assert!(ports.icon_asks.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn a_legendary_install_a_nile_install_and_a_nile_update_add_the_shortcuts() {
        for (runner, kind, store) in [
            ("legendary", "install", Store::Legendary),
            ("nile", "install", Store::Nile),
            ("nile", "update", Store::Nile),
        ] {
            let ports = Arc::new(Recorder::of(Platform::Linux, store_entry(runner)));
            let (outcome, _shutdown) = run(&ports, runner, kind, json!({ "status": "done" }));
            assert_eq!(outcome, RunOutcome::of(DmStatus::Done));
            wait_until("the add was never called", || {
                !ports.adds.lock().unwrap().is_empty()
            });
            let adds = ports.adds.lock().unwrap().clone();
            assert_eq!(adds.len(), 1, "{runner} {kind}");
            assert_eq!(adds[0][0]["game"]["runner"], runner);
            assert_eq!(adds[0][0]["notify"], false);
            assert_eq!(*ports.asked.lock().unwrap(), vec![(store, "77".to_owned())]);
        }
    }

    #[test]
    fn a_legendary_update_and_any_run_that_did_not_finish_add_nothing() {
        for (runner, kind, answer) in [
            ("legendary", "update", "done"),
            ("legendary", "install", "error"),
            ("legendary", "install", "abort"),
            ("nile", "install", "error"),
            ("nile", "update", "abort"),
        ] {
            let ports = Arc::new(Recorder::of(Platform::Linux, store_entry(runner)));
            let (_, _shutdown) = run(&ports, runner, kind, json!({ "status": answer }));
            std::thread::sleep(Duration::from_millis(100));
            assert!(
                ports.asked.lock().unwrap().is_empty(),
                "{runner} {kind} {answer}"
            );
            assert!(
                ports.adds.lock().unwrap().is_empty(),
                "{runner} {kind} {answer}"
            );
        }
    }

    #[test]
    fn a_third_party_launcher_title_gets_no_shortcut() {
        let mut entry = store_entry("legendary");
        entry["thirdPartyManagedApp"] = json!("Origin");
        let ports = Recorder::of(Platform::Linux, entry);
        let done = Finished {
            store: Store::Legendary,
            kind: Kind::Install,
            app: "77".to_owned(),
            path: "/games".to_owned(),
            platform: "windows".to_owned(),
        };
        tauri::async_runtime::block_on(add_shortcuts(&ports, &Shutdown::new(), &done));
        assert!(ports.adds.lock().unwrap().is_empty());
        assert!(ports.warned().is_empty());
    }

    #[test]
    fn a_failed_legendary_and_nile_add_is_logged_under_its_store() {
        for (store, prefix) in [
            (Store::Legendary, Prefix::Legendary),
            (Store::Nile, Prefix::Nile),
        ] {
            let mut ports = Recorder::of(Platform::Linux, json!({}));
            ports.add = Err("shortcuts_add:failed".to_owned());
            let done = Finished {
                store,
                kind: Kind::Install,
                app: "77".to_owned(),
                path: String::new(),
                platform: String::new(),
            };
            tauri::async_runtime::block_on(add_shortcuts(&ports, &Shutdown::new(), &done));
            assert_eq!(
                ports.warned(),
                vec![(prefix, "Could not add shortcuts for 77".to_owned())]
            );
        }
    }

    /// D-16: no queue registration outlives the port but the bridge-driver rows, so these steps have no frame of their own. The
    /// one way they reach the sidecar is the GOG sweep's existing Windows-reinstall hand-off.
    #[test]
    fn post_run_sends_no_frame() {
        let (production, _) = include_str!("post_run.rs")
            .split_once(concat!("#[cfg(test)]\n", "mod tests"))
            .expect("the test module opener");
        for needle in [
            ".send(",
            ".emit(",
            "emit_to(",
            "hand_offs",
            "HandOffs",
            "_FRAME",
            "send_frame",
            "FrontendEmitter",
            "AppHandle",
            "sidecar::",
            "dispatch_sync",
            "rustInvoke",
        ] {
            assert!(!production.contains(needle), "post_run.rs holds `{needle}`");
        }
        let gog_calls: Vec<&str> = production
            .split("gog_dispatch::")
            .skip(1)
            .map(|rest| {
                rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or_default()
            })
            .filter(|name| !name.is_empty())
            .collect();
        let mut reached = gog_calls.clone();
        reached.sort_unstable();
        reached.dedup();
        assert_eq!(
            reached,
            ["gog_ctx", "offer_windows_reinstall", "production_probe"]
        );
    }

    #[test]
    fn an_exit_that_has_begun_ends_the_steps() {
        let ports = Arc::new(Recorder::of(Platform::Mac, gog_entry("/nowhere/oracle")));
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        let done = Finished {
            store: Store::Gog,
            kind: Kind::Install,
            app: "77".to_owned(),
            path: "/games".to_owned(),
            platform: "windows".to_owned(),
        };
        after_done(
            &(Arc::clone(&ports) as Arc<dyn PostRunPorts>),
            &shutdown,
            done,
        );
        wait_until("the registrant was never released", || {
            shutdown.drain(Duration::ZERO).is_empty()
        });
        assert!(ports.asked.lock().unwrap().is_empty());
    }
}
