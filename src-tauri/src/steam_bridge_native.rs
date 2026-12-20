//! The three small Steam bridge channels, native (98.3-03, RET-01): `getSteamInstallSize`, `setSteamBridgeUserRoute` and
//! `steamRemoveAllCopies`.
//!
//! Each channel decodes the renderer's arguments strictly, then runs one body on a plain thread that holds a `Shutdown`
//! registrant. Every call into the rest of the shell goes through [`SteamBridgeShell`], so a test drives the bodies with
//! a recording fake. The bodies are held to the `small_channels` goldens, recorded from the TypeScript handlers they
//! replaced (`gamelib-steambridge/tests/fixtures/golden/small_channels`).
//!
//! A call with no argument or a second one is refused as invalid arguments, as the sidecar's tuple schemas refused it.
//! Everything inside the one argument is answered in the channel's own words.
//!
//! Two recorded differences from the TypeScript, both on the safe side:
//!
//! - an unreadable census of known installs refuses the whole sweep and calls nothing, where the TypeScript sent
//!   `knownInstalls: null` and left each copy to the Rust guard;
//! - a `setSteamBridgeUserRoute` payload with a member it does not know answers `invalid-payload`, as the boundary's
//!   strict schema refused it before the TypeScript body ran.
//!
//! Secret hygiene (T-28-04): a log line names the op, a numeric app id and a fixed word, never an argument or a path.

use super::*;

use std::path::PathBuf;

use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_info::sysinfo::format::filesize;
use gamelib_log::{Level, Prefix};
use gamelib_safety::census::known_install_key;
use gamelib_safety::wire::Known;
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::prod::OwnerBridgeStore;
use gamelib_steambridge::verdict::{set_notice_acknowledged, set_user_route, UserRoute};
use gamelib_steamlaunch::route::NOTICE_REASONS;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;

/// The registrant one channel's body holds from before its thread starts until it returns.
const REGISTRANT: &str = "app-steam-bridge";

const INSTALL_SIZE: &str = "getSteamInstallSize";
const USER_ROUTE: &str = "setSteamBridgeUserRoute";
const REMOVE_ALL: &str = "steamRemoveAllCopies";

/// The install size no figure can be given for (D-03).
const UNKNOWN_SIZE: &str = "?? MB";

/// The two `error` words of a sweep's answer.
const INVALID_APP_ID: &str = "invalid appId";
const SWEEP_FAILED: &str = "sweep failed";

/// What these channels call in the rest of the shell. Production is [`ProdShell`].
pub(crate) trait SteamBridgeShell: Send + Sync {
    /// The `steamcm_store_appdetails` reply for `app_id`. Blocking, from a plain thread.
    fn store_appdetails(&self, app_id: &str) -> Result<Value, String>;
    /// Creates the minimal `steam_metadata` entry of an app that has none, so a route the user picks for a game the
    /// library has not enriched yet is not lost (the TypeScript's `getOrCreateEntryForWrite`).
    fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String>;
    /// The `.bridge` records the verdict writers go through.
    fn verdict_store(&self) -> &dyn BridgeStore;
    /// Every other installed game, this Steam title left out; `None` when a store could not be read.
    fn known_installs(&self, app_id: &str) -> Option<Vec<Known>>;
    /// The folders no removal may touch; `None` before the settings can be read.
    fn protected_roots(&self) -> Option<Vec<String>>;
    /// The bottle names no removal may touch.
    fn protected_bottle_names(&self) -> Vec<String>;
    /// The Steam poll roots of `app_id`; `None` when they cannot be resolved.
    fn poll_roots(&self, app_id: &str) -> Option<Value>;
    /// Whether the bridge copy decides this game's installed state.
    fn bridge_authoritative(&self, app_id: &str) -> bool;
    /// `steambridge_remove_all_copies`: the sweep of every install copy.
    fn remove_all_copies(&self, args: &Value) -> Result<Value, String>;
    /// One line of `gamelib.log`.
    fn log(&self, level: Level, message: &str);
}

