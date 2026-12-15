//! Play: the Steam launch dispatch over the route verdict, joining the one Rust launch single flight
//! (90.2-17, STM-02, D-16, H10).
//!
//! What moved here: `launchDispatch.ts` (`dispatchSteamLaunch`, `enterSteamFlight`, `runDispatch`) and
//! the non-bridge half of `gameLaunch.ts` `launch()` (the user-play auth trigger, the stale-verdict clear,
//! the platform capture, the route, the adoption Play gate, the per-OS `steam://` URL, the opener and the
//! launch watch).
//!
//! Single flight first (H10, 90.1 WR-03): [`play`] enters the Steam flight for the appId before it reads
//! a setting, routes, opens a URL or spawns anything, so a second Play from any entry point joins the one
//! in flight whichever branch it took. A joiner is told once that the game is already starting and is
//! answered with the leader's result. A Play that joined Restart Steam now (the restart settles the
//! flight with `adoption::restart_flight_value()`, never a boolean) enters the flight again, silently, for
//! its own launch (quick 261128-dtg). The loop is bounded by the restarts the user starts.
//!
//! The bridge (D-16, ruling 8): a bridge route, and the bridge arm of "Launch without Steam", stay TypeScript (96).
//! The bottled-Steam and CrossOver-required routes ended their hand-off in 96.3 (D-04): a Play whose route is
//! `BottledSteam` runs the Rust bottled launch inside its own flight and answers its boolean, and one whose route is
//! `CrossoverRequired` shows the CrossOver dialog, sends the `done` frame and answers `false`, both in Rust. Since 96.3-04
//! the hand-off wire cannot name them either ([`Handoff`] has the bridge route and "without Steam" only); the launch-route
//! READ ([`launch_route_json`], the `steamlaunch_launch_route` op) still answers every route kind. The leader hands its flight to the TS bridge branch with
//! [`Flights::adopt_guard`] and answers [`PlayAnswer::Handoff`] (`{ route, flightId }`); the TS ends the
//! flight through `launch_flight_end`. Neither answer carries an update prompt: the native route never
//! asked one (D-18) and the bridge branch keeps its TS dialog. When the TS bridge arm falls back to a
//! normal Steam launch (late Steam DRM), it calls [`play`] again with the adopted flight id; that call runs
//! the launch inside the same flight without entering it.
//!
//! [`Flights::adopt_guard`]: crate::ports::Flights::adopt_guard
//!
//! The hand-offs a Play reaches (the adoption gate, the launch watch, the direct launch) go through
//! [`PlayTerminals`], whose production impl ([`RustTerminals`]) calls `adoption`, `watch` and `direct`.
//! They are the TS oracle's stubbed terminals (`steamLaunchPlay.oracle.test.ts`), so the `launch` golden
//! family replays this module whole.

use std::sync::Arc;

use gamelib_launch::funnel::flights::{ABANDONED, SHUTDOWN};
use serde_json::{json, Map, Value};

use crate::adoption::{self, AdoptionHost, PlayGate};
use crate::direct::{
    self, BridgeHandoff, DirectHost, DirectLaunchKind, DirectLaunchOutcome, DirectLaunchVerdict,
    Verdict,
};
use crate::enrich::Enricher;
use crate::ports::{EndOnDrop, FlightBegin, LaunchCtx, SpawnRequest};
use crate::route::{self, LaunchRoute, RouteHost};
use crate::watch::{self, WatchHost, WatchOptions};

/// The single-flight runner every Steam launch and restart shares.
pub const STEAM_RUNNER: &str = "steam";
/// The auth trigger a Play notes (`noteSteamAuthTrigger('user-play')`).
pub const USER_PLAY_TRIGGER: &str = "user-play";
/// The opener the macOS runner spawns for a background `steam:` open (`openUrlDetached`).
pub const MAC_OPENER: &str = "/usr/bin/open";
/// The `ChildSet` label of that background open.
pub const OPEN_LABEL: &str = "steam-open";
/// The registrant a leading Play holds until its flight is settled or handed on.
pub const PLAY_REGISTRANT: &str = "steamlaunch-play";
/// The notice a joiner gets (`gamelib:steam.bridge.alreadyLaunching`) and its inline default.
pub const ALREADY_LAUNCHING_KEY: &str = "gamelib:steam.bridge.alreadyLaunching";
pub const ALREADY_LAUNCHING_DEFAULT: &str =
    "This game is already starting. Wait for its window to open.";
/// The `Err` of a [`play`] handed a flight id that is not a live adopted flight of its app.
pub const NOT_ADOPTED: &str = "steamlaunch:flight-not-adopted";
/// What a leader whose launch failed settles its flight with, so its joiners (Rust or TS) reject
/// (`launchrust/flights.ts`'s `REJECTED_MARKER`).
pub fn rejected_marker() -> Value {
    json!({ "rejected": true })
}

