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
//! in flight whichever branch it took.
//!
//! The hand-offs a Play reaches (the adoption gate, the launch watch, the direct launch) go through
//! [`PlayTerminals`], whose production impl ([`RustTerminals`]) calls `adoption`, `watch` and `direct`.
//! They are the TS oracle's stubbed terminals (`steamLaunchPlay.oracle.test.ts`), so the `launch` golden
//! family replays this module whole.

use std::sync::Arc;

use serde_json::{json, Map, Value};

use crate::adoption::{self, AdoptionHost, PlayGate};
use crate::direct::{self, DirectHost, DirectLaunchOutcome, DirectLaunchVerdict, Verdict};
use crate::enrich::Enricher;
use crate::ports::{FlightBegin, LaunchCtx, SpawnRequest};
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
// The answer
// ---------------------------------------------------------------------------------------------

/// What a Play answered.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayAnswer {
    /// The launch's own result (`true`: started or already live), or the value a joined leader settled.
    Done(bool),
}

impl PlayAnswer {
    /// The wire answer: the boolean.
    pub fn to_json(&self) -> Value {
        match self {
            PlayAnswer::Done(launched) => json!(launched),
        }
    }
}

/// What the lead's body decided.
enum Ran {
    Done(bool),
}

// ---------------------------------------------------------------------------------------------
// Play
// ---------------------------------------------------------------------------------------------

/// `dispatchSteamLaunch`: one press of Play for `app_id`. Enters the Steam flight first; the leader runs
/// the dispatch and settles the flight with its boolean.
pub fn play(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Result<PlayAnswer, String> {
    match ctx.flights.begin(STEAM_RUNNER, app_id)? {
        FlightBegin::Lead(flight_id) => lead(ctx, host, app_id, &flight_id),
        FlightBegin::Join(join_id) => {
            let answer = ctx.flights.wait(&join_id)?;
            Ok(PlayAnswer::Done(answer == Value::Bool(true)))
        }
    }
}

/// Runs the dispatch as the flight's leader and settles the flight with its result.
fn lead(
    ctx: &LaunchCtx,
    host: &PlayHost,
    app_id: &str,
    flight_id: &str,
) -> Result<PlayAnswer, String> {
    let _work = ctx.register(PLAY_REGISTRANT);
    let Ran::Done(launched) = run_dispatch(ctx, host, app_id);
    if !ctx.flights.end(flight_id, json!(launched)) {
        log::warn!("dispatchSteamLaunch: appId {app_id}: the Steam flight could not be ended");
    }
    Ok(PlayAnswer::Done(launched))
}

/// `runDispatch`: the per-game `launchWithoutSteam` setting picks the launch (unreadable settings count
/// as off), and a launch that started goes first in the recent games.
fn run_dispatch(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Ran {
    let ran = if ctx.store.launch_without_steam(app_id) {
        without_steam(ctx, host, app_id)
    } else {
        launch(ctx, host, app_id)
    };
    if matches!(ran, Ran::Done(true)) {
        add_recent(ctx, app_id);
    }
    ran
}

/// `launchWithoutSteam` as Play's setting branch (90.2-12's outcome mapping).
fn without_steam(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Ran {
    match host.terminals.launch_without_steam(ctx, app_id) {
        DirectLaunchOutcome::Started => Ran::Done(true),
        DirectLaunchOutcome::NotStarted => Ran::Done(false),
        DirectLaunchOutcome::ViaSteam { .. } | DirectLaunchOutcome::Bridge(_) => {
            launch(ctx, host, app_id)
        }
    }
}

/// `SteamGame.launch()`: the auth trigger, the stale-verdict clear and the platform capture, then the
/// route.
fn launch(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Ran {
    // quick-260817-d61: Play is a deliberate Steam action (the keyring deferral gate opens).
    if let Err(reason) = ctx.auth.note(USER_PLAY_TRIGGER) {
        log::warn!("SteamGame: appId {app_id}: noting the user-play auth trigger failed: {reason}");
    }
    route::clear_stale_bridge_verdict(ctx, app_id);
    host.enricher.ensure_platforms_captured(ctx, app_id);
    match route::launch_route(ctx, &host.route, app_id) {
        Ok(LaunchRoute::Native) => native(ctx, host, app_id),
        _ => Ran::Done(false),
    }
}

/// The native route: the per-OS URL, the adoption gate, the background open and the watch.
fn native(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Ran {
    let Some(url) = protocol_url(ctx.platform, app_id) else {
        return Ran::Done(false);
    };
    log::info!("SteamGame: launching appId {app_id} via {url}");
    match host.terminals.adoption_gate(ctx, app_id) {
        Ok(PlayGate::Launched) => return Ran::Done(true),
        Ok(PlayGate::OpenedSteam | PlayGate::Refused) => return Ran::Done(false),
        Ok(PlayGate::Proceed) => {}
        Err(_) => return Ran::Done(false),
    }
    open_in_background(ctx, &url);
    // The launch answers only once the watch has decided on `launching` (quick 261119-p3z).
    host.terminals.launch_watch(ctx, app_id);
    Ran::Done(true)
}

/// `buildSteamProtocolUrl(isWindows ? 'launch' : 'rungameid', appId)`: Windows takes
/// `steam://launch/<id>/Dialog` (no "Starting game" window, quick 261029-i1n), macOS and Linux
/// `steam://rungameid/<id>`. `None` for an appId that is not a u32 written in decimal digits (T-03-01,
/// T-90.2-38): every variable byte of the URL is a digit.
pub fn protocol_url(platform: &str, app_id: &str) -> Option<String> {
    if !route::numeric_app_id(app_id) || app_id.parse::<u32>().is_err() {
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
        for bad in ["", "not-numeric", "12 3", "1/2", "-1", "99999999999"] {
            assert_eq!(protocol_url("darwin", bad), None, "{bad}");
        }
    }
}
