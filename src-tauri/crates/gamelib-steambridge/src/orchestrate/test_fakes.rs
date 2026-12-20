//! The recording fake behind every orchestrator port, shared by this module's unit tests and the golden replay
//! (which includes the file by `#[path]`).
//!
//! It runs a golden's `rust` list as a script: each port call takes the next entry, checks its channel and its
//! arguments, and answers its reply or rejection. A call that does not match is recorded in `problems` rather
//! than panicking, so the run finishes and the test reports every difference. The recorder's placeholders
//! (`<HOME>`, `<CURRENT_PIN>`) are opaque strings here: nothing under test reads a file.

#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::provision::{ProvisionAnswer, ProvisionRequest, ProvisionStatus};
use gamelib_steambridge::head::ports::{EnginePorts, EnsureOutcome, PinFacts, SettingsSource};
use gamelib_steambridge::install::{FinishArgs, InstallArgs};
use gamelib_steambridge::maintenance::update::UpdateArgs;
use gamelib_steambridge::maintenance::verify::VerifyArgs;
use gamelib_steambridge::orchestrate::ports::{
    BottleSettings, Bottles, EngineCreation, EngineDownload, FanOut, InstallOps, LeaseAnswer,
    Leases, MaintenanceOps, RemovalRead, RemovalSource, RunEvents, RunVerdicts, SessionPhases,
};
use gamelib_steambridge::orchestrate::OrchestrateCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// An answer that is pending once, so two runs driven together take the script's entries in turns, as the
/// recorder's two runs did.
fn later<T: Send + 'static>(value: T) -> BoxFuture<T> {
    Box::pin(async move {
        tokio::task::yield_now().await;
        value
    })
}

type Hook = Arc<dyn Fn() + Send + Sync>;

/// The redist member of an op's wire arguments: the settings, or why the pass is skipped.
fn redist_wire(wire: &mut Value, settings: Option<Value>, skipped: Option<String>) {
    if let Some(settings) = settings {
        wire["bottleSettings"] = settings;
    }
    if let Some(reason) = skipped {
        wire["redistSkipped"] = json!(reason);
    }
}

