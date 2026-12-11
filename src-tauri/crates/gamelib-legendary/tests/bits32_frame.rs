//! The 32-bit Mac to Windows reinstall offer (91.2-08, D-48 bits32): when the Rust boot sweep or the
//! `legendary_apply_mac_arch` op settles a title on a 32-bit verdict, the crate hands the sidecar one
//! `legendaryMacArchVerdict` frame (`[{ appName, verdict: "32" }]`), and the sidecar's listener queues the same prompt the TS
//! sweep queued. A 64-bit or inconclusive answer sends none, and a title already settled on 32-bit sends none again (one
//! offer per verdict change, as the TS sweep, which only probed a title with no recorded verdict).

use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, MacArchVerdict, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::library::{self, MAC_ARCH_VERDICT_FRAME};
use gamelib_legendary::stores;
use gamelib_legendary::testing::ScriptedMacArchProbe;
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json};
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// A UI that keeps every frame it is handed, with its channel.
#[derive(Default)]
struct FrameUi {
    frames: Mutex<Vec<(String, Value)>>,
}

impl FrameUi {
    /// The verdict frames only (the library mirror's frames share the pipe and are not this test's subject).
    fn verdict_frames(&self) -> Vec<Value> {
        self.frames
            .lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == MAC_ARCH_VERDICT_FRAME)
            .map(|(_, value)| value.clone())
            .collect()
    }
}

impl EngineUi for FrameUi {
    fn notify(&self, _title: &str, _body: &str) {}
    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        true
    }
    fn raise_main_window(&self) {}
    fn send_to_sidecar(&self, channel: &str, args: Vec<Value>) {
        assert_eq!(args.len(), 1, "one argument per frame");
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args[0].clone()));
    }
}

fn launch_ctx(root: &Path, ui: Option<Arc<FrameUi>>) -> Arc<LaunchCtx> {
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Mac,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        Shutdown::new(),
    )
    .with_proc(Arc::new(SpecProcRunner));
    if let Some(ui) = ui {
        engine = engine.with_ui(ui);
    }
    let engine = Arc::new(engine);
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
        InfoPlatform::Mac,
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

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    ui: Arc<FrameUi>,
}

/// A Mac context with a recording UI and a probe answering `answers` (a title with no answer is inconclusive), over an
/// `installed.json` of one Mac title per `answers` entry plus one the probe knows nothing about, `Unknown`.
fn rig(answers: &[(&str, MacArchVerdict)], with_ui: bool) -> Rig {
    rig_with(answers, with_ui, false)
}

/// [`rig`], built held (`held`: the shell's boot-to-READY window, WR-30) or not.
fn rig_with(answers: &[(&str, MacArchVerdict)], with_ui: bool, held: bool) -> Rig {
    let home = FakeHome::new("legendary-bits32-");
    let ui = Arc::new(FrameUi::default());
    let mut probe = ScriptedMacArchProbe::new();
    for (app, verdict) in answers {
        probe = probe.with(app, *verdict);
    }
    let mut ctx = LegendaryCtx::new(
        launch_ctx(home.root(), with_ui.then(|| ui.clone())),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Mac,
        false,
    )
    .with_mac_arch_probe(Arc::new(probe));
    if held {
        ctx = ctx.with_sidecar_frames_held();
    }
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    let mut parts = Vec::new();
    for app in answers.iter().map(|(app, _)| *app).chain(["Unknown"]) {
        let entry = json!({
            "app_name": app,
            "executable": format!("{app}.app"),
            "install_path": format!("/Games/{app}"),
            "platform": "Mac",
            "title": app,
        });
        parts.push(format!("\"{app}\": {entry}"));
    }
    std::fs::write(
        &ctx.paths.installed_json,
        format!("{{{}}}", parts.join(",")),
    )
    .unwrap();
    library::refresh_installed(&ctx);
    Rig {
        _home: home,
        ctx,
        ui,
    }
}

fn sweep(ctx: &LegendaryCtx) -> Vec<(String, MacArchVerdict)> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(library::mac_arch_sweep(ctx))
}

