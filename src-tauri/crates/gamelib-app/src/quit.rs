//! The quit decision (98.4-03, D-01 to D-03): what `quitHandler.ts` `handleExit` decided, as pure logic over ports. Pinned to
//! `tests/fixtures/golden/quit/`, recorded from the real TypeScript, plus the named differences in `quit/deltas.json`.
//!
//! [`run`] reads what quitting would end (a download, a bridge-hosted game, a running game), asks once if anything is busy, and
//! on "quit and end" marks the download queue as quitting first, then ends the running games, then exits. Every read fails
//! closed (T-98.4-07): a failed or unreadable answer counts as busy, so a broken read can never skip the prompt and end a
//! running game or download silently. The answer is a named [`QuitAnswer`], never a button index; a dismissal is `Stay`.
//!
//! This module shows nothing and ends nothing itself: every effect is a request to a [`QuitPorts`] method, and the sentences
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

    /// The library's title for one game, with no app-name fallback.
    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String>;

    /// Shows the dialog. A dismissal answers `Stay`.
    fn ask(&self, prompt: &QuitPrompt) -> Result<QuitAnswer, String>;

    /// Tells the download queue the app is quitting, before anything is ended, so a run the quit ends is recorded as an
    /// interruption and not as a finished download.
    fn mark_quitting(&self) -> Result<(), String>;

    /// Ends every game tree and tracked helper; answers how many were ended.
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

/// A game-class wine command, the sideload launch, registers as `wine`; the list reads it as `sideload`.
fn library_runner_name(runner: &str) -> &str {
    if runner == "wine" {
        "sideload"
    } else {
        runner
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

/// What the dialog says: the sentence for each thing quitting would end, then the question. Bridge hosting keeps its own text
/// only when nothing else is running; beside a game or a download it adds no sentence of its own.
fn message(
    game_running: bool,
    form: &GameForm,
    downloading: bool,
    bridge_hosting: bool,
) -> Vec<Text> {
    if bridge_hosting && !game_running && !downloading {
        return vec![Text::plain(
            "box.quit.bridgeHosting",
            "A game is running through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?",
        )];
    }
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
    sentences.push(Text::plain("gamelib:box.quit.confirm", "Quit anyway?"));
    sentences
}

/// Runs one quit. `Err` is what the TypeScript let throw (the dialog could not be shown): nothing is ended and the app stays.
pub fn run<P: QuitPorts + ?Sized>(ports: &P) -> Result<(), String> {
    // A failed or unreadable read asks, so only an answer of `false` is "no". The game read also remembers whether it
    // answered: the list is read only after an answered `true`.
    let bridge_hosting = ports
        .bridge_hosting()
        .map_or(true, |value| value != Value::Bool(false));
    let downloading = ports
        .downloads_running()
        .map_or(true, |value| truthy(&value));
    let game_read = ports.games_running();
    let game_running = game_read.as_ref().map_or(true, truthy);
    let game_answered = game_read.is_ok();

    if downloading || bridge_hosting || game_running {
        let form = if game_answered && game_running {
            resolve_game_form(ports)
        } else {
            GameForm::Unnamed
        };
        let prompt = QuitPrompt {
            title: Text::plain("box.quit.title", "Exit"),
            message: message(game_running, &form, downloading, bridge_hosting),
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
        // Games and helpers end through gamelib-proc. A kill that fails must not strand the quit, nor be silent: the user
        // chose to quit and a game may be left running.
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
        let alone = message(false, &GameForm::Unnamed, false, true);
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].key, "box.quit.bridgeHosting");
        let beside = message(true, &GameForm::Several, false, true);
        assert_eq!(beside.len(), 2);
        assert_eq!(beside[0].key, "gamelib:box.quit.gamesRunning");
    }

    #[test]
    fn the_answers_are_named() {
        assert_ne!(QuitAnswer::Stay, QuitAnswer::QuitAndEnd);
    }
}
