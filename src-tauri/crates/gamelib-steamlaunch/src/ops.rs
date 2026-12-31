//! The op dispatcher: the nine `steamlaunch_*` ops, their strict argument decode, their cancellation and
//! the shutdown contract (90.2-20, D-19).
//!
//! [`dispatch`] routes one op over the installed launch path ([`crate::ctx::Installed`]): the op name
//! first (`<op>:unknown-op`), then the boot (`steamlaunch:not-ready`), then the arguments, decoded
//! strictly here even though the shell's generated Args decoded them already (T-90.2-44): exactly one
//! object, no unknown member, every appId a u32 in ASCII digits, every enum word known. A refusal is the
//! fixed `<op>:bad-args` and never echoes a value.
//!
//! Every op is tracked by an [`OpRegistry`] for as long as it runs: it holds a registrant on the app's
//! shutdown (so exit waits for it, within `ExitBudget::DEFAULT`) and runs against a ctx bound to the
//! registry's session ([`crate::ctx::Installed::bind`]), whose token its sleeps, process runs and
//! watches race. [`OpRegistry::exit_drain`] (exit) closes the registry, cancels the session and joins
//! what is left within the bound it is handed. Nothing here starts a thread or waits at load.
//!
//! No flight is handed to the sidecar since 97.3-10: every Play's flight is Rust's own.
//!
//! Secret hygiene (T-28-04): nothing here logs an argument; errors are fixed codes.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{Registrant, Shutdown};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ctx::Installed;
use crate::direct::{self, DirectLaunchVerdict};
use crate::enrich::Fetch;
use crate::install_route;
use crate::play;
use crate::ports::{LaunchCtx, NOT_READY};
use crate::route::{self, InstallRoute, InstallRouteAnswer, UninstallRoute};
use crate::stop::{self, StopPhase};
use crate::uninstall_route::{self, RemovalFacts};
use crate::update_route;

/// The ops, sorted. No op has a `rustInvoke` channel since 98.4-12: the shell calls every one in process (a shell test holds that).
pub const OPS: [&str; 9] = [
    "steamlaunch_direct_launch_verdict",
    "steamlaunch_enrich",
    "steamlaunch_install",
    "steamlaunch_launch_without_steam_once",
    "steamlaunch_play",
    "steamlaunch_route",
    "steamlaunch_stop",
    "steamlaunch_uninstall",
    "steamlaunch_update",
];

/// The `Err` an op answers once exit began (the registry is closed or the app's token is cancelled).
pub const SHUTTING_DOWN: &str = "steamlaunch:shutting-down";

/// The registrant every tracked op holds on the app's shutdown while it runs.
pub const OP_REGISTRANT: &str = "steamlaunch-op";

/// The pseudo-op the boot pass runs as.
pub const BOOT_OP: &str = "steamlaunch_boot";

/// The pseudo-op an adoption-state event runs as.
pub const ADOPTION_EVENT_OP: &str = "steamlaunch_adoption_state";

/// The route reads [`dispatch`] answers for `steamlaunch_route`.
pub const ROUTE_OPS: [&str; 10] = [
    "launch",
    "bridge-launch",
    "install",
    "uninstall",
    "update",
    "repair",
    "move",
    "bridge-route",
    "bottle-eligible",
    "is-native",
];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

// ---------------------------------------------------------------------------------------------
// The registry
// ---------------------------------------------------------------------------------------------

struct RegState {
    /// The current sidecar session: every op begun now runs against it.
    session: Shutdown,
    /// Exit began: no op may begin.
    closed: bool,
    /// The ops in flight, by id.
    in_flight: Vec<(u64, &'static str)>,
}

/// The ops in flight, the current session and the exit gate. One per boot in the shell; a test builds its
/// own over its own app [`Shutdown`], so it never touches the process-wide token.
pub struct OpRegistry {
    app: Shutdown,
    state: Mutex<RegState>,
    idle: Condvar,
    next: AtomicU64,
}

/// One op in flight. Dropping it releases the app registrant and wakes an exit join.
pub struct Tracked<'a> {
    registry: &'a OpRegistry,
    id: u64,
    session: Shutdown,
    _registrant: Registrant,
}

