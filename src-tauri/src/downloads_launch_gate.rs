//! The update check in front of a bridged Steam launch (Phase 74 D-04..D-07; in Rust since 93-19, over the Rust queue).
//!
//! `steamlaunch_play` calls [`gate_bridge_launch`] before it runs the play op and answers "not launched" on
//! [`GateVerdict::Stop`]. The gate asks only for a bridge route, read without the Steam bottle or the CrossOver
//! pre-flight (97.3 review WR-63), and only for a Play that no earlier Play of the app is already past (WR-62). The
//! per-game Launch without Steam setting is no exception (WR-61): `steamlaunch_play` falls back to the bridge head when
//! the direct verdict does not apply, and a direct bridge launch runs the same bits an update replaces. The
//! decision and the ack are the install crate's (`steaminstall_update_prompt_plan` and `_answer`, run in process) over
//! three facts read here: whether an update of the app is in flight, whether one is queued and whether the queue is
//! running. This module shows the notice or the three-button question the plan names and, on "Update now", queues the
//! update.
//!
//! Button 0 is Play anyway, so a dismissal or any unexpected response launches the build installed and queues nothing.
//! Every failure of the gate itself (a read, a reply it does not know, a refused enqueue, a panic) launches: Play never
//! hangs on it. The one exception is a gate whose session was cancelled (sidecar EOF or exit), which stops, because
//! nobody is left to launch for.
//!
//! Lifetime: the gate is tracked by the launch op registry for as long as it runs, and the question races that session's
//! token, so an exit or a sidecar EOF with the dialog open ends it. It starts no thread, timer or process of its own
//! (the dialog's thread is `launch_dispatch`'s).
//!
//! Secret hygiene: nothing here logs a path, a title or an argument beyond the numeric appId.

use super::*;

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Condvar, Mutex, MutexGuard};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element;
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_steamlaunch::ctx::Installed;
use gamelib_steamlaunch::ops::{OpRegistry, Request};
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::route;
use gamelib_store::json::Json;
use serde_json::{json, Map};

/// What the gate says about one Play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateVerdict {
    /// Run the play op.
    Launch,
    /// Do not launch: a notice was shown, the update was queued, or the session ended.
    Stop,
}

/// What the queue and the native in-flight table say about one app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Facts {
    /// A download or update of the app is running now.
    in_flight: bool,
    /// The queue holds an update element for the app.
    queued_update: bool,
    /// The queue's state is `running`.
    queue_running: bool,
}

/// [`Facts`] from the queue's published `{ elements, state }` and the native table's answer for the app. The queue's run
/// is the head of a running queue, and it is the app's when the head is that Steam app.
fn facts_from(info: &Value, app_id: &str, native_live: bool) -> Facts {
    let elements = info
        .get("elements")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let text = |element: &Value, pointer: &str| {
        element
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let is_app = |element: &Value| text(element, "/params/appName").as_deref() == Some(app_id);
    let queue_running = info.get("state").and_then(Value::as_str) == Some("running");
    let queue_run = queue_running
        && elements.first().is_some_and(|head| {
            is_app(head) && text(head, "/params/runner").as_deref() == Some("steam")
        });
    Facts {
        in_flight: native_live || queue_run,
        queued_update: elements
            .iter()
            .any(|e| is_app(e) && text(e, "/type").as_deref() == Some("update")),
        queue_running,
    }
}

/// What the gate asks of the shell. [`ShellPorts`] is production; a test scripts it.
trait GatePorts {
    /// Whether this Play is gated at all: whether it takes the bridge route.
    fn applies(&self, app_id: &str) -> Result<bool, String>;
    fn facts(&self, app_id: &str) -> Result<Facts, String>;
    /// `steaminstall_update_prompt_plan`.
    fn plan(&self, args: Value) -> Result<Value, String>;
    /// `steaminstall_update_prompt_answer`.
    fn answer(&self, args: Value) -> Result<Value, String>;
    /// The index of the button the user clicked, `None` for a dismissal.
    fn ask(&self, title: &str, message: &str, buttons: &[String]) -> Option<usize>;
    fn label(&self, key: &str, default: &str) -> String;
    fn notify(&self, title: &str, body: &str);
    /// The Steam library's entry for the app.
    fn game_info(&self, app_id: &str) -> Option<Value>;
    fn enqueue(&self, element: Value) -> Result<(), String>;
    fn now_ms(&self) -> u64;
    /// The session this Play runs against ended.
    fn cancelled(&self) -> bool;
}

/// The question's buttons, in order, as catalog key and default text. The order is the answer: index 0 is Play anyway.
const BUTTONS: [(&str, &str); 3] = [
    ("gamelib:steam.update.prompt.playAnyway", "Play anyway"),
    ("gamelib:steam.update.prompt.updateNow", "Update now"),
    (
        "gamelib:steam.update.prompt.dontAskAgain",
        "Don't ask again for this build",
    ),
];

fn answer_word(button: Option<usize>) -> &'static str {
    match button {
        Some(1) => "update-now",
        Some(2) => "dont-ask-again",
        _ => "play-anyway",
    }
}

