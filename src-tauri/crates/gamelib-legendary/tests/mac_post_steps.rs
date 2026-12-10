//! The Mac post-steps of a done install (91.2-24, D-48 batch B): a finished native Mac install on a Mac host refreshes the
//! installed list and probes the one title's arch in Rust before the op answers, records the verdict through the Mac arch
//! store and, for a 32-bit verdict, sends the `legendaryMacArchVerdict` frame (91.2-08) that starts the Windows-reinstall offer.
//!
//! These cases replace the four `flows--install--mac-platform-post-steps-*` and `flows--install--mac-title-on-a-non-mac-host-*`
//! oracle cases, which the TS lost when the install was cut over (91-20) and which the golden replay cannot compare any more
//! (`install-post-steps-run-in-ts` now names only the shortcut step). The install runs over the scripted runner with the
//! recorded `install-capture-title` transcript; `installed.json` is the golden `game-installed-mac` seed, which the refresh reads.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::{RecordingEmitter, RecordingUi, UiEvent};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{
    LegendaryCtx, LegendaryPaths, MacArchProbe, MacArchVerdict, Platform,
};
use gamelib_legendary::library::{self, MAC_ARCH_VERDICT_FRAME};
use gamelib_legendary::runner::SeamFuture;
use gamelib_legendary::testing::{
    golden_dir, load_transcript_named, Pipe, RunnerScriptStep, ScriptedEpicStatus, ScriptedRunner,
};
use gamelib_legendary::{dispatch_sync, stores};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json};
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
const SEED: &str = "game-installed-mac";

/// A probe whose answer the test changes between installs, recording every ask `(app, install path, executable)`.
#[derive(Default)]
struct StepProbe {
    answer: Mutex<Option<MacArchVerdict>>,
    asked: Mutex<Vec<(String, String, Option<String>)>>,
}

impl StepProbe {
    fn answer(&self, verdict: Option<MacArchVerdict>) {
        *self.answer.lock().unwrap() = verdict;
    }

    fn asked(&self) -> Vec<(String, String, Option<String>)> {
        self.asked.lock().unwrap().clone()
    }
}

impl MacArchProbe for StepProbe {
    fn verdict<'a>(
        &'a self,
        app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        self.asked.lock().unwrap().push((
            app_name.to_string(),
            install_path.to_string(),
            executable.map(str::to_string),
        ));
        let answer = *self.answer.lock().unwrap();
        Box::pin(async move { answer })
    }
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    ui: Arc<RecordingUi>,
    probe: Arc<StepProbe>,
}

fn launch_ctx(root: &Path, platform: EnginePlatform, ui: Arc<RecordingUi>) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            platform,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true)
        .with_emitter(Arc::new(RecordingEmitter::new()))
        .with_ui(ui),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        if platform == EnginePlatform::Mac {
            InfoPlatform::Mac
        } else {
            InfoPlatform::Windows
        },
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn stdout_json(transcript: &str) -> Json {
    let text: String = load_transcript_named(transcript)
        .chunks
        .iter()
        .filter(|c| c.pipe == Pipe::Stdout)
        .map(|c| c.text.as_str())
        .collect();
    json::parse(text.as_bytes()).unwrap()
}

