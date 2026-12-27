//! The bridge verify and update drivers (98.3-05): `driveBridgeVerify` and `driveBridgeUpdate` of
//! `bridgeMaintenanceDriver.ts`, in their order, over the orchestrator's ports. The ops are the crate's own,
//! `verify_op_with` and `update_op_with` behind [`MaintenanceOps`](super::ports::MaintenanceOps) and the
//! update's `finish_op_with` behind [`InstallOps::finish`](super::ports::InstallOps::finish). The verify places
//! the bridge DLLs only, as before (D-13).
//!
//! What the driver adds to an op: whether the game runs, the engine settings of the redist pass, the cancel and
//! join rules of the title's [`Run`] and flight, and the DRM tail.

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::cancel::{self, Run};
use super::install::{
    abort, busy_refusal, cancel_ops_on_cancel, cancelled, capped, drm_tail, generic, read_prefetch,
    read_reply, redist_settings, Owed, Prefetch, Terminal,
};
use super::joined::{joined, Joined};
use super::OrchestrateCtx;
use crate::flight::FlightKind;
use crate::install::FinishArgs;
use crate::maintenance::update::UpdateArgs;
use crate::maintenance::verify::VerifyArgs;
use crate::ops::SHUTTING_DOWN;

/// The name a verify run holds on the shutdown token.
const VERIFY_REGISTRANT: &str = "bridge verify run";

/// The name an update run holds on the shutdown token.
const UPDATE_REGISTRANT: &str = "bridge update run";

