//! The engine and Wine facts the engine and Wine channels act on (98.1-12 and 98.1-13, ROADMAP 98.1 SC2): what the
//! TypeScript resolvers assembled before they called Rust, assembled here.
//!
//! Every read and every op goes through [`WineFactReads`], so the golden replay (98.1-02) scripts the ops the
//! TypeScript oracle scripted and runs the real reads over a temp profile. [`ProdWineFactReads`] reads the
//! installed engine context and calls the `rpc_*` bodies in process. Those bodies drive their crate with
//! `dispatch_sync`, so everything here is synchronous and runs on a plain thread.

use super::*;

use crate::game_native::{ProdReads, RunnerReads};

use gamelib_app::game::{info_or_stub, is_native, HostOs, RUNNERS};
use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_engine::ids::parse_engine_override;
use gamelib_engine::key::{engine_key_for, uses_bottle_runtime};
use gamelib_engine::offline::MarkerKind;
use gamelib_engine::tool_settings::Unavailable;
use gamelib_steambridge::head::engine::{engine_state_facts, is_drm_mode_from_verdict};
use gamelib_steambridge::prod::OwnerBridgeStore;
use gamelib_steambridge::verdict::{read_bridge_verdict, BridgeVerdict};
use gamelib_steaminstall::bridge_facts;
use serde_json::{json, Map, Value};
use std::path::Path;

/// The Rust wine ops the channels end in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WineOp {
    RunCommand,
    RunCommandForGame,
    ToolCall,
    DxvkInstallRemove,
    WinetricksApply,
    WinetricksAvailable,
    WinetricksInstalled,
}

impl WineOp {
    /// The op's wire name, which the goldens record.
    #[cfg(test)]
    pub(crate) fn name(self) -> &'static str {
        match self {
            WineOp::RunCommand => "wine_run_command",
            WineOp::RunCommandForGame => "wine_run_command_for_game",
            WineOp::ToolCall => "wine_tool_call",
            WineOp::DxvkInstallRemove => "wine_dxvk_install_remove",
            WineOp::WinetricksApply => "wine_winetricks_apply",
            WineOp::WinetricksAvailable => "wine_winetricks_available",
            WineOp::WinetricksInstalled => "wine_winetricks_installed",
        }
    }
}

/// What the Wine tool channels reach outside their own arguments.
pub(crate) trait WineFactReads {
    /// The host the facts are gathered for.
    fn host_os(&self) -> HostOs;
    /// The global settings over the factory defaults (`config.getSettings()`).
    fn global_settings(&self) -> Result<Map<String, Value>, String>;
    /// The game's settings over the global defaults it inherits (`gameConfigs.get(app).getSettings()`).
    fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String>;
    /// The runner's library entry for the title, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Result<Option<Value>, String>;
    /// A Steam title's cached metadata (`steam_metadata`), which says whether it is native.
    fn steam_metadata(&self, app_id: &str) -> Option<Value>;
    /// A Steam title's stored bridge verdict (`steam_metadata`'s `bridge`), `None` for one never scanned.
    fn bridge_verdict(&self, app_id: &str) -> Option<BridgeVerdict>;
    /// The `engine_state_get` op.
    fn engine_state_get(&self, request: &Value) -> Result<Value, String>;
    /// The `engine_resolve_tool_settings` op.
    fn resolve_tool_settings(&self, request: &Value) -> Result<Value, String>;
    /// The `engine_non_crossover_engine` op.
    fn non_crossover_engine(&self, request: &Value) -> Result<Value, String>;
    /// The composed bridge bottle settings of a Steam title (`steambridge_bridge_bottle_settings`).
    fn bridge_bottle_settings(&self, request: &Value) -> Result<Value, String>;
    /// A Steam title's stored engine override: `engineOverride`, else the older `steamEngineOverride`.
    fn stored_engine_override(&self, app_id: &str) -> Value;
    /// The bridge bottle that holds the title's install.
    fn bottle_holding_install(&self, app_id: &str) -> Option<String>;
    /// What the bottle's engine marker says.
    fn marker_kind(&self, bottle_name: &str) -> Option<MarkerKind>;
    /// The settings that run `bottle_name` on a non-CrossOver engine, over `global`.
    fn fallback_settings(
        &self,
        bottle_name: &str,
        engine: &NonCrossoverEngine,
        global: Map<String, Value>,
    ) -> Value;
    /// One diagnostic line: `message` for the log file, `detail` for stderr only.
    fn log(&self, message: &str, detail: &str);
    /// One wine op.
    fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String>;
    /// GOG only: brings the installed record back in line with the folder, after a tool ran over the install.
    fn gog_check_offline_installer(&self, app_name: &str) -> Result<(), String>;
}

/// The real reaches: the engine context's settings and the shell's wine op bodies.
pub(crate) struct ProdWineFactReads {
    engine: Arc<EngineCtx>,
    facts: SettingsFacts,
}

impl ProdWineFactReads {
    /// Over the installed engine context; `<channel>:not-ready` before it.
    pub(crate) fn new(channel: &str) -> Result<ProdWineFactReads, String> {
        let engine = engine_dispatch::engine_ctx()
            .cloned()
            .ok_or_else(|| format!("{channel}:not-ready"))?;
        Ok(ProdWineFactReads {
            engine,
            facts: settings_native::boot_facts(),
        })
    }
}

impl WineFactReads for ProdWineFactReads {
    fn host_os(&self) -> HostOs {
        HostOs::current()
    }

    fn global_settings(&self) -> Result<Map<String, Value>, String> {
        Ok(gamelib_engine::config::global_settings_merged(
            &self.engine,
            &self.facts,
        ))
    }

    fn library_entry(&self, runner: &'static str, app_name: &str) -> Result<Option<Value>, String> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
    }

    fn steam_metadata(&self, app_id: &str) -> Option<Value> {
        ProdReads.steam_metadata(app_id)
    }

    fn bridge_verdict(&self, app_id: &str) -> Option<BridgeVerdict> {
        read_bridge_verdict(&OwnerBridgeStore, app_id)
    }

    fn engine_state_get(&self, request: &Value) -> Result<Value, String> {
        engine_dispatch::rpc_state_get(std::slice::from_ref(request))
    }

    fn resolve_tool_settings(&self, request: &Value) -> Result<Value, String> {
        gamelib_engine::dispatch_sync(
            "engine_resolve_tool_settings",
            std::slice::from_ref(request),
            &self.engine,
        )
    }

    fn non_crossover_engine(&self, request: &Value) -> Result<Value, String> {
        gamelib_engine::dispatch_sync(
            "engine_non_crossover_engine",
            std::slice::from_ref(request),
            &self.engine,
        )
    }

