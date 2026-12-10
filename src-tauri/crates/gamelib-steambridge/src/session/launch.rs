//! The Rust launch op's first half (96.2-07, STM-04, D-06): the input it takes as data, and the steps from the exit
//! settle's cancel to the `gamelib_bridge.cfg` write, with every refusal before the launch deadline arm.
//!
//! **The op's input is data** (96.2 plan-time decision Q1). The TypeScript head still prepares a launch (97 moves
//! that): it resolves the exe, picks the engine, places the shim, merges the settings and reads the known fix, and
//! hands the result to this op as one [`LaunchInput`]. Nothing here reads a store or a profile.
//!
//! **The steps, in the Q1 order** ([`launch`]):
//! 1. cancel the pending exit settle of the app's bottle ([`super::ports::BottleControl::settle_cancel`]): it must
//!    finish, or never fire, before this launch starts a session in the same bottle;
//! 2. begin the session ([`super::registry::Registry::begin`], `Launching`);
//! 3. ensure the helper when [`LaunchInput::helper`] is set ([`super::ports::HelperControl::ensure`]);
//! 4. write the cfg with the helper's own secret (96.2-02).
//!
//! A refusal at 3 or 4 ends the session and answers `{ started: false }` with the TypeScript's reactions:
//! - a rejected ensure sends nothing and marks nothing (WR-01: it says nothing about this game's bridge);
//! - a Steam-state cause (`steam-not-running`, `steam-not-signed-in`, `other-session-playing`) sends
//!   `steamBridgeSetupRequired` with `fallbackAvailable: false` and marks nothing: it is about Steam, and the next Play
//!   retries the bridge;
//! - any other not-ready status marks the app bridge-failed and sends the frame with `fallbackAvailable: true`;
//! - a cfg write error marks it failed and sends `bridge-config-write-failed`.
//!
//! This plan stops at the cfg write. 96.2-08 continues from [`Prepared`] (the deadline arm to the wine spawn): until
//! then [`launch`] ends the session there and answers `started: false`, so nothing is left registered.
//!
//! **The secret never leaves Rust** (T-96-34, T-96.2-14). The ensure port answers a [`Secret`] the op hands to the cfg
//! writer and to nothing else: it is not an input, an answer, a frame member or a log word.
//!
//! **Bounds** (T-96.2-13): the input is decoded strictly (`deny_unknown_fields`) and bounded in UTF-16 units like zod's
//! `.length`, so a hostile known-fix profile cannot make the op carry an unbounded value. There is no shell and no
//! `sh -c` anywhere: the settings and the command parts are data for the wine command.
//!
//! Secret hygiene (T-28-04): a log line names an appId and a status word, never a path.

use std::path::{Path, PathBuf};

use gamelib_core::shutdown::Registrant;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde::Deserialize;
use serde_json::{json, Value};

use super::cfg::{write_bridge_config, CfgRequest};
use super::ports::EnsureAnswer;
use super::registry::Generation;
use super::SessionCtx;
use crate::bottle::BottleFacts;

/// The op's channel name, as its `bad-args` answer spells it (the wire arm is 96.2-11).
pub const LAUNCH_OP: &str = "steambridge_launch";

/// The registrant a launch holds while it runs, before and beside the session's own.
const LAUNCH_REGISTRANT: &str = "steambridge-session-launch";

/// The frame a refused launch sends the renderer.
pub const SETUP_REQUIRED_FRAME: &str = "steamBridgeSetupRequired";

/// The `reason` of a cfg write refusal's frame.
pub const CFG_WRITE_FAILED_REASON: &str = "bridge-config-write-failed";

/// What the TypeScript head hands the helper-side steps: the shim's paths, the known fix's cfg lines and the shim's
/// interface-version pool. `None` in [`LaunchInput::helper`] is a launch with no helper at all (no-steam-api, a
/// withheld shim, a DRM or without-Steam launch).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchHelper {
    /// Every placed shim; a cfg copy goes beside each.
    pub shim_paths: Vec<String>,
    /// Known-fix lines (`fix.<feature>=<value>`).
    pub fix_lines: Vec<String>,
    /// The interface versions the shim needs, as `{ family, version }`.
    pub interface_versions: Vec<InterfaceVersion>,
}

