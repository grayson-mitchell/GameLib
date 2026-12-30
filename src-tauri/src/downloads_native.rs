//! Argument validators for the download manager's entry points (Phase 93, STO-04, D-10): the renderer's `install` and
//! `updateGame` arguments and the queue element `downloads_enqueue` carries.
//!
//! [`valid_install_args`] and [`valid_update_args`] were written to accept and reject what the zod tuples
//! `installAsyncArgs.install` and `installAsyncArgs.updateGame` did, before 93-17 moved both channels to Rust and retired
//! those tuples: unknown keys are refused at every level but `dlcList`'s elements, strings are bounded in code points (as
//! zod 4 counted them), and `gameInfo` is checked against the shape its own `runner` names.
//! `src/common/__fixtures__/installArgsCases.json` holds the shared cases, and the test below is its one consumer.
//!
//! `path` is a bounded string and may be relative (the handler owns that refusal and its dialog). These add one check the
//! zod tuples never made: `runner` must equal `gameInfo.runner` (`runner_matches`, T-93-12), both in the renderer's
//! arguments and in a queue element's `params`.
//!
//! A verdict is a boolean: nothing here reports what was wrong, so no argument text can reach a log (T-93-12).
//!
//! [`note_queued_update`] is what a queued element changes besides the queue: an attended Steam update re-arms the game's
//! auto-update (98.2-21), and an attended Epic, GOG or Amazon update holds it.

use gamelib_app::uninstall::Runner;
use serde_json::Value;

use crate::sideload_dispatch::{
    art_url, boolean, install_platform, mac_arch, non_empty_text, number, overrides, prose_text,
    short_text, strict_object, text_within, texts_4096, FieldCheck, EXTRA_INFO_FIELDS,
    INSTALLED_INFO_FIELDS,
};
use crate::updates_native::{clear_attempt, hold_store_update};

type Field = (&'static str, bool, FieldCheck);

/// `z.strictObject({ ...base, ...more })` where no key of `more` is in `base`.
fn strict_union(value: &Value, parts: &[&[Field]]) -> bool {
    let fields: Vec<Field> = parts.iter().flat_map(|part| part.iter().copied()).collect();
    strict_object(value, &fields)
}

fn text_256(value: &Value) -> bool {
    text_within(value, 256)
}

fn text_1024(value: &Value) -> bool {
    text_within(value, 1024)
}

/// `str().nullable()`.
fn nullable_text(value: &Value) -> bool {
    value.is_null() || short_text(value)
}

/// `runnerArg()`.
fn runner(value: &Value) -> bool {
    matches!(
        value.as_str(),
        Some("legendary" | "gog" | "sideload" | "nile" | "steam")
    )
}

/// The runner literal of a game info is what picked its shape, so by the time a field list reads it, it has matched.
fn discriminant(value: &Value) -> bool {
    value.is_string()
}

fn base_install(value: &Value) -> bool {
    strict_object(value, INSTALLED_INFO_FIELDS)
}

fn steam_install(value: &Value) -> bool {
    const MORE: &[Field] = &[
        ("steamResumePending", false, boolean),
        ("steamResumeTargetSteamappsDir", false, short_text),
        ("steamResumeInstalldir", false, short_text),
        ("steamResumeInstalledAtStart", false, boolean),
    ];
    strict_union(value, &[INSTALLED_INFO_FIELDS, MORE])
}

fn cyberpunk(value: &Value) -> bool {
    const FIELDS: &[Field] = &[
        ("modsEnabled", true, boolean),
        ("modsToLoad", true, texts_4096),
    ];
    strict_object(value, FIELDS)
}

fn gog_install(value: &Value) -> bool {
    const MORE: &[Field] = &[
        ("isDosbox", false, boolean),
        ("dosboxConf", false, texts_4096),
        ("installedWithDLCs", false, boolean),
        ("installedDLCs", false, texts_4096),
        ("versionEtag", false, short_text),
        ("buildId", false, short_text),
        ("pinnedVersion", false, boolean),
        ("cyberpunk", false, cyberpunk),
    ];
    strict_union(value, &[INSTALLED_INFO_FIELDS, MORE])
}

fn base_extra(value: &Value) -> bool {
    strict_object(value, EXTRA_INFO_FIELDS)
}

fn steam_extra(value: &Value) -> bool {
    const MORE: &[Field] = &[
        ("steamPlaytimeMinutes", false, number),
        ("steamLastPlayed", false, number),
    ];
    strict_union(value, &[EXTRA_INFO_FIELDS, MORE])
}

fn save_locations(value: &Value) -> bool {
    const FIELDS: &[Field] = &[("name", true, short_text), ("location", true, short_text)];
    value.as_array().is_some_and(|list| {
        list.len() <= 4096 && list.iter().all(|entry| strict_object(entry, FIELDS))
    })
}

/// `epicDlcMetadataArg()`: a bounded array of objects, whatever keys they carry.
fn dlc_list(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|list| list.len() <= 4096 && list.iter().all(Value::is_object))
}