fn field<'a>(reply: &'a Value, key: &str) -> Result<&'a str, String> {
    reply
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the reply has no {key}"))
}

/// One gated Play, from the facts to the verdict (the TS `gateBridgeLaunchOnUpdate`). An `Err` is a gate failure.
fn decide(ports: &dyn GatePorts, app_id: &str) -> Result<GateVerdict, String> {
    let facts = ports.facts(app_id)?;
    let plan = ports.plan(json!({
        "appId": app_id,
        "inFlight": facts.in_flight,
        "queuedUpdate": facts.queued_update,
        "queueRunning": facts.queue_running,
    }))?;
    match plan.get("kind").and_then(Value::as_str) {
        Some("abort-notice") => {
            ports.notify(field(&plan, "title")?, field(&plan, "body")?);
            return Ok(GateVerdict::Stop);
        }
        Some("ask") => {}
        _ => return Ok(GateVerdict::Launch),
    }
    let buttons: Vec<String> = BUTTONS
        .iter()
        .map(|(key, default)| ports.label(key, default))
        .collect();
    let target_build = field(&plan, "targetBuild")?;
    let button = ports.ask(field(&plan, "title")?, field(&plan, "message")?, &buttons);
    if ports.cancelled() {
        return Ok(GateVerdict::Stop);
    }
    let reply = ports.answer(json!({
        "appId": app_id,
        "targetBuild": target_build,
        "answer": answer_word(button),
    }))?;
    if reply.get("kind").and_then(Value::as_str) != Some("queue-update") {
        return Ok(GateVerdict::Launch);
    }
    let Some(info) = ports.game_info(app_id) else {
        return Err("no library entry, cannot queue the update".to_string());
    };
    shell_log(&format!(
        "SteamGame: queueing update for appId {app_id} from the launch prompt"
    ));
    let update = element::build_update_element(&Json::from(info), app_id, false, ports.now_ms());
    ports.enqueue(update.to_value())?;
    Ok(GateVerdict::Stop)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One gate in flight: the verdict its joiners wait for.
#[derive(Default)]
struct Flight {
    verdict: Mutex<Option<GateVerdict>>,
    settled: Condvar,
}

/// The gates in flight, by appId. A second Play while the first one's question is open joins it: one question, one
/// answer for both. The key is gone once the gate has settled.
#[derive(Default)]
struct Joins {
    by_app: Mutex<HashMap<String, Arc<Flight>>>,
}

/// Held by the Play that runs the gate. Dropping it settles the flight, so a joiner is answered however the gate ended.
struct Lead<'a> {
    joins: &'a Joins,
    app_id: &'a str,
    flight: Arc<Flight>,
    verdict: GateVerdict,
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        locked(&self.joins.by_app).remove(self.app_id);
        *locked(&self.flight.verdict) = Some(self.verdict);
        self.flight.settled.notify_all();
    }
}

impl Joins {
    fn run(&self, app_id: &str, gate: impl FnOnce() -> GateVerdict) -> GateVerdict {
        let (flight, leads) = {
            let mut by_app = locked(&self.by_app);
            match by_app.get(app_id) {
                Some(flight) => (Arc::clone(flight), false),
                None => {
                    let flight = Arc::new(Flight::default());
                    by_app.insert(app_id.to_string(), Arc::clone(&flight));
                    (flight, true)
                }
            }
        };
        if !leads {
            let mut verdict = locked(&flight.verdict);
            loop {
                if let Some(settled) = *verdict {
                    return settled;
                }
                verdict = flight
                    .settled
                    .wait(verdict)
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
        let mut lead = Lead {
            joins: self,
            app_id,
            flight,
            verdict: GateVerdict::Launch,
        };
        lead.verdict = gate();
        lead.verdict
    }
}

/// The apps whose leading Play is past its gate and has not answered yet (97.3 review WR-62). A later press joins that
/// Play's Steam flight inside the play op, so it must not be asked about an update of the game that is launching.
#[derive(Default)]
pub(crate) struct Plays {
    ids: Mutex<HashSet<String>>,
}

impl Plays {
    fn contains(&self, app_id: &str) -> bool {
        locked(&self.ids).contains(app_id)
    }

    /// Marks `app_id` until the answer is dropped, a rejected or panicking Play included. `None`: another press leads.
    fn lead<'a>(&'a self, app_id: &'a str) -> Option<Leading<'a>> {
        // `then`, never `then_some`: an eagerly built guard would be dropped on a refused insert while the lock is still
        // held, deadlocking on it and removing the leader's mark.
        let inserted = locked(&self.ids).insert(app_id.to_string());
        inserted.then(|| Leading {
            plays: self,
            app_id,
        })
    }
}

struct Leading<'a> {
    plays: &'a Plays,
    app_id: &'a str,
}

impl Drop for Leading<'_> {
    fn drop(&mut self) {
        locked(&self.plays.ids).remove(self.app_id);
    }
}

