//! The bridge install driver (98.3-02): `installBridgeGame` of `bridgeInstallDriver.ts`, in its order, over the
//! orchestrator's ports. It takes the per-game name guard, the lease, the engine settings of the install-time
//! redists (`resolveInstallEngineSettings`), the removal facts, the install op, the DRM prefetch tail and the owed
//! finish.
//!
//! A missing per-game bottle is created first ([`super::provision`]), and the redists then run on the engine that
//! owns it. A run cancelled once the bottle is made discards it, only if this run made it, and answers abort.
//!
//! **Cancel and join.** The caller holds the title's [`Run`] ([`super::cancel::begin`]) before the call, so a
//! cancel reaches the run however early it lands. A second run of a title that has one live follows its flight
//! ([`super::joined`]): both take the lease and read the settings, one calls the op and its finish.
//!
//! **Done and toast.** The one install toast is `steambridge_install_finish`'s, so the driver sends none. The
//! terminal `done` comes from Rust wherever an op ran (finish, or the op's own guard); the driver sends one wherever
//! Rust may have sent none: a cancel before the op, an op that did not answer (a panic included, because the word
//! does not prove the op's guard ran), a panic before the op. A lease refusal and a refused appId started no work and
//! send none. A `done` on an already settled tile is harmless, a missing one is not. The one exception is the op's busy
//! refusal (95.3 WR-02): another op holds the title, its tile is still live and it sends the terminal `done`.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Map, Value};

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::errors::{classify_copy, GENERIC};
use gamelib_steaminstall::install::{result_for_refusal, USER_INSTALL};

use gamelib_engine::engines::NonCrossoverEngine;

use super::cancel::{HookGuard, Run};
use super::joined::{joined, Joined};
use super::ports::{EngineDownload, LeaseAnswer, RemovalRead};
use super::provision::{provision_for_install, setup_required, InstallEngine, Provisioned, Stop};
use super::OrchestrateCtx;
use crate::flight::FlightKind;
use crate::head::engine::{decision_from, prepare_bottle, Decision, Prepared};
use crate::install::{FinishArgs, InstallArgs, RemovalFacts, REDIST_SKIPPED_MAX};

/// What the download queue hands a bridge install.
pub struct RunArgs {
    /// The queue's install args, passed to the op as they are.
    pub install_args: Map<String, Value>,
    /// The title was forced onto the bridge by the user's Windows choice.
    pub force_windows_via_bottle: bool,
}

/// The name the run holds on the shutdown token.
const REGISTRANT: &str = "bridge install run";

pub(super) fn abort() -> Value {
    json!({ "status": "abort" })
}

/// The generic install failure, with a retry: what an op that did not answer, or answered nothing readable, reads.
pub(super) fn generic(ctx: &OrchestrateCtx) -> Value {
    let classified = classify_copy(GENERIC, &ctx.catalog);
    json!({ "status": "error", "error": classified.message, "errorAction": classified.action })
}

/// What an install or update refused as busy answers (95.3 WR-02): another op holds the title and this one touched
/// nothing. The text is for the log only; the download queue renders the user's copy from the `busy` flag.
pub(super) fn busy_refusal() -> Value {
    json!({ "status": "error", "error": "another operation is running for this game", "busy": true })
}

/// What the run still owes when it ends, however it ends.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Owed {
    /// No op was reached: the `done` is this run's.
    Done,
    /// The install op was called: its finish is owed.
    Finish,
    Nothing,
}

/// The run's drop guard: a return, a panic and a dropped future all send what is owed and give the lease back.
pub(super) struct Terminal<'a> {
    pub(super) ctx: &'a OrchestrateCtx,
    pub(super) app_id: &'a str,
    pub(super) lease: Option<u32>,
    pub(super) owed: Owed,
}

impl Terminal<'_> {
    /// The run ends here with its own `done`.
    pub(super) fn done(&mut self) {
        self.ctx.events.done(self.app_id);
        self.owed = Owed::Nothing;
    }

    async fn release(&mut self) {
        if let Some(lease) = self.lease.take() {
            self.ctx.leases.release(lease).await;
        }
    }
}

impl Drop for Terminal<'_> {
    fn drop(&mut self) {
        match self.owed {
            Owed::Done => self.ctx.events.done(self.app_id),
            // The call starts the work (the port rule), so the future is not needed.
            Owed::Finish => drop(self.ctx.ops.finish(FinishArgs {
                app_id: self.app_id.to_string(),
            })),
            Owed::Nothing => {}
        }
        if let Some(lease) = self.lease.take() {
            drop(self.ctx.leases.release(lease));
        }
    }
}