/// A context on `platform` over the `game-installed-mac` seed, a scripted install run per entry of `installs`, and a probe
/// answering nothing until the test says so. `with_probe` false leaves the context without a probe, as a CLI run has it.
fn rig(platform: Platform, installs: usize, with_probe: bool) -> Rig {
    let home = FakeHome::new("legendary-mac-post-steps-");
    let root: PathBuf = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let ui = Arc::new(RecordingUi::new());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let script: Vec<RunnerScriptStep> = (0..installs)
        .map(|_| RunnerScriptStep::for_subcommand("install", "install-capture-title"))
        .collect();
    let runner = ScriptedRunner::new(
        script,
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let engine_platform = if platform == Platform::Mac {
        EnginePlatform::Mac
    } else {
        EnginePlatform::Windows
    };
    let probe = Arc::new(StepProbe::default());
    let mut ctx = LegendaryCtx::new(
        launch_ctx(&root, engine_platform, ui.clone()),
        paths,
        platform,
        false,
    )
    .with_runner(runner)
    .with_epic_status(ScriptedEpicStatus::new(false));
    if with_probe {
        ctx = ctx.with_mac_arch_probe(probe.clone());
    }
    copy_tree(
        &golden_dir("flows").join("seed").join(SEED),
        &ctx.paths.config_dir,
    );
    // The install info the op asks for first, cached as the golden cases cache it.
    stores::set_install_info(&ctx, APP, stdout_json("info-json-installed"))
        .expect("the install info cache is writable");
    library::init(&ctx);
    Rig {
        _home: home,
        ctx,
        ui,
        probe,
    }
}

fn install(rig: &Rig, platform_to_install: &str) -> Value {
    let args = [
        json!({
            "appName": APP,
            "path": rig.ctx.paths.config_dir.parent().unwrap().join("Games").to_string_lossy(),
            "platformToInstall": platform_to_install,
        }),
        json!({ "env": {}, "path": "" }),
    ];
    dispatch_sync("legendary_install", &args, &rig.ctx).expect("the install answers")
}

fn verdict_frames(rig: &Rig) -> Vec<Value> {
    rig.ui
        .events()
        .into_iter()
        .filter_map(|event| match event {
            UiEvent::SendToSidecar { channel, args } if channel == MAC_ARCH_VERDICT_FRAME => {
                Some(args[0].clone())
            }
            _ => None,
        })
        .collect()
}

fn recorded(rig: &Rig) -> Option<String> {
    library::recorded_mac_arch(&rig.ctx, APP).and_then(|j| j.as_str().map(str::to_string))
}

fn offered() -> Value {
    json!({ "appName": APP, "verdict": "32" })
}

#[test]
fn a_64_bit_verdict_is_recorded_and_sends_no_frame() {
    let rig = rig(Platform::Mac, 1, true);
    rig.probe.answer(Some(MacArchVerdict::Bits64));
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert_eq!(recorded(&rig).as_deref(), Some("64"));
    assert!(verdict_frames(&rig).is_empty());
    assert_eq!(
        rig.probe.asked(),
        vec![(
            APP.to_string(),
            "/Games/Oracle/a65a0afe57db4cd1ae1d3f38e5c536a2".to_string(),
            Some("MacDemo".to_string())
        )],
        "the installed path and executable of the refreshed list are probed once"
    );
}

#[test]
fn a_32_bit_verdict_is_recorded_and_sends_one_frame() {
    let rig = rig(Platform::Mac, 1, true);
    rig.probe.answer(Some(MacArchVerdict::Bits32));
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert_eq!(recorded(&rig).as_deref(), Some("32"));
    assert_eq!(verdict_frames(&rig), vec![offered()]);
}

#[test]
fn a_reinstall_probes_again_and_overwrites_the_verdict() {
    // The probe edge: the sweep skips a title with a verdict, the install path does not.
    let rig = rig(Platform::Mac, 3, true);
    rig.probe.answer(Some(MacArchVerdict::Bits64));
    install(&rig, "Mac");
    assert_eq!(recorded(&rig).as_deref(), Some("64"));
    assert!(verdict_frames(&rig).is_empty());

    rig.probe.answer(Some(MacArchVerdict::Bits32));
    install(&rig, "Mac");
    assert_eq!(recorded(&rig).as_deref(), Some("32"));
    assert_eq!(verdict_frames(&rig), vec![offered()]);
    assert_eq!(rig.probe.asked().len(), 2);

    // A title that already carries 32 and is installed again offers again, as the TS install's check did on every 32.
    install(&rig, "Mac");
    assert_eq!(verdict_frames(&rig), vec![offered(), offered()]);
    assert_eq!(rig.probe.asked().len(), 3);
}

#[test]
fn an_inconclusive_probe_records_nothing_and_sends_no_frame() {
    let rig = rig(Platform::Mac, 1, true);
    rig.probe.answer(None);
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert_eq!(rig.probe.asked().len(), 1);
    assert_eq!(recorded(&rig), None);
    assert!(verdict_frames(&rig).is_empty());
}

#[test]
fn a_title_with_no_install_path_runs_no_probe() {
    let rig = rig(Platform::Mac, 1, true);
    // installed.json holds the title without an install path (the oracle's `without-an-install-path`).
    std::fs::write(
        &rig.ctx.paths.installed_json,
        json!({ APP: { "app_name": APP, "platform": "Mac", "title": "Our Free World Demo" } })
            .to_string(),
    )
    .unwrap();
    rig.probe.answer(Some(MacArchVerdict::Bits32));
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert!(rig.probe.asked().is_empty());
    assert_eq!(recorded(&rig), None);
    assert!(verdict_frames(&rig).is_empty());
}

#[test]
fn a_windows_build_on_a_mac_host_runs_no_probe() {
    let rig = rig(Platform::Mac, 1, true);
    rig.probe.answer(Some(MacArchVerdict::Bits32));
    assert_eq!(install(&rig, "Windows")["status"], "done");
    assert!(rig.probe.asked().is_empty());
    assert!(verdict_frames(&rig).is_empty());
}

#[test]
fn a_mac_build_on_a_non_mac_host_runs_no_probe() {
    let rig = rig(Platform::Windows, 1, true);
    rig.probe.answer(Some(MacArchVerdict::Bits32));
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert!(rig.probe.asked().is_empty());
    assert!(verdict_frames(&rig).is_empty());
}

#[test]
fn a_context_with_no_probe_still_refreshes_the_installed_list() {
    let rig = rig(Platform::Mac, 1, false);
    // The title is installed (the seed), so wipe the loaded set and let the install's refresh bring it back.
    std::fs::write(&rig.ctx.paths.installed_json, "{}").unwrap();
    library::refresh_installed(&rig.ctx);
    assert!(!rig.ctx.library().installed_games.contains_key(APP));
    std::fs::write(
        &rig.ctx.paths.installed_json,
        json!({ APP: { "app_name": APP, "platform": "Mac", "install_path": "/Games/X" } })
            .to_string(),
    )
    .unwrap();
    assert_eq!(install(&rig, "Mac")["status"], "done");
    assert!(rig.ctx.library().installed_games.contains_key(APP));
    assert!(verdict_frames(&rig).is_empty());
}