/// `gameInfoCoreShape` without `runner`, `install` and `extra`, which each member of the union supplies.
const CORE: &[Field] = &[
    ("store_url", false, short_text),
    ("app_name", true, non_empty_text),
    ("art_cover", true, art_url),
    ("art_logo", false, art_url),
    ("art_background", false, art_url),
    ("art_icon", false, art_url),
    ("art_square", true, art_url),
    ("cloud_save_enabled", false, boolean),
    ("developer", false, short_text),
    ("folder_name", false, short_text),
    ("is_installed", true, boolean),
    ("save_folder", false, short_text),
    ("title", true, short_text),
    ("canRunOffline", true, boolean),
    ("thirdPartyManagedApp", false, short_text),
    ("is_mac_native", false, boolean),
    ("mac_arch", false, mac_arch),
    ("is_linux_native", false, boolean),
    ("is_windows_native", false, boolean),
    ("metacritic_score", false, number),
    ("description", false, prose_text),
    ("version", false, short_text),
    ("overrides", false, overrides),
    ("runner", true, discriminant),
];

const COMMON_INSTALL_AND_EXTRA: &[Field] = &[
    ("install", true, base_install),
    ("extra", false, base_extra),
];

/// `gameInfoSchema`: the discriminated union over `runner`.
fn game_info(value: &Value) -> bool {
    const STEAM: &[Field] = &[
        ("install", true, steam_install),
        ("extra", false, steam_extra),
        ("installable", false, boolean),
        ("is_delisted", false, boolean),
        ("steamPlatformsCaptured", false, boolean),
    ];
    const GOG: &[Field] = &[
        ("install", true, gog_install),
        ("extra", false, base_extra),
        ("gog_save_location", false, save_locations),
    ];
    const LEGENDARY: &[Field] = &[
        ("namespace", false, short_text),
        ("save_path", false, nullable_text),
        ("isEAManaged", false, boolean),
        ("isUbisoftManaged", false, boolean),
        ("dlcList", false, dlc_list),
    ];
    const SIDELOAD: &[Field] = &[
        ("browserUrl", false, short_text),
        ("customUserAgent", false, short_text),
        ("launchFullScreen", false, boolean),
    ];
    match value.get("runner").and_then(Value::as_str) {
        Some("steam") => strict_union(value, &[CORE, STEAM]),
        Some("gog") => strict_union(value, &[CORE, GOG]),
        Some("legendary") => strict_union(value, &[CORE, COMMON_INSTALL_AND_EXTRA, LEGENDARY]),
        Some("nile") => strict_union(value, &[CORE, COMMON_INSTALL_AND_EXTRA]),
        Some("sideload") => strict_union(value, &[CORE, COMMON_INSTALL_AND_EXTRA, SIDELOAD]),
        _ => false,
    }
}

/// `installFields` without `path` and `platformToInstall`, the two keys `updateGame` makes optional.
const PARAMS: &[Field] = &[
    ("appName", true, non_empty_text),
    ("runner", true, runner),
    ("gameInfo", true, game_info),
    ("installDlcs", false, texts_4096),
    ("sdlList", false, texts_4096),
    ("installLanguage", false, text_256),
    ("branch", false, text_1024),
    ("build", false, text_1024),
    ("dependencies", false, texts_4096),
    ("steamForceWindowsViaBottle", false, boolean),
    ("steamOptInDlc", false, texts_4096),
    ("size", false, text_256),
];

const fn placed(required: bool) -> [Field; 2] {
    [
        ("path", required, short_text),
        ("platformToInstall", required, install_platform),
    ]
}

