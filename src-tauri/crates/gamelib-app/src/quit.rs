//! The quit decision (98.4-03, D-01 to D-03): what `quitHandler.ts` `handleExit` decided, as pure logic over ports. Pinned to
//! `tests/fixtures/golden/quit/`, recorded from the real TypeScript, plus the named differences in `quit/deltas.json`.
//!
//! [`run`] reads what quitting would end (a download, a bridge-hosted game, a running game, and the long tasks of
//! [`LongWork`]: a move, an uninstall and, for an update, any other), asks once if anything is busy, and
//! on "quit and end" marks the download queue as quitting first, then stops each running game the way pressing Stop on it does
//! (98.5-19: the tracked kill alone left a Windows game's wine processes running; 98.5-32: a Steam game GameLib launched is one
//! of them, and the box names it), then sweeps the tracked runs, then exits.
//! Every read fails
//! closed (T-98.4-07): a failed or unreadable answer counts as busy, so a broken read can never skip the prompt and end a
//! running game or download silently. The answer is a named [`QuitAnswer`], never a button index; a dismissal is `Stay`.
//!
//! This module shows nothing and ends nothing itself: every effect is a request to a [`QuitPorts`] method (the stops are the
//! launch crates' own Stop path), and the sentences
//! are [`Text`] keys the shell renders plain (never HTML-escaped: a title like `Tom & Jerry` stays as typed) and joins with
//! one space.

use serde_json::Value;

use crate::links::Text;

/// The five library runners: the only runners a title is looked up for.
const LIBRARY_RUNNERS: [&str; 5] = ["gog", "legendary", "nile", "sideload", "steam"];

/// What the person chose. A dismissal (Escape, closing the window) and a dialog that could not be shown are `Stay`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitAnswer {
    Stay,
    QuitAndEnd,
}

/// The quit dialog: one title, sentences to join with a space, and two buttons (stay first, so the safe answer is the
/// dismissal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuitPrompt {
    pub title: Text,
    pub message: Vec<Text>,
    /// `[stay, quit]`.
    pub buttons: [Text; 2],
    /// The button a dismissal stands for: stay.
    pub cancel_id: u8,
}

/// The long tasks the download queue and the game registry do not hold, which ending the app would cut off. A move and an
/// uninstall each have a sentence of their own in the box.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LongWork {
    /// A game is being moved to another folder.
    pub moving: bool,
    /// A game is being uninstalled.
    pub uninstalling: bool,
    /// Any other long task: a Wine download, an import, a repair.
    pub other: bool,
}

impl LongWork {
    fn any(self) -> bool {
        self.moving || self.uninstalling || self.other
    }
}

/// What the quit asks of the outside. Each call may block: the shell runs a quit on a thread of its own.
pub trait QuitPorts {
    /// Whether the download queue is running a download. Any answer but `false` counts as running; a failure too.
    fn downloads_running(&self) -> Result<Value, String>;

    /// Whether a hosted bridged game is running. Any answer but `false` counts as hosting; a failure too.
    fn bridge_hosting(&self) -> Result<Value, String>;

    /// Whether the running-game registry holds a game. A truthy answer counts as running; a failure too.
    fn games_running(&self) -> Result<Value, String>;

    /// The raw running-game list (`[{ runner, key }]`), read only after the registry answered that a game runs.
    fn running_games(&self) -> Result<Value, String>;

    /// The long tasks running that the download queue and the game registry do not hold. None unless the caller says it
    /// asks about such work.
    fn long_work(&self) -> LongWork {
        LongWork::default()
    }

    /// The library's title for one game, with no app-name fallback.
    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String>;

    /// Shows the dialog. A dismissal answers `Stay`.
    fn ask(&self, prompt: &QuitPrompt) -> Result<QuitAnswer, String>;

    /// Tells the download queue the app is quitting, before anything is ended, so a run the quit ends is recorded as an
    /// interruption and not as a finished download.
    fn mark_quitting(&self) -> Result<(), String>;

    /// Ends each `(runner, key)` game the way pressing Stop on it does (the store's tracked kill and, for a Windows game, its
    /// wine shutdown); answers how many were stopped. The runners are the library's: never `wine` (read as `sideload`) and
    /// never `steam-direct` (read as `steam`). A `steam` pair is a game GameLib launched through Steam and follows: its own
    /// processes are asked to close and a survivor is force-ended after a short grace, Steam itself is never signalled, and a
    /// download the quit would end is not touched.
    fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String>;

