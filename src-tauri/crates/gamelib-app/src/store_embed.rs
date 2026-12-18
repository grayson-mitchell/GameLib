//! The in-app store embed's renderer channels, as pure functions (Phase 98, 98-07).
//!
//! The embed itself (URL policy, layout, history, the webview) has been Rust since Phase 40. What the Node sidecar added was a
//! courier's job: repack the renderer's positional args into the wire object the embed's entry points read, call them, and wrap
//! the answer in the reply shape the renderer reads. This module is that job, ported:
//!
//! - [`repack`]: the renderer's positional args for a channel to the args of the embed's own entry point;
//! - [`answer`]: the embed's outcome (`Ok` value or `Err` string) to the renderer's reply, and the failure text to log.
//!
//! No `AppHandle`, no webview, no clock: the shell's `store_embed_native.rs` calls the embed and feeds the outcome in. Every
//! case is pinned to goldens recorded from the real TypeScript (`tests/golden_store_embed.rs`).
//!
//! The courier discipline of the TypeScript is kept as it was: a rect is carried unchanged (no rounding, no clamping, no default),
//! a coordinate that is not a finite number is refused rather than substituted, and a navigation state the embed answers is
//! rebuilt field by field, a malformed one refused rather than defaulted (a dead channel must not look like a healthy idle one).

use serde_json::{json, Map, Value};

/// One of the ten renderer channels of the store embed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Open,
    SetBounds,
    Hide,
    Show,
    Close,
    Back,
    Forward,
    Reload,
    Navigate,
    TakeNavEvents,
}

impl Channel {
    /// Every channel, in the order the renderer's manifest lists them.
    pub const ALL: [Channel; 10] = [
        Channel::Open,
        Channel::SetBounds,
        Channel::Hide,
        Channel::Show,
        Channel::Close,
        Channel::Back,
        Channel::Forward,
        Channel::Reload,
        Channel::Navigate,
        Channel::TakeNavEvents,
    ];

    /// The name the renderer calls (`storeEmbedOpen`).
    pub fn renderer_name(self) -> &'static str {
        match self {
            Channel::Open => "storeEmbedOpen",
            Channel::SetBounds => "storeEmbedSetBounds",
            Channel::Hide => "storeEmbedHide",
            Channel::Show => "storeEmbedShow",
            Channel::Close => "storeEmbedClose",
            Channel::Back => "storeEmbedBack",
            Channel::Forward => "storeEmbedForward",
            Channel::Reload => "storeEmbedReload",
            Channel::Navigate => "storeEmbedNavigate",
            Channel::TakeNavEvents => "storeEmbedTakeNavEvents",
        }
    }

    /// The name of the embed's own entry point (`store_embed_open`): the prefix of every error it answers.
    pub fn rust_name(self) -> &'static str {
        match self {
            Channel::Open => "store_embed_open",
            Channel::SetBounds => "store_embed_set_bounds",
            Channel::Hide => "store_embed_hide",
            Channel::Show => "store_embed_show",
            Channel::Close => "store_embed_close",
            Channel::Back => "store_embed_back",
            Channel::Forward => "store_embed_forward",
            Channel::Reload => "store_embed_reload",
            Channel::Navigate => "store_embed_navigate",
            Channel::TakeNavEvents => "store_embed_take_nav_events",
        }
    }

    /// The channel the renderer name `name` calls, or `None` for any other name.
    pub fn from_renderer_name(name: &str) -> Option<Channel> {
        Channel::ALL
            .into_iter()
            .find(|channel| channel.renderer_name() == name)
    }
}

