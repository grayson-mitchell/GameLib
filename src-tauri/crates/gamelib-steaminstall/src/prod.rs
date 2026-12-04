//! The Tauri-free production port implementations (90.1-02).
//!
//! [`ServicesInstallCm`] runs every CM and services future through
//! `gamelib_steamcm::asyncapi::call_blocking`, so it is legal from the plain thread the shell runs an op
//! on and from a depot `spawn_blocking` worker, and is never called from inside an async task (the sync
//! entry rule, `lib.rs`). [`SteamlibOwner`], [`SteampollOps`] and [`SafetyWire`] call their crate's op
//! dispatcher in process. [`DepotJobRunner`] runs a job through `gamelib_depot::dispatch`.
//!
//! [`Frontend`](crate::ports::Frontend), [`Opener`](crate::ports::Opener),
//! [`HelperRun`](crate::ports::HelperRun), [`PromptAcks`](crate::ports::PromptAcks) and
//! [`InstallPaths`](crate::ports::InstallPaths) are the shell's (90.1-19).
//!
//! Secret hygiene (T-28-04): no argument or reply is logged or formatted into an error; failures carry
//! fixed codes.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_depot::{JobContext, JobHost};
use gamelib_steamcm::asyncapi;
use gamelib_steamsvc::services::{self, Services};
use gamelib_steamsvc::session::AcquireReply;
use serde_json::{json, Value};

use crate::ports::{
    Acquired, InstallCm, JobRunner, LibOwner, PollOps, SafetyOps, Sleeper, TIMEOUT,
};

/// The `Err` a services-backed call answers before the shell installed the services.
pub const NOT_READY: &str = "steamsvc:not-ready";
/// The refusal word an acquire answers with no services (the TS word for a refusal with no field).
pub const CLIENT_NOT_READY: &str = "client-not-ready";

/// Run `fut` on the steamcm runtime and wait for it here, bounded by `timeout` when given (the TS
/// `withTimeout`: the timer races the call, and a late reply is dropped).
fn call(
    fut: impl Future<Output = Result<Value, String>> + Send + 'static,
    timeout: Option<Duration>,
) -> Result<Value, String> {
    asyncapi::call_blocking(async move {
        match timeout {
            Some(bound) => tokio::time::timeout(bound, fut)
                .await
                .unwrap_or_else(|_| Err(TIMEOUT.to_string())),
            None => fut.await,
        }
    })
    .and_then(|reply| reply)
}

/// WR-01: the TS bound on one depot key and on the content servers (`withTimeout(STEAM_PICS_TIMEOUT_MS)`
/// in `depot/plan.ts` and `depot/contentServers.ts`). Without it the only bound left is steamcm's
/// 120 s command deadline, and a slow key held a plan (and every cancel and the exit drain behind it)
/// for minutes. The plan already reads [`TIMEOUT`] here as a non-retryable timeout.
pub const PICS_READ_BOUND: Duration = Duration::from_millis(crate::plan::STEAM_PICS_TIMEOUT_MS);

/// A port's one argument object as the dispatcher's argument list: `Null` is no argument (`[]`), as
/// `steamlib_snapshot` is called.
fn wire_args(args: Value) -> Vec<Value> {
    if args.is_null() {
        Vec::new()
    } else {
        vec![args]
    }
}

fn current() -> Option<Arc<Services>> {
    services::current()
}

/// [`InstallCm`] over the installed Steam services (`gamelib_steamsvc::services::current()`): acquire,
/// acquire-open and release through its `SessionPolicy`, client readiness through its `ClientSetup`,
/// and the CM reads through `gamelib_steamcm::asyncapi`.
pub struct ServicesInstallCm;

impl InstallCm for ServicesInstallCm {
    fn acquire(&self, reason: &str, _app_name: Option<&str>) -> Acquired {
        let Some(svc) = current() else {
            return Acquired::Refused {
                refusal: CLIENT_NOT_READY.to_string(),
            };
        };
        let reason = reason.to_string();
        match asyncapi::call_blocking(async move { svc.policy.acquire(&reason).await }) {
            Ok(AcquireReply::Granted(grant)) => Acquired::Granted {
                lease_id: grant.lease_id,
                steam_id: grant.steam_id,
                licenses: grant.licenses,
            },
            Ok(AcquireReply::Refused(refusal)) => Acquired::Refused {
                refusal: refusal.as_str().to_string(),
            },
            Err(_) => {
                log::warn!("Steam install: the session acquire did not complete");
                Acquired::Refused {
                    refusal: CLIENT_NOT_READY.to_string(),
                }
            }
        }
    }

