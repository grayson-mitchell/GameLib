//! The production fills of the head's ports (97-07; 97-08 to 97-10 add theirs).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`KnownFixPorts`] | [`ProdKnownFixPorts`]: gamelib-wine's `run_wine_command` and winetricks install, gamelib-knownfix's `knownfix_apply_registry` and `knownfix_resolve_overlay_env` ops, in process, and the in-process PE scan |
//! | [`NoticePorts`] | [`ProdNoticePorts`]: the profile-language catalogue, the `log` facade and the shell's own toast |
//!
//! No new spawn path: every wine command and every winetricks verb is a gamelib-wine call, which spawns through the wine
//! context's `proc` seam as `SpawnClass::Helper` (so the `ChildSet` and the exit budget reclaim the child, T-97-17), and
//! each known-fix op holds its own `knownfix` shutdown registrant (`gamelib_knownfix::guarded`). A run carries a child of
//! the app's shutdown token, so a quit ends it. The provider answers the shell's [`KnownFixCtx`] (`None` before it is
//! installed, which every port reads as the fixed word [`NOT_READY`]).
//!
//! Secret hygiene (T-28-04): a known-fix failure carries a fixed word and logs nothing here; the notice port logs the
//! recorded notice lines only, none of which names a path or a setting beyond what the TypeScript's did.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gamelib_core::process::BoxFuture;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steaminstall::ports::Frontend;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::winetricks::install::install;
use gamelib_wine::winetricks::{is_verb_shape, HostLauncher, Session, Target, ToolSettings};
use serde_json::{json, Map, Value};

use super::notices;
use super::ports::{KnownFixPorts, NoticeHost, NoticePorts, WineRun};
use crate::maintenance::ports::Copies;
use crate::ports::PeScans;

/// What a port answers when the shell's known-fix context (and with it the wine core) is not installed yet.
pub const NOT_READY: &str = "steambridge:head-not-ready";

/// What a port answers for arguments the wine crate does not decode.
pub const BAD_ARGS: &str = "steambridge:head-bad-args";

/// The `gameStatusUpdate` channel: the renderer push and the in-process bus event share its name.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// The provider of the shell's known-fix context.
type KnownFixProvider = Box<dyn Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync>;

/// [`KnownFixPorts`] over gamelib-wine, gamelib-knownfix and the in-process PE scan.
pub struct ProdKnownFixPorts {
    ctx: KnownFixProvider,
    scans: Arc<dyn PeScans>,
    frontend: Arc<dyn Frontend>,
}

impl ProdKnownFixPorts {
    pub fn new(
        ctx: impl Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync + 'static,
        scans: Arc<dyn PeScans>,
        frontend: Arc<dyn Frontend>,
    ) -> ProdKnownFixPorts {
        ProdKnownFixPorts {
            ctx: Box::new(ctx),
            scans,
            frontend,
        }
    }
}

impl KnownFixPorts for ProdKnownFixPorts {
    fn run_wine(
        &self,
        settings: Value,
        command_parts: Vec<String>,
        wait: bool,
    ) -> BoxFuture<Result<WineRun, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let wine = ctx.wine.clone().ok_or(NOT_READY)?;
            // The `run` verb with the prefix check skipped, as the TypeScript's bridge steps ran: a non-CrossOver
            // fallback can never trigger a prefix verification of the global prefix.
            let args: WineCommandArgs = serde_json::from_value(json!({
                "gameSettings": settings,
                "commandParts": command_parts,
                "wait": wait,
                "protonVerb": "run",
                "skipPrefixCheckIKnowWhatImDoing": true,
            }))
            .map_err(|_| BAD_ARGS.to_string())?;
            let mut host = ctx.wine_host.clone();
            host.cancel = Some(wine.engine.shutdown.token().child_token());
            let result = run_wine_command(&wine, args, &host).await;
            Ok(WineRun {
                code: result.code,
                stderr: result.stderr,
            })
        })
    }

    fn winetricks_install(
        &self,
        settings: Value,
        app_id: String,
        verbs: Vec<String>,
    ) -> BoxFuture<Result<Vec<String>, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let wine = ctx.wine.clone().ok_or(NOT_READY)?;
            let view = serde_json::from_value::<GameSettingsView>(settings).ok();
            let launcher = HostLauncher {
                host: &ctx.wine_host,
            };
            let session = Session {
                ctx: &wine,
                host: &ctx.wine_host,
                launcher: &launcher,
            };
            let mut outcomes = Vec::with_capacity(verbs.len());
            for verb in &verbs {
                // One verb after another, never a batch; a verb that is no verb never reaches an argv and a failed
                // verb does not stop the rest.
                let outcome = match &view {
                    Some(view) if is_verb_shape(verb) => {
                        let target = Target {
                            runner: "steam",
                            app_name: &app_id,
                            settings: ToolSettings::Resolved(Box::new(view.clone())),
                        };
                        install(&session, &target, verb, None).await.as_str()
                    }
                    _ => "failed",
                };
                outcomes.push(outcome.to_string());
            }
            Ok(outcomes)
        })
    }

    fn apply_registry(
        &self,
        app_id: String,
        label: String,
        settings: Value,
        bottle_dir: Option<PathBuf>,
    ) -> BoxFuture<Result<(), String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            // The Steam bridge's registry step: Rust reads the Steam tier-2 profile (bundled and local only, never the
            // remote layer, T-97-16) and applies it into the bottle; values already in the bottle's registry files
            // are skipped and a timed-out `reg add` is killed (88-14).
            let args = json!({
                "appId": app_id,
                "label": label,
                "gameSettings": settings,
                "bottleDir": bottle_dir.map(|p| p.to_string_lossy().into_owned()),
            });
            gamelib_knownfix::dispatch("knownfix_apply_registry", &[args], &ctx)
                .await
                .map(|_| ())
        })
    }

    fn resolve_overlay_env(
        &self,
        app_id: String,
        label: String,
        wine_type: Option<String>,
        base_values: BTreeMap<String, String>,
    ) -> BoxFuture<Result<Value, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let args = json!({
                "appId": app_id,
                "label": label,
                "wineType": wine_type,
                "baseValues": base_values,
            });
            gamelib_knownfix::dispatch("knownfix_resolve_overlay_env", &[args], &ctx).await
        })
    }

    fn pe_imported_dlls(&self, exe: PathBuf) -> BoxFuture<Result<Value, String>> {
        let scans = Arc::clone(&self.scans);
        Box::pin(async move { scans.pe_imported_dlls(&exe) })
    }

    fn send_status(&self, payload: Value) {
        self.frontend.emit(STATUS_CHANNEL, payload.clone());
        self.frontend.bus(STATUS_CHANNEL, payload);
    }

    fn process_env(&self, key: &str) -> Option<String> {
        // The wine host's snapshot of the process environment, which the shell took (this crate reads no variable).
        let ctx = (self.ctx)()?;
        ctx.wine_host.env.get(key).map(str::to_string)
    }
}