/// Runs one bridge install of `run`'s title and answers its `InstallResult`. A panic in a port goes on to the
/// caller, after the guard has sent what was owed.
pub async fn run_install(ctx: &OrchestrateCtx, run: &Run, args: RunArgs) -> Value {
    let app_id = run.app_id();
    // The per-game name guard: nothing below may see an appId that is not a number (T-98.3-03).
    let Some(bottle) = bridge_bottle_name_for(app_id) else {
        ctx.verdicts.mark_bridge_failed(app_id).await;
        return json!({ "status": "error", "error": format!("Invalid appId: \"{app_id}\"") });
    };
    let _registrant = ctx.shutdown.register(REGISTRANT);
    let lease = match ctx.leases.acquire(USER_INSTALL, app_id).await {
        LeaseAnswer::Granted(lease) => lease,
        LeaseAnswer::Refused(refusal) => return result_for_refusal(&ctx.catalog, app_id, &refusal),
    };
    let mut terminal = Terminal {
        ctx,
        app_id,
        lease: Some(lease),
        owed: Owed::Done,
    };
    let force_windows = args.force_windows_via_bottle;
    let result = run_held(&mut terminal, run, &bottle, args).await;
    terminal.release().await;
    if force_windows && result["status"] == "done" && result["deferredToSetup"] != true {
        ctx.verdicts.mark_forced_windows(app_id).await;
    }
    result
}

/// The run under its lease.
async fn run_held(terminal: &mut Terminal<'_>, run: &Run, bottle: &str, args: RunArgs) -> Value {
    let (ctx, app_id) = (terminal.ctx, terminal.app_id);
    if cancelled(ctx, run) {
        terminal.done();
        return abort();
    }
    let mut install_engine = None;
    // Whether this run made the bottle: a cancel at any later check discards it, as no install used it.
    let mut made_here = false;
    if !ctx.bottles.is_ready(bottle) {
        match provision_for_install(ctx, run, bottle).await {
            Provisioned::Ready {
                engine,
                created_here,
            } => {
                if cancelled(ctx, run) {
                    if created_here {
                        discard(ctx, app_id, bottle).await;
                    }
                    terminal.done();
                    return abort();
                }
                install_engine = Some(engine);
                made_here = created_here;
            }
            Provisioned::SetupRequired => {
                terminal.done();
                return setup_required(ctx, app_id, args.force_windows_via_bottle);
            }
            Provisioned::Stop(Stop { answer, done }) => {
                if done {
                    terminal.done();
                } else {
                    terminal.owed = Owed::Nothing;
                }
                return answer;
            }
        }
    }
    let settings = redist_settings(ctx, run, bottle, install_engine.as_ref()).await;
    let (bottle_settings, redist_skipped) = match settings {
        Ok(settings) => (Some(settings), None),
        Err(reason) => {
            // The reason can carry a path, so the line does not (T-28-04).
            log::warn!(
                "SteamGame: appId {app_id} install-time shared redists skipped: no usable engine"
            );
            (None, Some(capped(&reason)))
        }
    };
    let removal = removal_facts(ctx, app_id).await;
    if cancelled(ctx, run) {
        if made_here {
            discard(ctx, app_id, bottle).await;
        }
        terminal.done();
        return abort();
    }
    let op = InstallArgs {
        app_id: app_id.to_string(),
        install_args: args.install_args,
        bottle_settings,
        redist_skipped,
        removal,
    };
    match joined(app_id, run.token(), || flight(terminal, run, op)).await {
        Joined::Ran(result) => result,
        // The leading run sends the done and calls the finish, or its guard did.
        Joined::Followed(result) => {
            terminal.owed = Owed::Nothing;
            result.unwrap_or_else(|| generic(ctx))
        }
        // This run waited for another's cancelled flight and ran no op, so the bottle it made has no user.
        Joined::Cancelled => {
            if made_here {
                discard(ctx, app_id, bottle).await;
            }
            terminal.done();
            abort()
        }
    }
}

pub(super) fn cancelled(ctx: &OrchestrateCtx, run: &Run) -> bool {
    run.token().is_cancelled() || ctx.shutdown.token().is_cancelled()
}

/// Discards the bottle this run created and no longer wants. Best effort: the run answers abort either way.
async fn discard(ctx: &OrchestrateCtx, app_id: &str, bottle: &str) {
    if !matches!(ctx.bottles.discard(bottle).await, Ok(true)) {
        log::warn!("SteamGame: appId {app_id} the new bridge bottle was not discarded");
    }
}

