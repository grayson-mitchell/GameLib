//! The 32-bit macOS recovery offers in the shell (98.3-11): GOG, Legendary and Steam verdicts reach
//! [`gamelib_app::mac32::offer`] in process, with the production ports here.
//!
//! Offers run one at a time on one thread, `mac32-offers`, so two dialogs never stack (Steam's included, which the
//! sidecar ran unchained). An offer that arrives before the main window's frontend is ready is held, bounded, and released
//! in arrival order by [`on_frontend_ready`].
//!
//! Shutdown contract: nothing starts at boot; the thread is made by the first offer that may run. A registrant
//! ([`REGISTRANT`]) is held from an offer's first change (the uninstall or the clear) until that offer ends, and never
//! while a dialog waits for the user. A cancelled token starts no new offer. No child process is spawned.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gamelib_app::mac32::{Level, Mac32Ports, Offer, Prompt, Text};
use gamelib_app::uninstall::{Runner, UninstallRequest};
use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_i18n::Catalog;
use serde_json::{json, Map, Value};
use tauri::AppHandle;

use crate::{
    app_lifecycle, dialogs, downloads_dispatch, engine_dispatch, engine_log, gog_dispatch,
    launch_dispatch, legendary_dispatch, shell_log, steaminstall_dispatch, uninstall_native,
};

/// The registrant an offer holds while it changes an install.
const REGISTRANT: &str = "mac32-offer";

/// The one thread the offers run on.
const THREAD_NAME: &str = "mac32-offers";

/// Most offers held before the frontend is ready. A memory bound, not a limit a boot reaches in practice.
const MAX_HELD_OFFERS: usize = 16;

/// The fixed lines of the chain itself: no title, path or app name.
const HELD_DROPPED: &str = "mac32 offers: held offers reached the cap, the oldest was dropped";
const THREAD_FAILED: &str = "mac32 offers: the offer thread could not be started";
const NAME_REFUSED: &str =
    "mac32 offers: an offer with an app name that is not a plain name was refused";
const OFFER_PANICKED: &str = "mac32 offers: an offer panicked; the next one still runs";

/// What running one offer means.
type Run = Arc<dyn Fn(&Offer) + Send + Sync>;

/// Where the chain's own lines go.
type Line = fn(&str);

#[derive(Default)]
struct ChainState {
    /// The frontend said it is ready: an offer goes to the thread at once.
    ready: bool,
    /// Offers that arrived before that, oldest first.
    held: VecDeque<Offer>,
    /// The offer thread's queue, `None` until the first offer that may run.
    queue: Option<Sender<Offer>>,
}

/// The serialized chain of offers and the hold in front of it.
pub(crate) struct Offers {
    shutdown: Shutdown,
    run: Run,
    line: Line,
    state: Mutex<ChainState>,
}

