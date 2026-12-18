//! The game page's reply shaping (Phase 98, 98-10): what `getGameInfo` answers once a runner has read its library, pinned to goldens
//! recorded from the real TypeScript dispatch (`src/backend/gamedetails/dispatch.ts`) over the five production library managers.
//!
//! Pure: no file is read, no call is made and no log is written here. The shell's `game_native.rs` reads each runner's library (the
//! `RunnerReads` seam), hands the entry to these functions and acts on what they answer, the way `gamelib_app::files` is used by
//! `files_native.rs`. 98-11 and 98-12 add the other game channels' shaping to this module.
//!
//! The shape the TypeScript dispatch had, in order:
//! 1. Epic only: a title the account does not hold answers `null` before any read (the fast path).
//! 2. The runner's `Game.getGameInfo()`. Epic, GOG and Amazon answer a fixed miss stub, with their log lines, for a title their library
//!    lacks; a sideloaded or Steam title answers the empty object (Steam logs one warning per app id).
//! 3. An empty object answers `null`.
//! 4. Otherwise the info with its metadata overrides attached; if attaching fails, the info without them and one warning.

use serde_json::{json, Value};

/// The five runner words the renderer sends.
pub const RUNNERS: [&str; 5] = ["legendary", "gog", "sideload", "nile", "steam"];

/// The level of one line the shell writes on a game channel's behalf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

impl LogLevel {
    /// The word the golden records (`info`, `warning` or `error`).
    pub fn word(self) -> &'static str {
        match self {
            LogLevel::Info => "info",
            LogLevel::Warning => "warning",
            LogLevel::Error => "error",
        }
    }
}

/// One log line a game channel writes: its level, the prefix the TypeScript wrote it under, and the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLog {
    pub level: LogLevel,
    pub prefix: &'static str,
    pub text: String,
}

fn line(level: LogLevel, prefix: &'static str, text: String) -> GameLog {
    GameLog {
        level,
        prefix,
        text,
    }
}

/// The prefix a runner's lines are written under.
pub fn prefix_of(runner: &str) -> &'static str {
    match runner {
        "legendary" => "Legendary",
        "gog" => "Gog",
        "nile" => "Nile",
        "steam" => "Steam",
        _ => "Sideload",
    }
}

/// The entry Epic, GOG and Amazon answer for a title their library lacks: not empty, so it goes on to the override attach.
pub fn miss_stub(runner: &str) -> Value {
    json!({
        "app_name": "",
        "runner": runner,
        "art_cover": "",
        "art_square": "",
        "install": {},
        "is_installed": false,
        "title": "",
        "canRunOffline": false,
    })
}

/// What one runner's read answered: the info (`{}` for none) and the lines the read wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoRead {
    pub info: Value,
    pub logs: Vec<GameLog>,
}

/// The warning Steam writes, once per app id, when the library mirror lacks the title.
pub fn steam_miss_line(app_id: &str) -> GameLog {
    line(
        LogLevel::Warning,
        "Steam",
        format!(
            "SteamGame.getGameInfo(): double cache miss for appId {app_id} \u{2014} the library mirror (hydrated at boot from the Rust owner) missed. getGameInfo() returns the {{}} sentinel (logged once per appId; see 260905-luf)."
        ),
    )
}

/// The three runners that answer a stub: the stub, or the library's entry. `found` is the library's entry, `None` for a title it lacks.
/// `first_steam_miss` is whether this is the first Steam miss for `app_name` in this process (the warning is once per app id).
pub fn info_or_stub(
    runner: &str,
    app_name: &str,
    found: Option<Value>,
    first_steam_miss: bool,
) -> InfoRead {
    if let Some(info) = found {
        return InfoRead { info, logs: vec![] };
    }
    match runner {
        "legendary" | "gog" => InfoRead {
            info: miss_stub(runner),
            logs: vec![stub_error_line(runner, app_name)],
        },
        "nile" => InfoRead {
            info: miss_stub(runner),
            logs: vec![
                line(
                    LogLevel::Info,
                    "Nile",
                    format!("Loading {app_name} from metadata files"),
                ),
                line(
                    LogLevel::Error,
                    "Nile",
                    format!("Could not find game with id {app_name} in user's library"),
                ),
                stub_error_line(runner, app_name),
            ],
        },
        "steam" => InfoRead {
            info: json!({}),
            logs: if first_steam_miss {
                vec![steam_miss_line(app_name)]
            } else {
                vec![]
            },
        },
        _ => InfoRead {
            info: json!({}),
            logs: vec![],
        },
    }
}