/// What one channel runs over.
pub(crate) struct SteamBridgeEnv {
    pub(crate) shell: Arc<dyn SteamBridgeShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

impl SteamBridgeEnv {
    /// The env over the running app.
    fn production(native: Arc<NativeCtx>) -> SteamBridgeEnv {
        SteamBridgeEnv {
            shell: Arc::new(ProdShell {
                engine: engine_dispatch::engine_ctx().cloned(),
                records: OwnerBridgeStore,
            }),
            native: Some(native),
            shutdown: gamelib_core::shutdown::global().clone(),
        }
    }

    /// Runs `body` on a plain thread (the store fetch and the sweep drive runtimes of their own) holding a registrant
    /// until it returns. Nothing starts once exit has begun.
    async fn run<T, F>(self, channel: &'static str, body: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&dyn SteamBridgeShell) -> T + Send + 'static,
    {
        let registrant = self.shutdown.register(REGISTRANT);
        if self.shutdown.token().is_cancelled() {
            return Err(format!("{channel}:shutting-down"));
        }
        let shell = self.shell;
        on_plain_thread(channel, move || {
            let _held = registrant;
            body(shell.as_ref())
        })
        .await
    }
}

/// A numeric app id of at most `max` digits.
fn numeric_id(value: &Value, max: usize) -> Option<&str> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= max && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The one positional argument of `channel`.
fn one_argument<'a>(channel: &str, args: &'a [Value]) -> Result<&'a Value, String> {
    match args {
        [value] => Ok(value),
        [] => Err(invalid_args(channel, &["0"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

// ---------------------------------------------------------------------------------------------
// getSteamInstallSize
// ---------------------------------------------------------------------------------------------

/// The store's size figure for `app_id`, formatted as `filesize(n, { base: 2 })`, or `?? MB`.
fn install_size(shell: &dyn SteamBridgeShell, app_id: &str) -> String {
    let failed = |kind: &str| {
        shell.log(
            Level::Warning,
            &format!("getSteamInstallSize: store appdetails failed for appId {app_id}: {kind}"),
        );
    };
    match shell.store_appdetails(app_id) {
        Ok(reply) if reply.get("ok") == Some(&Value::Bool(true)) => {
            let bytes = reply
                .pointer("/result/storageBytes")
                .and_then(Value::as_f64);
            if let Some(bytes) = bytes.filter(|bytes| *bytes > 0.0) {
                return filesize(bytes, true);
            }
        }
        Ok(reply) => failed(
            reply
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
        ),
        Err(_) => failed("no-answer"),
    }
    UNKNOWN_SIZE.to_string()
}

/// `getSteamInstallSize` over `env`. Only the app id arrives over IPC, so there is no installed fast path (D-10).
async fn install_size_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let value = one_argument(INSTALL_SIZE, args)?;
    let Some(app_id) = numeric_id(value, 10).map(str::to_string) else {
        env.shell.log(
            Level::Warning,
            "getSteamInstallSize: rejected an appId that is not a numeric string (T-06-01)",
        );
        return Ok(json!(UNKNOWN_SIZE));
    };
    let size = env
        .run(INSTALL_SIZE, move |shell| install_size(shell, &app_id))
        .await?;
    Ok(json!(size))
}

// ---------------------------------------------------------------------------------------------
// setSteamBridgeUserRoute
// ---------------------------------------------------------------------------------------------

/// The members of the renderer's route object.
const ROUTE_MEMBERS: [&str; 3] = ["acknowledgeReason", "appId", "userRoute"];

/// One checked `setSteamBridgeUserRoute` payload.
struct RouteRequest {
    app_id: String,
    user_route: Option<UserRoute>,
    reason: Option<&'static str>,
}

/// Decodes the route object; `Err` is the refusal word the renderer is answered with (T-98.3-06).
fn route_request(payload: &Value) -> Result<RouteRequest, &'static str> {
    let object = match payload {
        Value::Object(object) => object,
        // The TypeScript's `typeof` check took an array for an object, and then found no appId in it.
        Value::Array(_) => return Err("invalid-appId"),
        _ => return Err("invalid-payload"),
    };
    if object
        .keys()
        .any(|key| !ROUTE_MEMBERS.contains(&key.as_str()))
    {
        return Err("invalid-payload");
    }
    let app_id = object
        .get("appId")
        .and_then(|value| numeric_id(value, 10))
        .ok_or("invalid-appId")?
        .to_string();
    let user_route = match object.get("userRoute") {
        Some(Value::Null) => None,
        Some(Value::String(route)) if route == "bottle" => Some(UserRoute::Bottle),
        Some(Value::String(route)) if route == "bridge" => Some(UserRoute::Bridge),
        _ => return Err("invalid-userRoute"),
    };
    let reason = match object.get("acknowledgeReason") {
        None => None,
        Some(value) => Some(
            NOTICE_REASONS
                .iter()
                .map(|reason| reason.as_str())
                .find(|reason| value.as_str() == Some(reason))
                .ok_or("invalid-acknowledgeReason")?,
        ),
    };
    Ok(RouteRequest {
        app_id,
        user_route,
        reason,
    })
}

/// Persists the override (or removes it) and, when a notice was acknowledged, which one.
fn write_route(shell: &dyn SteamBridgeShell, request: &RouteRequest) -> Result<(), String> {
    shell.ensure_metadata_entry(&request.app_id)?;
    set_user_route(shell.verdict_store(), &request.app_id, request.user_route)?;
    if let Some(reason) = request.reason {
        set_notice_acknowledged(shell.verdict_store(), &request.app_id, reason)?;
    }
    Ok(())
}

/// `setSteamBridgeUserRoute` over `env`: every refusal is answered before anything is written.
async fn user_route_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let request = match route_request(one_argument(USER_ROUTE, args)?) {
        Ok(request) => request,
        Err(word) => {
            env.shell.log(
                Level::Warning,
                &format!("setSteamBridgeUserRoute: rejected a payload, {word} (T-51-30)"),
            );
            return Ok(json!({ "ok": false, "error": word }));
        }
    };
    env.run(USER_ROUTE, move |shell| write_route(shell, &request))
        .await??;
    Ok(json!({ "ok": true }))
}

// ---------------------------------------------------------------------------------------------
// steamRemoveAllCopies
// ---------------------------------------------------------------------------------------------

/// `{ removed, refused, error? }`.
fn tally(removed: u64, refused: u64, error: Option<&str>) -> Value {
    let mut out = json!({ "removed": removed, "refused": refused });
    if let Some(error) = error {
        out["error"] = json!(error);
    }
    out
}

/// The sweep's reply when it is a tally; anything else is a sweep that did not complete, never a clean one.
fn read_tally(reply: &Value) -> Value {
    let count = |name: &str| reply.get(name).and_then(Value::as_u64);
    if let (Some(removed), Some(refused)) = (count("removed"), count("refused")) {
        match reply.get("error").map(Value::as_str) {
            None => return tally(removed, refused, None),
            Some(Some(word @ (INVALID_APP_ID | SWEEP_FAILED))) => {
                return tally(removed, refused, Some(word))
            }
            Some(_) => {}
        }
    }
    tally(0, 0, Some(SWEEP_FAILED))
}

/// Gathers the facts the sweep decides on and runs it. Nothing is removed unless every fact was read: an unknown census
/// of the other installs refuses the whole sweep (T-98.3-07).
fn remove_all(shell: &dyn SteamBridgeShell, app_id: &str) -> Value {
    let failed = |word: &str| {
        shell.log(
            Level::Warning,
            &format!("steamRemoveAllCopies: {word} for appId {app_id}, nothing removed"),
        );
        tally(0, 0, Some(SWEEP_FAILED))
    };
    let Some(roots) = shell.poll_roots(app_id) else {
        return failed("the poll roots could not be read");
    };
    let bridge_authoritative = shell.bridge_authoritative(app_id);
    let Some(known_installs) = shell.known_installs(app_id) else {
        return failed("the known installs could not be read");
    };
    let Some(protected_roots) = shell.protected_roots() else {
        return failed("the protected folders could not be read");
    };
    let args = json!({
        "appName": app_id,
        "removal": {
            "knownInstalls": known_installs,
            "selfKey": known_install_key("steam", app_id),
            "protectedRoots": protected_roots,
            "protectedNames": shell.protected_bottle_names(),
        },
        "observe": { "roots": roots, "bridgeAuthoritative": bridge_authoritative },
    });
    match shell.remove_all_copies(&args) {
        Ok(reply) => read_tally(&reply),
        Err(_) => failed("the sweep did not answer"),
    }
}

/// `steamRemoveAllCopies` over `env`.
async fn remove_all_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let value = one_argument(REMOVE_ALL, args)?;
    let Some(app_id) = numeric_id(value, 64).map(str::to_string) else {
        env.shell.log(
            Level::Warning,
            "steamRemoveAllCopies: rejected non-string or non-numeric appName",
        );
        return Ok(tally(0, 0, Some(INVALID_APP_ID)));
    };
    // The protected folders come from the settings, so the settings writes already sent are waited for.
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    env.run(REMOVE_ALL, move |shell| remove_all(shell, &app_id))
        .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channels
// ---------------------------------------------------------------------------------------------

/// `getSteamInstallSize`: the size shown before an install.
pub(crate) fn get_steam_install_size(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { install_size_channel(SteamBridgeEnv::production(ctx), &args).await })
}

/// `setSteamBridgeUserRoute`: the user's own bridge or bottle override and notice acknowledgement.
pub(crate) fn set_steam_bridge_user_route(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { user_route_channel(SteamBridgeEnv::production(ctx), &args).await })
}

