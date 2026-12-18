//! The game page's reply shaping (Phase 98, 98-10): what `getGameInfo` answers once a runner has read its library, pinned to goldens
//! recorded from the real TypeScript dispatch (`src/backend/gamedetails/dispatch.ts`) over the five production library managers.
//!
//! Pure: no file is read, no call is made and no log is written here. The shell's `game_native.rs` reads each runner's library (the
//! `RunnerReads` seam), hands the entry to these functions and acts on what they answer, the way `gamelib_app::files` is used by
//! `files_native.rs`. 98-11 adds `getExtraInfo`, `getInstallInfo` and `getLaunchOptions` (below `shape_game_info`); 98-12 adds the rest.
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

// ---------------------------------------------------------------------------------------------
// getExtraInfo (98-11)
// ---------------------------------------------------------------------------------------------

/// Where a runner's extra info comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraSource {
    /// Epic and GOG: the crate's own `*_extra_info` op (the library entry is not read).
    Op,
    /// Amazon and Steam: read off the library's entry for the title.
    Entry,
    /// A sideloaded title: nothing is read, the canned answer and one warning.
    Nothing,
}

/// Where `runner`'s extra info comes from.
pub fn extra_info_source(runner: &str) -> ExtraSource {
    match runner {
        "legendary" | "gog" => ExtraSource::Op,
        "nile" | "steam" => ExtraSource::Entry,
        _ => ExtraSource::Nothing,
    }
}

/// The Epic fast path: a title the account does not hold answers `null` before any read (a GOG title is sometimes asked for as
/// Epic's, because the renderer does not know yet whose it is).
pub fn extra_info_is_skipped(runner: &str, has_game: bool) -> bool {
    runner == "legendary" && !has_game
}

/// The op (and its arguments, host aside) that answers `runner`'s extra info; `None` for a runner that has none.
pub fn extra_info_op(runner: &str, app_name: &str) -> Option<(&'static str, Vec<Value>)> {
    match runner {
        "legendary" => Some(("legendary_extra_info", vec![json!({ "appName": app_name })])),
        "gog" => Some(("gog_extra_info", vec![json!(app_name)])),
        _ => None,
    }
}

/// What Steam answers for a title whose library entry carries no extra info.
pub fn steam_default_extra() -> Value {
    json!({
        "reqs": [],
        "about": { "description": "", "shortDescription": "" },
    })
}

/// What the extra-info read answered.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtraRead {
    /// [`ExtraSource::Op`]: the crate's answer or its rejection.
    Op(Result<Value, String>),
    /// [`ExtraSource::Entry`]: the library's entry (`None` for a miss) and whether this is the first Steam miss for the id.
    Entry {
        found: Option<Value>,
        first_steam_miss: bool,
    },
    /// [`ExtraSource::Nothing`].
    Nothing,
}

/// The reply of `getExtraInfo` (a rejection is the crate's own text) and every line written for it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraShaped {
    pub reply: Result<Value, String>,
    pub logs: Vec<GameLog>,
}

/// Amazon's extra info, read off its library entry: no requirements, the description (when there is one) as both the about texts, and
/// the release date when the entry has one.
fn nile_extra(info: &Value) -> Value {
    let mut extra = serde_json::Map::new();
    extra.insert("reqs".to_string(), json!([]));
    if let Some(description) = info
        .get("description")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
    {
        extra.insert(
            "about".to_string(),
            json!({ "description": description, "shortDescription": description }),
        );
    }
    if let Some(date) = info.get("extra").and_then(|extra| extra.get("releaseDate")) {
        extra.insert("releaseDate".to_string(), date.clone());
    }
    Value::Object(extra)
}