/// The process's Plays in flight.
fn plays() -> &'static Plays {
    static PLAYS: OnceLock<Plays> = OnceLock::new();
    PLAYS.get_or_init(Plays::default)
}

/// The gate over `ports`: skipped when it does not apply or a Play of the app is already past it, joined per app, and
/// `Launch` for any failure or panic.
fn gate_with(joins: &Joins, plays: &Plays, ports: &dyn GatePorts, app_id: &str) -> GateVerdict {
    let failed = |why: &str| {
        shell_log(&format!(
            "SteamGame: pre-launch update check failed for appId {app_id}, launching: {why}"
        ));
        GateVerdict::Launch
    };
    match catch_unwind(AssertUnwindSafe(|| ports.applies(app_id))) {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return GateVerdict::Launch,
        Ok(Err(why)) => return failed(&why),
        Err(_) => return failed("panic"),
    }
    // Another press got past its gate while this one read the route: this one only joins that Play.
    if plays.contains(app_id) {
        return GateVerdict::Launch;
    }
    joins.run(app_id, || {
        match catch_unwind(AssertUnwindSafe(|| decide(ports, app_id))) {
            Ok(Ok(verdict)) => verdict,
            Ok(Err(why)) => failed(&why),
            Err(_) => failed("panic"),
        }
    })
}

/// Waits for the user's answer to one question, or for `session` to end, which is a dismissal. Call on a thread with no
/// tokio runtime of its own (a `rustInvoke` arm's worker).
fn ask_until_cancelled(
    dialogs: &dyn LaunchDialogs,
    session: &Shutdown,
    title: &str,
    message: &str,
    buttons: &[String],
) -> Option<usize> {
    let token = session.token();
    if token.is_cancelled() {
        return None;
    }
    let answer = dialogs.ask(title, message, buttons);
    tauri::async_runtime::block_on(async move {
        tokio::select! {
            biased;
            _ = token.cancelled() => None,
            answer = answer => answer,
        }
    })
}

/// [`GatePorts`] over the installed launch path, the steaminstall ops, the download manager and the funnel's dialogs.
struct ShellPorts<'a> {
    installed: &'a Installed,
    ctx: LaunchCtx,
    session: Shutdown,
}

impl GatePorts for ShellPorts<'_> {
    fn applies(&self, app_id: &str) -> Result<bool, String> {
        Ok(route::launches_on_bridge(
            &self.ctx,
            &self.installed.hosts.route,
            app_id,
        ))
    }

    fn facts(&self, app_id: &str) -> Result<Facts, String> {
        let info = downloads_dispatch::rpc_downloads_info(&[])?;
        let native_live = gamelib_steamlib::dispatch::facade::current()
            .is_some_and(|owner| owner.native_in_flight_live(app_id));
        Ok(facts_from(&info, app_id, native_live))
    }

    fn plan(&self, args: Value) -> Result<Value, String> {
        steaminstall_dispatch::rpc_steaminstall_update_prompt_plan(&[args])
    }

    fn answer(&self, args: Value) -> Result<Value, String> {
        steaminstall_dispatch::rpc_steaminstall_update_prompt_answer(&[args])
    }

    fn ask(&self, title: &str, message: &str, buttons: &[String]) -> Option<usize> {
        let dialogs = launch_dispatch::launch_ctx()?.dialogs.as_ref()?;
        ask_until_cancelled(dialogs.as_ref(), &self.session, title, message, buttons)
    }

    fn label(&self, key: &str, default: &str) -> String {
        self.ctx.catalog.t_unescaped(key, default, &Map::new())
    }

    fn notify(&self, title: &str, body: &str) {
        if self.ctx.notifier.show(title, body).is_err() {
            shell_log("SteamGame: the pre-launch update notice was not delivered");
        }
    }

    fn game_info(&self, app_id: &str) -> Option<Value> {
        self.ctx.owner.entry(app_id)
    }

    fn enqueue(&self, element: Value) -> Result<(), String> {
        enqueue_update(element, downloads_dispatch::rpc_downloads_enqueue)
    }

    fn now_ms(&self) -> u64 {
        self.ctx.clock.now_ms()
    }

    fn cancelled(&self) -> bool {
        self.session.token().is_cancelled()
    }
}

