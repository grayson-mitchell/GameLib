//! Bottle creation and reuse (96.1-04): the Rust port of `provisionBridgeBottle`.
//!
//! The decision tree keeps the TypeScript's order and codes:
//!
//! 1. the bottle name must be exactly `GameLibSteamBridge-<digits>`, refused before any path is built;
//! 2. a non-CrossOver `wineVersionType` is refused (D-08);
//! 3. a bottle whose `cxbottle.conf` exists is reused, with no engine call;
//! 4. an `aborted` request answers `provision-aborted`;
//! 5. the built-in engine arm (`fallback`) creates through `engine_bottle_create_fallback`, then records the pin;
//! 6. otherwise CrossOver: resolve its bin directory (none answers `crossover-missing`), create through
//!    `engine_bottle_create_crossover`, reap the bottle's survivors, record the CrossOver marker.
//!
//! No reroute (standing rule): a failed or missing CrossOver answers its code to the caller. Nothing here names the
//! bottled-Steam `GameLibSteam` bottle or any route to it; the install driver's built-in engine retry is the
//! caller's, and stays TypeScript until 96.4.
//!
//! Every effect on a bottle goes through [`crate::ports::BridgeEngine::op`]: this module spawns and deletes nothing
//! itself. Secret hygiene (T-28-04): a log line names the bottle, never a path or a setting.

use serde::Deserialize;
use serde_json::{json, Value};

use gamelib_steaminstall::bridge_facts::is_bridge_bottle_ready;

use super::guard;
use super::BottleCtx;

/// The answer code for "CrossOver is not installed".
pub const CROSSOVER_MISSING: &str = "crossover-missing";
/// The answer code for "the creation was cancelled" (an abort, not a failure: the caller must not fall back).
pub const PROVISION_ABORTED: &str = "provision-aborted";
/// What the caller shows for [`CROSSOVER_MISSING`], byte for byte the TypeScript's.
pub const CROSSOVER_REQUIRED_MESSAGE: &str =
    "CrossOver is required. Install CrossOver from https://www.codeweavers.com/crossover, then try again.";

/// The built-in engine a creation uses instead of CrossOver: opaque to this module. `engine_bottle_create_fallback`
/// refuses one that is not trusted (T-96.1-11); nothing here runs it.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fallback {
    /// The engine, as `engine_bottle_create_fallback` takes it.
    pub engine: Value,
    /// The pin the engine came from: recorded as the bottle's engine marker. The TypeScript defaulted to the
    /// current pin; every caller passes it, so the default is not copied.
    pub pin_id: String,
}

/// What a provision is asked. No `Debug`: the fallback settings are a setting (T-28-04).
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProvisionRequest {
    /// The per-game bottle to create or reuse.
    pub bottle_name: String,
    /// The engine type the caller selected, when it selected one. Anything but `crossover` is refused.
    #[serde(default)]
    pub wine_version_type: Option<String>,
    /// Create with this built-in engine instead of CrossOver.
    #[serde(default)]
    pub fallback: Option<Fallback>,
    /// The game's settings, for the built-in engine's bottle (data from the caller, never a store read).
    #[serde(default)]
    pub fallback_settings: Value,
    /// A cap on `cxbottle --create`. None: the engine's own 120 s cap (the TypeScript spawn had none at all).
    #[serde(default)]
    pub create_timeout_ms: Option<u64>,
    /// The wine binaries that hint where a CrossOver install is.
    #[serde(default)]
    pub hint_wine_bins: Vec<String>,
    /// Names this creation so [`cancel`] can end it. 1 to 64 of `[A-Za-z0-9_-]` (the engine refuses anything else).
    #[serde(default)]
    pub cancel_id: Option<String>,
    /// The caller was already cancelled before it asked.
    #[serde(default)]
    pub aborted: bool,
}

/// `status` of a [`ProvisionAnswer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvisionStatus {
    Done,
    Error,
}

/// What a provision answered: the TypeScript's `ProvisionBottleResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvisionAnswer {
    pub status: ProvisionStatus,
    pub error_code: Option<String>,
    pub error: Option<String>,
    /// Whether this call made the bottle (`Some` on a `done`).
    pub created_here: Option<bool>,
}

impl ProvisionAnswer {
    fn done(created_here: bool) -> ProvisionAnswer {
        ProvisionAnswer {
            status: ProvisionStatus::Done,
            error_code: None,
            error: None,
            created_here: Some(created_here),
        }
    }