#[test]
fn the_frame_is_named_as_the_sidecar_schema_names_it() {
    assert_eq!(MAC_ARCH_VERDICT_FRAME, "legendaryMacArchVerdict");
}

#[test]
fn a_32_bit_answer_from_the_sweep_sends_one_frame_and_a_64_bit_answer_sends_none() {
    let rig = rig(
        &[
            ("Old32", MacArchVerdict::Bits32),
            ("New64", MacArchVerdict::Bits64),
        ],
        true,
    );
    let applied = sweep(&rig.ctx);
    assert_eq!(applied.len(), 2, "{applied:?}");
    assert_eq!(
        rig.ui.verdict_frames(),
        vec![json!({ "appName": "Old32", "verdict": "32" })]
    );
}

#[test]
fn a_title_already_recorded_as_32_bit_is_not_probed_and_sends_no_frame_again() {
    let rig = rig(&[("Old32", MacArchVerdict::Bits32)], true);
    sweep(&rig.ctx);
    assert_eq!(rig.ui.verdict_frames().len(), 1);
    assert_eq!(
        library::recorded_mac_arch(&rig.ctx, "Old32")
            .as_ref()
            .and_then(|j| j.as_str().map(str::to_string)),
        Some("32".to_string())
    );
    // The next boot: the verdict is recorded, so the title is skipped and no second offer is queued.
    let second = sweep(&rig.ctx);
    assert!(second.is_empty(), "{second:?}");
    assert_eq!(rig.ui.verdict_frames().len(), 1);
}

#[test]
fn an_inconclusive_probe_answer_sends_no_frame_and_records_nothing() {
    let rig = rig(&[], true);
    let applied = sweep(&rig.ctx);
    assert!(applied.is_empty(), "{applied:?}");
    assert!(rig.ui.verdict_frames().is_empty());
    assert!(library::recorded_mac_arch(&rig.ctx, "Unknown").is_none());
}

