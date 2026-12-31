//! The Rust launch op (96.2-07 and 96.2-08, STM-04, D-06): the input it takes as data, the steps from the exit settle's
//! cancel to the `gamelib_bridge.cfg` write with every refusal, and the steps from the launch deadline's arm to the wine
//! spawn.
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
//! 4. write the cfg with the helper's own secret (96.2-02);
//! 5. arm the 180 s launch deadline with the session's effect, only when an install root resolved ([`arm_deadline`]);
//! 6. run the shared-redist step with the base `redistSettings` ([`redist_step`], `allowLogon: false`);
//! 7. mark the bottle's game running in the engine's ledger (with an install root);
//! 8. start the process monitor with the production server watch and attach it to the session (with an install root;
//!    without a monitor the deadline is stood down, 59-REVIEW CR-01);
//! 9. hold the launch record and set the bridge-running flag;
//! 10. spawn the wine launcher through [`super::ports::WineLaunch`] and answer `started: true`.
//!
//! Right after step 2 (96.4-15, D-964-07) the launch resolves the quit's `wineserver -k` for the session's per-game bottle
//! through the Stop's own chooser ([`crate::bottle::stop::quit_kill_for`], one engine thread of its own) and keeps it on
//! the record ([`super::registry::Registry::note_quit_kill`]), because the exit drain may make no engine op. A launch
//! that cannot resolve one still goes on, with one warn line.
//!
//! The op never waits for the game (RESEARCH Pattern 2, T-96.2-17): the wine child's exit is awaited by a task on the
//! session runtime that ends on the shutdown token. The monitor starts before the spawn, so a game that starts at once
//! is never missed (51-23); the deadline is armed before the redist step, so its 180 s cover a first-run prefix update.
//!
//! **A deadline that fires during a step ends the launch** (T-96.2-18). The engine's callback marks the session's record
//! `deadline_fired` the instant it wins ([`super::registry::Registry::deadline_fired`]); the op reads that, the session's
//! generation and the shutdown token after each step that awaits (the redist step, the ledger mark) and answers
//! `started: false` with nothing more done: no ledger mark, no launch record, no monitor, no spawn. The deadline's own
//! effects (kill, helper stop, clear, `done`, the dialog) end the record.
//!
//! **Q1 delta.** The TypeScript ran the known fixes, the DLL overrides and the DRM and overlay merges after the deadline
//! arm, so a slow one was inside the 180 s. The Rust op takes their result as input: they run in the head before the
//! helper ensure, outside the deadline. The op's own calls keep their recorded order
//! (`tests/fixtures/golden/launch_flow/deltas.json`).
//!
//! A refusal at 3 or 4 ends the session and answers `{ started: false }` with the TypeScript's reactions:
//! - a rejected ensure sends nothing and marks nothing (WR-01: it says nothing about this game's bridge);
//! - a Steam-state cause (`steam-not-running`, `steam-not-signed-in`, `other-session-playing`) sends
//!   `steamBridgeSetupRequired` with `fallbackAvailable: false` and marks nothing: it is about Steam, and the next Play
//!   retries the bridge;
//! - any other not-ready status marks the app bridge-failed and sends the frame with `fallbackAvailable: true`;
//! - a cfg write error marks it failed and sends `bridge-config-write-failed`.
//!
//! A wine launcher that cannot be spawned takes the reject arm ([`super::effects::on_launch_rejected`], 96.2-09): the
//! deadline is cancelled with `launch-error`, the selection cleared, the ledger marked stopped, the record released, the
//! failure reported by arm and the monitor told the launcher is gone. The op answers `started: false`.
//!
//! **A second Play supersedes the first** (96.2-09): `Registry::begin` replaces the record, and the old session's monitor
//! is cancelled silently first ([`prepare`], no `on_stopped`, no `done`); the old wine child's late exit, the old
//! monitor's late callbacks and the old server watch all name the old generation, so they change nothing, and the new
//! launch arms its own deadline (the engine supersedes the old one).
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
use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Registrant;
use gamelib_proc::kill_tree::{signal_stamped_pid, StampedPid, StampedSignal};
use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};
use gamelib_wine::wine_cmd::command::MAX_COMMAND_PARTS;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::wine_cmd::WineKind;
use serde::Deserialize;
use serde_json::{json, Value};

use super::cfg::{write_bridge_config, CfgRequest};
use super::effects::{
    arm_deadline, end_unmonitored, on_launch_rejected, on_wine_exit, send_spawned,
    stand_down_without_monitor, SessionEvents, FAILURE_WINE_SPAWN,
};
use super::monitor::{
    derive_prefixes, matched_processes, send_status, start_monitor, while_syncing, MonitorSpec,
};
use super::ports::{
    CrashSink, EnsureAnswer, PidSink, SaveSyncOutcome, SaveSyncStart, WineExit, WineLaunchSpec,
    WineSpawnClass,
};
use super::reactions::{ReactionPlan, Reactions};
use super::registry::{Generation, PidKind, SessionArms, SessionPid};
use super::server_watch::{off_runtime, BridgeServerWatch, ServerWatch};
use super::SessionCtx;
use crate::bottle::ops::PATH_MAX;
use crate::bottle::redist_step::redist_step;
use crate::bottle::stop::quit_kill_for;
use crate::bottle::BottleFacts;
use crate::head::wine_log::is_confined_wine_log;
use crate::helper::cloud_sync::{CloudOff, CloudVerdict, HasCloud};
use crate::helper::spawn::SpawnError;
use crate::ops::utf16_len;

/// The word a refused launch input answers (`steambridge_launch:bad-args`). The wire op of that name is retired (97.3-17): the
/// head decodes and runs its input in process, and the word stays the golden fixtures' and the gates' spelling.
pub const LAUNCH_ERR_WORD: &str = "steambridge_launch";

/// The registrant a launch holds while it runs, before and beside the session's own.
const LAUNCH_REGISTRANT: &str = "steambridge-session-launch";

/// The registrant the shared-redist step's thread holds while the pass runs.
const REDIST_REGISTRANT: &str = "steambridge-session-redist";

/// The registrant a running-games ledger call's thread holds while it runs.
const LEDGER_REGISTRANT: &str = "steambridge-session-ledger";

/// The registrant the quit kill's resolution thread holds while it runs (96.4-15).
const QUIT_KILL_REGISTRANT: &str = "steambridge-quit-kill";

/// The engine ops of the running-games ledger.
pub(super) const LEDGER_RUNNING_OP: &str = "engine_ledger_mark_running";
pub(super) const LEDGER_STOPPED_OP: &str = "engine_ledger_mark_stopped";

/// The frame a refused launch sends the renderer.
pub const SETUP_REQUIRED_FRAME: &str = "steamBridgeSetupRequired";

/// The `reason` of a cfg write refusal's frame.
pub const CFG_WRITE_FAILED_REASON: &str = "bridge-config-write-failed";

/// The most wine command parts: the wine command's own bound.
pub const COMMAND_PARTS_MAX: usize = MAX_COMMAND_PARTS;
/// The most characters (UTF-16 units) of one command part: the wine command's own bound.
pub const COMMAND_PART_MAX: usize = 4096;
/// The most shims a launch places a cfg beside.
pub const SHIM_PATHS_MAX: usize = 8;
/// The most known-fix lines.
pub const FIX_LINES_MAX: usize = 64;
/// The longest known-fix line, in UTF-16 units.
pub const FIX_LINE_MAX: usize = 1024;
/// The most interface-version pairs.
pub const INTERFACE_VERSIONS_MAX: usize = 64;
/// The longest family or version text of an interface-version pair, in UTF-16 units.
pub const INTERFACE_TEXT_MAX: usize = 256;
/// The longest game title, in UTF-16 units.
pub const TITLE_MAX: usize = 512;
/// The most bytes the shared-redist step's settings may serialise to.
pub const REDIST_SETTINGS_BYTES_MAX: usize = 65536;
/// The most environment entries of the launch settings.
pub const ENV_ENTRIES_MAX: usize = 256;
/// The longest environment key or value, in UTF-16 units.
pub const ENV_TEXT_MAX: usize = 4096;
/// The most overlay shim lines.
pub const OVERLAY_LINES_MAX: usize = 64;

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
    /// The reactions this launch runs in process (97.2-08, the operator's decision for RESEARCH Open Question 1). Never on
    /// the wire: `serde(skip)` means the decode neither reads nor admits it, so only an in-process caller (97.3) can set it,
    /// and the IPC contract and `deny_unknown_fields` stay as they were. Every launch carries one (97.3-13): a plain
    /// launch carries the default plan, which reacts to nothing, and a launch decoded from the wire op gets that default.
    #[serde(skip)]
    pub plan: ReactionPlan,
}

impl LaunchInput {
    /// The input's bounds (T-96.2-13), in UTF-16 code units as zod's `.length` counts them: a Steam appId of one to ten
    /// digits, a title, command parts, shim paths, fix lines, interface versions, overlay lines and settings
    /// environment entries within their caps, every path within [`PATH_MAX`], the redist settings within
    /// [`REDIST_SETTINGS_BYTES_MAX`] bytes of JSON, and facts within [`BottleFacts::within_bounds`].
    pub fn within_bounds(&self) -> bool {
        let text_ok = |s: &String, max: usize| utf16_len(s) <= max;
        let path_ok = |s: &String| text_ok(s, PATH_MAX);
        let app_id_ok = crate::app_id::is_steam_app_id(&self.app_id);
        let helper_ok = self.helper.as_ref().is_none_or(|h| {
            h.shim_paths.len() <= SHIM_PATHS_MAX
                && h.shim_paths.iter().all(path_ok)
                && h.fix_lines.len() <= FIX_LINES_MAX
                && h.fix_lines.iter().all(|l| text_ok(l, FIX_LINE_MAX))
                && h.interface_versions.len() <= INTERFACE_VERSIONS_MAX
                && h.interface_versions.iter().all(|v| {
                    text_ok(&v.family, INTERFACE_TEXT_MAX)
                        && text_ok(&v.version, INTERFACE_TEXT_MAX)
                })
        });
        let settings = &self.settings;
        let settings_ok = settings.environment_options.len() <= ENV_ENTRIES_MAX
            && settings
                .environment_options
                .iter()
                .all(|e| text_ok(&e.key, ENV_TEXT_MAX) && text_ok(&e.value, ENV_TEXT_MAX))
            && path_ok(&settings.wine_prefix);
        // A value that cannot be written out is not within any bound.
        let redist_ok = serde_json::to_string(&self.redist_settings)
            .is_ok_and(|text| text.len() <= REDIST_SETTINGS_BYTES_MAX);
        // Every arm runs in the game's own per-game bottle (the shared bridge bottle is retired): the settings name
        // `bridge_bottle_name_for(appId)` and no other (D-11).
        let own_bottle_ok = bridge_bottle_name_for(&self.app_id)
            .is_some_and(|name| name == settings.wine_crossover_bottle);
        app_id_ok
            && own_bottle_ok
            && text_ok(&self.title, TITLE_MAX)
            && path_ok(&self.exe_path)
            && self.install_root.as_ref().is_none_or(path_ok)
            && path_ok(&self.start_folder)
            && helper_ok
            && settings_ok
            && redist_ok
            && self.command_parts.len() <= COMMAND_PARTS_MAX
            && self
                .command_parts
                .iter()
                .all(|p| text_ok(p, COMMAND_PART_MAX))
            && self.facts.within_bounds()
            && self.wine_log.as_ref().is_none_or(|w| path_ok(&w.path))
            && self.overlay_shim_lines.len() <= OVERLAY_LINES_MAX
            && self
                .overlay_shim_lines
                .iter()
                .all(|l| text_ok(l, FIX_LINE_MAX))
    }