// ---------------------------------------------------------------------------------------------
// The terminals and the host
// ---------------------------------------------------------------------------------------------

/// The hand-offs a Play reaches. The production impl is [`RustTerminals`]; the `launch` golden replay
/// stubs them exactly where the TS oracle did.
pub trait PlayTerminals: Send + Sync + 'static {
    /// `gatePlayOnAdoption`. A `Launched` gate has already started the launch watch.
    fn adoption_gate(&self, ctx: &LaunchCtx, app_id: &str) -> Result<PlayGate, String>;
    /// `watchSteamLaunch`: starts the per-launch watch and returns once it decided on `launching`. Never
    /// fails a launch.
    fn launch_watch(&self, ctx: &LaunchCtx, app_id: &str);
    /// `getSteamDirectLaunchVerdict`.
    fn direct_verdict(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict;
    /// `launchWithoutSteam`.
    fn launch_without_steam(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome;
    /// The bottled-Steam launch (96.3-03, `dispatchToBottledSteam` for the `launch` verb): answers whether the
    /// launcher started. An `Err` fails the Play as a failed terminal does.
    fn bottled_steam(&self, ctx: &LaunchCtx, app_id: &str) -> Result<bool, String>;
    /// The CrossOver-required dialog of a bottled Play (96.3-03, `notifyCrossoverRequired(game, 'bottled', pre)`): one
    /// dialog naming the game and the pre-flight's reason. The Play sends the launch-done frame after it.
    fn crossover_required(&self, ctx: &LaunchCtx, app_id: &str, preflight: &Value);
    /// The bridge head (97.3-08, D-13): `launchBridgeGame` run in process, blocking until the run settles.
    /// `without_steam` is `Some(args)` for a launch without Steam (no shim, helper, overlay or DRM mode, `args`
    /// appended to the wine command). An `Err` fails the Play as a failed terminal does.
    fn bridge_launch(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        without_steam: Option<Vec<String>>,
    ) -> Result<BridgeOutcome, String>;
}

/// What a bridge head run answered ([`PlayTerminals::bridge_launch`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeOutcome {
    /// The game's wine process started.
    Started,
    /// The launch did not start (a refusal that sent its own notices, or a step that failed).
    NotStarted,
    /// A launch without Steam found Steam DRM late; the caller falls back to the normal Steam launch.
    NeedsSteam,
}

/// [`PlayTerminals`] over `adoption::play_gate`, `watch::start_watch` and `direct`. Build one per boot
/// over the per-boot hosts (90.2-20): the `WatchHost` must share the `StopHost` Stop uses.
pub struct RustTerminals {
    pub adoption: AdoptionHost,
    pub direct: Arc<DirectHost>,
    pub watch: WatchHost,
    pub watch_options: WatchOptions,
}

impl PlayTerminals for RustTerminals {
    fn adoption_gate(&self, ctx: &LaunchCtx, app_id: &str) -> Result<PlayGate, String> {
        // A refused restart offers "Launch without Steam" only when the verdict applies here; a bridge
        // install is never offered it from this gate (only native installs carry a pending adoption).
        let applies = || {
            matches!(
                direct::direct_launch_verdict(ctx, &self.direct, app_id),
                DirectLaunchVerdict::Answered(Verdict::Applies { .. })
            )
        };
        let gate = adoption::play_gate(ctx, &self.adoption, app_id, &applies);
        if gate == PlayGate::Launched {
            // `gatePlayOnAdoption` watched the relaunch itself before it answered `launched`.
            self.launch_watch(ctx, app_id);
        }
        Ok(gate)
    }

    fn launch_watch(&self, ctx: &LaunchCtx, app_id: &str) {
        watch::start_watch(ctx, &self.watch, app_id, self.watch_options).wait_decided();
    }

