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
//! The bridge (97.3-08, D-13): a bridge route, and the bridge arm of "Launch without Steam", run the bridge head in
//! process inside this Play's own flight; `BottledSteam` runs the Rust bottled launch and `CrossoverRequired` shows the
//! CrossOver dialog, sends the `done` frame and answers `false`. Every Play answers one boolean; the flight id never
//! leaves Rust (97.3-10 retired the hand-off wire, flight adoption and `launch_flight_end`). The launch-route READ
//! ([`launch_route_json`], the `steamlaunch_launch_route` op) still answers every route kind.
//!
//! The without-Steam branch of a Play runs the adoption step first (90.5-14, G-90.5-1) when the game can call
//! back into Steam (a Mac-native verdict with warning `steam-api`), a pending adoption exists and Steam is
//! running; the refused-restart one-shot does not.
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
    self, DirectHost, DirectLaunchKind, DirectLaunchOutcome, DirectLaunchVerdict, Verdict, Warning,
};
use crate::enrich::Enricher;
use crate::ports::{EndOnDrop, FlightBegin, LaunchCtx, SpawnOutput, SpawnRequest};
use crate::route::{self, LaunchRoute, RouteHost};
use crate::steam_log::{self, SteamLaunchLog};
use crate::user_args;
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
/// What a leader whose launch failed settles its flight with, so its joiners (Rust or TS) reject
/// (`launchrust/flights.ts`'s `REJECTED_MARKER`).
pub fn rejected_marker() -> Value {
    json!({ "rejected": true })
}

/// What a leader whose launch failed with a known reason settles its flight with: the rejected marker
/// carrying that reason, so a joiner fails with the leader's own message (90.5-06 todo 23). An unwinding
/// leader has no reason and settles with [`rejected_marker`].
pub fn rejected_with(reason: &str) -> Value {
    json!({ "rejected": true, "error": reason })
}

// ---------------------------------------------------------------------------------------------
// The terminals and the host
// ---------------------------------------------------------------------------------------------

