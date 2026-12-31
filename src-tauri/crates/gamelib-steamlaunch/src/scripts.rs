//! The before and after scripts of a Steam game GameLib starts itself (quick 261229-txd).
//!
//! Operator rule, 2026-12-27: the scripts run when GameLib launches the Steam game (Launch without Steam, or a bridged
//! game) and not when the launch is handed to Steam. [`SteamScripts`] is the one [`GameScripts`] both routes share: the
//! direct launch, on macOS, Windows and Linux ([`crate::direct`], [`crate::installed`]) and the bridge session (`gamelib_steambridge::session`). The script run
//! itself is the launch funnel's ([`run_steam_script`]).
//!
//! **One after script per run.** A before script that ran (or none being set) makes an after script owed; the first
//! report that the game is over takes it, so a route may report an end from more than one place.
//!
//! **Kept on disk (quick 261230-tdo).** What is owed is also a file ([`gamelib_launch::game::owed`]) until it is claimed, so a
//! game that GameLib's quit ends, or that outlives GameLib, gets its after script at the next start: [`SteamScripts::left_over`]
//! reads those files and [`settle_left_over`] runs each script once its game is gone. The file is removed before the script
//! starts, never after: a crash in between loses the run and cannot repeat it. Once a quit has begun nothing is claimed.
//! A follow resumed after a restart ([`crate::resume`], quick 261231-fqv) never settles an after script: [`settle_left_over`]
//! does, over its own file.
//!
//! **Shutdown.** The script runner holds a `launch-script` registrant and ends the script with GameLib. A script that was
//! ended this way has been run and is not run again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_launch::ctx::LaunchCtx as FunnelCtx;
use gamelib_launch::funnel::steam_scripts::{background, run_steam_script, SteamScriptFacts};
use gamelib_launch::game::owed::{
    owed_scripts, remove_owed, write_owed, OwedGame, OwedScript, OWED_VERSION,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::script::ScriptStage;
use gamelib_proc::adopt::{identify, AdoptProof, Identity};
use gamelib_proc::probe;
use gamelib_steambridge::session::ports::GameScripts;
use serde_json::Value;

use crate::ports::{Clock, LaunchCtx};
use crate::stop::StopHost;
use crate::{direct, procscan, stop};

/// The longest a new launch waits for the previous run's after script, so that "restore" never runs over "prepare". A
/// script that never ends must not block Play.
pub const PREVIOUS_AFTER_WAIT: Duration = Duration::from_secs(60);

/// How often the games that owe a script from an earlier start are looked at.
pub const LEFT_OVER_PERIOD: Duration = Duration::from_secs(15);

/// The longest one listing of processes takes while they are looked at.
const LEFT_OVER_SCAN: Duration = Duration::from_secs(10);

/// Looks up the library entry of an appId.
pub type GameInfoReader = Box<dyn Fn(&str) -> Option<Value> + Send + Sync>;

/// What the scripts read, each looked up when a script runs, so the install order at boot does not matter.
pub struct ScriptReaders {
    /// The launch funnel, `None` before the shell installed it.
    pub funnel: Box<dyn Fn() -> Option<Arc<FunnelCtx>> + Send + Sync>,
    /// The environment a script inherits (the user's own).
    pub host: Box<dyn Fn() -> RunnerHost + Send + Sync>,
    /// The library entry of an appId.
    pub game_info: GameInfoReader,
    /// Whether GameLib is quitting: an after script would be cut short, so it stays owed.
    pub quitting: Box<dyn Fn() -> bool + Send + Sync>,
}

/// One owed after script. `serial` tells it from the one a later launch of the same game owes.
#[derive(Debug, Clone)]
struct Owed {
    serial: u64,
    script: OwedScript,
}

/// An after script an earlier start of GameLib left owed.
#[derive(Debug, Clone)]
pub struct LeftOver(Owed);

impl LeftOver {
    pub fn app_id(&self) -> &str {
        &self.0.script.app_id
    }
    /// The process the launch started, `None` for a bridged game.
    pub fn game(&self) -> Option<&OwedGame> {
        self.0.script.game.as_ref()
    }
}

#[derive(Default)]
struct App {
    /// The after script this run owes. Its file is written and removed under the lock this is changed under.
    owed: Option<Owed>,
    /// Held while an after script runs.
    after_running: Arc<tokio::sync::Mutex<()>>,
}

/// Runs one script of an appId to its exit; `Err` is a script that could not be started.
type RunScript = Arc<
    dyn Fn(ScriptStage, String, Option<PathBuf>) -> BoxFuture<Result<(), String>> + Send + Sync,
>;

/// The app folder, `None` before the launch funnel is installed: what is owed is then kept in memory only.
type AppFolder = Box<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// [`GameScripts`] over the launch funnel. One per boot.
pub struct SteamScripts {
    run: RunScript,
    ledger: Arc<Ledger>,
    quitting: Box<dyn Fn() -> bool + Send + Sync>,
}

/// What each app owes, in memory and on disk.
struct Ledger {
    apps: Mutex<HashMap<String, App>>,
    serial: AtomicU64,
    app_folder: AppFolder,
}

impl Ledger {
    fn apps(&self) -> MutexGuard<'_, HashMap<String, App>> {
        self.apps.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn owed(&self, script: OwedScript) -> Owed {
        Owed {
            serial: self.serial.fetch_add(1, Ordering::Relaxed),
            script,
        }
    }

    /// Notes what `app_id` owes from now on, in place of what it owed before.
    fn owe(&self, app_id: &str, prefix: Option<PathBuf>) {
        let owed = self.owed(OwedScript {
            version: OWED_VERSION,
            app_id: app_id.to_string(),
            prefix,
            game: None,
        });
        let mut apps = self.apps();
        self.write(&owed.script);
        apps.entry(app_id.to_string()).or_default().owed = Some(owed);
    }

    /// Best effort: without its file a script is still owed for as long as GameLib runs.
    fn write(&self, script: &OwedScript) {
        let Some(folder) = (self.app_folder)() else {
            return;
        };
        if let Err(e) = write_owed(&folder, script) {
            log::warn!(
                "Steam {}: the owed after script is not kept on disk ({})",
                script.app_id,
                e.word()
            );
            // An older file names another launch.
            let _ = remove_owed(&folder, &script.app_id);
        }
    }

    /// `false` when the file is still there.
    fn remove(&self, app_id: &str) -> bool {
        let Some(folder) = (self.app_folder)() else {
            return true;
        };
        remove_owed(&folder, app_id).is_ok()
    }
}

/// Runs one script; a funnel that is not there runs none, which is no failure.
async fn run(
    readers: &ScriptReaders,
    stage: ScriptStage,
    app_id: &str,
    prefix: Option<PathBuf>,
) -> Result<(), String> {
    let Some(funnel) = (readers.funnel)() else {
        return Ok(());
    };
    let facts = SteamScriptFacts {
        game_info: (readers.game_info)(app_id).unwrap_or(Value::Null),
        prefix: prefix.map(|p| p.to_string_lossy().into_owned()),
    };
    run_steam_script(&funnel, &(readers.host)(), stage, app_id, &facts).await
}

impl SteamScripts {
    pub fn new(readers: ScriptReaders) -> SteamScripts {
        let readers = Arc::new(readers);
        let (for_folder, for_quit) = (Arc::clone(&readers), Arc::clone(&readers));
        SteamScripts::over(
            Arc::new(move |stage, app_id, prefix| {
                let readers = Arc::clone(&readers);
                Box::pin(async move { run(&readers, stage, &app_id, prefix).await })
            }),
            Box::new(move || {
                let funnel = (for_folder.funnel)()?;
                Some(funnel.engine.paths.app_folder.clone())
            }),
            Box::new(move || (for_quit.quitting)()),
        )
    }

    fn over(
        run: RunScript,
        app_folder: AppFolder,
        quitting: Box<dyn Fn() -> bool + Send + Sync>,
    ) -> SteamScripts {
        SteamScripts {
            run,
            ledger: Arc::new(Ledger {
                apps: Mutex::default(),
                serial: AtomicU64::new(0),
                app_folder,
            }),
            quitting,
        }
    }

    /// Reads what an earlier start of GameLib left owed. Call it once, before a game can be launched: a launch or a picked-up
    /// session of the same game then takes its place.
    pub fn left_over(&self) -> Vec<LeftOver> {
        let Some(folder) = (self.ledger.app_folder)() else {
            return Vec::new();
        };
        let mut apps = self.ledger.apps();
        let mut left = Vec::new();
        for script in owed_scripts(&folder) {
            let owed = self.ledger.owed(script);
            apps.entry(owed.script.app_id.clone()).or_default().owed = Some(owed.clone());
            left.push(LeftOver(owed));
        }
        left
    }

    /// Whether `left` is still owed: no later launch took its place and it was not run.
    pub fn still_owed(&self, left: &LeftOver) -> bool {
        self.ledger
            .apps()
            .get(left.app_id())
            .and_then(|app| app.owed.as_ref())
            .is_some_and(|owed| owed.serial == left.0.serial)
    }

    /// Claims what `app_id` owes (only the script `serial` names, when given) and runs it in the background.
    fn settle(&self, app_id: &str, serial: Option<u64>) {
        if (self.quitting)() {
            return;
        }
        let Some(tasks) = background() else {
            log::warn!("Steam {app_id}: no runtime for the after script");
            return;
        };
        let (prefix, held) = {
            let mut apps = self.ledger.apps();
            let Some(app) = apps.get_mut(app_id) else {
                return;
            };
            let owed = app
                .owed
                .take_if(|owed| serial.is_none_or(|serial| serial == owed.serial));
            let Some(owed) = owed else {
                return;
            };
            // Before the script starts, so that no later start runs it again.
            if !self.ledger.remove(app_id) {
                log::warn!(
                    "Steam {app_id}: the owed after script could not be claimed; it is not run"
                );
                app.owed = Some(owed);
                return;
            }
            // Taken here and not in the task, so a Play right after this call already waits for the script.
            let held = Arc::clone(&app.after_running).try_lock_owned();
            (owed.script.prefix, held)
        };
        let script = (self.run)(ScriptStage::After, app_id.to_string(), prefix);
        tasks.spawn(async move {
            let _held = held;
            // A failure is logged by the run itself.
            let _ = script.await;
        });
    }
}

/// Runs each of `left` once `gone` says its game is, and returns when none is left or `clock` says GameLib is quitting. Blocks:
/// it runs on a thread of its own.
pub fn settle_left_over(
    scripts: &SteamScripts,
    mut left: Vec<LeftOver>,
    clock: &dyn Clock,
    gone: &dyn Fn(&LeftOver) -> bool,
) {
    loop {
        left.retain(|one| {
            if scripts.still_owed(one) && gone(one) {
                scripts.settle(one.app_id(), Some(one.0.serial));
            }
            scripts.still_owed(one)
        });
        if left.is_empty() || !clock.sleep(LEFT_OVER_PERIOD) {
            return;
        }
    }
}

/// Whether the game `left` was launched for is over, by the rules its end is seen by while GameLib runs: no bridged process,
/// no process of the launch and none under its folder or its launcher's. Anything that cannot be read counts as open.
pub fn game_is_gone(ctx: &LaunchCtx, host: &StopHost, left: &LeftOver) -> bool {
    let game = left.game();
    if game.is_some_and(process_is_open) || bridged_is_open(left.app_id()) {
        return false;
    }
    let folder = game
        .map(|game| game.install_path.clone())
        .filter(|folder| !folder.is_empty())
        .or_else(|| stop::resolve_install_folder(ctx, host.libraries.as_ref(), left.app_id()));
    let Some(folder) = folder else {
        return true;
    };
    let launcher = direct::declared_launcher(ctx, &folder).map(|launcher| launcher.root);
    [Some(folder), launcher].into_iter().flatten().all(|root| {
        // A folder that is gone runs nothing; a listing of it would fail for ever.
        !Path::new(&root).is_dir()
            || procscan::pids_running_from_folder_within(
                ctx,
                host.procs.as_ref(),
                &root,
                Some(LEFT_OVER_SCAN),
            )
            .is_ok_and(|pids| pids.is_empty())
    })
}

/// Whether the launched process, or one of its group, is still there. A pid that is another process now is not ours.
fn process_is_open(game: &OwedGame) -> bool {
    let Some(stamp) = game.stamp else {
        return probe::is_alive(game.pid);
    };
    let proof = AdoptProof {
        leader_pid: game.pid,
        leader_stamp: stamp,
        members: Vec::new(),
    };
    match identify(&proof) {
        Identity::Leader | Identity::Member(_) | Identity::Job => true,
        Identity::NotOurs => false,
        Identity::Gone => !probe::group_pids(game.pid).is_empty(),
    }
}

/// Asked of the bridge session, on a runtime of its own because the caller is a plain thread.
fn bridged_is_open(app_id: &str) -> bool {
    let Some(session) = gamelib_steambridge::session::current() else {
        return false;
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return true;
    };
    rt.block_on(gamelib_steambridge::session::adopt::is_open(
        &session, app_id,
    ))
    .unwrap_or(true)
}

impl GameScripts for SteamScripts {
    fn before(&self, app_id: &str, prefix: Option<PathBuf>) -> BoxFuture<bool> {
        let (run, ledger) = (Arc::clone(&self.run), Arc::clone(&self.ledger));
        let app_id = app_id.to_string();
        let previous = {
            let mut apps = ledger.apps();
            let app = apps.entry(app_id.clone()).or_default();
            // An end nobody reported owes nothing any more.
            app.owed = None;
            ledger.remove(&app_id);
            Arc::clone(&app.after_running)
        };
        Box::pin(async move {
            if tokio::time::timeout(PREVIOUS_AFTER_WAIT, previous.lock())
                .await
                .is_err()
            {
                log::warn!(
                    "Steam {app_id}: the previous run's after script is still running; launching anyway"
                );
            }
            if run(ScriptStage::Before, app_id.clone(), prefix.clone())
                .await
                .is_err()
            {
                return false;
            }
            ledger.owe(&app_id, prefix);
            true
        })
    }

    fn owe(&self, app_id: &str, prefix: Option<PathBuf>) {
        self.ledger.owe(app_id, prefix);
    }

    fn started(&self, app_id: &str, pid: u32, stamp: Option<u64>, install_path: &str) {
        let mut apps = self.ledger.apps();
        let Some(owed) = apps.get_mut(app_id).and_then(|app| app.owed.as_mut()) else {
            return;
        };
        owed.script.game = Some(OwedGame {
            pid,
            stamp,
            install_path: install_path.to_string(),
        });
        self.ledger.write(&owed.script);
    }

    fn after(&self, app_id: &str) {
        self.settle(app_id, None);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    type Ran = Arc<Mutex<Vec<String>>>;

    /// Scripts that record their stage, appId and prefix; an after script takes `after_takes`.
    fn scripts(before_works: bool, after_takes: Duration) -> (SteamScripts, Ran) {
        let ran: Ran = Arc::default();
        let scripts = boot(before_works, after_takes, &ran, None, Arc::default());
        (scripts, ran)
    }

    /// One start of GameLib over the app folder `folder`.
    fn boot(
        before_works: bool,
        after_takes: Duration,
        ran: &Ran,
        folder: Option<PathBuf>,
        quitting: Arc<AtomicBool>,
    ) -> SteamScripts {
        let log = Arc::clone(ran);
        let run: RunScript = Arc::new(move |stage, app_id, prefix| {
            let log = Arc::clone(&log);
            Box::pin(async move {
                let prefix = prefix.map_or("-".to_string(), |p| p.display().to_string());
                if stage == ScriptStage::After {
                    tokio::time::sleep(after_takes).await;
                }
                log.lock()
                    .unwrap()
                    .push(format!("{} {app_id} {prefix}", stage.as_str()));
                if stage == ScriptStage::Before && !before_works {
                    return Err("no".to_string());
                }
                Ok(())
            })
        });
        SteamScripts::over(
            run,
            Box::new(move || folder.clone()),
            Box::new(move || quitting.load(Ordering::SeqCst)),
        )
    }

    /// One start whose scripts work and take no time.
    fn start(ran: &Ran, folder: &Path) -> (SteamScripts, Arc<AtomicBool>) {
        let quitting: Arc<AtomicBool> = Arc::default();
        let folder = Some(folder.to_path_buf());
        let scripts = boot(true, Duration::ZERO, ran, folder, Arc::clone(&quitting));
        (scripts, quitting)
    }

    /// A clock whose sleeps pass at once, until `naps` of them have.
    struct Naps(Mutex<u64>);

    impl Clock for Naps {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep(&self, _duration: Duration) -> bool {
            let mut left = self.0.lock().unwrap();
            let slept = *left > 0;
            *left = left.saturating_sub(1);
            slept
        }
    }

    fn settle(scripts: &SteamScripts, naps: u64, gone: &dyn Fn(&LeftOver) -> bool) {
        settle_left_over(scripts, scripts.left_over(), &Naps(naps.into()), gone);
    }

    #[tokio::test]
    async fn a_script_a_quit_left_owed_runs_once_at_the_next_start() {
        let (dir, ran) = (tempfile::tempdir().unwrap(), Ran::default());
        let (first, quitting) = start(&ran, dir.path());
        assert!(first.before("1", Some(PathBuf::from("b"))).await);
        first.started("1", 7, Some(9), "/g");
        quitting.store(true, Ordering::SeqCst);
        first.after("1");
        assert_eq!(settled(&ran, 1).await, ["before 1 b"]);

        let (second, _) = start(&ran, dir.path());
        settle(&second, 0, &|left| {
            assert_eq!(left.game().map(|game| game.pid), Some(7));
            true
        });
        assert_eq!(settled(&ran, 2).await, ["before 1 b", "after 1 b"]);

        let (third, _) = start(&ran, dir.path());
        assert!(third.left_over().is_empty());
    }

    #[tokio::test]
    async fn a_script_that_ran_or_that_a_crash_cut_short_is_not_owed_any_more() {
        let (dir, ran) = (tempfile::tempdir().unwrap(), Ran::default());
        let long = Duration::from_secs(600);
        let folder = Some(dir.path().to_path_buf());
        let first = boot(true, long, &ran, folder, Arc::default());
        assert!(first.before("1", None).await);
        first.after("1");
        // The script is still running and the file is gone already.
        assert!(start(&ran, dir.path()).0.left_over().is_empty());
    }

    #[tokio::test]
    async fn a_script_waits_for_as_long_as_its_game_is_open() {
        let (dir, ran) = (tempfile::tempdir().unwrap(), Ran::default());
        start(&ran, dir.path()).0.owe("1", None);
        let (scripts, _) = start(&ran, dir.path());
        settle(&scripts, 3, &|_| false);
        assert!(settled(&ran, 1).await.is_empty());

        let (scripts, _) = start(&ran, dir.path());
        let looks = AtomicU64::new(0);
        settle(&scripts, 3, &|_| looks.fetch_add(1, Ordering::SeqCst) == 2);
        assert_eq!(settled(&ran, 1).await, ["after 1 -"]);
    }

    #[tokio::test]
    async fn a_new_launch_takes_the_place_of_what_an_earlier_start_left() {
        let (dir, ran) = (tempfile::tempdir().unwrap(), Ran::default());
        start(&ran, dir.path()).0.owe("1", None);
        let (scripts, _) = start(&ran, dir.path());
        // Play comes between the look and the claim.
        settle(&scripts, 0, &|_| {
            scripts.owe("1", Some(PathBuf::from("new")));
            true
        });
        assert!(settled(&ran, 1).await.is_empty());
        scripts.after("1");
        assert_eq!(settled(&ran, 1).await, ["after 1 new"]);
        assert!(start(&ran, dir.path()).0.left_over().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_launched_process_is_open_until_it_and_its_group_end() {
        use std::os::unix::process::CommandExt;
        // The leader ends and leaves a process in its group, as a Wine loader does.
        let mut leader = std::process::Command::new("sh")
            .args(["-c", "sleep 1 & read _"])
            .stdin(std::process::Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let game = OwedGame {
            pid: leader.id(),
            stamp: probe::start_time(leader.id()),
            install_path: String::new(),
        };
        let other = OwedGame {
            stamp: Some(1),
            ..game.clone()
        };
        assert!(process_is_open(&game) && !process_is_open(&other));
        drop(leader.stdin.take());
        leader.wait().unwrap();
        assert!(process_is_open(&game));
        for _ in 0..500 {
            if !process_is_open(&game) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the group is gone and its game still counts as open");
    }

    async fn settled(ran: &Ran, count: usize) -> Vec<String> {
        for _ in 0..200 {
            if ran.lock().unwrap().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Long enough for one script too many to show.
        tokio::time::sleep(Duration::from_millis(50)).await;
        ran.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn a_run_owes_one_after_script_however_often_its_end_is_reported() {
        let (scripts, ran) = scripts(true, Duration::ZERO);
        scripts.after("1");
        assert!(scripts.before("1", Some(PathBuf::from("b"))).await);
        scripts.after("2");
        scripts.after("1");
        scripts.after("1");
        assert_eq!(settled(&ran, 2).await, ["before 1 b", "after 1 b"]);
    }

    #[tokio::test]
    async fn a_before_script_that_could_not_start_owes_nothing() {
        let (scripts, ran) = scripts(false, Duration::ZERO);
        assert!(!scripts.before("1", None).await);
        scripts.after("1");
        assert_eq!(settled(&ran, 1).await, ["before 1 -"]);
    }

    #[tokio::test]
    async fn a_game_picked_up_at_boot_owes_its_after_script() {
        let (scripts, ran) = scripts(true, Duration::ZERO);
        scripts.owe("1", None);
        scripts.after("1");
        assert_eq!(settled(&ran, 1).await, ["after 1 -"]);
    }

    #[tokio::test]
    async fn the_next_before_script_waits_for_the_previous_after_script() {
        let (scripts, ran) = scripts(true, Duration::from_millis(100));
        assert!(scripts.before("1", None).await);
        scripts.after("1");
        assert!(scripts.before("1", None).await);
        assert_eq!(
            settled(&ran, 3).await,
            ["before 1 -", "after 1 -", "before 1 -"]
        );
    }
}
