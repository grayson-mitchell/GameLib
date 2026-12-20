//! The creation of a missing bridge bottle (98.3-04): `provisionBridgeBottleForInstall` of `bridgeInstallDriver.ts`,
//! run under the install's lease. The creation engine is decided, the pinned engine is downloaded when it is the one,
//! and `bottle::provision` creates the bottle under a cancel id the run can fan a cancel out to.
//!
//! The statuses are the TypeScript's: `engine-download` with `creating-bottle` before each creation, and `installing`
//! once the bottle is there.

use serde_json::{json, Value};

use gamelib_engine::engines::NonCrossoverEngine;

use super::cancel::Run;
use super::install::{abort, cancelled, ensure_engine, next_cancel_id};
use super::ports::EngineDownload;
use super::OrchestrateCtx;
use crate::bottle::provision::{Fallback, ProvisionAnswer, ProvisionRequest};

/// The engine that owns a bottle this run provisioned.
pub(super) enum InstallEngine {
    CrossOver,
    BuiltIn(NonCrossoverEngine),
}

/// How the provisioning ended.
pub(super) enum Provisioned {
    /// The bottle is there.
    Ready { engine: InstallEngine },
    /// The run ends here.
    Stop(Stop),
}

/// A run that ends in provisioning: it answers `answer`, and sends the terminal `done` when `done` says it is still
/// the run's to send.
pub(super) struct Stop {
    pub(super) answer: Value,
    pub(super) done: bool,
}

/// What the creation decision picked.
enum Creation {
    CrossOver { create_timeout_ms: Option<u64> },
    Pinned { pin_id: String },
}

fn creation_from(reply: &Value) -> Result<Creation, String> {
    let decision = &reply["decision"];
    match decision["kind"].as_str() {
        Some("crossover") => Ok(Creation::CrossOver {
            create_timeout_ms: decision["createTimeoutMs"].as_u64(),
        }),
        Some("pinned") => match decision["pin"]["id"].as_str() {
            Some(pin_id) => Ok(Creation::Pinned {
                pin_id: pin_id.to_string(),
            }),
            None => Err("engine_decide_creation:bad-reply".to_string()),
        },
        _ => Err("engine_decide_creation:bad-reply".to_string()),
    }
}

fn stop_abort() -> Stop {
    Stop {
        answer: abort(),
        done: true,
    }
}

/// Creates the title's missing bottle.
pub(super) async fn provision_for_install(
    ctx: &OrchestrateCtx,
    run: &Run,
    bottle: &str,
) -> Provisioned {
    let app_id = run.app_id();
    log::info!("SteamGame: bridge bottle not yet provisioned for appId {app_id}, provisioning it");
    let decided = ctx.creation.decide_creation(app_id).await;
    if cancelled(ctx, run) {
        return Provisioned::Stop(stop_abort());
    }
    let creation = match decided.and_then(|reply| creation_from(&reply)) {
        Ok(creation) => creation,
        // The port's word; the TypeScript threw it.
        Err(word) => {
            return Provisioned::Stop(Stop {
                answer: json!({ "status": "error", "error": word }),
                done: true,
            })
        }
    };
    let (engine, answer) = match creation {
        Creation::Pinned { pin_id } => {
            let built_in = match built_in_engine(ctx, run, &pin_id).await {
                Ok(built_in) => built_in,
                Err(stop) => return Provisioned::Stop(stop),
            };
            let answer = create(ctx, run, bottle, Some((&built_in, pin_id)), None).await;
            (InstallEngine::BuiltIn(built_in), answer)
        }
        Creation::CrossOver { create_timeout_ms } => {
            let answer = create(ctx, run, bottle, None, create_timeout_ms).await;
            (InstallEngine::CrossOver, answer)
        }
    };
    if !answer.is_ok_and(|answer| answer.is_done()) {
        return Provisioned::Stop(stop_abort());
    }
    ctx.events.status(app_id, "installing", None);
    Provisioned::Ready { engine }
}

/// The pinned engine a creation needs, or how the run stops without it.
async fn built_in_engine(
    ctx: &OrchestrateCtx,
    run: &Run,
    pin_id: &str,
) -> Result<NonCrossoverEngine, Stop> {
    if cancelled(ctx, run) {
        return Err(stop_abort());
    }
    match ensure_engine(ctx, run, pin_id).await {
        EngineDownload::Ready(_) if cancelled(ctx, run) => Err(stop_abort()),
        EngineDownload::Ready(engine) => Ok(engine),
        EngineDownload::Aborted => Err(Stop {
            answer: abort(),
            done: false,
        }),
        EngineDownload::Failed {
            reason,
            close_status,
        } => Err(Stop {
            answer: download_failed(ctx, &reason),
            done: close_status,
        }),
    }
}

/// The install error of an engine that could not be downloaded, unescaped: the install's `ERROR` frame escapes it.
fn download_failed(ctx: &OrchestrateCtx, reason: &str) -> Value {
    let mut params = serde_json::Map::new();
    params.insert("reason".to_string(), json!(reason));
    let error = ctx.catalog.t_unescaped(
        "gamelib:steam.engine.downloadFailed",
        "GameLib couldn't download its built-in engine ({{reason}}). Check your connection and try again.",
        &params,
    );
    json!({ "status": "error", "error": error })
}

/// One `bottle::provision`, with CrossOver or with a pinned engine, its cancel id registered for as long as it lasts.
async fn create(
    ctx: &OrchestrateCtx,
    run: &Run,
    bottle: &str,
    fallback: Option<(&NonCrossoverEngine, String)>,
    create_timeout_ms: Option<u64>,
) -> Result<ProvisionAnswer, String> {
    ctx.events
        .status(run.app_id(), "engine-download", Some("creating-bottle"));
    let cancel_id = next_cancel_id();
    let _provision = {
        let (fan_out, cancel_id) = (ctx.fan_out.clone(), cancel_id.clone());
        run.on_cancel(move || fan_out.cancel_provision(&cancel_id))
    };
    let request = ProvisionRequest {
        bottle_name: bottle.to_string(),
        // Only a built-in engine's creation reads the settings (96.1 IN-04).
        fallback_settings: match &fallback {
            Some(_) => ctx.settings.global_settings(),
            None => Value::Null,
        },
        fallback: fallback.map(|(engine, pin_id)| Fallback {
            engine: json!(engine),
            pin_id,
        }),
        create_timeout_ms,
        hint_wine_bins: ctx.engine.wine_bin_hints(),
        cancel_id: Some(cancel_id),
        ..ProvisionRequest::default()
    };
    ctx.bottles.provision(request).await
}
