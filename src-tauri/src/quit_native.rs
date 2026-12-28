//! The one Rust quit path (98.4-05, D-01 to D-03): every OS quit gesture (tray Quit, the main-window close, Cmd+Q and Dock Quit)
//! runs [`quit_from_app`], which runs `gamelib_app::quit::run` over the in-process reads and the native message box. Nothing here
//! probes the sidecar or asks it anything: a quit with the sidecar absent, dead or slow asks the same question and ends the same
//! things. (Before this module the no-sidecar arm exited with no prompt at all, ending a running download or game unasked.)
//!
//! Shutdown contract: the question is asked on a thread of its own named `quit` that holds no shutdown registrant, so a person
//! who has not answered never holds an OS logout's exit open; the work Yes ends (the queue mark, the per-game stops, the tracked
//! kill) runs before the exit is requested, and the exit itself is the shell's one exit path (`AppOp::ExitApp` ->
//! `rpc_app_exit` -> `handle_exit` under `ExitBudget::DEFAULT`). No process is spawned here and nothing is killed by hand: each
//! running game is stopped through the Stop path (`game_control_native::stop_games`, 98.5-19), which is the launch crates' own
//! and holds its own `app-kill` registrant, and the sweeper after it is the launch crate's own tracked kill.
//!
//! GameLib's own update (99-06) is the second way in: [`end_work_for_update`] asks the same question and ends the same things
//! through the same ports, on the update's thread, and leaves the exit to the update's restart. It claims the same flight, so
//! the two never run a teardown beside each other. Both ask about a move and an uninstall the registrants show
//! ([`long_work`]). Only the update also asks about another long task (a Wine install, an import, a repair), since it
//! restarts an app that nobody asked to close just then.
//!
//! The box's buttons are `[No, Yes]` as before. On macOS the first button is the NSAlert default, so Return answers No; Esc and
//! closing the box are a dismissal (`null`). Only an answer of index 1 is `QuitAndEnd`; every other answer is `Stay`.

use super::*;

use crate::game_native::{ProdReads, RunnerReads};
use gamelib_app::app_update::WorkEnded;
use gamelib_app::links::Text;
use gamelib_app::quit::{LongWork, QuitAnswer, QuitPorts, QuitPrompt};
use gamelib_i18n::Catalog;
use serde_json::{json, Map};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use crate::native_router::{AppOp, NativeCtx, NativeHost};

/// What the quit reads and ends, outside the pure decision. Production is [`DispatchQuitReads`] (the in-process dispatch
/// functions); a test hands a fake. Every read is fallible: a failure counts as busy in `gamelib_app::quit::run`.
pub(crate) trait QuitReads: Send + Sync + 'static {
    /// Whether the download queue is running a download.
    fn downloads_running(&self) -> Result<Value, String>;
    /// Whether any native bridge helper is hosting a bridged game: `false` or anything else (anything but `false` hosts).
    fn bridge_hosting(&self) -> Result<Value, String>;
    /// Whether the running-game registry or a followed Steam game holds a game.
    fn games_running(&self) -> Result<Value, String>;
    /// The running games, `[{ runner, key }]`: the tracked runs and the followed Steam games.
    fn running_games(&self) -> Result<Value, String>;
    /// The long tasks running that the other reads do not see.
    fn long_work(&self) -> LongWork {
        LongWork::default()
    }
    /// The library's title for one game: a string, or null for none.
    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String>;
    /// Tells the download queue the app is quitting.
    fn mark_quitting(&self) -> Result<(), String>;
    /// Stops each `(runner, key)` game the way Stop does; answers how many stopped.
    fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String>;
    /// Ends every tracked game and helper; answers how many it ended.
    fn kill_tracked(&self) -> Result<u32, String>;
}

/// The long tasks the registrants `held` stand for: the work that outlasts a short wait and that the download queue and the
/// game registry do not hold. A Wine install and a Winetricks run are read from their own state
/// (`wine_dispatch::long_task_running`), as the `wine` registrant is also held by every short read.
fn long_work(held: &[&str]) -> LongWork {
    let holds = |name: &str| held.contains(&name);
    LongWork {
        moving: holds(crate::move_native::REGISTRANT),
        uninstalling: holds(crate::uninstall_native::REGISTRANT),
        other: holds(crate::import_native::REGISTRANT)
            || holds(crate::game_control_native::REGISTRANT),
    }
}

/// The production reads: the dispatch functions the quit's TypeScript reached over the sidecar bridge, called in process.
pub(crate) struct DispatchQuitReads;

/// Whether a `steambridge_helper_hosting` reply means a helper is hosting: only an object whose `hosting` is `false` does not
/// (`parseHelperHostingReply`), so a reply the quit cannot read asks.
fn hosting_from_reply(reply: &Value) -> bool {
    !(reply.is_object() && reply.get("hosting") == Some(&Value::Bool(false)))
}