/// The script and everything the run did outside it.
#[derive(Default)]
pub struct Fake {
    script: Mutex<VecDeque<Value>>,
    /// The `removal` member of the script's install call: the facts the removal port answers.
    removal: Option<Value>,
    /// Every difference between a call and the script.
    pub problems: Mutex<Vec<String>>,
    /// Every channel called, in order.
    pub calls: Mutex<Vec<String>>,
    /// The terminal `done` events the orchestrator sent.
    pub dones: Mutex<usize>,
    /// The `steam_metadata` entries, by appId.
    pub metadata: Mutex<BTreeMap<String, Value>>,
    /// The cancel ids seen, in order: the recorder's `<id-N>`.
    ids: Mutex<Vec<String>>,
    /// Run when the named channel is called, before it answers.
    during: Mutex<Option<(&'static str, Hook)>>,
    /// The per-game bottle is not there yet.
    pub bottle_missing: AtomicBool,
    /// Every bottle name the bottle port was asked about.
    pub bottles_asked: Mutex<Vec<String>>,
    /// Everything sent to the frontend, as the recorder's `emits`.
    pub emits: Mutex<Vec<Value>>,
    /// A channel whose call panics, standing for a port that does.
    pub panic_on: Mutex<Option<&'static str>>,
    /// The fan-outs the recorder had no channel for.
    pub fanned_out: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new(script: Vec<Value>) -> Arc<Fake> {
        let removal = script
            .iter()
            .find(|entry| entry["channel"] == "steambridge_install")
            .map(|entry| entry["args"][0]["removal"].clone());
        Arc::new(Fake {
            script: Mutex::new(script.into()),
            removal,
            ..Fake::default()
        })
    }

    /// Runs `hook` whenever `channel` is called, before it answers.
    pub fn during(&self, channel: &'static str, hook: impl Fn() + Send + Sync + 'static) {
        *lock(&self.during) = Some((channel, Arc::new(hook)));
    }

    /// The channel of the next unconsumed entry.
    pub fn next_channel(&self) -> Option<String> {
        lock(&self.script)
            .front()
            .and_then(|entry| entry["channel"].as_str())
            .map(str::to_string)
    }

    /// The channels the run never called.
    pub fn remaining(&self) -> Vec<String> {
        lock(&self.script)
            .iter()
            .filter_map(|entry| entry["channel"].as_str())
            .map(str::to_string)
            .collect()
    }

    fn problem(&self, text: String) {
        lock(&self.problems).push(text);
    }

    /// The recorder's spelling of a cancel id.
    fn id(&self, id: &str) -> String {
        let mut ids = lock(&self.ids);
        let at = ids.iter().position(|seen| seen == id).unwrap_or_else(|| {
            ids.push(id.to_string());
            ids.len() - 1
        });
        format!("<id-{}>", at + 1)
    }

    /// Takes the next entry: checks the channel and, unless `args` is `None`, the arguments.
    pub fn take(&self, channel: &str, args: Option<Value>) -> Result<Value, String> {
        lock(&self.calls).push(channel.to_string());
        let panics = *lock(&self.panic_on) == Some(channel);
        assert!(!panics, "the {channel} port panics");
        let entry = {
            let mut script = lock(&self.script);
            match script.front() {
                Some(entry) if entry["channel"] == channel => script.pop_front(),
                _ => None,
            }
        };
        let Some(entry) = entry else {
            let next = self.next_channel();
            self.problem(format!("called {channel}, the script has {next:?}"));
            return Err("test:unexpected".to_string());
        };
        if let Some(args) = args {
            if entry["args"] != args {
                self.problem(format!("{channel} args {args} != {}", entry["args"]));
            }
        }
        let hook = lock(&self.during)
            .as_ref()
            .filter(|(during, _)| *during == channel)
            .map(|(_, hook)| hook.clone());
        if let Some(hook) = hook {
            hook();
        }
        match entry["reject"].as_str() {
            Some(word) => Err(word.to_string()),
            None => Ok(entry["reply"].clone()),
        }
    }
}

impl Leases for Fake {
    fn acquire(&self, reason: &str, app_name: &str) -> BoxFuture<LeaseAnswer> {
        let reply = self.take(
            "lease_acquire",
            Some(json!([{ "reason": reason, "appName": app_name }])),
        );
        later(match reply {
            Ok(reply) if reply["ok"] == true => LeaseAnswer::Granted(7),
            Ok(reply) => {
                LeaseAnswer::Refused(reply["reason"].as_str().unwrap_or_default().to_string())
            }
            Err(word) => LeaseAnswer::Refused(word),
        })
    }

    fn release(&self, lease_id: u32) -> BoxFuture<()> {
        if lease_id != 7 {
            self.problem(format!("released lease {lease_id}"));
        }
        let _ = self.take("lease_release", Some(json!([])));
        later(())
    }
}

impl InstallOps for Fake {
    fn install(
        &self,
        args: InstallArgs,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let mut wire = json!({
            "appId": args.app_id,
            "installArgs": args.install_args,
            "removal": {
                "knownInstalls": args.removal.known_installs,
                "selfKey": args.removal.self_key,
                "protectedRoots": args.removal.protected_roots,
                "protectedNames": args.removal.protected_names,
            },
        });
        if let Some(settings) = args.bottle_settings {
            wire["bottleSettings"] = settings;
        }
        if let Some(reason) = args.redist_skipped {
            wire["redistSkipped"] = json!(reason);
        }
        later(self.take("steambridge_install", Some(json!([wire]))))
    }

    fn finish(&self, args: FinishArgs) -> BoxFuture<Result<Value, String>> {
        later(self.take(
            "steambridge_install_finish",
            Some(json!([{ "appId": args.app_id }])),
        ))
    }