    /// The input's paths against the places GameLib owns (D-11), which [`LaunchInput::within_bounds`] cannot see because
    /// they depend on the host: the wine log, when there is one, is confined to a GameLib trace root under `app_folder`
    /// in one of its two name shapes ([`is_confined_wine_log`]), and the `winePrefix` is confined by the wine that reads
    /// it ([`prefix_confined`]): the game's own bottle folder under `home` on a prefix-reading wine, ignored on CrossOver.
    /// An empty `home` or `app_folder` (a context nobody filled) confines nothing and so refuses what depends on it.
    pub fn within_paths(&self, home: &Path, app_folder: &Path) -> bool {
        let log_ok = self
            .wine_log
            .as_ref()
            .is_none_or(|w| is_confined_wine_log(app_folder, Path::new(&w.path)));
        log_ok && prefix_confined(&self.settings, &self.app_id, home)
    }
}

/// Whether the settings' `winePrefix` is confined to the places GameLib owns (D-11), by the wine that reads it.
///
/// On the CrossOver wine the prefix is inert: `CX_BOTTLE` selects the bottle (`gamelib-wine` sets no `WINEPREFIX` for
/// it) and [`LaunchInput::within_bounds`] already pins `wineCrossoverBottle` to the app's own, so any `winePrefix` passes.
/// That is the shape both heads send on the CrossOver arm, which carries the user's stored global prefix (CR-01). On
/// every other wine (wine, proton, toolkit) the prefix becomes `WINEPREFIX`, so it must be exactly the game's own bottle
/// folder under an absolute `home` ([`bottle_dir`], compared lexically); the empty prefix names no bottle and is refused
/// there too. `home` is a macOS path, so "absolute" is `has_root`, which does not ask for a Windows drive.
pub fn prefix_confined(settings: &GameSettingsView, app_id: &str, home: &Path) -> bool {
    if settings.wine_version.kind == WineKind::Crossover {
        return true;
    }
    home.has_root()
        && bridge_bottle_name_for(app_id)
            .is_some_and(|name| Path::new(&settings.wine_prefix) == bottle_dir(home, &name))
}

/// Decodes the op's one argument object, strictly and within bounds. A member the type does not name, a missing member,
/// a wrong type and any bound exceeded answer `steambridge_launch:bad-args`, before any step runs.
pub fn decode_launch_input(args: &[Value]) -> Result<LaunchInput, String> {
    let input = crate::ops::decode::<LaunchInput>(LAUNCH_ERR_WORD, args)?;
    if !input.within_bounds() {
        return Err(format!("{LAUNCH_ERR_WORD}:bad-args"));
    }
    Ok(input)
}

/// What the launch op answers. `started` is `true` only once the wine child is spawned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchAnswer {
    /// The game's wine process was started.
    pub started: bool,
    /// The session the launch began, `None` when it refused before beginning one.
    pub generation: Option<Generation>,
    /// The status word of the ready helper (`ready` or `fallback-identity`), `None` when the launch had no helper or
    /// did not start. The head reads it for its limited-functionality notice.
    pub helper: Option<&'static str>,
    /// The Steam Cloud verdict that helper was spawned under ([`CloudVerdict::NOT_ASKED`] with no helper), for the
    /// head's cloud notice (261230-vn4). Not in the op's reply.
    pub cloud: CloudVerdict,
}

impl LaunchAnswer {
    /// A launch that did not start and began no session.
    fn refused_early() -> LaunchAnswer {
        LaunchAnswer {
            started: false,
            generation: None,
            helper: None,
            cloud: CloudVerdict::NOT_ASKED,
        }
    }
}

/// A launch that got past the cfg write: what the steps from the deadline arm on continue from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The session the launch began.
    pub generation: Generation,
    /// The app's own per-game bottle, derived once in [`prepare`] (the only place a session begins), so the steps after
    /// it neither re-derive it nor handle a `None` that cannot happen there.
    pub bottle: String,
    /// The ready helper's status word, `None` for a launch with no helper.
    pub helper: Option<&'static str>,
    /// The Steam Cloud verdict that helper was spawned under, [`CloudVerdict::NOT_ASKED`] with no helper.
    pub cloud: CloudVerdict,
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

    // Read before `begin` replaces the record: the last launch's game is the one proof that lets the helper it left
    // keep its Steam Cloud verdict (261230-vn4).
    let game_running = game_still_running(ctx, app_id);

    // 2. The session begins. A second Play of a live appId supersedes it: the old session's monitor ends silently, with no
    //    `on_stopped` and no `done`, before the new one starts (its late exit, stop and server events name the old
    //    generation and change nothing).
    let old_monitor = ctx.registry.current_monitor(app_id);
    let begun = ctx
        .registry
        .begin(&ctx.shutdown, app_id, &bottle_name, input.facts.clone());
    let generation = begun.generation;
    if begun.superseded.is_some() {
        if let Some(handle) = old_monitor {
            handle.cancel();
        }
        log::info!(
            "Steam {app_id}: launch: superseded the live session; its monitor is stood down"
        );
    }
    // A refusal ends the session it began and says no helper is ready: the head's notice is for a launch that goes on.
    let refuse = || {
        ctx.registry.end_if_current(app_id, generation);
        LaunchAnswer {
            started: false,
            generation: Some(generation),
            helper: None,
            cloud: CloudVerdict::NOT_ASKED,
        }
    };

    // 2b. The quit's `wineserver -k` is resolved now, through the Stop's own chooser, and kept on the record (96.4-15,
    //     D-964-07): the exit drain may make no engine op, so a quit at any later moment finds it already there. It runs
    //     before anything spawns, for every launch arm. A launch that cannot resolve one still launches: the stamped pass
    //     at quit ends such a session by its recorded pids alone.
    let resolved = {
        let (engine, home, id, facts) = (
            ctx.engine.clone(),
            ctx.user_home.clone(),
            input.app_id.clone(),
            input.facts.clone(),
        );
        off_runtime(&ctx.shutdown, QUIT_KILL_REGISTRANT, move || {
            quit_kill_for(engine.as_ref(), &home, &id, &facts)
        })
        .await
    };
    match resolved {
        Ok(Some(kill)) => {
            ctx.registry.note_quit_kill(app_id, generation, kill);
        }
        Ok(None) | Err(_) => log::warn!(
            "Steam {app_id}: launch: no quit wineserver resolved; a quit ends this session by its recorded pids only"
        ),
    }
    if quitting(ctx) {
        return Err(refuse());
    }

    // A launch with no helper (no-steam-api, withheld, DRM, without Steam) skips the ensure and the cfg entirely.
    let Some(helper) = &input.helper else {
        return Ok(Prepared {
            generation,
            bottle: bottle_name,
            helper: None,
            cloud: CloudVerdict::NOT_ASKED,
        });
    };

    // 3. The helper is ensured, unless a Stop or a newer launch has already taken the session.
    if !ctx.registry.is_current(app_id, generation) {
        return Err(ends_here(ctx, app_id, generation));
    }
    let ensured = ctx.helper.ensure(app_id, input.offline, game_running).await;
    let (status, port, secret, cloud) = match ensured {
        // 96 IN-08: the one rejected word that is about this game's bridge. The helper is not there, so the player
        // gets the same setup notice and fallback offer as for an unreachable helper.
        EnsureAnswer::Rejected(word) if word == SpawnError::HelperMissing.word() => {
            log::warn!("Steam {app_id}: launch: {word}, not launching");
            ctx.library.mark_failed(app_id).await;
            send_setup_required(ctx, app_id, "unreachable", true);
            return Err(refuse());
        }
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
            cloud,
        } => (status, port, secret, cloud),
    };
    // 3b. The saves Steam syncs by folder reach the bottle before the game starts. The helper is up, so a launch that
    //     ends here is handled with the ones below.
    let helper_cloud = cloud;
    let cloud = if ctx.registry.is_current(app_id, generation) {
        // The record forgets a game whose monitor gave up or whose Stop was refused, so the processes are asked too.
        let game_running =
            game_running || (cloud.is_ready() && game_process_open(ctx, input, &bottle_name).await);
        let (registry, id) = (ctx.registry.clone(), input.app_id.clone());
        let current = || ctx.registry.is_current(app_id, generation);
        let work = ctx.saves.before_game(SaveSyncStart {
            app_id: input.app_id.clone(),
            title: input.title.clone(),
            generation,
            cloud_ready: cloud.is_ready(),
            game_running,
            still_current: Arc::new(move || registry.is_current(&id, generation)),
        });
        let (saves, shown) = while_syncing(ctx, app_id, current, work).await;
        if shown && current() {
            send_status(ctx, app_id, "launching");
        }
        if saves == SaveSyncOutcome::Failed {
            CloudVerdict::Off {
                reason: CloudOff::NotSynced,
                has_cloud: HasCloud::Yes,
            }
        } else {
            cloud
        }
    } else {
        cloud
    };
    // A Stop that landed before the ensure began its stop generation did not overtake it, so the helper it answers
    // with is nobody's: it is ended here. A newer launch owns the appId's helper and keeps it.
    if !ctx.registry.is_current(app_id, generation) {
        if ctx.registry.generation_of(app_id).is_none() {
            ctx.helper.stop(app_id).await;
        }
        return Err(ends_here(ctx, app_id, generation));
    }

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
        // No game will use the helper, so with cloud on it must not be there for a later launch to reuse.
        if helper_cloud.is_ready() && ctx.registry.is_current(app_id, generation) {
            ctx.helper.stop(app_id).await;
        }
        ctx.library.mark_failed(app_id).await;
        send_setup_required(ctx, app_id, CFG_WRITE_FAILED_REASON, true);
        return Err(refuse());
    }
    Ok(Prepared {
        generation,
        bottle: bottle_name,
        helper: Some(status.as_str()),
        cloud,
    })
}

/// `true` when a process of the game is open, or when that cannot be told: its saves are then not touched.
async fn game_process_open(ctx: &SessionCtx, input: &LaunchInput, bottle: &str) -> bool {
    let Some(root) = input.install_root.as_deref().filter(|r| !r.is_empty()) else {
        return true;
    };
    let Some(prefixes) = derive_prefixes(&bottle_dir(&ctx.user_home, bottle), Path::new(root))
    else {
        return true;
    };
    match ctx.lister.list().await {
        Ok(listing) => !matched_processes(&listing, &prefixes).is_empty(),
        Err(_) => true,
    }
}

/// `true` only while a process the last launch's monitor matched as the game is alive under the start stamp it was
/// matched with. Anything less (no monitor, a game already gone, a reused pid) is not proof.
fn game_still_running(ctx: &SessionCtx, app_id: &str) -> bool {
    ctx.registry
        .game_pids(app_id)
        .iter()
        .any(|game| gamelib_proc::probe::start_time(game.pid) == Some(game.stamp))
}

/// `true` while `generation` is the session the launch is still running: the app is not quitting, the record is the
/// one `app_id` holds, and its launch deadline has not fired.
fn still_going(ctx: &SessionCtx, app_id: &str, generation: Generation) -> bool {
    !quitting(ctx)
        && ctx.registry.is_current(app_id, generation)
        && !ctx.registry.deadline_fired(app_id, generation)
}

