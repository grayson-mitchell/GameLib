//! A quit ends the wineserver of a bridge bottle whose wine work it cut short (97.3 gate G2).
//!
//! A wine client forks its bottle's wineserver and then connects to it, and wineserver arms its idle-exit timer only when
//! its last client leaves. A `wine --demo-status` killed between the two (measured on CrossOver 26.3: in about its first
//! 200 ms) leaves a wineserver that never exits. A quit kills exactly that client, one second into a Play or while the game
//! page is opening, and the session sweep does not reach it: there is no session yet. The pre-flight and the page read here
//! are the production ones over a scripted wine, a fake CrossOver and a scripted answer to "who serves this bottle".
#![cfg(unix)]

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::bottles::cut_short::{CutShortWine, QuitKill};
use gamelib_engine::config::{EffectiveEngine, EngineSource};
use gamelib_engine::crossover::locate::CrossoverLocator;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::decision::preflight::{preflight_crossover, PreflightArgs};
use gamelib_engine::state::engine_state::{
    get_engine_state, hold_page_probes, GameFacts, LiveProbes,
};
use gamelib_engine::testing::FixedClock;
use gamelib_store::host::StoreHost;
use serde_json::json;
use tokio::sync::Notify;

const BOTTLE: &str = "GameLibSteamBridge-219990";

/// Who serves each prefix: what the kernel would answer about the lock of its wineserver.
#[derive(Default)]
struct Servers(Mutex<HashMap<PathBuf, u32>>);

impl Servers {
    fn serve(&self, prefix: &Path, pid: u32) {
        self.0.lock().unwrap().insert(prefix.to_path_buf(), pid);
    }

    /// What a wine client does first in a prefix nobody serves.
    fn boot(&self, prefix: &Path, pid: u32) {
        self.0
            .lock()
            .unwrap()
            .entry(prefix.to_path_buf())
            .or_insert(pid);
    }

    fn end(&self, prefix: &Path) {
        self.0.lock().unwrap().remove(prefix);
    }

    fn serving(&self, prefix: &Path) -> Option<u32> {
        self.0.lock().unwrap().get(prefix).copied()
    }
}

/// A wine whose `--demo-status` boots a wineserver for its bottle and then either answers or, armed, never does.
struct Wine {
    servers: Arc<Servers>,
    bottles: PathBuf,
    hang: AtomicBool,
    boots: AtomicBool,
    started: Notify,
}

struct Runner(Arc<Wine>);

impl SpecRunner for Runner {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        let wine = Arc::clone(&self.0);
        Box::pin(async move {
            let exited = |stdout: &str| SpecOutput {
                code: Some(0),
                stdout: stdout.to_string(),
                ..SpecOutput::default()
            };
            if spec.argv != ["--demo-status"] {
                return exited("26.3.0.39832\n");
            }
            let bottle = &spec
                .env
                .iter()
                .find(|(key, _)| key == "CX_BOTTLE")
                .expect("a probe names its bottle")
                .1;
            if wine.boots.load(Ordering::SeqCst) {
                wine.servers.boot(&wine.bottles.join(bottle), 71_299);
            }
            wine.started.notify_one();
            if wine.hang.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            exited("Standard version\n")
        })
    }
}

struct World {
    ctx: Arc<EngineCtx>,
    wine: Arc<Wine>,
    servers: Arc<Servers>,
    bin: String,
    bottles: PathBuf,
    _root: tempfile::TempDir,
}