    fn direct_verdict(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict {
        direct::direct_launch_verdict(ctx, &self.direct, app_id)
    }

    fn launch_without_steam(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome {
        direct::launch_without_steam(ctx, &self.direct, app_id)
    }

    fn bottled_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<bool, String> {
        gamelib_steambridge::bottled::launch::play(app_id)
    }

    fn crossover_required(&self, _ctx: &LaunchCtx, app_id: &str, preflight: &Value) {
        gamelib_steambridge::bottled::launch::notify_crossover_required(app_id, preflight);
    }

    fn bridge_launch(
        &self,
        _ctx: &LaunchCtx,
        app_id: &str,
        without_steam: Option<Vec<String>>,
    ) -> Result<BridgeOutcome, String> {
        use gamelib_steambridge::head::run::{bridge_play, HeadOptions, HeadOutcome};
        Ok(match bridge_play(app_id, HeadOptions { without_steam })? {
            HeadOutcome::Started { .. } => BridgeOutcome::Started,
            HeadOutcome::NotStarted => BridgeOutcome::NotStarted,
            HeadOutcome::NeedsSteam => BridgeOutcome::NeedsSteam,
        })
    }
}

/// Whether a flight id is one this crate adopted ([`Flights::adopt_guard`]) for (`runner`, `app_id`) and
/// the table still holds. Production: `prod::FunnelFlights`.
///
/// [`Flights::adopt_guard`]: crate::ports::Flights::adopt_guard
pub trait AdoptedFlights: Send + Sync + 'static {
    fn is_adopted(&self, flight_id: &str, runner: &str, app_id: &str) -> bool;
}

/// What a Play reads beyond the [`LaunchCtx`]. The shell builds one per boot (90.2-20) over the same
/// `Enricher` and `RouteHost` the other ops use; `adopted` is the same `FunnelFlights` as `ctx.flights`.
#[derive(Clone)]
pub struct PlayHost {
    pub enricher: Arc<Enricher>,
    pub route: Arc<RouteHost>,
    pub terminals: Arc<dyn PlayTerminals>,
    pub adopted: Arc<dyn AdoptedFlights>,
}

// ---------------------------------------------------------------------------------------------
// The answer
// ---------------------------------------------------------------------------------------------

/// What the TS bridge branch runs with a handed-on flight.
#[derive(Clone, Debug, PartialEq)]
pub enum Handoff {
    /// `launchBridgeRoute` for the bridge route (the only [`LaunchRoute`] handed on: the bottled-Steam and
    /// CrossOver-required hand-offs ended in 96.3, D-04, and 96.3-04 removed the wire arms that could name them): the bridge
    /// update gate then `launchBridgeGame`. The fields are [`LaunchRoute::Bridge`]'s.
    Bridge {
        /// The bottle that holds the game's bits.
        bottle: String,
        /// The bridge failed earlier this session but its bits live in `bottle`: retry the bridge, never bottled Steam.
        retry_after_failure: bool,
    },
    /// The bridge arm of "Launch without Steam" (90.2-12's `DirectLaunchOutcome::Bridge`): the TS bridge
    /// verdict over `input`, then `launchBridgeGame({ withoutSteam })`. `once` is the refused-restart
    /// notice's one-shot: a verdict that does not apply answers `false` and launches nothing (no Steam
    /// fallback, T-81-24).
    WithoutSteam { input: BridgeHandoff, once: bool },
}

impl Handoff {
    /// The wire `route`.
    pub fn to_json(&self) -> Value {
        match self {
            Handoff::Bridge {
                bottle,
                retry_after_failure,
            } => json!({
                "kind": "bridge",
                "bottle": bottle,
                "retryAfterFailure": retry_after_failure,
            }),
            Handoff::WithoutSteam { input, once } => json!({
                "kind": "bridge-without-steam",
                "input": input.to_json(),
                "once": once,
            }),
        }
    }
}

/// The launch route as the `steamlaunch_launch_route` read answers it: every kind `route::launch_route` can answer. This is
/// not the hand-off wire ([`Handoff::to_json`]), which names the bridge route only.
pub fn launch_route_json(route: &LaunchRoute) -> Value {
    match route {
        LaunchRoute::Native => json!({ "kind": "native" }),
        LaunchRoute::BottleMonitorLive { phase } => {
            json!({ "kind": "bottle-monitor-live", "phase": phase })
        }
        LaunchRoute::Bridge {
            bottle,
            retry_after_failure,
        } => json!({
            "kind": "bridge",
            "bottle": bottle,
            "retryAfterFailure": retry_after_failure,
        }),
        LaunchRoute::BottleSetupRequired => json!({ "kind": "bottle-setup-required" }),
        LaunchRoute::BottledSteam => json!({ "kind": "bottled-steam" }),
        LaunchRoute::CrossoverRequired { preflight } => {
            json!({ "kind": "crossover-required", "preflight": preflight })
        }
    }
}

/// The route's wire kind, for the launch line (a name only: no bottle, phase or pre-flight detail).
fn route_kind(route: &LaunchRoute) -> &'static str {
    match route {
        LaunchRoute::Native => "native",
        LaunchRoute::BottleMonitorLive { .. } => "bottle-monitor-live",
        LaunchRoute::Bridge { .. } => "bridge",
        LaunchRoute::BottleSetupRequired => "bottle-setup-required",
        LaunchRoute::BottledSteam => "bottled-steam",
        LaunchRoute::CrossoverRequired { .. } => "crossover-required",
    }
}