/// A launch that ends where it stands. A deadline that fired owns the record now (its effects end it, with the kill, the
/// clear, the `done` and the dialog), and a session a newer launch or a Stop replaced is not this launch's to end; only
/// a quit leaves a record the launch itself must drop.
fn ends_here(ctx: &SessionCtx, app_id: &str, generation: Generation) -> LaunchAnswer {
    // A launch that goes no further has no event to come: its reactions are dropped.
    ctx.reactions.remove(app_id, generation);
    if quitting(ctx) {
        ctx.registry.end_if_current(app_id, generation);
    }
    LaunchAnswer {
        started: false,
        generation: Some(generation),
        helper: None,
        cloud: CloudVerdict::NOT_ASKED,
    }
}

/// Runs the shared-redist step on a plain OS thread (the pass is synchronous and may download for minutes) and returns
/// when it is over. It never fails the launch: a pass that could not run is a warning and the launch goes on.
async fn run_redist_step(ctx: &SessionCtx, input: &LaunchInput) {
    let run = ctx.redist.clone();
    let app_id = input.app_id.clone();
    let settings = input.redist_settings.clone();
    let ran = off_runtime(&ctx.shutdown, REDIST_REGISTRANT, move || {
        // Play passes no `allowLogon`: it can reuse an open session but never opens an authenticated logon (Phase 54).
        redist_step(&|args| run.run(args), &app_id, settings, false)
    })
    .await;
    if let Err(word) = ran {
        log::warn!(
            "Steam {}: launch: the shared redist step did not run ({word}), launching anyway",
            input.app_id
        );
    }
}

/// One call of the engine's running-games ledger, on a plain OS thread (96.1 CR-01). `true` when the engine recorded it.
pub(super) async fn ledger_mark(
    ctx: &SessionCtx,
    op: &'static str,
    bottle: &str,
    app_id: &str,
) -> bool {
    let engine = ctx.engine.clone();
    let args = json!({ "bottleName": bottle, "key": app_id });
    match off_runtime(&ctx.shutdown, LEDGER_REGISTRANT, move || {
        engine.op(op, args)
    })
    .await
    {
        Ok(Ok(reply)) if op == LEDGER_STOPPED_OP || reply == Value::Bool(true) => true,
        Ok(Ok(_)) | Ok(Err(_)) => {
            log::warn!("Steam {app_id}: launch: the running-games ledger refused {op}");
            false
        }
        Err(word) => {
            log::warn!(
                "Steam {app_id}: launch: the running-games ledger call did not run ({word})"
            );
            false
        }
    }
}

/// Waits for the wine child on the session runtime and routes how it ended to [`on_wine_exit`] (96.2-09). It holds no
/// registrant while it waits (the session's own record holds one for as long as the session lives) and ends at once on
/// the shutdown token, so a game that runs for hours never holds up a quit.
fn watch_exit(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
    exit: BoxFuture<WineExit>,
) {
    let Some(tasks) = ctx.tasks() else {
        log::warn!("Steam {app_id}: launch: the session runtime is unavailable, the launcher's exit is not watched");
        return;
    };
    let ctx = ctx.clone();
    let app_id = app_id.to_string();
    let token = ctx.shutdown.token();
    tasks.spawn(async move {
        tokio::select! {
            ended = exit => on_wine_exit(&ctx, &app_id, generation, ended).await,
            () = token.cancelled() => {}
        }
    });
}

/// Holds the reactions of an in-process launch under `(app_id, generation)`, built over the context's effects, shutdown and
/// session runtime. Nothing (a warning) when the session runtime cannot be had: the launch then runs with no reactions.
pub(super) fn register_reactions(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    plan: ReactionPlan,
) {
    let Some(handle) = ctx.tasks() else {
        log::warn!("Steam {app_id}: launch: the session runtime is unavailable, the reactions are not registered");
        return;
    };
    let reactions = Reactions::new(
        app_id,
        plan,
        ctx.reaction_effects.clone(),
        ctx.shutdown.clone(),
        handle,
    );
    ctx.reactions.insert(app_id, generation, reactions);
}

/// The launch op (see the module docs): everything from the settle's cancel to the wine spawn. `Err`-free: a launch that
/// did not start answers `started: false` and leaves nothing registered but what a fired deadline's effects still end.
pub async fn launch(ctx: &Arc<SessionCtx>, input: LaunchInput) -> LaunchAnswer {
    let prepared = match prepare(ctx, &input).await {
        Err(answer) => return answer,
        Ok(prepared) => prepared,
    };
    let generation = prepared.generation;
    let app_id = input.app_id.as_str();
    let bottle = prepared.bottle.clone();
    let install_root = input
        .install_root
        .as_deref()
        .filter(|root| !root.is_empty());

    // 5. The deadline is armed before the redist step, so its 180 s cover a first-run prefix update and the redists.
    //    It needs a monitor to be cancellable, so with no install root there is none (and nothing to stand down).
    match install_root {
        Some(_) => {
            // An engine that refuses the arm leaves the launch without a deadline, as it was before the deadline existed.
            let _ = arm_deadline(ctx, app_id, generation);
        }
        None => {
            log::info!("Steam {app_id}: launch: no install root, no process monitor, so no launch deadline is armed");
            stand_down_without_monitor(ctx, app_id, generation);
        }
    }
    if !still_going(ctx, app_id, generation) {
        return ends_here(ctx, app_id, generation);
    }

    // 6. The shared-redist step. A deadline that fires inside it ends the launch (T-96.2-18).
    run_redist_step(ctx, &input).await;
    if !still_going(ctx, app_id, generation) {
        return ends_here(ctx, app_id, generation);
    }

    // 7. The running-games ledger, so the engine switch knows the bottle is in use (only a launch with a monitor).
    if install_root.is_some() {
        ledger_mark(ctx, LEDGER_RUNNING_OP, &bottle, app_id).await;
    }
    if !still_going(ctx, app_id, generation) {
        return ends_here(ctx, app_id, generation);
    }

    // 8a. An in-process launch's reactions are registered before the monitor starts and the child is spawned, so no event
    //     of the session can arrive unregistered (97.2-08). A plain launch registers the default plan, which reacts to
    //     nothing (97.3-13).
    register_reactions(ctx, app_id, generation, input.plan);

    // 8. The monitor starts before the wine child is spawned, so a game that starts at once is never missed (51-23).
    let monitor = match install_root {
        Some(root) => {
            let server_watch: Option<Arc<dyn ServerWatch>> = BridgeServerWatch::new(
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
                install_path: PathBuf::from(root),
                bottle_dir: bottle_dir(&ctx.user_home, &bottle),
                server_watch,
                poll_interval_ms: None,
                waiting: None,
            };
            let started = start_monitor(
                ctx,
                spec,
                SessionEvents::new(ctx.clone(), app_id, generation),
            );
            match &started {
                Some(handle) => {
                    ctx.registry
                        .attach_monitor(app_id, generation, handle.clone());
                }
                None => {
                    // 59-REVIEW CR-01: nothing but a live monitor can cancel the deadline at first match.
                    stand_down_without_monitor(ctx, app_id, generation);
                    log::warn!("Steam {app_id}: launch: no process monitor started, the helper outlives the game until the app quits");
                }
            }
            started
        }
        None => {
            log::warn!(
                "Steam {app_id}: launch: no install root resolved, no process monitor started"
            );
            None
        }
    };

    // 9. The launch record is held and the bridge is marked running.
    if !ctx.registry.hold_launch_record(app_id, generation) {
        // A Stop or a newer launch took the record while the launch was setting up: nothing of it is left to start.
        if let Some(handle) = monitor {
            handle.cancel();
        }
        return ends_here(ctx, app_id, generation);
    }
    ctx.library.set_running(app_id, true);
    // The arm and the monitor are kept with the record: the exit reactions read them back.
    ctx.registry.note_launch(
        app_id,
        generation,
        SessionArms {
            without_steam: input.arms.without_steam,
            drm: input.arms.drm,
            overlay: input.arms.overlay,
        },
        monitor.is_some(),
    );

    // 10. The wine launcher is spawned from data and never awaited. A Stop on another thread may have taken the record
    //     since step 9: the launch re-checks right before it spawns, so a stopped launch starts no child (96.2 WR-05).
    if !ctx.registry.is_current(app_id, generation) {
        log::info!("Steam {app_id}: launch: the session ended before the wine launcher was spawned; not spawning it");
        if let Some(handle) = monitor {
            handle.cancel();
        }
        return ends_here(ctx, app_id, generation);
    }
    let spec = WineLaunchSpec {
        app_id: app_id.to_string(),
        generation,
        settings: input.settings,
        command_parts: input.command_parts,
        start_folder: input.start_folder,
        wait: false,
        proton_verb: "run",
        skip_prefix_check: true,
        wine_log: input.wine_log.map(|log| log.path),
        forward_shim_trace: input.arms.overlay,
        pid_sink: wine_pid_sink(ctx, app_id, generation),
        crash_sink: wine_crash_sink(ctx, app_id, generation),
        // D-07: a bridged game's launcher stops with GameLib.
        spawn_class: WineSpawnClass::Helper,
    };
    match ctx.wine.spawn(spec) {
        Ok(child) => {
            watch_exit(ctx, app_id, generation, child.exit);
            send_spawned(ctx, app_id, generation, monitor.is_some());
            log::info!("Steam {app_id}: launch: the wine launcher is started");
            LaunchAnswer {
                started: true,
                generation: Some(generation),
                helper: prepared.helper,
                cloud: prepared.cloud,
            }
        }
        Err(word) => {
            log::warn!("Steam {app_id}: launch: the wine launcher could not be started ({word})");
            on_launch_rejected(ctx, app_id, generation, FAILURE_WINE_SPAWN).await;
            // With a monitor, the monitor's end ends the session; with none nothing else ever would, and the record
            // (and a ready helper) would outlive the failed launch until the app quits (the Pitfall 9 shape).
            if monitor.is_none() {
                end_unmonitored(ctx, app_id, generation).await;
            }
            LaunchAnswer {
                started: false,
                generation: Some(generation),
                helper: None,
                cloud: CloudVerdict::NOT_ASKED,
            }
        }
    }
}

/// Where the wine launcher's stamped pid goes the moment the child has started (96.2-13): on `generation`'s record, as
/// [`PidKind::WineChild`], so the quit drain can end exactly that process. The record is generation-checked, so a pid of
/// a superseded or ended session lands nowhere, and such a child has no session left to end it (a Stop took the record
/// between the launch's last check and the spawn, 96.2 WR-05): it is ended here ([`end_orphan`]). Holds the registry
/// only, never the context, so the sink the production port keeps for the child's life does not keep the session alive.
fn wine_pid_sink(ctx: &SessionCtx, app_id: &str, generation: Generation) -> PidSink {
    let registry = ctx.registry.clone();
    let app_id = app_id.to_string();
    Arc::new(move |pid| {
        let recorded = registry.record_pid(
            &app_id,
            generation,
            SessionPid {
                kind: PidKind::WineChild,
                pid,
            },
        );
        if !recorded {
            end_orphan(&app_id, pid);
        }
    })
}

/// Where the launcher's output reports Wine's crash line (quick 261224-e7i): on `generation`'s record, so a line of a
/// superseded or ended session marks nothing. Holds the registry only, as [`wine_pid_sink`] does.
fn wine_crash_sink(ctx: &SessionCtx, app_id: &str, generation: Generation) -> CrashSink {
    let registry = ctx.registry.clone();
    let app_id = app_id.to_string();
    Arc::new(move || registry.note_crash_logged(&app_id, generation))
}

