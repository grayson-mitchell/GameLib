//! `buildGameScopeCommand` and `probeGamescopeHelp` (`gamescopeCommand.ts`). Gamescope has no version
//! option and changed its CLI in 3.12, so, like Lutris, the `--help` text decides.

use std::time::Duration;

use gamelib_core::process::{ProcSpec, SpecRunner};
use gamelib_engine::jsutil::js_truthy;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::wrappers::{split, UnreadableSetting};
use crate::runner::sanitize::js_number;

/// How long `gamescope --help` may run before the probe gives up (D-21).
pub const HELP_TIMEOUT: Duration = Duration::from_millis(5_000);

/// The label the probe's child carries in the registry of spawned helpers.
pub const HELP_LABEL: &str = "gamescope-help";

/// The `GameSettings.gamescope` fields the command reads. A missing field is the empty string, a falsy
/// value in the TS; unknown fields are ignored (the full settings object is passed through).
///
/// The group comes from a user-editable `GamesConfig/<app>.json`, where a field can hold a value the UI
/// never writes (a number where it writes text, `null` for an empty field, `1` for a switch). The TS
/// read each field as it was, so each field here has its own lenient decoder, and one malformed field
/// costs at most its own flag instead of the whole launch:
/// - the three switches follow JS truthiness (`0`, `null`, `""` off; `1`, `"yes"`, `[]` on);
/// - the six values (`gameWidth` ... `fpsLimiterNoFocus`) are `None` when JS-falsy (no flag) and
///   otherwise `Some` of their JS `String()` text, because a truthy value whose text is empty (`[]`) still
///   pushed its flag, and the text is what Node's spawn hands the child;
/// - `windowType` and `upscaleMethod` keep a string only (the TS compared with `===`), else empty;
/// - `additionalOptions` stays strict: the TS split it with shlex, which threw on a value that is not
///   text, so a non-string non-null value is still a decode error (`null` is no extra arguments).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamescopeSettings {
    #[serde(default, deserialize_with = "js_switch")]
    pub enable_upscaling: bool,
    #[serde(default, deserialize_with = "js_switch")]
    pub enable_limiter: bool,
    #[serde(default, deserialize_with = "js_switch")]
    pub enable_force_grab_cursor: bool,
    #[serde(default, deserialize_with = "string_only")]
    pub window_type: String,
    #[serde(default, deserialize_with = "js_text")]
    pub game_width: Option<String>,
    #[serde(default, deserialize_with = "js_text")]
    pub game_height: Option<String>,
    #[serde(default, deserialize_with = "js_text")]
    pub upscale_width: Option<String>,
    #[serde(default, deserialize_with = "js_text")]
    pub upscale_height: Option<String>,
    #[serde(default, deserialize_with = "string_only")]
    pub upscale_method: String,
    #[serde(default, deserialize_with = "js_text")]
    pub fps_limiter: Option<String>,
    #[serde(default, deserialize_with = "js_text")]
    pub fps_limiter_no_focus: Option<String>,
    #[serde(default)]
    pub additional_options: Option<String>,
}

/// A switch: the JS truthiness of whatever the file holds.
fn js_switch<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(js_truthy(&Value::deserialize(deserializer)?))
}

/// A value field: `None` when JS-falsy (the TS pushed no flag), else the `String()` text of the value.
fn js_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(js_truthy(&value).then(|| js_string(&value)))
}

/// A field the TS compared with `===` against strings: a string as it is, anything else matches nothing.
fn string_only<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(text) => text,
        _ => String::new(),
    })
}

