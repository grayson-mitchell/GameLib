//! The dead-wineserver watch of a live bridged session (96.2-04, STM-04; the TypeScript is the `watchSessionServer`
//! half of `bottleProcessMonitor.ts` and `bridgeServerWatch.ts`).
//!
//! A bridged game talks to its bottle's wineserver for everything it does. When that server is killed or crashes
//! mid-session the game exe keeps running headless, so the process monitor never sees the game go, and GameLib shows
//! it as running (and Mac Steam keeps announcing "playing") until the user presses Stop. The watch ends the session
//! itself: the monitor counts ticks, and when a server it learned has been gone long enough it runs the watch's gone
//! action, which reaps the bottle.
//!
//! **The split.** The monitor owns the ticks and the debounce ([`ServerState`], driven from the poll loop) and
//! knows nothing of Wine; a [`ServerWatch`] owns what is Wine's: how the server's pid is learned and what ending the
//! session means. The test rig's watch is a scripted [`ServerWatch`]; the production one is [`BridgeServerWatch`].
//!
//! **The production watch** ([`BridgeServerWatch`]) learns the server's pid with one `bottle::reap::reap(.., Observe)`
//! (which signals nothing) and takes it only when exactly one `wineserver` member with a pid above 1 is reported
//! ([`wine_server_pid_of`]: a prefix has one live server at a time, so two names a server that is only just ending). It
//! stamps that pid with its start time and records it on the session ([`PidKind::WineServer`]), which is what the quit
//! stop signals without spawning (96.2-13). Its gone action reaps the app's own per-game bottle with scope `all`, and
//! only while its session's generation is still current and not back in [`Phase::Launching`]: Stop, a superseding
//! launch, a wine rejection and the launch deadline each clear or replace the record first and end the bottle with
//! their own `wineserver -k`, so a server that went away under one of them is not a dead-server session. A watch exists
//! only for the app's own `GameLibSteamBridge-<appId>` bottle: a shared bottle holds other games' processes, which a
//! reap with scope `all` would end (T-96.2-08).
//!
//! **The launch-in-flight guard** is the registry's: a newer launch of the appId replaces the record, so this
//! generation is no longer current, and a record back in `Launching` is a launch preparing its bottle (its pre-flight
//! stops and starts servers). The TypeScript head's window before the Rust op (`launchInFlight` was true from the call
//! to the record) is the 96.2 plan-time decision Q1 seam: the Rust op is the whole launch, and its window opens with
//! `Registry::begin`, which supersedes at once.
//!
//! **Engine calls never run on a runtime thread, and not on `spawn_blocking` either.** `gamelib_engine::dispatch_sync`
//! answers `wrong-thread` wherever a tokio runtime is entered, and a `spawn_blocking` pool thread has the runtime
//! entered, so the plan's `spawn_blocking` (RESEARCH Pitfall 5) could never reach the production engine (96.1 CR-01, see
//! `bottle::settle`). The watch's two engine calls run on a plain OS thread of their own, one per call, each bounded by
//! the engine's own grace and each holding a `steambridge-server-reap` registrant while it runs.
//!
//! **What "gone" means.** Only a pid the watch positively learned is ever declared gone, and only by its absence from
//! the full process listing (every line's leading pid, parsed or not) on [`SERVER_GONE_CONFIRM_TICKS`] consecutive
//! ticks that each still matched a game process. A server it could not name, a failed lookup or a failed `ps` is
//! "nothing known", never "gone".

use std::collections::HashSet;
use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use serde_json::Value;

use super::registry::{Generation, Phase, PidKind, Registry, SessionPid};
use crate::bottle::reap::{reap, ReapReport, ReapScope};
use crate::ports::BridgeEngine;

/// How many consecutive ticks a learned wineserver pid must be missing from the listing, with a game process still
/// matched on each of them, before the server counts as gone. At the 1.5 s cadence that is at least 4.5 s of absence:
/// past Wine's own ~3 s idle shutdown and the probe and stop windows the launch path owns, which a live session
/// never sees.
pub const SERVER_GONE_CONFIRM_TICKS: u32 = 4;

/// While the server's pid is not yet known, ask for it on the first tick of a match and then every this many ticks.
pub const SERVER_LOOKUP_EVERY_TICKS: u32 = 3;

