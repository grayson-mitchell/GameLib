//! Accessors over one persisted queue element (the TS `DMQueueElement`).
//!
//! An element is a [`Json`] value and stays one: there is no struct, so a key nobody here knows is
//! never dropped (D-13, FND-06). Every reader answers `None` (or the empty answer) when the element
//! is not the shape it expects, and the caller skips the element; nothing is unwrapped (T-93-03).
//! Every writer changes one key in place, the way assigning a property does in JS: an existing key
//! keeps its position and a new one goes last.

use gamelib_store::json::{Json, Num, Obj};

/// The element key of the persisted user pause (D-01). The user's pause sets it, and so does the
/// queue on a deferred Steam download it moves past.
pub const USER_PAUSED: &str = "userPaused";
/// The key of a finished entry whose run the store did not confirm.
pub const UNCONFIRMED: &str = "unconfirmed";

/// The element key that says this game was looked up and needs none of the GOG redistributables, so
/// a paused redistributables entry does not hold it. Only the queue sets it.
pub const NEEDS_NO_REDIST: &str = "needsNoRedist";

/// The TS `DMStatus`: how a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmStatus {
    Done,
    Error,
    Abort,
    Paused,
}

impl DmStatus {
    /// The persisted and emitted spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            DmStatus::Done => "done",
            DmStatus::Error => "error",
            DmStatus::Abort => "abort",
            DmStatus::Paused => "paused",
        }
    }

    /// The status `text` spells, if it spells one.
    pub fn parse(text: &str) -> Option<DmStatus> {
        match text {
            "done" => Some(DmStatus::Done),
            "error" => Some(DmStatus::Error),
            "abort" => Some(DmStatus::Abort),
            "paused" => Some(DmStatus::Paused),
            _ => None,
        }
    }
}

/// The element's `type`: what running it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Install,
    Update,
}

/// `type`, when it is `install` or `update`.
pub fn kind(element: &Json) -> Option<Kind> {
    match element.get("type")?.as_str()? {
        "install" => Some(Kind::Install),
        "update" => Some(Kind::Update),
        _ => None,
    }
}

/// `status`, when the element carries a known one.
pub fn status(element: &Json) -> Option<DmStatus> {
    DmStatus::parse(element.get("status")?.as_str()?)
}

/// `params`, when it is an object.
pub fn params(element: &Json) -> Option<&Obj> {
    element.get("params")?.as_object()
}

fn param_str<'a>(element: &'a Json, key: &str) -> Option<&'a str> {
    params(element)?.get(key)?.as_str()
}

fn param_strings<'a>(element: &'a Json, key: &str) -> Vec<&'a str> {
    let items = params(element).and_then(|p| p.get(key));
    match items.and_then(Json::as_array) {
        Some(items) => items.iter().filter_map(Json::as_str).collect(),
        None => Vec::new(),
    }
}

/// `startTime`, in milliseconds since the epoch, when a run of the element has stamped one.
pub fn start_time(element: &Json) -> Option<u64> {
    let ms = element.get("startTime")?.as_f64()?;
    (ms >= 1.0).then_some(ms as u64)
}

/// `params.appName`.
pub fn app_name(element: &Json) -> Option<&str> {
    param_str(element, "appName")
}

/// `params.runner`, as written. It may name a runner this build does not know.
pub fn runner(element: &Json) -> Option<&str> {
    param_str(element, "runner")
}

/// `params.path`: the folder the game installs into.
pub fn install_path(element: &Json) -> Option<&str> {
    param_str(element, "path")
}

/// `params.platformToInstall`, in the case it was written in.
pub fn platform(element: &Json) -> Option<&str> {
    param_str(element, "platformToInstall")
}

/// `params.size`: the size text the queue view shows.
pub fn size(element: &Json) -> Option<&str> {
    param_str(element, "size")
}

/// `params.build`.
pub fn build(element: &Json) -> Option<&str> {
    param_str(element, "build")
}