/// `String(value)` for a JSON value: a number as ECMAScript prints it, a list as its elements' text
/// joined by `,` (`null` elements empty), an object as `[object Object]`.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), js_number),
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// The gamescope argv: `bin`, the flags the settings ask for in the TS order, `split(additionalOptions)`
/// and a final `--`. The old (< 3.12) CLI is used unless `help_stderr` lists `-F, --filter`. Additional
/// options that do not split (an unterminated quote, a lone trailing backslash) are an error that names
/// the setting and never carries its text (quick 261129-adw).
pub fn build_gamescope_command(
    bin: &str,
    settings: &GamescopeSettings,
    help_stderr: &str,
    show_mangohud: bool,
) -> Result<Vec<String>, UnreadableSetting> {
    let old_version = !help_stderr.contains("-F, --filter");
    let mut cmd: Vec<String> = vec![bin.to_string()];
    let mut push = |parts: &[&str]| cmd.extend(parts.iter().map(|p| p.to_string()));

    if settings.enable_upscaling {
        // game res
        if let Some(text) = &settings.game_width {
            push(&["-w", text]);
        }
        if let Some(text) = &settings.game_height {
            push(&["-h", text]);
        }
        // gamescope res
        if let Some(text) = &settings.upscale_width {
            push(&["-W", text]);
        }
        if let Some(text) = &settings.upscale_height {
            push(&["-H", text]);
        }
        // upscale method
        match (settings.upscale_method.as_str(), old_version) {
            ("fsr", true) => push(&["-U"]),
            ("fsr", false) => push(&["-F", "fsr"]),
            ("nis", true) => push(&["-Y"]),
            ("nis", false) => push(&["-F", "nis"]),
            ("integer", true) => push(&["-i"]),
            ("integer", false) => push(&["-S", "integer"]),
            // Stretch is not in the old CLI.
            ("stretch", false) => push(&["-S", "stretch"]),
            _ => {}
        }
        // window type
        match settings.window_type.as_str() {
            "fullscreen" => push(&["-f"]),
            "borderless" => push(&["-b"]),
            _ => {}
        }
    }

    if settings.enable_limiter {
        if let Some(text) = &settings.fps_limiter {
            push(&["-r", text]);
        }
        if let Some(text) = &settings.fps_limiter_no_focus {
            push(&["-o", text]);
        }
    }

    if settings.enable_force_grab_cursor {
        push(&["--force-grab-cursor"]);
    }
    if show_mangohud {
        push(&["--mangoapp"]);
    }

    let additional = split(settings.additional_options.as_deref().unwrap_or(""))
        .map_err(|cause| UnreadableSetting::GamescopeOptions { cause })?;
    cmd.extend(additional);
    // Note: needs to be the last option.
    cmd.push("--".to_string());
    Ok(cmd)
}