/// The leading run's flight: the op, the DRM tail and the owed finish, with a cancel fanned out to the depot run
/// and the tracked ops for as long as it lasts.
async fn flight(terminal: &mut Terminal<'_>, run: &Run, op: InstallArgs) -> Value {
    let (ctx, app_id) = (terminal.ctx, terminal.app_id);
    let _cancel = cancel_ops_on_cancel(ctx, run);
    terminal.owed = Owed::Finish;
    let (result, prefetch) = match ctx.ops.install(op, run.token().clone()).await {
        Ok(reply) => read_reply(&reply).unwrap_or_else(|| (generic(ctx), None)),
        Err(word) => {
            log::warn!("SteamGame: the Rust bridge install did not answer for appId {app_id}");
            // The busy refusal sends no `done`: the op that holds the title owns the tile. A bottle this run made is
            // left alone too, as that op may be working on it.
            //
            // Every other rejection sends a `done`, the panic word too: the op's own guard sends one when it ran, but
            // the word is also what a panic before the guard, the dispatch's own catch and a guard whose send failed
            // answer, and a missing `done` leaves the tile stuck while a second one on a settled tile changes
            // nothing (IN-02).
            let result = if word == FlightKind::Install.busy() {
                busy_refusal()
            } else {
                ctx.events.done(app_id);
                if word == "steambridge:shutting-down" {
                    abort()
                } else {
                    generic(ctx)
                }
            };
            (result, None)
        }
    };
    drm_tail(ctx, app_id, prefetch).await;
    let finished = ctx
        .ops
        .finish(FinishArgs {
            app_id: app_id.to_string(),
        })
        .await;
    terminal.owed = Owed::Nothing;
    let sent = finished.is_ok_and(|reply| reply["sent"] == true);
    if !sent && result["status"] == "done" {
        log::warn!("SteamGame: appId {app_id} the owed install finish was not confirmed");
    }
    result
}

/// A cancel of the run reaches the depot run and the tracked ops for as long as the guards live.
pub(super) fn cancel_ops_on_cancel(ctx: &OrchestrateCtx, run: &Run) -> [HookGuard; 2] {
    let depot = {
        let (fan_out, app_id) = (ctx.fan_out.clone(), run.app_id().to_string());
        run.on_cancel(move || fan_out.cancel_depot_run(&app_id))
    };
    let tracked = {
        let (fan_out, app_id) = (ctx.fan_out.clone(), run.app_id().to_string());
        run.on_cancel(move || fan_out.cancel_tracked_ops(&app_id))
    };
    [depot, tracked]
}

/// Runs the DRM prefetch an op's reply asks for. Best effort: the op already answered, and a failed fetch of
/// Valve's components changes nothing.
pub(super) async fn drm_tail(ctx: &OrchestrateCtx, app_id: &str, prefetch: Option<Prefetch>) {
    let Some(prefetch) = prefetch else {
        return;
    };
    let fetched = ctx
        .ops
        .drm_prefetch(app_id, &prefetch.drm_wrapper, &prefetch.ceg_markers)
        .await;
    match fetched {
        Ok(reply) if reply["status"] != "error" => {}
        _ => log::warn!("SteamGame: appId {app_id} valve-component prefetch failed"),
    }
}

/// The DRM prefetch an op's reply asks for.
pub(super) struct Prefetch {
    drm_wrapper: String,
    ceg_markers: Vec<String>,
}

/// The op's reply `{ result, drmPrefetch }`, `None` when it reads as neither. A prefetch comes only with `done`.
pub(super) fn read_reply(reply: &Value) -> Option<(Value, Option<Prefetch>)> {
    let prefetch = read_prefetch(reply.as_object()?.get("drmPrefetch")?)?;
    let result = reply.get("result")?;
    let status = result.get("status")?.as_str()?;
    if !matches!(status, "done" | "error" | "abort") {
        return None;
    }
    if prefetch.is_some() && status != "done" {
        return None;
    }
    Some((result.clone(), prefetch))
}