fn stub_error_line(runner: &str, app_name: &str) -> GameLog {
    line(
        LogLevel::Error,
        prefix_of(runner),
        format!(
            "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
        ),
    )
}

/// What the dispatch does with a read: answer `null` at once, or attach the overrides to this info.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    Null,
    Attach(Value),
}

/// The read and the lines it wrote, and what comes next.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub logs: Vec<GameLog>,
    pub next: Next,
}

/// Whether `info` is the empty object the managers answer for a title they could not read.
pub fn is_empty_info(info: &Value) -> bool {
    info.as_object().map_or(true, |map| map.is_empty())
}

/// Steps 1 to 3: the Epic fast path (`has_game` is `false` only for an Epic title the account lacks, and `read` is then never called),
/// the read, and the empty check.
pub fn stage_game_info(has_game: bool, read: impl FnOnce() -> InfoRead) -> Stage {
    if !has_game {
        return Stage {
            logs: vec![],
            next: Next::Null,
        };
    }
    let InfoRead { info, logs } = read();
    if is_empty_info(&info) {
        return Stage {
            logs,
            next: Next::Null,
        };
    }
    Stage {
        logs,
        next: Next::Attach(info),
    }
}

/// The answer of `getGameInfo` and every line written for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shaped {
    pub reply: Value,
    pub logs: Vec<GameLog>,
}

/// Step 4: the attach answered `attached` for `info`. A failure answers the bare info and writes one warning; any answer (even `null`)
/// is the reply otherwise.
pub fn finish_game_info(
    mut logs: Vec<GameLog>,
    info: Value,
    attached: Result<Value, String>,
) -> Shaped {
    match attached {
        Ok(reply) => Shaped { reply, logs },
        Err(error) => {
            logs.push(line(
                LogLevel::Warning,
                "Backend",
                format!(
                    "attachOverrides failed, returning the game info without overrides: {error}"
                ),
            ));
            Shaped { reply: info, logs }
        }
    }
}

/// The whole of `getGameInfo` for a caller that has every answer at hand (the golden replay): the gate, the read and the attach.
pub fn shape_game_info(
    has_game: bool,
    read: impl FnOnce() -> InfoRead,
    attach: impl FnOnce(&Value) -> Result<Value, String>,
) -> Shaped {
    let Stage { logs, next } = stage_game_info(has_game, read);
    match next {
        Next::Null => Shaped {
            reply: Value::Null,
            logs,
        },
        Next::Attach(info) => {
            let attached = attach(&info);
            finish_game_info(logs, info, attached)
        }
    }
}

/// `depotSignalCaptured`: the platforms fetch is flagged complete AND `is_windows_native` is present (a residue entry with the flag and no
/// answer reads as not captured).
pub fn depot_signal_captured(metadata: Option<&Value>) -> bool {
    metadata.is_some_and(|entry| {
        entry.get("platformsCaptured") == Some(&Value::Bool(true))
            && entry.get("is_windows_native").is_some()
    })
}

/// Whether reading a Steam library entry starts the background metadata enrichment: the entry is not delisted and either its cover art
/// was never fetched or its depot signal was never captured (the TypeScript `memberReads.ts` need test).
pub fn steam_needs_enrichment(entry: &Value, metadata: Option<&Value>) -> bool {
    if entry.get("is_delisted") == Some(&Value::Bool(true)) {
        return false;
    }
    let art_never_fetched = entry
        .get("art_cover")
        .and_then(Value::as_str)
        .map_or(true, str::is_empty);
    art_never_fetched || !depot_signal_captured(metadata)
}