/// Why [`repack`] refused: the text the TypeScript threw for the same input. Nothing was sent to the embed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// How `JSON.stringify` prints `value` in a message.
fn stringify(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// The four coordinates of a bounds object, each required to be a finite number (D-18, T-40-05-04): a refusal names the first one
/// that is not, as the TypeScript's `assertFiniteBounds` did, and nothing is substituted for it.
fn finite_bounds(rust_name: &str, bounds: Option<&Value>) -> Result<[Value; 4], Refusal> {
    let object = match bounds {
        Some(Value::Object(object)) => object,
        other => {
            let received = other.map_or_else(|| "undefined".to_string(), stringify);
            return Err(Refusal(format!(
                "{rust_name}: bounds must be an object, received {received}"
            )));
        }
    };
    let mut out = [Value::Null, Value::Null, Value::Null, Value::Null];
    for (slot, key) in out.iter_mut().zip(["x", "y", "w", "h"]) {
        match object.get(key) {
            Some(value @ Value::Number(number)) if number.as_f64().is_some_and(f64::is_finite) => {
                *slot = value.clone();
            }
            other => {
                let received = other.map_or_else(|| "undefined".to_string(), stringify);
                return Err(Refusal(format!(
                    "{rust_name}: bounds.{key} must be a finite number, received {received}"
                )));
            }
        }
    }
    Ok(out)
}

fn text_arg(rust_name: &str, what: &str, value: Option<&Value>) -> Result<Value, Refusal> {
    match value {
        Some(text @ Value::String(_)) => Ok(text.clone()),
        other => {
            let received = other.map_or_else(|| "undefined".to_string(), stringify);
            Err(Refusal(format!(
                "{rust_name}: {what} must be a string, received {received}"
            )))
        }
    }
}

/// The args of the embed's own entry point for the renderer's positional `args` on `channel`.
///
/// - `Open`: `[url, { x, y, w, h }, storeKey, homeUrl?]` becomes the one wire object `{ url, x, y, w, h, storeKey, homeUrl }`; a
///   `homeUrl` the renderer did not send is absent from the object, one it sent as `null` stays `null`.
/// - `SetBounds`: `[{ x, y, w, h }]` becomes the same four numbers as one object, each refused unless a finite number.
/// - `Navigate`: `[url]` becomes `[{ url }]`.
/// - every other channel takes no argument and sends none.
pub fn repack(channel: Channel, args: &[Value]) -> Result<Vec<Value>, Refusal> {
    let rust_name = channel.rust_name();
    match channel {
        Channel::Open => {
            let url = text_arg(rust_name, "url", args.first())?;
            let [x, y, w, h] = finite_bounds(rust_name, args.get(1))?;
            let store_key = text_arg(rust_name, "storeKey", args.get(2))?;
            let mut wire = Map::new();
            wire.insert("url".to_string(), url);
            wire.insert("x".to_string(), x);
            wire.insert("y".to_string(), y);
            wire.insert("w".to_string(), w);
            wire.insert("h".to_string(), h);
            wire.insert("storeKey".to_string(), store_key);
            if let Some(home_url) = args.get(3) {
                wire.insert("homeUrl".to_string(), home_url.clone());
            }
            Ok(vec![Value::Object(wire)])
        }
        Channel::SetBounds => {
            let [x, y, w, h] = finite_bounds(rust_name, args.first())?;
            Ok(vec![json!({ "x": x, "y": y, "w": w, "h": h })])
        }
        Channel::Navigate => {
            let url = text_arg(rust_name, "url", args.first())?;
            Ok(vec![json!({ "url": url })])
        }
        Channel::Hide
        | Channel::Show
        | Channel::Close
        | Channel::Back
        | Channel::Forward
        | Channel::Reload
        | Channel::TakeNavEvents => Ok(Vec::new()),
    }
}

/// What a call answers: the value the renderer reads (`Null` for the send, which has no reply) and the text to log for a failure.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub value: Value,
    pub failure: Option<String>,
}