    fn error(code: Option<&str>, message: impl Into<String>) -> ProvisionAnswer {
        ProvisionAnswer {
            status: ProvisionStatus::Error,
            error_code: code.map(str::to_string),
            error: Some(message.into()),
            created_here: None,
        }
    }

    /// An engine create answer (`{status, error?, errorCode?, createdHere?}`), as the TypeScript passed it through.
    fn from_engine(value: &Value) -> ProvisionAnswer {
        let text = |key: &str| value[key].as_str().map(str::to_string);
        let status = if value["status"] == json!("done") {
            ProvisionStatus::Done
        } else {
            ProvisionStatus::Error
        };
        ProvisionAnswer {
            status,
            error_code: text("errorCode"),
            error: text("error"),
            created_here: value["createdHere"].as_bool(),
        }
    }

    /// Whether the creation ended well.
    pub fn is_done(&self) -> bool {
        self.status == ProvisionStatus::Done
    }

    /// The wire answer: `{ status, errorCode?, error?, createdHere? }`, each member only when set.
    pub fn to_json(&self) -> Value {
        let mut out = json!({
            "status": if self.is_done() { "done" } else { "error" },
        });
        if let Some(code) = &self.error_code {
            out["errorCode"] = json!(code);
        }
        if let Some(error) = &self.error {
            out["error"] = json!(error);
        }
        if let Some(created) = self.created_here {
            out["createdHere"] = json!(created);
        }
        out
    }
}

/// Creates the per-game bottle the request names, or answers that it already exists. Never panics.
pub fn provision(ctx: &BottleCtx, req: &ProvisionRequest) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();

    // (1) Refuse anything that is not exactly this app's per-game bottle name, before any path is built (T-24-06).
    // The TypeScript accepted any clean name; the one caller provisions a per-game bottle, and `GameLibSteam` or a
    // sibling's name must never reach a create.
    if guard::per_game_app_id(name).is_none() {
        log::error!("Steam provision: rejected a bottle name that is not a per-game bridge bottle (T-24-06)");
        return ProvisionAnswer::error(None, format!("Invalid bottle name: \"{name}\""));
    }

    // (2) D-08: CrossOver-only, with the built-in engine as its own explicit arm. A GPTK or plain Wine selection
    // would make a broken bottle (T-24-09).
    if let Some(kind) = req.wine_version_type.as_deref() {
        if kind != "crossover" {
            log::error!("Steam provision: rejected non-CrossOver engine {kind:?} for bottle {name:?} (D-08)");
            return ProvisionAnswer::error(
                None,
                format!("The bridge bottle requires a CrossOver engine, got \"{kind}\""),
            );
        }
    }

    // (3) Idempotent: a bottle with a cxbottle.conf is reused, with no engine call.
    if is_bridge_bottle_ready(&ctx.user_home, name) {
        return ProvisionAnswer::done(false);
    }

    // (4) The caller was cancelled before it asked.
    if req.aborted {
        return aborted();
    }

    match &req.fallback {
        Some(fallback) => provision_builtin(ctx, req, fallback),
        None => provision_crossover(ctx, req),
    }
}

fn aborted() -> ProvisionAnswer {
    ProvisionAnswer::error(Some(PROVISION_ABORTED), "bottle creation cancelled")
}

/// The CrossOver arm: resolve its bin directory, create, reap what the create left, record the marker.
fn provision_crossover(ctx: &BottleCtx, req: &ProvisionRequest) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();
    let resolved = ctx.engine.op(
        "engine_cx_resolve_bin_dir",
        json!({ "hintWineBins": req.hint_wine_bins }),
    );
    let bin_dir = match resolved {
        Ok(Value::String(dir)) if !dir.is_empty() => dir,
        _ => {
            log::warn!(
                "Steam provision: CrossOver not found, cannot create bridge bottle {name:?}"
            );
            return ProvisionAnswer::error(Some(CROSSOVER_MISSING), CROSSOVER_REQUIRED_MESSAGE);
        }
    };

    let mut args = json!({ "bottleName": name, "binDir": bin_dir });
    if let Some(ms) = req.create_timeout_ms {
        args["createTimeoutMs"] = json!(ms);
    }
    let made = match ctx.engine.op("engine_bottle_create_crossover", args) {
        Ok(reply) => ProvisionAnswer::from_engine(&reply),
        Err(word) => {
            log::error!(
                "Steam provision: the CrossOver create was refused for bottle {name:?}: {word}"
            );
            return ProvisionAnswer::error(
                None,
                format!("Failed to create bridge bottle \"{name}\": {word}"),
            );
        }
    };
    if !made.is_done() {
        return made;
    }

    // The create's own kill ends the wineserver it started; this ends what that server left behind.
    reap(ctx, name);
    // D-07a: the marker, so a new bottle never relies on inference. A missing marker is a warn line, not a failure.
    let recorded = ctx.engine.op(
        "engine_bottle_record_crossover",
        json!({ "bottleName": name, "binDir": bin_dir }),
    );
    if !matches!(recorded, Ok(Value::Bool(true))) {
        log::warn!("Steam provision: could not record the CrossOver marker for bottle {name:?}");
    }
    log::info!(
        "Steam provision: bridge bottle {name:?} created (no Windows Steam client installed, R6)"
    );
    ProvisionAnswer::done(made.created_here.unwrap_or(false))
}

