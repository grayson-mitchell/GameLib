//! The bridge verify and update drivers (98.3-05): `driveBridgeVerify` and `driveBridgeUpdate` of
//! `bridgeMaintenanceDriver.ts`, in their order, over the orchestrator's ports. The verify op is the crate's own
//! `verify_op_with` behind [`MaintenanceOps::verify`](super::ports::MaintenanceOps::verify), bridge DLLs only as
//! before (D-13).
//!
//! What the driver adds to an op: whether the game runs, the engine settings of the redist pass, the cancel and
//! join rules of the title's [`Run`] and flight, and the DRM tail.

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::cancel::{self, Run};
use super::install::{
    cancel_ops_on_cancel, cancelled, capped, drm_tail, read_prefetch, redist_settings, Prefetch,
};
use super::joined::{joined, Joined};
use super::OrchestrateCtx;
use crate::maintenance::verify::VerifyArgs;
use crate::ops::SHUTTING_DOWN;

/// The name a verify run holds on the shutdown token.
const VERIFY_REGISTRANT: &str = "bridge verify run";

/// What an unreadable verify reply reads as: a fixed word, so no copy is rendered here.
const VERIFY_BAD_REPLY: &str = "steambridge_verify:bad-reply";

/// Whether a launch of the title is live or starting. Only `{ phase: null, launching: false }` says it is not: a
/// rejection and every other shape count as running (96.2 WR-02), so nothing writes under a game that may run.
async fn game_running(ctx: &OrchestrateCtx, app_id: &str) -> bool {
    match ctx.phases.read(app_id).await {
        Ok(reply) => {
            !(reply.get("phase") == Some(&Value::Null)
                && reply.get("launching") == Some(&Value::Bool(false)))
        }
        Err(_) => {
            log::warn!("SteamGame: appId {app_id} the session phase could not be read");
            true
        }
    }
}

/// What an op is told about the redist pass: the engine settings it runs on, or why it is skipped. Exactly one.
struct Redist {
    settings: Option<Value>,
    skipped: Option<String>,
}

impl Redist {
    fn skipped(reason: &str) -> Redist {
        Redist {
            settings: None,
            skipped: Some(capped(reason)),
        }
    }
}

/// The redist pass of an idle title. No usable engine skips the pass; it never fails the op.
async fn redist_args(ctx: &OrchestrateCtx, run: &Run) -> Redist {
    let app_id = run.app_id();
    let Some(bottle) = bridge_bottle_name_for(app_id) else {
        return Redist::skipped("no per-game bridge bottle");
    };
    match redist_settings(ctx, run, &bottle, None).await {
        Ok(settings) => Redist {
            settings: Some(settings),
            skipped: None,
        },
        Err(reason) => {
            // The reason can carry a path, so the line does not (T-28-04).
            log::warn!("SteamGame: appId {app_id} shared redists skipped: no usable engine");
            Redist::skipped(&reason)
        }
    }
}

/// The category word of a rejection, or `unknown`; never a path.
fn rejection_word(word: &str) -> String {
    let fits = (1..=64).contains(&word.len())
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-'));
    if fits { word } else { "unknown" }.to_string()
}

/// How a verify op ended.
enum Verdict {
    Verified { report: String, repaired: bool },
    Cancelled,
    Failed(String),
}

/// The op's reply `{ outcome, .., drmPrefetch }`, `None` when it reads as none of its three shapes.
fn read_outcome(reply: &Value) -> Option<(Verdict, Option<Prefetch>)> {
    let prefetch = read_prefetch(reply.as_object()?.get("drmPrefetch")?)?;
    let verdict = match reply.get("outcome")?.as_str()? {
        "cancelled" => Verdict::Cancelled,
        "error" => Verdict::Failed(reply.get("error")?.as_str()?.to_string()),
        "verified" => Verdict::Verified {
            report: reply.get("report")?.as_str()?.to_string(),
            repaired: reply.get("repaired")?.as_bool()?,
        },
        _ => return None,
    };
    Some((verdict, prefetch))
}