/// What `getExtraInfo` answers once a runner has read: Epic and GOG pass their crate's answer through; Amazon reads its entry (a miss
/// answers the empty shape and writes the miss lines); Steam answers its entry's extra info, or the empty default; a sideloaded title
/// answers the canned info with one warning.
pub fn shape_extra_info(runner: &str, app_name: &str, read: ExtraRead) -> ExtraShaped {
    match read {
        ExtraRead::Op(answer) => ExtraShaped {
            reply: answer,
            logs: vec![],
        },
        ExtraRead::Entry {
            found,
            first_steam_miss,
        } => {
            let InfoRead { info, logs } = info_or_stub(runner, app_name, found, first_steam_miss);
            let reply = if runner == "steam" {
                match info.get("extra") {
                    Some(extra) if !extra.is_null() => extra.clone(),
                    _ => steam_default_extra(),
                }
            } else {
                nile_extra(&info)
            };
            ExtraShaped {
                reply: Ok(reply),
                logs,
            }
        }
        ExtraRead::Nothing => ExtraShaped {
            reply: Ok(json!({
                "about": { "description": "", "shortDescription": "" },
                "reqs": [],
                "storeUrl": "",
            })),
            logs: vec![line(
                LogLevel::Warning,
                "",
                format!(
                    "getExtraInfo not implemented on Sideload Game Manager. called for ID = {app_name}"
                ),
            )],
        },
    }
}

// ---------------------------------------------------------------------------------------------
// getInstallInfo (98-11)
// ---------------------------------------------------------------------------------------------

/// Every install platform the renderer may name (`installPlatform` in `gameInfoSchema.ts`).
pub const INSTALL_PLATFORMS: [&str; 9] = [
    "Windows", "Win32", "Mac", "Android", "iOS", "windows", "osx", "linux", "Browser",
];

/// The op (and its arguments, host aside) that answers `runner`'s install info; `None` for a runner that has none (a sideloaded or
/// Steam title). Epic's op takes no build or branch; GOG takes them as one options object, sent only when one is given; Amazon takes
/// the app alone.
pub fn install_info_op(
    runner: &str,
    app_name: &str,
    platform: &str,
    build: Option<&str>,
    branch: Option<&str>,
) -> Option<(&'static str, Vec<Value>)> {
    match runner {
        "legendary" => Some((
            "legendary_get_install_info",
            vec![json!({ "appName": app_name, "installPlatform": platform })],
        )),
        "gog" => {
            let mut options = serde_json::Map::new();
            for (key, value) in [("branch", branch), ("build", build)] {
                if let Some(value) = value {
                    options.insert(key.to_string(), json!(value));
                }
            }
            let options = if options.is_empty() {
                Value::Null
            } else {
                Value::Object(options)
            };
            Some((
                "gog_install_info",
                vec![json!(app_name), json!(platform), options],
            ))
        }
        "nile" => Some(("nile_install_info", vec![json!(app_name)])),
        _ => None,
    }
}

/// The reply of `getInstallInfo` (never a rejection) and every line written for it.
#[derive(Debug, Clone, PartialEq)]
pub struct InstallShaped {
    pub reply: Value,
    pub logs: Vec<GameLog>,
}

/// What `getInstallInfo` answers once the runner's op ran (`answer` is `None` for a runner that has no install info): an object passes
/// through, `null` is `null`, and a rejection (or an answer that is not an object) answers `null` with one error line under the
/// runner's own prefix. A sideloaded title also writes one unprefixed warning; Steam writes nothing.
pub fn shape_install_info(runner: &str, answer: Option<Result<Value, String>>) -> InstallShaped {
    let Some(answer) = answer else {
        let logs = if runner == "sideload" {
            vec![line(
                LogLevel::Warning,
                "",
                "getInstallInfo not implemented on Sideload Library Manager".to_string(),
            )]
        } else {
            vec![]
        };
        return InstallShaped {
            reply: Value::Null,
            logs,
        };
    };
    match answer {
        Ok(Value::Null) => InstallShaped {
            reply: Value::Null,
            logs: vec![],
        },
        Ok(info) if info.is_object() => InstallShaped {
            reply: info,
            logs: vec![],
        },
        Ok(_) => InstallShaped {
            reply: Value::Null,
            logs: vec![line(
                LogLevel::Error,
                prefix_of(runner),
                "getInstallInfo: the install info was not an object".to_string(),
            )],
        },
        Err(error) => InstallShaped {
            reply: Value::Null,
            logs: vec![line(LogLevel::Error, prefix_of(runner), error)],
        },
    }
}

// ---------------------------------------------------------------------------------------------
// getLaunchOptions (98-11)
// ---------------------------------------------------------------------------------------------

/// The catalog key (`namespace:key`) of the basic option's name, and the English text it falls back to.
pub const DEFAULT_LAUNCH_NAME_KEY: &str = "gamepage:launch.default";
pub const DEFAULT_LAUNCH_NAME: &str = "Default";