#[test]
fn the_apply_op_sends_a_frame_once_per_change_to_32_bit_and_none_for_64_bit() {
    let rig = rig(&[], true);
    // A stored title, so the patch has a verdict to remember between calls.
    let stored = json::parse(br#"[{"app_name":"Alpha","title":"Alpha"}]"#).unwrap();
    let Json::Arr(stored) = stored else {
        panic!("not a list")
    };
    stores::set_library(&rig.ctx, stored).unwrap();
    let op = |verdict: &str| {
        dispatch_sync(
            "legendary_apply_mac_arch",
            &[json!({ "appName": "Alpha", "verdict": verdict })],
            &rig.ctx,
        )
        .unwrap()
    };
    let offered = json!({ "appName": "Alpha", "verdict": "32" });
    op("64");
    assert!(rig.ui.verdict_frames().is_empty());
    op("32");
    op("32");
    assert_eq!(
        rig.ui.verdict_frames(),
        vec![offered.clone()],
        "the repeat of a verdict the title already carries sends nothing"
    );
    // A title that goes to 64-bit and back to 32-bit is a change, so it is offered again.
    op("64");
    op("32");
    assert_eq!(rig.ui.verdict_frames(), vec![offered.clone(), offered]);
}

#[test]
fn a_context_with_no_ui_applies_and_sends_nothing() {
    let rig = rig(&[("Old32", MacArchVerdict::Bits32)], false);
    let applied = sweep(&rig.ctx);
    assert_eq!(applied.len(), 1);
    assert!(rig.ui.verdict_frames().is_empty());
}

/// Releases the held frames and waits for the sending thread (no sleeping): the frames it sent are then in the UI.
fn release_and_join(ctx: &LegendaryCtx) -> bool {
    match library::release_held_sidecar_frames(ctx) {
        Some(handle) => {
            handle.join().unwrap();
            true
        }
        None => false,
    }
}

/// WR-30: a held context's sweep records and applies both 32-bit titles and sends nothing; the release sends A then B, once
/// each, and a second release sends nothing and answers `None`.
#[test]
fn held_sweep_sends_nothing_until_the_release_which_sends_each_title_once_in_order() {
    let rig = rig_with(
        &[
            ("OldA", MacArchVerdict::Bits32),
            ("OldB", MacArchVerdict::Bits32),
        ],
        true,
        true,
    );
    let applied = sweep(&rig.ctx);
    assert_eq!(applied.len(), 2, "{applied:?}");
    assert!(rig.ui.verdict_frames().is_empty(), "held, not sent");
    for app in ["OldA", "OldB"] {
        assert_eq!(
            library::recorded_mac_arch(&rig.ctx, app)
                .as_ref()
                .and_then(|j| j.as_str().map(str::to_string)),
            Some("32".to_string()),
            "{app}: the verdict is recorded while the frame is held"
        );
    }
    assert!(release_and_join(&rig.ctx));
    let a = json!({ "appName": "OldA", "verdict": "32" });
    let b = json!({ "appName": "OldB", "verdict": "32" });
    assert_eq!(rig.ui.verdict_frames(), vec![a, b]);
    assert!(!release_and_join(&rig.ctx), "a second release has nothing");
    assert_eq!(rig.ui.verdict_frames().len(), 2);
}

/// WR-30: a title applied as 32-bit twice while held (through a change to 64 and back) is sent once.
#[test]
fn held_title_applied_as_32_twice_is_sent_once() {
    let rig = rig_with(&[], true, true);
    let stored = json::parse(br#"[{"app_name":"Alpha","title":"Alpha"}]"#).unwrap();
    let Json::Arr(stored) = stored else {
        panic!("not a list")
    };
    stores::set_library(&rig.ctx, stored).unwrap();
    for verdict in ["32", "64", "32"] {
        dispatch_sync(
            "legendary_apply_mac_arch",
            &[json!({ "appName": "Alpha", "verdict": verdict })],
            &rig.ctx,
        )
        .unwrap();
    }
    assert!(rig.ui.verdict_frames().is_empty());
    assert!(release_and_join(&rig.ctx));
    assert_eq!(
        rig.ui.verdict_frames(),
        vec![json!({ "appName": "Alpha", "verdict": "32" })]
    );
}

/// WR-30: after the release a new 32-bit verdict is sent at once (no hold).
#[test]
fn held_context_sends_at_once_after_the_release() {
    let rig = rig_with(&[("Old32", MacArchVerdict::Bits32)], true, true);
    sweep(&rig.ctx);
    assert!(release_and_join(&rig.ctx));
    assert_eq!(rig.ui.verdict_frames().len(), 1);
    library::apply_mac_arch(&rig.ctx, "Later32", MacArchVerdict::Bits32);
    assert_eq!(
        rig.ui.verdict_frames().last(),
        Some(&json!({ "appName": "Later32", "verdict": "32" })),
        "sent on the caller's thread, with no release left to wait for"
    );
    assert_eq!(rig.ui.verdict_frames().len(), 2);
}

/// WR-30: a 64-bit verdict while held adds nothing, so the release answers `None`.
#[test]
fn held_64_bit_verdict_adds_nothing_and_the_release_answers_none() {
    let rig = rig_with(&[("New64", MacArchVerdict::Bits64)], true, true);
    let applied = sweep(&rig.ctx);
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert!(!release_and_join(&rig.ctx));
    assert!(rig.ui.verdict_frames().is_empty());
}

/// WR-30: a held context with no UI still records and applies, and the release answers `None`.
#[test]
fn held_context_with_no_ui_records_and_applies_and_the_release_answers_none() {
    let rig = rig_with(&[("Old32", MacArchVerdict::Bits32)], false, true);
    let applied = sweep(&rig.ctx);
    assert_eq!(applied.len(), 1);
    assert_eq!(
        library::recorded_mac_arch(&rig.ctx, "Old32")
            .as_ref()
            .and_then(|j| j.as_str().map(str::to_string)),
        Some("32".to_string())
    );
    assert!(!release_and_join(&rig.ctx));
    assert!(rig.ui.verdict_frames().is_empty());
}