/// The hand-offs a Play reaches. The production impl is [`RustTerminals`]; the `launch` golden replay
/// stubs them exactly where the TS oracle did.
pub trait PlayTerminals: Send + Sync + 'static {
    /// `gatePlayOnAdoption`. A `Launched` gate has already started the launch watch.
    fn adoption_gate(&self, ctx: &LaunchCtx, app_id: &str) -> Result<PlayGate, String>;
    /// The adoption step of a launch without Steam (90.5-14, G-90.5-1): the gate when a pending adoption, a
    /// game that can call back into Steam and a running Steam all hold, `Proceed` otherwise. The default
    /// means "nothing pending", which is why the recorded golden stubs need no change.
    fn adoption_gate_without_steam(
        &self,
        _ctx: &LaunchCtx,
        _app_id: &str,
    ) -> Result<PlayGate, String> {
        Ok(PlayGate::Proceed)
    }
    /// `watchSteamLaunch`: starts the per-launch watch and returns once it decided on `launching`. Never
    /// fails a launch. `log` is the mark on Steam's game log (macOS only), which the caller takes with
    /// [`steam_log::begin`] before it asks Steam for the game: the `steam://` URL, or the adoption gate's
    /// own relaunch. A mark taken later can come after Steam's launch line.
    fn launch_watch(&self, ctx: &LaunchCtx, app_id: &str, log: Option<SteamLaunchLog>);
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
        // Before the gate: its own relaunch starts the game.
        let log = steam_log::begin(ctx.files.as_ref(), &ctx.paths.home, ctx.platform, app_id);
        let gate = adoption::play_gate(ctx, &self.adoption, app_id, &applies);
        if gate == PlayGate::Launched {
            // `gatePlayOnAdoption` watched the relaunch itself before it answered `launched`.
            self.launch_watch(ctx, app_id, log);
        }
        Ok(gate)
    }

    fn adoption_gate_without_steam(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
    ) -> Result<PlayGate, String> {
        gate_without_steam(
            || adoption::read_pending(ctx, app_id).is_some(),
            || direct::direct_launch_verdict(ctx, &self.direct, app_id),
            || {
                adoption::probe_steam_pid(ctx, &self.adoption)
                    .ok()
                    .flatten()
                    .is_some()
            },
            // Starts the launch watch itself on `Launched`; no second one is started here.
            || self.adoption_gate(ctx, app_id),
        )
    }

    fn launch_watch(&self, ctx: &LaunchCtx, app_id: &str, log: Option<SteamLaunchLog>) {
        watch::start_watch(ctx, &self.watch, app_id, self.watch_options, log).wait_decided();
    }

    fn direct_verdict(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict {
        direct::direct_launch_verdict(ctx, &self.direct, app_id)
    }

    fn launch_without_steam(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome {
        direct::launch_without_steam(ctx, &self.direct, app_id)
    }

    fn bottled_steam(&self, ctx: &LaunchCtx, app_id: &str) -> Result<bool, String> {
        gamelib_steambridge::bottled::launch::play(app_id, &user_args::read_or_none(ctx, app_id))
    }

    fn crossover_required(&self, _ctx: &LaunchCtx, app_id: &str, preflight: &Value) {
        gamelib_steambridge::bottled::launch::notify_crossover_required(app_id, preflight);
    }

    fn bridge_launch(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        without_steam: Option<Vec<String>>,
    ) -> Result<BridgeOutcome, String> {
        use gamelib_steambridge::head::run::{bridge_play, HeadOptions, HeadOutcome};
        // A bridged launch ends whatever runs in the game's bottle. The normal Play's route has asked this already; a launch
        // without Steam comes here without a route.
        if let Some(phase) = gamelib_steambridge::session::adopt::live_phase(app_id) {
            log::info!(
                "SteamGame: appId {app_id} launch already {phase} — not dispatching another"
            );
            return Ok(BridgeOutcome::Started);
        }
        let opts = HeadOptions {
            without_steam,
            user_args: user_args::read_or_none(ctx, app_id),
        };
        Ok(match bridge_play(app_id, opts)? {
            HeadOutcome::Started { .. } => BridgeOutcome::Started,
            HeadOutcome::NotStarted => BridgeOutcome::NotStarted,
            HeadOutcome::NeedsSteam => BridgeOutcome::NeedsSteam,
        })
    }
}

/// Whether a launch without Steam must first run the adoption step (90.5-14, G-90.5-1): a pending adoption
/// record and a Mac-native verdict whose warning is `steam-api`. A game that loads the Steam API can ask
/// the running Steam to run it (`SteamAPI_RestartAppIfNecessary`), which is what opened Steam's
/// install-location window for WazHack when Steam had never read its new ACF. A warning of `none` never
/// touches Steam; `unknown` proceeds as before, because the gate's Steam restart is the invasive action
/// and is not taken on a guess; a bridge install never carries a pending record.
pub fn without_steam_needs_adoption(pending: bool, verdict: &DirectLaunchVerdict) -> bool {
    pending
        && matches!(
            verdict,
            DirectLaunchVerdict::Answered(Verdict::Applies {
                kind: DirectLaunchKind::MacNative,
                warning: Warning::SteamApi,
                ..
            })
        )
}

/// The adoption step of a launch without Steam, with each question asked lazily and in order: no pending
/// record means the verdict is never computed; a verdict that needs nothing means no probe; a stopped
/// Steam means no gate (the record is kept, G-90.4-2); otherwise the gate's own answer, an `Err` included.
pub fn gate_without_steam(
    pending: impl FnOnce() -> bool,
    verdict: impl FnOnce() -> DirectLaunchVerdict,
    steam_running: impl FnOnce() -> bool,
    gate: impl FnOnce() -> Result<PlayGate, String>,
) -> Result<PlayGate, String> {
    if !pending() {
        return Ok(PlayGate::Proceed);
    }
    if !without_steam_needs_adoption(true, &verdict()) {
        return Ok(PlayGate::Proceed);
    }
    if !steam_running() {
        return Ok(PlayGate::Proceed);
    }
    gate()
}

/// What a Play reads beyond the [`LaunchCtx`]. The shell builds one per boot (90.2-20) over the same
/// `Enricher` and `RouteHost` the other ops use.
#[derive(Clone)]
pub struct PlayHost {
    pub enricher: Arc<Enricher>,
    pub route: Arc<RouteHost>,
    pub terminals: Arc<dyn PlayTerminals>,
}

// ---------------------------------------------------------------------------------------------
// The route read
// ---------------------------------------------------------------------------------------------

/// The launch route as the `steamlaunch_launch_route` read answers it: every kind `route::launch_route` can answer. This is
/// the one wire shape of a route.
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
/// the leader runs the dispatch and settles the flight with its boolean, a joiner answers the leader's
/// result. The flight id never leaves this function.
pub fn play(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<bool, String> {
    match enter_steam_flight(ctx, app_id)? {
        Entered::Lead(flight_id) => lead(ctx, host, app_id, &flight_id, run_dispatch),
        Entered::Answered(answer) => Ok(joined(app_id, answer)),
    }
}

/// `dispatchSteamLaunchWithoutSteamOnce` (Phase 81 D-05): the refused-restart notice's one-shot "Launch
/// without Steam". It is not gated on a pending adoption on purpose (90.5-14): it is the user's explicit
/// choice after a refused Steam restart, and the setting is never changed there (D-06).
/// It shares the Steam flight with Play (a second press joins and is told once), and a
/// press during Restart Steam now waits it out first. The leader re-derives the direct-launch verdict at
/// click time (T-81-24): a game that does not qualify answers `false` and nothing is launched, with no
/// Steam fallback. A qualifying one launches once through `direct::launch_without_steam` (a Mac game, a
/// Windows game, a native Linux game or one under Proton), and a bridge install hands the flight to the TS bridge arm (`once: true`). The per-game
/// setting is never changed here (D-06).
pub fn launch_without_steam_once(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
) -> Result<bool, String> {
    match enter_steam_flight(ctx, app_id)? {
        Entered::Lead(flight_id) => lead(ctx, host, app_id, &flight_id, once_without_steam),
        Entered::Answered(answer) => Ok(joined(app_id, answer)),
    }
}

/// The one-shot's body: the verdict, the launch, then the recent game after a launch.
fn once_without_steam(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    if user_args::refused(ctx, app_id) {
        send_launch_done(ctx, app_id);
        return Ok(Ran::Done(false));
    }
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
        if is_rejected(&answer) {
            // The leader's own message when it settled with one (todo 23); the generic text otherwise.
            return Err(rejection_reason(&answer).unwrap_or_else(|| {
                flight_error(app_id, "the leader's launch rejected (rejected)")
            }));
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

/// The rejected marker (`isRejectedMarker`): an object whose `rejected` member is `true`, with no member
/// other than the optional `error` text [`rejected_with`] adds.
fn is_rejected(value: &Value) -> bool {
    value.as_object().is_some_and(|o| {
        o.get("rejected") == Some(&Value::Bool(true))
            && o.keys().all(|key| key == "rejected" || key == "error")
    })
}

/// The leader's own failure text a rejected flight carries, when it carries one.
fn rejection_reason(value: &Value) -> Option<String> {
    value.get("error")?.as_str().map(str::to_string)
}

/// A joiner's answer: the leader's boolean. The TS handed any other value through as it was, which its
/// callers read as falsy for `null`; anything not `true` answers `false` here.
fn joined(app_id: &str, answer: Value) -> bool {
    match answer {
        Value::Bool(launched) => launched,
        other => {
            log::warn!(
                "dispatchSteamLaunch: appId {app_id}: the joined leader settled a non-boolean ({}); answering false",
                if other.is_null() { "null" } else { "a value" }
            );
            false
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
/// marker when it failed.
fn lead(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    flight_id: &str,
    body: Body,
) -> Result<bool, String> {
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
            Ok(launched)
        }
        Err(reason) => {
            end(rejected_with(&reason));
            Err(reason)
        }
    };
    unwind_guard.disarm();
    answer
}

/// `runDispatch`: the per-game `launchWithoutSteam` setting picks the launch (unreadable settings count
/// as off, D-06: the one decision point), and a launch that started goes first in the recent games.
fn run_dispatch(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    if user_args::refused(ctx, app_id) {
        send_launch_done(ctx, app_id);
        return Ok(Ran::Done(false));
    }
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
/// that does not apply is `ViaSteam`: the normal Play inside this flight; so is a Steam DRM the head finds late. Both
/// fallbacks can run the bridge head, which is why the shell's update gate does not skip on the setting.
///
/// 90.5-14 (G-90.5-1): a game that can call back into Steam, with a pending adoption and a running Steam,
/// first runs the adoption step the normal Play runs ([`PlayTerminals::adoption_gate_without_steam`]), so
/// the running Steam knows the install before the game asks it to run it. The gate's answers map as the
/// native route maps them. The refused-restart one-shot ([`launch_without_steam_once`]) is not gated.
fn without_steam(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<Ran, String> {
    log::info!("SteamGame: launching appId {app_id} without Steam (per-game setting)");
    match host.terminals.adoption_gate_without_steam(ctx, app_id)? {
        PlayGate::Proceed => {}
        PlayGate::Launched => {
            log::info!(
                "SteamGame: appId {app_id}: launch without Steam met an unadopted install; the adoption step restarted Steam and launched the game through it"
            );
            return Ok(Ran::Done(true));
        }
        answer @ (PlayGate::OpenedSteam | PlayGate::Refused) => {
            log::info!(
                "SteamGame: appId {app_id}: launch without Steam met an unadopted install; the adoption step answered {}",
                answer.as_str()
            );
            return Ok(Ran::Done(false));
        }
    }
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
    let Some(bare_url) = protocol_url(ctx.platform, app_id) else {
        return Ok(Ran::Done(false));
    };
    // The bare URL only: the user's arguments are never logged.
    log::info!("SteamGame: launching appId {app_id} via {bare_url}");
    // Phase 81 D-14: an install the running Steam never adopted restarts Steam once first.
    match host.terminals.adoption_gate(ctx, app_id)? {
        PlayGate::Launched => return Ok(Ran::Done(true)),
        PlayGate::OpenedSteam | PlayGate::Refused => return Ok(Ran::Done(false)),
        PlayGate::Proceed => {}
    }
    let url = launch_url(bare_url, app_id, &user_args::read_or_none(ctx, app_id));
    // The mark goes before the open: the open can block while Steam already logs the launch.
    let log = steam_log::begin(ctx.files.as_ref(), &ctx.paths.home, ctx.platform, app_id);
    // 90.5-06 todo 21: an open that failed to start launches nothing, so no watch waits on it.
    if !open_in_background(ctx, &url) {
        send_launch_done(ctx, app_id);
        return Ok(Ran::Done(false));
    }
    // The launch answers only once the watch has decided on `launching` (quick 261119-p3z).
    host.terminals.launch_watch(ctx, app_id, log);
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

/// The start of a link that carries launch arguments.
const RUN_WITH_ARGS: &str = "steam://run/";

/// The link that launches `app_id` with the user's arguments (quick 261230-vqa): `bare_url` when there are none,
/// else `steam://run/<id>//<args>/`, the one form that takes them. `app_id` is the one `bare_url` was built from,
/// so it is digits, and the arguments are one encoded segment ([`user_args::url_segment`]).
pub(crate) fn launch_url(bare_url: String, app_id: &str, args: &[String]) -> String {
    if args.is_empty() {
        return bare_url;
    }
    format!("{RUN_WITH_ARGS}{app_id}//{}/", user_args::url_segment(args))
}

/// `openExternal(url, { activate: false })`: macOS spawns a detached `/usr/bin/open -g <url>` helper
/// (Steam is not brought forward, except for a link with launch arguments: Steam may ask the user to allow them, and
/// that question must not open behind GameLib), the other hosts hand the URL to the Rust opener. Answers whether the
/// open started: the TS fired and forgot, but a helper that cannot spawn or exits non-zero launched
/// nothing, so the launch must not report one (90.5-06 todo 21). A failure is logged, never with the URL.
pub(crate) fn open_in_background(ctx: &LaunchCtx, url: &str) -> bool {
    if ctx.platform == "darwin" {
        let mut argv = vec![MAC_OPENER.to_string()];
        if !url.starts_with(RUN_WITH_ARGS) {
            argv.push("-g".to_string());
        }
        argv.push(url.to_string());
        let out = ctx
            .spawner
            .spawn(SpawnRequest::helper_detached(OPEN_LABEL, argv));
        let started = background_open_started(&out);
        if !started {
            log::warn!("[host] openExternal: background open failed");
        }
        return started;
    }
    match ctx.opener.open(url) {
        Ok(_) => true,
        Err(reason) => {
            log::warn!("[host] openExternal: could not open a steam: URL: {reason}");
            false
        }
    }
}

/// Whether the detached `open -g` started. A non-zero `code` is a failed open even with an empty `stderr`;
/// no `code` with a non-empty `stderr` is the spawner's did-not-run shape; anything else (a zero exit, or a
/// helper still running at the spawner's start wait) started.
fn background_open_started(out: &SpawnOutput) -> bool {
    match out.code {
        Some(code) => code == 0,
        None => out.stderr.is_empty(),
    }
}

/// `addRecentGame(deps, game.getGameInfo())`: `{appName, title, runner}` from the library entry, each
/// member only when the entry has it. A game the library does not hold gets no recent entry at all (the
/// TypeScript wrote an empty one, 90.5-06 todo 22). Bookkeeping: a failure is logged and never turns a
/// launch into a failure.
fn add_recent(ctx: &LaunchCtx, app_id: &str) {
    let Some(entry) = ctx.owner.entry(app_id) else {
        log::debug!(
            "dispatchSteamLaunch: appId {app_id} is not in the library; no recent game written"
        );
        return;
    };
    let mut args = Map::new();
    for (key, member) in [
        ("appName", "app_name"),
        ("title", "title"),
        ("runner", "runner"),
    ] {
        if let Some(value) = entry.get(member).filter(|v| !v.is_null()) {
            args.insert(key.to_string(), value.clone());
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
    fn a_background_open_fails_on_a_spawn_failure_or_a_non_zero_exit() {
        let output = |code: Option<i32>, stderr: &str| SpawnOutput {
            code,
            stderr: stderr.to_string(),
            ..SpawnOutput::default()
        };
        assert!(!background_open_started(&output(
            None,
            "steamlaunch:spawn-failed"
        )));
        assert!(!background_open_started(&output(Some(1), "")));
        assert!(background_open_started(&output(Some(0), "")));
        assert!(background_open_started(&SpawnOutput::default()));
    }

    fn applies(kind: DirectLaunchKind, warning: Warning) -> DirectLaunchVerdict {
        DirectLaunchVerdict::Answered(Verdict::Applies {
            kind,
            warning,
            launch: direct::LaunchPlan::default(),
        })
    }

    #[test]
    fn without_steam_needs_adoption_only_for_a_pending_steam_api_mac_native_verdict() {
        use DirectLaunchKind::{Bridge, MacNative};
        let steam_api = applies(MacNative, Warning::SteamApi);
        assert!(without_steam_needs_adoption(true, &steam_api));
        // No pending record: never, whatever the verdict.
        assert!(!without_steam_needs_adoption(false, &steam_api));
        assert!(!without_steam_needs_adoption(
            false,
            &applies(MacNative, Warning::None)
        ));
        for verdict in [
            applies(MacNative, Warning::None),
            applies(MacNative, Warning::Unknown),
            applies(Bridge, Warning::SteamApi),
            DirectLaunchVerdict::Answered(Verdict::No(direct::Reason::SteamDrm)),
        ] {
            assert!(!without_steam_needs_adoption(true, &verdict), "{verdict:?}");
        }
    }

    #[test]
    fn gate_without_steam_asks_lazily_and_passes_the_gate_answer_through() {
        use std::cell::Cell;
        let steam_api = || applies(DirectLaunchKind::MacNative, Warning::SteamApi);
        // (pending, verdict needs it, steam running) -> (verdict calls, probe calls, gate calls)
        let run = |pending: bool,
                   verdict: DirectLaunchVerdict,
                   running: bool,
                   gate: Result<PlayGate, String>| {
            let (v, r, g) = (Cell::new(0), Cell::new(0), Cell::new(0));
            let answer = gate_without_steam(
                || pending,
                || {
                    v.set(v.get() + 1);
                    verdict
                },
                || {
                    r.set(r.get() + 1);
                    running
                },
                || {
                    g.set(g.get() + 1);
                    gate
                },
            );
            (answer, (v.get(), r.get(), g.get()))
        };
        // No pending record: nothing else is evaluated.
        let (answer, calls) = run(false, steam_api(), true, Ok(PlayGate::Refused));
        assert_eq!((answer, calls), (Ok(PlayGate::Proceed), (0, 0, 0)));
        // A verdict that needs nothing never probes Steam.
        let none = applies(DirectLaunchKind::MacNative, Warning::None);
        let (answer, calls) = run(true, none, true, Ok(PlayGate::Refused));
        assert_eq!((answer, calls), (Ok(PlayGate::Proceed), (1, 0, 0)));
        // A stopped Steam never runs the gate.
        let (answer, calls) = run(true, steam_api(), false, Ok(PlayGate::Refused));
        assert_eq!((answer, calls), (Ok(PlayGate::Proceed), (1, 1, 0)));
        // All three yes: the gate's own answer, an Err included.
        for gate in [
            Ok(PlayGate::Launched),
            Ok(PlayGate::OpenedSteam),
            Ok(PlayGate::Refused),
            Ok(PlayGate::Proceed),
            Err("gate failed".to_string()),
        ] {
            let (answer, calls) = run(true, steam_api(), true, gate.clone());
            assert_eq!((answer, calls), (gate, (1, 1, 1)));
        }
    }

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

    #[test]
    fn a_link_carries_the_users_arguments_and_is_unchanged_without_any() {
        let bare = || protocol_url("win32", "900200").expect("a url");
        assert_eq!(launch_url(bare(), "900200", &[]), bare());
        assert_eq!(
            launch_url(bare(), "900200", &["-a".to_string(), "b/c".to_string()]),
            "steam://run/900200//-a%20b%2Fc/"
        );
    }

    /// The launch-route read names every route kind `route::launch_route` answers.
    #[test]
    fn the_route_read_names_every_kind() {
        assert_eq!(
            launch_route_json(&LaunchRoute::Bridge {
                bottle: "Bottle One".to_string(),
                retry_after_failure: true,
            }),
            json!({ "kind": "bridge", "bottle": "Bottle One", "retryAfterFailure": true })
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
    }
}