fn world() -> World {
    let root = tempfile::tempdir().expect("a temp dir");
    let at = root.path().to_path_buf();
    let apps = at.join("Applications");
    let bin = apps.join("CrossOver.app/Contents/SharedSupport/CrossOver/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("cxbottle"), "").unwrap();
    fs::write(bin.join("wine"), "").unwrap();
    fs::set_permissions(bin.join("wine"), fs::Permissions::from_mode(0o755)).unwrap();
    let home = at.join("home");
    let bottles = home.join("Library/Application Support/CrossOver/Bottles");
    fs::create_dir_all(bottles.join(BOTTLE)).unwrap();
    fs::write(bottles.join(BOTTLE).join("cxbottle.conf"), "").unwrap();
    let servers = Arc::new(Servers::default());
    let wine = Arc::new(Wine {
        servers: Arc::clone(&servers),
        bottles: bottles.clone(),
        hang: AtomicBool::new(false),
        boots: AtomicBool::new(true),
        started: Notify::new(),
    });
    let mut ctx = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(FixedClock::new(1_000)),
        Platform::Mac,
        EnginePaths {
            app_folder: at.clone(),
            user_data: at.join("userData"),
            tools_path: at.join("tools"),
            user_home: home,
            temp: at.join("tmp"),
        },
        Shutdown::new(),
    )
    .with_proc(Arc::new(Runner(Arc::clone(&wine))));
    ctx.crossover_locator = CrossoverLocator::with_system_applications(apps.to_string_lossy());
    let asked = Arc::clone(&servers);
    ctx.cut_short = CutShortWine::with_lookup(Arc::new(move |prefix| asked.serving(prefix)));
    World {
        ctx: Arc::new(ctx),
        wine,
        servers,
        bin: bin.to_string_lossy().into_owned(),
        bottles,
        _root: root,
    }
}

impl World {
    fn prefix(&self) -> PathBuf {
        self.bottles.join(BOTTLE)
    }

    /// The pre-flight both arms of a bridged Play start with, for `bottle`.
    async fn preflight(&self, bottle: &str) -> &'static str {
        let args = PreflightArgs {
            bottle_name: bottle.to_string(),
            kill_on_timeout: Some(false),
            ..PreflightArgs::default()
        };
        preflight_crossover(&self.ctx, &args).await.kind()
    }

    /// The same pre-flight, dropped once its wine is running: what the head's `select!` does with it at a quit.
    async fn preflight_cut_short(&self, bottle: &str) {
        self.wine.hang.store(true, Ordering::SeqCst);
        tokio::select! {
            kind = self.preflight(bottle) => panic!("the pre-flight answered {kind}"),
            () = self.wine.started.notified() => {}
        }
        self.wine.hang.store(false, Ordering::SeqCst);
    }

    fn owed(&self) -> Vec<QuitKill> {
        self.ctx.cut_short.quit_kills(Duration::ZERO)
    }

    fn the_kill(&self) -> Vec<QuitKill> {
        let cx_root = Path::new(&self.bin).parent().unwrap();
        vec![QuitKill {
            wineserver: format!("{}/wineserver", self.bin),
            env: vec![(
                "CX_ROOT".to_string(),
                cx_root.to_string_lossy().into_owned(),
            )],
            prefix: self.prefix(),
        }]
    }
}

/// The gate's sequence: Play, and Cmd+Q while the launch's pre-flight is running. The TCP and the DRM arm both start here.
#[tokio::test]
async fn a_preflight_cut_short_owes_its_bottle_a_wineserver_kill() {
    let w = world();
    w.preflight_cut_short(BOTTLE).await;
    assert_eq!(w.owed(), w.the_kill());
}

/// The same with no Play at all: the quit lands while the game page's licence probe is running.
#[tokio::test]
async fn a_game_page_probe_cut_short_owes_its_bottle_a_wineserver_kill() {
    let w = world();
    w.wine.hang.store(true, Ordering::SeqCst);
    let facts = GameFacts {
        bottle: Some(BOTTLE.to_string()),
        state_without_bottle: false,
        override_eligible: true,
        overlay_eligible: false,
        wine_tools_eligible: false,
        effective: EffectiveEngine::Override {
            id: "automatic".to_string(),
            source: EngineSource::Derived,
        },
        prefix_kind: None,
        per_game_bottle_name: None,
    };
    let identity = json!({ "runner": "steam", "appName": "219990" });
    tokio::select! {
        _ = get_engine_state(&w.ctx, &identity, &facts, &LiveProbes) => panic!("the read answered"),
        () = w.wine.started.notified() => {}
    }
    assert_eq!(w.owed(), w.the_kill());
}