/// Give up identifying the server after this many answers that named no single wineserver; the watch stays off.
pub const SERVER_LOOKUP_MAX_ATTEMPTS: u32 = 12;

/// A live session's wineserver watch. Both members are the caller's, so the monitor stays free of any bottle or
/// Wine knowledge: it only counts ticks.
pub trait ServerWatch: Send + Sync + 'static {
    /// The pid of the session's wineserver as `ps` prints it, or `None` when it cannot be named (no server among the
    /// bottle's processes, more than one). Asked while a game process is matched and the pid is not known yet. `Err`
    /// carries a fixed word (a failed lookup is warned and retried). A pid that is answered must be the live
    /// server's. At most one lookup is in flight per monitor.
    fn lookup(&self) -> BoxFuture<Result<Option<String>, String>>;

    /// Called at most once per monitor, when the pid [`ServerWatch::lookup`] answered has been absent from the
    /// listing for [`SERVER_GONE_CONFIRM_TICKS`] consecutive ticks while a game process was still matched. `Err`
    /// is logged (the app only) and does not touch the poll loop. It must return promptly: the poll loop calls it.
    fn on_gone(&self, server_pid: &str) -> Result<(), String>;
}

/// What one tick of the watch asks the monitor to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ServerStep {
    /// Nothing this tick.
    Idle,
    /// Start one lookup (the watch has marked it in flight).
    Lookup,
    /// The lookup attempts are spent; the watch is off for this session. Carries the number of lookups made.
    GaveUp(u32),
    /// The learned pid has been absent long enough: run the gone action, once. Carries the pid.
    Gone(String),
}

/// What the watch has learned so far: the monitor's per-session bookkeeping (`ServerWatchState`).
#[derive(Debug, Default)]
pub(super) struct ServerState {
    /// The server's pid once a lookup has named it.
    pid: Option<String>,
    lookup_in_flight: bool,
    lookups: u32,
    ticks_since_lookup: u32,
    /// Consecutive ticks the pid has been missing from the listing.
    absent_ticks: u32,
    /// Fired, or given up: nothing more to do.
    done: bool,
}

impl ServerState {
    /// One tick, taken only while a game process is matched on it. `listed` is every pid the listing showed.
    pub(super) fn tick(&mut self, listed: &HashSet<String>) -> ServerStep {
        if self.done {
            return ServerStep::Idle;
        }
        let Some(pid) = self.pid.as_deref() else {
            if self.lookup_in_flight {
                return ServerStep::Idle;
            }
            if self.lookups > 0 {
                self.ticks_since_lookup += 1;
                if self.ticks_since_lookup < SERVER_LOOKUP_EVERY_TICKS {
                    return ServerStep::Idle;
                }
            }
            if self.lookups >= SERVER_LOOKUP_MAX_ATTEMPTS {
                self.done = true;
                return ServerStep::GaveUp(self.lookups);
            }
            self.lookups += 1;
            self.ticks_since_lookup = 0;
            self.lookup_in_flight = true;
            return ServerStep::Lookup;
        };
        if listed.contains(pid) {
            self.absent_ticks = 0;
            return ServerStep::Idle;
        }
        self.absent_ticks += 1;
        if self.absent_ticks < SERVER_GONE_CONFIRM_TICKS {
            return ServerStep::Idle;
        }
        self.done = true;
        ServerStep::Gone(pid.to_string())
    }

    /// A lookup ended: it is no longer in flight, and a pid it named is the one to watch.
    pub(super) fn lookup_finished(&mut self, learned: Option<String>) {
        self.lookup_in_flight = false;
        if let Some(pid) = learned {
            self.pid = Some(pid);
            self.absent_ticks = 0;
        }
    }
}

/// Every pid a `ps` listing shows, whatever its command column looks like: a missing pid is read as "gone", so a line
/// the match parser would drop must still count as present (`/^\s*(\d+)\b/` of the TypeScript `matchedProcesses`).
pub(super) fn listed_pids(listing: &str) -> HashSet<String> {
    listing
        .split('\n')
        .filter_map(|line| {
            let rest = line.trim_start();
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            // `\b` after the digits: the next character must not be a word character.
            let next = rest.as_bytes().get(digits).copied();
            let word = next.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
            (!word).then(|| rest[..digits].to_string())
        })
        .collect()
}

/// The registrant a watch's engine call holds while it runs.
const REAP_REGISTRANT: &str = "steambridge-server-reap";