/// One interface-version pair of the cfg.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InterfaceVersion {
    pub family: String,
    pub version: String,
}

/// Which arm of the launch this is. The booleans are the head's decisions, not the op's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchArms {
    /// The without-Steam arm: no shim, no helper, no cfg.
    pub without_steam: bool,
    /// The DRM-mode arm.
    pub drm: bool,
    /// The overlay arm.
    pub overlay: bool,
}

/// The overlay arm's wine log (`{ path }`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WineLog {
    pub path: String,
}

/// The launch op's one input (96.2 plan-time decision Q1, D-06). It derives no formatting trait (T-28-04): it holds
/// paths.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaunchInput {
    /// The Steam appId: one to ten ASCII digits.
    pub app_id: String,
    /// The launch is offline.
    pub offline: bool,
    /// The game's title, for a dialog.
    pub title: String,
    /// The exe to launch (after any known-fix override).
    pub exe_path: String,
    /// The game's install root, when the head resolved one.
    #[serde(default)]
    pub install_root: Option<String>,
    /// The helper-side data, `None` for a launch with no helper.
    #[serde(default)]
    pub helper: Option<LaunchHelper>,
    /// The final launch settings the head produced (the wine command's settings).
    pub settings: GameSettingsView,
    /// The settings the shared-redist step runs under.
    pub redist_settings: Value,
    /// The wine command's parts.
    pub command_parts: Vec<String>,
    /// The folder the wine command starts in.
    pub start_folder: String,
    /// The 96.1 facts of the app's bottle (Q6), kept with the session record.
    pub facts: BottleFacts,
    /// Which arm this is.
    pub arms: LaunchArms,
    /// The overlay arm's wine log, when it has one.
    #[serde(default)]
    pub wine_log: Option<WineLog>,
    /// The overlay arm's shim lines.
    #[serde(default)]
    pub overlay_shim_lines: Vec<String>,
}

/// Decodes the op's one argument object. Any member the type does not name, a missing member and a wrong type answer
/// `steambridge_launch:bad-args`.
pub fn decode_launch_input(args: &[Value]) -> Result<LaunchInput, String> {
    crate::ops::decode::<LaunchInput>(LAUNCH_OP, args)
}

/// What the launch op answers. `started` is `true` only once the wine child is spawned (96.2-08); this plan's
/// answers are all `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchAnswer {
    /// The game's wine process was started.
    pub started: bool,
    /// The session the launch began, `None` when it refused before beginning one.
    pub generation: Option<Generation>,
    /// The status word of the ready helper (`ready` or `fallback-identity`), `None` when the launch had no helper or
    /// did not get that far. The head reads it for its limited-functionality notice.
    pub helper: Option<&'static str>,
}

impl LaunchAnswer {
    /// A launch that did not start and began no session.
    fn refused_early() -> LaunchAnswer {
        LaunchAnswer {
            started: false,
            generation: None,
            helper: None,
        }
    }
}

/// A launch that got past the cfg write: what the next steps (96.2-08) continue from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prepared {
    /// The session the launch began.
    pub generation: Generation,
    /// The ready helper's status word, `None` for a launch with no helper.
    pub helper: Option<&'static str>,
}

/// `true` while the app is quitting: no further step runs.
fn quitting(ctx: &SessionCtx) -> bool {
    ctx.shutdown.token().is_cancelled()
}

/// A status that is about Steam and not about this game's bridge (261027-aue): it marks nothing and offers no
/// fallback.
fn is_steam_state_cause(status: &str) -> bool {
    matches!(
        status,
        "steam-not-running" | "steam-not-signed-in" | "other-session-playing"
    )
}

/// Sends the setup-required frame the renderer shows.
fn send_setup_required(ctx: &SessionCtx, app_id: &str, reason: &str, fallback_available: bool) {
    ctx.frontend.emit(
        SETUP_REQUIRED_FRAME,
        json!({
            "appName": app_id,
            "reason": reason,
            "fallbackAvailable": fallback_available,
        }),
    );
}