/// T-93-12: `params.runner` must name the same runner as `params.gameInfo.runner`.
fn runner_matches(params: &Value) -> bool {
    let named = params.get("runner").and_then(Value::as_str);
    named.is_some() && named == params.pointer("/gameInfo/runner").and_then(Value::as_str)
}

/// Whether `args` is what `installAsyncArgs.install` accepts: one strict `installFields` object.
pub(crate) fn valid_install_args(args: &[Value]) -> bool {
    matches!(args, [params] if strict_union(params, &[PARAMS, &placed(true)]) && runner_matches(params))
}

/// Whether `args` is what `installAsyncArgs.updateGame` accepts: as an install, with `path` and `platformToInstall` optional.
pub(crate) fn valid_update_args(args: &[Value]) -> bool {
    matches!(args, [params] if strict_union(params, &[PARAMS, &placed(false)]) && runner_matches(params))
}

/// What only a queue element's `params` may carry beyond the renderer's arguments: `unattended`, set by the auto-update.
const QUEUED_PARAMS: &[Field] = &[("unattended", false, boolean)];

fn install_params(value: &Value) -> bool {
    strict_union(value, &[PARAMS, &placed(true), QUEUED_PARAMS]) && runner_matches(value)
}

fn update_params(value: &Value) -> bool {
    strict_union(value, &[PARAMS, &placed(false), QUEUED_PARAMS]) && runner_matches(value)
}

/// What an update the user started does to the game's auto-update. A Steam one re-arms it: the recorded attempt is
/// dropped. An Epic, GOG or Amazon one holds it: the version then on offer counts as tried. An unattended update, an
/// install and a sideloaded game change nothing. Called once an element is queued, from async code too: it blocks on
/// nothing.
pub(crate) fn note_queued_update(element: &Value) {
    let text = |pointer: &str| element.pointer(pointer).and_then(Value::as_str);
    let attended = element.pointer("/params/unattended") != Some(&Value::Bool(true));
    if text("/type") != Some("update") || !attended {
        return;
    }
    let Some(app_id) = text("/params/appName") else {
        return;
    };
    match text("/params/runner").and_then(Runner::parse) {
        Some(Runner::Steam) => clear_attempt(app_id),
        Some(runner @ (Runner::Legendary | Runner::Gog | Runner::Nile)) => {
            let game_info = element.pointer("/params/gameInfo").unwrap_or(&Value::Null);
            hold_store_update(runner, app_id, game_info);
        }
        Some(Runner::Sideload) | None => {}
    }
}

/// `DMStatus`.
fn status(value: &Value) -> bool {
    matches!(value.as_str(), Some("done" | "error" | "abort" | "paused"))
}