/// The games GameLib launched through Steam and still follows as playing (98.5-32), by app id. A game Steam owns is no child of
/// GameLib, so the tracked-run registry never holds it; its launch watch does, or the RunningAppID poller does once a Linux watch
/// handed the game over to it. Empty before the launch path is installed.
fn followed_steam_games() -> Vec<String> {
    gamelib_steamlaunch::ctx::current()
        .map(|installed| {
            installed
                .hosts
                .stop
                .watches
                .playing_app_ids(|| gamelib_steamlaunch::watch::poller_app_id(&installed.base))
        })
        .unwrap_or_default()
}

/// The tracked registry's "is a game running" answer with the followed Steam games beside it: running when either source holds
/// a game. A failed tracked read stays failed, so the quit still asks (fail closed, D-03).
fn merge_games_running(
    tracked: Result<Value, String>,
    followed: &[String],
) -> Result<Value, String> {
    let tracked = tracked?;
    Ok(if followed.is_empty() {
        tracked
    } else {
        Value::Bool(true)
    })
}

/// The tracked registry's running-game list with one `{ runner: "steam", key: <app id> }` per followed Steam game. A reply that
/// is not a list is returned as it came, so the quit reads it as malformed and says "a game is running"; a failed read stays
/// failed.
fn merge_running_games(
    tracked: Result<Value, String>,
    followed: &[String],
) -> Result<Value, String> {
    let mut tracked = tracked?;
    if let Some(list) = tracked.as_array_mut() {
        for app_id in followed {
            let entry = json!({ "runner": "steam", "key": app_id });
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
    }
    Ok(tracked)
}

/// The library runner a title is looked up for, as the static name the read takes; any other runner has none.
fn library_runner(runner: &str) -> Option<&'static str> {
    match runner {
        "gog" => Some("gog"),
        "legendary" => Some("legendary"),
        "nile" => Some("nile"),
        "sideload" => Some("sideload"),
        "steam" => Some("steam"),
        _ => None,
    }
}

impl QuitReads for DispatchQuitReads {
    fn downloads_running(&self) -> Result<Value, String> {
        crate::downloads_dispatch::rpc_downloads_is_running(&[])
    }

    fn bridge_hosting(&self) -> Result<Value, String> {
        crate::steambridge_dispatch::rpc_steambridge_helper_hosting(&[])
            .map(|reply| Value::Bool(hosting_from_reply(&reply)))
    }

    fn games_running(&self) -> Result<Value, String> {
        merge_games_running(
            crate::launch_dispatch::rpc_launch_games_running(&[]),
            &followed_steam_games(),
        )
    }

    fn running_games(&self) -> Result<Value, String> {
        merge_running_games(
            crate::launch_dispatch::rpc_launch_games_list(&[]),
            &followed_steam_games(),
        )
    }

    fn long_work(&self) -> LongWork {
        let mut work = long_work(&gamelib_core::shutdown::global().held());
        work.other |= crate::wine_dispatch::long_task_running();
        work
    }

    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String> {
        let Some(runner) = library_runner(runner) else {
            return Ok(Value::Null);
        };
        // Runs on the quit thread, never a runtime worker.
        let entry = tauri::async_runtime::block_on(ProdReads.library_entry(runner, key))?;
        Ok(entry
            .and_then(|entry| entry.get("title").cloned())
            .unwrap_or(Value::Null))
    }

    fn mark_quitting(&self) -> Result<(), String> {
        crate::downloads_dispatch::mark_quitting();
        Ok(())
    }

    fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
        crate::game_control_native::stop_games(games)
    }

    fn kill_tracked(&self) -> Result<u32, String> {
        crate::launch_dispatch::rpc_launch_tracked_kill_all(&[])
            .map(|ended| u32::try_from(ended.as_u64().unwrap_or(0)).unwrap_or(u32::MAX))
    }
}

/// The catalogue the prompt's words are rendered from, asked at each prompt so a language change is followed.
pub(crate) type CatalogOfTheMoment = Arc<dyn Fn() -> Arc<Catalog> + Send + Sync>;

/// The profile's catalogue now, or the empty one (every text its English default) before the install ops are up.
pub(crate) fn production_catalog() -> Arc<Catalog> {
    crate::steaminstall_dispatch::op_catalog().unwrap_or_default()
}

/// One quit at a time: set while a quit is asking or ending things, so a second gesture is dropped, not stacked.
pub(crate) struct QuitFlight(AtomicBool);

impl QuitFlight {
    pub(crate) fn new() -> QuitFlight {
        QuitFlight(AtomicBool::new(false))
    }