/// Further into a Play: the pre-flight answered, the arm ended that session, and a later step's wine booted the server
/// that is up when the quit drops the launch.
#[tokio::test]
async fn a_launch_cut_short_after_its_preflight_owes_its_bottle_a_wineserver_kill() {
    let w = world();
    let launch = hold_page_probes(&w.ctx, BOTTLE).await;
    assert_eq!(w.preflight(BOTTLE).await, "healthy");
    w.servers.end(&w.prefix());
    w.servers.serve(&w.prefix(), 71_300);
    w.ctx.shutdown.token().cancel();
    drop(launch);
    assert_eq!(w.owed(), w.the_kill());
}

/// The drain can run before the cancelled work has been dropped: a launch still preparing counts.
#[tokio::test]
async fn a_launch_still_preparing_when_the_exit_asks_is_counted() {
    let w = world();
    let _launch = hold_page_probes(&w.ctx, BOTTLE).await;
    assert_eq!(w.preflight(BOTTLE).await, "healthy");
    assert_eq!(w.owed(), w.the_kill());
}

/// The client is killed a moment after the token is cancelled, and a server it had just forked takes its lock a moment
/// after that.
#[tokio::test]
async fn the_exit_waits_for_a_wineserver_that_takes_its_lock_late() {
    let w = world();
    w.wine.boots.store(false, Ordering::SeqCst);
    w.preflight_cut_short(BOTTLE).await;
    let (servers, prefix) = (Arc::clone(&w.servers), w.prefix());
    let late = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        servers.serve(&prefix, 71_299);
    });
    assert_eq!(
        w.ctx.cut_short.quit_kills(Duration::from_secs(10)),
        w.the_kill()
    );
    late.join().unwrap();
}

/// A wine that ran to its answer connected to its wineserver, which therefore exits by itself.
#[tokio::test]
async fn a_preflight_that_answered_owes_nothing() {
    let w = world();
    assert_eq!(w.preflight(BOTTLE).await, "healthy");
    assert_eq!(w.owed(), []);
}

#[tokio::test]
async fn a_launch_that_finished_preparing_owes_nothing() {
    let w = world();
    let launch = hold_page_probes(&w.ctx, BOTTLE).await;
    assert_eq!(w.preflight(BOTTLE).await, "healthy");
    drop(launch);
    assert_eq!(w.owed(), []);
}

/// A later client that answered has been that server's first client and its last.
#[tokio::test]
async fn a_later_probe_that_answers_settles_what_the_first_owed() {
    let w = world();
    w.preflight_cut_short(BOTTLE).await;
    assert_eq!(w.preflight(BOTTLE).await, "healthy");
    assert_eq!(w.owed(), []);
}

/// A game left running by an earlier GameLib is served by a wineserver this GameLib did not start.
#[tokio::test]
async fn a_wineserver_that_was_already_serving_the_bottle_is_not_ended() {
    let w = world();
    w.servers.serve(&w.prefix(), 4_242);
    w.preflight_cut_short(BOTTLE).await;
    assert_eq!(w.owed(), []);

    let launch = hold_page_probes(&w.ctx, BOTTLE).await;
    w.ctx.shutdown.token().cancel();
    drop(launch);
    assert_eq!(w.owed(), []);
}

#[tokio::test]
async fn a_probe_cut_short_before_any_wineserver_came_up_owes_nothing() {
    let w = world();
    w.wine.boots.store(false, Ordering::SeqCst);
    w.preflight_cut_short(BOTTLE).await;
    assert_eq!(w.owed(), []);
}

/// Only `GameLibSteamBridge-<appId>` is GameLib's to end a wineserver in.
#[tokio::test]
async fn a_bottle_that_is_not_a_per_game_bridge_bottle_is_never_named() {
    for bottle in [
        "GameLibSteam",
        "Games",
        "GameLibSteamBridge",
        "GameLibSteamBridge-",
        "GameLibSteamBridge-219990 copy",
        "gamelibsteambridge-219990",
    ] {
        let w = world();
        w.preflight_cut_short(bottle).await;
        assert_eq!(w.servers.serving(&w.bottles.join(bottle)), Some(71_299));
        assert_eq!(w.owed(), [], "{bottle}");
    }
}