/// What a rejection of the update op carries when it panicked: the op's own guard sent the one `done`.
const UPDATE_PANIC: &str = "steambridge_update:panic";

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
    /// `repaired` is `None` when the verify cannot say: it skipped a depot and repaired nothing (95.3 WR-03).
    /// `partial` says that it skipped a depot, whatever it repaired.
    Verified {
        report: String,
        repaired: Option<bool>,
        partial: bool,
    },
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
            repaired: match reply.get("repaired")? {
                Value::Null => None,
                value => Some(value.as_bool()?),
            },
            // Left out by a full check.
            partial: match reply.get("partial") {
                None => false,
                Some(value) => value.as_bool()?,
            },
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
        Verdict::Verified {
            report,
            repaired,
            partial,
        } => {
            log::info!(
                "SteamGame: the bridge verify of appId {app_id} finished ({})",
                match repaired {
                    Some(true) if !partial => "repaired",
                    Some(false) if !partial => "clean",
                    _ => "partly checked",
                }
            );
            let mut answer = json!({ "stdout": report, "stderr": "" });
            // Left out when unknown: the repair channel then says only that it finished.
            if let Some(repaired) = repaired {
                answer["repaired"] = json!(repaired);
            }
            if partial {
                answer["partial"] = json!(true);
            }
            Ok(answer)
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

/// Verifies one bridge game. `Ok` is the TypeScript's `ExecResult` (`{ stdout, stderr, repaired }`, with
/// `partial: true` when a depot was skipped, or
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

/// An update op that did not answer. A refusal before the flow ran sent no `done`, so the driver sends the one;
/// for a panic the op's guard sent it. A busy refusal gets no `done` from here: the other op owns the tile (95.3
/// WR-02). The app quitting ends the update quietly as an abort.
fn update_not_answered(ctx: &OrchestrateCtx, app_id: &str, word: &str) -> Value {
    let word = rejection_word(word);
    log::warn!("SteamGame: the Rust bridge update did not answer for appId {app_id} ({word})");
    // The flight's refusal: another bridge op (an uninstall) holds the title and owns its tile.
    if word == FlightKind::Update.busy() {
        return busy_refusal();
    }
    if word != UPDATE_PANIC {
        ctx.events.done(app_id);
    }
    if word == SHUTTING_DOWN {
        abort()
    } else {
        generic(ctx)
    }
}

/// The leading update: the redist decision, the op, the DRM tail and the owed finish, which a return, a panic and
/// a dropped future all send.
async fn update_flight(
    ctx: &OrchestrateCtx,
    run: &Run,
    running: bool,
    args: UpdateRunArgs,
) -> Value {
    let app_id = run.app_id();
    let mut terminal = Terminal {
        ctx,
        app_id,
        lease: None,
        owed: Owed::Done,
    };
    let _cancel = cancel_ops_on_cancel(ctx, run);
    let redist = if running {
        Redist::skipped("game running")
    } else {
        redist_args(ctx, run).await
    };
    // A cancel that landed while the settings were read stops here, before the op: nothing else sends the `done`.
    if cancelled(ctx, run) {
        terminal.done();
        return abort();
    }
    // An opt-in DLC change is the user's own, never unattended.
    let op = UpdateArgs {
        app_id: app_id.to_string(),
        running,
        unattended: args.opt_in_dlc.is_none() && args.unattended,
        opt_in_dlc: args.opt_in_dlc,
        bottle_settings: redist.settings,
        redist_skipped: redist.skipped,
    };
    terminal.owed = Owed::Finish;
    let (result, prefetch) = match ctx.maintenance.update(op, run.token().clone()).await {
        Ok(reply) => read_reply(&reply).unwrap_or_else(|| {
            log::warn!("steambridge_update: the reply is not an install outcome");
            (generic(ctx), None)
        }),
        Err(word) => (update_not_answered(ctx, app_id, &word), None),
    };
    drm_tail(ctx, app_id, prefetch).await;
    // Idempotent: `sent: false` is the normal answer where nothing was owed (an error, an abort).
    let finished = ctx
        .ops
        .finish(FinishArgs {
            app_id: app_id.to_string(),
        })
        .await;
    terminal.owed = Owed::Nothing;
    let sent = finished.is_ok_and(|reply| reply["sent"] == true);
    if !sent && result["status"] == "done" {
        log::warn!("SteamGame: the owed update finish was not confirmed for appId {app_id}");
    }
    result
}

/// Updates one bridge game and answers its `InstallResult`. `run` is the title's, held from before the call
/// ([`cancel::begin`]), so a cancel reaches the update however early it lands.
///
/// A title with a live flight (an install, an update or a verify) is not updated twice: this run follows it and
/// gets its answer. A cancelled flight settles first. A running game skips the redist pass, and the op refuses it.
pub async fn run_update(ctx: &OrchestrateCtx, run: &Run, args: UpdateRunArgs) -> Value {
    let app_id = run.app_id();
    let _registrant = ctx.shutdown.register(UPDATE_REGISTRANT);
    let running = game_running(ctx, app_id).await;
    let work = move || update_flight(ctx, run, running, args);
    match joined(app_id, run.token(), work).await {
        Joined::Ran(result) => result,
        // The leading run sends the done and calls the finish, or its guard did.
        Joined::Followed(result) => result.unwrap_or_else(|| generic(ctx)),
        Joined::Cancelled => {
            ctx.events.done(app_id);
            abort()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;
    use serde_json::Map;

    use super::*;
    use crate::orchestrate::install::{run_install, RunArgs};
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

    fn update_args() -> UpdateRunArgs {
        UpdateRunArgs {
            unattended: false,
            opt_in_dlc: None,
        }
    }

    /// The phase read, the refused engine decision, the op (which the fake answers with no script check of its
    /// reply) and the finish.
    fn update_script(app_id: &str) -> Vec<Value> {
        let mut script = script(app_id);
        script[3] = json!({ "channel": "steambridge_update", "args": [{ "appId": app_id, "running": false,
                        "unattended": false, "optInDlc": null, "redistSkipped": "Error: engine:not-ready" }],
                    "reply": { "result": { "status": "done" }, "drmPrefetch": null } });
        script.push(
            json!({ "channel": "steambridge_install_finish", "args": [{ "appId": app_id }],
                        "reply": { "sent": true } }),
        );
        script
    }

    /// Yields until `fake` was asked for `channel`.
    async fn called(fake: &Fake, channel: &str) {
        for _ in 0..100 {
            if fake.calls.lock().unwrap().iter().any(|c| c == channel) {
                return;
            }
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn an_update_follows_an_install_of_the_same_app_that_is_in_flight() {
        let app = "7403";
        let finish = json!({ "channel": "steambridge_install_finish", "args": [{ "appId": app }],
                    "reply": { "sent": true } });
        let fake = Fake::new(vec![
            json!({ "channel": "lease_acquire", "args": [{ "reason": "user-install", "appName": app }],
                    "reply": { "ok": true } }),
            phase(app, Value::Null),
            script(app)[2].clone(),
            json!({ "channel": "steambridge_install", "args": [{ "appId": app, "installArgs": {},
                        "removal": { "knownInstalls": null, "selfKey": format!("steam:{app}"),
                            "protectedRoots": [], "protectedNames": [] },
                        "redistSkipped": "Error: engine:not-ready" }],
                    "reply": { "result": { "status": "done" }, "drmPrefetch": null } }),
            phase(app, Value::Null),
            finish,
            json!({ "channel": "lease_release", "args": [] }),
        ]);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        let (installing, updating) = (cancel::begin(app), cancel::begin(app));
        let install = run_install(
            &ctx,
            &installing,
            RunArgs {
                install_args: Map::new(),
                force_windows_via_bottle: false,
            },
        );
        let update = async {
            called(&fake, "steambridge_install").await;
            run_update(&ctx, &updating, update_args()).await
        };
        let (installed, updated) = tokio::join!(install, update);
        assert_eq!(installed, json!({ "status": "done" }));
        assert_eq!(updated, installed, "the follower gets the same answer");
        assert_eq!(*fake.dones.lock().unwrap(), 0, "the finish sends the one");
        assert!(
            fake.remaining().is_empty() && fake.problems.lock().unwrap().is_empty(),
            "{:?}",
            fake.problems.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn a_verify_while_an_update_runs_answers_busy_and_runs_nothing() {
        let app = "7404";
        let mut script = update_script(app);
        // The verify reads the phase while the update still waits for its finish.
        script.push(phase(app, Value::Null));
        script.push(
            json!({ "channel": "steambridge_verify", "args": [{ "appId": app, "running": false,
                        "busy": true, "redistSkipped": "install in flight" }],
                    "reply": { "outcome": "error", "error": "busy", "drmPrefetch": null } }),
        );
        let fake = Fake::new(script);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        let held = cancel::begin(app);
        let verify = async {
            called(&fake, "steambridge_update").await;
            run_verify(&ctx, app).await
        };
        let (updated, verified) = tokio::join!(run_update(&ctx, &held, update_args()), verify);
        assert_eq!(updated, json!({ "status": "done" }));
        assert_eq!(verified, Err("busy".to_string()));
        assert!(
            fake.remaining().is_empty() && fake.problems.lock().unwrap().is_empty(),
            "{:?}",
            fake.problems.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn an_update_cancelled_before_it_starts_sends_one_done_and_calls_no_op() {
        let app = "7405";
        let mut script = update_script(app);
        script[3] =
            json!({ "channel": "steaminstall_cancel", "args": [{ "appId": app }], "reply": {} });
        script.truncate(4);
        // The cancel reaches the depot run as soon as the flight registers its fan-out.
        script.swap(1, 3);
        script.swap(2, 3);
        let fake = Fake::new(script);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        let held = cancel::begin(app);
        assert!(cancel::cancel_app(app));
        assert_eq!(run_update(&ctx, &held, update_args()).await, abort());
        assert_eq!(*fake.dones.lock().unwrap(), 1);
        assert!(!fake
            .calls
            .lock()
            .unwrap()
            .contains(&"steambridge_update".to_string()));
    }

    #[tokio::test]
    async fn an_update_op_that_panics_still_calls_the_finish() {
        let app = "7406";
        let fake = Fake::new(update_script(app));
        fake.during("steambridge_update", || panic!("the op port panics"));
        let ctx = Arc::new(ctx(&fake, Catalog::default(), Shutdown::new()));
        let task =
            tokio::spawn(
                async move { run_update(&ctx, &cancel::begin("7406"), update_args()).await },
            );
        assert!(task.await.is_err());
        assert_eq!(
            fake.calls.lock().unwrap().last().map(String::as_str),
            Some("steambridge_install_finish")
        );
        assert!(!listed(app));
    }

    #[tokio::test]
    async fn an_update_refused_as_busy_sends_no_done_and_says_so() {
        let app = "7408";
        let mut script = update_script(app);
        script[3]
            .as_object_mut()
            .unwrap()
            .remove("reply")
            .expect("the op reply");
        script[3]["reject"] = json!("steambridge_update:busy");
        script[4]["reply"] = json!({ "sent": false });
        let fake = Fake::new(script);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        let held = cancel::begin(app);
        let answer = run_update(&ctx, &held, update_args()).await;
        assert_eq!(answer["status"], "error");
        assert_eq!(answer["busy"], true);
        assert_eq!(*fake.dones.lock().unwrap(), 0, "the other op owns the tile");
        assert!(
            fake.remaining().is_empty() && fake.problems.lock().unwrap().is_empty(),
            "{:?}",
            fake.problems.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn a_verify_that_cannot_say_whether_the_tree_is_clean_leaves_repaired_out() {
        let app = "7409";
        let mut script = script(app);
        script[3]["reply"]["repaired"] = Value::Null;
        let fake = Fake::new(script);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        assert_eq!(
            run_verify(&ctx, app).await,
            Ok(json!({ "stdout": "intact", "stderr": "" }))
        );
    }

    #[tokio::test]
    async fn a_partly_checked_verify_passes_partial_on_beside_what_it_knows() {
        for (app, repaired, expected) in [
            (
                "7410",
                Value::Null,
                json!({ "stdout": "intact", "stderr": "", "partial": true }),
            ),
            (
                "7411",
                json!(true),
                json!({ "stdout": "intact", "stderr": "", "repaired": true, "partial": true }),
            ),
        ] {
            let mut script = script(app);
            script[3]["reply"]["repaired"] = repaired;
            script[3]["reply"]["partial"] = json!(true);
            let fake = Fake::new(script);
            let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
            assert_eq!(run_verify(&ctx, app).await, Ok(expected), "{app}");
        }
    }

    #[tokio::test]
    async fn a_partial_that_is_no_boolean_makes_the_reply_unreadable() {
        let app = "7412";
        let mut script = script(app);
        script[3]["reply"]["partial"] = json!("yes");
        let fake = Fake::new(script);
        let ctx = ctx(&fake, Catalog::default(), Shutdown::new());
        assert_eq!(
            run_verify(&ctx, app).await,
            Err(VERIFY_BAD_REPLY.to_string())
        );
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