    fn bridge_bottle_settings(&self, request: &Value) -> Result<Value, String> {
        steambridge_dispatch::rpc_steambridge_bridge_bottle_settings(std::slice::from_ref(request))
    }

    fn stored_engine_override(&self, app_id: &str) -> Value {
        let Some(entry) = gamelib_engine::config::read_stored_game_config(&self.engine, app_id)
        else {
            return Value::Null;
        };
        match entry.get("engineOverride") {
            Some(generic @ Value::String(_)) => generic.clone(),
            _ => entry
                .get("steamEngineOverride")
                .cloned()
                .unwrap_or(Value::Null),
        }
    }

    fn bottle_holding_install(&self, app_id: &str) -> Option<String> {
        bridge_facts::find_bridge_install_bottle(&self.engine.paths.user_home, app_id)
    }

    fn marker_kind(&self, bottle_name: &str) -> Option<MarkerKind> {
        gamelib_engine::engines::read_bottle_engine_marker_kind(&self.engine, bottle_name)
    }

    fn fallback_settings(
        &self,
        bottle_name: &str,
        engine: &NonCrossoverEngine,
        global: Map<String, Value>,
    ) -> Value {
        gamelib_engine::tool_settings::build_fallback_game_settings(
            &self.engine,
            bottle_name,
            engine,
            &Value::Object(global),
        )
    }

    fn log(&self, message: &str, detail: &str) {
        shell_log_detail(message, &detail);
    }

    fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String> {
        Ok(gamelib_engine::config::game_settings(
            &self.engine,
            &self.facts,
            app_name,
        ))
    }

    fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String> {
        match op {
            WineOp::RunCommand => wine_dispatch::rpc_wine_run_command(args),
            WineOp::RunCommandForGame => wine_dispatch::rpc_wine_run_command_for_game(args),
            WineOp::ToolCall => wine_dispatch::rpc_wine_tool_call(args),
            WineOp::DxvkInstallRemove => wine_dispatch::rpc_wine_dxvk_install_remove(args),
            WineOp::WinetricksApply => wine_dispatch::rpc_wine_winetricks_apply(args),
            WineOp::WinetricksAvailable => wine_dispatch::rpc_wine_winetricks_available(args),
            WineOp::WinetricksInstalled => wine_dispatch::rpc_wine_winetricks_installed(args),
        }
    }

    fn gog_check_offline_installer(&self, app_name: &str) -> Result<(), String> {
        gog_dispatch::rpc_gog_op("gog_check_offline_installer", &[json!(app_name)]).map(drop)
    }
}

// ── The tool target ──────────────────────────────────────────────────────────────────────────────────

/// The settings a game's Wine tools act on, or the reason there are none (one of four words).
pub(crate) type ToolEnvironment = Result<Value, Unavailable>;

/// The game a Winetricks call is about, as the Rust `TargetArg` takes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WinetricksTarget {
    pub(crate) runner: String,
    pub(crate) app_name: String,
    pub(crate) environment: ToolEnvironment,
}

impl WinetricksTarget {
    /// `{runner, appName}` with exactly one of `settings` and `unavailable`.
    pub(crate) fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("runner".to_string(), json!(self.runner));
        out.insert("appName".to_string(), json!(self.app_name));
        match &self.environment {
            Ok(settings) => out.insert("settings".to_string(), settings.clone()),
            Err(reason) => out.insert("unavailable".to_string(), json!(reason.as_str())),
        };
        Value::Object(out)
    }
}

/// The tool target of `runner`/`app_name`: the port of `resolveToolTarget` under its catch
/// (`services/winetricksTarget.ts`). It never fails: a read that does is one log line naming the runner alone,
/// and `no-engine`. `ensure_bottle` is true for a call that needs the bottle (an apply, a catalog read) and
/// false for a read of the installed list, which never creates one.
pub(crate) fn tool_target(
    reads: &dyn WineFactReads,
    runner: &str,
    app_name: &str,
    ensure_bottle: bool,
) -> WinetricksTarget {
    let environment =
        tool_environment(reads, runner, app_name, ensure_bottle).unwrap_or_else(|detail| {
            reads.log(
                &format!("WARN Winetricks target for {runner} could not be resolved"),
                &detail,
            );
            Err(Unavailable::NoEngine)
        });
    WinetricksTarget {
        runner: runner.to_string(),
        app_name: app_name.to_string(),
        environment,
    }
}

/// The outer error is a read that failed; the inner one is an answer: there is no usable environment.
fn tool_environment(
    reads: &dyn WineFactReads,
    runner: &str,
    app_name: &str,
    ensure_bottle: bool,
) -> Result<ToolEnvironment, String> {
    if uses_bottle_runtime(runner) {
        return steam_tool_settings(reads, app_name);
    }
    let runner = RUNNERS
        .iter()
        .copied()
        .find(|word| *word == runner)
        .ok_or_else(|| "no such runner".to_string())?;
    let stored = Value::Object(reads.game_settings(app_name)?);
    let found = reads.library_entry(runner, app_name)?;
    // A title the library lacks is the runner's miss stub, as `getGameInfo()` answered it.
    let info = info_or_stub(runner, app_name, found, false).info;
    let platform = info["install"]["platform"].as_str();
    // A native title never runs in Wine: its own settings, with no engine to ask.
    if is_native(runner, reads.host_os(), platform) {
        return Ok(Ok(stored));
    }
    let mut request = Map::new();
    for (key, field) in [("runner", "runner"), ("appName", "app_name")] {
        if let Some(value) = info.get(field) {
            request.insert(key.to_string(), value.clone());
        }
    }
    if let Some(platform) = platform {
        request.insert("platform".to_string(), json!(platform));
    }
    request.insert("stored".to_string(), stored);
    request.insert("ensureBottle".to_string(), json!(ensure_bottle));
    tool_settings_reply(reads.resolve_tool_settings(&Value::Object(request))?)
}

/// Narrows what `engine_resolve_tool_settings` answered (`toolSettingsResultFrom`): a reply that is none of the
/// three shapes is a failed read, so a made-up environment never reaches an op.
fn tool_settings_reply(mut reply: Value) -> Result<ToolEnvironment, String> {
    let unexpected = || "engine_resolve_tool_settings:unexpected-reply".to_string();
    let has_settings = reply["settings"].is_object();
    match reply["kind"].as_str() {
        Some("stored") if has_settings => Ok(Ok(reply["settings"].take())),
        Some("engine") if has_settings && reply["key"].is_string() => {
            Ok(Ok(reply["settings"].take()))
        }
        Some("unavailable") => [
            Unavailable::BottleNotCreated,
            Unavailable::NoEngine,
            Unavailable::InvalidPrefix,
            Unavailable::NotOwnBottle,
        ]
        .into_iter()
        .find(|reason| reply["reason"] == reason.as_str())
        .map(Err)
        .ok_or_else(unexpected),
        _ => Err(unexpected()),
    }
}