/// A `drmPrefetch` member: `null`, or a SteamStub decision. `None` for any other shape.
pub(super) fn read_prefetch(prefetch: &Value) -> Option<Option<Prefetch>> {
    if prefetch.is_null() {
        return Some(None);
    }
    let drm_wrapper = prefetch.get("drmWrapper")?.as_str()?;
    if drm_wrapper != "steamstub" {
        return None;
    }
    let ceg_markers = prefetch
        .get("cegMarkers")?
        .as_array()?
        .iter()
        .map(|marker| marker.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    let prefetch = Prefetch {
        drm_wrapper: drm_wrapper.to_string(),
        ceg_markers,
    };
    Some(Some(prefetch))
}

/// The skip reason at the op's bound, in UTF-16 code units.
pub(super) fn capped(reason: &str) -> String {
    let mut units = 0;
    reason
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= REDIST_SKIPPED_MAX
        })
        .collect()
}

/// The facts the op's dead-end bottle removals decide on. Unreadable facts have unknown known installs, never none,
/// so the guard refuses the removal.
async fn removal_facts(ctx: &OrchestrateCtx, app_id: &str) -> RemovalFacts {
    let read = ctx
        .removal
        .removal_facts(app_id)
        .await
        .unwrap_or_else(|_| {
            log::warn!(
                "SteamGame: the removal facts could not be read for appId {app_id}, so the install's bottle \
                 removal will be refused"
            );
            RemovalRead {
                known_installs: None,
                protected_roots: Vec::new(),
                protected_names: Vec::new(),
            }
        });
    RemovalFacts {
        known_installs: read.known_installs,
        self_key: format!("steam:{app_id}"),
        protected_roots: read.protected_roots,
        protected_names: read.protected_names,
    }
}

/// The engine settings the install-time redists run with: those of the engine that just created the bottle
/// (`install_engine`), else the same decision and preparation as a launch. `Err` is the reason they are skipped; the
/// install goes on either way.
///
/// The launch head's `engine_state_facts` is not asked: the TypeScript path recorded no engine state at install.
pub(super) async fn redist_settings(
    ctx: &OrchestrateCtx,
    run: &Run,
    bottle: &str,
    install_engine: Option<&InstallEngine>,
) -> Result<Value, String> {
    let app_id = run.app_id();
    match install_engine {
        Some(InstallEngine::CrossOver) => return crossover_settings(ctx, app_id).await,
        Some(InstallEngine::BuiltIn(built_in)) => {
            return Ok(built_in_settings(ctx, bottle, built_in));
        }
        None => {}
    }
    // A port's rejected call reads as the TS `String(error)`.
    let thrown = |error: String| format!("Error: {error}");
    let engine = ctx.engine.as_ref();
    let stored_override = engine.stored_override(app_id);
    let mut request = json!({ "key": app_id, "bottleName": bottle });
    if !stored_override.is_null() {
        request["override"] = stored_override;
    }
    request["monitorPhase"] = json!(engine.monitor_phase(app_id).await);
    request["hintWineBins"] = json!(engine.wine_bin_hints());
    let reply = engine.decide_launch(request).await.map_err(thrown)?;
    let chosen = match decision_from(&reply).map_err(thrown)? {
        Decision::Unavailable { detail, .. } => {
            return Err(format!("engine unavailable: {detail}"))
        }
        Decision::Use(chosen) => chosen,
    };
    if let (true, Some(pin_id)) = (chosen.needs_download, &chosen.pin_id) {
        download_pin(ctx, run, pin_id).await?;
    }
    let crossover = chosen.selection.engine().is_none();
    let global = ctx.settings.global_settings();
    let mut prepare = json!({
        "key": app_id,
        "bottleName": bottle,
        "next": chosen.selection_value,
        "crossoverHealthy": chosen.preflight["kind"] == "healthy",
        "monitorPhase": engine.monitor_phase(app_id).await,
        "ownBottle": { "name": bottle },
        "fallbackSettings": global,
        "registerSelection": true,
    });
    if crossover {
        // The settings a DXVK restore rewrites the bottle with; unanswerable, the prepare goes without them.
        if let Ok(settings) = ctx.bottle_settings.read(app_id).await {
            prepare["crossoverSettings"] = settings;
        }
    }
    let prepared = prepare_bottle(engine, &prepare, &chosen.selection, app_id, bottle)
        .await
        .map_err(thrown)?;
    if let Prepared::Refused { reason, detail } = prepared {
        if reason != "dxvk-failed" {
            return Err(format!("{reason}: {detail}"));
        }
        // No redists on CrossOver over DXVK-macOS DLLs (CR-03); a built-in engine goes on.
        if crossover {
            return Err(format!("dxvk restore failed: {detail}"));
        }
    }
    match chosen.selection.engine() {
        Some(built_in) => Ok(built_in_settings(ctx, bottle, built_in)),
        None => crossover_settings(ctx, app_id).await,
    }
}