/// The renderer's reply for the embed's `outcome` on `channel`, and the failure text to log. Never an error: a failure is a value.
///
/// - `Open`, `Hide`, `Show`, `Close`: `null` is `{ status: "ok" }`; an `Err` or any other value is `{ status: "error", error }`.
/// - `Back`, `Forward`, `Reload`, `Navigate`: a valid navigation state is `{ status: "ok", navState }`, anything else the error form.
/// - `TakeNavEvents`: the rebuilt event array, or `[]` on any failure (an empty drain means "nothing navigated", which is the
///   right reading of a logged failure too).
/// - `SetBounds`: always `null`; only the failure is reported.
pub fn answer(channel: Channel, outcome: Result<Value, String>) -> Answer {
    let rust_name = channel.rust_name();
    match channel {
        Channel::Open | Channel::Hide | Channel::Show | Channel::Close => {
            match expect_null(rust_name, outcome) {
                Ok(()) => Answer {
                    value: json!({ "status": "ok" }),
                    failure: None,
                },
                Err(error) => error_answer(error),
            }
        }
        Channel::Back | Channel::Forward | Channel::Reload | Channel::Navigate => {
            match outcome.and_then(|state| coerce_nav_state(rust_name, &state)) {
                Ok(nav_state) => Answer {
                    value: json!({ "status": "ok", "navState": nav_state }),
                    failure: None,
                },
                Err(error) => error_answer(error),
            }
        }
        Channel::TakeNavEvents => {
            match outcome.and_then(|events| coerce_nav_events(rust_name, &events)) {
                Ok(events) => Answer {
                    value: Value::Array(events),
                    failure: None,
                },
                Err(error) => Answer {
                    value: Value::Array(Vec::new()),
                    failure: Some(error),
                },
            }
        }
        Channel::SetBounds => Answer {
            value: Value::Null,
            failure: expect_null(rust_name, outcome).err(),
        },
    }
}

/// [`answer`]'s value alone.
pub fn reply(channel: Channel, outcome: Result<Value, String>) -> Value {
    answer(channel, outcome).value
}

fn error_answer(error: String) -> Answer {
    Answer {
        value: json!({ "status": "error", "error": error }),
        failure: Some(error),
    }
}

/// `Ok(())` for the embed's `null`, the error text otherwise: its own error string, or the malformed-response text for any other value.
fn expect_null(rust_name: &str, outcome: Result<Value, String>) -> Result<(), String> {
    match outcome {
        Ok(Value::Null) => Ok(()),
        Ok(other) => Err(format!(
            "{rust_name}: malformed response (expected null): {}",
            stringify(&other)
        )),
        Err(error) => Err(error),
    }
}

fn malformed(channel: &str, why: &str, result: &Value) -> String {
    format!(
        "{channel}: malformed response ({why}): {}",
        stringify(result)
    )
}

/// A navigation state the embed answered, rebuilt field by field with the TypeScript's checks (T-40-05-01). A field the shape does not
/// name is dropped; `surface` is optional and never defaulted; `loadTimedOut` is required on the `'epic'` surface and kept when present
/// elsewhere; `challenged` and `blockedLauncherSchemeCount` are required on `'epic'` and forbidden elsewhere.
fn coerce_nav_state(channel: &str, result: &Value) -> Result<Value, String> {
    // An array is an object to the TypeScript (`typeof [] === 'object'`), so its first missing field is the one named.
    let empty = Map::new();
    let candidate = match result {
        Value::Object(object) => object,
        Value::Array(_) => &empty,
        _ => return Err(malformed(channel, "expected an object", result)),
    };
    let text = |key: &str| candidate.get(key).and_then(Value::as_str);
    let flag = |key: &str| candidate.get(key).and_then(Value::as_bool);
    let Some(url) = text("url") else {
        return Err(malformed(channel, "url must be a string", result));
    };
    let Some(host) = text("host") else {
        return Err(malformed(channel, "host must be a string", result));
    };
    let Some(can_go_back) = flag("canGoBack") else {
        return Err(malformed(channel, "canGoBack must be a boolean", result));
    };
    let Some(can_go_forward) = flag("canGoForward") else {
        return Err(malformed(channel, "canGoForward must be a boolean", result));
    };
    let surface = match candidate.get("surface") {
        None => None,
        Some(Value::String(surface)) if surface == "tauri" || surface == "epic" => {
            Some(surface.as_str())
        }
        Some(_) => {
            return Err(malformed(
                channel,
                "surface must be 'tauri' or 'epic' when present",
                result,
            ))
        }
    };
    let epic = surface == Some("epic");
    let load_timed_out = match (candidate.get("loadTimedOut"), epic) {
        (Some(Value::Bool(flag)), _) => Some(*flag),
        (None, false) => None,
        (_, true) => {
            return Err(malformed(
                channel,
                "loadTimedOut must be a boolean when surface is 'epic'",
                result,
            ))
        }
        (Some(_), false) => {
            return Err(malformed(
                channel,
                "loadTimedOut must be a boolean when present",
                result,
            ))
        }
    };
    let mut state = Map::new();
    state.insert("url".to_string(), json!(url));
    state.insert("host".to_string(), json!(host));
    state.insert("canGoBack".to_string(), json!(can_go_back));
    state.insert("canGoForward".to_string(), json!(can_go_forward));
    if let Some(surface) = surface {
        state.insert("surface".to_string(), json!(surface));
    }
    if let Some(load_timed_out) = load_timed_out {
        state.insert("loadTimedOut".to_string(), json!(load_timed_out));
    }
    if epic {
        let Some(challenged) = flag("challenged") else {
            return Err(malformed(
                channel,
                "challenged must be a boolean when surface is 'epic'",
                result,
            ));
        };
        let Some(blocked) = candidate
            .get("blockedLauncherSchemeCount")
            .and_then(non_negative_integer)
        else {
            return Err(malformed(
                channel,
                "blockedLauncherSchemeCount must be a non-negative integer when surface is 'epic'",
                result,
            ));
        };
        state.insert("challenged".to_string(), json!(challenged));
        state.insert("blockedLauncherSchemeCount".to_string(), json!(blocked));
    } else {
        if candidate.contains_key("challenged") {
            return Err(malformed(
                channel,
                "challenged is only valid when surface is 'epic'",
                result,
            ));
        }
        if candidate.contains_key("blockedLauncherSchemeCount") {
            return Err(malformed(
                channel,
                "blockedLauncherSchemeCount is only valid when surface is 'epic'",
                result,
            ));
        }
    }
    Ok(Value::Object(state))
}