/// Narrows a bridge settings answer (`parseBridgeBottleSettingsReply`): exactly `{live, settings}`, the settings
/// naming a Wine binary and a bottle.
fn bridge_reply(mut reply: Value) -> Option<(bool, Value)> {
    let live = reply["live"].as_bool()?;
    let settings = &reply["settings"];
    let whole = reply.as_object()?.len() == 2
        && settings["wineVersion"]["bin"].is_string()
        && settings["wineCrossoverBottle"].is_string();
    whole.then(|| (live, reply["settings"].take()))
}

/// The tool settings of a Steam title (`resolveSteamWineToolSettings`, `steam/bridgeWineTools.ts`): macOS only,
/// and only its own `GameLibSteamBridge-<appId>` bottle, checked before and after the settings are resolved
/// (T-98.1-28). A title installed through the bridge never shares a bottle, so no tool reaches another's.
pub(crate) fn steam_tool_settings(
    reads: &dyn WineFactReads,
    app_id: &str,
) -> Result<ToolEnvironment, String> {
    let not_own = Ok(Err(Unavailable::NotOwnBottle));
    let no_engine = Ok(Err(Unavailable::NoEngine));
    let Some(bottle) = own_bridge_bottle(reads, app_id) else {
        return not_own;
    };

    let answer = reads.bridge_bottle_settings(&json!({ "appId": app_id }));
    let (live, bridge) = match answer.map(bridge_reply) {
        Ok(Some(bridge)) => bridge,
        other => {
            reads.log(
                "WARN Steam: the bridge bottle settings could not be read",
                &other.err().unwrap_or_default(),
            );
            return no_engine;
        }
    };

    let settings = if live {
        bridge
    } else {
        let id = parse_engine_override(&reads.stored_engine_override(app_id));
        let wants_non_crossover = reads.marker_kind(&bottle) == Some(MarkerKind::NonCrossover)
            || id.starts_with("pinned:")
            || id.starts_with("wine-manager:");
        if wants_non_crossover {
            let reply = reads.non_crossover_engine(&json!({ "engineId": id }))?;
            if reply.is_null() {
                return no_engine;
            }
            let engine: NonCrossoverEngine = serde_json::from_value(reply)
                .map_err(|_| "engine_non_crossover_engine:unexpected-reply".to_string())?;
            reads.fallback_settings(&bottle, &engine, reads.global_settings()?)
        } else if bridge["wineVersion"]["type"] == "crossover" {
            bridge
        } else {
            return no_engine;
        }
    };

    if settings["wineCrossoverBottle"] != bottle.as_str() {
        reads.log(
            "WARN Steam: Wine tool settings point at a bottle other than the title's own",
            "",
        );
        return not_own;
    }
    Ok(Ok(settings))
}

// ── A wine command on a game ─────────────────────────────────────────────────────────────────────────

/// What `ForGameArgs` takes beyond the command (`gatherGameCommandFacts`): the game, the tool settings or the
/// reason there are none, the Steam eligibility, the native flag and the folder name and install path. `tool` is a
/// Wine tool button (winecfg, Run EXE), which reads the game on Windows too; `pending_install` is the sideload
/// "Run installer" before the game is in the library.
///
/// It decides nothing the crate does not also decide. It keeps one thing from the TypeScript: the order. Resolving
/// the settings makes the game's bottle, so a command a guard will refuse never resolves them. A read that fails is
/// the call's error.
pub(crate) fn game_command_facts(
    reads: &dyn WineFactReads,
    runner: &str,
    app_name: &str,
    pending_install: bool,
    tool: bool,
) -> Result<Value, String> {
    let unresolved = |reason: &str, steam_eligible: bool| {
        json!({
            "runner": runner,
            "appName": app_name,
            "unavailable": reason,
            "steamEligible": steam_eligible,
            "isNative": false,
        })
    };
    // Windows has no wine: the crate starts a renderer command's program itself.
    if reads.host_os() == HostOs::Windows && !tool {
        return Ok(unresolved("windows", true));
    }

    if pending_install {
        if runner != "sideload" {
            return Ok(unresolved("not-sideload", true));
        }
        // No library entry yet: the settings the dialog just wrote, and the bottle the installer runs in.
        let stored = Value::Object(reads.game_settings(app_name)?);
        let reply = reads.resolve_tool_settings(&json!({
            "runner": runner,
            "appName": app_name,
            "platform": "Windows",
            "stored": stored,
            "ensureBottle": true,
        }))?;
        return Ok(match tool_settings_reply(reply)? {
            Ok(settings) => json!({
                "runner": runner,
                "appName": app_name,
                "settings": settings,
                "steamEligible": true,
                "isNative": false,
            }),
            Err(reason) => unresolved(reason.as_str(), true),
        });
    }

    let runner_word = RUNNERS
        .iter()
        .copied()
        .find(|word| *word == runner)
        .ok_or_else(|| "no such runner".to_string())?;
    // A Steam title shares bottles in two layouts, so only one with its own per-game bottle has a Wine action.
    if uses_bottle_runtime(runner) && own_bridge_bottle(reads, app_name).is_none() {
        return Ok(unresolved("steam", false));
    }

    let found = reads.library_entry(runner_word, app_name)?;
    let info = info_or_stub(runner_word, app_name, found, false).info;
    let platform = info["install"]["platform"].as_str();
    let native = if uses_bottle_runtime(runner) {
        gamelib_steamlaunch::route::is_native(
            reads.host_os() == HostOs::Mac,
            reads.steam_metadata(app_name).as_ref(),
        )
    } else {
        is_native(runner, reads.host_os(), platform)
    };
    let mut install_path = info["install"]["install_path"].as_str().map(str::to_string);
    // A sideload entry records its executable and no install path (`gamelib-sideload`), so without this no wine
    // tool runs for an installed sideload title.
    if runner == "sideload" && !native && install_path.as_deref().unwrap_or("").is_empty() {
        install_path = info["install"]["executable"]
            .as_str()
            .map(Path::new)
            .filter(|executable| executable.is_absolute())
            .and_then(Path::parent)
            .map(|folder| folder.to_string_lossy().into_owned());
    }

    let mut facts = Map::new();
    facts.insert("runner".to_string(), json!(runner));
    facts.insert("appName".to_string(), json!(app_name));
    facts.insert("steamEligible".to_string(), json!(true));
    facts.insert("isNative".to_string(), json!(native));
    if let Some(folder_name) = info.get("folder_name").filter(|name| name.is_string()) {
        facts.insert("folderName".to_string(), folder_name.clone());
    }
    let refused = native || install_path.as_deref().unwrap_or("").is_empty();
    if let Some(install_path) = install_path {
        facts.insert("installPath".to_string(), json!(install_path));
    }
    // A command the crate will refuse never makes the game's bottle.
    if refused {
        facts.insert("unavailable".to_string(), json!("refused"));
    } else {
        match tool_environment(reads, runner, app_name, true)? {
            Ok(settings) => facts.insert("settings".to_string(), settings),
            Err(reason) => facts.insert("unavailable".to_string(), json!(reason.as_str())),
        };
    }
    Ok(Value::Object(facts))
}