/// What a Play answered.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayAnswer {
    /// The launch's own result (`true`: started or already live), or the value a joined leader settled.
    Done(bool),
    /// The flight was handed to the TS bridge branch, which ends `flight_id` (a table id) through
    /// `launch_flight_end`. No update prompt rides on it (ruling 8 parity).
    Handoff { handoff: Handoff, flight_id: String },
}

impl PlayAnswer {
    /// The wire answer: the boolean, or `{ route, flightId }`.
    pub fn to_json(&self) -> Value {
        match self {
            PlayAnswer::Done(launched) => json!(launched),
            PlayAnswer::Handoff { handoff, flight_id } => {
                json!({ "route": handoff.to_json(), "flightId": flight_id })
            }
        }
    }
}

/// What the lead's body decided.
enum Ran {
    Done(bool),
}

/// How a Play entered the Steam flight.
enum Entered {
    /// It leads, with this flight id.
    Lead(String),
    /// It joined a launch, which settled this value.
    Answered(Value),
}

/// The lead's body: a Play dispatch or the one-shot without Steam.
type Body = fn(&LaunchCtx, &PlayHost, &str) -> Result<Ran, String>;

// ---------------------------------------------------------------------------------------------
// Play
// ---------------------------------------------------------------------------------------------

/// `dispatchSteamLaunch`: one press of Play for `app_id`. Enters the Steam flight before anything else;
/// the leader runs the dispatch and settles the flight with its boolean (or hands it to the TS bridge
/// branch), a joiner answers the leader's result.
///
/// `flight_id` is the late-Steam-DRM fallback's (see the module doc): an adopted flight of this app the
/// TS bridge arm still holds. The Steam launch then runs inside that flight without entering it, and the
/// TS ends the flight and writes the recent game. An id that is not a live adopted flight of `app_id` is
/// refused ([`NOT_ADOPTED`]) with nothing run; it never falls back to a fresh enter.
pub fn play(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    flight_id: Option<&str>,
) -> Result<PlayAnswer, String> {
    let entered = match flight_id {
        None => enter_steam_flight(ctx, app_id)?,
        Some(flight_id) => return play_in_adopted_flight(ctx, host, app_id, flight_id),
    };
    match entered {
        Entered::Lead(flight_id) => lead(ctx, host, app_id, &flight_id, run_dispatch),
        Entered::Answered(answer) => Ok(joined(app_id, answer)),
    }
}

/// `dispatchSteamLaunchWithoutSteamOnce` (Phase 81 D-05): the refused-restart notice's one-shot "Launch
/// without Steam". It shares the Steam flight with Play (a second press joins and is told once), and a
/// press during Restart Steam now waits it out first. The leader re-derives the direct-launch verdict at
/// click time (T-81-24): a game that does not qualify answers `false` and nothing is launched, with no
/// Steam fallback. A qualifying one launches once through `direct::launch_without_steam` (the Mac-native
/// launch), and a bridge install hands the flight to the TS bridge arm (`once: true`). The per-game
/// setting is never changed here (D-06).
pub fn launch_without_steam_once(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
) -> Result<PlayAnswer, String> {
    match enter_steam_flight(ctx, app_id)? {
        Entered::Lead(flight_id) => lead(ctx, host, app_id, &flight_id, once_without_steam),
        Entered::Answered(answer) => Ok(joined(app_id, answer)),
    }
}

/// The one-shot's body: the verdict, the launch, then the recent game after a launch.
fn once_without_steam(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    let ran = match host.terminals.direct_verdict(ctx, app_id) {
        DirectLaunchVerdict::Answered(Verdict::No(reason)) => {
            log::info!(
                "dispatchSteamLaunchWithoutSteamOnce: appId {app_id} does not qualify for a direct launch ({}); nothing launched",
                reason.as_str()
            );
            Ran::Done(false)
        }
        // 97.3-08: a bridge install runs the head in process with the verdict's launch arguments. A late Steam DRM
        // finding launches nothing: the one-shot never falls back to a Steam launch (T-81-24, T-97.3-19).
        DirectLaunchVerdict::Answered(Verdict::Applies {
            kind: DirectLaunchKind::Bridge,
            launch,
            ..
        }) => {
            log::info!(
                "SteamGame: launching appId {app_id} without Steam (one-shot): bridge install"
            );
            match host
                .terminals
                .bridge_launch(ctx, app_id, Some(launch.args))?
            {
                BridgeOutcome::Started => Ran::Done(true),
                BridgeOutcome::NotStarted => Ran::Done(false),
                BridgeOutcome::NeedsSteam => {
                    log::warn!(
                        "launch without Steam skipped for appId {app_id} (late Steam DRM); the one-shot launches nothing"
                    );
                    Ran::Done(false)
                }
            }
        }
        DirectLaunchVerdict::Answered(Verdict::Applies { .. }) => {
            log::info!("SteamGame: launching appId {app_id} without Steam (one-shot)");
            match host.terminals.launch_without_steam(ctx, app_id) {
                DirectLaunchOutcome::Started => Ran::Done(true),
                DirectLaunchOutcome::NotStarted => Ran::Done(false),
                // The TS `launchWithoutSteam` ran the normal Steam launch when the qualifying verdict
                // had no launch binary by the time it launched; kept as it was (D-18).
                DirectLaunchOutcome::ViaSteam { reason } => {
                    log::info!(
                        "SteamGame: appId {app_id}: one-shot launch without Steam fell back to the Steam launch ({reason})"
                    );
                    launch(ctx, host, app_id)?
                }
                DirectLaunchOutcome::Bridge { args } => one_shot_bridge(ctx, host, app_id, args)?,
            }
        }
        // Never produced since 97.3-08.
        DirectLaunchVerdict::Bridge(_) => Ran::Done(false),
    };
    if matches!(ran, Ran::Done(true)) {
        add_recent(ctx, app_id);
    }
    Ok(ran)
}