    fn acquire_open(&self, reason: &str) -> Option<u32> {
        let svc = current()?;
        let reason = reason.to_string();
        asyncapi::call_blocking(async move { svc.policy.acquire_open(&reason).await })
            .ok()
            .flatten()
            .map(|grant| grant.lease_id)
    }

    fn acquire_open_licensed(&self, reason: &str) -> Option<(u32, Option<Value>)> {
        let svc = current()?;
        let reason = reason.to_string();
        asyncapi::call_blocking(async move { svc.policy.acquire_open(&reason).await })
            .ok()
            .flatten()
            .map(|grant| (grant.lease_id, grant.licenses))
    }

    fn release(&self, lease_id: u32) {
        let Some(svc) = current() else {
            return;
        };
        if asyncapi::call_blocking(async move { svc.policy.release(lease_id).await }).is_err() {
            log::warn!("Steam install: the lease release did not complete");
        }
    }

    fn licenses(&self, lease_id: u32) -> Result<Value, String> {
        call(asyncapi::licenses(lease_id), None)
    }

    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        call(
            asyncapi::product_info(lease_id, apps, packages, incl_tokens),
            timeout,
        )
    }

    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        call(
            asyncapi::depot_key(lease_id, app_id, depot_id),
            Some(PICS_READ_BOUND),
        )
    }

    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        call(
            asyncapi::manifest_request_code(lease_id, app_id, depot_id, manifest_id, branch),
            None,
        )
    }

    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String> {
        call(
            asyncapi::content_servers(lease_id, app_id),
            Some(PICS_READ_BOUND),
        )
    }

    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        call(
            asyncapi::anon_product_info(apps, packages, incl_tokens),
            timeout,
        )
    }

    fn ensure_client_ready(&self, app_id: &str) -> Value {
        match current() {
            Some(svc) => svc.client_setup.ensure_steam_client_ready(app_id).to_wire(),
            // Not ready to install: the same shape as a refusal, naming why.
            None => json!({ "status": "needs-install", "ready": false, "error": NOT_READY }),
        }
    }

    fn persisted_steam_id64(&self) -> Option<String> {
        current()?.policy.persisted_steam_id64()
    }
}

/// [`LibOwner`] over the 89 owner the shell installed (`gamelib_steamlib::dispatch::dispatch`).
pub struct SteamlibOwner;

impl LibOwner for SteamlibOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        gamelib_steamlib::dispatch::dispatch(op, &wire_args(args))
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        let snapshot = gamelib_steamlib::dispatch::dispatch("steamlib_snapshot", &[]).ok()?;
        snapshot
            .get("games")?
            .as_array()?
            .iter()
            .find(|game| game.get("app_name").and_then(Value::as_str) == Some(app_id))
            .cloned()
    }

    fn app_ids(&self) -> Vec<String> {
        let Ok(snapshot) = gamelib_steamlib::dispatch::dispatch("steamlib_snapshot", &[]) else {
            return Vec::new();
        };
        snapshot
            .get("games")
            .and_then(Value::as_array)
            .map(|games| {
                games
                    .iter()
                    .filter_map(|game| game.get("app_name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn update_state(&self, app_id: &str) -> Option<Value> {
        let snapshot = gamelib_steamlib::dispatch::dispatch("steamlib_snapshot", &[]).ok()?;
        snapshot
            .get("updates")?
            .as_array()?
            .iter()
            .find(|state| state.get("appId").and_then(Value::as_str) == Some(app_id))
            .cloned()
    }
}

/// [`PollOps`] over the steampoll op dispatcher the shell's poll arms call.
pub struct SteampollOps;

impl PollOps for SteampollOps {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        gamelib_steampoll::dispatch(op, &wire_args(args))
    }
}

/// The refusal [`SafetyWire`] answers for a removal that holds an `app-data` target.
pub const APP_DATA_REFUSED: &str = "safety_remove_tree:app-data-via-shell";

/// [`SafetyOps`] over gamelib-safety's op dispatcher. It does not hold the shell's store pause or evict
/// the store cache after a removal (`safety_dispatch.rs`, B-WR-04/05), so a removal that holds an
/// `app-data` target is refused here rather than run without that wrap; the install path removes game
/// installs and prefixes only.
pub struct SafetyWire;

fn has_app_data_target(args: &Value) -> bool {
    args.get("targets")
        .and_then(Value::as_array)
        .is_some_and(|targets| {
            targets
                .iter()
                .any(|t| t.get("kind").and_then(Value::as_str) == Some("app-data"))
        })
}

impl SafetyOps for SafetyWire {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "safety_remove_tree" && has_app_data_target(&args) {
            return Err(APP_DATA_REFUSED.to_string());
        }
        gamelib_safety::dispatch(op, &wire_args(args))
    }
}

/// [`JobRunner`] over the depot crate: `gamelib_depot::dispatch` with the shell's manifest cache.
pub struct DepotJobRunner {
    pub cache_dir: PathBuf,
}

impl JobRunner for DepotJobRunner {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        let ctx = JobContext {
            cache_dir: self.cache_dir.clone(),
        };
        gamelib_depot::dispatch(op, request, &ctx, host)
    }

    fn cancel(&self, job_id: &str) -> bool {
        gamelib_depot::registry::cancel(job_id)
    }
}