/// The built-in engine arm: the engine creates the bottle, then the pin is recorded as its marker.
fn provision_builtin(
    ctx: &BottleCtx,
    req: &ProvisionRequest,
    fallback: &Fallback,
) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();
    let mut args = json!({
        "bottleName": name,
        "engine": fallback.engine,
        "fallbackSettings": req.fallback_settings,
    });
    if let Some(id) = &req.cancel_id {
        args["cancelId"] = json!(id);
    }
    let made = match ctx.engine.op("engine_bottle_create_fallback", args) {
        Ok(reply) => ProvisionAnswer::from_engine(&reply),
        Err(word) => {
            log::error!("Steam provision: the built-in engine create was refused for bottle {name:?}: {word}");
            return ProvisionAnswer::error(
                None,
                format!("Failed to create bridge bottle \"{name}\": {word}"),
            );
        }
    };
    if !made.is_done() {
        return made;
    }
    // D-07a: the install records the engine it used.
    let recorded = ctx.engine.op(
        "engine_bottle_record_pinned",
        json!({ "bottleName": name, "pinId": fallback.pin_id, "engine": fallback.engine }),
    );
    if !matches!(recorded, Ok(Value::Bool(true))) {
        log::warn!("Steam provision: could not record the engine marker for bottle {name:?}");
    }
    made
}