/// The op (and its arguments, host aside) that answers `runner`'s launch options; `None` for a runner that has none (Amazon, a
/// sideloaded or Steam title: an empty list).
pub fn launch_options_op(runner: &str, app_name: &str) -> Option<(&'static str, Vec<Value>)> {
    match runner {
        "legendary" => Some((
            "legendary_launch_options",
            vec![json!({ "appName": app_name })],
        )),
        "gog" => Some(("gog_launch_options", vec![json!(app_name)])),
        _ => None,
    }
}

/// Whether `option` is the basic default the picker already offers: a basic (or untyped) option named `Default` with no parameters.
fn is_basic_default(option: &Value) -> bool {
    let basic = match option.get("type") {
        None => true,
        Some(Value::String(kind)) => kind == "basic",
        Some(_) => false,
    };
    basic
        && option.get("name") == Some(&json!("Default"))
        && option.get("parameters") == Some(&json!(""))
}

/// A basic default option, named `default_name`, in front of a non-empty list that has none.
pub fn with_default_launch_option(mut options: Vec<Value>, default_name: &str) -> Vec<Value> {
    if !options.is_empty() && !options.iter().any(is_basic_default) {
        options.insert(
            0,
            json!({ "name": default_name, "parameters": "", "type": "basic" }),
        );
    }
    options
}