/// Steps 1 to 4 (see the module docs). `Err` is a launch that refused: its session, if one began, is already ended.
pub async fn prepare(ctx: &SessionCtx, input: &LaunchInput) -> Result<Prepared, LaunchAnswer> {
    let _held: Registrant = ctx.shutdown.register(LAUNCH_REGISTRANT);
    let app_id = input.app_id.as_str();
    let Some(bottle_name) = bridge_bottle_name_for(app_id) else {
        // `decode_launch_input` refuses a non-numeric appId, so this is a caller that skipped it.
        log::warn!("Steam {app_id}: launch: not a Steam appId, nothing started");
        return Err(LaunchAnswer::refused_early());
    };
    if quitting(ctx) {
        return Err(LaunchAnswer::refused_early());
    }

    // 1. The previous run's exit settle must finish, or never fire, before this launch starts a session in the bottle.
    ctx.bottle.settle_cancel(app_id).await;
    if quitting(ctx) {
        return Err(LaunchAnswer::refused_early());
    }

    // 2. The session begins.
    let generation = ctx
        .registry
        .begin(&ctx.shutdown, app_id, &bottle_name, input.facts.clone())
        .generation;
    // A refusal ends the session it began and says no helper is ready: the head's notice is for a launch that goes on.
    let refuse = || {
        ctx.registry.end_if_current(app_id, generation);
        LaunchAnswer {
            started: false,
            generation: Some(generation),
            helper: None,
        }
    };

    // A launch with no helper (no-steam-api, withheld, DRM, without Steam) skips the ensure and the cfg entirely.
    let Some(helper) = &input.helper else {
        return Ok(Prepared {
            generation,
            helper: None,
        });
    };

    // 3. The helper is ensured.
    let (status, port, secret) = match ctx.helper.ensure(app_id, input.offline).await {
        EnsureAnswer::Rejected(word) => {
            // WR-01: a rejected ensure says nothing about this game's bridge, so it neither poisons the session nor
            // offers the bottled-Steam fallback, and sends no dialog.
            log::info!("Steam {app_id}: launch: the bridge helper ensure was rejected ({word}), not launching");
            return Err(refuse());
        }
        EnsureAnswer::NotReady { status } => {
            log::warn!(
                "Steam {app_id}: launch: bridge helper not ready (status={status}), not launching"
            );
            let steam_state = is_steam_state_cause(&status);
            if !steam_state {
                ctx.library.mark_failed(app_id).await;
            }
            send_setup_required(ctx, app_id, &status, !steam_state);
            return Err(refuse());
        }
        EnsureAnswer::Ready {
            status,
            port,
            secret,
        } => (status, port, secret),
    };

    // 4. The cfg is written with the helper's own secret.
    let shim_paths: Vec<PathBuf> = helper.shim_paths.iter().map(PathBuf::from).collect();
    let interface_versions: Vec<(String, String)> = helper
        .interface_versions
        .iter()
        .map(|v| (v.family.clone(), v.version.clone()))
        .collect();
    let written = write_bridge_config(&CfgRequest {
        user_home: &ctx.user_home,
        app_id,
        exe_path: Path::new(&input.exe_path),
        port,
        secret: &secret,
        shim_paths: &shim_paths,
        interface_versions: &interface_versions,
        fix_lines: &helper.fix_lines,
    });
    if let Err(error) = written {
        log::warn!(
            "Steam {app_id}: launch: failed to write gamelib_bridge.cfg ({}), not launching",
            error.as_str()
        );
        ctx.library.mark_failed(app_id).await;
        send_setup_required(ctx, app_id, CFG_WRITE_FAILED_REASON, true);
        return Err(refuse());
    }
    Ok(Prepared {
        generation,
        helper: Some(status.as_str()),
    })
}