/// The pid of the bottle's wineserver among the members `observe` reported, as `ps` prints it. `None` when there is no
/// server among them, or more than one (a pid learned from two names a server that is only just ending, and would be
/// declared gone while the real one runs), or the pid is not an integer above 1.
pub fn wine_server_pid_of(report: &ReapReport) -> Option<u32> {
    let mut servers = report
        .found
        .iter()
        .filter(|member| member.get("name").and_then(Value::as_str) == Some("wineserver"));
    let (Some(server), None) = (servers.next(), servers.next()) else {
        return None;
    };
    let pid = server.get("pid")?.as_u64()?;
    u32::try_from(pid).ok().filter(|pid| *pid > 1)
}

/// Runs `work` on a plain OS thread of its own and answers its result. The thread holds a registrant named `name` until
/// `work` returns. `Err` carries a fixed word when the thread could not start or was lost. The one way a session task
/// reaches the engine or a blocking pass: never `spawn_blocking`, whose pool thread has the runtime entered (96.1 CR-01).
pub(crate) fn off_runtime<T: Send + 'static>(
    shutdown: &Shutdown,
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> BoxFuture<Result<T, &'static str>> {
    let registrant = shutdown.register(name);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("steambridge-session-blocking".to_string())
        .spawn(move || {
            let out = work();
            // The registrant goes before the answer, so a caller that has the answer sees no registrant of this call.
            drop(registrant);
            let _ = tx.send(out);
        });
    Box::pin(async move {
        if spawned.is_err() {
            return Err("thread-start-failed");
        }
        rx.await.map_err(|_| "thread-lost")
    })
}

/// The dead-wineserver watch of one bridged launch's own session (`createBridgeServerWatch`).
pub struct BridgeServerWatch {
    engine: Arc<dyn BridgeEngine>,
    registry: Arc<Registry>,
    shutdown: Shutdown,
    app_id: String,
    generation: Generation,
    bottle_name: String,
}

impl BridgeServerWatch {
    /// The watch for `generation`'s session of `app_id`, or `None` for any bottle that is not exactly the app's own
    /// per-game bottle (`GameLibSteamBridge-<appId>`).
    pub fn new(
        engine: Arc<dyn BridgeEngine>,
        registry: Arc<Registry>,
        shutdown: Shutdown,
        app_id: &str,
        generation: Generation,
        bottle_name: &str,
    ) -> Option<Arc<BridgeServerWatch>> {
        let own = bridge_bottle_name_for(app_id)?;
        (own == bottle_name).then(|| {
            Arc::new(BridgeServerWatch {
                engine,
                registry,
                shutdown,
                app_id: app_id.to_string(),
                generation,
                bottle_name: own,
            })
        })
    }
}

/// `true` while `generation` is the session `app_id` holds and it is not preparing its bottle.
fn session_stands(registry: &Registry, app_id: &str, generation: Generation) -> bool {
    registry.is_current(app_id, generation) && registry.phase(app_id) != Some(Phase::Launching)
}

impl ServerWatch for BridgeServerWatch {
    fn lookup(&self) -> BoxFuture<Result<Option<String>, String>> {
        let engine = self.engine.clone();
        let bottle = self.bottle_name.clone();
        let run = off_runtime(&self.shutdown, REAP_REGISTRANT, move || {
            reap(&*engine, &bottle, ReapScope::Observe, None)
        });
        let registry = self.registry.clone();
        let (app_id, generation) = (self.app_id.clone(), self.generation);
        Box::pin(async move {
            let report = run.await.map_err(str::to_string)?;
            let Some(pid) = report.as_ref().and_then(wine_server_pid_of) else {
                return Ok(None);
            };
            // Stamped with its start time now, so the quit stop signals only the process that was seen. A server that
            // is already gone has no stamp and is not recorded, but is still the pid the watch counts.
            if let Some(stamp) = gamelib_proc::probe::start_time(pid) {
                registry.record_pid(
                    &app_id,
                    generation,
                    SessionPid {
                        kind: PidKind::WineServer,
                        pid: StampedPid { pid, stamp },
                    },
                );
            }
            Ok(Some(pid.to_string()))
        })
    }

