//! Picking a bridged game up again after a crash or a Force Quit of GameLib (quick 261229-o4a, 96.2 D-07 as amended).
//!
//! Such an end leaves the game open, by decision. [`adopt_open_games`] runs once at boot and gives each per-game bottle
//! whose game is still open an ordinary [`Kind::Bridged`](super::registry::Kind::Bridged) session: a record that holds the
//! launch, a process monitor already past its first match, the quit's `wineserver -k` and the running flag. Stop, the quit
//! question, the quit's kill and the exit settle then treat it as any bridged game, and Play finds it live
//! ([`live_phase`]) and starts nothing. What it does not have is a Steam link: the helper died with GameLib and the game
//! cannot be handed a new one.
//!
//! **What counts as open.** One process listing is matched by the monitor's own rule against each bottle's installed games.
//! The Windows path of a game is the same in every bottle, so a match is only a candidate: the engine is then asked which
//! processes are the bottle's own (`Observe`, which signals nothing), and a bottled copy of the same title is never taken.
//!
//! **A game without its wineserver is not open.** It can neither render nor save (the server watch's rule), and what is left
//! may be no more than a crash handler that outlived the game. Two looks in a row must find no server; then the whole bottle
//! is ended instead of picked up. The idle-only sweep cannot do that: to it a crash handler is a program still running.
//!
//! **The Rust shutdown contract.** The scan holds one registrant, starts no process of its own (the listing and the
//! observation are the engine's bounded probes) and checks the shutdown token between bottles. A Play waits for it at most
//! [`SCAN_WAIT`].
//!
//! Secret hygiene (T-28-04): a log line names an appId, never a path or a command.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_engine::launch::process_listing::parse_ps_line;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bottle_steamapps_dir, bridge_bottle_name_for,
};

use super::effects::SessionEvents;
use super::launch::{ledger_mark, LEDGER_RUNNING_OP};
use super::monitor::{adopt_monitor, derive_prefixes, matched_processes, Matched, MonitorSpec};
use super::registry::{Phase, SessionArms};
use super::server_watch::{off_runtime, wine_server_pid_of, BridgeServerWatch, ServerWatch};
use super::SessionCtx;
use crate::bottle::reap::{reap, ReapReport, ReapScope};
use crate::bottle::settle::per_game_bottles;
use crate::bottle::stop::quit_kill_for;
use crate::bottle::BottleFacts;
use crate::walk::lexical_resolve;

/// The registrant the scan holds while it runs.
const ADOPT_REGISTRANT: &str = "steambridge-boot-adopt";

/// The longest a Play waits for a scan that is still running.
pub const SCAN_WAIT: Duration = Duration::from_secs(5);

/// How long after a look that found no wineserver the second one is taken.
const SERVERLESS_CONFIRM: Duration = Duration::from_secs(1);

/// Whether a scan is running, and the wake-up for a Play that waits for it.
struct Gate {
    running: Mutex<bool>,
    ended: Condvar,
}