    /// Ends every game tree and tracked helper; answers how many were ended. Runs after [`QuitPorts::stop_games`] as the
    /// sweeper.
    fn kill_tracked(&self) -> Result<u32, String>;

    /// One error line for a failure the quit goes on past.
    fn log_error(&self, message: &str);

    /// Exits the app.
    fn exit(&self);
}

/// How the dialog speaks of the running game.
#[derive(Debug, Clone, PartialEq, Eq)]
enum GameForm {
    Named(String),
    Several,
    Unnamed,
}

/// JavaScript truthiness of a JSON value, which is how the reads' non-boolean answers were judged.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// A game-class wine command, the sideload launch, registers as `wine`; the list reads it as `sideload`. A Mac-native Steam
/// game started without Steam is tracked as `steam-direct`; the list reads it as `steam`, so it is counted once with the launch
/// watch that follows the same app (98.5-32) and is titled like any Steam game.
fn library_runner_name(runner: &str) -> &str {
    match runner {
        "wine" => "sideload",
        "steam-direct" => "steam",
        other => other,
    }
}

/// The distinct `{ runner, key }` pairs of a running-game reply after the `wine` mapping, or `None` for a malformed reply:
/// anything but an array of objects each with a string `runner` and `key`.
fn distinct_games(reply: &Value) -> Option<Vec<(String, String)>> {
    let list = reply.as_array()?;
    let mut games: Vec<(String, String)> = Vec::new();
    for element in list {
        let object = element.as_object()?;
        let runner = object.get("runner")?.as_str()?;
        let key = object.get("key")?.as_str()?;
        let pair = (library_runner_name(runner).to_string(), key.to_string());
        if !games.contains(&pair) {
            games.push(pair);
        }
    }
    Some(games)
}

/// The games the quit stops one by one: the distinct pairs of a running-game reply, a Steam game GameLib follows included
/// (98.5-32; the bridge's own games are not in the list, the bridge exit drain ends them). A malformed reply stops nothing;
/// the tracked kill that follows still ends what it tracks.
fn stop_targets(reply: &Value) -> Vec<(String, String)> {
    distinct_games(reply).unwrap_or_default()
}

/// Which game sentence the dialog shows. Called only after the registry answered that a game runs. Any failure, malformed
/// reply, unknown runner, failed lookup or blank title is unnamed.
fn resolve_game_form<P: QuitPorts + ?Sized>(ports: &P) -> GameForm {
    let Ok(reply) = ports.running_games() else {
        return GameForm::Unnamed;
    };
    let Some(games) = distinct_games(&reply) else {
        return GameForm::Unnamed;
    };
    if games.len() >= 2 {
        return GameForm::Several;
    }
    let Some((runner, key)) = games.first() else {
        return GameForm::Unnamed;
    };
    if !LIBRARY_RUNNERS.contains(&runner.as_str()) {
        return GameForm::Unnamed;
    }
    match ports.game_title(runner, key) {
        // Trimmed and otherwise as typed: never percent-escaped.
        Ok(Value::String(title)) if !title.trim().is_empty() => {
            GameForm::Named(title.trim().to_string())
        }
        _ => GameForm::Unnamed,
    }
}

