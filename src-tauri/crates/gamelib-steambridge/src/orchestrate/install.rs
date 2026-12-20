//! The bridge install driver (98.3-02): `installBridgeGame` of `bridgeInstallDriver.ts`, in its order, over the
//! orchestrator's ports. It takes the per-game name guard, the lease, the engine settings of the install-time
//! redists (`resolveInstallEngineSettings`), the removal facts, the install op, the DRM prefetch tail and the owed
//! finish.
//!
//! The per-game bottle is taken to be in place; provisioning a missing one is 98.3-04's.
//!
//! **Done and toast.** The one install toast is `steambridge_install_finish`'s, so the driver sends none. The
//! terminal `done` comes from Rust wherever an op ran (finish, or the op's own guard); the driver sends one only
//! where Rust provably sent none: a cancel before the op, an op that did not answer, a panic before the op. A lease
//! refusal and a refused appId started no work and send none, and an op that panicked already sent its own.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::errors::{classify_copy, GENERIC};
use gamelib_steaminstall::install::{result_for_refusal, USER_INSTALL};

use super::ports::{LeaseAnswer, RemovalRead};
use super::OrchestrateCtx;
use crate::head::engine::{decision_from, prepare_bottle, Decision, Prepared};
use crate::head::ports::EnsureOutcome;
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

fn abort() -> Value {
    json!({ "status": "abort" })
}

/// The generic install failure, with a retry: what an op that did not answer, or answered nothing readable, reads.
fn generic(ctx: &OrchestrateCtx) -> Value {
    let classified = classify_copy(GENERIC, &ctx.catalog);
    json!({ "status": "error", "error": classified.message, "errorAction": classified.action })
}

/// What the run still owes when it ends, however it ends.
#[derive(Clone, Copy, PartialEq)]
enum Owed {
    /// No op was reached: the `done` is this run's.
    Done,
    /// The install op was called: its finish is owed.
    Finish,
    Nothing,
}

/// The run's drop guard: a return, a panic and a dropped future all send what is owed and give the lease back.
struct Terminal<'a> {
    ctx: &'a OrchestrateCtx,
    app_id: &'a str,
    lease: Option<u32>,
    owed: Owed,
}