/// The `gamescope --help` text that decides the CLI generation. The child is a helper (the context's
/// `SpecRunner` spawns through `gamelib-proc`) with a 5 s timeout. A timeout, a cancel or a spawn error
/// degrades to `""` (the old-CLI flag set) rather than failing the launch.
pub async fn probe_gamescope_help(proc: &dyn SpecRunner, bin: &str) -> String {
    let mut spec = ProcSpec::new(HELP_LABEL, bin);
    spec.argv = vec!["--help".to_string()];
    spec.timeout = Some(HELP_TIMEOUT);
    let out = proc.run(spec, None).await;
    // `code: None` is a spawn failure (the reason is in stderr) or a child a signal ended: the TS
    // `catch` answered '' for the first and had no stderr worth reading for the second.
    if out.timed_out || out.cancelled || out.code.is_none() {
        return String::new();
    }
    out.stderr
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builders::wrappers::ShlexError;
    use gamelib_core::process::SpecOutput;
    use gamelib_engine::testing::ScriptedSpecRunner;

    fn settings(json: serde_json::Value) -> GamescopeSettings {
        serde_json::from_value(json).unwrap()
    }

    fn build(json: serde_json::Value, help: &str, mango: bool) -> Vec<String> {
        build_gamescope_command("/usr/bin/gamescope", &settings(json), help, mango).unwrap()
    }

    const NEW: &str = "usage ... -F, --filter ...";

    #[test]
    fn nothing_enabled_is_the_bin_and_the_separator() {
        assert_eq!(
            build(serde_json::json!({}), NEW, false),
            ["/usr/bin/gamescope", "--"]
        );
    }

    #[test]
    fn the_help_text_picks_the_cli_generation_for_each_method() {
        let go = |method: &str, help: &str| {
            build(
                serde_json::json!({"enableUpscaling": true, "upscaleMethod": method}),
                help,
                false,
            )[1..]
                .to_vec()
        };
        assert_eq!(go("fsr", NEW), ["-F", "fsr", "--"]);
        assert_eq!(go("fsr", ""), ["-U", "--"]);
        assert_eq!(go("nis", ""), ["-Y", "--"]);
        assert_eq!(go("integer", ""), ["-i", "--"]);
        assert_eq!(go("integer", NEW), ["-S", "integer", "--"]);
        assert_eq!(go("stretch", ""), ["--"]);
        assert_eq!(go("stretch", NEW), ["-S", "stretch", "--"]);
    }

    #[test]
    fn flags_follow_the_ts_order_and_additional_options_come_last() {
        let got = build(
            serde_json::json!({
                "enableUpscaling": true, "gameWidth": "1280", "gameHeight": "720",
                "upscaleWidth": "1920", "upscaleHeight": "1080", "windowType": "borderless",
                "enableLimiter": true, "fpsLimiter": "60", "fpsLimiterNoFocus": "15",
                "enableForceGrabCursor": true, "additionalOptions": "--foo \"bar baz\""
            }),
            NEW,
            true,
        );
        assert_eq!(
            got,
            [
                "/usr/bin/gamescope",
                "-w",
                "1280",
                "-h",
                "720",
                "-W",
                "1920",
                "-H",
                "1080",
                "-b",
                "-r",
                "60",
                "-o",
                "15",
                "--force-grab-cursor",
                "--mangoapp",
                "--foo",
                "bar baz",
                "--"
            ]
        );
    }

    #[test]
    fn additional_options_that_do_not_split_are_an_error_naming_the_setting() {
        let build_with = |options: &str| {
            build_gamescope_command(
                "g",
                &settings(serde_json::json!({"additionalOptions": options})),
                "",
                false,
            )
            .unwrap_err()
        };
        let quote = build_with("--foo \"bar");
        assert_eq!(
            quote,
            UnreadableSetting::GamescopeOptions {
                cause: ShlexError::QuotedEof
            }
        );
        assert_eq!(
            quote.message(),
            "The Gamescope additional options have an unterminated quote. Fix them in the game's settings, under Gamescope, and launch again."
        );
        let backslash = build_with("--foo bar\\");
        assert_eq!(
            backslash,
            UnreadableSetting::GamescopeOptions {
                cause: ShlexError::EscapeEof
            }
        );
        assert_eq!(
            backslash.message(),
            "The Gamescope additional options end in a lone backslash. Fix them in the game's settings, under Gamescope, and launch again."
        );
        for err in [quote, backslash] {
            assert!(!err.message().contains("--foo"));
            assert!(!err.message().contains("bar"));
        }
    }

    fn decode(json: &str) -> Result<GamescopeSettings, serde_json::Error> {
        serde_json::from_str(json)
    }

    fn build_text(json: &str) -> Vec<String> {
        build_gamescope_command("g", &decode(json).unwrap(), NEW, false).unwrap()
    }

    #[test]
    fn a_number_or_null_in_a_value_field_is_its_text_or_no_flag() {
        // The number 0 is falsy (no flag); the string "0" is not.
        assert_eq!(
            build_text(
                r#"{"enableUpscaling": true, "gameWidth": 1920, "gameHeight": null,
                    "upscaleWidth": 0, "upscaleHeight": "0"}"#
            ),
            ["g", "-w", "1920", "-H", "0", "--"]
        );
    }

    #[test]
    fn a_float_reads_the_way_js_prints_it() {
        // Expected texts from `node -p`: String(JSON.parse("60.0")) is "60", String(1e21) is "1e+21".
        assert_eq!(
            build_text(r#"{"enableLimiter": true, "fpsLimiter": 60.0, "fpsLimiterNoFocus": 1e21}"#),
            ["g", "-r", "60", "-o", "1e+21", "--"]
        );
    }

    #[test]
    fn a_list_an_object_and_a_boolean_in_a_value_field_read_as_their_js_text() {
        assert_eq!(
            build_text(
                r#"{"enableUpscaling": true, "gameWidth": true, "gameHeight": false,
                    "upscaleWidth": [1920, 1080], "upscaleHeight": []}"#
            ),
            ["g", "-w", "true", "-W", "1920,1080", "-H", "", "--"]
        );
        assert_eq!(
            build_text(r#"{"enableLimiter": true, "fpsLimiter": {}}"#),
            ["g", "-r", "[object Object]", "--"]
        );
    }

    #[test]
    fn the_switches_follow_js_truthiness() {
        for on in ["1", "\"yes\"", "[]", "{}", "true"] {
            let got = build_text(&format!(r#"{{"enableLimiter": {on}, "fpsLimiter": "60"}}"#));
            assert_eq!(got, ["g", "-r", "60", "--"], "{on} turns it on");
        }
        for off in ["0", "null", "\"\"", "false"] {
            let got = build_text(&format!(
                r#"{{"enableLimiter": {off}, "fpsLimiter": "60"}}"#
            ));
            assert_eq!(got, ["g", "--"], "{off} leaves it off");
        }
        assert_eq!(
            build_text(r#"{"enableForceGrabCursor": 1}"#),
            ["g", "--force-grab-cursor", "--"]
        );
    }

    #[test]
    fn only_a_string_selects_a_method_or_window_type() {
        assert_eq!(
            build_text(
                r#"{"enableUpscaling": true, "upscaleMethod": ["fsr"], "windowType": {"type": "fullscreen"}}"#
            ),
            ["g", "--"]
        );
        assert_eq!(
            build_text(r#"{"enableUpscaling": true, "upscaleMethod": 1, "windowType": 2}"#),
            ["g", "--"]
        );
        assert_eq!(
            build_text(
                r#"{"enableUpscaling": true, "upscaleMethod": "fsr", "windowType": "fullscreen"}"#
            ),
            ["g", "-F", "fsr", "-f", "--"]
        );
    }

    #[test]
    fn a_non_string_additional_options_still_fails_the_decode() {
        assert!(decode(r#"{"additionalOptions": 1920}"#).is_err());
        assert!(decode(r#"{"additionalOptions": ["--foo"]}"#).is_err());
        assert_eq!(build_text(r#"{"additionalOptions": null}"#), ["g", "--"]);
    }

    fn probe(output: SpecOutput) -> (String, Vec<gamelib_engine::testing::RecordedSpawn>) {
        let runner =
            ScriptedSpecRunner::new(Vec::new()).on("/usr/bin/gamescope", &["--help"], output);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let help = rt.block_on(probe_gamescope_help(&runner, "/usr/bin/gamescope"));
        (help, runner.spawns())
    }

    #[test]
    fn the_probe_asks_for_help_with_a_five_second_bound_under_its_label() {
        let (help, spawns) = probe(SpecOutput {
            code: Some(0),
            stderr: NEW.into(),
            ..SpecOutput::default()
        });
        assert_eq!(help, NEW);
        let [spawn] = &spawns[..] else {
            panic!("one spawn expected")
        };
        assert_eq!(spawn.argv, ["--help"]);
        assert_eq!(spawn.timeout, Some(Duration::from_secs(5)));
        assert_eq!(spawn.label, "gamescope-help");
        assert!(spawn.stdin.is_none());
    }

    #[test]
    fn a_timeout_a_cancel_and_a_spawn_error_answer_empty() {
        for output in [
            SpecOutput {
                timed_out: true,
                stderr: NEW.into(),
                ..SpecOutput::default()
            },
            SpecOutput {
                cancelled: true,
                code: Some(0),
                stderr: NEW.into(),
                ..SpecOutput::default()
            },
            SpecOutput {
                code: None,
                stderr: "spawn ENOENT".into(),
                ..SpecOutput::default()
            },
        ] {
            assert_eq!(probe(output).0, "");
        }
    }
}