/// A JSON number that is a whole number of at least zero (`Number.isInteger` and `>= 0`), as the unsigned count it is.
fn non_negative_integer(value: &Value) -> Option<u64> {
    let Value::Number(number) = value else {
        return None;
    };
    if let Some(count) = number.as_u64() {
        return Some(count);
    }
    // 3.0 is an integer to JavaScript; -1 and 1.5 are not counts.
    let float = number.as_f64()?;
    // The cast is exact: the value is a whole, non-negative float below 2^53.
    (float.fract() == 0.0 && (0.0..9_007_199_254_740_992.0).contains(&float))
        .then_some(float as u64)
}

/// The drain's answer, every element checked by [`coerce_nav_state`] under `<channel>[<index>]`. One bad element refuses the drain:
/// an empty array is this channel's normal answer, so a coerced `[]` for a malformed one would hide a dead arm.
fn coerce_nav_events(channel: &str, result: &Value) -> Result<Vec<Value>, String> {
    let Value::Array(events) = result else {
        return Err(malformed(channel, "expected an array", result));
    };
    events
        .iter()
        .enumerate()
        .map(|(index, event)| coerce_nav_state(&format!("{channel}[{index}]"), event))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(channel: Channel, args: &[Value]) -> Vec<Value> {
        repack(channel, args).expect("the args repack")
    }

    #[test]
    fn every_channel_round_trips_its_renderer_name() {
        for channel in Channel::ALL {
            assert_eq!(
                Channel::from_renderer_name(channel.renderer_name()),
                Some(channel)
            );
            assert!(channel.rust_name().starts_with("store_embed_"));
        }
        assert_eq!(Channel::from_renderer_name("storeEmbedNope"), None);
        assert_eq!(Channel::from_renderer_name(""), None);
    }

    #[test]
    fn open_repack_keeps_a_missing_home_url_absent_and_a_null_one_null() {
        let bounds = json!({ "x": 1, "y": 2.5, "w": 3, "h": 4 });
        let absent = wire(
            Channel::Open,
            &[json!("https://a.test/"), bounds.clone(), json!("steam")],
        );
        assert_eq!(
            absent,
            vec![
                json!({ "url": "https://a.test/", "x": 1, "y": 2.5, "w": 3, "h": 4, "storeKey": "steam" })
            ]
        );
        let null = wire(
            Channel::Open,
            &[
                json!("https://a.test/"),
                bounds,
                json!("steam"),
                Value::Null,
            ],
        );
        assert_eq!(null[0]["homeUrl"], Value::Null);
        assert!(null[0].as_object().unwrap().contains_key("homeUrl"));
    }

    #[test]
    fn open_repack_refuses_args_that_are_not_the_documented_shape() {
        let bounds = json!({ "x": 1, "y": 2, "w": 3, "h": 4 });
        assert!(repack(Channel::Open, &[]).is_err());
        assert!(repack(Channel::Open, &[json!(5), bounds.clone(), json!("s")]).is_err());
        assert!(repack(Channel::Open, &[json!("u"), json!("nope"), json!("s")]).is_err());
        assert!(repack(Channel::Open, &[json!("u"), bounds, json!(7)]).is_err());
    }

    #[test]
    fn set_bounds_refusal_names_the_first_bad_coordinate_and_what_it_received() {
        let refusal = repack(
            Channel::SetBounds,
            &[json!({ "x": 0, "y": "a", "w": 1, "h": 1 })],
        )
        .unwrap_err();
        assert_eq!(
            refusal.0,
            "store_embed_set_bounds: bounds.y must be a finite number, received \"a\""
        );
        let missing = repack(Channel::SetBounds, &[json!({ "x": 0, "y": 0, "w": 1 })]).unwrap_err();
        assert!(missing
            .0
            .ends_with("bounds.h must be a finite number, received undefined"));
        assert!(repack(Channel::SetBounds, &[]).is_err());
    }

    #[test]
    fn set_bounds_repack_carries_the_rect_unchanged() {
        let rect = json!({ "x": -4.5, "y": 0, "w": 760.25, "h": 560.75 });
        assert_eq!(
            wire(Channel::SetBounds, std::slice::from_ref(&rect)),
            vec![rect.clone()]
        );
    }

    #[test]
    fn the_no_argument_channels_send_no_argument() {
        for channel in [
            Channel::Hide,
            Channel::Show,
            Channel::Close,
            Channel::Back,
            Channel::Forward,
            Channel::Reload,
            Channel::TakeNavEvents,
        ] {
            assert!(wire(channel, &[]).is_empty(), "{channel:?}");
        }
    }

    #[test]
    fn navigate_repack_wraps_the_url() {
        assert_eq!(
            wire(Channel::Navigate, &[json!("https://a.test/")]),
            vec![json!({ "url": "https://a.test/" })]
        );
        assert!(repack(Channel::Navigate, &[json!(1)]).is_err());
    }

    #[test]
    fn a_status_reply_is_ok_for_null_and_an_error_value_otherwise() {
        assert_eq!(
            reply(Channel::Hide, Ok(Value::Null)),
            json!({ "status": "ok" })
        );
        assert_eq!(
            reply(Channel::Hide, Err("x".to_string())),
            json!({ "status": "error", "error": "x" })
        );
        let malformed = answer(Channel::Close, Ok(json!(1)));
        assert_eq!(malformed.value["status"], "error");
        assert_eq!(
            malformed.failure.as_deref(),
            Some("store_embed_close: malformed response (expected null): 1")
        );
    }

    #[test]
    fn a_nav_reply_carries_the_state_and_an_event_drain_fails_to_empty() {
        let state = json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": true, "canGoForward": false });
        assert_eq!(
            reply(Channel::Back, Ok(state.clone())),
            json!({ "status": "ok", "navState": state })
        );
        assert_eq!(
            reply(Channel::TakeNavEvents, Err("boom".to_string())),
            json!([])
        );
        assert_eq!(
            reply(Channel::TakeNavEvents, Ok(json!([state.clone()]))),
            json!([state])
        );
    }

    #[test]
    fn a_whole_float_blocked_count_is_a_count_and_a_fractional_or_negative_one_is_not() {
        assert_eq!(non_negative_integer(&json!(3.0)), Some(3));
        assert_eq!(non_negative_integer(&json!(0)), Some(0));
        assert_eq!(non_negative_integer(&json!(1.5)), None);
        assert_eq!(non_negative_integer(&json!(-1)), None);
        assert_eq!(non_negative_integer(&json!("1")), None);
    }

    #[test]
    fn the_set_bounds_answer_is_always_null_and_reports_only_a_failure() {
        assert_eq!(
            answer(Channel::SetBounds, Ok(Value::Null)),
            Answer {
                value: Value::Null,
                failure: None
            }
        );
        assert_eq!(
            answer(Channel::SetBounds, Err("x".to_string()))
                .failure
                .as_deref(),
            Some("x")
        );
    }
}