/// A bridge launch the one-shot's `launch_without_steam` answered: the head, no Steam fallback.
fn one_shot_bridge(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    args: Vec<String>,
) -> Result<Ran, String> {
    Ok(
        match host.terminals.bridge_launch(ctx, app_id, Some(args))? {
            BridgeOutcome::Started => Ran::Done(true),
            BridgeOutcome::NotStarted | BridgeOutcome::NeedsSteam => Ran::Done(false),
        },
    )
}

/// The late-Steam-DRM fallback: the Steam launch inside a flight the TS bridge arm holds.
fn play_in_adopted_flight(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    flight_id: &str,
) -> Result<PlayAnswer, String> {
    if !host.adopted.is_adopted(flight_id, STEAM_RUNNER, app_id) {
        log::warn!(
            "dispatchSteamLaunch: appId {app_id}: refused a fallback launch for a flight that is not an adopted flight of this app"
        );
        return Err(NOT_ADOPTED.to_string());
    }
    let _work = ctx.register(PLAY_REGISTRANT);
    Ok(match launch(ctx, host, app_id)? {
        Ran::Done(launched) => PlayAnswer::Done(launched),
    })
}

/// `enterSteamFlight`: leads or joins the Steam flight for `app_id`. A first-round joiner is told once
/// that the game is already starting. A join that answers the restart's value enters again, silently.
fn enter_steam_flight(ctx: &LaunchCtx, app_id: &str) -> Result<Entered, String> {
    let mut first_round = true;
    loop {
        if ctx.shutting_down() {
            return Err(flight_error(app_id, "the app is shutting down (shutdown)"));
        }
        let join_id = match ctx.flights.begin(STEAM_RUNNER, app_id)? {
            FlightBegin::Lead(flight_id) => return Ok(Entered::Lead(flight_id)),
            FlightBegin::Join(join_id) => join_id,
        };
        if first_round {
            notify_already_launching(ctx, app_id);
        }
        let answer = match ctx.flights.wait(&join_id) {
            Ok(Value::String(word)) if word == ABANDONED => {
                return Err(flight_error(
                    app_id,
                    "the leader ended without a result (abandoned)",
                ))
            }
            Ok(answer) => answer,
            Err(reason) if reason == ABANDONED => {
                return Err(flight_error(
                    app_id,
                    "the leader ended without a result (abandoned)",
                ))
            }
            Err(reason) if reason.contains(SHUTDOWN) => {
                return Err(flight_error(app_id, "the app is shutting down (shutdown)"))
            }
            Err(reason) => return Err(reason),
        };
        if is_only_true_member(&answer, "rejected") {
            return Err(flight_error(
                app_id,
                "the leader's launch rejected (rejected)",
            ));
        }
        if answer != adoption::restart_flight_value() {
            return Ok(Entered::Answered(answer));
        }
        log::info!(
            "dispatchSteamLaunch: appId {app_id} waited out a Restart Steam now; entering the Steam flight for its own launch (quick 261128-dtg)"
        );
        first_round = false;
    }
}

/// The joiner's error, in `launchrust/flights.ts`'s words.
fn flight_error(app_id: &str, what: &str) -> String {
    format!("launch single flight {STEAM_RUNNER}:{app_id}: {what}")
}

/// A one-member object whose member is `true` (`isRejectedMarker`).
fn is_only_true_member(value: &Value, member: &str) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.get(member) == Some(&Value::Bool(true)))
}