/// The warning a failed background enrichment writes (it never blocks the answer).
pub fn steam_enrich_failed_line(app_id: &str, error: &str) -> GameLog {
    line(
        LogLevel::Warning,
        "Steam",
        format!(
            "SteamGame: unexpected error in background metadata fetch for appId {app_id} (never blocks getGameInfo): {error}"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_of(info: Value) -> impl FnOnce() -> InfoRead {
        move || InfoRead { info, logs: vec![] }
    }

    fn never_attach(_: &Value) -> Result<Value, String> {
        panic!("the attach must not run")
    }

    #[test]
    fn an_epic_title_the_account_lacks_answers_null_without_reading() {
        let shaped = shape_game_info(false, || panic!("the read must not run"), never_attach);
        assert_eq!(shaped.reply, Value::Null);
        assert!(shaped.logs.is_empty());
    }

    #[test]
    fn an_empty_info_answers_null_without_attaching() {
        let shaped = shape_game_info(true, read_of(json!({})), never_attach);
        assert_eq!(shaped.reply, Value::Null);
    }

    #[test]
    fn an_attached_answer_is_the_reply_even_when_it_is_null() {
        let shaped = shape_game_info(true, read_of(json!({ "title": "t" })), |_| Ok(Value::Null));
        assert_eq!(shaped.reply, Value::Null);
        assert!(shaped.logs.is_empty());
    }

    #[test]
    fn a_failed_attach_answers_the_bare_info_with_one_warning() {
        let info = json!({ "title": "t" });
        let shaped = shape_game_info(true, read_of(info.clone()), |_| Err("down".to_string()));
        assert_eq!(shaped.reply, info);
        assert_eq!(
            shaped.logs,
            vec![GameLog {
                level: LogLevel::Warning,
                prefix: "Backend",
                text: "attachOverrides failed, returning the game info without overrides: down"
                    .to_string(),
            }]
        );
    }

    #[test]
    fn the_miss_stubs_are_not_empty_so_they_are_attached() {
        for runner in ["legendary", "gog", "nile"] {
            let read = info_or_stub(runner, "app", None, true);
            assert!(!is_empty_info(&read.info), "{runner}");
            assert_eq!(read.info["runner"], runner);
        }
        assert!(is_empty_info(
            &info_or_stub("sideload", "app", None, true).info
        ));
        assert!(is_empty_info(&info_or_stub("steam", "1", None, true).info));
    }

    #[test]
    fn the_steam_miss_warning_is_written_for_the_first_miss_only() {
        assert_eq!(info_or_stub("steam", "1", None, true).logs.len(), 1);
        assert!(info_or_stub("steam", "1", None, false).logs.is_empty());
    }

    #[test]
    fn a_nile_miss_writes_three_lines_and_the_others_one() {
        assert_eq!(info_or_stub("nile", "a", None, true).logs.len(), 3);
        assert_eq!(info_or_stub("gog", "a", None, true).logs.len(), 1);
        assert_eq!(info_or_stub("legendary", "a", None, true).logs.len(), 1);
    }

    #[test]
    fn the_enrichment_need_test_is_the_typescripts() {
        let captured = json!({ "platformsCaptured": true, "is_windows_native": false });
        let residue = json!({ "platformsCaptured": true });
        let art = json!({ "art_cover": "https://x.invalid/c.png" });
        assert!(!steam_needs_enrichment(&art, Some(&captured)));
        assert!(steam_needs_enrichment(&art, Some(&residue)));
        assert!(steam_needs_enrichment(&art, None));
        assert!(steam_needs_enrichment(
            &json!({ "art_cover": "" }),
            Some(&captured)
        ));
        assert!(steam_needs_enrichment(&json!({}), Some(&captured)));
        let delisted = json!({ "is_delisted": true, "art_cover": "" });
        assert!(!steam_needs_enrichment(&delisted, None));
    }
}