/// `params.branch`.
pub fn branch(element: &Json) -> Option<&str> {
    param_str(element, "branch")
}

/// `params.installLanguage`.
pub fn install_language(element: &Json) -> Option<&str> {
    param_str(element, "installLanguage")
}

/// `params.gameInfo.title`, when it is a non-empty string (the TS `||` fallback treats `''` as absent).
pub fn game_info_title(element: &Json) -> Option<&str> {
    let title = params(element)?.get("gameInfo")?.get("title")?.as_str()?;
    (!title.is_empty()).then_some(title)
}

/// `params.installDlcs`; absent or not an array is empty.
pub fn install_dlcs(element: &Json) -> Vec<&str> {
    param_strings(element, "installDlcs")
}

/// `params.sdlList`; absent or not an array is empty.
pub fn sdl_list(element: &Json) -> Vec<&str> {
    param_strings(element, "sdlList")
}

/// `params.dependencies`; absent or not an array is empty.
pub fn dependencies(element: &Json) -> Vec<&str> {
    param_strings(element, "dependencies")
}

/// `params.unattended`, only when it is a JSON `true` (the TS compares with `=== true`).
pub fn unattended(element: &Json) -> bool {
    params(element).and_then(|p| p.get("unattended")) == Some(&Json::Bool(true))
}

/// Whether the store's own client may own this install (the TS
/// `storeCapabilities[runner].installManagedExternally`). Steam is the only such runner.
pub fn is_steam_managed_externally(element: &Json) -> bool {
    runner(element) == Some("steam")
}

/// Whether the size text comes from the Steam store page (the TS
/// `storeCapabilities[runner].installSizeFromSteamStore`).
pub fn size_from_steam_store(element: &Json) -> bool {
    runner(element) == Some("steam")
}

/// Whether two elements are the same queue entry: same `params.appName` and `params.runner`, which
/// is what `addToQueue` replaces in place. An element missing either matches nothing.
pub fn same_entry(a: &Json, b: &Json) -> bool {
    match (app_name(a), runner(a)) {
        (Some(app), Some(store)) => app_name(b) == Some(app) && runner(b) == Some(store),
        _ => false,
    }
}

/// The `update` element for an installed game (the TS `buildUpdateQueueElement`), queued at `now_ms`.
///
/// `runner`, `path` and `platformToInstall` come from `game_info` (`runner`, `install.install_path`,
/// `install.platform`), and one it does not carry is left out, as a JS `undefined` is not serialised.
/// `params.unattended` is written only when `unattended` is true.
pub fn build_update_element(game_info: &Json, app_id: &str, unattended: bool, now_ms: u64) -> Json {
    let install = game_info.get("install");
    let mut params = Obj::new();
    params.insert_js("appName", Json::Str(app_id.to_string()));
    params.insert_js("gameInfo", game_info.clone());
    let placed = [
        ("runner", game_info.get("runner")),
        ("path", install.and_then(|i| i.get("install_path"))),
        ("platformToInstall", install.and_then(|i| i.get("platform"))),
    ];
    for (key, value) in placed {
        if let Some(value) = value {
            params.insert_js(key, value.clone());
        }
    }
    if unattended {
        params.insert_js("unattended", Json::Bool(true));
    }
    let mut element = Obj::new();
    element.insert_js("params", Json::Obj(params));
    element.insert_js("type", Json::Str("update".to_string()));
    element.insert_js("addToQueueTime", Json::Num(Num::U(now_ms)));
    element.insert_js("endTime", Json::Num(Num::U(0)));
    element.insert_js("startTime", Json::Num(Num::U(0)));
    Json::Obj(element)
}

fn set(element: &mut Json, key: &str, value: Json) -> bool {
    match element {
        Json::Obj(obj) => {
            obj.insert_js(key, value);
            true
        }
        _ => false,
    }
}

fn set_param(element: &mut Json, key: &str, value: Json) -> bool {
    let Json::Obj(obj) = element else {
        return false;
    };
    match obj.get_mut("params") {
        Some(params) => set(params, key, value),
        None => false,
    }
}