impl Offers {
    /// An empty chain, not yet ready. Starts nothing.
    fn new(shutdown: Shutdown, run: Run, line: Line) -> Offers {
        Offers {
            shutdown,
            run,
            line,
            state: Mutex::new(ChainState::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ChainState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes one offer: onto the chain once the frontend is ready, else into the bounded hold. Never blocks.
    fn offer(&self, offer: Offer) {
        if self.shutdown.token().is_cancelled() {
            return;
        }
        // The name came from a verdict frame or a library file and ends up in file names the offer removes.
        if offer.app_name.is_empty() || !uninstall_native::is_plain_app_name(&offer.app_name) {
            return (self.line)(NAME_REFUSED);
        }
        let mut state = self.lock();
        if state.ready {
            return self.queue(&mut state, offer);
        }
        if state.held.len() >= MAX_HELD_OFFERS {
            state.held.pop_front();
            (self.line)(HELD_DROPPED);
        }
        state.held.push_back(offer);
    }

    /// The frontend is ready: releases what was held, in arrival order. A second call finds nothing to do.
    fn ready(&self) {
        let mut state = self.lock();
        if state.ready {
            return;
        }
        state.ready = true;
        // Under the lock, so an offer racing the release queues behind the held ones.
        for offer in std::mem::take(&mut state.held) {
            self.queue(&mut state, offer);
        }
    }

    fn queue(&self, state: &mut ChainState, offer: Offer) {
        if state.queue.is_none() {
            let (queue, offers) = channel::<Offer>();
            let (shutdown, run, line) = (self.shutdown.clone(), Arc::clone(&self.run), self.line);
            let started = std::thread::Builder::new()
                .name(THREAD_NAME.to_string())
                .spawn(move || {
                    for offer in offers {
                        if shutdown.token().is_cancelled() {
                            break;
                        }
                        if catch_unwind(AssertUnwindSafe(|| run(&offer))).is_err() {
                            line(OFFER_PANICKED);
                        }
                    }
                });
            if started.is_err() {
                return (self.line)(THREAD_FAILED);
            }
            state.queue = Some(queue);
        }
        if let Some(queue) = &state.queue {
            // Fails only when the thread stopped at shutdown, where the offer is dropped.
            let _ = queue.send(offer);
        }
    }
}

/// Holds a registrant from an offer's first change until the offer ends (the value is dropped), and passes every call on.
struct Held<P> {
    ports: P,
    shutdown: Shutdown,
    registrant: RefCell<Option<Registrant>>,
}

impl<P> Held<P> {
    fn new(ports: P, shutdown: Shutdown) -> Held<P> {
        Held {
            ports,
            shutdown,
            registrant: RefCell::new(None),
        }
    }

    fn hold(&self) {
        self.registrant
            .borrow_mut()
            .get_or_insert_with(|| self.shutdown.register(REGISTRANT));
    }
}

impl<P: Mac32Ports> Mac32Ports for Held<P> {
    fn windows_install_info(&self) -> Result<Value, String> {
        self.ports.windows_install_info()
    }

    fn choose(&self, prompt: &Prompt) -> Option<u8> {
        self.ports.choose(prompt)
    }

    fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String> {
        self.ports.game_info(refreshed)
    }

    fn uninstall(&self, request: &UninstallRequest) -> Result<(), String> {
        self.hold();
        self.ports.uninstall(request)
    }

    fn now_ms(&self) -> u64 {
        self.ports.now_ms()
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        self.hold();
        self.ports.enqueue(element)
    }

    fn steam_clear(&self) -> Result<(), String> {
        self.hold();
        self.ports.steam_clear()
    }

    fn steam_install(&self) -> Result<(), String> {
        self.hold();
        self.ports.steam_install()
    }

    fn log(&self, level: Level, runner: Runner, message: &str) {
        self.ports.log(level, runner, message);
    }
}

// ---------------------------------------------------------------------------------------------
// The production ports
// ---------------------------------------------------------------------------------------------

/// The dialog's words in `catalog`'s language, as the `dialog_message` arguments. The detail goes under the message, as
/// the sidecar's `showMessageBox` folded it.
fn dialog_argument(prompt: &Prompt, catalog: &Catalog) -> Value {
    let say = |text: &Text| catalog.t_unescaped(text.key, text.default, &Map::new());
    let mut message = say(&prompt.message);
    if let Some(detail) = &prompt.detail {
        message = format!("{message}\n\n{detail}");
    }
    json!({
        "title": say(&prompt.title),
        "message": message,
        "buttons": prompt.buttons.iter().map(say).collect::<Vec<_>>(),
    })
}

/// The pressed button of a `dialog_message` answer. A dismissal (Escape, a closed window) is `null` and a box that
/// failed is an error: both are `None`, so neither is ever the confirm button.
fn button_of(answer: Result<Value, String>) -> Option<u8> {
    answer
        .ok()?
        .as_u64()
        .and_then(|button| u8::try_from(button).ok())
}

/// The install element of a Steam game's reinstall: what the download queue runs in router mode, which removes the
/// native copy and installs through the bottle (98.3-07).
fn steam_element(app_id: &str, game_info: Value, now: u64) -> Value {
    json!({
        "type": "install",
        "addToQueueTime": now,
        "startTime": 0,
        "endTime": 0,
        "params": {
            "appName": app_id,
            "runner": "steam",
            "gameInfo": game_info,
            "path": "",
            "platformToInstall": "Windows",
        },
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The store's record of a game, as its library page reads it; `refreshed` re-reads Legendary's from disk.
fn store_record(runner: Runner, app: &str, refreshed: bool) -> Result<Option<Value>, String> {
    let not_ready = || [runner.as_str(), ":not-ready"].concat();
    match runner {
        Runner::Gog => {
            let ctx = gog_dispatch::gog_ctx().ok_or_else(not_ready)?;
            Ok(gamelib_gog::library::overlay::game_info(ctx, app).map(|info| info.to_value()))
        }
        Runner::Legendary => {
            let ctx = legendary_dispatch::legendary_ctx().ok_or_else(not_ready)?;
            gamelib_legendary::library::game_info(ctx, app, refreshed)
                .map(|info| info.map(|info| info.to_value()))
                .map_err(|_| "legendary:game-info".to_string())
        }
        Runner::Steam => {
            let owner = gamelib_steamlib::dispatch::facade::current().ok_or_else(not_ready)?;
            Ok(owner.get(app).map(|entry| entry.to_value()))
        }
        Runner::Nile | Runner::Sideload => Ok(None),
    }
}

/// [`Mac32Ports`] over the running app.
struct ShellPorts<'a> {
    app: &'a AppHandle,
    offer: &'a Offer,
}

impl Mac32Ports for ShellPorts<'_> {
    fn windows_install_info(&self) -> Result<Value, String> {
        let app_name = &self.offer.app_name;
        let host = launch_dispatch::runner_host();
        match self.offer.runner {
            Runner::Gog => {
                let ctx = gog_dispatch::gog_ctx().ok_or("gog:not-ready")?;
                let args = [json!(app_name), json!("Windows"), Value::Null, host];
                gamelib_gog::dispatch_sync("gog_install_info", &args, ctx)
            }
            Runner::Legendary => {
                let ctx = legendary_dispatch::legendary_ctx().ok_or("legendary:not-ready")?;
                let args = [
                    json!({ "appName": app_name, "installPlatform": "Windows" }),
                    host,
                ];
                gamelib_legendary::dispatch_sync("legendary_get_install_info", &args, ctx)
            }
            _ => Ok(Value::Null),
        }
    }

    fn choose(&self, prompt: &Prompt) -> Option<u8> {
        // A window GameLib itself hid for a game launch comes back first, so the box is seen.
        if app_lifecycle::hidden_by_gamelib().is_set() {
            let _ = app_lifecycle::rpc_main_window_raise(self.app);
        }
        let catalog = steaminstall_dispatch::op_catalog().unwrap_or_default();
        let argument = dialog_argument(prompt, &catalog);
        button_of(dialogs::rpc_dialog_message(&[argument], self.app))
    }

    fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String> {
        store_record(self.offer.runner, &self.offer.app_name, refreshed)
    }

    fn uninstall(&self, request: &UninstallRequest) -> Result<(), String> {
        tauri::async_runtime::block_on(uninstall_native::uninstall_in_process(request.clone()))
    }

    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        downloads_dispatch::rpc_downloads_enqueue(std::slice::from_ref(element)).map(drop)
    }

    fn steam_clear(&self) -> Result<(), String> {
        let argument = json!({ "appId": self.offer.app_name });
        gamelib_steamlib::dispatch::dispatch("steamlib_install_clear", &[argument]).map(drop)
    }

    fn steam_install(&self) -> Result<(), String> {
        let app_id = &self.offer.app_name;
        let entry = store_record(Runner::Steam, app_id, false)?.ok_or("steam-library:no-entry")?;
        self.enqueue(&steam_element(app_id, entry, now_ms()))
    }

    fn log(&self, level: Level, runner: Runner, message: &str) {
        shell_eprintln!("[shell] {message}");
        let (Some(logger), Some(engine)) = (gamelib_log::global(), engine_dispatch::engine_ctx())
        else {
            return;
        };
        let level = match level {
            Level::Info => gamelib_log::Level::Info,
            Level::Warning => gamelib_log::Level::Warning,
            Level::Error => gamelib_log::Level::Error,
        };
        let prefix = match runner {
            Runner::Gog => gamelib_log::Prefix::Gog,
            Runner::Legendary => gamelib_log::Prefix::Legendary,
            Runner::Steam => gamelib_log::Prefix::Steam,
            Runner::Nile => gamelib_log::Prefix::Nile,
            Runner::Sideload => gamelib_log::Prefix::Sideload,
        };
        // The line can carry an error's own words, and `gamelib.log` can be uploaded.
        let redactor = engine_log::EngineLineRedactor::for_home(&engine.paths.user_home);
        logger.log(prefix, level, &redactor.redact(message));
    }
}

/// The app handle the production offers run over, set once by [`install`].
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Keeps the app handle for the offers. Called once from `run_setup`; starts nothing.
pub(crate) fn install(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// The offer as it is shown, with the title from `record`, the game's record read now; `None` when there is nothing
/// left to offer. A Steam offer can wait for the window and behind earlier prompts, and its game can be removed in
/// that time, so it needs a record that is installed: this is the last look before the dialog. A GOG or Epic offer
/// is shown with or without a record.
fn offer_to_show(offer: &Offer, record: Result<Option<Value>, String>) -> Option<Offer> {
    let record = record.ok().flatten();
    let installed = record
        .as_ref()
        .and_then(|info| info.get("is_installed"))
        .and_then(Value::as_bool)
        == Some(true);
    if offer.runner == Runner::Steam && !installed {
        return None;
    }
    let title = record.and_then(|info| {
        info.get("title")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    Some(Offer {
        title,
        ..offer.clone()
    })
}

/// One offer over the production ports, with the title read now, as the sidecar's listeners read it.
fn run_in_app(offer: &Offer) {
    let Some(app) = APP.get() else {
        return shell_log("mac32 offers: no app to ask; an offer was dropped");
    };
    let record = store_record(offer.runner, &offer.app_name, false);
    let Some(offer) = offer_to_show(offer, record) else {
        return shell_log(&format!(
            "mac32 offers: app {} is not installed; its offer was dropped",
            offer.app_name
        ));
    };
    let ports = Held::new(
        ShellPorts { app, offer: &offer },
        gamelib_core::shutdown::global().clone(),
    );
    gamelib_app::mac32::offer(&offer, &ports);
}

/// The process's chain.
fn chain() -> &'static Offers {
    static OFFERS: OnceLock<Offers> = OnceLock::new();
    OFFERS.get_or_init(|| {
        Offers::new(
            gamelib_core::shutdown::global().clone(),
            Arc::new(run_in_app),
            shell_log,
        )
    })
}

/// A game's native Mac build proved 32-bit: offers it the Windows version, after the frontend is ready and after every
/// earlier offer. Returns at once, so any thread may call it.
pub(crate) fn offer(runner: Runner, app_name: &str) {
    chain().offer(Offer {
        runner,
        app_name: app_name.to_string(),
        title: None,
    });
}

/// The relay saw the renderer's `frontendReady`: the held offers go to the chain.
pub(crate) fn on_frontend_ready() {
    chain().ready();
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    use super::*;
    use crate::downloads_native;

    const WAIT: Duration = Duration::from_secs(10);

    fn offer_of(app: &str) -> Offer {
        Offer {
            runner: Runner::Gog,
            app_name: app.to_string(),
            title: None,
        }
    }

    fn quiet(_line: &str) {}

    /// A chain whose run reports each app it starts, then waits to be let go.
    fn gated(shutdown: &Shutdown, line: Line) -> (Offers, Receiver<String>, Sender<bool>) {
        let (started_tx, started) = channel::<String>();
        let (release, gate) = channel::<bool>();
        let gate = Mutex::new(gate);
        let run: Run = Arc::new(move |offer: &Offer| {
            started_tx.send(offer.app_name.clone()).unwrap();
            let panics = gate.lock().unwrap_or_else(|e| e.into_inner()).recv() == Ok(true);
            assert!(!panics, "a port that panics");
        });
        (Offers::new(shutdown.clone(), run, line), started, release)
    }

    static DROPPED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn count_drops(line: &str) {
        DROPPED.lock().unwrap().push(line.to_string());
    }

    #[test]
    fn offers_are_held_until_ready_released_in_order_and_capped() {
        let shutdown = Shutdown::new();
        let (offers, started, release) = gated(&shutdown, count_drops);
        for n in 0..MAX_HELD_OFFERS + 2 {
            offers.offer(offer_of(&n.to_string()));
        }
        // Nothing is shown, and no thread is made, before the frontend is ready.
        assert!(offers.lock().queue.is_none());
        assert!(started.try_recv().is_err());
        assert_eq!(*DROPPED.lock().unwrap(), [HELD_DROPPED, HELD_DROPPED]);

        offers.ready();
        offers.ready();
        offers.offer(offer_of("later"));
        let mut order = Vec::new();
        for _ in 0..MAX_HELD_OFFERS + 1 {
            order.push(started.recv_timeout(WAIT).unwrap());
            release.send(false).unwrap();
        }
        let mut expected: Vec<String> = (2..MAX_HELD_OFFERS + 2).map(|n| n.to_string()).collect();
        expected.push("later".to_string());
        assert_eq!(order, expected);
        assert!(started.recv_timeout(Duration::from_millis(100)).is_err());
    }

    static REFUSED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn count_refusals(line: &str) {
        REFUSED.lock().unwrap().push(line.to_string());
    }

    #[test]
    fn an_offer_whose_app_name_is_not_a_plain_name_is_refused_and_runs_nothing() {
        let shutdown = Shutdown::new();
        let (offers, started, _release) = gated(&shutdown, count_refusals);
        offers.ready();
        let bad = ["../x", "a/b", "a\\b", "a\0b", ".", "..", ""];
        for name in bad {
            offers.offer(offer_of(name));
        }
        assert!(started.recv_timeout(Duration::from_millis(100)).is_err());
        assert!(offers.lock().queue.is_none());
        assert_eq!(REFUSED.lock().unwrap().len(), bad.len());
    }

    #[test]
    fn a_ready_with_nothing_held_makes_no_thread() {
        let shutdown = Shutdown::new();
        let (offers, _started, _release) = gated(&shutdown, quiet);
        offers.ready();
        assert!(offers.lock().queue.is_none());
    }

    #[test]
    fn one_offer_runs_at_a_time_and_a_panicking_one_does_not_end_the_chain() {
        let shutdown = Shutdown::new();
        let (offers, started, release) = gated(&shutdown, quiet);
        offers.ready();
        offers.offer(offer_of("a"));
        offers.offer(offer_of("b"));
        assert_eq!(started.recv_timeout(WAIT).unwrap(), "a");
        // `a` is still running: `b` has not started.
        assert!(started.recv_timeout(Duration::from_millis(100)).is_err());
        release.send(true).unwrap();
        assert_eq!(started.recv_timeout(WAIT).unwrap(), "b");
        release.send(false).unwrap();
    }

    #[test]
    fn a_cancelled_shutdown_starts_no_new_offer() {
        let shutdown = Shutdown::new();
        let (offers, started, release) = gated(&shutdown, quiet);
        offers.ready();
        offers.offer(offer_of("a"));
        offers.offer(offer_of("queued"));
        assert_eq!(started.recv_timeout(WAIT).unwrap(), "a");
        shutdown.token().cancel();
        release.send(false).unwrap();
        offers.offer(offer_of("late"));
        assert!(started.recv_timeout(Duration::from_millis(200)).is_err());
    }

    /// Answers yes and notes, at each call, whether the offer's registrant is held.
    struct Watching {
        shutdown: Shutdown,
        fail: &'static str,
        seen: std::rc::Rc<RefCell<Vec<(&'static str, bool)>>>,
    }

    impl Watching {
        fn see(&self, call: &'static str) -> Result<(), String> {
            // `drain` also cancels the token, which no port here reads.
            let held = self.shutdown.drain(Duration::ZERO).contains(&REGISTRANT);
            self.seen.borrow_mut().push((call, held));
            if call == self.fail {
                return Err(format!("{call}:failed"));
            }
            Ok(())
        }
    }

    impl Mac32Ports for Watching {
        fn windows_install_info(&self) -> Result<Value, String> {
            self.see("info").map(|()| json!({}))
        }
        fn choose(&self, _prompt: &Prompt) -> Option<u8> {
            self.see("dialog").ok().map(|()| 0)
        }
        fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String> {
            self.see("record")?;
            Ok((!refreshed).then(|| json!({ "install": { "install_path": "/games/g" } })))
        }
        fn uninstall(&self, _request: &UninstallRequest) -> Result<(), String> {
            self.see("uninstall")
        }
        fn now_ms(&self) -> u64 {
            1
        }
        fn enqueue(&self, _element: &Value) -> Result<(), String> {
            self.see("enqueue")
        }
        fn steam_clear(&self) -> Result<(), String> {
            self.see("clear")
        }
        fn steam_install(&self) -> Result<(), String> {
            self.see("install")
        }
        fn log(&self, _level: Level, _runner: Runner, _message: &str) {}
    }

    fn watched(runner: Runner, fail: &'static str) -> (Vec<(&'static str, bool)>, Shutdown) {
        let shutdown = Shutdown::new();
        let seen = std::rc::Rc::default();
        {
            let ports = Watching {
                shutdown: shutdown.clone(),
                fail,
                seen: std::rc::Rc::clone(&seen),
            };
            let held = Held::new(ports, shutdown.clone());
            gamelib_app::mac32::offer(
                &Offer {
                    runner,
                    ..offer_of("7")
                },
                &held,
            );
        }
        let seen = seen.borrow().clone();
        (seen, shutdown)
    }

    #[test]
    fn a_registrant_is_held_from_the_first_change_to_the_end_of_the_offer() {
        let (store, shutdown) = watched(Runner::Gog, "");
        assert_eq!(
            store,
            [
                ("info", false),
                ("dialog", false),
                ("record", false),
                ("uninstall", true),
                ("record", true),
                ("enqueue", true),
            ]
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());

        let (steam, shutdown) = watched(Runner::Steam, "");
        assert_eq!(
            steam,
            [("dialog", false), ("clear", true), ("install", true)]
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn a_failing_port_ends_the_offer_and_releases_the_registrant() {
        for (runner, fail) in [
            (Runner::Gog, "uninstall"),
            (Runner::Gog, "enqueue"),
            (Runner::Steam, "clear"),
            (Runner::Steam, "install"),
        ] {
            let (seen, shutdown) = watched(runner, fail);
            assert_eq!(seen.last(), Some(&(fail, true)), "{runner:?} {fail}");
            assert!(
                shutdown.drain(Duration::ZERO).is_empty(),
                "{runner:?} {fail}"
            );
        }
    }

    #[test]
    fn only_a_press_of_the_first_button_is_a_yes() {
        assert_eq!(button_of(Ok(json!(0))), Some(0));
        // Button 1, Escape or a closed window (`null`), a failed box and a junk answer.
        assert_eq!(button_of(Ok(json!(1))), Some(1));
        for answer in [
            Ok(Value::Null),
            Err("no window".to_string()),
            Ok(json!(256)),
            Ok(json!("0")),
        ] {
            assert_eq!(button_of(answer), None);
        }
    }

    #[test]
    fn the_dialog_says_the_prompt_with_the_detail_under_the_message() {
        let text = |key, default| Text { key, default };
        let mut prompt = Prompt {
            title: text("gamelib:box.mac32Detected.title", "T"),
            message: text("gamelib:box.no.such.key", "M"),
            detail: Some("A <b> & game".to_string()),
            buttons: [
                text("gamelib:box.no.such.confirm", "Yes"),
                text("gamelib:box.cancel", "Cancel"),
            ],
            cancel_id: 1,
        };
        let catalog = Catalog::default();
        assert_eq!(
            dialog_argument(&prompt, &catalog),
            json!({ "title": "T", "message": "M\n\nA <b> & game", "buttons": ["Yes", "Cancel"] })
        );
        prompt.detail = None;
        assert_eq!(dialog_argument(&prompt, &catalog)["message"], "M");
    }

    #[test]
    fn the_steam_reinstall_element_is_one_the_queue_accepts() {
        let entry = json!({
            "runner": "steam",
            "app_name": "220",
            "art_cover": "",
            "art_square": "",
            "install": {},
            "is_installed": false,
            "title": "Half-Life 2",
            "canRunOffline": true,
        });
        let element = steam_element("220", entry, 1);
        assert!(downloads_native::valid_queue_element(&element), "{element}");
    }

    fn steam_offer() -> Offer {
        Offer {
            runner: Runner::Steam,
            app_name: "440".to_string(),
            title: None,
        }
    }

    /// Quick 261229-c3h: a Steam offer can wait behind other prompts, so the game is looked at again before
    /// the dialog. One that is gone, unreadable or not installed is not shown.
    #[test]
    fn a_steam_offer_for_a_game_that_is_not_there_is_not_shown() {
        for record in [
            Ok(None),
            Err("steam:not-ready".to_string()),
            Ok(Some(json!({ "title": "Test Game", "is_installed": false }))),
            Ok(Some(json!({ "title": "Test Game" }))),
            Ok(Some(
                json!({ "title": "Test Game", "is_installed": "true" }),
            )),
        ] {
            assert_eq!(
                offer_to_show(&steam_offer(), record.clone()),
                None,
                "{record:?}"
            );
        }
    }

    #[test]
    fn a_steam_offer_for_an_installed_game_is_shown_with_its_title() {
        let record = Ok(Some(json!({ "title": "Test Game", "is_installed": true })));

        assert_eq!(
            offer_to_show(&steam_offer(), record),
            Some(Offer {
                title: Some("Test Game".to_string()),
                ..steam_offer()
            })
        );
    }

    #[test]
    fn a_gog_or_epic_offer_with_no_record_is_still_shown_without_a_title() {
        for runner in [Runner::Gog, Runner::Legendary] {
            let offer = Offer {
                runner,
                ..offer_of("game")
            };
            for record in [Ok(None), Err("not-ready".to_string())] {
                assert_eq!(offer_to_show(&offer, record), Some(offer.clone()));
            }
        }
    }
}