fn read_verify(reply: Result<Value, String>) -> (Verdict, Option<Prefetch>) {
    match reply {
        Ok(reply) => read_outcome(&reply).unwrap_or_else(|| {
            log::warn!("steambridge_verify: the reply is not a verify outcome");
            (Verdict::Failed(VERIFY_BAD_REPLY.to_string()), None)
        }),
        // The app quitting is a stop, not a failed verify.
        Err(word) if word == SHUTTING_DOWN => (Verdict::Cancelled, None),
        Err(word) => (Verdict::Failed(rejection_word(&word)), None),
    }
}

/// A verify the user (or the quit) stopped.
fn stopped() -> Value {
    json!({ "stdout": "", "stderr": "", "abort": true })
}

/// The op's answer: the DRM tail whatever the outcome, then the answer of [`run_verify`].
async fn settle_verify(
    ctx: &OrchestrateCtx,
    app_id: &str,
    reply: Result<Value, String>,
) -> Result<Value, String> {
    let (verdict, prefetch) = read_verify(reply);
    drm_tail(ctx, app_id, prefetch).await;
    match verdict {
        Verdict::Verified { report, repaired } => {
            log::info!(
                "SteamGame: the bridge verify of appId {app_id} finished ({})",
                if repaired { "repaired" } else { "clean" }
            );
            Ok(json!({ "stdout": report, "stderr": "", "repaired": repaired }))
        }
        Verdict::Cancelled => {
            log::info!("SteamGame: the bridge verify of appId {app_id} was cancelled");
            Ok(stopped())
        }
        Verdict::Failed(error) => {
            log::warn!("SteamGame: the bridge verify of appId {app_id} failed");
            Err(error)
        }
    }
}

/// Another run holds the title: it keeps its hold, and the op answers the busy refusal with no work.
async fn verify_busy(ctx: &OrchestrateCtx, app_id: &str, running: bool) -> Result<Value, String> {
    let redist = Redist::skipped("install in flight");
    let args = VerifyArgs {
        app_id: app_id.to_string(),
        running,
        busy: true,
        bottle_settings: redist.settings,
        redist_skipped: redist.skipped,
    };
    let reply = ctx.maintenance.verify(args, CancellationToken::new()).await;
    settle_verify(ctx, app_id, reply).await
}

/// The leading verify. A running game is the op's to refuse: no engine decision and no cancel wiring for it.
async fn verify_flight(ctx: &OrchestrateCtx, run: &Run, running: bool) -> Result<Value, String> {
    let app_id = run.app_id();
    let _cancel = (!running).then(|| cancel_ops_on_cancel(ctx, run));
    let redist = if running {
        Redist::skipped("game running")
    } else {
        let redist = redist_args(ctx, run).await;
        // A cancel that landed while the settings were read stops here, before the op.
        if cancelled(ctx, run) {
            return Ok(stopped());
        }
        redist
    };
    let args = VerifyArgs {
        app_id: app_id.to_string(),
        running,
        busy: false,
        bottle_settings: redist.settings,
        redist_skipped: redist.skipped,
    };
    let reply = ctx.maintenance.verify(args, run.token().clone()).await;
    settle_verify(ctx, app_id, reply).await
}

/// What an install or update that joined a verify is answered: the `InstallResult` of the verify's answer.
fn for_followers(verified: &Result<Value, String>) -> Value {
    match verified {
        Ok(answer) if answer["abort"] == true => json!({ "status": "abort" }),
        Ok(_) => json!({ "status": "done" }),
        Err(error) => json!({ "status": "error", "error": error }),
    }
}