    fn drm_prefetch(
        &self,
        app_id: &str,
        drm_wrapper: &str,
        ceg_markers: &[String],
    ) -> BoxFuture<Result<Value, String>> {
        later(self.take(
            "steambridge_drm_prefetch",
            Some(
                json!([{ "appId": app_id, "drmWrapper": drm_wrapper, "cegMarkers": ceg_markers }]),
            ),
        ))
    }
}

impl SessionPhases for Fake {
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        later(self.take(
            "steambridge_session_phase",
            Some(json!([{ "appId": app_id }])),
        ))
    }
}

impl MaintenanceOps for Fake {
    fn verify(
        &self,
        args: VerifyArgs,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let mut wire = json!({
            "appId": args.app_id,
            "running": args.running,
            "busy": args.busy,
        });
        redist_wire(&mut wire, args.bottle_settings, args.redist_skipped);
        later(self.take("steambridge_verify", Some(json!([wire]))))
    }

    fn update(
        &self,
        args: UpdateArgs,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let mut wire = json!({
            "appId": args.app_id,
            "running": args.running,
            "unattended": args.unattended,
            "optInDlc": args.opt_in_dlc,
        });
        redist_wire(&mut wire, args.bottle_settings, args.redist_skipped);
        later(self.take("steambridge_update", Some(json!([wire]))))
    }
}

impl BottleSettings for Fake {
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        let reply = self.take(
            "steambridge_bridge_bottle_settings",
            Some(json!([{ "appId": app_id }])),
        );
        later(reply.map(|reply| reply["settings"].clone()))
    }
}

impl EngineCreation for Fake {
    fn decide_creation(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        later(self.take("engine_decide_creation", Some(json!([{ "key": app_id }]))))
    }

    fn current_pin_id(&self) -> String {
        "<CURRENT_PIN>".to_string()
    }

    fn ensure(&self, pin_id: &str, app_id: &str, cancel_id: &str) -> BoxFuture<EngineDownload> {
        let args = json!([{
            "pinId": pin_id,
            "appName": app_id,
            "runner": "steam",
            "cancelId": self.id(cancel_id),
        }]);
        later(match self.take("engine_fallback_ensure", Some(args)) {
            Ok(reply) if reply["ok"] == true => {
                match serde_json::from_value(reply["engine"].clone()) {
                    Ok(engine) => EngineDownload::Ready(engine),
                    Err(_) => EngineDownload::Failed {
                        reason: "download-failed".to_string(),
                        close_status: true,
                    },
                }
            }
            Ok(reply) if reply["aborted"] == true => EngineDownload::Aborted,
            Ok(reply) => EngineDownload::Failed {
                reason: reply["reason"].as_str().unwrap_or_default().to_string(),
                close_status: false,
            },
            Err(_) => EngineDownload::Failed {
                reason: "download-failed".to_string(),
                close_status: true,
            },
        })
    }
}

impl Bottles for Fake {
    fn is_ready(&self, bottle: &str) -> bool {
        lock(&self.bottles_asked).push(bottle.to_string());
        !self.bottle_missing.load(Ordering::SeqCst)
    }

    fn provision(&self, request: ProvisionRequest) -> BoxFuture<Result<ProvisionAnswer, String>> {
        lock(&self.bottles_asked).push(request.bottle_name.clone());
        let mut wire = json!({
            "bottleName": request.bottle_name,
            "hintWineBins": request.hint_wine_bins,
        });
        if let Some(id) = &request.cancel_id {
            wire["cancelId"] = json!(self.id(id));
        }
        if let Some(kind) = &request.wine_version_type {
            wire["wineVersionType"] = json!(kind);
        }
        if let Some(fallback) = &request.fallback {
            wire["fallbackEngine"] = fallback.engine.clone();
            wire["fallbackPinId"] = json!(fallback.pin_id);
        }
        if !request.fallback_settings.is_null() {
            wire["fallbackSettings"] = request.fallback_settings.clone();
        }
        if let Some(ms) = request.create_timeout_ms {
            wire["createTimeoutMs"] = json!(ms);
        }
        if request.aborted {
            wire["aborted"] = json!(true);
        }
        let reply = self.take("steambridge_bottle_provision", Some(json!([wire])));
        later(reply.map(|reply| {
            let text = |key: &str| reply[key].as_str().map(str::to_string);
            ProvisionAnswer {
                status: if reply["status"] == "done" {
                    ProvisionStatus::Done
                } else {
                    ProvisionStatus::Error
                },
                error_code: text("errorCode"),
                error: text("error"),
                created_here: reply["createdHere"].as_bool(),
            }
        }))
    }