/// [`Sleeper`] that sleeps the calling thread.
pub struct RealSleeper;

impl Sleeper for RealSleeper {
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removal_with_an_app_data_target_is_refused_before_the_dispatcher() {
        let args = json!({ "targets": [
            { "id": "a", "path": "/x/game", "kind": "game-install" },
            { "id": "b", "path": "/x/data", "kind": "app-data" },
        ]});
        assert_eq!(
            SafetyWire.op("safety_remove_tree", args),
            Err(APP_DATA_REFUSED.to_string())
        );
    }

    #[test]
    fn a_game_install_removal_reaches_the_dispatcher() {
        // Malformed on purpose: the dispatcher answers its own bad-args, which proves it was reached.
        let reply = SafetyWire.op("safety_remove_tree", json!({ "targets": [] , "bogus": 1 }));
        assert_ne!(reply, Err(APP_DATA_REFUSED.to_string()));
    }

    #[test]
    fn without_services_acquire_refuses_with_the_ts_word_and_reads_still_answer() {
        assert!(services::current().is_none());
        assert!(matches!(
            ServicesInstallCm.acquire("install", Some("70")),
            Acquired::Refused { ref refusal } if refusal == CLIENT_NOT_READY
        ));
        assert_eq!(ServicesInstallCm.acquire_open("install"), None);
        assert_eq!(ServicesInstallCm.persisted_steam_id64(), None);
        assert_eq!(
            ServicesInstallCm.ensure_client_ready("70")["error"],
            json!(NOT_READY)
        );
    }

    #[test]
    fn a_bounded_call_answers_the_ts_timeout_word_and_an_unbounded_one_its_reply() {
        assert_eq!(
            call(std::future::pending(), Some(Duration::from_millis(10))),
            Err(TIMEOUT.to_string())
        );
        assert_eq!(call(async { Ok(json!(1)) }, None), Ok(json!(1)));
        assert_eq!(
            call(
                async { Err("steamcm:x".to_string()) },
                Some(Duration::from_secs(5))
            ),
            Err("steamcm:x".to_string())
        );
    }

    #[test]
    fn the_depot_key_and_content_server_reads_carry_the_ts_pics_bound() {
        assert_eq!(PICS_READ_BOUND, Duration::from_millis(25_000));
        // The wiring: both reads pass the bound to `call` (the source is the only place it shows
        // without a live CM; a hung read is answered TIMEOUT by `call`, tested above).
        let src = include_str!("prod.rs");
        for read in ["asyncapi::depot_key(", "asyncapi::content_servers("] {
            let at = src.find(read).expect("the read is in prod.rs");
            let call_site = &src[at..at + 120];
            assert!(
                call_site.contains("Some(PICS_READ_BOUND)"),
                "{read} is not bounded: {call_site}"
            );
        }
    }

    #[test]
    fn the_depot_runner_cancels_nothing_it_did_not_start() {
        let runner = DepotJobRunner {
            cache_dir: PathBuf::from("/nonexistent"),
        };
        assert!(!runner.cancel("no-such-job"));
    }
}