/// Hands `element` to the `downloads_enqueue` arm, whose one argument is the element itself.
fn enqueue_update(
    element: Value,
    enqueue: impl FnOnce(&[Value]) -> Result<Value, String>,
) -> Result<(), String> {
    enqueue(&[element]).map(|_| ())
}

/// The process's gates in flight.
fn joins() -> &'static Joins {
    static JOINS: OnceLock<Joins> = OnceLock::new();
    JOINS.get_or_init(Joins::default)
}

/// The update check for one Play of `app_id`, tracked by `registry`. Blocks for as long as the question is open.
///
/// Before the launch path is installed, and once `registry` is closed, there is nothing to gate with and it answers
/// [`GateVerdict::Launch`]: the play op that follows refuses on its own.
pub(crate) fn gate_bridge_launch(registry: &OpRegistry, app_id: &str) -> GateVerdict {
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return GateVerdict::Launch;
    };
    let Ok(tracked) = registry.begin("steamlaunch_play") else {
        return GateVerdict::Launch;
    };
    let ports = ShellPorts {
        installed: &installed,
        ctx: installed.bind(tracked.session()),
        session: tracked.session().clone(),
    };
    gate_with(joins(), plays(), &ports, app_id)
}

/// The `steamlaunch_play` arm: the gate, then `play`. A stopped gate answers not launched (`false`) and `play` never
/// runs. Arguments the op would refuse are not gated: `play` answers its own refusal.
pub(crate) fn play_behind_gate(
    args: &[Value],
    gate: impl FnOnce(&str) -> GateVerdict,
    play: impl FnOnce() -> Result<Value, String>,
) -> Result<Value, String> {
    play_behind_gate_in(plays(), args, gate, play)
}

