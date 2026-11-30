//! The tier-1 `envVariables` of a game (`getKnownFixesEnvVariables`) as an object of string values. Only the
//! tier-1 reader 88-08 ported is read, so a remote file's tier-2 keys never reach the environment and the
//! allow-list is not widened here.
//!
//! The shape rule (quick 261129-cn8): the fix file is untrusted input (the remote layer is a download), and
//! both callers put the answer into a game's environment, so it is checked here, once, for both:
//!
//! - `envVariables` absent, or no fix at all: an empty map, silently.
//! - `envVariables` that is not a JSON object (a string, a list, a number, a boolean, null): an empty map and
//!   one warning, so a list can no longer become the index keys `0`, `1` and a string can no longer become
//!   `0=A`.
//! - Inside an object, a string value is kept as it is. A number or a boolean is kept as its JavaScript
//!   `String()` text (`5` is `"5"`, `true` is `"true"`), because `prepareWineLaunch` normalised the tier-1 env
//!   that way on purpose (88.1-13, WR-06) and the prepare_wine golden pins it with its
//!   `named-tier1-env-variables` case (`ORACLE_COUNT: 3` reaches the overlay request as `ORACLE_COUNT=3`).
//!   Dropping numbers would break that recorded behaviour, and every consumer already turned one into that
//!   same text. A null, a list or an object value is dropped with one warning for its key.
//!
//! The warnings name the app, the winning layer, the key (escaped and cut at 64 characters) and the JSON kind,
//! and never a value: a value can be a user path or a token (T-cn8-04).

use std::collections::BTreeMap;

use gamelib_engine::jsutil::js_to_string;
use gamelib_knownfix::reader::read_known_fixes_with_layer;
use gamelib_knownfix::types::Runner;
use serde_json::Value;

use crate::ctx::LaunchCtx;

/// The longest key a warning shows before it is cut.
const MAX_KEY_SHOWN: usize = 64;

/// The tier-1 `envVariables` of the fix the reader finds, as a string map, under the rule in the module doc.
/// The map is key-sorted (serde_json's `preserve_order` is off workspace-wide), which is the order the
/// known-fix env log line has always had.
pub fn known_fix_env(ctx: &LaunchCtx, app_name: &str, runner: Runner) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    let Some(layered) = read_known_fixes_with_layer(&ctx.knownfix, app_name, runner) else {
        return env;
    };
    let Some(raw) = layered.fix.env_variables else {
        return env;
    };
    let layer = layered.layer.as_str();
    let Value::Object(map) = raw else {
        warn(
            ctx,
            &format!(
                "Known fixes for '{app_name}' ({layer} layer): 'envVariables' must be an object of string values, ignoring {}.",
                kind(&raw)
            ),
        );
        return env;
    };
    for (key, value) in &map {
        match value {
            Value::String(text) => {
                env.insert(key.clone(), text.clone());
            }
            Value::Number(_) | Value::Bool(_) => {
                env.insert(key.clone(), js_to_string(value));
            }
            Value::Null | Value::Array(_) | Value::Object(_) => warn(
                ctx,
                &format!(
                    "Known fixes for '{app_name}' ({layer} layer): 'envVariables' value '{}' must be a string, ignoring {}.",
                    shown_key(key),
                    kind(value)
                ),
            ),
        }
    }
    env
}

/// The JSON kind of a value, as a phrase for a warning (never the value itself).
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// A key as a warning shows it: escaped, so a control character cannot break the log line, and cut at
/// [`MAX_KEY_SHOWN`] characters with `...` appended when it was cut.
fn shown_key(key: &str) -> String {
    let escaped: String = key.escape_debug().collect();
    if escaped.chars().count() > MAX_KEY_SHOWN {
        let cut: String = escaped.chars().take(MAX_KEY_SHOWN).collect();
        format!("{cut}...")
    } else {
        escaped
    }
}

fn warn(ctx: &LaunchCtx, line: &str) {
    if let Some(log) = ctx.knownfix.engine.log.as_ref() {
        log.warn(line);
    }
}