    /// Claims the flight; `false` when a quit already holds it.
    fn try_begin(&self) -> bool {
        self.0
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    fn end(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The process's one flight.
pub(crate) fn flight() -> &'static Arc<QuitFlight> {
    static FLIGHT: OnceLock<Arc<QuitFlight>> = OnceLock::new();
    FLIGHT.get_or_init(|| Arc::new(QuitFlight::new()))
}

/// Clears the flight when the quit thread ends without having asked the app to exit (Stay, a failed dialog, a panic). It is
/// left set once the exit is requested, so a gesture that lands while the app is going away does not ask again.
struct FlightGuard {
    flight: Arc<QuitFlight>,
    exiting: bool,
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        if !self.exiting {
            self.flight.end();
        }
    }
}

/// The quit's ports over a native host: the reads, the native message box and the exit.
struct QuitShell {
    host: Arc<dyn NativeHost>,
    reads: Arc<dyn QuitReads>,
    catalog: CatalogOfTheMoment,
    /// What `exit` does: a quit asks the host to exit; an update only records that the app may go.
    asks_host_to_exit: bool,
    /// Set once the quit marked the download queue, which is only after a yes.
    marked_quitting: AtomicBool,
    /// Set once the host accepted the exit request, or, for an update, once `exit` was reached.
    exit_requested: AtomicBool,
}

/// A [`Text`] in the profile's language, placeholders filled verbatim: a native box is plain text, not HTML.
pub(crate) fn render_text(catalog: &Catalog, text: &Text) -> String {
    let params: Map<String, Value> = text
        .params
        .iter()
        .map(|(name, value)| ((*name).to_string(), Value::String(value.clone())))
        .collect();
    catalog.t_unescaped(text.key, text.default, &params)
}

/// Maps the native box's answer to the named one: only the index of "Yes" quits; a dismissal (`null`), "No" and anything else
/// stay (T-98.4-12).
fn answer_from_box(answer: &Value) -> QuitAnswer {
    if answer.as_u64() == Some(1) {
        QuitAnswer::QuitAndEnd
    } else {
        QuitAnswer::Stay
    }
}

impl QuitPorts for QuitShell {
    fn downloads_running(&self) -> Result<Value, String> {
        self.reads.downloads_running()
    }

    fn bridge_hosting(&self) -> Result<Value, String> {
        self.reads.bridge_hosting()
    }

    fn games_running(&self) -> Result<Value, String> {
        self.reads.games_running()
    }

    fn running_games(&self) -> Result<Value, String> {
        self.reads.running_games()
    }

    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String> {
        self.reads.game_title(runner, key)
    }

    fn long_work(&self) -> LongWork {
        let work = self.reads.long_work();
        // A quit leaves `other` out: that question belongs to an update, which restarts an app that nobody asked to close.
        LongWork {
            other: work.other && !self.asks_host_to_exit,
            ..work
        }
    }

    fn ask(&self, prompt: &QuitPrompt) -> Result<QuitAnswer, String> {
        let catalog = (self.catalog)();
        let message = prompt
            .message
            .iter()
            .map(|text| render_text(&catalog, text))
            .collect::<Vec<_>>()
            .join(" ");
        let options = json!({
            "title": render_text(&catalog, &prompt.title),
            "message": message,
            "buttons": [
                render_text(&catalog, &prompt.buttons[0]),
                render_text(&catalog, &prompt.buttons[1]),
            ],
        });
        let answer = self.host.app_call(AppOp::DialogMessage, vec![options])?;
        Ok(answer_from_box(&answer))
    }

    fn mark_quitting(&self) -> Result<(), String> {
        self.marked_quitting.store(true, Ordering::SeqCst);
        self.reads.mark_quitting()
    }

    fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
        self.reads.stop_games(games)
    }

    fn kill_tracked(&self) -> Result<u32, String> {
        self.reads.kill_tracked()
    }

    fn log_error(&self, message: &str) {
        shell_log_detail("WARN: quit: a step failed and the quit went on", &message);
    }

    fn exit(&self) {
        if !self.asks_host_to_exit {
            self.exit_requested.store(true, Ordering::SeqCst);
            return;
        }
        match self.host.app_call(AppOp::ExitApp, Vec::new()) {
            Ok(_) => self.exit_requested.store(true, Ordering::SeqCst),
            Err(error) => shell_log_detail("WARN: quit: the exit request failed", &error),
        }
    }
}