/// A joiner's answer: the leader's boolean. The TS handed any other value through as it was, which its
/// callers read as falsy for `null`; anything not `true` answers `false` here.
fn joined(app_id: &str, answer: Value) -> PlayAnswer {
    match answer {
        Value::Bool(launched) => PlayAnswer::Done(launched),
        other => {
            log::warn!(
                "dispatchSteamLaunch: appId {app_id}: the joined leader settled a non-boolean ({}); answering false",
                if other.is_null() { "null" } else { "a value" }
            );
            PlayAnswer::Done(false)
        }
    }
}

/// `notifyAlreadyLaunching`: one OS notice with the library title and the catalog's
/// `alreadyLaunching` text. Never fails the joiner.
fn notify_already_launching(ctx: &LaunchCtx, app_id: &str) {
    log::info!(
        "dispatchSteamLaunch: appId {app_id} launch already in progress; joining it (WR-03)"
    );
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let body = ctx.catalog.t(
        ALREADY_LAUNCHING_KEY,
        ALREADY_LAUNCHING_DEFAULT,
        &Map::new(),
    );
    if let Err(reason) = ctx.notifier.show(&title, &body) {
        log::warn!("dispatchSteamLaunch: already-launching notice failed: {reason}");
    }
}

/// Runs `body` as the flight's leader and settles the flight with its result: the boolean, the rejected
/// marker when it failed, or, for a hand-off, the flight adopted for the TS bridge branch (an adopt that
/// fails settles the flight rejected and fails the Play, so no flight is left open).
fn lead(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    flight_id: &str,
    body: Body,
) -> Result<PlayAnswer, String> {
    let _work = ctx.register(PLAY_REGISTRANT);
    // WR-01: a panic in `body` (or anywhere below) unwinds through this guard, which settles the flight
    // rejected so later Plays do not join a flight that never settles. Every normal path disarms it.
    let mut unwind_guard = EndOnDrop::new(ctx.flights.as_ref(), flight_id, rejected_marker());
    let end = |result: Value| {
        if !ctx.flights.end(flight_id, result) {
            log::warn!("dispatchSteamLaunch: appId {app_id}: the Steam flight could not be ended");
        }
    };
    let answer = match body(ctx, host, app_id) {
        Ok(Ran::Done(launched)) => {
            end(json!(launched));
            Ok(PlayAnswer::Done(launched))
        }
        Err(reason) => {
            end(rejected_marker());
            Err(reason)
        }
    };
    unwind_guard.disarm();
    answer
}

/// `runDispatch`: the per-game `launchWithoutSteam` setting picks the launch (unreadable settings count
/// as off, D-06: the one decision point), and a launch that started goes first in the recent games. A
/// hand-off's recent game is the TS bridge branch's.
fn run_dispatch(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    let ran = if ctx.store.launch_without_steam(app_id) {
        without_steam(ctx, host, app_id)?
    } else {
        launch(ctx, host, app_id)?
    };
    if matches!(ran, Ran::Done(true)) {
        add_recent(ctx, app_id);
    }
    Ok(ran)
}

/// `launchWithoutSteam` as Play's setting branch (90.2-12's outcome mapping): started answers true,
/// not started false, nothing to launch without Steam runs the normal Steam launch, and a bridge
/// install runs the bridge head in process (97.3-08) with the verdict's launch arguments. A bridge verdict
/// that does not apply is `ViaSteam`: the normal Play inside this flight; so is a Steam DRM the head finds late.
fn without_steam(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    log::info!("SteamGame: launching appId {app_id} without Steam (per-game setting)");
    Ok(match host.terminals.launch_without_steam(ctx, app_id) {
        DirectLaunchOutcome::Started => Ran::Done(true),
        DirectLaunchOutcome::NotStarted => Ran::Done(false),
        DirectLaunchOutcome::ViaSteam { reason } => {
            log::info!(
                "SteamGame: appId {app_id}: launch without Steam fell back to the Steam launch ({reason})"
            );
            return launch(ctx, host, app_id);
        }
        DirectLaunchOutcome::Bridge { args } => {
            match host.terminals.bridge_launch(ctx, app_id, Some(args))? {
                BridgeOutcome::Started => Ran::Done(true),
                BridgeOutcome::NotStarted => Ran::Done(false),
                BridgeOutcome::NeedsSteam => {
                    log::warn!(
                        "launch without Steam skipped for appId {app_id} (late Steam DRM); using the normal Steam launch"
                    );
                    return launch(ctx, host, app_id);
                }
            }
        }
    })
}