/// What the dialog says: the sentence for each thing quitting would end, then the question. The bridge sentence ends with
/// the question, so it stands last, in the question's place. It is said when no ordinary game runs and either the bridge
/// answered that it hosts, or its read failed and no download runs.
fn message(
    game_running: bool,
    form: &GameForm,
    downloading: bool,
    bridge_hosting: bool,
    bridge_answered_hosting: bool,
    work: LongWork,
) -> Vec<Text> {
    let mut sentences = Vec::new();
    if game_running {
        sentences.push(match form {
            GameForm::Several => Text::plain(
                "gamelib:box.quit.gamesRunning",
                "Several games are running. Quitting GameLib closes them.",
            ),
            GameForm::Named(title) => Text {
                key: "gamelib:box.quit.gameRunningNamed",
                default: "{{title}} is running. Quitting GameLib closes it.",
                params: vec![("title", title.clone())],
            },
            GameForm::Unnamed => Text::plain(
                "gamelib:box.quit.gameRunning",
                "A game is running. Quitting GameLib closes it.",
            ),
        });
    }
    if downloading {
        sentences.push(Text::plain(
            "gamelib:box.quit.download",
            "A download is in progress. It will pick up where it left off next time.",
        ));
    }
    if work.moving {
        sentences.push(Text::plain(
            "gamelib:box.quit.moving",
            "A game is being moved. Quitting GameLib stops the move and can leave its files split between two folders.",
        ));
    }
    if work.uninstalling {
        sentences.push(Text::plain(
            "gamelib:box.quit.uninstalling",
            "A game is being uninstalled. Quitting GameLib can stop it partway and leave files behind.",
        ));
    }
    if work.other {
        sentences.push(Text::plain(
            "gamelib:box.quit.work",
            "A task such as a Wine download, an import or a repair is still running. Quitting GameLib stops it.",
        ));
    }
    let say_bridge = !game_running && bridge_hosting && (bridge_answered_hosting || !downloading);
    sentences.push(if say_bridge {
        Text::plain(
            "box.quit.bridgeHosting",
            "A game is running through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?",
        )
    } else {
        Text::plain("gamelib:box.quit.confirm", "Quit anyway?")
    });
    sentences
}

