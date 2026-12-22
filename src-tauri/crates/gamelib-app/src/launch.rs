//! Play (98.2-05): what the `launch` handler decided and answered (`steamFlowRegistration.ts`'s `handleLaunch`),
//! pinned to `tests/fixtures/golden/launch/`.
//!
//! The request is renderer input. Only an object with a non-empty string `appName` and a `runner` that is one of the
//! library's runner names ([`RUNNERS`]) reaches a launch, so no other name can reach the Steam arm (T-98.2-12). A
//! Steam game is handed to the Steam client, behind the "hide GameLib" decision ([`hides_on_launch`]); every other
//! runner goes to the Rust launch funnel, which decodes the request strictly again. Everything that does work is a
//! [`LaunchPort`] call, and nothing here logs: a failure is handed back in [`Launched::failure`] for the shell to log.

use serde_json::{json, Map, Value};

use crate::game::RUNNERS;

/// The one runner whose Play is handed to the Steam client.
const STEAM: &str = "steam";

/// The words a launch can end with (`StatusPromise`).
const STATUSES: [&str; 3] = ["done", "error", "abort"];

/// What a funnel reply that is not a launch status reports: a fixed text, never a value from the reply.
const BAD_FUNNEL_REPLY: &str = "launch_run: the reply was not a launch status";

/// What a Steam Play reply that is not a boolean reports.
const BAD_PLAY_REPLY: &str = "steamlaunch_play: the reply does not have the documented shape";

/// The two settings the hide decision reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HideSettings {
    pub minimize_on_launch: bool,
    pub no_tray_icon: bool,
}

/// Whether a Steam Play hides GameLib first. macOS restores a hidden app from the Dock, so it needs no tray icon;
/// elsewhere the tray is the way back.
pub fn hides_on_launch(settings: HideSettings, is_mac: bool) -> bool {
    settings.minimize_on_launch && (is_mac || !settings.no_tray_icon)
}

/// What a Play reaches outside this module. The funnel does its own hiding, so only the Steam arm asks for the
/// settings and the hide.
pub trait LaunchPort {
    /// The stored settings, read when the Steam arm asks.
    fn hide_settings(&self) -> HideSettings;
    fn is_mac(&self) -> bool;
    fn hide_window(&self);
    /// One Play through the launch funnel; it lasts as long as the game does.
    fn run_funnel(&self, request: Value) -> Result<Value, String>;
    /// `steamlaunch_play`.
    fn play_steam(&self, app_id: &str) -> Result<Value, String>;
}

/// What a request asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Not a launch request: answered `error`, nothing is started.
    Refuse,
    /// The funnel, with the request as `launch_run` takes it.
    Funnel {
        runner: &'static str,
        request: Value,
    },
    /// The Steam client's Play, hiding the window first when `hide`.
    Steam { app_id: String, hide: bool },
}

/// The guard: an object, a non-empty string `appName` and a `runner` that is exactly one of [`RUNNERS`].
fn guard(request: &Value) -> Option<(&Map<String, Value>, &str, &'static str)> {
    let params = request.as_object()?;
    let app_name = params.get("appName")?.as_str()?;
    let asked = params.get("runner")?.as_str()?;
    let runner = RUNNERS.iter().find(|runner| **runner == asked)?;
    (!app_name.is_empty()).then_some((params, app_name, runner))
}

/// JavaScript's truthiness, which is what decided whether `launchArguments` was sent.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The `launch_run` request: the five members the schema names, an absent one left out.
fn funnel_request(params: &Map<String, Value>, app_name: &str, runner: &str) -> Value {
    let mut request = Map::new();
    request.insert("appName".to_string(), Value::from(app_name));
    request.insert("runner".to_string(), Value::from(runner));
    for member in ["args", "skipVersionCheck"] {
        if let Some(value) = params.get(member) {
            request.insert(member.to_string(), value.clone());
        }
    }
    if let Some(option) = params.get("launchArguments").filter(|value| truthy(value)) {
        request.insert("launchArguments".to_string(), option.clone());
    }
    Value::Object(request)
}

/// Decides what `request` (the invoke's one argument, `None` when it was not given) asks for. `hides` is asked only
/// for a Steam game.
pub fn decide(request: Option<&Value>, hides: impl FnOnce() -> bool) -> Decision {
    let Some((params, app_name, runner)) = request.and_then(guard) else {
        return Decision::Refuse;
    };
    if runner == STEAM {
        return Decision::Steam {
            app_id: app_name.to_string(),
            hide: hides(),
        };
    }
    Decision::Funnel {
        runner,
        request: funnel_request(params, app_name, runner),
    }
}

/// One settled reply: what the caller is answered, and why when the call itself failed.
#[derive(Debug, PartialEq)]
pub struct Settled {
    pub answer: Value,
    pub failure: Option<String>,
}

fn status(word: &str) -> Value {
    json!({ "status": word })
}

fn settled(word: &str) -> Settled {
    Settled {
        answer: status(word),
        failure: None,
    }
}

fn failed(error: String) -> Settled {
    Settled {
        answer: status("error"),
        failure: Some(error),
    }
}

/// The funnel's reply: its `done`, `error` or `abort`, and `error` for anything else.
pub fn settle(reply: Result<Value, String>) -> Settled {
    match reply {
        Ok(reply) => match reply
            .get("status")
            .and_then(Value::as_str)
            .filter(|word| STATUSES.contains(word))
        {
            Some(word) => settled(word),
            None => failed(BAD_FUNNEL_REPLY.to_string()),
        },
        Err(error) => failed(error),
    }
}

/// The Steam Play's boolean: `true` is `done`; `false` and every failure are `error`.
pub fn settle_play(reply: Result<Value, String>) -> Settled {
    match reply {
        Ok(Value::Bool(true)) => settled("done"),
        Ok(Value::Bool(false)) => settled("error"),
        Ok(_) => failed(BAD_PLAY_REPLY.to_string()),
        Err(error) => failed(error),
    }
}

/// Why a Play did not run or did not finish, for the shell's log.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The request was refused by the guard.
    Refused,
    /// The launch call failed or answered something unreadable.
    Failed { runner: &'static str, error: String },
}

/// One Play's answer.
#[derive(Debug, PartialEq)]
pub struct Launched {
    pub answer: Value,
    pub failure: Option<Failure>,
}

fn launched(runner: &'static str, settled: Settled) -> Launched {
    Launched {
        answer: settled.answer,
        failure: settled
            .failure
            .map(|error| Failure::Failed { runner, error }),
    }
}

/// Runs one Play over `port`. It blocks for as long as the launch does.
pub fn run(request: Option<&Value>, port: &impl LaunchPort) -> Launched {
    match decide(request, || {
        hides_on_launch(port.hide_settings(), port.is_mac())
    }) {
        Decision::Refuse => Launched {
            answer: status("error"),
            failure: Some(Failure::Refused),
        },
        Decision::Funnel { runner, request } => launched(runner, settle(port.run_funnel(request))),
        Decision::Steam { app_id, hide } => {
            if hide {
                port.hide_window();
            }
            launched(STEAM, settle_play(port.play_steam(&app_id)))
        }
    }
}