/// Ends what a wineserver left behind in `name`, best effort.
fn reap(ctx: &BottleCtx, name: &str) {
    let reaped = ctx.engine.op(
        "engine_bottle_reap_survivors",
        json!({ "bottleName": name, "scope": "all" }),
    );
    if reaped.is_err() {
        log::warn!("Steam provision: could not reap the leftover processes of bottle {name:?}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::ports::BridgeEngine;

    /// Records every `(op, args)` and answers from a script keyed by op.
    struct Fake {
        calls: Mutex<Vec<(String, Value)>>,
        resolve: Value,
        create: Result<Value, String>,
    }

    impl Fake {
        fn new(resolve: Value, create: Result<Value, String>) -> Arc<Fake> {
            Arc::new(Fake {
                calls: Mutex::new(Vec::new()),
                resolve,
                create,
            })
        }
        fn good() -> Arc<Fake> {
            Fake::new(
                json!("/cx/bin"),
                Ok(json!({ "status": "done", "createdHere": true })),
            )
        }
        fn names(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(op, _)| op.clone())
                .collect()
        }
        fn args(&self, op: &str) -> Option<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .find(|(name, _)| name == op)
                .map(|(_, args)| args.clone())
        }
    }

    impl BridgeEngine for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => Ok(self.resolve.clone()),
                "engine_bottle_create_crossover" | "engine_bottle_create_fallback" => {
                    self.create.clone()
                }
                "engine_bottle_reap_survivors" => Ok(json!({ "found": [] })),
                "engine_bottle_record_crossover" | "engine_bottle_record_pinned" => Ok(json!(true)),
                other => Err(format!("unexpected op {other}")),
            }
        }
    }

    fn ctx(engine: &Arc<Fake>, home: &Path) -> BottleCtx {
        BottleCtx::new(engine.clone(), PathBuf::from(home), Shutdown::new())
    }

    fn request(name: &str) -> ProvisionRequest {
        ProvisionRequest {
            bottle_name: name.to_string(),
            ..ProvisionRequest::default()
        }
    }

    const NAME: &str = "GameLibSteamBridge-206060";

    #[test]
    fn a_name_that_is_not_a_per_game_bridge_bottle_is_refused_before_any_call() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        for bad in [
            "a/../b",
            "GameLibSteam",
            "GameLibSteamBridge-",
            "GameLibSteamBridge-1a",
            "",
        ] {
            let answer = provision(&ctx(&engine, home.path()), &request(bad));
            assert_eq!(
                answer.to_json(),
                json!({ "status": "error", "error": format!("Invalid bottle name: \"{bad}\"") })
            );
        }
        assert!(engine.names().is_empty());
    }

    #[test]
    fn a_non_crossover_engine_type_is_refused_and_crossover_is_accepted() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.wine_version_type = Some("toolkit".to_string());
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.error.as_deref(),
            Some("The bridge bottle requires a CrossOver engine, got \"toolkit\"")
        );
        assert!(engine.names().is_empty());
        req.wine_version_type = Some("crossover".to_string());
        assert!(provision(&ctx(&engine, home.path()), &req).is_done());
    }

    #[test]
    fn a_ready_bottle_is_reused_with_no_engine_call() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": false })
        );
        assert!(engine.names().is_empty());
    }

    #[test]
    fn an_aborted_request_makes_no_engine_call_and_answers_provision_aborted() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.aborted = true;
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
        assert!(engine.names().is_empty());
    }

    #[test]
    fn no_crossover_answers_crossover_missing_and_asks_with_empty_hints() {
        let engine = Fake::new(Value::Null, Ok(json!(null)));
        let home = tempfile::tempdir().unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(answer.error_code.as_deref(), Some(CROSSOVER_MISSING));
        assert_eq!(answer.error.as_deref(), Some(CROSSOVER_REQUIRED_MESSAGE));
        assert_eq!(engine.names(), ["engine_cx_resolve_bin_dir"]);
        assert_eq!(
            engine.args("engine_cx_resolve_bin_dir"),
            Some(json!({ "hintWineBins": [] }))
        );
    }

    #[test]
    fn a_crossover_create_resolves_creates_reaps_then_records_in_that_order() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.create_timeout_ms = Some(60_000);
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": true })
        );
        assert_eq!(
            engine.names(),
            [
                "engine_cx_resolve_bin_dir",
                "engine_bottle_create_crossover",
                "engine_bottle_reap_survivors",
                "engine_bottle_record_crossover"
            ]
        );
        assert_eq!(
            engine.args("engine_bottle_create_crossover"),
            Some(json!({ "bottleName": NAME, "binDir": "/cx/bin", "createTimeoutMs": 60000 }))
        );
        assert_eq!(
            engine.args("engine_bottle_record_crossover"),
            Some(json!({ "bottleName": NAME, "binDir": "/cx/bin" }))
        );
    }

    #[test]
    fn a_built_in_engine_create_records_the_request_s_pin() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.fallback = Some(Fallback {
            engine: json!({ "label": "Wine" }),
            pin_id: "pin-1".to_string(),
        });
        req.fallback_settings = json!({});
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": true })
        );
        assert_eq!(
            engine.names(),
            [
                "engine_bottle_create_fallback",
                "engine_bottle_record_pinned"
            ]
        );
        assert_eq!(
            engine.args("engine_bottle_record_pinned"),
            Some(json!({ "bottleName": NAME, "pinId": "pin-1", "engine": { "label": "Wine" } }))
        );
    }

    #[test]
    fn an_engine_error_answer_is_passed_through_and_records_nothing() {
        let engine = Fake::new(
            json!("/cx/bin"),
            Ok(json!({
                "status": "error", "errorCode": "crossover-create-timeout", "error": "late"
            })),
        );
        let home = tempfile::tempdir().unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(
            answer.to_json(),
            json!({ "status": "error", "errorCode": "crossover-create-timeout", "error": "late" })
        );
        assert!(!engine
            .names()
            .contains(&"engine_bottle_record_crossover".to_string()));
    }

    /// No reroute (standing rule): the code of this module never names the bottled-Steam bottle.
    #[test]
    fn nothing_in_the_provision_path_names_the_bottled_steam_bottle() {
        let source = include_str!("provision.rs");
        let (code, _tests) = source.split_once("#[cfg(test)]").unwrap();
        let comment_free: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!comment_free.contains("STEAM_BOTTLE_DEFAULT_NAME"));
        assert!(!comment_free.contains("\"GameLibSteam\""));
    }
}