/// Ends a wine launcher whose session is gone: one stamped, non-blocking signal to exactly that pid (never a group, never
/// a tree, and only while the pid still carries the stamp it started with), through `gamelib-proc`'s one implementation.
/// The bottle's wineserver and the game's own processes are the Stop that took the record's to end; this is only the
/// launcher the Stop could not see because it was not yet spawned or not yet recorded.
fn end_orphan(app_id: &str, pid: StampedPid) {
    let outcome = signal_stamped_pid(pid, StampedSignal::Kill);
    log::info!(
        "Steam {app_id}: launch: the wine launcher started after its session ended; ended it ({outcome:?})"
    );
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
    use crate::helper::cloud_sync::HasCloud;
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
        /// The `game_running` of every ensure, in order.
        running_seen: Mutex<Vec<bool>>,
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
        fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { false })
        }

        fn ensure(&self, app_id: &str, offline: bool, running: bool) -> BoxFuture<EnsureAnswer> {
            self.running_seen.lock().unwrap().push(running);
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
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop {app_id}"));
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
    fn rig(
        answer: Option<EnsureAnswer>,
    ) -> (Arc<SessionCtx>, Arc<Probe>, tempfile::TempDir, PathBuf) {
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
            running_seen: Mutex::new(Vec::new()),
        });
        let ctx = ctx
            .with_platform("darwin")
            .with_frontend(probe.clone())
            .with_bottle(probe.clone())
            .with_helper(probe.clone())
            .with_library(probe.clone())
            .with_user_home(home.path().to_path_buf());
        (Arc::new(ctx), probe, home, exe)
    }

    fn ready(probe: &Probe) -> EnsureAnswer {
        let secret = new_secret().unwrap();
        *probe.secret_text.lock().unwrap() = secret.as_str().to_string();
        EnsureAnswer::Ready {
            status: ReadyStatus::Ready,
            port: 40123,
            secret,
            cloud: CloudVerdict::Ready {
                has_cloud: HasCloud::Yes,
            },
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
        // The first two calls are the steps this test is about; this rig has no wine port, so the spawn is refused and
        // the reject arm marks the app failed (96.2-09).
        assert_eq!(
            probe.calls()[..2],
            [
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
        for word in [
            "steambridge:not-ready",
            "steambridge:shutting-down",
            "helper:spawn-failed",
            "helper:no-runtime",
            "helper:stopped",
        ] {
            let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::Rejected(word)));
            let answer = launch(&ctx, input(&exe, helper_with(&exe))).await;
            assert!(!answer.started, "{word}");
            assert!(probe.frames().is_empty(), "{word}");
            assert!(
                !probe.calls().iter().any(|c| c.starts_with("mark-failed")),
                "{word} marks nothing"
            );
            nothing_held(&ctx);
        }
    }

    /// 96 IN-08: a helper that is not there is this build's bridge failing, so the player still gets the setup notice.
    #[tokio::test]
    async fn a_missing_helper_marks_failed_and_sends_one_setup_frame() {
        let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::Rejected("helper:helper-missing")));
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
        // The ready helper is stopped, not left for a later Play to reuse.
        assert_eq!(
            probe
                .calls()
                .iter()
                .filter(|c| *c == "helper-stop 206060")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn the_ensure_is_told_the_game_runs_only_while_a_matched_process_is_alive() {
        let (ctx, probe, _home, exe) = rig(Some(EnsureAnswer::Rejected("unused")));
        let own = std::process::id();
        let stamp = gamelib_proc::probe::start_time(own).expect("this process has a start time");
        for (matched, running) in [
            // No session before this Play.
            (None, false),
            // A game process still alive under the stamp it was matched with.
            (Some(stamp), true),
            // The pid now belongs to another process.
            (Some(stamp + 1), false),
        ] {
            if let Some(stamp) = matched {
                let begun = ctx.registry.begin(
                    &ctx.shutdown,
                    APP,
                    "GameLibSteamBridge-206060",
                    BottleFacts::default(),
                );
                assert!(ctx.registry.record_pid(
                    APP,
                    begun.generation,
                    SessionPid {
                        kind: PidKind::Game,
                        pid: StampedPid { pid: own, stamp },
                    }
                ));
            }
            *probe.ensure_answer.lock().unwrap() = Some(EnsureAnswer::Rejected("unused"));
            launch(&ctx, input(&exe, helper_with(&exe))).await;
            assert_eq!(
                probe.running_seen.lock().unwrap().pop(),
                Some(running),
                "{matched:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_shim_outside_the_bottle_refuses_the_whole_cfg_even_with_the_exe_inside() {
        let (ctx, probe, home, exe) = rig(None);
        *probe.ensure_answer.lock().unwrap() = Some(ready(&probe));
        let outside = home.path().join("Elsewhere").join("steam_api.dll");
        let answer = launch(&ctx, input(&exe, helper_with(&outside))).await;
        assert!(!answer.started);
        assert!(probe.calls().iter().any(|c| c == "mark-failed 206060"));
        assert_eq!(probe.frames()[0].1["reason"], "bridge-config-write-failed");
        // One bad path writes nothing, not even the copy beside the good exe.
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

/// The steps from the deadline arm to the wine spawn (96.2-08): their order, the edges the goldens do not reach and the
/// ways a launch ends where it stands.
#[cfg(test)]
mod tail_tests {
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::launch::deadline::CancelReason;
    use gamelib_steaminstall::ports::Frontend;
    use tokio::runtime::Handle;

    use super::*;
    use crate::bottle::stop::StopAnswer;
    use crate::helper::cloud_sync::HasCloud;
    use crate::helper::ports::HelperCtx;
    use crate::helper::ready::ReadyStatus;
    use crate::helper::ready::{ensure_for_launch, ReadyError};
    use crate::helper::secret::new_secret;
    use crate::helper::test_ports::{helper_ctx, ScriptedSpawner};
    use crate::ports::BridgeEngine;
    use crate::session::monitor::stop_all_monitors;
    use crate::session::ports::{
        BottleControl, HelperControl, RedistRun, SessionDeadline, SessionDialogs, SessionLibrary,
        WineChild, WineLaunch,
    };
    use crate::session::registry::Registry;
    use gamelib_steaminstall::plan::CancelToken;
    use gamelib_steaminstall::ports::{HelperOutput, HelperRun};

    const APP: &str = "206060";

    /// The engine call the quit kill's resolution makes for a launch whose facts name no DRM runner and no registered
    /// wineserver (96.4-15): the `Tail` engine's note of `engine_cx_resolve_bin_dir`.
    const QUIT_RESOLVE: &str = "engine engine_cx_resolve_bin_dir null";

    /// Every port the launch's steps reach, in one fake: each call is one line of `calls`, in order.
    struct Tail {
        calls: Mutex<Vec<String>>,
        registry: Arc<Registry>,
        arm_refused: AtomicBool,
        spawn_refused: AtomicBool,
        /// Runs inside the shared-redist pass (a deadline firing, a quit).
        in_redist: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        /// The callback the deadline was armed with.
        effect: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
        specs: Mutex<Vec<WineLaunchSpec>>,
        /// Whether the spawning generation's record already held its quit kill when the launcher was spawned
        /// (96.4-15), `None` until a spawn.
        quit_kill_at_spawn: Mutex<Option<bool>>,
    }

    impl Tail {
        fn note(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
        fn has(&self, call: &str) -> bool {
            self.calls().iter().any(|c| c == call)
        }
    }

    impl Frontend for Tail {
        fn emit(&self, channel: &str, payload: Value) {
            let status = payload[0]["status"].as_str().unwrap_or_default();
            self.note(format!("frame {channel} {status}"));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl SessionDeadline for Tail {
        fn arm(&self, _app_id: &str, effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
            self.note("arm");
            if self.arm_refused.load(Ordering::SeqCst) {
                return Err("scripted-arm-refused".to_string());
            }
            *self.effect.lock().unwrap() = Some(effect);
            Ok(())
        }
        fn cancel(&self, _app_id: &str, reason: CancelReason) -> bool {
            self.note(format!("cancel {}", reason.as_str()));
            true
        }
        fn stand_down(&self, _app_id: &str) -> bool {
            self.note("stand-down");
            true
        }
    }

    impl BottleControl for Tail {
        fn kill(&self, _a: &str, _f: &BottleFacts, _t: u64) -> BoxFuture<bool> {
            self.note("kill");
            Box::pin(async { true })
        }
        fn stop(&self, _a: &str, _f: &BottleFacts) -> BoxFuture<StopAnswer> {
            Box::pin(async { StopAnswer::Stopped })
        }
        fn settle_schedule(&self, _a: &str, _b: &str) -> bool {
            false
        }
        fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
            self.note("settle-cancel");
            Box::pin(async { true })
        }
    }

    impl HelperControl for Tail {
        fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { false })
        }

        fn ensure(&self, _app_id: &str, _offline: bool, _r: bool) -> BoxFuture<EnsureAnswer> {
            self.note("ensure");
            let answer = EnsureAnswer::Ready {
                status: ReadyStatus::Ready,
                port: 40123,
                secret: new_secret().unwrap(),
                cloud: CloudVerdict::Ready {
                    has_cloud: HasCloud::Yes,
                },
            };
            Box::pin(async move { answer })
        }
        fn stop(&self, _app_id: &str) -> BoxFuture<bool> {
            self.note("helper-stop");
            Box::pin(async { true })
        }
    }

    impl SessionLibrary for Tail {
        fn mark_failed(&self, _app_id: &str) -> BoxFuture<()> {
            self.note("mark-failed");
            Box::pin(async {})
        }
        fn set_running(&self, _app_id: &str, running: bool) {
            self.note(format!("running {running}"));
        }
        fn title(&self, a: &str) -> String {
            a.to_string()
        }
        fn selection_label(&self, _a: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, _app_id: &str) -> BoxFuture<()> {
            self.note("clear-selection");
            Box::pin(async {})
        }
    }

    impl SessionDialogs for Tail {
        fn show(
            &self,
            _a: &str,
            kind: &str,
            _t: &str,
            _b: &str,
            _p: &serde_json::Map<String, Value>,
        ) {
            self.note(format!("dialog {kind}"));
        }
    }

    impl RedistRun for Tail {
        fn run(&self, args: &Value) -> Result<Value, String> {
            self.note(format!("redist allowLogon={}", args["allowLogon"]));
            let hook = self.in_redist.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            Ok(json!({ "status": "settled", "installed": [], "failed": [] }))
        }
    }

    impl BridgeEngine for Tail {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.note(format!("engine {op} {}", args["bottleName"]));
            if op == "engine_cx_resolve_bin_dir" {
                // A CrossOver install, as the quit kill's resolution asks for it (96.4-15).
                return Ok(json!("/cx/bin"));
            }
            Ok(json!(true))
        }
    }

    impl WineLaunch for Tail {
        fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
            *self.quit_kill_at_spawn.lock().unwrap() = Some(
                self.registry
                    .quit_kill_of(&spec.app_id, spec.generation)
                    .is_some(),
            );
            let phase = self.registry.monitor_phase(&spec.app_id);
            self.note(format!(
                "spawn monitor={} held={} phase={phase:?}",
                self.registry
                    .monitor_of(&spec.app_id, spec.generation)
                    .is_some(),
                self.registry.launch_bottle(&spec.app_id).is_some()
            ));
            self.specs.lock().unwrap().push(spec);
            if self.spawn_refused.load(Ordering::SeqCst) {
                return Err("scripted-spawn-refused".to_string());
            }
            // The game is running: the launcher never exits within a test.
            let exit: BoxFuture<WineExit> = Box::pin(std::future::pending());
            Ok(WineChild { exit })
        }
    }

    /// The readiness machine itself, run off the runtime as production runs it.
    struct RealHelper(Arc<HelperCtx>);

    impl HelperControl for RealHelper {
        fn ensure(&self, app_id: &str, offline: bool, running: bool) -> BoxFuture<EnsureAnswer> {
            let (ctx, app_id) = (self.0.clone(), app_id.to_string());
            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let word = match ensure_for_launch(&ctx, &app_id, offline, None, true, running) {
                    Ok(_) => "answered",
                    Err(ReadyError::Stopped) => "stopped",
                    Err(_) => "failed",
                };
                let _ = tx.send(EnsureAnswer::Rejected(word));
            });
            Box::pin(async move { rx.await.expect("the ensure answers") })
        }
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            let stopped = self.0.registry.stop(app_id);
            Box::pin(async move { stopped })
        }
        fn stop_cloud(&self, app_id: &str) -> BoxFuture<bool> {
            let stopped = self.0.registry.stop_if_cloud_ready(app_id);
            Box::pin(async move { stopped })
        }
    }

    /// A download that stays running until its cancel fires.
    struct HangingSync {
        started: Mutex<std::sync::mpsc::Sender<()>>,
        cancelled: AtomicBool,
    }

    impl HelperRun for HangingSync {
        fn run(&self, _argv: Vec<String>, _timeout: Duration) -> HelperOutput {
            HelperOutput::default()
        }
        fn run_cancellable(
            &self,
            _argv: Vec<String>,
            _timeout: Duration,
            cancel: &CancelToken,
        ) -> HelperOutput {
            let _ = self.started.lock().unwrap().send(());
            let began = std::time::Instant::now();
            while !cancel.is_cancelled() && began.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.cancelled
                .store(cancel.is_cancelled(), Ordering::SeqCst);
            HelperOutput::default()
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stop_during_the_steam_cloud_download_starts_no_game() {
        let state = tempfile::tempdir().unwrap();
        let spawner = ScriptedSpawner::new();
        let (started, running) = std::sync::mpsc::channel();
        let sync = Arc::new(HangingSync {
            started: Mutex::new(started),
            cancelled: AtomicBool::new(false),
        });
        let mut helper = helper_ctx(spawner.clone(), state.path());
        helper.helper_run = sync.clone();
        let (ctx, tail, _home, exe, game) = rig_with(Some(Arc::new(RealHelper(Arc::new(helper)))));
        let input = input_with(&exe, Some(&game), |_| {});
        let launched = tokio::spawn({
            let ctx = ctx.clone();
            async move { launch(&ctx, input).await }
        });
        running
            .recv_timeout(Duration::from_secs(10))
            .expect("the download began");

        assert!(crate::session::stop::stop_session(&ctx, APP).await.stopped);
        let answer = launched.await.expect("the launch ends");
        assert!(!answer.started);
        assert!(sync.cancelled.load(Ordering::SeqCst), "the child is ended");
        assert!(spawner.requests().is_empty(), "no helper");
        assert!(tail.specs.lock().unwrap().is_empty(), "no game");
        assert!(ctx.registry.live_app_ids().is_empty());
    }

    /// A Stop that landed before the ensure began did not overtake it, so the launch ends the helper it gets.
    #[tokio::test]
    async fn a_helper_answered_to_a_stopped_launch_is_stopped() {
        struct LateReady {
            registry: Arc<Registry>,
            stopped: AtomicBool,
        }
        impl HelperControl for LateReady {
            fn ensure(&self, app_id: &str, _o: bool, _r: bool) -> BoxFuture<EnsureAnswer> {
                self.registry.take(app_id);
                Box::pin(async {
                    EnsureAnswer::Ready {
                        status: ReadyStatus::Ready,
                        port: 40123,
                        secret: new_secret().unwrap(),
                        cloud: CloudVerdict::NOT_ASKED,
                    }
                })
            }
            fn stop(&self, _app_id: &str) -> BoxFuture<bool> {
                self.stopped.store(true, Ordering::SeqCst);
                Box::pin(async { true })
            }
            fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
                Box::pin(async { false })
            }
        }
        let registry = Arc::new(Mutex::new(None::<Arc<LateReady>>));
        let (ctx, tail, _home, exe, game) = rig_over(|ctx_registry| {
            let helper = Arc::new(LateReady {
                registry: ctx_registry,
                stopped: AtomicBool::new(false),
            });
            *registry.lock().unwrap() = Some(helper.clone());
            Some(helper)
        });
        let answer = launch(&ctx, input_with(&exe, Some(&game), |_| {})).await;
        assert!(!answer.started);
        let helper = registry.lock().unwrap().clone().expect("built");
        assert!(helper.stopped.load(Ordering::SeqCst));
        assert!(tail.specs.lock().unwrap().is_empty(), "no game");
    }

    /// The question about the saves can stay open for long: a Stop meanwhile starts no game.
    #[tokio::test]
    async fn a_stop_while_the_saves_are_synced_starts_no_game() {
        struct Stopped(Arc<Registry>);
        impl crate::session::ports::SaveSync for Stopped {
            fn before_game(&self, start: SaveSyncStart) -> BoxFuture<SaveSyncOutcome> {
                assert!((start.still_current)());
                self.0.take(&start.app_id);
                assert!(!(start.still_current)());
                Box::pin(async { SaveSyncOutcome::Declined })
            }
            fn after_game(&self, _: &str, _: Generation) -> BoxFuture<bool> {
                Box::pin(async { false })
            }
        }
        let (ctx, tail, _home, exe, game) = rig();
        let ctx = Arc::new(
            (*ctx)
                .clone()
                .with_saves(Arc::new(Stopped(ctx.registry.clone()))),
        );
        let answer = launch(&ctx, input_with(&exe, Some(&game), |_| {})).await;
        assert!(!answer.started);
        assert!(tail.specs.lock().unwrap().is_empty(), "no game");
    }

    /// A long sync shows on the Play button; one with nothing to copy does not.
    #[tokio::test]
    async fn a_long_sync_before_play_shows_as_syncing_then_launching() {
        struct Slow(Duration);
        impl crate::session::ports::SaveSync for Slow {
            fn before_game(&self, _: SaveSyncStart) -> BoxFuture<SaveSyncOutcome> {
                let takes = self.0;
                Box::pin(async move {
                    tokio::time::sleep(takes).await;
                    SaveSyncOutcome::Synced
                })
            }
            fn after_game(&self, _: &str, _: Generation) -> BoxFuture<bool> {
                Box::pin(async { false })
            }
        }
        for (takes, shown) in [(0, false), (700, true)] {
            let (ctx, tail, _home, exe, game) = rig();
            let saves = Arc::new(Slow(Duration::from_millis(takes)));
            let ctx = Arc::new((*ctx).clone().with_saves(saves));
            let answer = launch(&ctx, input_with(&exe, Some(&game), |_| {})).await;
            assert!(answer.started);
            let calls = tail.calls();
            let at = calls
                .iter()
                .position(|c| c == "frame gameStatusUpdate syncing-saves");
            assert_eq!(at.is_some(), shown, "{calls:?}");
            if let Some(at) = at {
                assert_eq!(calls[at + 1], "frame gameStatusUpdate launching");
            }
            clean_up(&ctx, &answer);
        }
    }

    /// A context over a `Tail`, a profile and the game folder inside the bottle. Returns the exe the game would run and
    /// the game folder (its install root).
    fn rig() -> (
        Arc<SessionCtx>,
        Arc<Tail>,
        tempfile::TempDir,
        PathBuf,
        PathBuf,
    ) {
        rig_with(None)
    }

    type Rigged = (
        Arc<SessionCtx>,
        Arc<Tail>,
        tempfile::TempDir,
        PathBuf,
        PathBuf,
    );

    /// [`rig`] with another helper port.
    fn rig_with(helper: Option<Arc<dyn HelperControl>>) -> Rigged {
        rig_over(|_| helper)
    }

    /// [`rig`] with a helper port built over the context's own session registry.
    fn rig_over(helper: impl FnOnce(Arc<Registry>) -> Option<Arc<dyn HelperControl>>) -> Rigged {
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
        let base = SessionCtx::new(Shutdown::new());
        let tail = Arc::new(Tail {
            calls: Mutex::new(Vec::new()),
            registry: base.registry.clone(),
            arm_refused: AtomicBool::new(false),
            spawn_refused: AtomicBool::new(false),
            in_redist: Mutex::new(None),
            effect: Mutex::new(None),
            specs: Mutex::new(Vec::new()),
            quit_kill_at_spawn: Mutex::new(None),
        });
        let helper =
            helper(base.registry.clone()).unwrap_or_else(|| tail.clone() as Arc<dyn HelperControl>);
        let ctx = base
            .with_platform("darwin")
            .with_frontend(tail.clone())
            .with_deadline(tail.clone())
            .with_bottle(tail.clone())
            .with_helper(helper)
            .with_library(tail.clone())
            .with_dialogs(tail.clone())
            .with_engine(tail.clone())
            .with_redist(tail.clone())
            .with_wine(tail.clone())
            .with_user_home(home.path().to_path_buf())
            .with_task_handle(Handle::current());
        (Arc::new(ctx), tail, home, exe, game)
    }

    fn input_with(exe: &Path, root: Option<&Path>, edit: impl FnOnce(&mut Value)) -> LaunchInput {
        let mut value = json!({
            "appId": APP,
            "offline": false,
            "title": "Launch Fixture",
            "exePath": exe.to_string_lossy(),
            "installRoot": root.map(|r| r.to_string_lossy().into_owned()),
            "helper": {
                "shimPaths": [exe.with_file_name("steam_api.dll").to_string_lossy()],
                "fixLines": [],
                "interfaceVersions": []
            },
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
            "redistSettings": { "wineCrossoverBottle": "GameLibSteamBridge-206060" },
            "commandParts": [exe.to_string_lossy()],
            "startFolder": exe.parent().unwrap().to_string_lossy(),
            "facts": {},
            "arms": { "withoutSteam": false, "drm": false, "overlay": false },
            "wineLog": null,
            "overlayShimLines": []
        });
        edit(&mut value);
        decode_launch_input(&[value]).expect("a well-formed input decodes")
    }

    /// Lets the session runtime's tasks run.
    async fn settle() {
        for _ in 0..64 {
            tokio::task::yield_now().await;
        }
    }

    /// Lets the runtime run until no name is held, failing after ten real seconds. Part of an effect's work is on a
    /// plain thread (the ledger mark), which no count of yields waits for.
    async fn all_released(shutdown: &Shutdown) {
        let started = std::time::Instant::now();
        while !shutdown.held().is_empty() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "waited ten seconds for the session effects to end; still held: {:?}",
                shutdown.held()
            );
            std::thread::yield_now();
            tokio::task::yield_now().await;
        }
    }

    /// Ends what a started launch leaves: the monitor and the session.
    fn clean_up(ctx: &Arc<SessionCtx>, answer: &LaunchAnswer) {
        stop_all_monitors(ctx);
        if let Some(generation) = answer.generation {
            ctx.registry.end_if_current(APP, generation);
        }
    }

    #[tokio::test]
    async fn the_steps_run_in_the_q1_order_and_the_op_answers_right_after_the_spawn() {
        let (ctx, tail, _home, exe, root) = rig();
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert_eq!(
            tail.calls(),
            [
                "settle-cancel",
                // The quit kill's wineserver is resolved through the Stop's chooser right after the record begins
                // (96.4-15, D-964-07): the CrossOver arm asks the engine.
                QUIT_RESOLVE,
                "ensure",
                // The deadline is armed before the redist step and the ledger mark (59 D-10/D-11).
                "arm",
                // Play passes no `allowLogon`.
                "redist allowLogon=false",
                "engine engine_ledger_mark_running \"GameLibSteamBridge-206060\"",
                // The monitor starts (its `launching` frame) before the launch record is held, and both before the spawn.
                "frame gameStatusUpdate launching",
                "running true",
                "spawn monitor=true held=true phase=Some(\"starting\")",
            ]
        );
        // Answered right after the spawn, with the game still running: the wine child's exit is still pending.
        assert!(answer.started);
        assert_eq!(answer.helper, Some("ready"));
        assert_eq!(
            answer.cloud,
            CloudVerdict::Ready {
                has_cloud: HasCloud::Yes
            },
            "the ensure's cloud verdict rides the launch's answer to the head"
        );
        assert_eq!(
            ctx.registry.phase(APP),
            Some(crate::session::registry::Phase::Starting)
        );
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"],
            "only the session's own registrant is held: no step and no exit watch holds the quit up"
        );
        clean_up(&ctx, &answer);
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    /// 96.4-15, D-964-07: the quit's `wineserver -k` is resolved while the launch runs and sits on the record before the
    /// wine launcher exists, so a quit at any later moment finds it.
    #[tokio::test]
    async fn a_bridged_launch_notes_its_quit_kill_before_the_launcher_spawns() {
        let (ctx, tail, home, exe, root) = rig();
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(answer.started);
        assert_eq!(
            *tail.quit_kill_at_spawn.lock().unwrap(),
            Some(true),
            "the record held its quit kill when the launcher was spawned"
        );
        let generation = answer.generation.expect("a session");
        let kill = ctx
            .registry
            .quit_kill_of(APP, generation)
            .expect("the kill stays on the record");
        assert_eq!(kill.wineserver, "/cx/bin/wineserver");
        assert_eq!(
            kill.env,
            [("CX_ROOT".to_string(), "/cx".to_string())],
            "the Stop's CrossOver arm"
        );
        assert_eq!(
            kill.prefix,
            bottle_dir(home.path(), "GameLibSteamBridge-206060")
        );
        clean_up(&ctx, &answer);
    }

    #[tokio::test]
    async fn the_spawn_spec_is_the_inputs_data_and_nothing_else() {
        let (ctx, tail, _home, exe, root) = rig();
        let hostile = "; rm -rf / && $(touch /tmp/x) `id`".to_string();
        let log = exe.with_file_name("wine.log");
        let answer = launch(
            &ctx,
            input_with(&exe, Some(&root), |v| {
                v["commandParts"] = json!([exe.to_string_lossy(), hostile, "-windowed"]);
                v["wineLog"] = json!({ "path": log.to_string_lossy() });
                v["arms"]["overlay"] = json!(true);
            }),
        )
        .await;
        assert!(answer.started);
        let specs = tail.specs.lock().unwrap();
        assert_eq!(specs.len(), 1);
        let spec = &specs[0];
        // The argv is the input's command parts, untouched: no shell sees the hostile part.
        assert_eq!(
            spec.command_parts,
            [
                exe.to_string_lossy().into_owned(),
                hostile,
                "-windowed".to_string()
            ]
        );
        assert_eq!(spec.start_folder, exe.parent().unwrap().to_string_lossy());
        assert!(!spec.wait, "the op never waits for the game");
        assert_eq!(spec.proton_verb, "run");
        assert!(spec.skip_prefix_check);
        // D-07: the bridged launcher stays a Helper (PD-02 changes only the bottled one).
        assert_eq!(spec.spawn_class, WineSpawnClass::Helper);
        assert_eq!(
            spec.wine_log.as_deref(),
            Some(log.to_string_lossy().as_ref())
        );
        assert!(spec.forward_shim_trace);
        assert_eq!(
            spec.settings.wine_crossover_bottle,
            "GameLibSteamBridge-206060"
        );
        assert_eq!(spec.app_id, APP);
        drop(specs);
        clean_up(&ctx, &answer);
    }

    /// 97.2-06 (D-05): the overlay on the DRM clone. The head's parts for it (the DRM arm, an empty shim-line list, the DRM
    /// wine log) cross the op's own strict decode with both arms set and the wine log kept, and the launcher's spawn spec
    /// forwards the shim trace, so the attach watch and the abnormal-exit reaction can run for it. The wire shape needed no
    /// change for the DRM arm to carry the overlay member.
    #[tokio::test]
    async fn a_drm_plus_overlay_launch_decodes_both_arms() {
        use crate::head::input::{build_launch_input, LaunchParts};
        let (ctx, tail, _home, exe, root) = rig();
        let settings: gamelib_wine::wine_cmd::env::GameSettingsView =
            serde_json::from_value(json!({
                "wineVersion": {
                    "bin": "/cx/bin/wine", "name": "CrossOver", "type": "crossover",
                    "wineserver": "/cx/bin/wineserver"
                },
                "wineCrossoverBottle": "GameLibSteamBridge-206060",
                "enviromentOptions": [],
            }))
            .expect("settings decode");
        let wine_log = exe.with_file_name("206060-1.wine.log");
        let parts = LaunchParts {
            app_id: APP.to_string(),
            offline: false,
            title: "Launch Fixture".to_string(),
            exe_path: exe.to_string_lossy().into_owned(),
            install_root: Some(root.to_string_lossy().into_owned()),
            helper: None,
            settings: settings.clone(),
            redist_settings: settings,
            command_parts: vec![exe.to_string_lossy().into_owned()],
            start_folder: exe.parent().unwrap().to_string_lossy().into_owned(),
            facts: BottleFacts::default(),
            without_steam: None,
            drm: true,
            overlay: Some(Vec::new()),
            wine_log: Some(wine_log.to_string_lossy().into_owned()),
            drm_trace: None,
        };
        let input = build_launch_input(&parts).expect("the op's own decode takes it");
        assert!(input.arms.drm && input.arms.overlay, "both arms are set");
        assert!(!input.arms.without_steam);
        assert!(input.helper.is_none(), "a DRM launch has no helper");
        assert!(input.overlay_shim_lines.is_empty());
        assert_eq!(
            input.wine_log.as_ref().map(|log| log.path.as_str()),
            Some(wine_log.to_string_lossy().as_ref()),
            "the DRM wine log rides the wire"
        );
        let answer = launch(&ctx, input).await;
        assert!(answer.started);
        let specs = tail.specs.lock().unwrap();
        assert_eq!(specs.len(), 1);
        assert!(
            specs[0].forward_shim_trace,
            "the spawn forwards the shim trace"
        );
        assert_eq!(
            specs[0].wine_log.as_deref(),
            Some(wine_log.to_string_lossy().as_ref())
        );
        drop(specs);
        clean_up(&ctx, &answer);
    }

    /// 96.2-13: the production port learns the launcher's pid after it answered, so the spec carries a sink that records
    /// it on THIS session's record as the wine child; a late pid of a superseded session lands nowhere.
    #[tokio::test]
    async fn the_specs_pid_sink_records_the_wine_child_on_its_own_session_only() {
        let (ctx, tail, _home, exe, root) = rig();
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(answer.started);
        let sink = tail.specs.lock().unwrap()[0].pid_sink.clone();
        let target = gamelib_proc::kill_tree::StampedPid {
            pid: 4242,
            stamp: 7,
        };
        sink(target);
        sink(target);
        assert_eq!(
            ctx.registry.exit_targets(),
            vec![target],
            "recorded once, as a stamped pid"
        );

        // The session ends: a late report from its child records nothing on the next session.
        clean_up(&ctx, &answer);
        let next = ctx
            .registry
            .begin(
                &ctx.shutdown,
                APP,
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        sink(gamelib_proc::kill_tree::StampedPid { pid: 99, stamp: 1 });
        assert!(ctx.registry.exit_targets().is_empty());
        ctx.registry.end_if_current(APP, next);
    }

    /// 96.2 WR-05: a launcher that starts after a Stop took its record has no session left to end it, so the sink ends
    /// exactly that pid (stamp-checked) instead of leaving a game running with no record, monitor or helper.
    #[tokio::test]
    async fn a_launcher_that_reports_its_pid_after_its_session_ended_is_ended() {
        let (ctx, tail, _home, exe, root) = rig();
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(answer.started);
        let sink = tail.specs.lock().unwrap()[0].pid_sink.clone();
        // The Stop took the record before the child reported in.
        clean_up(&ctx, &answer);
        assert!(ctx.registry.generation_of(APP).is_none());

        let mut child = crate::session::stand_in::StandIn::spawn("launch-test-launcher");
        let stamp = gamelib_proc::probe::start_time(child.pid).expect("the child has a stamp");
        sink(gamelib_proc::kill_tree::StampedPid {
            pid: child.pid,
            stamp,
        });
        assert!(
            child.wait_ended(std::time::Duration::from_secs(5)),
            "the orphaned launcher was ended"
        );

        // A pid whose stamp is not the recorded one (a reused pid) is never signalled.
        let mut bystander = crate::session::stand_in::StandIn::spawn("launch-test-bystander");
        sink(gamelib_proc::kill_tree::StampedPid {
            pid: bystander.pid,
            stamp: 1,
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            bystander.running(),
            "a pid with another stamp is left alone"
        );
    }

    #[tokio::test]
    async fn no_install_root_arms_no_deadline_marks_no_ledger_starts_no_monitor_and_still_spawns() {
        let (ctx, tail, _home, exe, _root) = rig();
        let answer = launch(&ctx, input_with(&exe, None, |_| {})).await;
        assert_eq!(
            tail.calls(),
            [
                "settle-cancel",
                QUIT_RESOLVE,
                "ensure",
                "redist allowLogon=false",
                "running true",
                "spawn monitor=false held=true phase=None",
            ]
        );
        assert!(answer.started);
        clean_up(&ctx, &answer);
    }

    #[tokio::test]
    async fn no_helper_launches_with_no_ensure_and_no_cfg() {
        let (ctx, tail, _home, exe, root) = rig();
        let answer = launch(
            &ctx,
            input_with(&exe, Some(&root), |v| v["helper"] = Value::Null),
        )
        .await;
        assert!(answer.started);
        assert_eq!(answer.helper, None);
        assert!(!tail.has("ensure"));
        assert!(!exe.with_file_name("gamelib_bridge.cfg").exists());
        clean_up(&ctx, &answer);
    }

    #[tokio::test]
    async fn an_engine_that_refuses_the_arm_launches_without_a_deadline() {
        let (ctx, tail, _home, exe, root) = rig();
        tail.arm_refused.store(true, Ordering::SeqCst);
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(answer.started);
        assert!(tail.has("arm"));
        assert!(!ctx.registry.deadline_fired(APP, answer.generation.unwrap()));
        assert!(
            !tail
                .calls()
                .iter()
                .any(|c| c == "stand-down" || c.starts_with("cancel")),
            "a deadline that was never armed is never cancelled or stood down"
        );
        clean_up(&ctx, &answer);
    }

    #[tokio::test]
    async fn a_monitor_that_cannot_start_stands_the_deadline_down_and_the_launch_goes_on() {
        let (ctx, tail, _home, exe, _root) = rig();
        // An install root outside the bottle's drive_c: no monitor can match its processes (59-REVIEW CR-01).
        let answer = launch(
            &ctx,
            input_with(&exe, Some(Path::new("/somewhere/else")), |_| {}),
        )
        .await;
        assert!(answer.started);
        let calls = tail.calls();
        assert!(calls.contains(&"arm".to_string()));
        assert!(calls.contains(&"stand-down".to_string()), "{calls:?}");
        assert!(
            calls
                .iter()
                .any(|c| c.starts_with("spawn monitor=false held=true")),
            "{calls:?}"
        );
        clean_up(&ctx, &answer);
    }

    #[tokio::test]
    async fn a_deadline_that_fires_inside_the_redist_step_ends_the_launch_where_it_stands() {
        let (ctx, tail, _home, exe, root) = rig();
        // The engine's callback marks the record the instant it wins; here only that first act runs, so the record is
        // still there when the op looks (the effects that end it come later).
        let registry = ctx.registry.clone();
        *tail.in_redist.lock().unwrap() = Some(Box::new(move || {
            let generation = registry
                .generation_of(APP)
                .expect("the launch's session is live");
            assert!(registry.mark_deadline_fired(APP, generation));
        }));
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(!answer.started);
        assert_eq!(answer.helper, None);
        let calls = tail.calls();
        assert_eq!(
            calls,
            [
                "settle-cancel",
                QUIT_RESOLVE,
                "ensure",
                "arm",
                "redist allowLogon=false"
            ],
            "no ledger mark, no launch record, no monitor and no spawn after the fire"
        );
        assert!(
            ctx.registry.phase(APP).is_some(),
            "the record is the deadline's effects' to end, not the op's"
        );
        ctx.registry.take(APP);
    }

    #[tokio::test]
    async fn the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record() {
        let (ctx, tail, _home, exe, root) = rig();
        let effect_source = tail.clone();
        *tail.in_redist.lock().unwrap() = Some(Box::new(move || {
            let effect = effect_source.effect.lock().unwrap().take();
            effect.expect("the deadline was armed before the redist step")();
        }));
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(!answer.started);
        // The effects are a task of the session runtime: let them run. The record ends before
        // the effects' last step (the didnt-start dialog) is made, so wait for both, bounded by
        // wall time rather than a fixed count of yield rounds (which raced the dialog).
        let waited = std::time::Instant::now();
        while waited.elapsed() < Duration::from_secs(5) {
            let dialog_made = tail.calls().iter().any(|c| c == "dialog didnt-start");
            if dialog_made && ctx.registry.live_app_ids().is_empty() {
                break;
            }
            settle().await;
            std::thread::sleep(Duration::from_millis(1));
        }
        let calls = tail.calls();
        // The only engine call is the deadline's ledger stop mark (quick 261211-9uv, ported): the launch never marked it running.
        // (and the quit kill's resolution, `QUIT_RESOLVE`, which the launch makes before the deadline arms, 96.4-15).
        let engine: Vec<&String> = calls
            .iter()
            .filter(|c| c.starts_with("engine ") && *c != QUIT_RESOLVE)
            .collect();
        assert_eq!(
            engine,
            ["engine engine_ledger_mark_stopped \"GameLibSteamBridge-206060\""],
            "{calls:?}"
        );
        assert!(!calls.iter().any(|c| c.starts_with("spawn")), "{calls:?}");
        assert!(!calls.contains(&"running true".to_string()), "{calls:?}");
        for effect in [
            "kill",
            "helper-stop",
            "clear-selection",
            "dialog didnt-start",
        ] {
            assert_eq!(
                calls.iter().filter(|c| *c == effect).count(),
                1,
                "{effect} is made once: {calls:?}"
            );
        }
        assert!(ctx.registry.live_app_ids().is_empty());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_quit_during_the_redist_step_ends_the_session_and_starts_nothing() {
        let (ctx, tail, _home, exe, root) = rig();
        let token = ctx.shutdown.token();
        *tail.in_redist.lock().unwrap() = Some(Box::new(move || token.cancel()));
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(!answer.started);
        assert!(
            ctx.registry.live_app_ids().is_empty(),
            "the quit leaves no record"
        );
        let calls = tail.calls();
        // The quit kill's resolution ran before the quit (96.4-15); no other engine op and no spawn did.
        assert!(!calls
            .iter()
            .any(|c| (c.starts_with("engine ") && c != QUIT_RESOLVE) || c.starts_with("spawn")));
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_second_play_cancels_the_first_sessions_monitor_silently_and_rearms_the_deadline() {
        let (ctx, tail, _home, exe, root) = rig();
        let first = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(first.started);
        let first_generation = first.generation.unwrap();
        let old_monitor = ctx
            .registry
            .monitor_of(APP, first_generation)
            .expect("the first session has a monitor");
        let second = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(second.started);
        assert_ne!(first.generation, second.generation);
        // The old monitor ended with no `onStopped` and no `done`; its session is no longer current.
        assert!(old_monitor.phase().is_none());
        assert!(!ctx.registry.is_current(APP, first_generation));
        settle().await;
        let calls = tail.calls();
        assert_eq!(calls.iter().filter(|c| *c == "arm").count(), 2, "{calls:?}");
        assert!(!calls.contains(&"frame gameStatusUpdate done".to_string()));
        assert!(!calls.contains(&"helper-stop".to_string()), "{calls:?}");
        clean_up(&ctx, &second);
    }

    #[tokio::test]
    async fn a_wine_launcher_that_cannot_start_takes_the_reject_arm_and_answers_not_started() {
        let (ctx, tail, _home, exe, root) = rig();
        tail.spawn_refused.store(true, Ordering::SeqCst);
        let answer = launch(&ctx, input_with(&exe, Some(&root), |_| {})).await;
        assert!(!answer.started);
        assert_eq!(answer.helper, None);
        // The reject arm, in the recorded order: the deadline, the selection, the ledger, the mark and its frame, the flag.
        let calls = tail.calls();
        let after: Vec<&String> = calls
            .iter()
            .skip_while(|c| !c.starts_with("spawn"))
            .skip(1)
            .collect();
        assert_eq!(
            after,
            [
                "cancel launch-error",
                "clear-selection",
                "engine engine_ledger_mark_stopped \"GameLibSteamBridge-206060\"",
                "mark-failed",
                "frame steamBridgeSetupRequired ",
                "running false",
            ]
        );
        // The monitor was told the launcher is gone: it ends itself, and the session's own stop ends the helper.
        settle().await;
        all_released(&ctx.shutdown).await;
        let calls = tail.calls();
        assert!(calls.contains(&"frame gameStatusUpdate done".to_string()));
        assert!(calls.contains(&"helper-stop".to_string()));
        assert!(ctx.registry.live_app_ids().is_empty());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }
}

/// The op's strict decode and its bounds (T-96.2-13): every case here answers `steambridge_launch:bad-args` before any
/// step runs, and the same input one unit inside the bound decodes.
#[cfg(test)]
mod bounds_tests {
    use super::*;

    const BAD: &str = "steambridge_launch:bad-args";

    fn base() -> Value {
        json!({
            "appId": "206060",
            "offline": false,
            "title": "Launch Fixture",
            "exePath": "/bottle/drive_c/Game/Fixture.exe",
            "installRoot": "/bottle/drive_c/Game",
            "helper": {
                "shimPaths": ["/bottle/drive_c/Game/steam_api.dll"],
                "fixLines": ["fix.wgl.hideExtensions=WGL_ARB_create_context*"],
                "interfaceVersions": [{ "family": "SteamUser", "version": "SteamUser019" }]
            },
            "settings": {
                "wineVersion": {
                    "bin": "/cx/bin/wine",
                    "name": "CrossOver",
                    "type": "crossover",
                    "wineserver": "/cx/bin/wineserver"
                },
                "enviromentOptions": [{ "key": "A", "value": "1" }],
                "wineCrossoverBottle": "GameLibSteamBridge-206060"
            },
            "redistSettings": { "wineCrossoverBottle": "GameLibSteamBridge-206060" },
            "commandParts": ["/bottle/drive_c/Game/Fixture.exe", "-windowed"],
            "startFolder": "/bottle/drive_c/Game",
            "facts": {
                "protectedNames": ["GameLibSteam"],
                "drmRunnerBinDir": null,
                "registeredWineserverBin": null,
                "hintWineBins": []
            },
            "arms": { "withoutSteam": false, "drm": false, "overlay": false },
            "wineLog": { "path": "/logs/206060.wine.log" },
            "overlayShimLines": ["DYLD_INSERT_LIBRARIES=/shim.dylib"]
        })
    }

    fn decodes(value: Value) -> bool {
        decode_launch_input(&[value]).is_ok()
    }

    fn refused(value: Value) {
        assert_eq!(decode_launch_input(&[value]).err().as_deref(), Some(BAD));
    }

    /// `base()` with `edit` applied.
    fn with(edit: impl FnOnce(&mut Value)) -> Value {
        let mut value = base();
        edit(&mut value);
        value
    }

    #[test]
    fn a_well_formed_input_decodes_and_keeps_what_it_was_given() {
        let input = decode_launch_input(&[base()]).expect("decodes");
        assert_eq!(input.app_id, "206060");
        assert_eq!(input.command_parts.len(), 2);
        let helper = input.helper.expect("the helper is set");
        assert_eq!(helper.shim_paths, ["/bottle/drive_c/Game/steam_api.dll"]);
        assert_eq!(helper.interface_versions[0].family, "SteamUser");
        assert!(!input.arms.drm && !input.arms.overlay && !input.arms.without_steam);
        assert_eq!(
            input.wine_log.expect("a wine log").path,
            "/logs/206060.wine.log"
        );
    }

    #[test]
    fn nullable_members_may_be_null_or_absent() {
        assert!(decodes(with(|v| {
            v["installRoot"] = Value::Null;
            v["helper"] = Value::Null;
            v["wineLog"] = Value::Null;
        })));
        assert!(decodes(with(|v| {
            let o = v.as_object_mut().unwrap();
            o.remove("installRoot");
            o.remove("helper");
            o.remove("wineLog");
            o.remove("overlayShimLines");
        })));
    }

    #[test]
    fn a_drm_launch_has_no_helper() {
        assert!(decodes(with(|v| {
            v["helper"] = Value::Null;
            v["arms"]["drm"] = json!(true);
        })));
    }

    #[test]
    fn an_unknown_member_at_any_level_is_refused() {
        refused(with(|v| v["extra"] = json!(1)));
        refused(with(|v| v["helper"]["extra"] = json!(1)));
        refused(with(|v| {
            v["helper"]["interfaceVersions"][0]["extra"] = json!(1)
        }));
        refused(with(|v| v["arms"]["extra"] = json!(1)));
        refused(with(|v| v["facts"]["extra"] = json!(1)));
        refused(with(|v| v["wineLog"]["extra"] = json!(1)));
    }

    #[test]
    fn a_missing_member_a_wrong_type_and_a_wrong_shape_are_refused() {
        refused(with(|v| {
            v.as_object_mut().unwrap().remove("title");
        }));
        refused(with(|v| v["offline"] = json!("no")));
        refused(with(|v| v["commandParts"] = json!("not a list")));
        assert_eq!(decode_launch_input(&[]).err().as_deref(), Some(BAD));
        assert_eq!(
            decode_launch_input(&[Value::Null]).err().as_deref(),
            Some(BAD)
        );
        assert_eq!(
            decode_launch_input(&[base(), base()]).err().as_deref(),
            Some(BAD)
        );
    }

    #[test]
    fn a_foreign_bottle_is_refused_whatever_the_arm() {
        // Only `GameLibSteamBridge-<appId>` for this appId is the game's own bottle.
        for bad in [
            "GameLibSteamBridge-1",
            "GameLibSteamBridge-2060600",
            "GameLibSteamBridge",
            "Steam",
            "",
            "GameLibSteamBridge-206060 ",
        ] {
            refused(with(|v| v["settings"]["wineCrossoverBottle"] = json!(bad)));
            refused(with(|v| {
                v["settings"]["wineCrossoverBottle"] = json!(bad);
                v["arms"]["drm"] = json!(true);
                v["helper"] = Value::Null;
            }));
        }
        refused(with(|v| {
            v.as_object_mut()
                .unwrap()
                .get_mut("settings")
                .and_then(Value::as_object_mut)
                .unwrap()
                .remove("wineCrossoverBottle");
        }));
        assert!(decodes(base()));
    }

    #[test]
    fn a_wine_log_in_a_trace_root_and_the_games_own_prefix_are_within_paths() {
        let dir = tempfile::tempdir().expect("temp dir");
        let app_folder = dir.path().join("app");
        let home = dir.path().join("home");
        for root in crate::head::wine_log::trace_roots(&app_folder) {
            std::fs::create_dir_all(root).unwrap();
        }
        let own = bottle_dir(&home, "GameLibSteamBridge-206060");
        let log =
            crate::head::wine_log::overlay_wine_log_path(&app_folder, "206060", 1_700).unwrap();
        // `kind` is the wine type the settings carry: `crossover` ignores the prefix, the others read it.
        let input = |kind: &str, prefix: &str, log: Option<&Path>| {
            decode_launch_input(&[with(|v| {
                v["settings"]["wineVersion"]["type"] = json!(kind);
                v["settings"]["winePrefix"] = json!(prefix);
                v["wineLog"] = match log {
                    Some(path) => json!({ "path": path.to_string_lossy() }),
                    None => Value::Null,
                };
            })])
            .expect("decodes")
        };
        // The TS-built inputs: a confined log with the bottle's own folder (any wine) or, on CrossOver, any prefix.
        assert!(input("crossover", "", Some(&log)).within_paths(&home, &app_folder));
        assert!(input("crossover", "", None).within_paths(&home, &app_folder));
        assert!(input("wine", &own.to_string_lossy(), Some(&log)).within_paths(&home, &app_folder));
        // A log outside the roots, a relative one, and one when the context has no app folder.
        let outside = dir.path().join("elsewhere.wine.log");
        for kind in ["crossover", "wine"] {
            let prefix = if kind == "wine" {
                own.to_string_lossy().into_owned()
            } else {
                String::new()
            };
            assert!(!input(kind, &prefix, Some(&outside)).within_paths(&home, &app_folder));
            assert!(!input(kind, &prefix, Some(Path::new("1-2.wine.log")))
                .within_paths(&home, &app_folder));
            assert!(!input(kind, &prefix, Some(&log)).within_paths(&home, Path::new("")));
        }
        // On a prefix-reading wine, a prefix that is not the game's own bottle folder: empty, another bottle, the
        // bottles folder, a traversal, /tmp.
        let other = bottle_dir(&home, "GameLibSteamBridge-1");
        for kind in ["wine", "proton", "toolkit"] {
            for prefix in [
                String::new(),
                other.to_string_lossy().into_owned(),
                own.parent().unwrap().to_string_lossy().into_owned(),
                format!("{}/../GameLibSteamBridge-1", own.to_string_lossy()),
                "/tmp/prefix".to_string(),
            ] {
                assert!(
                    !input(kind, &prefix, Some(&log)).within_paths(&home, &app_folder),
                    "{kind} {prefix}"
                );
            }
            // An unfilled home refuses even the matching-looking prefix.
            assert!(
                !input(kind, &own.to_string_lossy(), None).within_paths(Path::new(""), &app_folder)
            );
        }
    }

    /// The invariant (97-12, assumption delta): over all four wine kinds, a wine that reads the prefix runs only in the
    /// game's own bottle folder, and the CrossOver wine ignores it (CX_BOTTLE selects the bottle).
    #[test]
    fn every_wine_that_reads_the_prefix_must_name_the_games_own_bottle_and_crossover_ignores_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let app_folder = dir.path().join("app");
        let home = dir.path().join("home");
        let own = bottle_dir(&home, "GameLibSteamBridge-206060");
        let shared = home.join("Games/GameLib/Prefixes/shared");
        let custom = dir.path().join("elsewhere/prefix");
        let foreign = [
            String::new(),
            shared.to_string_lossy().into_owned(),
            custom.to_string_lossy().into_owned(),
            bottle_dir(&home, "GameLibSteamBridge-1")
                .to_string_lossy()
                .into_owned(),
            own.parent().unwrap().to_string_lossy().into_owned(),
            format!("{}/../GameLibSteamBridge-1", own.to_string_lossy()),
            "/tmp/prefix".to_string(),
        ];
        for (kind, reads_prefix) in [
            ("wine", true),
            ("proton", true),
            ("toolkit", true),
            ("crossover", false),
        ] {
            let input = |prefix: &str| {
                decode_launch_input(&[with(|v| {
                    v["settings"]["wineVersion"]["type"] = json!(kind);
                    v["settings"]["winePrefix"] = json!(prefix);
                    v["wineLog"] = Value::Null;
                })])
                .expect("decodes")
            };
            // The game's own bottle folder is accepted on every kind.
            let own_text = own.to_string_lossy();
            assert!(input(&own_text).within_paths(&home, &app_folder), "{kind}");
            assert!(prefix_confined(&input(&own_text).settings, "206060", &home));
            for prefix in &foreign {
                let settings = input(prefix).settings;
                let expected = !reads_prefix;
                assert_eq!(
                    prefix_confined(&settings, "206060", &home),
                    expected,
                    "{kind} {prefix}"
                );
                assert_eq!(
                    input(prefix).within_paths(&home, &app_folder),
                    expected,
                    "{kind} {prefix}"
                );
            }
        }
        // A relative home confines nothing on a prefix-reading wine.
        let settings = decode_launch_input(&[with(|v| {
            v["settings"]["wineVersion"]["type"] = json!("wine");
            v["settings"]["winePrefix"] = json!(own.to_string_lossy());
        })])
        .expect("decodes")
        .settings;
        assert!(!prefix_confined(&settings, "206060", Path::new("")));
    }

    #[test]
    fn an_app_id_is_one_to_ten_ascii_digits() {
        for bad in ["", "abc", "20606x", "-1", "1 2", "12345678901", "٣٤٥"] {
            refused(with(|v| v["appId"] = json!(bad)));
        }
        // The bottle is the app's own, so a well-formed id names its bottle too.
        for good in ["1234567890", "7"] {
            assert!(decodes(with(|v| {
                v["appId"] = json!(good);
                v["settings"]["wineCrossoverBottle"] = json!(format!("GameLibSteamBridge-{good}"));
            })));
        }
    }

    #[test]
    fn command_parts_are_bounded_in_count_and_in_utf16_units() {
        let parts = |n: usize| json!(vec!["a"; n]);
        assert!(decodes(with(|v| v["commandParts"] = parts(256))));
        refused(with(|v| v["commandParts"] = parts(257)));
        assert!(decodes(with(
            |v| v["commandParts"] = json!(["a".repeat(4096)])
        )));
        refused(with(|v| v["commandParts"] = json!(["a".repeat(4097)])));
        // 2049 astral characters are 4098 UTF-16 units, though only 2049 chars and 8196 bytes.
        refused(with(|v| {
            v["commandParts"] = json!(["\u{1F600}".repeat(2049)])
        }));
        assert!(decodes(with(
            |v| v["commandParts"] = json!(["\u{1F600}".repeat(2048)])
        )));
    }

    #[test]
    fn shims_fix_lines_and_interface_versions_are_capped() {
        let shims = |n: usize| json!(vec!["/bottle/drive_c/a.dll"; n]);
        assert!(decodes(with(|v| v["helper"]["shimPaths"] = shims(8))));
        refused(with(|v| v["helper"]["shimPaths"] = shims(9)));

        let fixes = |n: usize| json!(vec!["fix.a=b"; n]);
        assert!(decodes(with(|v| v["helper"]["fixLines"] = fixes(64))));
        refused(with(|v| v["helper"]["fixLines"] = fixes(65)));

        let ifaces = |n: usize| json!(vec![json!({ "family": "F", "version": "V" }); n]);
        assert!(decodes(with(
            |v| v["helper"]["interfaceVersions"] = ifaces(64)
        )));
        refused(with(|v| v["helper"]["interfaceVersions"] = ifaces(65)));
    }

    #[test]
    fn a_fix_line_over_1024_units_is_refused() {
        let line = |n: usize| format!("fix.x={}", "a".repeat(n - "fix.x=".len()));
        assert!(decodes(with(
            |v| v["helper"]["fixLines"] = json!([line(1024)])
        )));
        refused(with(|v| v["helper"]["fixLines"] = json!([line(1025)])));
    }

    #[test]
    fn a_path_over_4096_units_is_refused_wherever_it_sits() {
        let long = "/".to_string() + &"a".repeat(4096);
        let ok = "/".to_string() + &"a".repeat(4095);
        assert!(decodes(with(|v| v["exePath"] = json!(ok))));
        refused(with(|v| v["exePath"] = json!(long)));
        refused(with(|v| v["installRoot"] = json!(long)));
        refused(with(|v| v["startFolder"] = json!(long)));
        refused(with(|v| v["helper"]["shimPaths"] = json!([long])));
        refused(with(|v| v["wineLog"]["path"] = json!(long)));
        refused(with(|v| v["settings"]["winePrefix"] = json!(long)));
    }

    #[test]
    fn a_title_over_512_units_is_refused() {
        assert!(decodes(with(|v| v["title"] = json!("t".repeat(512)))));
        refused(with(|v| v["title"] = json!("t".repeat(513))));
    }

    #[test]
    fn redist_settings_over_65536_bytes_of_json_are_refused() {
        // `{"k":"<n a's>"}` is n + 8 bytes.
        let sized = |n: usize| json!({ "k": "a".repeat(n - 8) });
        assert_eq!(serde_json::to_string(&sized(65536)).unwrap().len(), 65536);
        assert!(decodes(with(|v| v["redistSettings"] = sized(65536))));
        refused(with(|v| v["redistSettings"] = sized(65537)));
    }

    #[test]
    fn more_than_256_settings_env_entries_are_refused() {
        let env = |n: usize| json!(vec![json!({ "key": "K", "value": "V" }); n]);
        assert!(decodes(with(
            |v| v["settings"]["enviromentOptions"] = env(256)
        )));
        refused(with(|v| v["settings"]["enviromentOptions"] = env(257)));
        refused(with(|v| {
            v["settings"]["enviromentOptions"] = json!([{ "key": "K", "value": "v".repeat(4097) }])
        }));
    }

    #[test]
    fn facts_that_fail_their_own_bounds_are_refused() {
        refused(with(|v| {
            v["facts"]["hintWineBins"] = json!(["/".to_string() + &"a".repeat(4096)])
        }));
        refused(with(|v| {
            v["facts"]["protectedNames"] = json!(vec!["GameLibSteam"; 1024])
        }));
        assert!(decodes(with(|v| {
            v["facts"]["registeredWineserverBin"] = json!("/engines/wineserver")
        })));
    }

    #[test]
    fn overlay_lines_are_capped() {
        assert!(decodes(with(
            |v| v["overlayShimLines"] = json!(vec!["A=B"; 64])
        )));
        refused(with(|v| v["overlayShimLines"] = json!(vec!["A=B"; 65])));
        refused(with(|v| v["overlayShimLines"] = json!(["a".repeat(1025)])));
    }
}