/// `steamRemoveAllCopies`: removes every install copy of one Steam title.
pub(crate) fn steam_remove_all_copies(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { remove_all_channel(SteamBridgeEnv::production(ctx), &args).await })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process. Every method here runs on the channel's plain thread.
struct ProdShell {
    engine: Option<Arc<EngineCtx>>,
    records: OwnerBridgeStore,
}

impl SteamBridgeShell for ProdShell {
    fn store_appdetails(&self, app_id: &str) -> Result<Value, String> {
        crate::steamcm_dispatch::rpc_steamcm_store_appdetails(&[json!({ "appId": app_id })])
    }

    fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String> {
        let owner = gamelib_steamlib::dispatch::facade::current()
            .ok_or_else(|| gamelib_steambridge::prod::NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_some() {
            return Ok(());
        }
        self.log(
            Level::Info,
            &format!("bridgeVerdict: appId {app_id} -- no metadata entry exists yet; creating a minimal one to record a bridge verdict"),
        );
        let base =
            json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] }, "bridge": {} });
        owner
            .write_metadata_entry_or_subkeys(app_id, Json::from(base), Vec::new())
            .map(|_| ())
            .map_err(|_| gamelib_steambridge::prod::STORE_WRITE.to_string())
    }

    fn verdict_store(&self) -> &dyn BridgeStore {
        &self.records
    }

    fn known_installs(&self, app_id: &str) -> Option<Vec<Known>> {
        crate::safety_dispatch::census_for("steam", app_id)
    }

    fn protected_roots(&self) -> Option<Vec<String>> {
        self.engine
            .as_deref()
            .map(crate::safety_native::protected_roots_now)
    }

    fn protected_bottle_names(&self) -> Vec<String> {
        let user_data: PathBuf = match &self.engine {
            Some(engine) => engine.paths.user_data.clone(),
            None => return Vec::new(),
        };
        crate::steambridge_dispatch::bridge_protected_names(&user_data)
    }

    fn poll_roots(&self, app_id: &str) -> Option<Value> {
        crate::steamlaunch_dispatch::poll_roots_in_process(app_id)
    }

    fn bridge_authoritative(&self, app_id: &str) -> bool {
        gamelib_steamlib::dispatch::facade::current().is_some_and(|owner| {
            owner.is_bridge_authoritative(
                app_id,
                gamelib_steamlaunch::route::allowlist_is_seed(app_id),
            )
        })
    }

    fn remove_all_copies(&self, args: &Value) -> Result<Value, String> {
        crate::steambridge_dispatch::rpc_steambridge_remove_all_copies(std::slice::from_ref(args))
    }

    fn log(&self, level: Level, message: &str) {
        gamelib_log::log(Prefix::Steam, level, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;

    /// The floor the recorder carries (`steamSmallChannelsOracle.test.ts`).
    const FLOOR: usize = 35;

    /// The app every recorded case is about.
    const APP: &str = "730";

    fn family_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-steambridge/tests/fixtures/golden/small_channels")
    }

    /// Every case whose id starts with `prefix`, sorted.
    fn cases(prefix: &str) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = std::fs::read_dir(family_dir())
            .expect("the family folder")
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let id = path.file_stem()?.to_str()?.to_string();
                if !id.starts_with(prefix) {
                    return None;
                }
                let text = std::fs::read_to_string(&path).expect("a case");
                Some((id, serde_json::from_str(&text).expect("case json")))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        assert!(!out.is_empty(), "no {prefix} cases");
        out
    }

    /// A shell that answers what a case recorded and keeps what it was asked.
    #[derive(Default)]
    struct Fake {
        appdetails: Option<Result<Value, String>>,
        entries: Mutex<BTreeMap<String, Value>>,
        known: Option<Vec<Known>>,
        roots: Option<Value>,
        authoritative: bool,
        protected_roots: Option<Vec<String>>,
        protected_names: Vec<String>,
        sweep: Option<Result<Value, String>>,
        /// Every call that reached past the arguments, in order.
        calls: Mutex<Vec<String>>,
        /// The arguments of each sweep.
        swept: Mutex<Vec<Value>>,
    }

    impl Fake {
        fn called(&self, what: &str) {
            self.calls.lock().unwrap().push(what.to_string());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl BridgeStore for Fake {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.entries
                .lock()
                .unwrap()
                .get(app_id)?
                .get("bridge")
                .cloned()
        }

        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            self.called("write");
            let mut entries = self.entries.lock().unwrap();
            let Some(entry) = entries.get_mut(app_id).and_then(Value::as_object_mut) else {
                return Ok(false);
            };
            match record {
                Some(record) => entry.insert("bridge".to_string(), record),
                None => entry.remove("bridge"),
            };
            Ok(true)
        }
    }

    impl SteamBridgeShell for Fake {
        fn store_appdetails(&self, _app_id: &str) -> Result<Value, String> {
            self.called("appdetails");
            self.appdetails.clone().expect("a scripted store answer")
        }
        fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String> {
            self.called("ensure");
            self.entries
                .lock()
                .unwrap()
                .entry(app_id.to_string())
                .or_insert_with(
                    || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] }, "bridge": {} }),
                );
            Ok(())
        }
        fn verdict_store(&self) -> &dyn BridgeStore {
            self
        }
        fn known_installs(&self, _app_id: &str) -> Option<Vec<Known>> {
            self.called("census");
            self.known.clone()
        }
        fn protected_roots(&self) -> Option<Vec<String>> {
            self.protected_roots.clone()
        }
        fn protected_bottle_names(&self) -> Vec<String> {
            self.protected_names.clone()
        }
        fn poll_roots(&self, _app_id: &str) -> Option<Value> {
            self.called("roots");
            self.roots.clone()
        }
        fn bridge_authoritative(&self, _app_id: &str) -> bool {
            self.authoritative
        }
        fn remove_all_copies(&self, args: &Value) -> Result<Value, String> {
            self.called("sweep");
            self.swept.lock().unwrap().push(args.clone());
            self.sweep.clone().expect("a scripted sweep answer")
        }
        fn log(&self, _level: Level, _message: &str) {}
    }

    fn env(shell: &Arc<Fake>, shutdown: &Shutdown) -> SteamBridgeEnv {
        SteamBridgeEnv {
            shell: shell.clone(),
            native: None,
            shutdown: shutdown.clone(),
        }
    }

    fn script(value: &Value) -> Result<Value, String> {
        match value.get("reject").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(value["reply"].clone()),
        }
    }

    fn strings(value: &Value) -> Vec<String> {
        serde_json::from_value(value.clone()).expect("a list of strings")
    }

    #[test]
    fn every_case_of_the_family_is_replayed() {
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(family_dir().join("MANIFEST.json")).expect("the manifest"),
        )
        .expect("manifest json");
        let replayed = cases("size--").len() + cases("route--").len() + cases("removeall--").len();
        assert!(replayed >= FLOOR, "{replayed} cases");
        assert_eq!(manifest["count"], json!(replayed));
    }

    #[tokio::test]
    async fn the_install_size_answers_as_recorded() {
        for (id, case) in cases("size--") {
            let step = &case["steps"][0];
            let fake = Arc::new(Fake {
                appdetails: Some(script(&step["input"]["store"])),
                ..Fake::default()
            });
            let answer = install_size_channel(
                env(&fake, &Shutdown::new()),
                std::slice::from_ref(&step["input"]["appId"]),
            )
            .await;
            assert_eq!(answer, Ok(step["result"].clone()), "{id}");
            // A refused id reaches no store.
            let asked = !step["rust"].as_array().expect("rust").is_empty();
            assert_eq!(!fake.calls().is_empty(), asked, "{id}");
        }
    }

    #[tokio::test]
    async fn the_user_route_writes_and_refuses_as_recorded() {
        for (id, case) in cases("route--") {
            let step = &case["steps"][0];
            let fake = Arc::new(Fake::default());
            if let Some(entry) = case["seed"]["stores"]["steam_metadata"].get(APP) {
                fake.entries
                    .lock()
                    .unwrap()
                    .insert(APP.to_string(), entry.clone());
            }
            let answer = user_route_channel(
                env(&fake, &Shutdown::new()),
                std::slice::from_ref(&step["input"]["args"]),
            )
            .await;
            assert_eq!(answer, Ok(step["result"]["answer"].clone()), "{id}");
            let after = fake.entries.lock().unwrap().get(APP).cloned();
            assert_eq!(
                after.unwrap_or(Value::Null),
                step["result"]["entry"],
                "{id}"
            );
            if step["result"]["answer"]["ok"] == json!(false) {
                assert_eq!(fake.calls(), Vec::<String>::new(), "{id}");
            }
        }
    }

    #[tokio::test]
    async fn the_sweep_answers_and_sends_what_was_recorded() {
        for (id, case) in cases("removeall--") {
            let step = &case["steps"][0];
            let facts = &step["input"]["facts"];
            let removal = &facts["removal"];
            // A string is the reader that threw in the recording: here, the census that could not be read.
            let known: Option<Vec<Known>> = removal
                .get("knownInstalls")
                .filter(|known| !known.is_null())
                .map(|known| serde_json::from_value(known.clone()).expect("known installs"));
            let census_read = known.is_some();
            let fake = Arc::new(Fake {
                known,
                roots: Some(facts["roots"].clone()).filter(Value::is_object),
                authoritative: facts["bridgeAuthoritative"] == json!(true),
                protected_roots: removal.get("protectedRoots").map(strings),
                protected_names: removal
                    .get("protectedNames")
                    .map(strings)
                    .unwrap_or_default(),
                sweep: Some(script(&step["input"]["sweep"])),
                ..Fake::default()
            });
            let answer = remove_all_channel(
                env(&fake, &Shutdown::new()),
                std::slice::from_ref(&step["input"]["appName"]),
            )
            .await;
            let swept = fake.swept.lock().unwrap().clone();
            let recorded = step["rust"].as_array().expect("rust");
            if !census_read && !recorded.is_empty() {
                // The one recorded difference: the TypeScript sent `knownInstalls: null`; Rust refuses the sweep.
                assert_eq!(
                    recorded[0]["args"][0]["removal"]["knownInstalls"],
                    Value::Null
                );
                assert_eq!(answer, Ok(tally(0, 0, Some(SWEEP_FAILED))), "{id}");
                assert!(swept.is_empty(), "{id}: nothing may be removed");
                continue;
            }
            assert_eq!(answer, Ok(step["result"].clone()), "{id}");
            let sent: Vec<Value> = recorded
                .iter()
                .map(|call| call["args"][0].clone())
                .collect();
            assert_eq!(swept, sent, "{id}");
        }
    }

    /// The census, the roots and the protected folders are each needed: without any one of them nothing is swept.
    #[tokio::test]
    async fn a_missing_fact_refuses_the_whole_sweep() {
        let readable = || Fake {
            known: Some(Vec::new()),
            roots: Some(json!({ "steamRoot": "/steam" })),
            protected_roots: Some(vec!["/home/tester".to_string()]),
            sweep: Some(Ok(json!({ "removed": 1, "refused": 0 }))),
            ..Fake::default()
        };
        for missing in ["census", "roots", "protected"] {
            let mut fake = readable();
            match missing {
                "census" => fake.known = None,
                "roots" => fake.roots = None,
                _ => fake.protected_roots = None,
            }
            let fake = Arc::new(fake);
            let answer = remove_all_channel(env(&fake, &Shutdown::new()), &[json!(APP)]).await;
            assert_eq!(answer, Ok(tally(0, 0, Some(SWEEP_FAILED))), "{missing}");
            assert!(fake.swept.lock().unwrap().is_empty(), "{missing}");
        }
        let fake = Arc::new(readable());
        let answer = remove_all_channel(env(&fake, &Shutdown::new()), &[json!(APP)]).await;
        assert_eq!(answer, Ok(tally(1, 0, None)));
    }

    /// The boundary the sidecar's schemas held: exactly one argument, and no unknown member in the route object.
    #[tokio::test]
    async fn a_wrong_argument_count_and_unknown_members_are_refused_unread() {
        let fake = Arc::new(Fake::default());
        let shutdown = Shutdown::new();
        for args in [Vec::new(), vec![json!(APP), json!(APP)]] {
            for refused in [
                install_size_channel(env(&fake, &shutdown), &args).await,
                user_route_channel(env(&fake, &shutdown), &args).await,
                remove_all_channel(env(&fake, &shutdown), &args).await,
            ] {
                let error = refused.expect_err("a wrong argument count");
                assert!(
                    error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                    "{error}"
                );
            }
        }
        let extra = [json!({ "appId": APP, "userRoute": "bridge", "path": "/x" })];
        assert_eq!(
            user_route_channel(env(&fake, &shutdown), &extra).await,
            Ok(json!({ "ok": false, "error": "invalid-payload" }))
        );
        assert_eq!(fake.calls(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn nothing_starts_once_exit_has_begun() {
        let fake = Arc::new(Fake::default());
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        assert_eq!(
            remove_all_channel(env(&fake, &shutdown), &[json!(APP)]).await,
            Err("steamRemoveAllCopies:shutting-down".to_string())
        );
        assert_eq!(fake.calls(), Vec::<String>::new());
    }
}