    fn on_gone(&self, server_pid: &str) -> Result<(), String> {
        if !session_stands(&self.registry, &self.app_id, self.generation) {
            return Ok(());
        }
        log::info!(
            "Steam {}: the wineserver of the bottle (pid {server_pid}) is gone while the game's processes still run; a game with no server cannot render or save, so ending the session (reaping every Wine process of the bottle)",
            self.app_id
        );
        let engine = self.engine.clone();
        let bottle = self.bottle_name.clone();
        let (registry, app_id, generation) =
            (self.registry.clone(), self.app_id.clone(), self.generation);
        // Fire and forget: the answer is not read. The session is checked once more on the thread, so a Stop or a
        // newer launch that began in between is not reaped.
        drop(off_runtime(&self.shutdown, REAP_REGISTRANT, move || {
            if session_stands(&registry, &app_id, generation) {
                reap(&*engine, &bottle, ReapScope::All, None);
            }
        }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(pids: &[&str]) -> HashSet<String> {
        pids.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn the_constants_are_the_typescript_ones() {
        assert_eq!(SERVER_GONE_CONFIRM_TICKS, 4);
        assert_eq!(SERVER_LOOKUP_EVERY_TICKS, 3);
        assert_eq!(SERVER_LOOKUP_MAX_ATTEMPTS, 12);
    }

    #[test]
    fn the_listing_pid_set_counts_every_line_whatever_its_command() {
        let text = "  100 /bin/a\n3000\n  4242 x y\n12ab foo\nnot a line\n\n 7\tz";
        assert_eq!(listed_pids(text), listed(&["100", "3000", "4242", "7"]));
    }

    #[test]
    fn a_pid_is_asked_for_on_the_first_tick_and_every_third_after_while_one_lookup_is_in_flight() {
        let mut s = ServerState::default();
        let none = listed(&[]);
        assert_eq!(s.tick(&none), ServerStep::Lookup);
        // In flight: nothing, and the spacing does not count.
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        s.lookup_finished(None);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Lookup);
    }

    #[test]
    fn the_watch_gives_up_after_twelve_lookups_and_then_stays_off() {
        let mut s = ServerState::default();
        let none = listed(&[]);
        for _ in 0..SERVER_LOOKUP_MAX_ATTEMPTS {
            assert_eq!(s.tick(&none), ServerStep::Lookup);
            s.lookup_finished(None);
            assert_eq!(s.tick(&none), ServerStep::Idle);
            assert_eq!(s.tick(&none), ServerStep::Idle);
        }
        assert_eq!(s.tick(&none), ServerStep::GaveUp(12));
        for _ in 0..10 {
            assert_eq!(s.tick(&none), ServerStep::Idle);
        }
    }

    #[test]
    fn a_learned_pid_absent_for_four_ticks_is_gone_once_and_a_blip_resets() {
        let mut s = ServerState::default();
        assert_eq!(s.tick(&listed(&["3000"])), ServerStep::Lookup);
        s.lookup_finished(Some("3000".to_string()));
        let without = listed(&["4242"]);
        for _ in 0..3 {
            assert_eq!(s.tick(&without), ServerStep::Idle);
        }
        assert_eq!(s.tick(&listed(&["3000"])), ServerStep::Idle, "a blip");
        for _ in 0..3 {
            assert_eq!(s.tick(&without), ServerStep::Idle);
        }
        assert_eq!(s.tick(&without), ServerStep::Gone("3000".to_string()));
        assert_eq!(s.tick(&without), ServerStep::Idle, "only once");
    }

    // ---- the production watch ----

    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use serde_json::json;

    use crate::bottle::BottleFacts;

    const APP: &str = "206060";
    const BOTTLE: &str = "GameLibSteamBridge-206060";

    fn report(found: Value) -> ReapReport {
        ReapReport {
            found: found.as_array().cloned().unwrap_or_default(),
            ..ReapReport::default()
        }
    }

    /// An engine that, like the production one, answers `wrong-thread` wherever a tokio runtime is entered, and records
    /// every reap call it is handed.
    struct StrictEngine {
        calls: Mutex<Vec<Value>>,
        reply: Value,
    }

    impl StrictEngine {
        fn new(found: Value) -> Arc<StrictEngine> {
            Arc::new(StrictEngine {
                calls: Mutex::new(Vec::new()),
                reply: json!({ "found": found, "terminated": 0, "killed": 0, "kept": [] }),
            })
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }

        fn wait_for_calls(&self, count: usize) {
            wait_for(|| self.calls.lock().unwrap().len() >= count);
        }
    }

    impl BridgeEngine for StrictEngine {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            if tokio::runtime::Handle::try_current().is_ok() {
                return Err(format!("{op}:wrong-thread"));
            }
            assert_eq!(op, "engine_bottle_reap_survivors");
            self.calls.lock().unwrap().push(args);
            Ok(self.reply.clone())
        }
    }

    fn wait_for(mut done: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < until, "timed out waiting");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    struct Rig {
        engine: Arc<StrictEngine>,
        registry: Arc<Registry>,
        shutdown: Shutdown,
        generation: Generation,
    }

    fn rig(found: Value) -> Rig {
        let registry = Arc::new(Registry::new());
        let shutdown = Shutdown::new();
        let generation = registry
            .begin(&shutdown, APP, BOTTLE, BottleFacts::default())
            .generation;
        registry.set_phase(APP, generation, Phase::Running);
        Rig {
            engine: StrictEngine::new(found),
            registry,
            shutdown,
            generation,
        }
    }

    impl Rig {
        fn watch(&self) -> Arc<BridgeServerWatch> {
            BridgeServerWatch::new(
                self.engine.clone(),
                self.registry.clone(),
                self.shutdown.clone(),
                APP,
                self.generation,
                BOTTLE,
            )
            .expect("the app's own bottle")
        }
    }

    #[test]
    fn exactly_one_wineserver_with_a_pid_above_one_is_the_servers_pid() {
        let one = report(json!([
            { "pid": 99, "name": "wine64-preloader" },
            { "pid": 4242, "name": "wineserver" },
        ]));
        assert_eq!(wine_server_pid_of(&one), Some(4242));
        assert_eq!(wine_server_pid_of(&report(json!([]))), None, "none");
        let two = report(json!([
            { "pid": 4242, "name": "wineserver" },
            { "pid": 4243, "name": "wineserver" },
        ]));
        assert_eq!(wine_server_pid_of(&two), None, "two name a server ending");
        for bad in [
            json!({ "pid": 1, "name": "wineserver" }),
            json!({ "pid": 0, "name": "wineserver" }),
            json!({ "pid": "4242", "name": "wineserver" }),
            json!({ "pid": -5, "name": "wineserver" }),
            json!({ "pid": 4242.5, "name": "wineserver" }),
            json!({ "pid": 4_294_967_296_u64, "name": "wineserver" }),
            json!({ "name": "wineserver" }),
        ] {
            assert_eq!(
                wine_server_pid_of(&report(json!([bad.clone()]))),
                None,
                "{bad}"
            );
        }
    }

    #[test]
    fn a_watch_exists_only_for_the_apps_own_per_game_bottle() {
        let r = rig(json!([]));
        let make = |app: &str, bottle: &str| {
            BridgeServerWatch::new(
                r.engine.clone(),
                r.registry.clone(),
                r.shutdown.clone(),
                app,
                r.generation,
                bottle,
            )
        };
        assert!(make(APP, BOTTLE).is_some());
        assert!(make(APP, "GameLibSteam").is_none(), "the shared bottle");
        assert!(
            make(APP, "GameLibSteamBridge-206061").is_none(),
            "another app's"
        );
        assert!(
            make(APP, "GameLibSteamBridge-2060600").is_none(),
            "a look-alike prefix"
        );
        assert!(make("not-a-number", "GameLibSteamBridge-not-a-number").is_none());
        assert!(make("", "").is_none());
    }

    /// The process's own pid is the one pid with a start time to stamp.
    fn own_pid() -> u32 {
        std::process::id()
    }

    #[tokio::test]
    async fn the_lookup_observes_learns_one_server_and_records_it_stamped_on_the_current_session() {
        let me = own_pid();
        let r = rig(json!([
            { "pid": me, "name": "wineserver" },
            { "pid": 99999, "name": "wine64-preloader" },
        ]));
        // On a runtime thread: the strict engine answers wrong-thread if the call is made here.
        let answer = r.watch().lookup().await;
        assert_eq!(answer, Ok(Some(me.to_string())));
        let calls = r.engine.calls();
        assert_eq!(
            calls,
            [json!({ "bottleName": BOTTLE, "scope": "observe" })],
            "one observe, nothing signalled"
        );
        let targets = r.registry.exit_targets();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].pid, me);
        assert_eq!(Some(targets[0].stamp), gamelib_proc::probe::start_time(me));
    }