/// [`NoticePorts`] over the profile-language catalogue ([`Copies`], `CatalogCopies` in the shell), the renderer's
/// frames ([`Frontend`]), the `log` facade the shell bridges into `gamelib.log`, and the shell's own toast, window,
/// display-ack table and counters ([`NoticeHost`]).
///
/// Dark until the 97.3 cutover (D-13): the replay (`tests/golden_notices.rs`) holds the notices' functions to the
/// recording through a scripted port, and this fill is a thin hand-off. A frame that finds no live window cannot be
/// told apart here (`Frontend::emit` answers nothing), so [`NoticePorts::show_dialog`] answers `true`, where the
/// TypeScript's `sendFrontendMessage` answered `false` for no window; the display ack is what says whether it showed.
pub struct ProdNoticePorts {
    copies: Arc<dyn Copies>,
    frontend: Arc<dyn Frontend>,
    host: Arc<dyn NoticeHost>,
    /// The highest notice seq handed out this boot (`steamInstallRuntime.noticeSeq.last`).
    seq_last: Mutex<f64>,
}

impl ProdNoticePorts {
    pub fn new(
        copies: Arc<dyn Copies>,
        frontend: Arc<dyn Frontend>,
        host: Arc<dyn NoticeHost>,
    ) -> ProdNoticePorts {
        ProdNoticePorts {
            copies,
            frontend,
            host,
            seq_last: Mutex::new(0.0),
        }
    }
}

impl NoticePorts for ProdNoticePorts {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.copies.t_unescaped(key, default, params)
    }

    fn info(&self, line: &str) {
        log::info!("{line}");
    }

    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }

    fn notify(&self, title: &str, body: &str) {
        self.host.toast(title, body);
        // The TypeScript's `notify()` line: the hand-off is all this can say, a delivery is not observable.
        log::info!("{}", notices::notify_line(title));
    }

    fn raise_main_window(&self) {
        self.host.raise_main_window();
    }

    fn new_ack_id(&self) -> String {
        self.host.new_ack_id()
    }

    fn track_ack(&self, ack_id: &str, line_prefix: &str) {
        let prefix = line_prefix.to_string();
        self.host.track_ack(
            ack_id,
            Box::new(move |result| log::info!("{}", notices::ack_line(&prefix, &result))),
        );
    }

    fn show_dialog(&self, title: &str, message: &str, ack_id: &str) -> bool {
        // Re-show a window GameLib itself hid for a game launch, then send the frame (`showDialogBoxModalAuto`).
        self.host.raise_for_in_app_dialog();
        self.frontend.emit(
            "showDialog",
            json!([title, message, "MESSAGE", Value::Null, ack_id]),
        );
        true
    }

    fn claim_drm_notice(&self, key: &str) -> bool {
        self.host.claim_drm_notice(key)
    }

    fn send_frame(&self, channel: &str, payload: Value) {
        self.frontend.emit(channel, payload);
    }

    fn send_status(&self, payload: Value) {
        self.frontend.emit(STATUS_CHANNEL, payload.clone());
        self.frontend.bus(STATUS_CHANNEL, payload);
    }

    fn library_title(&self, app_id: &str) -> String {
        self.host.library_title(app_id)
    }

    fn next_notice_seq(&self) -> Result<Value, String> {
        self.host.next_notice_seq()
    }

    fn notice_seq_last(&self) -> f64 {
        *self.seq_last.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_notice_seq_last(&self, last: f64) {
        *self.seq_last.lock().unwrap_or_else(|e| e.into_inner()) = last;
    }
}