/// `SteamGame.launch()`: the auth trigger, the stale-verdict clear and the platform capture, then the
/// route. A failed CrossOver pre-flight read fails the launch (the TS rejected).
fn launch(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    // quick-260817-d61: Play is a deliberate Steam action (the keyring deferral gate opens).
    if let Err(reason) = ctx.auth.note(USER_PLAY_TRIGGER) {
        log::warn!("SteamGame: appId {app_id}: noting the user-play auth trigger failed: {reason}");
    }
    // D-51-07: before any routing decision reads the persisted verdict.
    route::clear_stale_bridge_verdict(ctx, app_id);
    host.enricher.ensure_platforms_captured(ctx, app_id);
    let routed = route::launch_route(ctx, &host.route, app_id)?;
    if !matches!(routed, LaunchRoute::Native) {
        // The native route logs its own `steam://` line.
        log::info!(
            "SteamGame: launching appId {app_id} via the {} route",
            route_kind(&routed)
        );
    }
    Ok(match routed {
        LaunchRoute::Native => native(ctx, host, app_id)?,
        // quick/261024-gvu: a live bottle or bridge monitor keeps owning the status.
        LaunchRoute::BottleMonitorLive { .. } => Ran::Done(true),
        LaunchRoute::BottleSetupRequired => {
            ctx.frontend
                .emit(route::SETUP_CHANNEL, json!([{ "appName": app_id }]));
            Ran::Done(false)
        }
        // 96.3-03 (D-04): the bottled-Steam launch is Rust, inside this Play's own flight.
        LaunchRoute::BottledSteam => Ran::Done(host.terminals.bottled_steam(ctx, app_id)?),
        // `launchBridgeRoute`'s CrossOver notice, then the terminal `done` frame (`sendLaunchDone`): nothing launches.
        LaunchRoute::CrossoverRequired { preflight } => {
            host.terminals.crossover_required(ctx, app_id, &preflight);
            send_launch_done(ctx, app_id);
            Ran::Done(false)
        }
        // 97.3-08 (D-13): the bridge head runs in process inside this flight. The update gate ran in the router
        // before this Play (97.3-02), the live-session check is the route's `BottleMonitorLive` above, the
        // retry-after-failure line is the route's, and the recent game is `run_dispatch`'s after a started launch.
        LaunchRoute::Bridge { .. } => match host.terminals.bridge_launch(ctx, app_id, None)? {
            BridgeOutcome::Started => Ran::Done(true),
            BridgeOutcome::NotStarted => Ran::Done(false),
            BridgeOutcome::NeedsSteam => {
                log::warn!(
                    "SteamGame: appId {app_id}: the bridge head asked for Steam on a launch that did not ask to skip it; answering false"
                );
                Ran::Done(false)
            }
        },
    })
}

/// `sendLaunchDone`: the terminal `done` status frame and its app-runtime bus event, as the launch watch sends it
/// (`sendGameStatusUpdate(..., runner: 'steam', status: 'done')`).
fn send_launch_done(ctx: &LaunchCtx, app_id: &str) {
    let payload = json!({ "appName": app_id, "runner": "steam", "status": "done" });
    ctx.frontend.emit(
        crate::stop::GAME_STATUS_UPDATE,
        Value::Array(vec![payload.clone()]),
    );
    ctx.frontend.bus(crate::stop::GAME_STATUS_UPDATE, payload);
}

/// The native route: the per-OS URL, the adoption gate, the background open and the watch. No update
/// prompt (ruling 8: the TS native path never asked one).
fn native(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    let Some(url) = protocol_url(ctx.platform, app_id) else {
        return Ok(Ran::Done(false));
    };
    log::info!("SteamGame: launching appId {app_id} via {url}");
    // Phase 81 D-14: an install the running Steam never adopted restarts Steam once first.
    match host.terminals.adoption_gate(ctx, app_id)? {
        PlayGate::Launched => return Ok(Ran::Done(true)),
        PlayGate::OpenedSteam | PlayGate::Refused => return Ok(Ran::Done(false)),
        PlayGate::Proceed => {}
    }
    open_in_background(ctx, &url);
    // The launch answers only once the watch has decided on `launching` (quick 261119-p3z).
    host.terminals.launch_watch(ctx, app_id);
    Ok(Ran::Done(true))
}

/// `buildSteamProtocolUrl(isWindows ? 'launch' : 'rungameid', appId)`: Windows takes
/// `steam://launch/<id>/Dialog` (no "Starting game" window, quick 261029-i1n), macOS and Linux
/// `steam://rungameid/<id>`. `None` for an appId that is not a u32 written in at most ten decimal digits
/// ([`route::u32_app_id`], T-03-01, T-90.2-38): every variable byte of the URL is a digit.
pub fn protocol_url(platform: &str, app_id: &str) -> Option<String> {
    if !route::u32_app_id(app_id) {
        log::warn!(
            "SteamGame: rejected non-numeric appId {:?} — not constructing steam:// URL (T-03-01)",
            app_id.chars().take(32).collect::<String>()
        );
        return None;
    }
    Some(if platform == "win32" {
        format!("steam://launch/{app_id}/Dialog")
    } else {
        format!("steam://rungameid/{app_id}")
    })
}