    fn discard(&self, bottle: &str) -> BoxFuture<Result<bool, String>> {
        lock(&self.bottles_asked).push(bottle.to_string());
        let reply = self.take(
            "steambridge_bottle_discard",
            Some(json!([{ "bottleName": bottle }])),
        );
        later(reply.map(|reply| reply["removed"] == true))
    }
}

impl RemovalSource for Fake {
    fn removal_facts(&self, _app_id: &str) -> BoxFuture<Result<RemovalRead, String>> {
        let facts = self.removal.clone().unwrap_or(Value::Null);
        let strings = |value: &Value| -> Vec<String> {
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        };
        let roots = strings(&facts["protectedRoots"]);
        // An unreadable read records no protected root at all; an unreadable census alone records them.
        later(if roots.is_empty() {
            Err("test:unreadable".to_string())
        } else {
            Ok(RemovalRead {
                known_installs: Some(facts["knownInstalls"].clone()).filter(|v| !v.is_null()),
                protected_roots: roots,
                protected_names: strings(&facts["protectedNames"]),
            })
        })
    }
}

impl RunEvents for Fake {
    fn status(&self, app_id: &str, status: &str, context: Option<&str>) {
        if status == "done" && context.is_none() {
            *lock(&self.dones) += 1;
        }
        let mut frame = json!({ "appName": app_id, "runner": "steam", "status": status });
        if let Some(context) = context {
            frame["context"] = json!(context);
        }
        lock(&self.emits).push(json!({ "channel": "gameStatusUpdate", "args": [frame] }));
    }

    fn setup_required(&self, payload: Value) {
        lock(&self.emits).push(json!({ "channel": "steamBridgeSetupRequired", "args": [payload] }));
    }
}

impl FanOut for Fake {
    fn cancel_depot_run(&self, app_id: &str) {
        let _ = self.take("steaminstall_cancel", Some(json!([{ "appId": app_id }])));
    }

    fn cancel_tracked_ops(&self, app_id: &str) {
        lock(&self.fanned_out).push(format!("tracked:{app_id}"));
    }

    fn cancel_provision(&self, cancel_id: &str) {
        let args = json!([{ "cancelId": self.id(cancel_id) }]);
        let _ = self.take("steambridge_bottle_provision_cancel", Some(args));
    }

    fn cancel_engine_download(&self, cancel_id: &str) {
        let args = json!([{ "cancelId": self.id(cancel_id) }]);
        let _ = self.take("engine_cancel", Some(args));
    }
}

impl RunVerdicts for Fake {
    fn mark_bridge_failed(&self, app_id: &str) -> BoxFuture<()> {
        let _ = self.take(
            "steamlib_bridge_failed",
            Some(json!([{ "appId": app_id, "op": "mark" }])),
        );
        later(())
    }

    fn mark_forced_windows(&self, app_id: &str) -> BoxFuture<()> {
        if let Some(entry) = lock(&self.metadata).get_mut(app_id) {
            entry["forcedWindowsViaBottle"] = json!(true);
        }
        later(())
    }
}