impl Tracked<'_> {
    /// The session this op runs against.
    pub fn session(&self) -> &Shutdown {
        &self.session
    }
}

impl Drop for Tracked<'_> {
    fn drop(&mut self) {
        let mut st = locked(&self.registry.state);
        st.in_flight.retain(|(id, _)| *id != self.id);
        drop(st);
        self.registry.idle.notify_all();
    }
}

impl OpRegistry {
    /// A registry whose ops hold registrants on `app` (`gamelib_core::shutdown::global()` in the shell).
    pub fn new(app: Shutdown) -> OpRegistry {
        OpRegistry {
            app,
            state: Mutex::new(RegState {
                session: Shutdown::new(),
                closed: false,
                in_flight: Vec::new(),
            }),
            idle: Condvar::new(),
            next: AtomicU64::new(1),
        }
    }

    /// Begins tracking `op`. [`SHUTTING_DOWN`] once exit began.
    pub fn begin(&self, op: &'static str) -> Result<Tracked<'_>, String> {
        if self.app.token().is_cancelled() {
            return Err(SHUTTING_DOWN.to_string());
        }
        let mut st = locked(&self.state);
        if st.closed {
            return Err(SHUTTING_DOWN.to_string());
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        st.in_flight.push((id, op));
        let session = st.session.clone();
        drop(st);
        Ok(Tracked {
            registry: self,
            id,
            session,
            _registrant: self.app.register(OP_REGISTRANT),
        })
    }

    /// How many ops are in flight.
    pub fn in_flight(&self) -> usize {
        locked(&self.state).in_flight.len()
    }

    /// The current session (what an op begun now would run against).
    pub fn session(&self) -> Shutdown {
        locked(&self.state).session.clone()
    }

    /// Exit: closes the registry (no op begins from here), cancels the session and waits, within `bound`,
    /// for everything registered on it (the ops' own work, the watches, the adoption waits) and for every
    /// tracked op to end. Answers what was still running at the bound (sorted names), empty when
    /// everything ended.
    pub fn exit_drain(&self, bound: Duration) -> Vec<&'static str> {
        let start = Instant::now();
        let session = {
            let mut st = locked(&self.state);
            st.closed = true;
            st.session.clone()
        };
        let mut left = session.drain(bound);
        let mut st = locked(&self.state);
        while !st.in_flight.is_empty() {
            let remaining = bound.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break;
            }
            st = self
                .idle
                .wait_timeout(st, remaining)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        left.extend(st.in_flight.iter().map(|(_, op)| *op));
        drop(st);
        left.sort_unstable();
        left.dedup();
        left
    }
}

// ---------------------------------------------------------------------------------------------
// The arguments
// ---------------------------------------------------------------------------------------------

/// A u32 appId in ASCII digits (T-90.2-38, T-90.2-44): no sign, no space, at most ten digits. The rule
/// is the crate's shared predicate, [`route::u32_app_id`].
pub fn valid_app_id(app_id: &str) -> bool {
    route::u32_app_id(app_id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppArgs {
    app_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StopArgs {
    app_id: String,
    phase: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallArgs {
    app_id: String,
    args: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UninstallArgs {
    app_id: String,
    facts: Value,
    #[serde(default)]
    confirmed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateArgs {
    app_id: String,
    unattended: bool,
    #[serde(default)]
    opt_in_dlc: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RouteArgs {
    app_id: String,
    op: String,
    #[serde(default)]
    windows_build_chosen: Option<bool>,
}

/// Which route read `steamlaunch_route` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteOp {
    Launch,
    /// Whether a Play takes the bridge route, answered without the Steam bottle or the CrossOver pre-flight.
    BridgeLaunch,
    Install,
    Uninstall,
    /// `update`, `repair` and `move` all route by where the bits live: a bridge bottle or not.
    BridgeInstall,
    BridgeRoute {
        windows_build_chosen: Option<bool>,
    },
    BottleEligible,
    IsNative,
}

/// One decoded request.
#[derive(Debug, PartialEq)]
pub enum Request {
    Play {
        app_id: String,
    },
    LaunchWithoutSteamOnce {
        app_id: String,
    },
    Stop {
        app_id: String,
        phase: StopPhase,
    },
    Install {
        app_id: String,
        args: Value,
    },
    Uninstall {
        app_id: String,
        facts: RemovalFacts,
        /// The user accepted GameLib's own uninstall box.
        confirmed: bool,
    },
    Update {
        app_id: String,
        args: Value,
    },
    Route {
        app_id: String,
        op: RouteOp,
    },
    DirectLaunchVerdict {
        app_id: String,
    },
    Enrich {
        app_id: String,
    },
}

/// The one argument object of `args`, decoded as `T`; anything else is `<op>:bad-args`.
fn one<T: for<'de> Deserialize<'de>>(op: &str, args: &[Value]) -> Result<T, String> {
    match args {
        [value @ Value::Object(_)] => T::deserialize(value).map_err(|_| bad_args(op)),
        _ => Err(bad_args(op)),
    }
}

fn app_id(op: &str, app_id: String) -> Result<String, String> {
    if valid_app_id(&app_id) {
        Ok(app_id)
    } else {
        Err(bad_args(op))
    }
}

fn route_op(op: &str, word: &str, windows_build_chosen: Option<bool>) -> Result<RouteOp, String> {
    let read = match word {
        "launch" => RouteOp::Launch,
        "bridge-launch" => RouteOp::BridgeLaunch,
        "install" => RouteOp::Install,
        "uninstall" => RouteOp::Uninstall,
        "update" | "repair" | "move" => RouteOp::BridgeInstall,
        "bridge-route" => {
            return Ok(RouteOp::BridgeRoute {
                windows_build_chosen,
            })
        }
        "bottle-eligible" => RouteOp::BottleEligible,
        "is-native" => RouteOp::IsNative,
        _ => return Err(bad_args(op)),
    };
    // Only the bridge-route read takes the Windows-build choice.
    if windows_build_chosen.is_some() {
        return Err(bad_args(op));
    }
    Ok(read)
}

/// Decodes `op`'s arguments strictly (see the module doc).
pub fn decode(op: &str, args: &[Value]) -> Result<Request, String> {
    Ok(match op {
        "steamlaunch_play" => {
            let a: AppArgs = one(op, args)?;
            Request::Play {
                app_id: app_id(op, a.app_id)?,
            }
        }
        "steamlaunch_launch_without_steam_once" => {
            let a: AppArgs = one(op, args)?;
            Request::LaunchWithoutSteamOnce {
                app_id: app_id(op, a.app_id)?,
            }
        }
        "steamlaunch_stop" => {
            let a: StopArgs = one(op, args)?;
            let phase = StopPhase::parse(&a.phase).ok_or_else(|| bad_args(op))?;
            Request::Stop {
                app_id: app_id(op, a.app_id)?,
                phase,
            }
        }
        "steamlaunch_install" => {
            let a: InstallArgs = one(op, args)?;
            Request::Install {
                app_id: app_id(op, a.app_id)?,
                args: Value::Object(a.args),
            }
        }
        "steamlaunch_uninstall" => {
            let a: UninstallArgs = one(op, args)?;
            let facts = RemovalFacts::from_value(&a.facts).map_err(|_| bad_args(op))?;
            Request::Uninstall {
                app_id: app_id(op, a.app_id)?,
                facts,
                confirmed: a.confirmed,
            }
        }
        "steamlaunch_update" => {
            let a: UpdateArgs = one(op, args)?;
            // The crate reads the renderer's overwrites: `unattended` and `steamOptInDlc`, the latter only
            // when present (an opt-in DLC change).
            let mut overwrites = json!({ "unattended": a.unattended });
            if let Some(ids) = a.opt_in_dlc {
                overwrites["steamOptInDlc"] = json!(ids);
            }
            Request::Update {
                app_id: app_id(op, a.app_id)?,
                args: overwrites,
            }
        }
        "steamlaunch_route" => {
            let a: RouteArgs = one(op, args)?;
            Request::Route {
                op: route_op(op, &a.op, a.windows_build_chosen)?,
                app_id: app_id(op, a.app_id)?,
            }
        }
        "steamlaunch_direct_launch_verdict" => {
            let a: AppArgs = one(op, args)?;
            Request::DirectLaunchVerdict {
                app_id: app_id(op, a.app_id)?,
            }
        }
        "steamlaunch_enrich" => {
            let a: AppArgs = one(op, args)?;
            Request::Enrich {
                app_id: app_id(op, a.app_id)?,
            }
        }
        _ => return Err(format!("{op}:unknown-op")),
    })
}

// ---------------------------------------------------------------------------------------------
// The wire answers the route reads give
// ---------------------------------------------------------------------------------------------

/// `install_route`'s answer: `{ route: { kind, ... }, forceWindowsViaBottle, verdict, nativeOrphan }`.
pub fn install_route_json(answer: &InstallRouteAnswer) -> Value {
    let route = match &answer.route {
        InstallRoute::SessionRefused { reason } => {
            json!({ "kind": "session-refused", "reason": reason })
        }
        InstallRoute::CrossoverRequired => json!({ "kind": "crossover-required" }),
        InstallRoute::Notice { notice } => json!({ "kind": "notice", "notice": notice }),
        InstallRoute::Bridge => json!({ "kind": "bridge" }),
        InstallRoute::SetupRequired => json!({ "kind": "setup-required" }),
        InstallRoute::Bottle {
            target_steamapps_dir,
        } => json!({
            "kind": "bottle",
            "targetSteamappsDir": target_steamapps_dir.to_string_lossy(),
        }),
        InstallRoute::Native { os } => json!({ "kind": "native", "os": os }),
        InstallRoute::Handoff {
            experimental_install_app,
        } => json!({ "kind": "handoff", "experimentalInstallApp": experimental_install_app }),
    };
    json!({
        "route": route,
        "forceWindowsViaBottle": answer.force_windows_via_bottle,
        "verdict": answer.verdict.as_ref().map(route::RouteVerdict::to_json),
        "nativeOrphan": answer.native_orphan,
    })
}

/// `uninstall_route`'s answer: `{ kind, ... }`.
pub fn uninstall_route_json(route: &UninstallRoute) -> Value {
    match route {
        UninstallRoute::Bridge { bottle } => json!({ "kind": "bridge", "bottle": bottle }),
        UninstallRoute::BottleSetupRequired => json!({ "kind": "bottle-setup-required" }),
        UninstallRoute::Bottle => json!({ "kind": "bottle" }),
        UninstallRoute::Native { gamelib_delete } => {
            json!({ "kind": "native", "gamelibDelete": gamelib_delete })
        }
        UninstallRoute::Refused { stderr } => json!({ "kind": "refused", "stderr": stderr }),
    }
}

/// `direct_launch_verdict`'s answer: `{ kind: 'answered', verdict }`.
pub fn direct_verdict_json(verdict: &DirectLaunchVerdict) -> Value {
    match verdict {
        DirectLaunchVerdict::Answered(verdict) => {
            json!({ "kind": "answered", "verdict": verdict.to_json() })
        }
    }
}

fn fetch_word(fetch: Fetch) -> &'static str {
    match fetch {
        Fetch::Joined => "joined",
        Fetch::Refused => "refused",
        // No new wire word: the TypeScript `parseEnrichAnswer` accepts only joined, refused, settled and
        // no-entry, and an entry that needs no fetch is settled for the caller.
        Fetch::Settled | Fetch::Fresh => "settled",
    }
}

// ---------------------------------------------------------------------------------------------
// The dispatcher
// ---------------------------------------------------------------------------------------------

fn static_op(op: &str) -> Option<&'static str> {
    OPS.iter().copied().find(|known| *known == op)
}

/// Runs `op` over the installed launch path, tracked by `registry`. `installed` is `None` before the
/// shell's boot ([`NOT_READY`]).
pub fn dispatch(
    op: &str,
    installed: Option<&Installed>,
    registry: &OpRegistry,
    args: &[Value],
) -> Result<Value, String> {
    let Some(op) = static_op(op) else {
        return Err(format!("{op}:unknown-op"));
    };
    let Some(installed) = installed else {
        return Err(NOT_READY.to_string());
    };
    let request = decode(op, args)?;
    let tracked = registry.begin(op)?;
    let ctx = installed.bind(tracked.session());
    let out = std::panic::catch_unwind(AssertUnwindSafe(|| run(&ctx, installed, request)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")));
    drop(tracked);
    out
}

fn run(ctx: &LaunchCtx, installed: &Installed, request: Request) -> Result<Value, String> {
    let hosts = &installed.hosts;
    match request {
        Request::Play { app_id } => {
            play::play(ctx, &hosts.play, &app_id).map(|launched| json!(launched))
        }
        Request::LaunchWithoutSteamOnce { app_id } => {
            play::launch_without_steam_once(ctx, &hosts.play, &app_id)
                .map(|launched| json!(launched))
        }
        Request::Stop { app_id, phase } => {
            let notices = &hosts.direct.notice_seq;
            Ok(stop::stop_native(ctx, &hosts.stop, notices, &app_id, phase).to_json())
        }
        Request::Install { app_id, args } => {
            Ok(install_route::install(ctx, &hosts.install, &app_id, &args).to_json())
        }
        Request::Uninstall {
            app_id,
            facts,
            confirmed,
        } => Ok(
            uninstall_route::uninstall(ctx, &hosts.install, &app_id, &facts, confirmed).to_json(),
        ),
        Request::Update { app_id, args } => {
            Ok(update_route::update(ctx, &hosts.route, &app_id, &args).to_json())
        }
        Request::Route { app_id, op } => route_read(ctx, installed, &app_id, op),
        Request::DirectLaunchVerdict { app_id } => Ok(direct_verdict_json(
            &direct::direct_launch_verdict(ctx, &hosts.direct, &app_id),
        )),
        Request::Enrich { app_id } => {
            let Some(entry) = ctx.owner.entry(&app_id) else {
                return Ok(json!("no-entry"));
            };
            Ok(json!(fetch_word(
                hosts
                    .enricher
                    .fetch_metadata_if_needed(ctx, &app_id, &entry)
            )))
        }
    }
}

fn route_read(
    ctx: &LaunchCtx,
    installed: &Installed,
    app_id: &str,
    op: RouteOp,
) -> Result<Value, String> {
    let hosts = &installed.hosts;
    Ok(match op {
        RouteOp::Launch => {
            play::launch_route_json(&route::launch_route(ctx, &hosts.route, app_id)?)
        }
        RouteOp::BridgeLaunch => json!(route::launches_on_bridge(ctx, &hosts.route, app_id)),
        RouteOp::Install => {
            install_route_json(&route::install_route(ctx, &hosts.route, app_id, false))
        }
        RouteOp::Uninstall => uninstall_route_json(&route::uninstall_route(
            ctx,
            &hosts.route,
            &hosts.enricher,
            app_id,
        )),
        RouteOp::BridgeInstall => {
            match gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(
                &ctx.paths.home,
                app_id,
            ) {
                Some(bottle) => json!({ "kind": "bridge", "bottle": bottle }),
                None => json!({ "kind": "native" }),
            }
        }
        RouteOp::BridgeRoute {
            windows_build_chosen,
        } => {
            let choice = windows_build_chosen.map(Value::Bool);
            route::bridge_route_verdict(
                ctx,
                &hosts.route,
                &hosts.enricher,
                &json!(app_id),
                choice.as_ref(),
            )
            .to_json()
        }
        RouteOp::BottleEligible => json!(route::check_bottle_eligibility(
            ctx,
            &hosts.enricher,
            app_id
        )),
        RouteOp::IsNative => json!(route::is_native(
            ctx.platform == "darwin",
            ctx.owner.metadata(app_id).as_ref()
        )),
    })
}

// ---------------------------------------------------------------------------------------------
// Boot and the adoption event
// ---------------------------------------------------------------------------------------------

/// The one bounded boot pass (D-19), tracked like an op. It first follows again the games an earlier run left running
/// ([`crate::resume::resume_games`], quick 261231-fqv). Then the restart holds an older build persisted become
/// watched pending-adoption records (`adoption::boot_migrate`, D-12, D-13), then every stored record is re-watched
/// (`adoption::boot_rewatch`); neither waits on Steam. The sidecar's `steam-adoption-resume` boot step ran the same
/// two in the same order until 90.2-25 deleted it. Answers how many records it re-watched.
pub fn boot(installed: &Installed, registry: &OpRegistry) -> Result<usize, String> {
    let tracked = registry.begin(BOOT_OP)?;
    let ctx = installed.bind(tracked.session());
    if let Some(follow) = &installed.hosts.direct.follow {
        crate::resume::resume_games(&ctx, &follow.watch, follow.options);
    }
    crate::adoption::boot_migrate(&ctx, &installed.hosts.adoption);
    Ok(crate::adoption::boot_rewatch(
        &ctx,
        &installed.hosts.adoption,
    ))
}

/// The steampoll adoption watch's event (`{appId, adopted, signedIn}`), handled in process by
/// `adoption::on_adoption_state` over the boot's one `AdoptionHost`, tracked like an op.
pub fn adoption_event(
    installed: &Installed,
    registry: &OpRegistry,
    payload: &Value,
) -> Result<(), String> {
    let tracked = registry.begin(ADOPTION_EVENT_OP)?;
    let ctx = installed.bind(tracked.session());
    crate::adoption::on_adoption_state(&ctx, &installed.hosts.adoption, payload);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn ops_are_sorted_and_unique() {
        let mut sorted = OPS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, OPS.to_vec());
    }

    #[test]
    fn an_app_id_is_a_u32_in_ascii_digits() {
        for ok in ["0", "70", "4294967295"] {
            assert!(valid_app_id(ok), "{ok}");
        }
        for bad in [
            "",
            "+70",
            " 70",
            "7a",
            "4294967296",
            "12345678901",
            "-1",
            "٣",
        ] {
            assert!(!valid_app_id(bad), "{bad}");
        }
    }

    #[test]
    fn play_takes_an_app_and_nothing_else() {
        assert_eq!(
            decode("steamlaunch_play", &[json!({"appId": "70"})]).unwrap(),
            Request::Play {
                app_id: "70".into()
            }
        );
        for bad in [
            vec![],
            vec![json!({})],
            vec![json!({"appId": 70})],
            vec![json!({"appId": "7x"})],
            vec![json!({"appId": "70", "x": 1})],
            vec![json!({"appId": "70", "flightId": "0123456789abcdef0123456789abcdef"})],
            vec![json!({"appId": "70", "flightId": 7})],
            vec![json!({"appId": "70"}), json!({})],
        ] {
            assert_eq!(
                decode("steamlaunch_play", &bad).unwrap_err(),
                "steamlaunch_play:bad-args"
            );
        }
    }

    #[test]
    fn every_other_op_decodes_strictly() {
        let facts = json!({
            "roots": {"steamRoot": "/s"},
            "bridgeAuthoritative": false,
            "knownInstalls": null,
            "protectedRoots": []
        });
        let ok: [(&str, Value); 9] = [
            (
                "steamlaunch_launch_without_steam_once",
                json!({"appId": "70"}),
            ),
            (
                "steamlaunch_stop",
                json!({"appId": "70", "phase": "before-bridge"}),
            ),
            (
                "steamlaunch_install",
                json!({"appId": "70", "args": {"path": "/g"}}),
            ),
            (
                "steamlaunch_uninstall",
                json!({"appId": "70", "facts": facts}),
            ),
            (
                "steamlaunch_update",
                json!({"appId": "70", "unattended": true}),
            ),
            (
                "steamlaunch_update",
                json!({"appId": "70", "unattended": false, "optInDlc": ["71"]}),
            ),
            (
                "steamlaunch_route",
                json!({"appId": "70", "op": "bridge-route", "windowsBuildChosen": true}),
            ),
            ("steamlaunch_direct_launch_verdict", json!({"appId": "70"})),
            ("steamlaunch_enrich", json!({"appId": "70"})),
        ];
        for (op, args) in ok {
            assert!(decode(op, &[args]).is_ok(), "{op}");
        }
        let bad: [(&str, Value); 9] = [
            (
                "steamlaunch_stop",
                json!({"appId": "70", "phase": "during"}),
            ),
            ("steamlaunch_install", json!({"appId": "70", "args": []})),
            (
                "steamlaunch_uninstall",
                json!({"appId": "70", "facts": {"roots": {}}}),
            ),
            ("steamlaunch_update", json!({"appId": "70"})),
            (
                "steamlaunch_update",
                json!({"appId": "70", "unattended": true, "optInDlc": [71]}),
            ),
            (
                "steamlaunch_route",
                json!({"appId": "70", "op": "teleport"}),
            ),
            (
                "steamlaunch_route",
                json!({"appId": "70", "op": "launch", "windowsBuildChosen": true}),
            ),
            (
                "steamlaunch_direct_launch_verdict",
                json!({"appId": "99999999999"}),
            ),
            ("steamlaunch_enrich", json!({"appId": "70", "extra": true})),
        ];
        for (op, args) in bad {
            assert_eq!(decode(op, &[args]).unwrap_err(), format!("{op}:bad-args"));
        }
    }

    #[test]
    fn the_uninstall_confirmation_is_a_boolean_and_absent_is_false() {
        let op = "steamlaunch_uninstall";
        let args = |confirmed: Option<Value>| {
            let mut args = json!({
                "appId": "70",
                "facts": {
                    "roots": {"steamRoot": "/s"},
                    "bridgeAuthoritative": false,
                    "knownInstalls": null,
                    "protectedRoots": []
                }
            });
            if let Some(confirmed) = confirmed {
                args["confirmed"] = confirmed;
            }
            args
        };
        let confirmed_of = |value: Option<Value>| match decode(op, &[args(value)]) {
            Ok(Request::Uninstall { confirmed, .. }) => Ok(confirmed),
            Ok(other) => panic!("{other:?}"),
            Err(e) => Err(e),
        };
        assert_eq!(confirmed_of(Some(json!(true))), Ok(true));
        assert_eq!(confirmed_of(Some(json!(false))), Ok(false));
        assert_eq!(confirmed_of(None), Ok(false));
        for bad in [json!("yes"), Value::Null, json!(1)] {
            assert_eq!(confirmed_of(Some(bad)), Err(format!("{op}:bad-args")));
        }
        let mut unknown = args(Some(json!(true)));
        unknown["confirmedBy"] = json!("user");
        assert_eq!(
            decode(op, &[unknown]).unwrap_err(),
            format!("{op}:bad-args")
        );
    }

    #[test]
    fn the_update_overwrites_carry_the_dlc_list_only_when_sent() {
        assert_eq!(
            decode(
                "steamlaunch_update",
                &[json!({"appId": "70", "unattended": true})]
            )
            .unwrap(),
            Request::Update {
                app_id: "70".into(),
                args: json!({"unattended": true})
            }
        );
        assert_eq!(
            decode(
                "steamlaunch_update",
                &[json!({"appId": "70", "unattended": false, "optInDlc": ["71"]})]
            )
            .unwrap(),
            Request::Update {
                app_id: "70".into(),
                args: json!({"unattended": false, "steamOptInDlc": ["71"]})
            }
        );
    }

    #[test]
    fn update_repair_and_move_route_by_the_bridge_bottle() {
        for word in ["update", "repair", "move"] {
            assert_eq!(
                decode("steamlaunch_route", &[json!({"appId": "70", "op": word})]).unwrap(),
                Request::Route {
                    app_id: "70".into(),
                    op: RouteOp::BridgeInstall
                }
            );
        }
        for word in ROUTE_OPS {
            assert!(
                decode("steamlaunch_route", &[json!({"appId": "70", "op": word})]).is_ok(),
                "{word}"
            );
        }
    }

    #[test]
    fn an_unknown_op_is_refused_before_the_boot_is_looked_at() {
        let registry = OpRegistry::new(Shutdown::new());
        assert_eq!(
            dispatch("steamlaunch_teleport", None, &registry, &[]).unwrap_err(),
            "steamlaunch_teleport:unknown-op"
        );
        assert_eq!(
            dispatch(
                "steamlaunch_play",
                None,
                &registry,
                &[json!({"appId": "70"})]
            )
            .unwrap_err(),
            NOT_READY
        );
    }

    #[test]
    fn a_tracked_op_holds_an_app_registrant_until_it_ends() {
        let app = Shutdown::new();
        let registry = OpRegistry::new(app.clone());
        let tracked = registry.begin("steamlaunch_play").unwrap();
        assert_eq!(registry.in_flight(), 1);
        // The app's drain names the op while it runs.
        let probe = app.clone();
        let held = thread::spawn(move || probe.drain(ms(50)));
        assert_eq!(held.join().unwrap(), vec![OP_REGISTRANT]);
        drop(tracked);
        assert_eq!(registry.in_flight(), 0);
        // The app is now shutting down: no op begins.
        assert_eq!(
            registry.begin("steamlaunch_play").err().as_deref(),
            Some(SHUTTING_DOWN)
        );
    }

    #[test]
    fn exit_drain_joins_a_cooperative_op_and_closes_the_registry() {
        let registry = Arc::new(OpRegistry::new(Shutdown::new()));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = {
            let registry = Arc::clone(&registry);
            thread::spawn(move || {
                let tracked = registry.begin("steamlaunch_play").unwrap();
                let token = tracked.session().token();
                tx.send(()).unwrap();
                while !token.is_cancelled() {
                    thread::sleep(ms(5));
                }
            })
        };
        rx.recv().unwrap();
        let t0 = Instant::now();
        assert!(registry.exit_drain(ms(2_000)).is_empty());
        assert!(t0.elapsed() < ms(1_000));
        worker.join().unwrap();
        assert_eq!(
            registry.begin("steamlaunch_play").err().as_deref(),
            Some(SHUTTING_DOWN)
        );
    }

    #[test]
    fn exit_drain_returns_at_its_bound_and_names_an_op_that_ignores_the_cancel() {
        let registry = OpRegistry::new(Shutdown::new());
        let stuck = registry.begin("steamlaunch_install").unwrap();
        let t0 = Instant::now();
        assert_eq!(registry.exit_drain(ms(100)), vec!["steamlaunch_install"]);
        let took = t0.elapsed();
        assert!(took >= ms(100) && took < ms(1_000), "{took:?}");
        drop(stuck);
    }
}