/// `openExternal(url, { activate: false })`: macOS spawns a detached `/usr/bin/open -g <url>` helper
/// (Steam is not brought forward), the other hosts hand the URL to the Rust opener. Fire and forget, as
/// the TS was: a failure is logged and never fails the launch.
fn open_in_background(ctx: &LaunchCtx, url: &str) {
    if ctx.platform == "darwin" {
        let out = ctx.spawner.spawn(SpawnRequest::helper_detached(
            OPEN_LABEL,
            vec![MAC_OPENER.to_string(), "-g".to_string(), url.to_string()],
        ));
        if !out.stderr.is_empty() {
            log::warn!("[host] openExternal: background open failed");
        }
        return;
    }
    if let Err(reason) = ctx.opener.open(url) {
        log::warn!("[host] openExternal: could not open a steam: URL: {reason}");
    }
}

/// `addRecentGame(deps, game.getGameInfo())`: `{appName, title, runner}` from the library entry, each
/// member only when the entry has it (`{}` for a game the library does not hold). Bookkeeping: a
/// failure is logged and never turns a launch into a failure.
fn add_recent(ctx: &LaunchCtx, app_id: &str) {
    let mut args = Map::new();
    if let Some(entry) = ctx.owner.entry(app_id) {
        for (key, member) in [
            ("appName", "app_name"),
            ("title", "title"),
            ("runner", "runner"),
        ] {
            if let Some(value) = entry.get(member).filter(|v| !v.is_null()) {
                args.insert(key.to_string(), value.clone());
            }
        }
    }
    if let Err(reason) = ctx.recent.add(Value::Object(args)) {
        log::warn!("dispatchSteamLaunch: addRecentGame failed: {reason}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_protocol_url_is_per_os_and_digits_only() {
        assert_eq!(
            protocol_url("darwin", "900200").as_deref(),
            Some("steam://rungameid/900200")
        );
        assert_eq!(
            protocol_url("linux", "900200").as_deref(),
            Some("steam://rungameid/900200")
        );
        assert_eq!(
            protocol_url("win32", "900200").as_deref(),
            Some("steam://launch/900200/Dialog")
        );
        for bad in [
            "",
            "not-numeric",
            "12 3",
            "1/2",
            "-1",
            "99999999999",
            "4294967296",
        ] {
            assert_eq!(protocol_url("darwin", bad), None, "{bad}");
        }
    }

    /// 96.3-04: the hand-off wire names the bridge route and "without Steam" only; the launch-route read still names
    /// every route kind `route::launch_route` answers.
    #[test]
    fn the_hand_off_wire_names_the_bridge_only_and_the_route_read_names_every_kind() {
        let bridge = Handoff::Bridge {
            bottle: "Bottle One".to_string(),
            retry_after_failure: true,
        };
        assert_eq!(
            bridge.to_json(),
            json!({ "kind": "bridge", "bottle": "Bottle One", "retryAfterFailure": true })
        );
        // The read of the same route is the same text, so the TS parses one shape for both.
        assert_eq!(
            launch_route_json(&LaunchRoute::Bridge {
                bottle: "Bottle One".to_string(),
                retry_after_failure: true,
            }),
            bridge.to_json()
        );
        let preflight = json!({ "kind": "missing", "detail": "x" });
        let read_kinds: Vec<Value> = [
            LaunchRoute::Native,
            LaunchRoute::BottleMonitorLive {
                phase: "running".to_string(),
            },
            LaunchRoute::BottleSetupRequired,
            LaunchRoute::BottledSteam,
            LaunchRoute::CrossoverRequired {
                preflight: preflight.clone(),
            },
        ]
        .iter()
        .map(|r| launch_route_json(r)["kind"].clone())
        .collect();
        assert_eq!(
            read_kinds,
            vec![
                json!("native"),
                json!("bottle-monitor-live"),
                json!("bottle-setup-required"),
                json!("bottled-steam"),
                json!("crossover-required"),
            ]
        );
        // No hand-off names a route Play runs itself.
        let handed = [
            bridge.to_json(),
            Handoff::WithoutSteam {
                input: BridgeHandoff {
                    app_id: "1".to_string(),
                    host: "darwin".to_string(),
                    install_path: "/x".to_string(),
                    buildid: "1".to_string(),
                },
                once: false,
            }
            .to_json(),
        ];
        for wire in handed {
            let kind = wire["kind"].as_str().unwrap_or_default();
            assert!(
                kind == "bridge" || kind == "bridge-without-steam",
                "a hand-off named {kind}"
            );
        }
    }
}
