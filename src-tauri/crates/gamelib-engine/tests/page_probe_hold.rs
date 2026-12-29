//! A launch keeps the game page's CrossOver probe out of its bottle (97.3 gate G1, second half).
//!
//! `wine --demo-status` boots the bottle's wineserver without the launch's sync environment, and a `WINEMSYNC=1` wine
//! client that meets that server exits 1. The page pre-flight retries a nonzero exit after 2 s, so a probe whose server
//! the launch's session end killed came back and booted a new one under the game. The probes here are the production
//! ones ([`LiveProbes`], the real retry rule) over a scripted process runner and a fake CrossOver.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{EffectiveEngine, EngineSource};
use gamelib_engine::crossover::locate::CrossoverLocator;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::state::engine_state::{
    get_engine_state, hold_page_probes, GameFacts, LiveProbes,
};
use gamelib_engine::testing::{FixedClock, RecordingLog};
use gamelib_store::host::StoreHost;
use serde_json::json;
use tokio::sync::Notify;

const BOTTLE: &str = "GameLibSteamBridge-206060";
const OTHER: &str = "GameLibSteamBridge-620";

/// A wine that counts its `--demo-status` runs. Armed, the next run stays in flight until its caller cancels it or its
/// wineserver is killed (then it exits 1, as measured); every other run answers a licensed CrossOver at once.
#[derive(Default)]
struct Wine {
    probes: AtomicUsize,
    cancelled: AtomicUsize,
    armed: AtomicBool,
    started: Notify,
    server_killed: Notify,
}

struct Runner(Arc<Wine>);

impl SpecRunner for Runner {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        let wine = Arc::clone(&self.0);
        Box::pin(async move {
            let exited = |code: i32, stdout: &str| SpecOutput {
                code: Some(code),
                stdout: stdout.to_string(),
                ..SpecOutput::default()
            };
            if spec.argv != ["--demo-status"] {
                return exited(0, "26.3.0.39832\n");
            }
            wine.probes.fetch_add(1, Ordering::SeqCst);
            if !wine.armed.swap(false, Ordering::SeqCst) {
                return exited(0, "Standard version\n");
            }
            wine.started.notify_one();
            let told_to_stop = async {
                match &spec.cancel {
                    Some(token) => token.cancelled().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                () = told_to_stop => {
                    wine.cancelled.fetch_add(1, Ordering::SeqCst);
                    // As logged live in the 97.3 gate: the answer was already printed when the cancel came.
                    SpecOutput {
                        cancelled: true,
                        stdout: "Standard version\n".to_string(),
                        ..SpecOutput::default()
                    }
                }
                () = wine.server_killed.notified() => exited(1, ""),
            }
        })
    }
}

struct World {
    ctx: Arc<EngineCtx>,
    wine: Arc<Wine>,
    log: Arc<RecordingLog>,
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
    for bottle in [BOTTLE, OTHER] {
        let dir = home
            .join("Library/Application Support/CrossOver/Bottles")
            .join(bottle);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("cxbottle.conf"), "").unwrap();
    }
    let wine = Arc::new(Wine::default());
    let log = Arc::new(RecordingLog::new());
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
    .with_proc(Arc::new(Runner(Arc::clone(&wine))))
    .with_log(log.clone());
    ctx.crossover_locator = CrossoverLocator::with_system_applications(apps.to_string_lossy());
    World {
        ctx: Arc::new(ctx),
        wine,
        log,
        _root: root,
    }
}

/// What the game page is told about `bottle`'s CrossOver: the badge's reason, `None` for no badge.
async fn page_read(ctx: Arc<EngineCtx>, bottle: &'static str) -> Option<&'static str> {
    let facts = GameFacts {
        bottle: Some(bottle.to_string()),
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
    let app = bottle.rsplit('-').next().unwrap();
    get_engine_state(
        &ctx,
        &json!({ "runner": "steam", "appName": app }),
        &facts,
        &LiveProbes,
    )
    .await
    .expect("the read answers")
    .expect("the game has engine state")
    .reason
}

impl World {
    async fn read(&self, bottle: &'static str) -> Option<&'static str> {
        page_read(Arc::clone(&self.ctx), bottle).await
    }

    fn probes(&self) -> usize {
        self.wine.probes.load(Ordering::SeqCst)
    }
}

/// The sequence measured on a real bottle: the page's probe is running, Play is pressed, the launch's session end kills
/// the probe's wineserver. The clock is paused, so a retry's 2 s settle would pass at once.
#[tokio::test(start_paused = true)]
async fn a_launch_ends_the_page_probe_in_flight_and_it_is_not_retried() {
    let w = world();
    w.wine.armed.store(true, Ordering::SeqCst);
    let read = tokio::spawn(page_read(Arc::clone(&w.ctx), BOTTLE));
    w.wine.started.notified().await;

    let hold = hold_page_probes(&w.ctx, BOTTLE).await;
    w.wine.server_killed.notify_one();

    let badge = read.await.unwrap();
    assert_eq!(
        w.probes(),
        1,
        "the probe ran again under the launch, booting a non-msync wineserver"
    );
    assert_eq!(
        w.wine.cancelled.load(Ordering::SeqCst),
        1,
        "the probe's wine was not told to stop"
    );
    assert_eq!(
        badge, None,
        "a cancelled probe says nothing about CrossOver"
    );

    // The log names the cancel; it used to read as a failing CrossOver (`outcome=nonzero-exit code=null`).
    let probe_lines: Vec<_> = (w.log.lines().into_iter())
        .filter(|(_, line)| line.contains("demo-status"))
        .collect();
    assert_eq!(
        probe_lines,
        [(
            "info",
            format!("Engine: demo-status probe bottle={BOTTLE} outcome=cancelled elapsedMs=0")
        )]
    );

    // Nothing was cached from the cancelled probe: once the launch lets go, the page asks again.
    drop(hold);
    assert_eq!(w.read(BOTTLE).await, Some("cx-healthy"));
    assert_eq!(w.probes(), 2);
}

#[tokio::test(start_paused = true)]
async fn no_page_probe_starts_in_a_bottle_a_launch_holds() {
    let w = world();
    let first = hold_page_probes(&w.ctx, BOTTLE).await;
    let second = hold_page_probes(&w.ctx, BOTTLE).await;
    assert_eq!(w.read(BOTTLE).await, None);
    assert_eq!(w.probes(), 0, "a probe started under the launch");

    // Another game's bottle is not held.
    assert_eq!(w.read(OTHER).await, Some("cx-healthy"));
    assert_eq!(w.probes(), 1);

    // The bottle is free again only when the last holder lets go.
    drop(first);
    assert_eq!(w.read(BOTTLE).await, None);
    assert_eq!(w.probes(), 1);
    drop(second);
    assert_eq!(w.read(BOTTLE).await, Some("cx-healthy"));
    assert_eq!(w.probes(), 2);
}

/// After the head has spawned the game it lets go of its hold; the running-games ledger, marked before the spawn, is
/// what keeps the probe out from then on.
#[tokio::test(start_paused = true)]
async fn no_page_probe_starts_in_a_bottle_with_a_running_game() {
    let w = world();
    assert!(w.ctx.ledger.mark_game_running(None, BOTTLE, "206060"));
    assert_eq!(w.read(BOTTLE).await, None);
    assert_eq!(
        w.probes(),
        0,
        "a probe started in a bottle with a running game"
    );

    w.ctx.ledger.mark_game_stopped(BOTTLE, "206060");
    assert_eq!(w.read(BOTTLE).await, Some("cx-healthy"));
    assert_eq!(w.probes(), 1);
}