    #[tokio::test]
    async fn a_lookup_that_names_no_single_server_answers_none_and_records_nothing() {
        let me = own_pid();
        for found in [
            json!([]),
            json!([{ "pid": 4, "name": "wine" }]),
            json!([{ "pid": me, "name": "wineserver" }, { "pid": 7, "name": "wineserver" }]),
            json!([{ "pid": 1, "name": "wineserver" }]),
        ] {
            let r = rig(found.clone());
            assert_eq!(r.watch().lookup().await, Ok(None), "{found}");
            assert!(r.registry.exit_targets().is_empty(), "{found}");
        }
    }

    #[tokio::test]
    async fn a_lookup_for_a_superseded_session_records_nothing_on_its_successor() {
        let me = own_pid();
        let r = rig(json!([{ "pid": me, "name": "wineserver" }]));
        let watch = r.watch();
        r.registry
            .begin(&r.shutdown, APP, BOTTLE, BottleFacts::default());
        assert_eq!(watch.lookup().await, Ok(Some(me.to_string())));
        assert!(r.registry.exit_targets().is_empty());
    }

    #[tokio::test]
    async fn the_gone_action_reaps_the_own_bottle_with_scope_all_once_for_the_current_session() {
        let r = rig(json!([]));
        assert_eq!(r.watch().on_gone("3000"), Ok(()));
        r.engine.wait_for_calls(1);
        // The thread holds a registrant while it runs and lets it go after.
        wait_for(|| r.shutdown.drain(Duration::ZERO) == vec!["steambridge-session"]);
        assert_eq!(
            r.engine.calls(),
            [json!({ "bottleName": BOTTLE, "scope": "all" })]
        );
    }