/// The title's own bridge bottle, when it holds the title's install (`isSteamWineToolsEligible`): macOS only.
fn own_bridge_bottle(reads: &dyn WineFactReads, app_id: &str) -> Option<String> {
    if reads.host_os() != HostOs::Mac {
        return None;
    }
    bridge_facts::bridge_bottle_name_for(app_id)
        .filter(|own| reads.bottle_holding_install(app_id).as_ref() == Some(own))
}

// ── The engine state request ─────────────────────────────────────────────────────────────────────────

/// The facts of a Steam title's engine state (`steamEngineStateFacts`): the bridge bottle that holds its install,
/// whether the engine override and the Wine tools apply to it, and its own bottle name. A read: a page view writes
/// nothing.
pub(crate) fn steam_engine_state_facts(reads: &dyn WineFactReads, app_id: &str) -> Value {
    let found = reads.bottle_holding_install(app_id);
    let drm_mode = is_drm_mode_from_verdict(reads.bridge_verdict(app_id).as_ref());
    engine_state_facts(app_id, found.as_deref(), drm_mode)
}

/// What `getEngineState` asks the engine for (`engineStateRequest`): the game, or `identity: null` when it has no
/// engine state, and a bottle-runtime title's facts. `arg` is judged member by member, so anything that is not a
/// game is a null identity. A title of another store is looked up only to refuse a native game and a Browser
/// install; the engine refuses a host that is not macOS and derives the rest from the stored settings. It never
/// fails: a lookup that does is a game with no state.
pub(crate) fn engine_state_request(reads: &dyn WineFactReads, arg: &Value) -> Value {
    let (Some(runner), Some(app_name)) = (arg["runner"].as_str(), arg["appName"].as_str()) else {
        return json!({ "identity": null });
    };
    // Also the Steam digits rule and the unknown runner.
    if engine_key_for(runner, app_name).is_none() {
        return json!({ "identity": null });
    }
    let identity = json!({ "runner": runner, "appName": app_name });
    if uses_bottle_runtime(runner) {
        return json!({
            "identity": identity,
            "facts": steam_engine_state_facts(reads, app_name),
        });
    }
    if runs_in_wine(reads, runner, app_name) {
        json!({ "identity": identity })
    } else {
        json!({ "identity": null })
    }
}