/// Starts one quit for `origin` (the gesture, for the log) on a thread named `quit`, unless one is already open, in which case
/// the gesture is dropped and logged. The thread holds no shutdown registrant. Answers the thread, or `None` for a dropped or
/// unstartable quit.
pub(crate) fn request_quit(
    flight: &Arc<QuitFlight>,
    host: Arc<dyn NativeHost>,
    reads: Arc<dyn QuitReads>,
    catalog: CatalogOfTheMoment,
    origin: &'static str,
) -> Option<JoinHandle<()>> {
    if !flight.try_begin() {
        shell_log(&format!("quit ({origin}): dropped, a quit is already open"));
        return None;
    }
    let guard_flight = Arc::clone(flight);
    let spawned = thread::Builder::new()
        .name("quit".to_string())
        .spawn(move || {
            let mut guard = FlightGuard {
                flight: guard_flight,
                exiting: false,
            };
            let shell = QuitShell {
                host,
                reads,
                catalog,
                asks_host_to_exit: true,
                marked_quitting: AtomicBool::new(false),
                exit_requested: AtomicBool::new(false),
            };
            shell_log(&format!("quit ({origin}): started"));
            match gamelib_app::quit::run(&shell) {
                Ok(()) => {
                    guard.exiting = shell.exit_requested.load(Ordering::SeqCst);
                    if !guard.exiting {
                        shell_log(&format!("quit ({origin}): stayed"));
                    }
                }
                Err(error) => shell_log_detail(
                    &format!("WARN: quit ({origin}): the question could not be asked, staying"),
                    &error,
                ),
            }
        });
    match spawned {
        Ok(handle) => Some(handle),
        Err(error) => {
            flight.end();
            shell_log_detail(
                &format!("WARN: quit ({origin}): could not start the quit thread"),
                &error,
            );
            None
        }
    }
}

/// The quit flight an update holds from ending the app's work until it restarts the app; dropping it frees the flight.
pub(crate) struct UpdateTeardown {
    _flight: FlightGuard,
}

/// Ends the app's work for an update: the same question and the same teardown a quit runs, on the caller's thread, without the
/// exit. [`WorkEnded::Stayed`] is a person who kept the running work. `Err` is a quit already open, or a question that could
/// not be asked; neither ends anything. The answered teardown holds the flight until it is dropped.
pub(crate) fn end_work_for_update(
    flight: &Arc<QuitFlight>,
    host: Arc<dyn NativeHost>,
    reads: Arc<dyn QuitReads>,
    catalog: CatalogOfTheMoment,
) -> Result<(UpdateTeardown, WorkEnded), String> {
    if !flight.try_begin() {
        return Err("a quit is already open".to_string());
    }
    let teardown = UpdateTeardown {
        _flight: FlightGuard {
            flight: Arc::clone(flight),
            exiting: false,
        },
    };
    let shell = QuitShell {
        host,
        reads,
        catalog,
        asks_host_to_exit: false,
        marked_quitting: AtomicBool::new(false),
        exit_requested: AtomicBool::new(false),
    };
    gamelib_app::quit::run(&shell)?;
    let work = if !shell.exit_requested.load(Ordering::SeqCst) {
        WorkEnded::Stayed
    } else if shell.marked_quitting.load(Ordering::SeqCst) {
        WorkEnded::Ended
    } else {
        WorkEnded::NothingRunning
    };
    Ok((teardown, work))
}

/// The quit every OS gesture runs: tray Quit, the main-window close, Cmd+Q and Dock Quit. Returns at once; the question and the
/// exit are the `quit` thread's.
pub(crate) fn quit_from_app(app: &AppHandle, origin: &'static str) {
    let host: Arc<dyn NativeHost> = Arc::new(crate::native_router::AppNativeHost(app.clone()));
    let reads: Arc<dyn QuitReads> = Arc::new(DispatchQuitReads);
    let catalog: CatalogOfTheMoment = Arc::new(production_catalog);
    // The thread ends by itself; nothing waits on it.
    let _ = request_quit(flight(), host, reads, catalog, origin);
}

/// `quit` (send job, slice `app-shell`, 98.4-06): the renderer's Quit button, console mode and Ctrl+Q. It hands off to
/// [`request_quit`], which starts its own thread, so a prompt nobody has answered never holds the slice worker.
pub(crate) fn run_quit_send(ctx: &Arc<NativeCtx>) -> Result<(), String> {
    let catalog: CatalogOfTheMoment = Arc::new(production_catalog);
    // The thread ends by itself; nothing waits on it.
    let _ = request_quit(
        &ctx.quit_flight,
        Arc::clone(&ctx.host),
        Arc::clone(&ctx.quit_reads),
        catalog,
        "in-app Quit",
    );
    Ok(())
}

/// Reads that find nothing running, for a [`NativeCtx`] a test builds: a quit over them asks nothing and ends nothing.
#[cfg(test)]
pub(crate) struct IdleQuitReads;