/// Verifies one bridge game. `Ok` is the TypeScript's `ExecResult` (`{ stdout, stderr, repaired }`, or
/// `{ stdout, stderr, abort: true }` for a stop); `Err` is the text it threw, which the repair channel shows as
/// the repair failure. The driver sends no frame: the caller sends `repairing` and `done`.
///
/// A run tearing down settles first. A title with a live run of any kind is answered busy, never run twice;
/// otherwise the verify holds the title's [`Run`] and leads its flight, so an install or an update of the same
/// app follows it instead of racing on the same tree.
pub async fn run_verify(ctx: &OrchestrateCtx, app_id: &str) -> Result<Value, String> {
    let _registrant = ctx.shutdown.register(VERIFY_REGISTRANT);
    cancel::torn_down(app_id).await;
    let running = game_running(ctx, app_id).await;
    let Some(run) = cancel::try_begin(app_id) else {
        return verify_busy(ctx, app_id, running).await;
    };
    let mut answer = None;
    let (slot, held) = (&mut answer, &run);
    let flown = joined(app_id, run.token(), move || async move {
        let verified = verify_flight(ctx, held, running).await;
        let followers = for_followers(&verified);
        *slot = Some(verified);
        followers
    })
    .await;
    match flown {
        Joined::Ran(_) => answer.unwrap_or_else(|| Ok(stopped())),
        Joined::Followed(_) => verify_busy(ctx, app_id, running).await,
        Joined::Cancelled => Ok(stopped()),
    }
}

/// What the download queue hands a bridge update.
pub struct UpdateRunArgs {
    /// The update was not asked for by the user.
    pub unattended: bool,
    /// The complete set of opt-in DLC the user wants enabled, `None` when the update changes none.
    pub opt_in_dlc: Option<Vec<String>>,
}

/// Updates one bridge game.
pub async fn run_update(_ctx: &OrchestrateCtx, _run: &Run, _args: UpdateRunArgs) -> Value {
    Value::Null
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;

    use super::*;
    use crate::orchestrate::test_fakes::{ctx, Fake};

    fn phase(app_id: &str, phase: Value) -> Value {
        json!({ "channel": "steambridge_session_phase", "args": [{ "appId": app_id }],
                "reply": { "phase": phase, "launching": false } })
    }

    /// An idle title whose engine decision is refused (so the redists are skipped), then the op. Each test takes
    /// an appId of its own: the cancel registry and the flights are the process's.
    fn script(app_id: &str) -> Vec<Value> {
        vec![
            phase(app_id, Value::Null),
            phase(app_id, Value::Null),
            json!({ "channel": "engine_decide_launch", "args": [{ "key": app_id,
                        "bottleName": format!("GameLibSteamBridge-{app_id}"), "monitorPhase": null,
                        "hintWineBins": [] }], "reject": "engine:not-ready" }),
            json!({ "channel": "steambridge_verify", "args": [{ "appId": app_id, "running": false,
                        "busy": false, "redistSkipped": "Error: engine:not-ready" }],
                    "reply": { "outcome": "verified", "repaired": false, "report": "intact",
                        "drmPrefetch": null } }),
        ]
    }

    fn listed(app_id: &str) -> bool {
        cancel::apps_in_flight().iter().any(|app| app == app_id)
    }

    #[tokio::test]
    async fn a_verify_is_listed_in_flight_for_exactly_as_long_as_it_runs() {
        let fake = Fake::new(script("7401"));
        fake.during("steambridge_verify", || {
            assert!(listed("7401"), "listed while the op runs");
        });
        let ctx = Arc::new(ctx(&fake, Catalog::default(), Shutdown::new()));
        // A task of its own also holds the run to a `Send` future.
        let answer = tokio::spawn(async move { run_verify(&ctx, "7401").await })
            .await
            .expect("no panic");
        assert_eq!(
            answer,
            Ok(json!({ "stdout": "intact", "stderr": "", "repaired": false }))
        );
        assert!(!listed("7401"));
        assert!(fake.remaining().is_empty() && fake.problems.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_verify_under_shutdown_answers_abort_and_calls_no_op() {
        let mut script = script("7402");
        script.pop();
        let fake = Fake::new(script);
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        let ctx = ctx(&fake, Catalog::default(), shutdown);
        assert_eq!(run_verify(&ctx, "7402").await, Ok(stopped()));
        assert!(!fake
            .calls
            .lock()
            .unwrap()
            .contains(&"steambridge_verify".to_string()));
    }

    #[test]
    fn a_rejection_is_read_as_its_word_and_anything_else_as_unknown() {
        assert_eq!(
            rejection_word("steambridge:not-ready"),
            "steambridge:not-ready"
        );
        assert_eq!(rejection_word("no such file /Users/x"), "unknown");
        assert_eq!(rejection_word(""), "unknown");
    }
}