impl Gate {
    const fn new() -> Gate {
        Gate {
            running: Mutex::new(false),
            ended: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait(&self, bound: Duration) {
        drop(
            self.ended
                .wait_timeout_while(self.lock(), bound, |running| *running)
                .unwrap_or_else(|e| e.into_inner()),
        );
    }
}

static GATE: Gate = Gate::new();

/// The boot scan, announced: a Play waits for it until this value is dropped, also by a panic. Taken on the setup thread,
/// so no Play can come before it.
pub struct BootScan(&'static Gate);

impl BootScan {
    /// Announces the boot's one scan.
    pub fn announce() -> BootScan {
        BootScan::over(&GATE)
    }

    fn over(gate: &'static Gate) -> BootScan {
        *gate.lock() = true;
        BootScan(gate)
    }
}

impl Drop for BootScan {
    fn drop(&mut self) {
        *self.0.lock() = false;
        self.0.ended.notify_all();
    }
}

/// Waits for a boot scan that is still running, at most [`SCAN_WAIT`]. Returns at once when there is none.
pub fn wait_for_boot_scan() {
    GATE.wait(SCAN_WAIT);
}

/// The phase of `app_id`'s live session in the installed context, once the boot scan has ended (at most [`SCAN_WAIT`]):
/// what a Play asks before it starts anything, because a bridged launch ends whatever runs in the game's bottle. Blocks;
/// call it from a plain thread.
pub fn live_phase(app_id: &str) -> Option<&'static str> {
    wait_for_boot_scan();
    super::current()?.registry.monitor_phase(app_id)
}

/// Sends `playing` for every bridged game that is running. The shell calls it on every `frontendReady`: a renderer that
/// has just started heard none of the frames sent before.
pub fn announce_running(ctx: &SessionCtx) -> usize {
    let running: Vec<String> = ctx
        .registry
        .live_app_ids()
        .into_iter()
        .filter(|id| ctx.registry.phase(id) == Some(Phase::Running))
        .collect();
    for app_id in &running {
        super::monitor::send_status(ctx, app_id, "playing");
    }
    running.len()
}

/// Picks up every bridged game that is still open (see the module docs) and answers how many. `facts` are the facts that do
/// not depend on the game: the protected bottle names and the CrossOver hints.
pub async fn adopt_open_games(ctx: &Arc<SessionCtx>, facts: BottleFacts) -> usize {
    let _held = ctx.shutdown.register(ADOPT_REGISTRANT);
    let quitting = || ctx.shutdown.token().is_cancelled();
    if ctx.platform != "darwin" || quitting() {
        return 0;
    }
    let bottles = per_game_bottles(&ctx.user_home);
    if bottles.is_empty() {
        return 0;
    }
    let listing = match ctx.lister.list().await {
        Ok(text) => text,
        Err(word) => {
            log::warn!("Steam bridge: boot: could not look for games still open ({word})");
            return 0;
        }
    };
    let mut adopted = 0;
    for app_id in bottles {
        for install_path in installed_games(&ctx.user_home, &app_id) {
            if quitting() {
                return adopted;
            }
            if adopt_one(ctx, &app_id, install_path, &listing, &facts).await {
                adopted += 1;
                break;
            }
        }
    }
    adopted
}

/// The game folders of `app_id`'s own bottle (one, normally).
fn installed_games(user_home: &Path, app_id: &str) -> Vec<PathBuf> {
    let Some(bottle) = bridge_bottle_name_for(app_id) else {
        return Vec::new();
    };
    let common = bottle_steamapps_dir(user_home, &bottle).join("common");
    let Ok(entries) = std::fs::read_dir(common) else {
        return Vec::new();
    };
    let mut games: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    games.sort();
    games
}

/// Gives `app_id` a session when the game at `install_path` is open in its own bottle. `false`, and nothing changed, when it
/// is not, or when a session of the app is live already (a launch that came first owns it).
async fn adopt_one(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    install_path: PathBuf,
    listing: &str,
    facts: &BottleFacts,
) -> bool {
    let Some(bottle) = bridge_bottle_name_for(app_id) else {
        return false;
    };
    let dir = bottle_dir(&ctx.user_home, &bottle);
    let Some(prefixes) = derive_prefixes(&dir, &install_path) else {
        return false;
    };
    let candidates = matched_processes(listing, &prefixes);
    if candidates.is_empty() {
        return false;
    }

    // Which of them are this bottle's, and what a quit runs to end it: engine ops, so on a plain thread.
    let (engine, home, id, name) = (
        ctx.engine.clone(),
        ctx.user_home.clone(),
        app_id.to_string(),
        bottle.clone(),
    );
    let (text, mut facts) = (listing.to_string(), facts.clone());
    let (registry, token) = (ctx.registry.clone(), ctx.shutdown.token());
    let looked = off_runtime(&ctx.shutdown, ADOPT_REGISTRANT, move || {
        let mut report = reap(engine.as_ref(), &name, ReapScope::Observe, None)?;
        let mut matches = own_processes(candidates, &report);
        if !matches.is_empty() && !has_wineserver(&report) {
            std::thread::sleep(SERVERLESS_CONFIRM);
            report = reap(engine.as_ref(), &name, ReapScope::Observe, None)?;
            matches = own_processes(matches, &report);
            if !matches.is_empty() && !has_wineserver(&report) {
                // Not over a launch that began meanwhile, and not once a quit began.
                if registry.generation_of(&id).is_none() && !token.is_cancelled() {
                    log::info!(
                        "Steam {id}: boot: what is left of the game has no wineserver, so it cannot run on; ending the Wine processes of its bottle"
                    );
                    reap(engine.as_ref(), &name, ReapScope::All, None);
                }
                return None;
            }
        }
        if matches.is_empty() {
            return None;
        }
        name_wineserver(&mut facts, &report, &text);
        let kill = quit_kill_for(engine.as_ref(), &home, &id, &facts);
        Some((matches, facts, kill))
    })
    .await;
    let Ok(Some((matches, facts, kill))) = looked else {
        return false;
    };

    let Some(generation) = ctx
        .registry
        .begin_if_vacant(&ctx.shutdown, app_id, &bottle, facts)
    else {
        return false;
    };
    match kill {
        Some(kill) => {
            ctx.registry.note_quit_kill(app_id, generation, kill);
        }
        None => log::warn!(
            "Steam {app_id}: boot: no quit wineserver resolved; a quit ends this session by its recorded pids only"
        ),
    }
    // Held before the monitor starts, so an exit seen on its first poll is a self-exit and settles the bottle.
    ctx.registry.hold_launch_record(app_id, generation);
    ctx.registry
        .note_launch(app_id, generation, SessionArms::default(), true);
    ctx.library.set_running(app_id, true);
    ledger_mark(ctx, LEDGER_RUNNING_OP, &bottle, app_id).await;
    let server_watch = BridgeServerWatch::new(
        ctx.engine.clone(),
        ctx.registry.clone(),
        ctx.shutdown.clone(),
        app_id,
        generation,
        &bottle,
    )
    .map(|watch| -> Arc<dyn ServerWatch> { watch });
    let spec = MonitorSpec {
        app_id: app_id.to_string(),
        generation,
        install_path,
        bottle_dir: dir,
        server_watch,
        poll_interval_ms: None,
        waiting: None,
    };
    let events = SessionEvents::new(ctx.clone(), app_id, generation);
    let Some(handle) = adopt_monitor(ctx, spec, events, &matches) else {
        // Only a quit, or no runtime: the record would have nothing to end it.
        ctx.registry.end_if_current(app_id, generation);
        ctx.library.set_running(app_id, false);
        return false;
    };
    ctx.registry.attach_monitor(app_id, generation, handle);
    // The launch that a crash cut short still owes its after script.
    ctx.scripts
        .owe(app_id, Some(bottle_dir(&ctx.user_home, &bottle)));
    log::info!(
        "Steam {app_id}: boot: the game was still open and is picked up again, without its Steam link"
    );
    true
}

/// Whether a bridged game of `app_id` is open: it has a session, or a process of the listing carries its path. The path is the
/// same in every bottle, so a bottled copy counts too. `None` when the processes could not be listed.
pub async fn is_open(ctx: &SessionCtx, app_id: &str) -> Option<bool> {
    let games = match bridge_bottle_name_for(app_id) {
        Some(_) if ctx.platform == "darwin" => installed_games(&ctx.user_home, app_id),
        _ => Vec::new(),
    };
    any_open(ctx, app_id, &games).await
}

/// Whether anything of `app_id` is open: a session of the app, or a process of one listing that carries the path of one of
/// `installs`, game folders inside some bottle's `drive_c` (quick 261230-l5r). `None` is "cannot tell": an install outside
/// any `drive_c`, or a listing that failed.
pub async fn any_open(ctx: &SessionCtx, app_id: &str, installs: &[PathBuf]) -> Option<bool> {
    if ctx.registry.generation_of(app_id).is_some() {
        return Some(true);
    }
    if installs.is_empty() {
        return Some(false);
    }
    let mut prefixes = Vec::new();
    for install in installs {
        let bottle = install
            .ancestors()
            .find(|path| path.file_name().is_some_and(|name| name == "drive_c"))?
            .parent()?;
        prefixes.extend(derive_prefixes(bottle, install)?);
    }
    let listing = ctx.lister.list().await.ok()?;
    Some(!matched_processes(&listing, &prefixes).is_empty())
}

/// The `candidates` that the engine reports as the bottle's own processes.
fn own_processes(candidates: Vec<Matched>, report: &ReapReport) -> Vec<Matched> {
    let own: Vec<String> = report
        .found
        .iter()
        .filter_map(|member| member.get("pid")?.as_u64())
        .map(|pid| pid.to_string())
        .collect();
    candidates
        .into_iter()
        .filter(|candidate| own.contains(&candidate.pid))
        .collect()
}

/// Whether the bottle has a wineserver at all.
fn has_wineserver(report: &ReapReport) -> bool {
    report
        .found
        .iter()
        .any(|member| member.get("name").and_then(|name| name.as_str()) == Some("wineserver"))
}

/// Puts the wineserver the bottle runs on into `facts`. The registries that named the launch's engine died with GameLib, so
/// it is read from the server's own command line; without one the facts stand and CrossOver's is used.
fn name_wineserver(facts: &mut BottleFacts, report: &ReapReport, listing: &str) {
    let Some(server) = wine_server_pid_of(report) else {
        return;
    };
    let server = server.to_string();
    let Some(bin) = listing
        .split('\n')
        .filter_map(parse_ps_line)
        .find(|(pid, _)| *pid == server)
        .and_then(|(_, command)| wineserver_bin(&command))
        .filter(|bin| bin.is_file())
    else {
        return;
    };
    match cx_bin_dir(&bin) {
        Some(dir) => facts.drm_runner_bin_dir = Some(dir.to_string_lossy().into_owned()),
        None => facts.registered_wineserver_bin = Some(bin.to_string_lossy().into_owned()),
    }
}

/// The absolute `.../bin/wineserver` a server's command line starts with (`<engine>/lib/wine/../../bin/wineserver`), resolved.
fn wineserver_bin(command: &str) -> Option<PathBuf> {
    const TAIL: &str = "/bin/wineserver";
    let end = command.find(TAIL)? + TAIL.len();
    let ends_here = matches!(command.as_bytes().get(end), None | Some(b' '));
    (command.starts_with('/') && ends_here).then(|| lexical_resolve(Path::new(&command[..end])))
}

/// The bin directory of a CrossOver tree (`<..>/CrossOver/bin`: the app's own or a GameLib clone's), whose wineserver needs
/// `CX_ROOT`. `None` for any other engine.
fn cx_bin_dir(wineserver: &Path) -> Option<&Path> {
    let bin = wineserver.parent()?;
    (bin.parent()?.file_name()? == "CrossOver").then_some(bin)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use serde_json::{json, Value};

    use super::*;
    use crate::ports::BridgeEngine;
    use crate::session::ports::{ProcessLister, RaiseTarget, RaisedSink, WindowRaiser};
    use crate::session::registry::Kind;
    use crate::session::stop::stop_session;

    const APP: &str = "1284190";
    const BOTTLE: &str = "GameLibSteamBridge-1284190";
    const GAME: &str = "The Planet Crafter";

    /// Every port the scan reaches: one listing, one bottle membership, and what was sent.
    struct Fake {
        listing: Mutex<String>,
        /// What each look finds, in order; the last one repeats.
        found: Mutex<Vec<Value>>,
        sent: Mutex<Vec<String>>,
    }

    impl Fake {
        fn sent(&self) -> Vec<String> {
            std::mem::take(&mut *self.sent.lock().unwrap())
        }
        fn note(&self, line: String) {
            self.sent.lock().unwrap().push(line);
        }
    }

    impl ProcessLister for Fake {
        fn list(&self) -> BoxFuture<Result<String, &'static str>> {
            let text = self.listing.lock().unwrap().clone();
            Box::pin(async move { Ok(text) })
        }
    }

    impl BridgeEngine for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            assert!(
                tokio::runtime::Handle::try_current().is_err(),
                "an engine op on a runtime thread"
            );
            match op {
                "engine_bottle_reap_survivors" => {
                    if args["scope"] != "observe" {
                        self.note(format!("reap {}", args["scope"].as_str().unwrap_or("?")));
                    }
                    let mut looks = self.found.lock().unwrap();
                    let found = if looks.len() > 1 {
                        looks.remove(0)
                    } else {
                        looks[0].clone()
                    };
                    Ok(json!({ "found": found, "terminated": 0, "killed": 0, "kept": [] }))
                }
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/CrossOver/bin")),
                _ => {
                    self.note(op.to_string());
                    Ok(json!(true))
                }
            }
        }
    }

    impl Frontend for Fake {
        fn emit(&self, _channel: &str, payload: Value) {
            self.note(format!(
                "{} {}",
                payload[0]["appName"].as_str().unwrap_or("?"),
                payload[0]["status"].as_str().unwrap_or("?")
            ));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl WindowRaiser for Fake {
        fn raise(&self, _app_id: &str, _target: &RaiseTarget, _raised: RaisedSink) {
            self.note("raise".to_string());
        }
    }

    /// This test process stands in for the game: only a live pid has a start-time stamp.
    fn game_line() -> String {
        format!(
            "{} C:\\Program Files (x86)\\Steam\\steamapps\\common\\{GAME}\\Planet Crafter.exe",
            std::process::id()
        )
    }

    fn own_game() -> Value {
        json!([
            { "pid": std::process::id(), "name": "planet crafter.exe" },
            { "pid": 99_999_999, "name": "wineserver" },
        ])
    }

    /// The bottle after its wineserver died.
    fn serverless() -> Value {
        json!([{ "pid": std::process::id(), "name": "unitycrashhandler64.exe" }])
    }

    fn rig(listing: String, found: Value) -> (tempfile::TempDir, Arc<Fake>, Arc<SessionCtx>) {
        let home = tempfile::tempdir().unwrap();
        for (bottle, game) in [(BOTTLE, GAME), ("GameLibSteamBridge-206060", "Avernum 6")] {
            std::fs::create_dir_all(
                bottle_steamapps_dir(home.path(), bottle)
                    .join("common")
                    .join(game),
            )
            .unwrap();
        }
        let fake = Arc::new(Fake {
            listing: Mutex::new(listing),
            found: Mutex::new(vec![found]),
            sent: Mutex::default(),
        });
        let ctx = SessionCtx::new(Shutdown::new())
            .with_platform("darwin")
            .with_user_home(home.path().to_path_buf())
            .with_lister(fake.clone())
            .with_engine(fake.clone())
            .with_frontend(fake.clone())
            .with_raiser(fake.clone())
            .with_task_handle(tokio::runtime::Handle::current());
        (home, fake, Arc::new(ctx))
    }

    #[tokio::test]
    async fn a_game_is_open_while_the_listing_shows_it_or_it_has_a_session() {
        let (_home, fake, ctx) = rig(game_line(), own_game());
        assert_eq!(is_open(&ctx, APP).await, Some(true));
        assert_eq!(is_open(&ctx, "206060").await, Some(false));
        assert_eq!(is_open(&ctx, "1").await, Some(false));
        adopt_open_games(&ctx, BottleFacts::default()).await;
        fake.listing.lock().unwrap().clear();
        assert_eq!(is_open(&ctx, APP).await, Some(true));
        ctx.registry.take(APP);
        assert_eq!(is_open(&ctx, APP).await, Some(false));
    }

    #[tokio::test]
    async fn any_install_of_a_game_with_a_process_under_it_is_open() {
        let (home, fake, ctx) = rig(game_line(), own_game());
        let in_bottle = |bottle: &str| {
            bottle_steamapps_dir(home.path(), bottle)
                .join("common")
                .join(GAME)
        };
        let bridge = in_bottle(BOTTLE);
        let shared = in_bottle("GameLibSteam");
        let other = bridge.with_file_name("Another Game");

        for installs in [vec![bridge.clone()], vec![shared.clone()]] {
            assert_eq!(any_open(&ctx, APP, &installs).await, Some(true));
        }
        let second = vec![other.clone(), shared.clone()];
        assert_eq!(any_open(&ctx, APP, &second).await, Some(true));
        assert_eq!(any_open(&ctx, APP, &[other]).await, Some(false));
        assert_eq!(any_open(&ctx, APP, &[]).await, Some(false));

        // A plain Wine engine prints the Mac path it was launched with.
        *fake.listing.lock().unwrap() = format!("4242 {}/Planet Crafter.exe", shared.display());
        assert_eq!(any_open(&ctx, APP, &[shared]).await, Some(true));
        assert_eq!(any_open(&ctx, APP, &[bridge]).await, Some(false));
    }

    #[tokio::test]
    async fn any_open_cannot_tell_without_a_drive_c_or_a_listing() {
        let (home, _fake, ctx) = rig(game_line(), own_game());
        let bridge = bottle_steamapps_dir(home.path(), BOTTLE)
            .join("common")
            .join(GAME);
        let outside = home.path().join("Steam/steamapps/common").join(GAME);
        assert_eq!(any_open(&ctx, APP, &[bridge.clone(), outside]).await, None);
        let deaf = (*ctx)
            .clone()
            .with_lister(Arc::new(crate::session::ports::NoLister));
        assert_eq!(any_open(&deaf, APP, &[bridge]).await, None);
        assert_eq!(any_open(&deaf, APP, &[]).await, Some(false));
    }

    #[tokio::test]
    async fn any_open_answers_open_for_a_live_session_without_a_listing() {
        let (_home, _fake, ctx) = rig(game_line(), own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        let deaf = (*ctx)
            .clone()
            .with_lister(Arc::new(crate::session::ports::NoLister));
        assert_eq!(any_open(&deaf, APP, &[]).await, Some(true));
    }

    #[tokio::test]
    async fn an_open_game_becomes_a_running_session_and_its_window_is_left_where_it_is() {
        let (_home, fake, ctx) = rig(game_line(), own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        assert_eq!(ctx.registry.live_app_ids(), vec![APP]);
        assert_eq!(ctx.registry.kind_of(APP), Some(Kind::Bridged));
        assert_eq!(ctx.registry.monitor_phase(APP), Some("running"));
        assert_eq!(ctx.registry.launch_bottle(APP).as_deref(), Some(BOTTLE));
        assert_eq!(ctx.registry.exit_targets().len(), 1, "a quit reaches it");
        // `playing` at once, never `launching`, and no raise.
        assert_eq!(
            fake.sent(),
            vec![
                "engine_ledger_mark_running".to_string(),
                format!("{APP} playing")
            ]
        );
        assert_eq!(announce_running(&ctx), 1);
        assert_eq!(fake.sent(), vec![format!("{APP} playing")]);
        let ended = ctx.registry.take(APP).expect("the record");
        assert!(ended.quit_kill.is_some(), "the quit can end its bottle");
        super::super::monitor::stop_all_monitors(&ctx);
    }

    #[tokio::test]
    async fn a_picked_up_game_owes_its_after_script() {
        let (_home, _fake, ctx) = rig(game_line(), own_game());
        let scripts = Arc::new(crate::session::ports::RecordingScripts::default());
        let ctx = Arc::new((*ctx).clone().with_scripts(scripts.clone()));
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        assert!(stop_session(&ctx, APP).await.stopped);
        assert_eq!(
            scripts.calls(),
            [format!("owe {APP} {BOTTLE}"), format!("after {APP}")]
        );
    }

    #[tokio::test]
    async fn a_picked_up_game_can_be_stopped() {
        let (_home, fake, ctx) = rig(game_line(), own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        fake.sent();
        assert!(stop_session(&ctx, APP).await.stopped);
        assert_eq!(fake.sent().last(), Some(&format!("{APP} done")));
        assert!(!ctx.registry.has_live());
    }

    #[tokio::test(start_paused = true)]
    async fn a_picked_up_game_that_closes_ends_its_session() {
        let (_home, fake, ctx) = rig(game_line(), own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        fake.sent();
        fake.listing.lock().unwrap().clear();
        let until = Instant::now() + Duration::from_secs(5);
        while ctx.registry.has_live() {
            assert!(Instant::now() < until, "the session did not end");
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        assert!(fake.sent().contains(&format!("{APP} done")));
    }

    #[tokio::test]
    async fn a_copy_of_the_game_in_another_bottle_is_not_taken() {
        // The same Windows path, but the engine says this bottle holds something else.
        let (_home, fake, ctx) = rig(game_line(), json!([{ "pid": 7, "name": "winecfg.exe" }]));
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 0);
        assert!(!ctx.registry.has_live() && fake.sent().is_empty());
    }

    #[tokio::test]
    async fn what_is_left_without_a_wineserver_is_ended_and_not_picked_up() {
        let (_home, fake, ctx) = rig(game_line(), serverless());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 0);
        assert_eq!(fake.sent(), vec!["reap all"]);
        assert!(!ctx.registry.has_live());
    }

    #[tokio::test]
    async fn one_look_that_misses_the_wineserver_ends_nothing() {
        let (_home, fake, ctx) = rig(game_line(), serverless());
        fake.found.lock().unwrap().push(own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 1);
        assert!(!fake.sent().contains(&"reap all".to_string()));
        super::super::monitor::stop_all_monitors(&ctx);
    }

    #[tokio::test]
    async fn nothing_open_starts_nothing() {
        let line = "10 /sbin/launchd\n11 C:\\windows\\system32\\services.exe".to_string();
        let (_home, fake, ctx) = rig(line, own_game());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 0);
        assert!(!ctx.registry.has_live() && fake.sent().is_empty());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_launch_that_came_first_keeps_its_session() {
        let (_home, fake, ctx) = rig(game_line(), own_game());
        let first = ctx
            .registry
            .begin(&ctx.shutdown, APP, BOTTLE, BottleFacts::default());
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 0);
        assert!(ctx.registry.is_current(APP, first.generation));
        assert!(fake.sent().is_empty());
    }

    #[tokio::test]
    async fn a_quit_that_began_picks_nothing_up() {
        let (_home, _fake, ctx) = rig(game_line(), own_game());
        ctx.shutdown.drain(Duration::ZERO);
        assert_eq!(adopt_open_games(&ctx, BottleFacts::default()).await, 0);
        assert!(!ctx.registry.has_live());
    }

    /// The part of the next test that needs no file on disk, so it runs on Windows too.
    #[test]
    fn a_wineserver_command_line_resolves_to_its_engine() {
        let clone = wineserver_bin("/my runners/CrossOver/lib/wine/../../bin/wineserver").unwrap();
        assert_eq!(clone, Path::new("/my runners/CrossOver/bin/wineserver"));
        assert_eq!(
            cx_bin_dir(&clone),
            Some(Path::new("/my runners/CrossOver/bin"))
        );
        let staging = wineserver_bin("/wine-staging/wine/bin/wineserver -f").unwrap();
        assert_eq!(cx_bin_dir(&staging), None);
        assert_eq!(wineserver_bin("bin/wineserver"), None);
        assert_eq!(wineserver_bin("/wine/bin/wineserver64"), None);
        // A server that names no file on disk changes nothing.
        let report = ReapReport {
            found: vec![json!({ "pid": 9, "name": "wineserver" })],
            ..ReapReport::default()
        };
        let mut facts = BottleFacts::default();
        name_wineserver(&mut facts, &report, "9 /gone/bin/wineserver");
        assert_eq!(facts, BottleFacts::default());
    }

    /// Unix only: the listing is `ps` output, whose paths start with `/`, and a Windows temp path does not.
    #[cfg(unix)]
    #[test]
    fn the_running_wineserver_names_the_engine_a_stop_uses() {
        let home = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(home.path()).unwrap();
        let report = ReapReport {
            found: vec![json!({ "pid": 9, "name": "wineserver" })],
            ..ReapReport::default()
        };
        let facts_for = |tree: &str, via: &str| {
            let bin = root.join(tree).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("wineserver"), "").unwrap();
            let listing = format!("9 {}/{via}bin/wineserver", root.join(tree).display());
            let mut facts = BottleFacts::default();
            name_wineserver(&mut facts, &report, &listing);
            (facts, bin)
        };
        let (cx, bin) = facts_for("my runners/CrossOver", "lib/wine/../../");
        assert_eq!(cx.drm_runner_bin_dir.as_deref(), bin.to_str());
        assert_eq!(cx.registered_wineserver_bin, None);
        let (staging, bin) = facts_for("wine-staging/wine", "");
        assert_eq!(staging.drm_runner_bin_dir, None);
        assert_eq!(
            staging.registered_wineserver_bin.as_deref(),
            bin.join("wineserver").to_str()
        );
    }

    #[test]
    fn a_play_waits_for_the_scan_and_no_longer_than_the_bound() {
        static GATE: Gate = Gate::new();
        GATE.wait(Duration::from_secs(5)); // no scan: no wait
        let scan = BootScan::over(&GATE);
        let began = Instant::now();
        GATE.wait(Duration::from_millis(40));
        assert!(began.elapsed() >= Duration::from_millis(40), "bounded");
        let ender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(scan);
        });
        let began = Instant::now();
        GATE.wait(Duration::from_secs(20));
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "woken by the end"
        );
        ender.join().unwrap();
    }
}