impl EnginePorts for Fake {
    fn stored_override(&self, _app_id: &str) -> Value {
        Value::Null
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn monitor_phase(&self, app_id: &str) -> BoxFuture<Option<String>> {
        let reply = self.take(
            "steambridge_session_phase",
            Some(json!([{ "appId": app_id }])),
        );
        later(
            reply
                .ok()
                .and_then(|reply| reply["phase"].as_str().map(str::to_string)),
        )
    }

    fn decide_launch(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        later(self.take("engine_decide_launch", Some(json!([request]))))
    }

    fn ensure_pinned_engine(&self, pin_id: &str, _app_id: &str) -> BoxFuture<EnsureOutcome> {
        // The recorder's pseudo-entry for the DXVK restore: the pin object it was asked for.
        let recorded = lock(&self.script)
            .front()
            .map(|entry| entry["args"][0]["id"].clone());
        if recorded != Some(json!(pin_id)) {
            self.problem(format!("restored pin {pin_id}, recorded {recorded:?}"));
        }
        let _ = self.take("restore_pin_engine", None);
        later(EnsureOutcome::Ready)
    }

    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        later(self.take("engine_bottle_prepare", Some(json!([request]))))
    }

    fn restore_pin_id(&self, _bottle: &str) -> String {
        "<CURRENT_PIN>".to_string()
    }

    fn is_crossover_missing(&self, _: Vec<String>) -> BoxFuture<Result<bool, String>> {
        unimplemented!("no driver asks this")
    }
    fn pin_facts(&self, _: &str) -> PinFacts {
        unimplemented!("no driver asks this")
    }
    fn path_exists(&self, _: &str) -> bool {
        unimplemented!("no driver asks this")
    }
    fn register_selection(&self, _: &str, _: &EngineSelection) {
        unimplemented!("no driver asks this")
    }
    fn record_decision(&self, _: Value) -> BoxFuture<Result<Value, String>> {
        unimplemented!("no driver asks this")
    }
    fn state_facts(&self, _: &str) -> Value {
        unimplemented!("no driver asks this")
    }
    fn clear_selection(&self, _: &str) -> BoxFuture<Result<(), String>> {
        unimplemented!("no driver asks this")
    }
    fn reconcile_marker(&self, _: &str) -> BoxFuture<Result<Value, String>> {
        unimplemented!("no driver asks this")
    }
    fn hold_page_probes(&self, _: &str) -> BoxFuture<Box<dyn std::any::Any + Send>> {
        unimplemented!("no driver asks this")
    }
    fn preflight_crossover(&self, _: Value) -> BoxFuture<Result<Value, String>> {
        unimplemented!("no driver asks this")
    }
}

impl SettingsSource for Fake {
    fn global_settings(&self) -> Value {
        json!({ "defaultSteamPath": "<HOME>/Steam" })
    }

    fn crossover_wine(&self, _label: &str) -> Option<Value> {
        None
    }

    fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
        None
    }

    /// The shape the engine's `build_fallback_game_settings` gives a title on a built-in engine.
    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value {
        let mut settings = base.clone();
        settings["wineCrossoverBottle"] = json!(bottle);
        settings["winePrefix"] = json!(format!(
            "<HOME>/Library/Application Support/CrossOver/Bottles/{bottle}"
        ));
        settings["wineVersion"] = json!({
            "type": "wine",
            "bin": engine.wine_bin,
            "name": engine.label,
            "wineserver": engine.wineserver_bin,
        });
        settings["autoInstallDxvk"] = json!(false);
        settings["autoInstallDxvkNvapi"] = json!(false);
        settings["autoInstallVkd3d"] = json!(false);
        settings["enviromentOptions"] = json!([
            { "key": "USER", "value": "crossover" },
            { "key": "WINEDEBUG", "value": "-all" },
            { "key": "MVK_CONFIG_LOG_LEVEL", "value": "0" },
        ]);
        settings
    }
}

/// A context with every port filled by `fake`.
pub fn ctx(fake: &Arc<Fake>, catalog: Catalog, shutdown: Shutdown) -> OrchestrateCtx {
    OrchestrateCtx {
        leases: fake.clone(),
        ops: fake.clone(),
        maintenance: fake.clone(),
        phases: fake.clone(),
        engine: fake.clone(),
        settings: fake.clone(),
        bottle_settings: fake.clone(),
        creation: fake.clone(),
        bottles: fake.clone(),
        removal: fake.clone(),
        events: fake.clone(),
        verdicts: fake.clone(),
        fan_out: fake.clone(),
        catalog: Arc::new(catalog),
        shutdown,
    }
}