/// Whether a title of a store without a bottle runtime has an engine state: not for a Browser install, a native
/// game or a lookup that fails.
fn runs_in_wine(reads: &dyn WineFactReads, runner: &str, app_name: &str) -> bool {
    let Some(runner) = RUNNERS.iter().copied().find(|word| *word == runner) else {
        return false;
    };
    let Ok(found) = reads.library_entry(runner, app_name) else {
        return false;
    };
    let info = info_or_stub(runner, app_name, found, false).info;
    // GOG's native test read `install.platform` unguarded, so an entry with no install record was a failed lookup.
    if runner == "gog" && info["install"].is_null() {
        return false;
    }
    let platform = info["install"]["platform"].as_str();
    platform != Some("Browser") && !is_native(runner, reads.host_os(), platform)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::emitter::FrontendEmitter;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EnginePaths, Platform, WineInstallationView};
    use gamelib_steambridge::ports::BridgeStore;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::SystemTime;

    // ── The golden loader ────────────────────────────────────────────────────────────────────────────

    fn family_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/wine_facts")
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn manifest() -> Value {
        read_json(&family_dir().join("MANIFEST.json"))
    }

    fn drop_retired(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("disableUMU");
                map.values_mut().for_each(drop_retired);
            }
            Value::Array(items) => items.iter_mut().for_each(drop_retired),
            _ => {}
        }
    }

    /// Every golden of `channel` as `(id, json)`, exactly as many as the manifest records.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(family_dir().join(channel))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                let mut golden = read_json(&path);
                // Recorded while the `disableUMU` setting existed (quick 261227-k0y); no reader answers it now.
                if let Some(effects) = golden.get_mut("effects") {
                    drop_retired(effects);
                }
                (format!("{channel}/{id}"), golden)
            })
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        let recorded = manifest()["channels"][channel].as_u64().unwrap();
        assert!(recorded > 0, "{channel}: no golden recorded");
        assert_eq!(cases.len() as u64, recorded, "{channel}: golden count");
        cases
    }

    /// `value` with every string (and key) rewritten.
    fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
        match value {
            Value::String(text) => Value::String(map(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| map_strings(v, map)).collect())
            }
            Value::Object(object) => Value::Object(
                object
                    .iter()
                    .map(|(k, v)| (map(k), map_strings(v, map)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    // ── The scripted world ───────────────────────────────────────────────────────────────────────────

    /// One golden's profile on disk and its scripted ops, over the production reads.
    struct World {
        home: FakeHome,
        scenario: Value,
        prod: ProdWineFactReads,
        calls: Mutex<Vec<Value>>,
        logs: Mutex<Vec<String>>,
        host: HostOs,
        /// The resolve op runs for real over the temp profile instead of from the script.
        real_resolver: bool,
    }

    impl World {
        fn new(golden: &Value) -> World {
            let manifest = manifest();
            let home = FakeHome::new("gamelib-wine-facts-");
            let root = home.root().to_string_lossy().into_owned();
            let with_root = |text: &str| text.replace("{root}", &root);
            let scenario = map_strings(&golden["scenario"], &with_root);

            let app_folder = home.root().join("appData").join("GameLib");
            let games = app_folder.join("GamesConfig");
            std::fs::create_dir_all(&games).unwrap();
            let mut global = manifest["baseGlobal"].as_object().unwrap().clone();
            if let Some(over) = scenario["global"].as_object() {
                global.extend(over.clone());
            }
            write(
                &app_folder.join("config.json"),
                &json!({ "defaultSettings": global, "version": "v0" }).to_string(),
            );
            if let Some(entries) = scenario["games"].as_object() {
                for (app, entry) in entries {
                    write(
                        &games.join(format!("{app}.json")),
                        &json!({ app: entry, "version": "v0", "explicit": true }).to_string(),
                    );
                }
            }
            for entry in scenario["tree"].as_array().into_iter().flatten() {
                let path = PathBuf::from(entry["path"].as_str().unwrap());
                if entry["type"] == "dir" {
                    std::fs::create_dir_all(path).unwrap();
                } else {
                    write(&path, entry["text"].as_str().unwrap_or("x"));
                }
            }

            let platform = match golden["host"].as_str().unwrap() {
                "darwin" => Platform::Mac,
                "linux" => Platform::Linux,
                "win32" => Platform::Windows,
                other => panic!("unknown host {other}"),
            };
            let default_wine: WineInstallationView =
                serde_json::from_value(manifest["defaultWine"].clone()).unwrap();
            let engine = EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                platform,
                EnginePaths {
                    app_folder: app_folder.clone(),
                    user_data: app_folder.clone(),
                    tools_path: app_folder.join("tools"),
                    user_home: home.root().join("home"),
                    temp: home.root().join("temp"),
                },
                Shutdown::new(),
            )
            .with_default_wine(Arc::new(move || Some(default_wine.clone())));
            let prod = ProdWineFactReads {
                engine: Arc::new(engine),
                facts: SettingsFacts {
                    is_flatpak: false,
                    steam_root_default: Some(with_root("{root}/steam-root")),
                    program_files_x86: None,
                },
            };
            World {
                home,
                scenario,
                prod,
                calls: Mutex::new(Vec::new()),
                logs: Mutex::new(Vec::new()),
                host: HostOs::from_word(golden["host"].as_str().unwrap()).unwrap(),
                real_resolver: false,
            }
        }

        /// The golden's scripted answer for `op`, recorded as an effect.
        fn scripted(&self, op: &str, args: &[Value]) -> Result<Value, String> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "rust": op, "args": args }));
            let script = &self.scenario["rust"][op];
            if let Some(error) = script["error"].as_str() {
                return Err(error.to_string());
            }
            script
                .as_object()
                .and_then(|script| script.get("answer"))
                .cloned()
                .ok_or_else(|| format!("unscripted rustInvoke: {op}"))
        }

        /// The op calls and the reply, with the temp root back to `{root}` as the recorder wrote it.
        fn outcome(&self, reply: Result<Value, String>) -> (Value, Value) {
            let root = self.home.root().to_string_lossy().into_owned();
            let tokenise = |text: &str| {
                let out = text.replace(&root, "{root}");
                if out == text {
                    out
                } else {
                    out.replace('\\', "/")
                }
            };
            let calls = Value::Array(self.calls.lock().unwrap().clone());
            let reply = match reply {
                Ok(value) => json!({ "value": value }),
                Err(message) => json!({ "threw": message }),
            };
            (
                map_strings(&calls, &tokenise),
                map_strings(&reply, &tokenise),
            )
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The scenario's Steam metadata as the bridge's record store, so the production verdict parse runs.
    struct ScenarioBridge(Value);

    impl BridgeStore for ScenarioBridge {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.0["steam"]["metadata"][app_id].get("bridge").cloned()
        }

        fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
            Err("a fact read writes nothing".to_string())
        }
    }

    impl WineFactReads for World {
        fn host_os(&self) -> HostOs {
            self.host
        }

        fn global_settings(&self) -> Result<Map<String, Value>, String> {
            self.prod.global_settings()
        }

        fn library_entry(
            &self,
            runner: &'static str,
            app_name: &str,
        ) -> Result<Option<Value>, String> {
            // Steam's scenario holds its entries beside its metadata.
            let entries = match runner {
                "steam" => &self.scenario["steam"]["library"],
                _ => &self.scenario[runner],
            };
            Ok(entries
                .as_array()
                .into_iter()
                .flatten()
                .find(|entry| entry["app_name"] == app_name)
                .cloned())
        }

        fn steam_metadata(&self, app_id: &str) -> Option<Value> {
            self.scenario["steam"]["metadata"].get(app_id).cloned()
        }

        fn bridge_verdict(&self, app_id: &str) -> Option<BridgeVerdict> {
            read_bridge_verdict(&ScenarioBridge(self.scenario.clone()), app_id)
        }

        fn engine_state_get(&self, request: &Value) -> Result<Value, String> {
            self.scripted("engine_state_get", std::slice::from_ref(request))
        }

        fn resolve_tool_settings(&self, request: &Value) -> Result<Value, String> {
            if self.real_resolver {
                return self.prod.resolve_tool_settings(request);
            }
            self.scripted(
                "engine_resolve_tool_settings",
                std::slice::from_ref(request),
            )
        }

        fn non_crossover_engine(&self, request: &Value) -> Result<Value, String> {
            self.scripted("engine_non_crossover_engine", std::slice::from_ref(request))
        }

        fn bridge_bottle_settings(&self, request: &Value) -> Result<Value, String> {
            self.scripted(
                "steambridge_bridge_bottle_settings",
                std::slice::from_ref(request),
            )
        }

        fn stored_engine_override(&self, app_id: &str) -> Value {
            self.prod.stored_engine_override(app_id)
        }

        fn bottle_holding_install(&self, app_id: &str) -> Option<String> {
            self.prod.bottle_holding_install(app_id)
        }

        fn marker_kind(&self, bottle_name: &str) -> Option<MarkerKind> {
            self.prod.marker_kind(bottle_name)
        }

        fn fallback_settings(
            &self,
            bottle_name: &str,
            engine: &NonCrossoverEngine,
            global: Map<String, Value>,
        ) -> Value {
            self.prod.fallback_settings(bottle_name, engine, global)
        }

        fn log(&self, message: &str, _detail: &str) {
            self.logs.lock().unwrap().push(message.to_string());
        }

        fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String> {
            self.prod.game_settings(app_name)
        }

        fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String> {
            self.scripted(op.name(), args)
        }

        fn gog_check_offline_installer(&self, app_name: &str) -> Result<(), String> {
            self.scripted("gog_check_offline_installer", &[json!(app_name)])
                .map(drop)
        }
    }

    /// The pushes of a reply, recorded among the op calls in the order they happen.
    impl FrontendEmitter for World {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "push": channel, "args": args }));
        }
    }

    fn assert_replays(id: &str, golden: &Value, world: &World, reply: Result<Value, String>) {
        let (calls, reply) = world.outcome(reply);
        assert_eq!(calls, golden["effects"], "{id}: the Rust op calls");
        assert_eq!(reply, golden["reply"], "{id}: the reply");
    }

    // ── The replays ──────────────────────────────────────────────────────────────────────────────────

    fn replay_toggle(channel: &str, tool: &'static str) {
        for (id, golden) in &goldens(channel) {
            let world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let (app_name, action) = wine_dispatch::parse_toggle(args).expect(id);
            let reply = wine_dispatch::toggle_reply(&world, tool, &app_name, action);
            assert_replays(id, golden, &world, reply);
        }
    }

    #[test]
    fn every_toggle_dxvk_golden_replays() {
        replay_toggle("toggleDXVK", "dxvk");
    }

    #[test]
    fn every_toggle_dxvk_nvapi_golden_replays() {
        replay_toggle("toggleDXVKNVAPI", "dxvk-nvapi");
    }

    #[test]
    fn every_toggle_vkd3d_golden_replays() {
        replay_toggle("toggleVKD3D", "vkd3d");
    }

    fn replay_winetricks(channel: &str, op: WineOp) {
        for (id, golden) in &goldens(channel) {
            let world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let runner = args[0].as_str().unwrap();
            let app_name = args[1].as_str().unwrap();
            let verbs = args.get(2);
            // The decode refuses a word no runner is, as the sidecar's schema did; the gatherer's answer for it
            // is still the recorded one.
            let decoded = wine_dispatch::parse_winetricks(op, args);
            if runner == "humble" {
                assert_eq!(decoded.unwrap_err(), ("0", "invalid_value"), "{id}");
            } else {
                assert!(decoded.is_ok(), "{id}");
            }
            let reply = wine_dispatch::winetricks_reply(&world, op, runner, app_name, verbs);
            assert_replays(id, golden, &world, reply);
        }
    }

    #[test]
    fn every_winetricks_apply_golden_replays() {
        replay_winetricks("winetricksApply", WineOp::WinetricksApply);
    }

    #[test]
    fn every_winetricks_available_golden_replays() {
        replay_winetricks("winetricksAvailable", WineOp::WinetricksAvailable);
    }

    #[test]
    fn every_winetricks_installed_golden_replays() {
        replay_winetricks("winetricksInstalled", WineOp::WinetricksInstalled);
    }

    /// A Mac-only golden: an installed Windows title with no bottle of its own yet.
    fn no_bottle_golden() -> Value {
        json!({
            "host": "darwin",
            "scenario": {
                "legendary": [{
                    "app_name": "Quail",
                    "runner": "legendary",
                    "install": { "platform": "Windows" }
                }],
                "games": { "Quail": { "engineOverride": "crossover" } },
                "rust": { "wine_winetricks_installed": { "answer": [] } }
            }
        })
    }

    #[test]
    fn a_winetricks_read_of_a_game_with_no_bottle_creates_none() {
        let mut world = World::new(&no_bottle_golden());
        world.real_resolver = true;
        let reply = wine_dispatch::winetricks_reply(
            &world,
            WineOp::WinetricksInstalled,
            "legendary",
            "Quail",
            None,
        );
        assert_eq!(reply, Ok(json!([])));
        assert_eq!(
            world.calls.lock().unwrap()[0]["args"][0],
            json!({ "runner": "legendary", "appName": "Quail", "unavailable": "bottle-not-created" })
        );
        let bottles = world
            .home
            .root()
            .join("home/Library/Application Support/CrossOver/Bottles");
        assert!(!bottles.exists(), "a read made {}", bottles.display());
    }

    #[test]
    fn a_failed_gather_answers_no_engine_and_logs_the_runner_alone() {
        let world = World::new(&no_bottle_golden());
        // No script for the resolve op: the read fails.
        let target = tool_target(&world, "legendary", "Quail", true);
        assert_eq!(target.environment, Err(Unavailable::NoEngine));
        assert_eq!(
            *world.logs.lock().unwrap(),
            ["WARN Winetricks target for legendary could not be resolved"]
        );
    }

    #[test]
    fn a_winetricks_call_refuses_bad_arguments() {
        let refused = |op, args: Value| {
            wine_dispatch::parse_winetricks(op, args.as_array().unwrap()).unwrap_err()
        };
        let apply = WineOp::WinetricksApply;
        let read = WineOp::WinetricksInstalled;
        assert_eq!(refused(read, json!(["gog"])), ("(args)", "too_small"));
        assert_eq!(
            refused(read, json!(["gog", "1", []])),
            ("(args)", "too_big")
        );
        assert_eq!(refused(read, json!(["gog", ""])), ("1", "too_small"));
        assert_eq!(refused(apply, json!(["gog", "1"])), ("(args)", "too_small"));
        assert_eq!(
            refused(apply, json!(["gog", "1", "xact"])),
            ("2", "invalid_type")
        );
        assert_eq!(refused(apply, json!(["gog", "1", []])), ("2", "too_small"));
        assert_eq!(
            refused(apply, json!(["gog", "1", [""]])),
            ("2", "too_small")
        );
        assert_eq!(
            refused(apply, json!(["gog", "1", [1]])),
            ("2", "invalid_type")
        );
        assert_eq!(
            refused(apply, json!(["gog", "1", ["x".repeat(257)]])),
            ("2", "too_big")
        );
        assert_eq!(
            refused(apply, json!(["gog", "1", vec!["x"; 1025]])),
            ("2", "too_big")
        );
    }

    #[test]
    fn a_toggle_refuses_a_missing_app_name_an_unknown_action_and_an_extra_member() {
        let refused = |arg: Value| wine_dispatch::parse_toggle(&[arg]).unwrap_err();
        assert_eq!(
            refused(json!({ "action": "backup" })),
            ("0.appName", "invalid_type")
        );
        assert_eq!(
            refused(json!({ "appName": "", "action": "backup" })),
            ("0.appName", "too_small")
        );
        assert_eq!(
            refused(json!({ "appName": "a", "action": "install" })),
            ("0.action", "invalid_value")
        );
        assert_eq!(
            refused(json!({ "appName": "a", "action": "backup", "tool": "vkd3d" })),
            ("0", "unrecognized_keys")
        );
        assert!(wine_dispatch::parse_toggle(&[]).is_err());
        assert!(wine_dispatch::parse_toggle(&[json!("a")]).is_err());
    }

    fn state_reply(world: &World, golden: &Value) -> Result<Value, String> {
        let arg = golden["args"][0].clone();
        world.engine_state_get(&engine_state_request(world, &arg))
    }

    #[test]
    fn every_get_engine_state_golden_replays() {
        for (id, golden) in &goldens("getEngineState") {
            let world = World::new(golden);
            let reply = state_reply(&world, golden);
            assert_replays(id, golden, &world, reply);
        }
    }

    /// The bytes and modification time of every file under `dir`, by path; an empty directory is an entry too.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<(Vec<u8>, SystemTime)>> {
        let mut out = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                out.insert(path.clone(), None);
                out.extend(tree(&path));
            } else {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                out.insert(
                    path.clone(),
                    Some((std::fs::read(&path).unwrap(), modified)),
                );
            }
        }
        out
    }

    /// The request builder and the real `engine_state_get` op create no bottle and write no setting.
    #[test]
    fn an_engine_state_read_writes_nothing_under_the_profile() {
        let goldens = goldens("getEngineState");
        for wanted in [
            "getEngineState/legendary-darwin-installed",
            "getEngineState/steam-darwin-installed",
            "getEngineState/steam-darwin-not-installed",
        ] {
            let (id, golden) = goldens.iter().find(|(id, _)| id == wanted).unwrap();
            let world = World::new(golden);
            // The profile as a booted app holds it: the settings document at its current version, so the one-off
            // boot migration (and its backup) is not counted against the read.
            let config = world.home.root().join("appData/GameLib/config.json");
            let stored = std::fs::read_to_string(&config).unwrap();
            let current = stored.replace(r#""version":"v0""#, r#""version":"v2""#);
            assert_ne!(current, stored, "{id}: the config version was not raised");
            std::fs::write(&config, current).unwrap();
            let before = tree(world.home.root());
            let request = engine_state_request(&world, &golden["args"][0]);
            assert!(request["identity"].is_object(), "{id}: {request}");
            gamelib_engine::dispatch_sync("engine_state_get", &[request], &world.prod.engine)
                .unwrap();
            let after = tree(world.home.root());
            let changed: Vec<&PathBuf> = before
                .keys()
                .chain(after.keys())
                .filter(|path| before.get(*path) != after.get(*path))
                // The engine's scratch directory is neither a bottle nor a setting.
                .filter(|path| !path.starts_with(world.home.root().join("temp")))
                .collect();
            assert!(changed.is_empty(), "{id}: changed {changed:?}");
        }
    }

    // ── A wine command on a game ─────────────────────────────────────────────────────────────────────

    #[test]
    fn every_run_wine_command_golden_replays() {
        for (id, golden) in &goldens("runWineCommand") {
            let world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let decoded = wine_dispatch::parse_run_command(args);
            // The decode takes one object; the sidecar's schema refused the rest before the handler ran.
            assert_eq!(
                decoded.is_ok(),
                args.first().is_some_and(Value::is_object),
                "{id}: {decoded:?}"
            );
            // No argument at all was a TypeError in the handler: nothing to replay.
            let Some(payload) = args.first() else {
                continue;
            };
            let payload = map_strings(payload, &|text| {
                text.replace("{root}", &world.home.root().to_string_lossy())
            });
            let reply = wine_dispatch::run_command_reply(&world, &payload);
            assert_replays(id, golden, &world, reply);
        }
    }

    /// The goldens of an installed sideload title whose entry carries no `install_path`: the TypeScript refused
    /// them (no wine tool ran), Rust runs them from the executable's folder (98.1-13, `deferred-items.md`).
    const SIDELOAD_FROM_EXECUTABLE: [&str; 3] = [
        "runWineCommandForGame/sideload-darwin-installed",
        "runWineCommandForGame/sideload-darwin-no-install-path",
        "runWineCommandForGame/sideload-linux-installed",
    ];

    fn tool_settings_script() -> Value {
        json!({ "answer": { "kind": "engine", "key": "sideload:sideloadapp1",
            "settings": { "wineCrossoverBottle": "EngineBottle" } } })
    }

    #[test]
    fn every_run_wine_command_for_game_golden_replays() {
        let mut derived = 0;
        for (id, golden) in &goldens("runWineCommandForGame") {
            let mut world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let decoded = wine_dispatch::parse_run_for_game(args);
            // Not one object, or a runner no game has: refused by the decode, as by the sidecar's schema.
            if !args.first().is_some_and(Value::is_object) || args[0]["runner"] == "humble" {
                assert!(decoded.is_err(), "{id}: {decoded:?}");
                continue;
            }
            // `protonVerb` and `startFolder` are no keys of the call. The handler ignored them; so does the
            // builder, and the decode refuses them first.
            if id.ends_with("renderer-wait-and-verb") {
                assert_eq!(decoded.unwrap_err(), ("0", "unrecognized_keys"), "{id}");
            } else {
                assert_eq!(decoded, Ok(()), "{id}");
            }
            if !SIDELOAD_FROM_EXECUTABLE.contains(&id.as_str()) {
                let reply = wine_dispatch::run_for_game_reply(&world, &args[0]);
                assert_replays(id, golden, &world, reply);
                continue;
            }
            derived += 1;
            let recorded = &golden["effects"][0]["args"][0];
            assert_eq!(recorded["unavailable"], "refused", "{id}");
            if world.scenario["rust"]["engine_resolve_tool_settings"].is_null() {
                world.scenario["rust"]["engine_resolve_tool_settings"] = tool_settings_script();
            }
            let settings = world.scenario["rust"]["engine_resolve_tool_settings"]["answer"]
                ["settings"]
                .clone();
            let reply = wine_dispatch::run_for_game_reply(&world, &args[0]);
            let (calls, reply) = world.outcome(reply);
            assert_eq!(reply, golden["reply"], "{id}");
            assert_eq!(calls[0]["rust"], "engine_resolve_tool_settings", "{id}");
            let sent = &calls[1]["args"][0];
            assert_eq!(sent["installPath"], "{root}/games/sideload", "{id}");
            assert!(sent.get("unavailable").is_none(), "{id}");
            let settings = map_strings(&settings, &|text| {
                text.replace(&*world.home.root().to_string_lossy(), "{root}")
            });
            assert_eq!(sent["settings"], settings, "{id}");
        }
        assert_eq!(derived, SIDELOAD_FROM_EXECUTABLE.len());
    }

    /// A sideload entry records an executable and no install path, so its folder is the install path. Without an
    /// absolute executable there is none, and nothing is resolved (no bottle is made for a command Rust refuses).
    #[test]
    fn a_sideload_title_runs_from_its_executables_folder_or_not_at_all() {
        // Absolute on this host: a Windows path with no drive is not.
        let (absolute, folder) = if cfg!(windows) {
            ("C:\\games\\quail\\game.exe", "C:\\games\\quail")
        } else {
            ("/games/quail/game.exe", "/games/quail")
        };
        for (executable, expected) in [
            (Some(absolute), Some(folder)),
            (Some("game.exe"), None),
            (Some(""), None),
            (None, None),
        ] {
            let mut install = json!({ "platform": "Windows" });
            if let Some(executable) = executable {
                install["executable"] = json!(executable);
            }
            let world = World::new(&json!({
                "host": "linux",
                "scenario": {
                    "sideload": [{ "app_name": "quail", "runner": "sideload", "install": install }],
                    "rust": { "engine_resolve_tool_settings": tool_settings_script() }
                }
            }));
            let facts = game_command_facts(&world, "sideload", "quail", false, true).unwrap();
            assert_eq!(facts["installPath"].as_str(), expected, "{executable:?}");
            assert_eq!(
                facts["unavailable"].as_str(),
                expected.is_none().then_some("refused"),
                "{executable:?}"
            );
            assert_eq!(
                world.calls.lock().unwrap().len(),
                usize::from(expected.is_some()),
                "{executable:?}"
            );
        }
    }

    // ── A Wine tool on a game ────────────────────────────────────────────────────────────────────────

    /// The `callTool` goldens of an installed sideload title whose entry carries no `install_path`: as above, Rust
    /// runs them from the executable's folder (98.1-14).
    const CALL_TOOL_SIDELOAD_FROM_EXECUTABLE: [&str; 3] = [
        "callTool/sideload-darwin-installed",
        "callTool/sideload-darwin-run-exe",
        "callTool/sideload-linux-installed",
    ];

    /// The golden of a failed offline-installer check, which recorded no `done`. The tool had run, so Rust sends it
    /// (98.1-14).
    const DONE_AFTER_A_FAILED_CHECK: &str = "callTool/gog-darwin-offline-check-rejects";

    /// The golden's effects without the sidecar's in-process `gameStatusUpdate` event, which nothing listened to.
    fn pushed_effects(golden: &Value) -> Vec<Value> {
        golden["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|effect| effect.get("event").is_none())
            .cloned()
            .collect()
    }

    fn done(args: &Value) -> Value {
        json!({ "push": "gameStatusUpdate", "args": [{
            "appName": args["appName"], "runner": args["runner"], "status": "done"
        }] })
    }

    #[test]
    fn every_call_tool_golden_replays() {
        let mut derived = 0;
        let mut late_done = 0;
        for (id, golden) in &goldens("callTool") {
            let mut world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let decoded = wine_dispatch::parse_call_tool(args);
            // No argument, or a runner no game has: the TypeScript threw before any call, the decode refuses.
            if args.is_empty() || args[0]["runner"] == "humble" {
                assert!(decoded.is_err(), "{id}: {decoded:?}");
                assert_eq!(golden["effects"], json!([]), "{id}");
                continue;
            }
            assert_eq!(decoded, Ok(()), "{id}");
            let mut expected = pushed_effects(golden);
            if CALL_TOOL_SIDELOAD_FROM_EXECUTABLE.contains(&id.as_str()) {
                derived += 1;
                assert_eq!(expected[0]["args"][0]["unavailable"], "refused", "{id}");
                if world.scenario["rust"]["engine_resolve_tool_settings"].is_null() {
                    world.scenario["rust"]["engine_resolve_tool_settings"] = tool_settings_script();
                }
                let reply = wine_dispatch::call_tool_reply(&world, &world, &args[0]);
                let (calls, reply) = world.outcome(reply);
                assert_eq!(reply, golden["reply"], "{id}");
                assert_eq!(calls[0]["rust"], "engine_resolve_tool_settings", "{id}");
                assert_eq!(calls[1]["rust"], "wine_tool_call", "{id}");
                let sent = &calls[1]["args"][0];
                assert_eq!(sent["installPath"], "{root}/games/sideload", "{id}");
                assert!(sent.get("unavailable").is_none(), "{id}");
                assert!(sent.get("settings").is_some(), "{id}");
                assert_eq!(sent["tool"], args[0]["tool"], "{id}");
                assert_eq!(sent.get("exe"), args[0].get("exe"), "{id}");
                assert_eq!(calls[2], done(&args[0]), "{id}");
                assert_eq!(calls.as_array().unwrap().len(), 3, "{id}");
                continue;
            }
            if id == DONE_AFTER_A_FAILED_CHECK {
                late_done += 1;
                expected.push(done(&args[0]));
            }
            let reply = wine_dispatch::call_tool_reply(&world, &world, &args[0]);
            let (calls, reply) = world.outcome(reply);
            assert_eq!(calls, Value::Array(expected), "{id}: the calls and pushes");
            assert_eq!(reply, golden["reply"], "{id}: the reply");
        }
        assert_eq!(derived, CALL_TOOL_SIDELOAD_FROM_EXECUTABLE.len());
        assert_eq!(late_done, 1);
    }

    #[test]
    fn a_tool_call_refuses_bad_arguments() {
        let refused =
            |args: Value| wine_dispatch::parse_call_tool(args.as_array().unwrap()).unwrap_err();
        let call = |key: &str, value: Value| {
            let mut call = json!({ "tool": "winecfg", "appName": "1", "runner": "gog" });
            call[key] = value;
            json!([call])
        };
        assert_eq!(refused(json!([])), ("(args)", "too_small"));
        assert_eq!(
            refused(call("tool", json!("rm"))),
            ("0.tool", "invalid_value")
        );
        assert_eq!(
            refused(call("appName", json!(""))),
            ("0.appName", "too_small")
        );
        assert_eq!(
            refused(call("runner", json!("epic"))),
            ("0.runner", "invalid_value")
        );
        assert_eq!(refused(call("exe", json!(1))), ("0.exe", "invalid_type"));
        assert_eq!(
            refused(call("exe", json!("/x\0.exe"))),
            ("0.exe", "invalid_value")
        );
        assert_eq!(
            refused(call("exe", json!("x".repeat(4097)))),
            ("0.exe", "too_big")
        );
        assert_eq!(refused(call("extra", json!(1))), ("0", "unrecognized_keys"));
        for good in [json!(null), json!("/games/setup.exe")] {
            assert!(wine_dispatch::parse_call_tool(call("exe", good).as_array().unwrap()).is_ok());
        }
    }
}