#[cfg(test)]
impl QuitReads for IdleQuitReads {
    fn downloads_running(&self) -> Result<Value, String> {
        Ok(json!(false))
    }
    fn bridge_hosting(&self) -> Result<Value, String> {
        Ok(json!(false))
    }
    fn games_running(&self) -> Result<Value, String> {
        Ok(json!(false))
    }
    fn running_games(&self) -> Result<Value, String> {
        Ok(json!([]))
    }
    fn game_title(&self, _runner: &str, _key: &str) -> Result<Value, String> {
        Ok(Value::Null)
    }
    fn mark_quitting(&self) -> Result<(), String> {
        Ok(())
    }
    fn stop_games(&self, _games: &[(String, String)]) -> Result<u32, String> {
        Ok(0)
    }
    fn kill_tracked(&self) -> Result<u32, String> {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Condvar, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    /// A host that records each operation, answers the dialog as told, and can hold the dialog open until released.
    struct FakeHost {
        log: Log,
        dialogs: Mutex<Vec<Value>>,
        answer: Value,
        hold: Option<Arc<(Mutex<bool>, Condvar)>>,
    }

    impl FakeHost {
        fn new(log: &Log, answer: Value) -> FakeHost {
            FakeHost {
                log: Arc::clone(log),
                dialogs: Mutex::new(Vec::new()),
                answer,
                hold: None,
            }
        }
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            match op {
                AppOp::DialogMessage => {
                    self.log.lock().unwrap().push("dialog".to_string());
                    self.dialogs.lock().unwrap().push(args[0].clone());
                    if let Some(hold) = &self.hold {
                        let (open, wake) = &**hold;
                        let mut released = open.lock().unwrap();
                        while !*released {
                            released = wake.wait(released).unwrap();
                        }
                    }
                    Ok(self.answer.clone())
                }
                AppOp::ExitApp => {
                    self.log.lock().unwrap().push("exit".to_string());
                    Ok(Value::Null)
                }
                _ => Err("not faked".to_string()),
            }
        }
    }

    struct FakeReads {
        log: Log,
        downloads: Result<Value, String>,
        hosting: Result<Value, String>,
        games: Result<Value, String>,
        list: Result<Value, String>,
        title: Result<Value, String>,
        work: LongWork,
    }

    impl FakeReads {
        fn idle(log: &Log) -> FakeReads {
            FakeReads {
                log: Arc::clone(log),
                downloads: Ok(json!(false)),
                hosting: Ok(json!(false)),
                games: Ok(json!(false)),
                list: Ok(json!([])),
                title: Ok(Value::Null),
                work: LongWork::default(),
            }
        }
    }