/// Whether `element` is a `DMQueueElement`: `type`, the three times, an optional `status`, and `params` checked as the
/// arguments of an install or, for `type: update`, of an update. An update's `path` and `platformToInstall` come from the
/// installed game and can be absent there.
pub(crate) fn valid_queue_element(element: &Value) -> bool {
    let params: FieldCheck = match element.get("type").and_then(Value::as_str) {
        Some("install") => install_params,
        Some("update") => update_params,
        _ => return false,
    };
    let fields: [Field; 6] = [
        ("type", true, discriminant),
        ("params", true, params),
        ("addToQueueTime", true, number),
        ("startTime", true, number),
        ("endTime", true, number),
        ("status", false, status),
    ];
    strict_object(element, &fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CASES: &str = include_str!("../../src/common/__fixtures__/installArgsCases.json");

    #[test]
    fn every_shared_case_gets_the_verdict_the_zod_tuple_gives() {
        let cases: Vec<Value> = serde_json::from_str(CASES).expect("the case file");
        assert!(cases.len() >= 20);
        let mut wrong = Vec::new();
        for case in &cases {
            let args = case["args"].as_array().expect("args");
            let verdict = match case["channel"].as_str() {
                Some("install") => valid_install_args(args),
                Some("updateGame") => valid_update_args(args),
                other => panic!("unknown channel {other:?}"),
            };
            if verdict != case["valid"].as_bool().expect("valid") {
                wrong.push(format!("{}: got {verdict}", case["name"]));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    fn params() -> Value {
        json!({
            "appName": "a",
            "runner": "gog",
            "path": "/games",
            "platformToInstall": "windows",
            "gameInfo": {
                "runner": "gog",
                "app_name": "a",
                "art_cover": "",
                "art_square": "",
                "install": {},
                "is_installed": false,
                "title": "A",
                "canRunOffline": true,
            },
        })
    }

    fn element(kind: &str, params: Value) -> Value {
        json!({
            "type": kind,
            "params": params,
            "addToQueueTime": 1,
            "startTime": 0,
            "endTime": 0,
        })
    }

    #[test]
    fn a_queue_element_of_either_type_is_accepted() {
        assert!(valid_queue_element(&element("install", params())));
        assert!(valid_queue_element(&element("update", params())));
        let mut unattended = params();
        unattended["unattended"] = json!(true);
        assert!(valid_queue_element(&element("update", unattended)));
        let mut settled = element("install", params());
        settled["status"] = json!("done");
        assert!(valid_queue_element(&settled));
    }

    #[test]
    fn only_an_update_element_may_leave_out_path_and_platform() {
        for key in ["path", "platformToInstall"] {
            let mut bare = params();
            bare.as_object_mut().unwrap().remove(key);
            assert!(!valid_queue_element(&element("install", bare.clone())));
            assert!(valid_queue_element(&element("update", bare)));
        }
    }

    #[test]
    fn a_malformed_queue_element_is_refused() {
        let good = element("install", params());
        for key in ["type", "params", "addToQueueTime", "startTime", "endTime"] {
            let mut missing = good.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(!valid_queue_element(&missing), "without {key}");
        }
        for (key, value) in [
            ("type", json!("uninstall")),
            ("addToQueueTime", json!("1")),
            ("startTime", json!(null)),
            ("endTime", json!(true)),
            ("status", json!("running")),
            ("extra", json!(1)),
            ("params", json!([])),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(!valid_queue_element(&bad), "with {key}");
        }
        assert!(!valid_queue_element(&json!(null)));
    }

    #[test]
    fn a_queue_elements_params_are_as_strict_as_the_arguments() {
        let mut unknown = params();
        unknown["shell"] = json!("x");
        assert!(!valid_queue_element(&element("install", unknown)));
        let mut nested = params();
        nested["gameInfo"]["install"]["shell"] = json!("x");
        assert!(!valid_queue_element(&element("update", nested)));
    }

    #[test]
    fn a_runner_mismatch_is_refused_at_every_door() {
        const RUNNERS: [&str; 5] = ["legendary", "gog", "sideload", "nile", "steam"];
        for runner in RUNNERS {
            for info_runner in RUNNERS {
                let mut args = params();
                args["runner"] = json!(runner);
                args["gameInfo"]["runner"] = json!(info_runner);
                let same = runner == info_runner;
                let pair = format!("runner {runner}, gameInfo.runner {info_runner}");
                let list = [args.clone()];
                assert_eq!(valid_install_args(&list), same, "install args: {pair}");
                assert_eq!(valid_update_args(&list), same, "update args: {pair}");
                for kind in ["install", "update"] {
                    let queued = element(kind, args.clone());
                    assert_eq!(valid_queue_element(&queued), same, "{kind} element: {pair}");
                }
            }
        }
    }

    #[test]
    fn downloads_native_an_attended_steam_update_clears_the_recorded_attempt() {
        // Ids of this test's own: the attempt map is the process's.
        let attempts = crate::updates_native::session_attempts();
        let queued = |kind: &str, runner: &str, app: &str, unattended: bool| {
            attempts.note(app, Some("123"));
            let mut params = json!({ "appName": app, "runner": runner });
            if unattended {
                params["unattended"] = json!(true);
            }
            note_queued_update(&element(kind, params));
            attempts.was_attempted(app, Some("123"))
        };
        assert!(!queued("update", "steam", "93001", false));
        assert!(queued("update", "steam", "93002", true));
        assert!(queued("install", "steam", "93003", false));
        assert!(queued("update", "gog", "93004", false));
    }

    #[test]
    fn unattended_is_not_a_renderer_argument() {
        let mut unattended = params();
        unattended["unattended"] = json!(true);
        assert!(!valid_install_args(&[unattended.clone()]));
        assert!(!valid_update_args(&[unattended]));
    }
}