    #[tokio::test]
    async fn the_gone_action_reaps_nothing_for_a_superseded_taken_or_launching_session() {
        // Superseded: a newer launch holds the appId (and is Launching).
        let r = rig(json!([]));
        let watch = r.watch();
        r.registry
            .begin(&r.shutdown, APP, BOTTLE, BottleFacts::default());
        assert_eq!(watch.on_gone("3000"), Ok(()));

        // The newer one has moved on: the old watch still is not its session.
        let newer = r
            .registry
            .begin(&r.shutdown, APP, BOTTLE, BottleFacts::default());
        r.registry.set_phase(APP, newer.generation, Phase::Running);
        assert_eq!(watch.on_gone("3000"), Ok(()));

        // Taken (Stop): no record at all.
        let r2 = rig(json!([]));
        let taken = r2.watch();
        r2.registry.take(APP);
        assert_eq!(taken.on_gone("3000"), Ok(()));

        // The same generation back in its launch op.
        let r3 = rig(json!([]));
        r3.registry.set_phase(APP, r3.generation, Phase::Launching);
        assert_eq!(r3.watch().on_gone("3000"), Ok(()));

        // A reap, had one started, would be a call by now: give a stray thread its chance, then count.
        std::thread::sleep(Duration::from_millis(150));
        for engine in [&r.engine, &r2.engine, &r3.engine] {
            assert!(engine.calls().is_empty(), "{:?}", engine.calls());
        }
    }

    #[tokio::test]
    async fn the_monitor_ends_a_dead_server_session_through_the_production_watch() {
        // The whole path: lookup learns the pid, four absent ticks, the gone action reaps the own bottle.
        let r = rig(json!([{ "pid": own_pid(), "name": "wineserver" }]));
        let watch = r.watch();
        let mut state = ServerState::default();
        let with_server = listed(&[&own_pid().to_string()]);
        assert_eq!(state.tick(&with_server), ServerStep::Lookup);
        let learned = watch.lookup().await.expect("answers");
        state.lookup_finished(learned);
        let without = listed(&["1"]);
        for _ in 0..3 {
            assert_eq!(state.tick(&without), ServerStep::Idle);
        }
        let ServerStep::Gone(pid) = state.tick(&without) else {
            panic!("the fourth absent tick is the gone one");
        };
        watch.on_gone(&pid).expect("answers");
        r.engine.wait_for_calls(2);
        assert_eq!(
            r.engine.calls(),
            [
                json!({ "bottleName": BOTTLE, "scope": "observe" }),
                json!({ "bottleName": BOTTLE, "scope": "all" }),
            ]
        );
    }
}