/// Sets `startTime`, in milliseconds since the epoch. `false` when `element` is not an object.
pub fn set_start_time(element: &mut Json, ms: u64) -> bool {
    set(element, "startTime", Json::Num(Num::U(ms)))
}

/// Sets `endTime`, in milliseconds since the epoch. `false` when `element` is not an object.
pub fn set_end_time(element: &mut Json, ms: u64) -> bool {
    set(element, "endTime", Json::Num(Num::U(ms)))
}

/// Sets `status`, or removes it for `None` (a JS `status: undefined` is not serialised).
pub fn set_status(element: &mut Json, status: Option<DmStatus>) -> bool {
    match (status, element) {
        (Some(status), element) => set(element, "status", Json::Str(status.as_str().into())),
        (None, Json::Obj(obj)) => {
            obj.remove("status");
            true
        }
        (None, _) => false,
    }
}

/// Sets `params.size`. `false` when there is no `params` object to set it on.
pub fn set_size(element: &mut Json, size: &str) -> bool {
    set_param(element, "size", Json::Str(size.to_string()))
}

/// Sets `params.dependencies`. `false` when there is no `params` object to set it on.
pub fn set_dependencies(element: &mut Json, dependencies: &[String]) -> bool {
    let items = dependencies.iter().cloned().map(Json::Str).collect();
    set_param(element, "dependencies", Json::Arr(items))
}

/// Whether the user paused this element (D-01). Only a JSON `true` counts.
pub fn user_paused(element: &Json) -> bool {
    element.get(USER_PAUSED) == Some(&Json::Bool(true))
}

/// Marks the element as paused by the user. `false` when `element` is not an object.
pub fn set_user_paused(element: &mut Json) -> bool {
    set(element, USER_PAUSED, Json::Bool(true))
}

/// Removes the user pause. `true` when the key was there.
pub fn strip_user_paused(element: &mut Json) -> bool {
    match element {
        Json::Obj(obj) => obj.remove(USER_PAUSED).is_some(),
        _ => false,
    }
}

/// Marks a history entry as done without the store having confirmed it. `false` when `element` is not an object.
pub fn set_unconfirmed(element: &mut Json) -> bool {
    set(element, UNCONFIRMED, Json::Bool(true))
}

/// Removes that mark. `true` when the key was there.
pub fn strip_unconfirmed(element: &mut Json) -> bool {
    match element {
        Json::Obj(obj) => obj.remove(UNCONFIRMED).is_some(),
        _ => false,
    }
}

/// Whether the element is marked as needing none of the GOG redistributables. Only a JSON `true`
/// counts.
pub fn needs_no_redist(element: &Json) -> bool {
    element.get(NEEDS_NO_REDIST) == Some(&Json::Bool(true))
}

/// Marks the element as needing none of the GOG redistributables. `false` when `element` is not an
/// object.
pub fn set_needs_no_redist(element: &mut Json) -> bool {
    set(element, NEEDS_NO_REDIST, Json::Bool(true))
}