    impl QuitReads for FakeReads {
        fn long_work(&self) -> LongWork {
            self.work
        }
        fn downloads_running(&self) -> Result<Value, String> {
            self.downloads.clone()
        }
        fn bridge_hosting(&self) -> Result<Value, String> {
            self.hosting.clone()
        }
        fn games_running(&self) -> Result<Value, String> {
            self.games.clone()
        }
        fn running_games(&self) -> Result<Value, String> {
            self.list.clone()
        }
        fn game_title(&self, _runner: &str, _key: &str) -> Result<Value, String> {
            self.title.clone()
        }
        fn mark_quitting(&self) -> Result<(), String> {
            self.log.lock().unwrap().push("mark-quitting".to_string());
            Ok(())
        }
        fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
            self.log
                .lock()
                .unwrap()
                .push(format!("stop {}", games.len()));
            Ok(u32::try_from(games.len()).unwrap_or(u32::MAX))
        }
        fn kill_tracked(&self) -> Result<u32, String> {
            self.log.lock().unwrap().push("kill".to_string());
            Ok(1)
        }
    }

    fn empty_catalog() -> CatalogOfTheMoment {
        Arc::new(|| Arc::new(Catalog::default()))
    }

    fn run_one(host: Arc<FakeHost>, reads: FakeReads) {
        let flight = Arc::new(QuitFlight::new());
        let handle = request_quit(&flight, host, Arc::new(reads), empty_catalog(), "test")
            .expect("a quit starts");
        handle.join().expect("the quit thread ends cleanly");
    }

    #[test]
    fn sidecar_absent_quit_exits_without_a_prompt_when_nothing_runs() {
        let log: Log = Default::default();
        let host = Arc::new(FakeHost::new(&log, json!(1)));
        run_one(Arc::clone(&host), FakeReads::idle(&log));
        assert_eq!(*log.lock().unwrap(), vec!["exit"]);
        assert!(host.dialogs.lock().unwrap().is_empty());
    }

    #[test]
    fn sidecar_absent_quit_asks_once_and_ends_everything_on_yes() {
        let log: Log = Default::default();
        let host = Arc::new(FakeHost::new(&log, json!(1)));
        let mut reads = FakeReads::idle(&log);
        reads.downloads = Ok(json!(true));
        reads.games = Ok(json!(true));
        reads.list = Ok(json!([{ "runner": "gog", "key": "tj" }]));
        reads.title = Ok(json!("Tom & Jerry"));
        run_one(Arc::clone(&host), reads);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["dialog", "mark-quitting", "stop 1", "kill", "exit"]
        );
        let dialogs = host.dialogs.lock().unwrap();
        assert_eq!(dialogs.len(), 1);
        let shown = &dialogs[0];
        assert_eq!(shown["buttons"], json!(["No", "Yes"]));
        assert_eq!(shown["title"], json!("Exit"));
        let message = shown["message"].as_str().unwrap();
        assert!(
            message.contains("Tom & Jerry is running."),
            "the title shows as typed, never escaped: {message}"
        );
        assert!(
            message.contains(
                "A download is in progress. It will pick up where it left off next time."
            ),
            "the D-01 download sentence: {message}"
        );
        assert!(message.ends_with("Quit anyway?"), "{message}");
    }

    #[test]
    fn sidecar_absent_quit_stays_on_no_and_on_dismissal() {
        for answer in [json!(0), Value::Null, json!(2), json!("1")] {
            let log: Log = Default::default();
            let host = Arc::new(FakeHost::new(&log, answer.clone()));
            let mut reads = FakeReads::idle(&log);
            reads.downloads = Ok(json!(true));
            run_one(host, reads);
            assert_eq!(
                *log.lock().unwrap(),
                vec!["dialog"],
                "answer {answer} must neither kill nor exit"
            );
        }
    }

    #[test]
    fn sidecar_absent_quit_fails_closed_on_a_failed_read() {
        for broken in 0..3 {
            let log: Log = Default::default();
            let host = Arc::new(FakeHost::new(&log, json!(0)));
            let mut reads = FakeReads::idle(&log);
            match broken {
                0 => reads.downloads = Err("downloads_is_running:not-ready".into()),
                1 => reads.hosting = Err("steambridge:not-ready".into()),
                _ => reads.games = Err("launch_games_running:not-ready".into()),
            }
            run_one(Arc::clone(&host), reads);
            assert_eq!(host.dialogs.lock().unwrap().len(), 1, "read {broken}");
            assert_eq!(*log.lock().unwrap(), vec!["dialog"]);
        }
    }

    const MOVING: LongWork = LongWork {
        moving: true,
        uninstalling: false,
        other: false,
    };
    const UNINSTALLING: LongWork = LongWork {
        moving: false,
        uninstalling: true,
        other: false,
    };
    const OTHER_WORK: LongWork = LongWork {
        moving: false,
        uninstalling: false,
        other: true,
    };

    fn working(log: &Log, work: LongWork) -> FakeReads {
        let mut reads = FakeReads::idle(log);
        reads.work = work;
        reads
    }

    #[test]
    fn a_quit_asks_about_a_move_and_an_uninstall() {
        for (work, sentence) in [
            (MOVING, "A game is being moved."),
            (UNINSTALLING, "A game is being uninstalled."),
        ] {
            let log: Log = Default::default();
            let host = Arc::new(FakeHost::new(&log, json!(0)));
            run_one(Arc::clone(&host), working(&log, work));
            assert_eq!(*log.lock().unwrap(), vec!["dialog"], "{sentence}");
            let message = host.dialogs.lock().unwrap()[0]["message"].clone();
            assert!(message.as_str().unwrap().contains(sentence), "{message}");

            let log: Log = Default::default();
            let host = Arc::new(FakeHost::new(&log, json!(1)));
            run_one(host, working(&log, work));
            assert_eq!(
                *log.lock().unwrap(),
                vec!["dialog", "mark-quitting", "kill", "exit"],
                "{sentence}"
            );
        }
    }

    #[test]
    fn a_quit_asks_nothing_about_other_work_alone() {
        let log: Log = Default::default();
        let host = Arc::new(FakeHost::new(&log, json!(0)));
        run_one(Arc::clone(&host), working(&log, OTHER_WORK));
        assert_eq!(*log.lock().unwrap(), vec!["exit"]);
        assert!(host.dialogs.lock().unwrap().is_empty());
    }

    #[test]
    fn an_update_asks_about_a_move_an_uninstall_and_other_work() {
        for (work, sentence) in [
            (MOVING, "A game is being moved."),
            (UNINSTALLING, "A game is being uninstalled."),
            (OTHER_WORK, "A task such as a Wine download"),
        ] {
            let log: Log = Default::default();
            let host = Arc::new(FakeHost::new(&log, json!(0)));
            let (_teardown, ended) = end_work_for_update(
                &Arc::new(QuitFlight::new()),
                Arc::clone(&host) as Arc<dyn NativeHost>,
                Arc::new(working(&log, work)),
                empty_catalog(),
            )
            .expect("the question is asked");
            assert_eq!(ended, WorkEnded::Stayed, "{sentence}");
            assert_eq!(*log.lock().unwrap(), vec!["dialog"], "{sentence}");
            let message = host.dialogs.lock().unwrap()[0]["message"].clone();
            assert!(message.as_str().unwrap().contains(sentence), "{message}");
        }
    }

    #[test]
    fn each_long_task_is_read_from_its_registrant() {
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        // Short reads hold `wine` too, so it must not count as a task of its own.
        let _short = [
            shutdown.register("wine"),
            shutdown.register("game-runner-op"),
        ];
        assert_eq!(long_work(&shutdown.held()), LongWork::default());
        for (name, work) in [
            ("app-move", MOVING),
            ("app-uninstall", UNINSTALLING),
            ("app-import", OTHER_WORK),
            ("app-repair", OTHER_WORK),
        ] {
            let _task = shutdown.register(name);
            assert_eq!(long_work(&shutdown.held()), work, "{name}");
        }
        assert_eq!(long_work(&shutdown.held()), LongWork::default());
    }

    #[test]
    fn a_failed_dialog_stays_and_clears_the_flight() {
        struct BrokenDialog;
        impl NativeHost for BrokenDialog {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let log: Log = Default::default();
        let mut reads = FakeReads::idle(&log);
        reads.downloads = Ok(json!(true));
        let flight = Arc::new(QuitFlight::new());
        request_quit(
            &flight,
            Arc::new(BrokenDialog),
            Arc::new(reads),
            empty_catalog(),
            "test",
        )
        .unwrap()
        .join()
        .unwrap();
        assert!(log.lock().unwrap().is_empty(), "nothing ended");
        assert!(flight.try_begin(), "a later gesture can ask again");
    }

    #[test]
    fn a_second_quit_while_the_prompt_is_open_is_dropped() {
        let log: Log = Default::default();
        let hold = Arc::new((Mutex::new(false), Condvar::new()));
        let mut host = FakeHost::new(&log, json!(0));
        host.hold = Some(Arc::clone(&hold));
        let host = Arc::new(host);
        let flight = Arc::new(QuitFlight::new());
        let make_reads = || {
            let mut reads = FakeReads::idle(&log);
            reads.downloads = Ok(json!(true));
            Arc::new(reads)
        };
        let first = request_quit(
            &flight,
            host.clone(),
            make_reads(),
            empty_catalog(),
            "tray Quit",
        )
        .expect("the first quit starts");
        // Wait until the first prompt is really open.
        while host.dialogs.lock().unwrap().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        let second = request_quit(
            &flight,
            host.clone(),
            make_reads(),
            empty_catalog(),
            "Cmd+Q",
        );
        assert!(second.is_none(), "the second gesture is dropped");
        {
            let (open, wake) = &*hold;
            *open.lock().unwrap() = true;
            wake.notify_all();
        }
        first.join().unwrap();
        assert_eq!(host.dialogs.lock().unwrap().len(), 1, "one prompt only");
        // Answered No: the flight is free again.
        assert!(flight.try_begin());
    }

    /// The production merge over a fake tracked read and a registry the test fills: what [`DispatchQuitReads`] does with the
    /// launch watches' answer.
    struct FollowedReads {
        tracked: FakeReads,
        registry: gamelib_steamlaunch::watch::WatchRegistry,
    }

    impl QuitReads for FollowedReads {
        fn downloads_running(&self) -> Result<Value, String> {
            self.tracked.downloads_running()
        }
        fn bridge_hosting(&self) -> Result<Value, String> {
            self.tracked.bridge_hosting()
        }
        fn games_running(&self) -> Result<Value, String> {
            merge_games_running(
                self.tracked.games_running(),
                &self.registry.playing_app_ids(|| Ok("0".to_string())),
            )
        }
        fn running_games(&self) -> Result<Value, String> {
            merge_running_games(
                self.tracked.running_games(),
                &self.registry.playing_app_ids(|| Ok("0".to_string())),
            )
        }
        fn game_title(&self, runner: &str, key: &str) -> Result<Value, String> {
            self.tracked.game_title(runner, key)
        }
        fn mark_quitting(&self) -> Result<(), String> {
            self.tracked.mark_quitting()
        }
        fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
            self.tracked.stop_games(games)
        }
        fn kill_tracked(&self) -> Result<u32, String> {
            self.tracked.kill_tracked()
        }
    }

    fn followed(tracked: FakeReads, playing: &[&str]) -> FollowedReads {
        let registry = gamelib_steamlaunch::watch::WatchRegistry::new();
        for app_id in playing {
            registry.insert(app_id, gamelib_steamlaunch::watch::WatchHandle::playing(0));
        }
        FollowedReads { tracked, registry }
    }

    /// The one box a quit over `reads` shows, answered No.
    fn box_message(reads: FollowedReads) -> Option<String> {
        let log: Log = Default::default();
        let host = Arc::new(FakeHost::new(&log, json!(0)));
        let flight = Arc::new(QuitFlight::new());
        request_quit(
            &flight,
            host.clone(),
            Arc::new(reads),
            empty_catalog(),
            "test",
        )
        .expect("a quit starts")
        .join()
        .expect("the quit thread ends cleanly");
        let dialogs = host.dialogs.lock().unwrap();
        dialogs
            .first()
            .map(|shown| shown["message"].as_str().unwrap().to_string())
    }

    #[test]
    fn a_followed_steam_game_beside_a_tracked_game_says_several() {
        // The re-check's case: World of Goo through Steam, a Legendary game beside it, the bridge hosting nothing.
        let log: Log = Default::default();
        let mut tracked = FakeReads::idle(&log);
        tracked.games = Ok(json!(true));
        tracked.list = Ok(json!([{ "runner": "legendary", "key": "Quail" }]));
        tracked.title = Ok(json!("Quail"));
        let message = box_message(followed(tracked, &["22000"])).expect("the box is asked");
        assert!(
            message.starts_with("Several games are running. Quitting GameLib closes them."),
            "{message}"
        );
    }

    #[test]
    fn a_followed_steam_game_alone_is_named_by_its_title() {
        let log: Log = Default::default();
        let mut tracked = FakeReads::idle(&log);
        tracked.title = Ok(json!("World of Goo"));
        let message = box_message(followed(tracked, &["22000"])).expect("the box is asked");
        assert!(
            message.starts_with("World of Goo is running. Quitting GameLib closes it."),
            "{message}"
        );
    }

    #[test]
    fn a_watch_not_yet_playing_cancelled_or_finished_asks_nothing() {
        let log: Log = Default::default();
        let reads = followed(FakeReads::idle(&log), &[]);
        let waiting = gamelib_steamlaunch::watch::WatchHandle::new();
        reads.registry.insert("1", waiting);
        let cancelled = gamelib_steamlaunch::watch::WatchHandle::playing(0);
        cancelled.token().cancel();
        reads.registry.insert("2", cancelled);
        assert_eq!(box_message(reads), None);
    }

    #[test]
    fn a_followed_game_and_the_same_game_tracked_directly_are_one_titled_game() {
        let log: Log = Default::default();
        let mut tracked = FakeReads::idle(&log);
        tracked.games = Ok(json!(true));
        tracked.list = Ok(json!([{ "runner": "steam-direct", "key": "22000" }]));
        tracked.title = Ok(json!("World of Goo"));
        let message = box_message(followed(tracked, &["22000"])).expect("the box is asked");
        assert!(
            message.starts_with("World of Goo is running. Quitting GameLib closes it."),
            "{message}"
        );
    }

    #[test]
    fn the_merge_fails_closed_and_leaves_a_malformed_list_alone() {
        let ids = ["22000".to_string()];
        assert_eq!(
            merge_games_running(Err("down".into()), &ids),
            Err("down".to_string())
        );
        assert_eq!(
            merge_running_games(Err("down".into()), &ids),
            Err("down".to_string())
        );
        assert_eq!(merge_games_running(Ok(json!(false)), &[]), Ok(json!(false)));
        assert_eq!(merge_games_running(Ok(json!(false)), &ids), Ok(json!(true)));
        assert_eq!(merge_running_games(Ok(json!({})), &ids), Ok(json!({})));
        // The same game is listed once.
        let twice = json!([{ "runner": "steam", "key": "22000" }]);
        assert_eq!(merge_running_games(Ok(twice.clone()), &ids), Ok(twice));
    }

    #[test]
    fn the_bridge_hosting_reply_asks_unless_it_says_none() {
        assert!(!hosting_from_reply(&json!({ "hosting": false })));
        assert!(hosting_from_reply(&json!({ "hosting": true })));
        assert!(hosting_from_reply(&json!({})));
        assert!(hosting_from_reply(&json!("no")));
        assert!(hosting_from_reply(&Value::Null));
    }

    #[test]
    fn only_the_yes_index_quits() {
        assert_eq!(answer_from_box(&json!(1)), QuitAnswer::QuitAndEnd);
        for other in [json!(0), json!(2), Value::Null, json!("1"), json!(true)] {
            assert_eq!(answer_from_box(&other), QuitAnswer::Stay, "{other}");
        }
    }

    #[test]
    fn the_quit_path_never_names_the_sidecar_state() {
        let source = include_str!("quit_native.rs");
        let needle = ["Sidecar", "State"].concat();
        let (production, _) = source.split_once("#[cfg(test)]").unwrap();
        assert!(!production.contains(&needle));
        // The whole file, test text included, is checked by the acceptance grep; the split only keeps this assert from
        // matching its own needle.
        assert_eq!(source.matches(&needle).count(), 0);
    }
}