/// What `getLaunchOptions` answers once the runner's op ran (`answer` is `None` for a runner that has no options: an empty list). A
/// rejection is the crate's own text; an answer that is not a list is refused with a fixed one.
pub fn shape_launch_options(
    answer: Option<Result<Value, String>>,
    default_name: &str,
) -> Result<Value, String> {
    match answer {
        None => Ok(json!([])),
        Some(Err(error)) => Err(error),
        Some(Ok(Value::Array(options))) => Ok(Value::Array(with_default_launch_option(
            options,
            default_name,
        ))),
        Some(Ok(_)) => Err("getLaunchOptions: the launch options were not a list".to_string()),
    }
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
    fn extra_info_comes_from_the_crate_for_epic_and_gog_and_from_the_entry_for_amazon_and_steam() {
        assert_eq!(extra_info_source("legendary"), ExtraSource::Op);
        assert_eq!(extra_info_source("gog"), ExtraSource::Op);
        assert_eq!(extra_info_source("nile"), ExtraSource::Entry);
        assert_eq!(extra_info_source("steam"), ExtraSource::Entry);
        assert_eq!(extra_info_source("sideload"), ExtraSource::Nothing);
        assert!(extra_info_is_skipped("legendary", false));
        assert!(!extra_info_is_skipped("legendary", true));
        assert!(!extra_info_is_skipped("gog", false));
        assert_eq!(
            extra_info_op("legendary", "a"),
            Some(("legendary_extra_info", vec![json!({ "appName": "a" })]))
        );
        assert_eq!(
            extra_info_op("gog", "1"),
            Some(("gog_extra_info", vec![json!("1")]))
        );
        assert_eq!(extra_info_op("nile", "a"), None);
    }

    #[test]
    fn an_op_answer_and_an_op_rejection_pass_through() {
        let answer = json!({ "reqs": [] });
        let shaped = shape_extra_info("gog", "1", ExtraRead::Op(Ok(answer.clone())));
        assert_eq!(shaped.reply, Ok(answer));
        let shaped = shape_extra_info("legendary", "a", ExtraRead::Op(Err("boom".to_string())));
        assert_eq!(shaped.reply, Err("boom".to_string()));
        assert!(shaped.logs.is_empty());
    }

    #[test]
    fn steam_answers_its_entrys_extra_or_the_empty_default() {
        let entry = |extra: Value| ExtraRead::Entry {
            found: Some(json!({ "app_name": "220", "extra": extra })),
            first_steam_miss: true,
        };
        let extra = json!({ "reqs": [{ "title": "Minimum" }], "about": {} });
        assert_eq!(
            shape_extra_info("steam", "220", entry(extra.clone())).reply,
            Ok(extra)
        );
        assert_eq!(
            shape_extra_info("steam", "220", entry(Value::Null)).reply,
            Ok(steam_default_extra())
        );
        let bare = ExtraRead::Entry {
            found: Some(json!({ "app_name": "220" })),
            first_steam_miss: true,
        };
        assert_eq!(
            shape_extra_info("steam", "220", bare).reply,
            Ok(steam_default_extra())
        );
        let miss = ExtraRead::Entry {
            found: None,
            first_steam_miss: true,
        };
        let shaped = shape_extra_info("steam", "220", miss);
        assert_eq!(shaped.reply, Ok(steam_default_extra()));
        assert_eq!(shaped.logs, vec![steam_miss_line("220")]);
        let later = ExtraRead::Entry {
            found: None,
            first_steam_miss: false,
        };
        assert!(shape_extra_info("steam", "220", later).logs.is_empty());
    }

    #[test]
    fn amazon_reads_the_description_and_the_release_date_off_its_entry() {
        let read = |found: Option<Value>| {
            shape_extra_info(
                "nile",
                "amzn1.a",
                ExtraRead::Entry {
                    found,
                    first_steam_miss: true,
                },
            )
        };
        let full = read(Some(json!({
            "description": "A description",
            "extra": { "releaseDate": "2020-01-02" },
        })));
        assert_eq!(
            full.reply,
            Ok(json!({
                "reqs": [],
                "about": { "description": "A description", "shortDescription": "A description" },
                "releaseDate": "2020-01-02",
            }))
        );
        assert!(full.logs.is_empty());
        let bare = read(Some(json!({ "title": "t" })));
        assert_eq!(bare.reply, Ok(json!({ "reqs": [] })));
        let empty_description = read(Some(json!({ "description": "" })));
        assert_eq!(empty_description.reply, Ok(json!({ "reqs": [] })));
        let missed = read(None);
        assert_eq!(missed.reply, Ok(json!({ "reqs": [] })));
        assert_eq!(missed.logs.len(), 3);
    }

    #[test]
    fn a_sideloaded_title_answers_the_canned_info_and_one_unprefixed_warning() {
        let shaped = shape_extra_info("sideload", "App", ExtraRead::Nothing);
        assert_eq!(
            shaped.reply,
            Ok(json!({
                "about": { "description": "", "shortDescription": "" },
                "reqs": [],
                "storeUrl": "",
            }))
        );
        assert_eq!(shaped.logs.len(), 1);
        assert_eq!(shaped.logs[0].prefix, "");
        assert_eq!(shaped.logs[0].level, LogLevel::Warning);
        assert!(shaped.logs[0].text.ends_with("called for ID = App"));
    }

    #[test]
    fn install_info_ops_carry_what_each_runner_takes() {
        assert_eq!(
            install_info_op("legendary", "a", "Windows", Some("b"), Some("br")),
            Some((
                "legendary_get_install_info",
                vec![json!({ "appName": "a", "installPlatform": "Windows" })]
            ))
        );
        assert_eq!(
            install_info_op("gog", "1", "Windows", None, None),
            Some((
                "gog_install_info",
                vec![json!("1"), json!("Windows"), Value::Null]
            ))
        );
        assert_eq!(
            install_info_op("gog", "1", "Windows", Some("b1"), Some("br1")),
            Some((
                "gog_install_info",
                vec![
                    json!("1"),
                    json!("Windows"),
                    json!({ "branch": "br1", "build": "b1" })
                ]
            ))
        );
        assert_eq!(
            install_info_op("gog", "1", "Windows", None, Some("br1")),
            Some((
                "gog_install_info",
                vec![json!("1"), json!("Windows"), json!({ "branch": "br1" })]
            ))
        );
        assert_eq!(
            install_info_op("nile", "n", "Windows", Some("b"), None),
            Some(("nile_install_info", vec![json!("n")]))
        );
        assert_eq!(
            install_info_op("sideload", "s", "Windows", None, None),
            None
        );
        assert_eq!(install_info_op("steam", "220", "Windows", None, None), None);
    }

    #[test]
    fn install_info_passes_an_object_through_and_answers_null_for_the_rest() {
        let info = json!({ "manifest": { "download_size": 1 } });
        let shaped = shape_install_info("gog", Some(Ok(info.clone())));
        assert_eq!(shaped.reply, info);
        assert!(shaped.logs.is_empty());
        let shaped = shape_install_info("gog", Some(Ok(Value::Null)));
        assert_eq!(shaped.reply, Value::Null);
        assert!(shaped.logs.is_empty());
        assert!(shape_install_info("steam", None).logs.is_empty());
        assert_eq!(shape_install_info("steam", None).reply, Value::Null);
    }

    #[test]
    fn a_failed_install_info_read_logs_one_line_under_the_runners_own_prefix() {
        for (runner, prefix) in [("legendary", "Legendary"), ("gog", "Gog"), ("nile", "Nile")] {
            let shaped = shape_install_info(runner, Some(Err("not signed in".to_string())));
            assert_eq!(shaped.reply, Value::Null, "{runner}");
            assert_eq!(
                shaped.logs,
                vec![GameLog {
                    level: LogLevel::Error,
                    prefix,
                    text: "not signed in".to_string(),
                }],
                "{runner}"
            );
        }
        let shaped = shape_install_info("gog", Some(Ok(json!([1]))));
        assert_eq!(shaped.reply, Value::Null);
        assert_eq!(shaped.logs.len(), 1);
    }

    #[test]
    fn a_sideloaded_install_info_is_null_with_one_unprefixed_warning() {
        let shaped = shape_install_info("sideload", None);
        assert_eq!(shaped.reply, Value::Null);
        assert_eq!(
            shaped.logs,
            vec![GameLog {
                level: LogLevel::Warning,
                prefix: "",
                text: "getInstallInfo not implemented on Sideload Library Manager".to_string(),
            }]
        );
    }

    #[test]
    fn launch_option_ops_exist_for_epic_and_gog_only() {
        assert_eq!(
            launch_options_op("legendary", "a"),
            Some(("legendary_launch_options", vec![json!({ "appName": "a" })]))
        );
        assert_eq!(
            launch_options_op("gog", "1"),
            Some(("gog_launch_options", vec![json!("1")]))
        );
        for runner in ["nile", "sideload", "steam"] {
            assert_eq!(launch_options_op(runner, "x"), None, "{runner}");
        }
        assert_eq!(shape_launch_options(None, "Default"), Ok(json!([])));
    }

    #[test]
    fn a_default_is_added_in_front_of_a_non_empty_list_that_has_none() {
        let safe = json!({ "name": "Safe mode", "parameters": "-safe" });
        let basic = json!({ "name": "Default", "parameters": "", "type": "basic" });
        assert_eq!(
            with_default_launch_option(vec![safe.clone()], "Standard"),
            vec![
                json!({ "name": "Standard", "parameters": "", "type": "basic" }),
                safe.clone()
            ]
        );
        assert!(with_default_launch_option(vec![], "Standard").is_empty());
        let held = vec![basic.clone(), safe.clone()];
        assert_eq!(with_default_launch_option(held.clone(), "Standard"), held);
        let untyped = vec![json!({ "name": "Default", "parameters": "" }), safe.clone()];
        assert_eq!(
            with_default_launch_option(untyped.clone(), "Standard"),
            untyped
        );
    }

    #[test]
    fn a_default_that_is_not_the_basic_one_does_not_count() {
        for other in [
            json!({ "name": "Default", "parameters": "", "type": "altExe" }),
            json!({ "name": "Default", "parameters": "-x", "type": "basic" }),
            json!({ "name": "Standard", "parameters": "", "type": "basic" }),
            json!({ "name": "Default", "parameters": "", "type": null }),
            json!({ "name": "Default", "type": "basic" }),
        ] {
            let out = with_default_launch_option(vec![other.clone()], "Default");
            assert_eq!(out.len(), 2, "{other}");
            assert_eq!(out[1], other);
        }
    }

    #[test]
    fn launch_options_pass_a_rejection_through_and_refuse_an_answer_that_is_not_a_list() {
        assert_eq!(
            shape_launch_options(
                Some(Err("legendary_launch_options:timeout".to_string())),
                "Default"
            ),
            Err("legendary_launch_options:timeout".to_string())
        );
        assert!(shape_launch_options(Some(Ok(json!({ "not": "a list" }))), "Default").is_err());
        assert_eq!(
            shape_launch_options(Some(Ok(json!([]))), "Default"),
            Ok(json!([]))
        );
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