/// Removes the redistributables mark. `true` when the key was there.
pub fn strip_needs_no_redist(element: &mut Json) -> bool {
    match element {
        Json::Obj(obj) => obj.remove(NEEDS_NO_REDIST).is_some(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_store::json::{self, to_compact_bytes};

    fn parse(text: &str) -> Json {
        json::parse(text.as_bytes()).expect("fixture parses")
    }

    fn text(value: &Json) -> String {
        String::from_utf8(to_compact_bytes(value)).unwrap()
    }

    #[test]
    fn readers_answer_from_a_full_element() {
        let e = parse(
            r#"{"type":"update","status":"paused","params":{"appName":"g1","runner":"gog","path":"/games","platformToInstall":"Windows","size":"2 GB","build":"b","branch":"beta","installLanguage":"en","gameInfo":{"title":"One"},"installDlcs":["d1","d2"],"sdlList":["s"],"dependencies":["DOTNET"],"unattended":true}}"#,
        );
        assert_eq!(kind(&e), Some(Kind::Update));
        assert_eq!(status(&e), Some(DmStatus::Paused));
        assert_eq!(app_name(&e), Some("g1"));
        assert_eq!(runner(&e), Some("gog"));
        assert_eq!(install_path(&e), Some("/games"));
        assert_eq!(platform(&e), Some("Windows"));
        assert_eq!(size(&e), Some("2 GB"));
        assert_eq!(build(&e), Some("b"));
        assert_eq!(branch(&e), Some("beta"));
        assert_eq!(install_language(&e), Some("en"));
        assert_eq!(game_info_title(&e), Some("One"));
        assert_eq!(install_dlcs(&e), ["d1", "d2"]);
        assert_eq!(sdl_list(&e), ["s"]);
        assert_eq!(dependencies(&e), ["DOTNET"]);
        assert!(unattended(&e));
    }

    #[test]
    fn a_wrong_shape_answers_none_and_never_panics() {
        for raw in [
            "null",
            "7",
            "[]",
            "{}",
            r#"{"type":3,"status":true,"params":"x"}"#,
            r#"{"params":{"appName":1,"runner":null,"installDlcs":"d","unattended":"yes","gameInfo":{"title":""}}}"#,
        ] {
            let e = parse(raw);
            assert_eq!(kind(&e), None, "{raw}");
            assert_eq!(status(&e), None, "{raw}");
            assert_eq!(app_name(&e), None, "{raw}");
            assert_eq!(runner(&e), None, "{raw}");
            assert_eq!(game_info_title(&e), None, "{raw}");
            assert!(install_dlcs(&e).is_empty(), "{raw}");
            assert!(!unattended(&e), "{raw}");
            assert!(!user_paused(&e), "{raw}");
            assert!(!same_entry(&e, &e), "{raw}");
        }
    }

    #[test]
    fn only_steam_is_managed_externally() {
        for (store, expected) in [
            ("steam", true),
            ("gog", false),
            ("legendary", false),
            ("nile", false),
            ("sideload", false),
        ] {
            let e = parse(&format!(r#"{{"params":{{"runner":"{store}"}}}}"#));
            assert_eq!(is_steam_managed_externally(&e), expected, "{store}");
            assert_eq!(size_from_steam_store(&e), expected, "{store}");
        }
    }

    #[test]
    fn same_entry_needs_the_app_and_the_runner() {
        let gog = parse(r#"{"params":{"appName":"a","runner":"gog"}}"#);
        let nile = parse(r#"{"params":{"appName":"a","runner":"nile"}}"#);
        let other = parse(r#"{"params":{"appName":"b","runner":"gog"}}"#);
        assert!(same_entry(&gog, &gog.clone()));
        assert!(!same_entry(&gog, &nile));
        assert!(!same_entry(&gog, &other));
    }

    #[test]
    fn setters_keep_every_other_key_in_place() {
        let mut e = parse(
            r#"{"z":1,"startTime":0,"params":{"future":true,"size":"?? MB","appName":"a"},"endTime":0,"a":2}"#,
        );
        assert!(set_start_time(&mut e, 1700000000123));
        assert!(set_end_time(&mut e, 1700000000456));
        assert!(set_size(&mut e, "3 GB"));
        assert!(set_dependencies(&mut e, &["ISI".to_string()]));
        assert!(set_status(&mut e, Some(DmStatus::Done)));
        assert_eq!(
            text(&e),
            r#"{"z":1,"startTime":1700000000123,"params":{"future":true,"size":"3 GB","appName":"a","dependencies":["ISI"]},"endTime":1700000000456,"a":2,"status":"done"}"#
        );
        assert!(set_status(&mut e, None));
        assert_eq!(e.get("status"), None);
    }

    #[test]
    fn setters_refuse_a_value_they_cannot_hold() {
        let mut scalar = Json::Null;
        assert!(!set_start_time(&mut scalar, 1));
        assert!(!set_user_paused(&mut scalar));
        assert!(!set_unconfirmed(&mut scalar));
        assert!(!set_status(&mut scalar, None));
        let mut no_params = parse("{}");
        assert!(!set_size(&mut no_params, "1 GB"));
        assert_eq!(no_params, parse("{}"));
    }

    #[test]
    fn user_pause_is_set_read_and_stripped() {
        let mut e = parse(r#"{"type":"install","future":1}"#);
        assert!(!user_paused(&e));
        assert!(set_user_paused(&mut e));
        assert!(user_paused(&e));
        assert_eq!(
            text(&e),
            r#"{"type":"install","future":1,"userPaused":true}"#
        );
        assert!(strip_user_paused(&mut e));
        assert!(!strip_user_paused(&mut e));
        assert!(set_unconfirmed(&mut e));
        assert_eq!(e.get(UNCONFIRMED), Some(&Json::Bool(true)));
        assert!(strip_unconfirmed(&mut e));
        assert!(!strip_unconfirmed(&mut e));
        assert_eq!(text(&e), r#"{"type":"install","future":1}"#);
    }

    #[test]
    fn an_update_element_takes_its_place_from_the_installed_game() {
        let info = parse(
            r#"{"app_name":"g1","runner":"steam","install":{"install_path":"/p","platform":"Windows"}}"#,
        );
        let e = build_update_element(&info, "g1", false, 1700000000123);
        assert_eq!(
            text(&e),
            r#"{"params":{"appName":"g1","gameInfo":{"app_name":"g1","runner":"steam","install":{"install_path":"/p","platform":"Windows"}},"runner":"steam","path":"/p","platformToInstall":"Windows"},"type":"update","addToQueueTime":1700000000123,"endTime":0,"startTime":0}"#
        );
        assert_eq!(kind(&e), Some(Kind::Update));
        assert!(!unattended(&e));
    }

    #[test]
    fn an_update_element_is_unattended_only_when_asked() {
        let info =
            parse(r#"{"runner":"steam","install":{"install_path":"/p","platform":"Windows"}}"#);
        let asked = build_update_element(&info, "g1", true, 1);
        assert!(unattended(&asked));
        let not_asked = build_update_element(&info, "g1", false, 1);
        assert!(params(&not_asked).is_some_and(|p| !p.contains_key("unattended")));
    }

    #[test]
    fn an_update_element_leaves_out_what_the_game_does_not_carry() {
        let e = build_update_element(&parse(r#"{"runner":"steam"}"#), "g1", false, 1);
        assert_eq!(runner(&e), Some("steam"));
        assert_eq!(install_path(&e), None);
        assert_eq!(platform(&e), None);
        assert!(params(&e).is_some_and(|p| !p.contains_key("path")));
    }

    #[test]
    fn the_redist_mark_is_set_read_and_stripped() {
        let mut e = parse(r#"{"type":"install"}"#);
        assert!(!needs_no_redist(&e));
        assert!(set_needs_no_redist(&mut e));
        assert!(needs_no_redist(&e));
        assert_eq!(text(&e), r#"{"type":"install","needsNoRedist":true}"#);
        assert!(strip_needs_no_redist(&mut e));
        assert!(!strip_needs_no_redist(&mut e));
        assert!(!needs_no_redist(&parse(r#"{"needsNoRedist":"true"}"#)));
    }

    #[test]
    fn a_start_time_of_zero_is_none() {
        assert_eq!(start_time(&parse(r#"{"startTime":1700}"#)), Some(1700));
        for raw in [r#"{"startTime":0}"#, r#"{"startTime":"1"}"#, "{}"] {
            assert_eq!(start_time(&parse(raw)), None, "{raw}");
        }
    }

    #[test]
    fn a_non_boolean_user_pause_is_not_a_pause() {
        for raw in [r#"{"userPaused":"true"}"#, r#"{"userPaused":1}"#] {
            assert!(!user_paused(&parse(raw)), "{raw}");
        }
    }
}