/// The settings of a title on a built-in engine, over the global ones.
fn built_in_settings(ctx: &OrchestrateCtx, bottle: &str, engine: &NonCrossoverEngine) -> Value {
    let global = ctx.settings.global_settings();
    ctx.settings.fallback_settings(bottle, engine, &global)
}

/// The composed settings of a title's CrossOver bridge bottle.
async fn crossover_settings(ctx: &OrchestrateCtx, app_id: &str) -> Result<Value, String> {
    ctx.bottle_settings
        .read(app_id)
        .await
        .map_err(|_| "bridge bottle settings unavailable".to_string())
}

/// The built-in engine's download when the launch decision needs it.
async fn download_pin(ctx: &OrchestrateCtx, run: &Run, pin_id: &str) -> Result<(), String> {
    let failed = || "engine download failed".to_string();
    // A cancelled run starts no download; it answers abort at its next check.
    if cancelled(ctx, run) {
        return Err(failed());
    }
    match ensure_engine(ctx, run, pin_id).await {
        EngineDownload::Ready(_) => return Ok(()),
        // A rejected call never reached the download, so nothing closed its status.
        EngineDownload::Failed {
            close_status: true, ..
        } => ctx.events.done(run.app_id()),
        EngineDownload::Failed { .. } | EngineDownload::Aborted => {}
    }
    Err(failed())
}

/// The pinned engine `pin_id`, downloaded when it is missing, its cancel id registered for as long as that lasts.
pub(super) async fn ensure_engine(ctx: &OrchestrateCtx, run: &Run, pin_id: &str) -> EngineDownload {
    let cancel_id = next_cancel_id();
    let _download = {
        let (fan_out, cancel_id) = (ctx.fan_out.clone(), cancel_id.clone());
        run.on_cancel(move || fan_out.cancel_engine_download(&cancel_id))
    };
    let mut ensure = ctx.creation.ensure(pin_id, run.app_id(), &cancel_id);
    loop {
        match tokio::time::timeout(REISSUE_ENGINE_CANCEL_EVERY, &mut ensure).await {
            Ok(answer) => return answer,
            // The download registers its cancel id some time after the run's fan-out did, and a cancel that finds no
            // id remembers nothing, so a cancelled run asks again until the download answers.
            Err(_) if run.token().is_cancelled() => ctx.fan_out.cancel_engine_download(&cancel_id),
            Err(_) => {}
        }
    }
}

/// How often a cancelled run asks the pinned-engine download to stop again, until it answers.
const REISSUE_ENGINE_CANCEL_EVERY: std::time::Duration = std::time::Duration::from_millis(200);