/// The launch op as far as 96.2-07 builds it (see the module docs).
pub async fn launch(ctx: &SessionCtx, input: LaunchInput) -> LaunchAnswer {
    match prepare(ctx, &input).await {
        Err(answer) => answer,
        Ok(prepared) => {
            // 96.2-08 continues here: the deadline arm, the shared-redist step, the wine spawn. Until then the launch
            // ends where it stopped, so a session is never left registered with nothing to end it.
            ctx.registry
                .end_if_current(&input.app_id, prepared.generation);
            LaunchAnswer {
                started: false,
                generation: Some(prepared.generation),
                helper: prepared.helper,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::bridge_facts::bottle_dir;
    use gamelib_steaminstall::ports::Frontend;

    use super::*;
    use crate::bottle::stop::StopAnswer;
    use crate::helper::ready::ReadyStatus;
    use crate::helper::secret::new_secret;
    use crate::session::ports::{BottleControl, HelperControl, SessionLibrary};
    use crate::session::registry::Registry;

    const APP: &str = "206060";

    /// Every port the launch's first steps reach, in one fake: each call is one line of `calls`, in order, and each
    /// frame is one `(channel, payload)`.
    struct Probe {
        calls: Mutex<Vec<String>>,
        frames: Mutex<Vec<(String, Value)>>,
        registry: Arc<Registry>,
        ensure_answer: Mutex<Option<EnsureAnswer>>,
        /// The secret the ready answer carries, as text, so a test can look for it where it must not be.
        secret_text: Mutex<String>,
    }

    impl Probe {
        fn note(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn frames(&self) -> Vec<(String, Value)> {
            self.frames.lock().unwrap().clone()
        }
    }

    impl Frontend for Probe {
        fn emit(&self, channel: &str, payload: Value) {
            self.frames
                .lock()
                .unwrap()
                .push((channel.to_string(), payload));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl BottleControl for Probe {
        fn kill(&self, _a: &str, _f: &BottleFacts, _t: u64) -> BoxFuture<bool> {
            Box::pin(async { true })
        }
        fn stop(&self, _a: &str, _f: &BottleFacts) -> BoxFuture<StopAnswer> {
            Box::pin(async { StopAnswer::Stopped })
        }
        fn settle_schedule(&self, _a: &str, _b: &str) -> bool {
            false
        }
        fn settle_cancel(&self, app_id: &str) -> BoxFuture<bool> {
            // What the session registry holds at the moment the settle is cancelled: nothing yet.
            let phase = self.registry.phase(app_id).map(|p| p.as_str());
            self.note(format!("settle-cancel session={phase:?}"));
            Box::pin(async { true })
        }
    }

    impl HelperControl for Probe {
        fn ensure(&self, app_id: &str, offline: bool) -> BoxFuture<EnsureAnswer> {
            let phase = self.registry.phase(app_id).map(|p| p.as_str());
            self.note(format!("ensure offline={offline} session={phase:?}"));
            let answer = self
                .ensure_answer
                .lock()
                .unwrap()
                .take()
                .expect("an ensure answer was scripted");
            Box::pin(async move { answer })
        }
        fn stop(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { true })
        }
    }

    impl SessionLibrary for Probe {
        fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("mark-failed {app_id}"));
            Box::pin(async {})
        }
        fn set_running(&self, _a: &str, _r: bool) {}
        fn title(&self, a: &str) -> String {
            a.to_string()
        }
        fn selection_label(&self, _a: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, _a: &str) -> BoxFuture<()> {
            Box::pin(async {})
        }
    }

    /// A context over a probe, a profile and the bottle's game folder inside it. Returns the exe the game would run.
    fn rig(answer: Option<EnsureAnswer>) -> (SessionCtx, Arc<Probe>, tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let game = bottle_dir(home.path(), "GameLibSteamBridge-206060")
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
            .join("common")
            .join("Launch Fixture Game");
        fs::create_dir_all(&game).unwrap();
        let exe = game.join("LaunchFixture.exe");
        let ctx = SessionCtx::new(Shutdown::new());
        let probe = Arc::new(Probe {
            calls: Mutex::new(Vec::new()),
            frames: Mutex::new(Vec::new()),
            registry: ctx.registry.clone(),
            ensure_answer: Mutex::new(answer),
            secret_text: Mutex::new(String::new()),
        });
        let ctx = ctx
            .with_platform("darwin")
            .with_frontend(probe.clone())
            .with_bottle(probe.clone())
            .with_helper(probe.clone())
            .with_library(probe.clone())
            .with_user_home(home.path().to_path_buf());
        (ctx, probe, home, exe)
    }

    fn ready(probe: &Probe) -> EnsureAnswer {
        let secret = new_secret().unwrap();
        *probe.secret_text.lock().unwrap() = secret.as_str().to_string();
        EnsureAnswer::Ready {
            status: ReadyStatus::Ready,
            port: 40123,
            secret,
        }
    }

    fn input_json(exe: &Path, helper: Value) -> Value {
        json!({
            "appId": APP,
            "offline": false,
            "title": "Launch Fixture",
            "exePath": exe.to_string_lossy(),
            "installRoot": null,
            "helper": helper,
            "settings": {
                "wineVersion": {
                    "bin": "/cx/bin/wine",
                    "name": "CrossOver",
                    "type": "crossover",
                    "wineserver": "/cx/bin/wineserver"
                },
                "enviromentOptions": [],
                "wineCrossoverBottle": "GameLibSteamBridge-206060"
            },
            "redistSettings": {},
            "commandParts": [exe.to_string_lossy()],
            "startFolder": exe.parent().unwrap().to_string_lossy(),
            "facts": {},
            "arms": { "withoutSteam": false, "drm": false, "overlay": false },
            "wineLog": null,
            "overlayShimLines": []
        })
    }

    fn input(exe: &Path, helper: Value) -> LaunchInput {
        decode_launch_input(&[input_json(exe, helper)]).expect("a well-formed input decodes")
    }

    fn helper_with(shim: &Path) -> Value {
        json!({
            "shimPaths": [shim.to_string_lossy()],
            "fixLines": ["fix.wgl.hideExtensions=WGL_ARB_create_context*"],
            "interfaceVersions": [{ "family": "SteamUser", "version": "SteamUser019" }]
        })
    }

    fn cfg_beside(exe: &Path) -> PathBuf {
        exe.parent().unwrap().join("gamelib_bridge.cfg")
    }

    fn nothing_held(ctx: &SessionCtx) {
        assert!(ctx.registry.live_app_ids().is_empty(), "no session is left");
        assert!(
            ctx.shutdown.drain(Duration::ZERO).is_empty(),
            "no registrant is left"
        );
    }

    #[tokio::test]
    async fn the_settle_is_cancelled_before_the_session_begins_and_the_ensure_runs_inside_it() {
        let (ctx, probe, _home, exe) = rig(None);
        *probe.ensure_answer.lock().unwrap() = Some(ready(&probe));
        let shim = exe.with_file_name("steam_api.dll");
        launch(&ctx, input(&exe, helper_with(&shim))).await;
        assert_eq!(
            probe.calls(),
            vec![
                "settle-cancel session=None".to_string(),
                "ensure offline=false session=Some(\"launching\")".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn a_ready_helper_writes_the_cfg_with_its_own_secret_and_says_nothing_else() {
        let (ctx, probe, _home, exe) = rig(None);
        *probe.ensure_answer.lock().unwrap() = Some(ready(&probe));
        let shim = exe.with_file_name("steam_api.dll");
        let prepared = prepare(&ctx, &input(&exe, helper_with(&shim)))
            .await
            .expect("a ready helper and a good cfg go on");
        assert_eq!(prepared.helper, Some("ready"));
        assert!(ctx.registry.is_current(APP, prepared.generation));

        let cfg = fs::read_to_string(cfg_beside(&exe)).expect("the cfg is beside the exe");
        let secret = probe.secret_text.lock().unwrap().clone();
        assert_eq!(
            cfg,
            format!(
                "port=40123\nappid=206060\nsecret={secret}\niface.SteamUser=SteamUser019\nfix.wgl.hideExtensions=WGL_ARB_create_context*\n"
            )
        );
        assert!(
            probe.frames().is_empty(),
            "a good launch sends no setup frame"
        );
        assert!(
            !probe.calls().iter().any(|c| c.starts_with("mark-failed")),
            "a good launch marks nothing"
        );
        // Until 96.2-08 the launch ends where it stopped.
        ctx.registry.end_if_current(APP, prepared.generation);
        nothing_held(&ctx);
    }

    #[tokio::test]
    async fn a_launch_with_no_helper_skips_the_ensure_and_the_cfg() {
        let (ctx, probe, _home, exe) = rig(None);
        let prepared = prepare(&ctx, &input(&exe, Value::Null))
            .await
            .expect("no helper is no refusal");
        assert_eq!(prepared.helper, None);
        assert_eq!(
            probe.calls(),
            vec!["settle-cancel session=None".to_string()]
        );
        assert!(!cfg_beside(&exe).exists());
        ctx.registry.end_if_current(APP, prepared.generation);
    }

    #[tokio::test]
    async fn empty_lists_write_only_the_base_lines() {
        let (ctx, probe, _home, exe) = rig(None);
        *probe.ensure_answer.lock().unwrap() = Some(ready(&probe));
        let helper = json!({ "shimPaths": [], "fixLines": [], "interfaceVersions": [] });
        let prepared = prepare(&ctx, &input(&exe, helper)).await.unwrap();
        let secret = probe.secret_text.lock().unwrap().clone();
        assert_eq!(
            fs::read_to_string(cfg_beside(&exe)).unwrap(),
            format!("port=40123\nappid=206060\nsecret={secret}\n")
        );
        ctx.registry.end_if_current(APP, prepared.generation);
    }

    #[tokio::test]
    async fn a_bridge_cause_marks_the_app_failed_then_offers_the_fallback() {
        let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::NotReady {
            status: "unreachable".to_string(),
        }));
        let answer = launch(&ctx, input(&exe, helper_with(&exe))).await;
        assert!(!answer.started);
        assert_eq!(answer.helper, None);
        assert_eq!(
            probe.calls(),
            vec![
                "settle-cancel session=None".to_string(),
                "ensure offline=false session=Some(\"launching\")".to_string(),
                "mark-failed 206060".to_string(),
            ]
        );
        assert_eq!(
            probe.frames(),
            vec![(
                "steamBridgeSetupRequired".to_string(),
                json!({ "appName": "206060", "reason": "unreachable", "fallbackAvailable": true })
            )]
        );
        nothing_held(&ctx);
    }

    #[tokio::test]
    async fn a_steam_state_cause_marks_nothing_and_offers_no_fallback() {
        for status in [
            "steam-not-running",
            "steam-not-signed-in",
            "other-session-playing",
        ] {
            let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::NotReady {
                status: status.to_string(),
            }));
            let answer = launch(&ctx, input(&exe, helper_with(&exe))).await;
            assert!(!answer.started, "{status}");
            assert!(
                !probe.calls().iter().any(|c| c.starts_with("mark-failed")),
                "{status} marks nothing"
            );
            assert_eq!(
                probe.frames(),
                vec![(
                    "steamBridgeSetupRequired".to_string(),
                    json!({ "appName": "206060", "reason": status, "fallbackAvailable": false })
                )],
                "{status}"
            );
            nothing_held(&ctx);
        }
    }

    #[tokio::test]
    async fn a_rejected_ensure_sends_nothing_and_marks_nothing() {
        let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::Rejected("steambridge:not-ready")));
        let answer = launch(&ctx, input(&exe, helper_with(&exe))).await;
        assert!(!answer.started);
        assert!(probe.frames().is_empty());
        assert!(!probe.calls().iter().any(|c| c.starts_with("mark-failed")));
        nothing_held(&ctx);
    }

    #[tokio::test]
    async fn a_cfg_refusal_marks_failed_sends_its_frame_and_writes_nothing() {
        let (ctx, probe, home, exe) = rig(None);
        *probe.ensure_answer.lock().unwrap() = Some(ready(&probe));
        // The exe is outside the app's own bottle.
        let outside = home.path().join("Elsewhere").join("Outside.exe");
        let answer = launch(&ctx, input(&outside, helper_with(&exe))).await;
        assert!(!answer.started);
        assert!(probe.calls().iter().any(|c| c == "mark-failed 206060"));
        let frames = probe.frames();
        assert_eq!(
            frames,
            vec![(
                "steamBridgeSetupRequired".to_string(),
                json!({
                    "appName": "206060",
                    "reason": "bridge-config-write-failed",
                    "fallbackAvailable": true
                })
            )]
        );
        // The secret is in no frame (T-96.2-14).
        let secret = probe.secret_text.lock().unwrap().clone();
        assert!(!frames[0].1.to_string().contains(&secret));
        assert!(!cfg_beside(&exe).exists());
        nothing_held(&ctx);
    }

    #[tokio::test]
    async fn a_launch_begun_while_quitting_starts_nothing() {
        let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::Rejected("unused")));
        ctx.shutdown.token().cancel();
        let answer = launch(&ctx, input(&exe, helper_with(&exe))).await;
        assert_eq!(answer, LaunchAnswer::refused_early());
        assert!(probe.calls().is_empty(), "no port is reached");
        assert!(ctx.registry.live_app_ids().is_empty());
    }
}