fn play_behind_gate_in(
    plays: &Plays,
    args: &[Value],
    gate: impl FnOnce(&str) -> GateVerdict,
    play: impl FnOnce() -> Result<Value, String>,
) -> Result<Value, String> {
    let Ok(Request::Play { app_id }) = gamelib_steamlaunch::ops::decode("steamlaunch_play", args)
    else {
        return play();
    };
    if plays.contains(&app_id) {
        return play();
    }
    if gate(&app_id) == GateVerdict::Stop {
        return Ok(Value::Bool(false));
    }
    let _leading = plays.lead(&app_id);
    play()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// 98.2-04: a second press while one leads is refused without deadlocking, and the leader keeps its mark.
    #[test]
    fn a_refused_lead_neither_deadlocks_nor_drops_the_leaders_mark() {
        let plays = Plays::default();
        let leading = plays.lead("70").expect("the first press leads");
        assert!(plays.lead("70").is_none());
        assert!(plays.contains("70"));
        drop(leading);
        assert!(!plays.contains("70"));
    }

    const APP: &str = "70";

    /// Ports that answer from a script and record what they were asked.
    struct Scripted {
        applies: Result<bool, String>,
        facts: Result<Facts, String>,
        plan: Result<Value, String>,
        button: Option<usize>,
        game_info: Option<Value>,
        enqueue_fails: bool,
        cancelled: bool,
        /// While set, a question is left open.
        hold: AtomicBool,
        plans: Mutex<Vec<Value>>,
        answers: Mutex<Vec<Value>>,
        asked: Mutex<Vec<(String, String, Vec<String>)>>,
        notices: Mutex<Vec<(String, String)>>,
        queued: Mutex<Vec<Value>>,
        applied: AtomicUsize,
    }

    fn ask_plan() -> Value {
        json!({ "kind": "ask", "title": "Update available", "message": "Game has an update", "targetBuild": "123" })
    }

    fn entry() -> Value {
        json!({
            "runner": "steam",
            "app_name": APP,
            "art_cover": "",
            "art_square": "",
            "install": { "install_path": "/games/Game", "platform": "Windows" },
            "is_installed": true,
            "title": "Game",
            "canRunOffline": true,
        })
    }

    impl Scripted {
        fn answering(button: Option<usize>) -> Scripted {
            Scripted {
                applies: Ok(true),
                facts: Ok(Facts::default()),
                plan: Ok(ask_plan()),
                button,
                game_info: Some(entry()),
                enqueue_fails: false,
                cancelled: false,
                hold: AtomicBool::new(false),
                plans: Mutex::default(),
                answers: Mutex::default(),
                asked: Mutex::default(),
                notices: Mutex::default(),
                queued: Mutex::default(),
                applied: AtomicUsize::new(0),
            }
        }

        fn gate(&self) -> GateVerdict {
            gate_with(&Joins::default(), &Plays::default(), self, APP)
        }

        fn answer_words(&self) -> Vec<String> {
            locked(&self.answers)
                .iter()
                .map(|a| a["answer"].as_str().unwrap_or_default().to_string())
                .collect()
        }
    }

    impl GatePorts for Scripted {
        fn applies(&self, _app_id: &str) -> Result<bool, String> {
            self.applied.fetch_add(1, Ordering::SeqCst);
            self.applies.clone()
        }
        fn facts(&self, _app_id: &str) -> Result<Facts, String> {
            self.facts.clone()
        }
        fn plan(&self, args: Value) -> Result<Value, String> {
            locked(&self.plans).push(args);
            self.plan.clone()
        }
        fn answer(&self, args: Value) -> Result<Value, String> {
            let kind = match args["answer"].as_str() {
                Some("update-now") => "queue-update",
                _ => "launch",
            };
            locked(&self.answers).push(args);
            Ok(json!({ "kind": kind }))
        }
        fn ask(&self, title: &str, message: &str, buttons: &[String]) -> Option<usize> {
            locked(&self.asked).push((title.into(), message.into(), buttons.to_vec()));
            let deadline = Instant::now() + Duration::from_secs(10);
            while self.hold.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::yield_now();
            }
            self.button
        }
        fn label(&self, _key: &str, default: &str) -> String {
            default.to_string()
        }
        fn notify(&self, title: &str, body: &str) {
            locked(&self.notices).push((title.into(), body.into()));
        }
        fn game_info(&self, _app_id: &str) -> Option<Value> {
            self.game_info.clone()
        }
        fn enqueue(&self, element: Value) -> Result<(), String> {
            if self.enqueue_fails {
                return Err("downloads_enqueue:closed".to_string());
            }
            locked(&self.queued).push(element);
            Ok(())
        }
        fn now_ms(&self) -> u64 {
            42
        }
        fn cancelled(&self) -> bool {
            self.cancelled
        }
    }

    #[test]
    fn update_now_queues_one_attended_update_and_the_play_arm_answers_not_launched() {
        let ports = Scripted::answering(Some(1));
        let out = play_behind_gate_in(
            &Plays::default(),
            &[json!({ "appId": APP })],
            |app_id| gate_with(&Joins::default(), &Plays::default(), &ports, app_id),
            || panic!("the play op ran behind a stopped gate"),
        );
        assert_eq!(out, Ok(json!(false)));
        assert_eq!(
            *locked(&ports.answers),
            [json!({ "appId": APP, "targetBuild": "123", "answer": "update-now" })]
        );
        let queued = locked(&ports.queued);
        assert_eq!(
            *queued,
            [json!({
                "type": "update",
                "addToQueueTime": 42,
                "startTime": 0,
                "endTime": 0,
                "params": {
                    "appName": APP,
                    "runner": "steam",
                    "path": "/games/Game",
                    "platformToInstall": "Windows",
                    "gameInfo": entry(),
                },
            })]
        );
        assert!(
            downloads_native::valid_queue_element(&queued[0]),
            "the queue's own validator takes it"
        );
    }

    /// An installed game as a Steam Refresh assembles its library entry, every key included.
    fn library_entry() -> Value {
        json!({
            "runner": "steam",
            "app_name": APP,
            "title": "Game",
            "art_cover": "https://cdn.example/header.jpg",
            "art_square": "",
            "is_mac_native": false,
            "is_linux_native": false,
            "is_windows_native": true,
            "metacritic_score": 96,
            "is_delisted": false,
            "mac_arch": "unknown",
            "steamPlatformsCaptured": true,
            "is_installed": true,
            "install": {
                "install_path": "/games/Game",
                "install_size": "1 GiB",
                "platform": "Windows",
                "version": "123",
            },
            "extra": {
                "reqs": [],
                "about": { "description": "d", "shortDescription": "s" },
                "genres": ["Action"],
                "steamPlaytimeMinutes": 12,
                "steamLastPlayed": 1700000000,
            },
            "canRunOffline": true,
            "installable": true,
            "store_url": "https://store.steampowered.com/app/70/",
        })
    }

    /// CR-01: the element goes through the real `downloads_enqueue` arm, strict validator included.
    #[test]
    fn update_now_reaches_the_queue_through_the_enqueue_arm() {
        use gamelib_downloads::handle::{Command, DownloadsHandle, QueueSnapshot};
        let slot = OnceLock::new();
        let (handle, mut ends) = DownloadsHandle::channel(4, QueueSnapshot::default());
        assert!(slot.set(handle).is_ok());
        let update = element::build_update_element(&Json::from(library_entry()), APP, false, 42);
        enqueue_update(update.to_value(), |args| {
            downloads_dispatch::enqueue_in(&slot, args)
        })
        .expect("the arm takes the update");
        let Ok(Command::Enqueue { element }) = ends.commands.try_recv() else {
            panic!("no enqueue reached the actor");
        };
        assert_eq!(element.to_value(), update.to_value());
    }

    #[test]
    fn the_question_has_the_three_buttons_in_answer_order() {
        let ports = Scripted::answering(Some(0));
        ports.gate();
        assert_eq!(
            *locked(&ports.asked),
            [(
                "Update available".to_string(),
                "Game has an update".to_string(),
                vec![
                    "Play anyway".to_string(),
                    "Update now".to_string(),
                    "Don't ask again for this build".to_string(),
                ],
            )]
        );
    }

    #[test]
    fn play_anyway_a_dismissal_and_an_unknown_button_launch_and_queue_nothing() {
        for button in [Some(0), None, Some(7)] {
            let ports = Scripted::answering(button);
            assert_eq!(ports.gate(), GateVerdict::Launch, "{button:?}");
            assert_eq!(ports.answer_words(), ["play-anyway"], "{button:?}");
            assert!(locked(&ports.queued).is_empty(), "{button:?}");
        }
    }

    #[test]
    fn dont_ask_again_is_recorded_and_launches() {
        let ports = Scripted::answering(Some(2));
        assert_eq!(ports.gate(), GateVerdict::Launch);
        assert_eq!(ports.answer_words(), ["dont-ask-again"]);
        assert!(locked(&ports.queued).is_empty());
    }

    #[test]
    fn a_launching_gate_runs_the_play_op() {
        let out = play_behind_gate_in(
            &Plays::default(),
            &[json!({ "appId": APP })],
            |_| GateVerdict::Launch,
            || Ok(json!(true)),
        );
        assert_eq!(out, Ok(json!(true)));
    }

    #[test]
    fn arguments_the_op_refuses_are_not_gated() {
        for args in [
            json!({}),
            json!({ "appId": "x" }),
            json!({ "appId": APP, "more": 1 }),
        ] {
            let out = play_behind_gate_in(
                &Plays::default(),
                &[args],
                |_| panic!("gated"),
                || Err("steamlaunch_play:bad-args".to_string()),
            );
            assert_eq!(out.unwrap_err(), "steamlaunch_play:bad-args");
        }
    }

    #[test]
    fn an_abort_notice_notifies_and_stops_without_asking() {
        let mut ports = Scripted::answering(Some(1));
        ports.plan =
            Ok(json!({ "kind": "abort-notice", "title": "Game", "body": "Game is updating." }));
        assert_eq!(ports.gate(), GateVerdict::Stop);
        assert_eq!(
            *locked(&ports.notices),
            [("Game".to_string(), "Game is updating.".to_string())]
        );
        assert!(locked(&ports.asked).is_empty());
        assert!(locked(&ports.answers).is_empty());
        assert!(locked(&ports.queued).is_empty());
    }

    #[test]
    fn a_launch_plan_and_a_reply_the_gate_does_not_know_launch_without_asking() {
        for plan in [
            json!({ "kind": "launch" }),
            json!({ "kind": "invalid-args" }),
            json!({ "kind": "something-new" }),
            json!(null),
            json!({ "kind": "abort-notice" }),
            json!({ "kind": "ask", "title": "t", "message": "m" }),
        ] {
            let mut ports = Scripted::answering(Some(1));
            ports.plan = Ok(plan.clone());
            assert_eq!(ports.gate(), GateVerdict::Launch, "{plan}");
            assert!(locked(&ports.asked).is_empty(), "{plan}");
            assert!(locked(&ports.queued).is_empty(), "{plan}");
        }
    }

    #[test]
    fn every_gate_failure_launches() {
        let mut no_route = Scripted::answering(Some(1));
        no_route.applies = Err("preflight".to_string());
        assert_eq!(no_route.gate(), GateVerdict::Launch);

        let mut no_queue = Scripted::answering(Some(1));
        no_queue.facts = Err("downloads_info:not-ready".to_string());
        assert_eq!(no_queue.gate(), GateVerdict::Launch);
        assert!(locked(&no_queue.plans).is_empty());

        let mut no_plan = Scripted::answering(Some(1));
        no_plan.plan = Err("steaminstall:not-ready".to_string());
        assert_eq!(no_plan.gate(), GateVerdict::Launch);

        let mut no_entry = Scripted::answering(Some(1));
        no_entry.game_info = None;
        assert_eq!(no_entry.gate(), GateVerdict::Launch);
        assert!(locked(&no_entry.queued).is_empty());

        let mut refused = Scripted::answering(Some(1));
        refused.enqueue_fails = true;
        assert_eq!(refused.gate(), GateVerdict::Launch);
    }

    #[test]
    fn a_session_that_ended_during_the_question_stops_and_answers_nothing() {
        let mut ports = Scripted::answering(None);
        ports.cancelled = true;
        assert_eq!(ports.gate(), GateVerdict::Stop);
        assert!(locked(&ports.answers).is_empty());
        assert!(locked(&ports.queued).is_empty());
    }

    #[test]
    fn a_route_that_is_not_gated_reads_nothing_else() {
        let mut ports = Scripted::answering(Some(1));
        ports.applies = Ok(false);
        assert_eq!(ports.gate(), GateVerdict::Launch);
        assert!(locked(&ports.plans).is_empty());
        assert!(locked(&ports.asked).is_empty());
    }

    /// 97.3 review WR-61 and WR-63: the shell's read is the bridge-only route read. It reads no per-game setting and
    /// never the full launch route, which runs the CrossOver pre-flight.
    #[test]
    fn the_route_read_is_bridge_only_and_reads_no_launch_without_steam_setting() {
        let source = include_str!("downloads_launch_gate.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or_default();
        assert!(production.contains("route::launches_on_bridge("));
        assert!(!production.contains("route::launch_route("));
        assert!(!production.contains(".launch_without_steam("));
    }

    /// 97.3 review WR-62: only the leading Play of a single flight is asked.
    #[test]
    fn a_press_while_the_first_play_is_launching_is_not_gated() {
        let plays = Plays::default();
        let args = [json!({ "appId": APP })];
        let out = play_behind_gate_in(
            &plays,
            &args,
            |_| GateVerdict::Launch,
            || {
                let joined = play_behind_gate_in(
                    &plays,
                    &args,
                    |_| panic!("a joining press was gated"),
                    || Ok(json!(true)),
                );
                assert_eq!(joined, Ok(json!(true)));
                assert!(plays.contains(APP), "a joining press released the leader");
                Ok(json!(true))
            },
        );
        assert_eq!(out, Ok(json!(true)));
        assert!(!plays.contains(APP));
    }

    #[test]
    fn a_press_that_read_its_route_while_another_got_past_the_gate_is_not_asked() {
        let plays = Plays::default();
        let _leading = plays.lead(APP);
        let ports = Scripted::answering(Some(1));
        assert_eq!(
            gate_with(&Joins::default(), &plays, &ports, APP),
            GateVerdict::Launch
        );
        assert!(locked(&ports.asked).is_empty());
        assert!(locked(&ports.queued).is_empty());
    }

    #[test]
    fn a_play_that_rejects_or_panics_releases_the_app() {
        let plays = Plays::default();
        let args = [json!({ "appId": APP })];
        let out = play_behind_gate_in(
            &plays,
            &args,
            |_| GateVerdict::Launch,
            || Err("steamlaunch:not-ready".to_string()),
        );
        assert!(out.is_err());
        assert!(!plays.contains(APP));
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            play_behind_gate_in(&plays, &args, |_| GateVerdict::Launch, || panic!("play"))
        }));
        assert!(panicked.is_err());
        assert!(!plays.contains(APP));
    }

    #[test]
    fn the_facts_are_passed_to_the_plan() {
        let mut ports = Scripted::answering(Some(0));
        ports.facts = Ok(Facts {
            in_flight: true,
            queued_update: false,
            queue_running: true,
        });
        ports.gate();
        assert_eq!(
            *locked(&ports.plans),
            [
                json!({ "appId": APP, "inFlight": true, "queuedUpdate": false, "queueRunning": true })
            ]
        );
    }

    fn queued(kind: &str, app: &str, runner: &str) -> Value {
        json!({ "type": kind, "params": { "appName": app, "runner": runner } })
    }

    fn facts(state: &str, elements: Vec<Value>, native_live: bool) -> Facts {
        facts_from(
            &json!({ "elements": elements, "finished": [], "state": state }),
            APP,
            native_live,
        )
    }

    #[test]
    fn a_running_head_of_the_app_is_in_flight() {
        assert!(facts("running", vec![queued("update", APP, "steam")], false).in_flight);
        assert!(facts("running", vec![queued("install", APP, "steam")], false).in_flight);
    }

    #[test]
    fn a_waiting_a_paused_and_a_foreign_head_are_not_in_flight() {
        let behind = vec![
            queued("update", "80", "steam"),
            queued("update", APP, "steam"),
        ];
        assert!(!facts("running", behind, false).in_flight);
        assert!(!facts("paused", vec![queued("update", APP, "steam")], false).in_flight);
        assert!(!facts("running", vec![queued("update", APP, "gog")], false).in_flight);
        assert!(!facts("idle", vec![], false).in_flight);
    }

    #[test]
    fn a_live_native_run_is_in_flight_with_an_empty_queue() {
        assert!(facts("idle", vec![], true).in_flight);
    }

    #[test]
    fn a_queued_update_is_read_anywhere_in_the_queue_and_an_install_is_not_one() {
        let behind = vec![
            queued("update", "80", "steam"),
            queued("update", APP, "steam"),
        ];
        assert!(facts("paused", behind, false).queued_update);
        assert!(!facts("paused", vec![queued("install", APP, "steam")], false).queued_update);
        assert!(!facts("paused", vec![queued("update", "80", "steam")], false).queued_update);
    }

    #[test]
    fn queue_running_is_the_published_state() {
        assert!(facts("running", vec![], false).queue_running);
        for state in ["idle", "paused", "stopped"] {
            assert!(!facts(state, vec![], false).queue_running, "{state}");
        }
    }

    #[test]
    fn two_plays_of_one_app_run_one_gate_and_share_its_verdict() {
        let joins = Joins::default();
        let ports = Scripted::answering(Some(1));
        ports.hold.store(true, Ordering::SeqCst);
        struct Shared<'a>(&'a Scripted);
        // The scripted ports hold only `Sync` state, so both threads ask the same ones.
        let shared = Shared(&ports);
        std::thread::scope(|scope| {
            let first = scope.spawn(|| gate_with(&joins, &Plays::default(), shared.0, APP));
            let deadline = Instant::now() + Duration::from_secs(10);
            while locked(&ports.asked).is_empty() {
                assert!(Instant::now() < deadline, "the first gate never asked");
                std::thread::yield_now();
            }
            let second = scope.spawn(|| gate_with(&joins, &Plays::default(), shared.0, APP));
            // The joiner holds the flight's third reference: the map's, the leader's and its own.
            loop {
                let held = locked(&joins.by_app).get(APP).map_or(0, Arc::strong_count);
                if held >= 3 {
                    break;
                }
                assert!(Instant::now() < deadline, "the second play never joined");
                std::thread::yield_now();
            }
            ports.hold.store(false, Ordering::SeqCst);
            assert_eq!(first.join().unwrap(), GateVerdict::Stop);
            assert_eq!(second.join().unwrap(), GateVerdict::Stop);
        });
        assert_eq!(locked(&ports.asked).len(), 1);
        assert_eq!(locked(&ports.queued).len(), 1);
        assert!(locked(&joins.by_app).is_empty());
    }

    #[test]
    fn a_play_after_the_gate_settled_runs_it_again() {
        let joins = Joins::default();
        let ports = Scripted::answering(Some(0));
        gate_with(&joins, &Plays::default(), &ports, APP);
        gate_with(&joins, &Plays::default(), &ports, APP);
        assert_eq!(locked(&ports.asked).len(), 2);
    }

    #[test]
    fn a_session_that_ends_ends_an_open_question() {
        struct Never;
        impl LaunchDialogs for Never {
            fn ask(
                &self,
                _title: &str,
                _message: &str,
                _buttons: &[String],
            ) -> gamelib_core::process::BoxFuture<Option<usize>> {
                Box::pin(std::future::pending())
            }
        }
        let session = Shutdown::new();
        let token = session.token();
        std::thread::scope(|scope| {
            let asking = scope.spawn(|| ask_until_cancelled(&Never, &session, "t", "m", &[]));
            token.cancel();
            assert_eq!(asking.join().unwrap(), None);
        });
    }
}