/// Runs one quit. `Err` is what the TypeScript let throw (the dialog could not be shown): nothing is ended and the app stays.
pub fn run<P: QuitPorts + ?Sized>(ports: &P) -> Result<(), String> {
    // A failed or unreadable read asks, so only an answer of `false` is "no". The game read also remembers whether it
    // answered: the list is read only after an answered `true`.
    let bridge_read = ports.bridge_hosting();
    let bridge_hosting = bridge_read
        .as_ref()
        .map_or(true, |value| *value != Value::Bool(false));
    // A hosting bridge helper is a second running game (98.5-UAT #46). Only an answer counts: a read that failed asks, but
    // does not turn one game into several.
    let bridge_answered_hosting = bridge_read.is_ok() && bridge_hosting;
    let downloading = ports
        .downloads_running()
        .map_or(true, |value| truthy(&value));
    let game_read = ports.games_running();
    let game_running = game_read.as_ref().map_or(true, truthy);
    let game_answered = game_read.is_ok();
    let work = ports.long_work();

    if downloading || bridge_hosting || game_running || work.any() {
        let form = if game_answered && game_running {
            // The list is read even when the bridge makes it several, so the reads stay what they were.
            let from_list = resolve_game_form(ports);
            if bridge_answered_hosting {
                GameForm::Several
            } else {
                from_list
            }
        } else {
            GameForm::Unnamed
        };
        let prompt = QuitPrompt {
            title: Text::plain("box.quit.title", "Exit"),
            message: message(
                game_running,
                &form,
                downloading,
                bridge_hosting,
                bridge_answered_hosting,
                work,
            ),
            buttons: [Text::plain("box.no", "No"), Text::plain("box.yes", "Yes")],
            cancel_id: 0,
        };
        if ports.ask(&prompt)? == QuitAnswer::Stay {
            return Ok(());
        }

        // First, before anything is ended: a run that dies under the queue before it knows of the quit would be recorded as
        // finished and dropped. A queue that cannot be told must not strand the quit.
        if let Err(error) = ports.mark_quitting() {
            ports.log_error(&format!(
                "Marking the download queue as quitting failed; quitting anyway: Error: {error}"
            ));
        }
        // Each running game ends the way Stop ends it, which for a Windows game includes its wine shutdown. The list is read
        // afresh: the box may have been open for a while. A Steam game GameLib follows is in the list and is stopped with the
        // rest; a bridged game is not in it (the bridge exit drain ends it). A failed read or stop is logged and the quit goes on to the sweeper.
        if game_answered && game_running {
            match ports.running_games() {
                Ok(reply) => {
                    let targets = stop_targets(&reply);
                    if !targets.is_empty() {
                        if let Err(error) = ports.stop_games(&targets) {
                            ports.log_error(&format!(
                                "Stopping the running games failed; quitting anyway: Error: {error}"
                            ));
                        }
                    }
                }
                Err(error) => ports.log_error(&format!(
                    "Stopping the running games failed; quitting anyway: Error: {error}"
                )),
            }
        }
        // Games and helpers end through gamelib-proc. A kill that fails must not strand the quit, nor be silent: the user
        // chose to quit and a game may be left running. This is the sweeper after the stops.
        if let Err(error) = ports.kill_tracked() {
            ports.log_error(&format!(
                "Ending the running games failed; quitting anyway: Error: {error}"
            ));
        }
    }
    ports.exit();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn javascript_truthiness_is_kept_for_non_boolean_reads() {
        for (value, expected) in [
            (json!(null), false),
            (json!(false), false),
            (json!(0), false),
            (json!(""), false),
            (json!(true), true),
            (json!(1), true),
            (json!("running"), true),
            (json!("false"), true),
            (json!([]), true),
        ] {
            assert_eq!(truthy(&value), expected, "{value}");
        }
    }

    #[test]
    fn the_list_collapses_duplicates_and_reads_wine_as_sideload() {
        let reply = json!([
            { "runner": "wine", "key": "a" },
            { "runner": "sideload", "key": "a" },
            { "runner": "gog", "key": "a" }
        ]);
        assert_eq!(
            distinct_games(&reply),
            Some(vec![
                ("sideload".to_string(), "a".to_string()),
                ("gog".to_string(), "a".to_string())
            ])
        );
        assert_eq!(distinct_games(&json!([{ "runner": "gog" }])), None);
        assert_eq!(distinct_games(&json!([null])), None);
        assert_eq!(distinct_games(&json!({})), None);
    }

    #[test]
    fn bridge_hosting_has_its_own_text_only_when_alone() {
        let none = LongWork::default();
        let alone = message(false, &GameForm::Unnamed, false, true, true, none);
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].key, "box.quit.bridgeHosting");
        let beside = message(true, &GameForm::Several, false, true, true, none);
        assert_eq!(beside.len(), 2);
        assert_eq!(beside[0].key, "gamelib:box.quit.gamesRunning");
    }

    /// Scripted ports that record every effect in order.
    struct Fake {
        log: std::cell::RefCell<Vec<String>>,
        bridge: Result<Value, String>,
        downloads: Result<Value, String>,
        games: Result<Value, String>,
        lists: std::cell::RefCell<Vec<Result<Value, String>>>,
        stop: Result<u32, String>,
        prompt: std::cell::RefCell<Option<QuitPrompt>>,
        answer: QuitAnswer,
        work: LongWork,
    }

    impl Fake {
        fn running(list: Value) -> Fake {
            Fake {
                log: Default::default(),
                bridge: Ok(json!(false)),
                downloads: Ok(json!(false)),
                games: Ok(json!(true)),
                lists: std::cell::RefCell::new(vec![Ok(list)]),
                stop: Ok(0),
                prompt: Default::default(),
                answer: QuitAnswer::QuitAndEnd,
                work: LongWork::default(),
            }
        }

        /// No game, no download, only a long task.
        fn working() -> Fake {
            Fake {
                games: Ok(json!(false)),
                work: LongWork {
                    other: true,
                    ..LongWork::default()
                },
                ..Fake::running(json!([]))
            }
        }

        fn calls(&self) -> Vec<String> {
            self.log.borrow().clone()
        }
    }

    impl QuitPorts for Fake {
        fn downloads_running(&self) -> Result<Value, String> {
            self.downloads.clone()
        }
        fn bridge_hosting(&self) -> Result<Value, String> {
            self.bridge.clone()
        }
        fn games_running(&self) -> Result<Value, String> {
            self.games.clone()
        }
        fn long_work(&self) -> LongWork {
            self.work
        }
        fn running_games(&self) -> Result<Value, String> {
            let lists = self.lists.borrow();
            // The last scripted answer repeats.
            let at = self
                .log
                .borrow()
                .iter()
                .filter(|call| *call == "list")
                .count()
                .min(lists.len() - 1);
            self.log.borrow_mut().push("list".to_string());
            lists[at].clone()
        }
        fn game_title(&self, _runner: &str, _key: &str) -> Result<Value, String> {
            Ok(json!("Racine"))
        }
        fn ask(&self, prompt: &QuitPrompt) -> Result<QuitAnswer, String> {
            self.log.borrow_mut().push("ask".to_string());
            *self.prompt.borrow_mut() = Some(prompt.clone());
            Ok(self.answer)
        }
        fn mark_quitting(&self) -> Result<(), String> {
            self.log.borrow_mut().push("mark".to_string());
            Ok(())
        }
        fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
            let line = games
                .iter()
                .map(|(runner, key)| format!("{runner}:{key}"))
                .collect::<Vec<_>>()
                .join(",");
            self.log.borrow_mut().push(format!("stop {line}"));
            self.stop.clone()
        }
        fn kill_tracked(&self) -> Result<u32, String> {
            self.log.borrow_mut().push("kill".to_string());
            Ok(0)
        }
        fn log_error(&self, message: &str) {
            self.log.borrow_mut().push(format!("error {message}"));
        }
        fn exit(&self) {
            self.log.borrow_mut().push("exit".to_string());
        }
    }

    fn messages(fake: &Fake) -> Vec<String> {
        fake.prompt
            .borrow()
            .as_ref()
            .unwrap()
            .message
            .iter()
            .map(|text| {
                text.params
                    .iter()
                    .fold(text.default.to_string(), |line, (name, value)| {
                        line.replace(&format!("{{{{{name}}}}}"), value)
                    })
            })
            .collect()
    }

    const WORK: &str = "A task such as a Wine download, an import or a repair is still running. Quitting GameLib stops it.";
    const MOVING: &str = "A game is being moved. Quitting GameLib stops the move and can leave its files split between two folders.";
    const UNINSTALLING: &str =
        "A game is being uninstalled. Quitting GameLib can stop it partway and leave files behind.";
    const DOWNLOAD: &str =
        "A download is in progress. It will pick up where it left off next time.";
    const BRIDGE: &str = "A game is running through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?";

    /// No game, no download, and the given long tasks.
    fn doing(moving: bool, uninstalling: bool) -> Fake {
        Fake {
            work: LongWork {
                moving,
                uninstalling,
                other: false,
            },
            ..Fake::working()
        }
    }

    #[test]
    fn a_move_or_an_uninstall_alone_asks_before_anything_is_ended() {
        for (moving, uninstalling, sentence) in
            [(true, false, MOVING), (false, true, UNINSTALLING)]
        {
            let fake = doing(moving, uninstalling);
            run(&fake).unwrap();
            assert_eq!(fake.calls(), ["ask", "mark", "kill", "exit"], "{sentence}");
            assert_eq!(messages(&fake), [sentence, "Quit anyway?"]);

            let mut stay = doing(moving, uninstalling);
            stay.answer = QuitAnswer::Stay;
            run(&stay).unwrap();
            assert_eq!(stay.calls(), ["ask"], "{sentence}");
        }
    }

    #[test]
    fn everything_together_is_one_box_in_one_order() {
        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.downloads = Ok(json!(true));
        fake.work = LongWork {
            moving: true,
            uninstalling: true,
            other: true,
        };
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(fake.calls(), ["list", "ask"]);
        assert_eq!(
            messages(&fake),
            [
                "Racine is running. Quitting GameLib closes it.",
                DOWNLOAD,
                MOVING,
                UNINSTALLING,
                WORK,
                "Quit anyway?"
            ]
        );
    }

    #[test]
    fn a_bridged_game_beside_a_download_names_both_and_asks_once() {
        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Ok(json!(true));
        fake.downloads = Ok(json!(true));
        run(&fake).unwrap();
        // The bridged game ends with the bridge exit drain: no game is stopped here.
        assert_eq!(fake.calls(), ["ask", "mark", "kill", "exit"]);
        assert_eq!(messages(&fake), [DOWNLOAD, BRIDGE]);

        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Ok(json!(true));
        fake.downloads = Ok(json!(true));
        fake.work.moving = true;
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(messages(&fake), [DOWNLOAD, MOVING, BRIDGE]);
    }

    #[test]
    fn a_failed_bridge_read_beside_a_download_adds_no_bridge_sentence() {
        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Err("not ready".to_string());
        fake.downloads = Ok(json!(true));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(messages(&fake), [DOWNLOAD, "Quit anyway?"]);
    }

    #[test]
    fn a_long_task_alone_asks_before_anything_is_ended() {
        let fake = Fake::working();
        run(&fake).unwrap();
        assert_eq!(fake.calls(), ["ask", "mark", "kill", "exit"]);
        assert_eq!(messages(&fake), [WORK, "Quit anyway?"]);

        let mut stay = Fake::working();
        stay.answer = QuitAnswer::Stay;
        run(&stay).unwrap();
        assert_eq!(stay.calls(), ["ask"]);
    }

    #[test]
    fn a_long_task_keeps_the_bridge_warning_and_stands_beside_the_others() {
        let mut bridge = Fake::working();
        bridge.bridge = Ok(json!(true));
        run(&bridge).unwrap();
        let said = messages(&bridge);
        assert_eq!(said.len(), 2);
        assert_eq!(said[0], WORK);
        assert!(said[1].starts_with("A game is running through the Steam bridge."));

        let mut downloading = Fake::working();
        downloading.downloads = Ok(json!(true));
        run(&downloading).unwrap();
        let said = messages(&downloading);
        assert_eq!(said.len(), 3);
        assert_eq!(said[1], WORK);
        assert_eq!(said[2], "Quit anyway?");
    }

    #[test]
    fn yes_stops_each_running_game_after_the_mark_and_before_the_sweeper() {
        let fake = Fake::running(json!([
            { "runner": "gog", "key": "a" },
            { "runner": "legendary", "key": "b" }
        ]));
        run(&fake).unwrap();
        assert_eq!(
            fake.calls(),
            [
                "list",
                "ask",
                "mark",
                "list",
                "stop gog:a,legendary:b",
                "kill",
                "exit"
            ]
        );
    }

    #[test]
    fn stay_and_a_quiet_quit_stop_nothing() {
        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert!(!fake.calls().iter().any(|call| call.starts_with("stop")));
        assert!(!fake.calls().contains(&"exit".to_string()));

        let mut quiet = Fake::running(json!([]));
        quiet.games = Ok(json!(false));
        run(&quiet).unwrap();
        assert_eq!(quiet.calls(), ["exit"]);
    }

    #[test]
    fn the_targets_read_wine_as_sideload_steam_direct_as_steam_and_collapse() {
        let reply = json!([
            { "runner": "wine", "key": "s" },
            { "runner": "sideload", "key": "s" },
            { "runner": "steam", "key": "730" },
            { "runner": "steam-direct", "key": "730" },
            { "runner": "gog", "key": "g" }
        ]);
        assert_eq!(
            stop_targets(&reply),
            vec![
                ("sideload".to_string(), "s".to_string()),
                ("steam".to_string(), "730".to_string()),
                ("gog".to_string(), "g".to_string())
            ]
        );
        assert!(stop_targets(&json!([{ "runner": "gog" }])).is_empty());
        assert!(stop_targets(&json!({})).is_empty());

        let fake = Fake::running(json!([{ "runner": "gog" }]));
        run(&fake).unwrap();
        assert!(!fake.calls().iter().any(|call| call.starts_with("stop")));
        assert!(fake.calls().contains(&"kill".to_string()));
    }

    #[test]
    fn yes_stops_a_steam_game_beside_a_tracked_one_and_no_never_stops_either() {
        // The re-check's pair (98.5-32): a game through Steam and a Legendary game, both in the list.
        let list = json!([
            { "runner": "legendary", "key": "Quail" },
            { "runner": "steam", "key": "22000" }
        ]);
        let fake = Fake::running(list.clone());
        run(&fake).unwrap();
        assert_eq!(
            fake.calls(),
            [
                "list",
                "ask",
                "mark",
                "list",
                "stop legendary:Quail,steam:22000",
                "kill",
                "exit"
            ]
        );
        assert_eq!(
            messages(&fake),
            [
                "Several games are running. Quitting GameLib closes them.",
                "Quit anyway?"
            ]
        );
        // After No (and a dismissal) the list is read once for the box and nothing is stopped.
        let mut fake = Fake::running(list);
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(fake.calls(), ["list", "ask"]);
        // A Steam game alone is named, and Yes stops it.
        let fake = Fake::running(json!([{ "runner": "steam", "key": "22000" }]));
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake),
            [
                "Racine is running. Quitting GameLib closes it.",
                "Quit anyway?"
            ]
        );
        assert!(fake.calls().contains(&"stop steam:22000".to_string()));
        assert!(
            fake.calls().contains(&"kill".to_string()),
            "the sweeper still runs"
        );

        let fake = Fake::running(json!([{ "runner": "gog" }]));
        run(&fake).unwrap();
        assert!(!fake.calls().iter().any(|call| call.starts_with("stop")));
        assert!(fake.calls().contains(&"kill".to_string()));
    }

    #[test]
    fn a_failed_stop_or_a_failed_list_read_is_logged_and_the_quit_goes_on() {
        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.stop = Err("boom".to_string());
        run(&fake).unwrap();
        let calls = fake.calls();
        assert!(
            calls.contains(
                &"error Stopping the running games failed; quitting anyway: Error: boom"
                    .to_string()
            ),
            "{calls:?}"
        );
        assert_eq!(&calls[calls.len() - 2..], ["kill", "exit"]);

        let fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.lists.borrow_mut().push(Err("down".to_string()));
        run(&fake).unwrap();
        let calls = fake.calls();
        assert!(
            calls.iter().any(|call| call.contains("Error: down")),
            "{calls:?}"
        );
        assert!(!calls.iter().any(|call| call.starts_with("stop")));
        assert_eq!(&calls[calls.len() - 2..], ["kill", "exit"]);
    }

    #[test]
    fn a_bridge_beside_a_game_says_several_and_a_failed_bridge_read_does_not() {
        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.bridge = Ok(json!(true));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake),
            [
                "Several games are running. Quitting GameLib closes them.",
                "Quit anyway?"
            ]
        );

        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.bridge = Err("not ready".to_string());
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake),
            [
                "Racine is running. Quitting GameLib closes it.",
                "Quit anyway?"
            ]
        );
    }

    #[test]
    fn a_bridge_beside_a_followed_steam_game_says_several_and_never_stops_the_bridge() {
        // 98.5-19 built this rule and no live run has exercised it: the bridge helper is a second game beside a Steam one.
        let mut fake = Fake::running(json!([{ "runner": "steam", "key": "22000" }]));
        fake.bridge = Ok(json!(true));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake),
            [
                "Several games are running. Quitting GameLib closes them.",
                "Quit anyway?"
            ]
        );
        // On Yes the one stop list holds the followed game only: the bridge's games end with the bridge exit drain.
        let mut fake = Fake::running(json!([{ "runner": "steam", "key": "22000" }]));
        fake.bridge = Ok(json!(true));
        run(&fake).unwrap();
        assert!(fake.calls().contains(&"stop steam:22000".to_string()));
    }

    #[test]
    fn a_bridged_game_running_alone_keeps_the_bridge_text_and_stops_nothing_here() {
        // The bridged play starts no launch watch and is no tracked run: the list is empty, the registry says none.
        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Ok(json!(true));
        run(&fake).unwrap();
        assert!(!fake.calls().iter().any(|call| call.starts_with("stop")));
        assert!(messages(&fake)[0].starts_with("A game is running through the Steam bridge"));
        assert_eq!(messages(&fake).len(), 1);
    }

    #[test]
    fn the_other_bridge_cases_keep_today_s_messages() {
        // Bridge alone.
        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Ok(json!(true));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert!(messages(&fake)[0].starts_with("A game is running through the Steam bridge"));
        // A game alone, two games.
        let mut fake = Fake::running(json!([{ "runner": "gog", "key": "a" }]));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake)[0],
            "Racine is running. Quitting GameLib closes it."
        );
        let mut fake = Fake::running(json!([
            { "runner": "gog", "key": "a" },
            { "runner": "gog", "key": "b" }
        ]));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake)[0],
            "Several games are running. Quitting GameLib closes them."
        );
        // A download beside a bridge.
        let mut fake = Fake::running(json!([]));
        fake.games = Ok(json!(false));
        fake.bridge = Ok(json!(true));
        fake.downloads = Ok(json!(true));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(messages(&fake), [DOWNLOAD, BRIDGE]);
    }

    #[test]
    fn a_directly_launched_steam_game_and_its_watch_are_one_titled_game() {
        let mut fake = Fake::running(json!([
            { "runner": "steam-direct", "key": "22000" },
            { "runner": "steam", "key": "22000" }
        ]));
        fake.answer = QuitAnswer::Stay;
        run(&fake).unwrap();
        assert_eq!(
            messages(&fake),
            [
                "Racine is running. Quitting GameLib closes it.",
                "Quit anyway?"
            ]
        );
    }

    #[test]
    fn the_answers_are_named() {
        assert_ne!(QuitAnswer::Stay, QuitAnswer::QuitAndEnd);
    }
}