/// A cancel id no other download or provision of this process has: 1 to 64 of `[A-Za-z0-9_-]`, which is all the
/// engine takes.
pub(super) fn next_cancel_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("bridge-run-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;

    use super::*;
    use crate::orchestrate::cancel::{self, begin};
    use crate::orchestrate::ports::EngineCreation;
    use crate::orchestrate::test_fakes::{ctx, Fake};

    fn args() -> RunArgs {
        RunArgs {
            install_args: Map::new(),
            force_windows_via_bottle: false,
        }
    }

    /// A lease, an engine decision that is refused (so the redists are skipped), the op and its finish. Each test
    /// takes an appId of its own: the cancel registry and the flights are the process's.
    fn script(app_id: &str) -> Vec<Value> {
        vec![
            json!({ "channel": "lease_acquire", "args": [{ "reason": "user-install", "appName": app_id }],
                    "reply": { "ok": true } }),
            json!({ "channel": "steambridge_session_phase", "args": [{ "appId": app_id }],
                    "reply": { "phase": null } }),
            json!({ "channel": "engine_decide_launch", "args": [], "reject": "engine:not-ready" }),
            json!({ "channel": "steambridge_install", "args": [], "reply": {} }),
            json!({ "channel": "steambridge_install_finish", "args": [{ "appId": app_id }],
                    "reply": { "sent": true } }),
            json!({ "channel": "lease_release", "args": [] }),
        ]
    }

    /// Runs on a task of its own, which also holds the run to a `Send` future; `None` when it panicked.
    async fn run(fake: &Arc<Fake>, app_id: &'static str, shutdown: Shutdown) -> Option<Value> {
        let ctx = Arc::new(ctx(fake, Catalog::default(), shutdown));
        tokio::spawn(async move { run_install(&ctx, &begin(app_id), args()).await })
            .await
            .ok()
    }

    #[tokio::test]
    async fn a_non_numeric_app_id_is_refused_before_any_port_is_called() {
        for app_id in ["../730", "730a", ""] {
            let fake = Fake::new(vec![json!({ "channel": "steamlib_bridge_failed",
                        "args": [{ "appId": app_id, "op": "mark" }] })]);
            let answer = run(&fake, app_id, Shutdown::new()).await.expect("answers");
            assert_eq!(answer["error"], format!("Invalid appId: \"{app_id}\""));
            assert_eq!(*fake.calls.lock().unwrap(), ["steamlib_bridge_failed"]);
            assert_eq!(*fake.dones.lock().unwrap(), 0);
        }
    }

    #[tokio::test]
    async fn a_run_under_shutdown_answers_abort_with_one_done_and_no_op() {
        let fake = Fake::new(script("731"));
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        let answer = run(&fake, "731", shutdown).await.expect("answers");
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert_eq!(
            *fake.calls.lock().unwrap(),
            ["lease_acquire", "lease_release"]
        );
    }

    #[tokio::test]
    async fn a_cancel_before_the_first_op_is_not_lost() {
        let fake = Fake::new(script("734"));
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        let held = begin("734");
        assert!(cancel::cancel_app("734"));
        let answer = run_install(&ctx, &held, args()).await;
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert_eq!(
            *fake.calls.lock().unwrap(),
            ["lease_acquire", "lease_release"]
        );
        drop(held);
        assert!(!cancel::apps_in_flight().contains(&"734".to_string()));
    }

    #[tokio::test]
    async fn a_cancel_during_the_engine_download_reaches_it_by_its_id() {
        let mut script = script("735");
        script[2] = json!({ "channel": "engine_decide_launch", "args": [{
                "key": "735", "bottleName": "GameLibSteamBridge-735",
                "monitorPhase": null, "hintWineBins": [] }],
            "reply": { "kind": "use", "needsDownload": true, "pin": { "id": "pin" }, "override": "automatic",
                "logLines": [], "preflight": null, "selection": { "kind": "pinned", "pinId": "pin",
                "reason": "cx-missing", "wineBin": "/w", "wineserverBin": "/s", "label": "Wine",
                "version": "1", "dxvk": null } } });
        script[3] = json!({ "channel": "engine_fallback_ensure", "args": [{ "pinId": "pin",
                "appName": "735", "runner": "steam", "cancelId": "<id-1>" }],
            "reply": { "ok": false, "aborted": true } });
        script[4] = json!({ "channel": "engine_cancel", "args": [{ "cancelId": "<id-1>" }],
            "reply": true });
        let fake = Fake::new(script);
        fake.during("engine_fallback_ensure", || {
            cancel::cancel_app("735");
        });
        let answer = run(&fake, "735", Shutdown::new()).await.expect("answers");
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        let calls = fake.calls.lock().unwrap().clone();
        assert!(calls.contains(&"engine_cancel".to_string()));
        assert!(!calls.contains(&"steambridge_install".to_string()));
    }

    /// A pinned download that registers its cancel id only after a while, as the engine's does once `spawned` has
    /// started its task, and that stops only for a cancel that finds it registered.
    #[derive(Default)]
    struct LateState {
        registered: std::sync::atomic::AtomicBool,
        stop: tokio::sync::Notify,
        cancels: std::sync::atomic::AtomicUsize,
    }

    struct Late(Arc<LateState>);

    impl EngineCreation for Late {
        fn decide_creation(
            &self,
            _app_id: &str,
        ) -> gamelib_core::process::BoxFuture<Result<Value, String>> {
            Box::pin(async { Err("unused".to_string()) })
        }

        fn current_pin_id(&self) -> String {
            "pin".to_string()
        }

        fn ensure(
            &self,
            _pin_id: &str,
            _app_id: &str,
            _cancel_id: &str,
        ) -> gamelib_core::process::BoxFuture<EngineDownload> {
            let state = Arc::clone(&self.0);
            Box::pin(async move {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                state.registered.store(true, Ordering::SeqCst);
                state.stop.notified().await;
                EngineDownload::Aborted
            })
        }
    }

    impl super::super::ports::FanOut for Late {
        fn cancel_depot_run(&self, _app_id: &str) {}
        fn cancel_tracked_ops(&self, _app_id: &str) {}
        fn cancel_provision(&self, _cancel_id: &str) {}
        fn cancel_engine_download(&self, _cancel_id: &str) {
            self.0.cancels.fetch_add(1, Ordering::SeqCst);
            if self.0.registered.load(Ordering::SeqCst) {
                self.0.stop.notify_one();
            }
        }
    }

    #[tokio::test]
    async fn a_cancel_that_beat_the_engine_downloads_registration_is_issued_again() {
        let fake = Fake::new(Vec::new());
        let state = Arc::new(LateState::default());
        let mut ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        ctx.creation = Arc::new(Late(Arc::clone(&state)));
        ctx.fan_out = Arc::new(Late(Arc::clone(&state)));
        let run = begin("7361");
        assert!(cancel::cancel_app("7361"));
        // The first fan-out finds nothing registered: it must be issued again until the download answers.
        let answered = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            ensure_engine(&ctx, &run, "pin"),
        )
        .await;
        assert!(matches!(answered, Ok(EngineDownload::Aborted)));
        assert!(state.cancels.load(Ordering::SeqCst) >= 2);
    }

    #[test]
    fn a_cancel_id_is_one_the_engine_takes_and_no_two_are_alike() {
        let (first, second) = (next_cancel_id(), next_cancel_id());
        assert_ne!(first, second);
        assert!(gamelib_engine::ctx::Cancels::is_valid_id(&first), "{first}");
    }

    /// A title with no bottle whose CrossOver creation answers `answer`.
    fn missing_bottle(app_id: &str, answer: Value) -> Arc<Fake> {
        let script = script(app_id);
        let fake = Fake::new(vec![
            script[0].clone(),
            json!({ "channel": "engine_decide_creation", "args": [{ "key": app_id }],
                    "reply": { "decision": { "kind": "crossover", "createTimeoutMs": 1 } } }),
            json!({ "channel": "steambridge_bottle_provision", "args": [{
                    "bottleName": format!("GameLibSteamBridge-{app_id}"), "createTimeoutMs": 1,
                    "hintWineBins": [], "cancelId": "<id-1>" }], "reply": answer }),
            json!({ "channel": "steambridge_bottle_provision_cancel", "args": [{ "cancelId": "<id-1>" }],
                    "reply": { "cancelled": true } }),
            script[5].clone(),
        ]);
        fake.bottle_missing.store(true, Ordering::SeqCst);
        fake
    }

    /// The script of a run whose bottle is made here by CrossOver, up to its settings read, ending with the discard.
    fn made_here(app_id: &str) -> Arc<Fake> {
        let script = script(app_id);
        let fake = Fake::new(vec![
            script[0].clone(),
            json!({ "channel": "engine_decide_creation", "args": [{ "key": app_id }],
                    "reply": { "decision": { "kind": "crossover", "createTimeoutMs": 1 } } }),
            json!({ "channel": "steambridge_bottle_provision", "args": [{
                    "bottleName": format!("GameLibSteamBridge-{app_id}"), "createTimeoutMs": 1,
                    "hintWineBins": [], "cancelId": "<id-1>" }],
                "reply": { "status": "done", "createdHere": true } }),
            json!({ "channel": "steambridge_bridge_bottle_settings", "args": [{ "appId": app_id }],
                "reply": { "settings": {} } }),
            json!({ "channel": "steambridge_bottle_discard", "args": [{
                    "bottleName": format!("GameLibSteamBridge-{app_id}") }],
                "reply": { "removed": true } }),
            script[5].clone(),
        ]);
        fake.bottle_missing.store(true, Ordering::SeqCst);
        fake
    }

    #[tokio::test]
    async fn a_cancel_after_provisioning_discards_the_bottle_this_run_made() {
        let fake = made_here("7371");
        // The cancel lands in the engine settings step, after the bottle was made and past the first check.
        fake.during("steambridge_bridge_bottle_settings", || {
            cancel::cancel_app("7371");
        });
        let answer = run(&fake, "7371", Shutdown::new()).await.expect("answers");
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        let calls = fake.calls.lock().unwrap().clone();
        assert!(
            calls.contains(&"steambridge_bottle_discard".to_string()),
            "{calls:?}"
        );
        assert!(!calls.contains(&"steambridge_install".to_string()));
        assert!(
            fake.problems.lock().unwrap().is_empty() && fake.remaining().is_empty(),
            "{:?}",
            fake.problems.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn a_run_cancelled_while_it_waits_for_a_cancelled_flight_discards_the_bottle_it_made() {
        let fake = made_here("7372");
        // A cancelled flight of the title that has not settled: the run waits for it at the install.
        let old = tokio_util::sync::CancellationToken::new();
        old.cancel();
        let (settle, settled) = tokio::sync::oneshot::channel::<()>();
        let leader = tokio::spawn(async move {
            joined("7372", &old, || async {
                let _ = settled.await;
                json!("old")
            })
            .await;
        });
        tokio::task::yield_now().await;
        let canceller = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            cancel::cancel_app("7372");
            let _ = settle.send(());
        });
        let answer = run(&fake, "7372", Shutdown::new()).await.expect("answers");
        canceller.await.expect("canceller");
        leader.await.expect("leader");
        assert_eq!(answer, abort());
        let calls = fake.calls.lock().unwrap().clone();
        assert!(
            calls.contains(&"steambridge_bottle_discard".to_string()),
            "{calls:?}"
        );
        assert!(!calls.contains(&"steambridge_install".to_string()));
    }

    #[tokio::test]
    async fn a_cancel_wins_over_a_failed_creation_and_marks_nothing() {
        let fake = missing_bottle("736", json!({ "status": "error", "error": "disk full" }));
        fake.during("steambridge_bottle_provision", || {
            cancel::cancel_app("736");
        });
        let answer = run(&fake, "736", Shutdown::new()).await.expect("answers");
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert!(
            fake.problems.lock().unwrap().is_empty() && fake.remaining().is_empty(),
            "{:?}",
            fake.problems.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn a_provision_cancel_id_is_unregistered_once_the_creation_ended() {
        let fake = missing_bottle("737", json!({ "status": "error", "error": "disk full" }));
        // The cancel lands on the lease release, after the creation: nothing is left to fan out to.
        fake.during("lease_release", || {
            cancel::cancel_app("737");
        });
        let answer = run(&fake, "737", Shutdown::new()).await.expect("answers");
        assert_eq!(answer["deferredToSetup"], true);
        assert!(!fake
            .calls
            .lock()
            .unwrap()
            .contains(&"steambridge_bottle_provision_cancel".to_string()));
    }

    #[tokio::test]
    async fn an_op_that_answers_the_panic_word_still_gets_a_done_from_the_driver() {
        let mut steps = script("735");
        steps[3] = json!({ "channel": "steambridge_install", "args": [],
                           "reject": "steambridge_install:panic" });
        let fake = Fake::new(steps);
        let answer = run(&fake, "735", Shutdown::new()).await.expect("answers");
        assert_ne!(answer["status"], "done");
        // The guard may not have run, so the driver sends the one it cannot know was sent.
        assert_eq!(*fake.dones.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn an_op_refused_as_busy_sends_no_done_and_still_calls_the_finish() {
        let mut steps = script("738");
        steps[3] = json!({ "channel": "steambridge_install", "args": [],
                           "reject": "steambridge_install:busy" });
        steps[4]["reply"] = json!({ "sent": false });
        let fake = Fake::new(steps);
        let answer = run(&fake, "738", Shutdown::new()).await.expect("answers");
        assert_eq!(answer, busy_refusal());
        assert_eq!(answer["busy"], true);
        assert_eq!(*fake.dones.lock().unwrap(), 0, "the other op owns the tile");
        let calls = fake.calls.lock().unwrap().clone();
        assert_eq!(
            calls[calls.len() - 2..],
            ["steambridge_install_finish", "lease_release"]
        );
    }

    #[tokio::test]
    async fn a_port_that_panics_before_the_op_still_sends_one_done_and_gives_the_lease_back() {
        let fake = Fake::new(script("732"));
        *fake.panic_on.lock().unwrap() = Some("steambridge_session_phase");
        assert_eq!(run(&fake, "732", Shutdown::new()).await, None);
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert_eq!(
            fake.calls.lock().unwrap().last().map(String::as_str),
            Some("lease_release")
        );
    }

    #[tokio::test]
    async fn a_panic_after_the_op_still_calls_the_owed_finish_and_gives_the_lease_back() {
        let fake = Fake::new(script("733"));
        fake.during("steambridge_install", || panic!("the op port panics"));
        assert_eq!(run(&fake, "733", Shutdown::new()).await, None);
        // The finish is the one that sends the done, so the driver sends none of its own.
        assert_eq!(*fake.dones.lock().unwrap(), 0);
        let calls = fake.calls.lock().unwrap().clone();
        assert_eq!(
            calls[calls.len() - 3..],
            [
                "steambridge_install",
                "steambridge_install_finish",
                "lease_release"
            ]
        );
    }
}