impl Terminal<'_> {
    /// The run ends here with its own `done`.
    fn done(&mut self) {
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

/// Runs one bridge install and answers its `InstallResult`. A panic in a port goes on to the caller, after the
/// guard has sent what was owed.
pub async fn run_install(
    ctx: &OrchestrateCtx,
    app_id: &str,
    args: RunArgs,
    token: CancellationToken,
) -> Value {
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
    let result = run_held(&mut terminal, &bottle, args.install_args, &token).await;
    terminal.release().await;
    if args.force_windows_via_bottle
        && result["status"] == "done"
        && result["deferredToSetup"] != true
    {
        ctx.verdicts.mark_forced_windows(app_id).await;
    }
    result
}

/// The run under its lease.
async fn run_held(
    terminal: &mut Terminal<'_>,
    bottle: &str,
    install_args: Map<String, Value>,
    token: &CancellationToken,
) -> Value {
    let (ctx, app_id) = (terminal.ctx, terminal.app_id);
    let cancelled = || token.is_cancelled() || ctx.shutdown.token().is_cancelled();
    if cancelled() {
        terminal.done();
        return abort();
    }
    let (bottle_settings, redist_skipped) = match redist_settings(ctx, app_id, bottle).await {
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
    if cancelled() {
        terminal.done();
        return abort();
    }
    terminal.owed = Owed::Finish;
    let op = InstallArgs {
        app_id: app_id.to_string(),
        install_args,
        bottle_settings,
        redist_skipped,
        removal,
    };
    let (result, prefetch) = match ctx.ops.install(op, token.clone()).await {
        Ok(reply) => read_reply(&reply).unwrap_or_else(|| (generic(ctx), None)),
        Err(word) => {
            log::warn!("SteamGame: the Rust bridge install did not answer for appId {app_id}");
            // A panic's `done` was sent by the op's own guard.
            if word != "steambridge_install:panic" {
                ctx.events.done(app_id);
            }
            let result = if word == "steambridge:shutting-down" {
                abort()
            } else {
                generic(ctx)
            };
            (result, None)
        }
    };
    if let Some(prefetch) = prefetch {
        // Best effort: the install already answered, and a failed fetch of Valve's components changes nothing.
        let fetched = ctx
            .ops
            .drm_prefetch(app_id, &prefetch.drm_wrapper, &prefetch.ceg_markers)
            .await;
        match fetched {
            Ok(reply) if reply["status"] != "error" => {}
            _ => log::warn!("SteamGame: appId {app_id} valve-component prefetch failed"),
        }
    }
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

/// The DRM prefetch an install reply asks for.
struct Prefetch {
    drm_wrapper: String,
    ceg_markers: Vec<String>,
}

/// The op's reply `{ result, drmPrefetch }`, `None` when it reads as neither. A prefetch comes only with `done`.
fn read_reply(reply: &Value) -> Option<(Value, Option<Prefetch>)> {
    let prefetch = reply.as_object()?.get("drmPrefetch")?;
    let result = reply.get("result")?;
    let status = result.get("status")?.as_str()?;
    if !matches!(status, "done" | "error" | "abort") {
        return None;
    }
    if prefetch.is_null() {
        return Some((result.clone(), None));
    }
    let drm_wrapper = prefetch.get("drmWrapper")?.as_str()?;
    if status != "done" || drm_wrapper != "steamstub" {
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
    Some((result.clone(), Some(prefetch)))
}

/// The skip reason at the op's bound, in UTF-16 code units.
fn capped(reason: &str) -> String {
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

/// The engine settings the install-time redists run with: the same decision and preparation as a launch. `Err` is the
/// reason they are skipped; the install goes on either way.
///
/// The launch head's `engine_state_facts` is not asked: the TypeScript path recorded no engine state at install.
async fn redist_settings(
    ctx: &OrchestrateCtx,
    app_id: &str,
    bottle: &str,
) -> Result<Value, String> {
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
        download_pin(ctx, app_id, pin_id).await?;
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
        Some(built_in) => Ok(ctx.settings.fallback_settings(bottle, built_in, &global)),
        None => ctx
            .bottle_settings
            .read(app_id)
            .await
            .map_err(|_| "bridge bottle settings unavailable".to_string()),
    }
}

/// The built-in engine's download when the decision needs it.
async fn download_pin(ctx: &OrchestrateCtx, app_id: &str, pin_id: &str) -> Result<(), String> {
    let cancel_id = next_cancel_id(app_id);
    match ctx.downloads.ensure(pin_id, app_id, &cancel_id).await {
        EnsureOutcome::Ready => return Ok(()),
        // A rejected call never reached the download, so nothing closed its status.
        EnsureOutcome::Failed {
            close_status: true, ..
        } => ctx.events.done(app_id),
        EnsureOutcome::Failed { .. } | EnsureOutcome::Aborted => {}
    }
    Err("engine download failed".to_string())
}

/// A cancel id no other download of this process has.
fn next_cancel_id(app_id: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "bridge-install:{app_id}:{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;

    use super::*;
    use crate::orchestrate::test_fakes::{ctx, Fake};

    fn args() -> RunArgs {
        RunArgs {
            install_args: Map::new(),
            force_windows_via_bottle: false,
        }
    }

    /// A lease, an engine decision that is refused (so the redists are skipped), the op and its finish.
    fn script() -> Vec<Value> {
        vec![
            json!({ "channel": "lease_acquire", "args": [{ "reason": "user-install", "appName": "730" }],
                    "reply": { "ok": true } }),
            json!({ "channel": "steambridge_session_phase", "args": [{ "appId": "730" }],
                    "reply": { "phase": null } }),
            json!({ "channel": "engine_decide_launch", "args": [], "reject": "engine:not-ready" }),
            json!({ "channel": "steambridge_install", "args": [], "reply": {} }),
            json!({ "channel": "steambridge_install_finish", "args": [{ "appId": "730" }],
                    "reply": { "sent": true } }),
            json!({ "channel": "lease_release", "args": [] }),
        ]
    }

    /// Runs on a task of its own, which also holds the run to a `Send` future; `None` when it panicked.
    async fn run(fake: &Arc<Fake>, app_id: &'static str, shutdown: Shutdown) -> Option<Value> {
        let ctx = Arc::new(ctx(fake, Catalog::default(), shutdown));
        tokio::spawn(
            async move { run_install(&ctx, app_id, args(), CancellationToken::new()).await },
        )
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
        let fake = Fake::new(script());
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        let answer = run(&fake, "730", shutdown).await.expect("answers");
        assert_eq!(answer, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert_eq!(
            *fake.calls.lock().unwrap(),
            ["lease_acquire", "lease_release"]
        );
    }

    #[tokio::test]
    async fn a_port_that_panics_before_the_op_still_sends_one_done_and_gives_the_lease_back() {
        let fake = Fake::new(script());
        *fake.panic_on.lock().unwrap() = Some("steambridge_session_phase");
        assert_eq!(run(&fake, "730", Shutdown::new()).await, None);
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert_eq!(
            fake.calls.lock().unwrap().last().map(String::as_str),
            Some("lease_release")
        );
    }

    #[tokio::test]
    async fn a_panic_after_the_op_still_calls_the_owed_finish_and_gives_the_lease_back() {
        let fake = Fake::new(script());
        *fake.on_install.lock().unwrap() = Some(Arc::new(|| panic!("the op port panics")));
        assert_eq!(run(&fake, "730", Shutdown::new()).await, None);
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
