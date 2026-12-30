//! The bottled-Steam setup, in Rust (96.3-08, STM-04, D-04; the TypeScript is `provisionBottle` in `provisionBottle.ts`):
//! the Setup dialog's "Fall back to bottled Steam". It makes the shared `GameLibSteam` CrossOver bottle, fetches Valve's
//! `SteamSetup.exe` once per run, runs it silently (`/S`) inside the bottle, and hands the installed client to its first
//! run ([`super::first_run`]).
//!
//! **The order is the TypeScript's, and it is golden.** The name is sanitized and the three refusals come before anything
//! is written (an unsafe name, the shared GOG/Epic bottle, a non-CrossOver engine), then CrossOver is located (a ready
//! bottle needs none), then the bottle's identity is written to its row, then a ready bottle answers `done` with nothing
//! spawned, fetched or created. Otherwise: the create (skipped for a half-provisioned bottle, which resumes), the
//! installer fetch, the Wine check of the reserved synthetic app, the installer's run to its end, and the first start of
//! Steam. No readiness flag is stored (96.3 review IN-10): every reader asks `facts::is_ready`, which is only `true` once
//! `steam.exe` is there (Pitfall 8).
//!
//! **Not the per-game bridge-bottle ops (Pitfall 7).** The shared Steam bottle hosts the Windows Steam client and other
//! games' processes. The setup never goes through a bridge-bottle op, never loosens a shared-name guard and never stops
//! the bottle (`wineserver -k` is a 96.1 stop-family call for per-game bottles only).
//!
//! **Deltas from the TypeScript, all deliberate:**
//! - PD-03: the stale-win32 recreate is not ported. It repaired `GameLibSteam` prefixes an older build made as win32
//!   (GAP-17-CEF-RENDER); every bottle the current create makes is `win10_64`, and the standing rule is no back-compat or
//!   migration code. A win32 bottle is treated like any provisioned one.
//! - PD-10: two security fixes made during the port. A renderer-supplied bottle name that is a per-game bridge bottle
//!   (`GameLibSteamBridge-<digits>`) or the retired shared `GameLibSteamBridge` is refused (macOS volumes are
//!   case-insensitive, so the comparison is too), and a renderer-supplied `wineVersion` is stored and used as the locator's
//!   hint only when its `bin` is among the engines GameLib detects (the `persistBottleWineVersion` provenance rule).
//! - The create runs through the engine's capped `engine_bottle_create_crossover` op (120 s, it kills the wineserver and
//!   removes only a bottle it made, and an app shutdown ends it early) instead of an uncapped `cxbottle` spawn.
//! - The installer runs silently and is waited for (quick 261230-bsh). The TypeScript opened its window and answered at
//!   once, so nothing knew when it was done, and nothing started Steam after it. Measured in a fresh bottle: `/S` exits 0
//!   in about 2 s and the launcher returns only when every file is in place. There is no installer window left to raise.
//! - The game config of the synthetic app is never written by the Wine check (nothing reads it).
//!
//! **The Rust shutdown contract.** The setup holds a [`REGISTRANT_NAME`] registrant for the whole call and answers
//! `steambridge:shutting-down` once the quit began, starting nothing, and a second setup while one runs answers
//! `steambridge:busy` (WR-04), starting nothing. The installer is a `SpawnClass::Game` wine spawn
//! (the wineserver it may start is the one Steam then runs on), waited for at most [`INSTALLER_BOUND`] and never past the
//! quit. Engine and locator calls run on
//! a plain OS thread (an engine op answers `wrong-thread` on a runtime worker), and every wait is bounded by the engine's
//! own cap or the fetch's.
//!
//! Secret hygiene (T-28-04): a log line names the bottle's name or a word, never a path, a setting or an engine's bin.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::plain_thread::on_plain_thread;
#[cfg(unix)]
use gamelib_steaminstall::bridge_facts;
use gamelib_steaminstall::bridge_facts::{sanitize_bottle_name, DEFAULT_BRIDGE_BOTTLE_NAME};
use serde::Deserialize;
use serde_json::{json, Value};

use super::first_run::{self, FirstRun};
use super::{facts, BottledCtx};
use crate::bottle::guard::STEAM_BOTTLE_DEFAULT_NAME;
use crate::bottle::provision::{CROSSOVER_MISSING, CROSSOVER_REQUIRED_MESSAGE, PROVISION_ABORTED};
use crate::ops::{NOT_READY, SHUTTING_DOWN};
use crate::session::ports::{PidSink, WineLaunchSpec, WineSpawnClass};
use crate::session::registry::Generation;
use crate::session::SessionCtx;

/// The answer of a second setup while one is in flight (WR-04).
pub const BUSY: &str = "steambridge:busy";

/// The registrant the setup holds for the whole call.
pub const REGISTRANT_NAME: &str = "steambridge-bottled-provision";

/// The official Windows installer (`STEAM_SETUP_EXE_URL`, the same Valve CDN path `gamelib-steamsvc` downloads the
/// guided client install's from). The fetch port refuses anything that is not `https`.
pub const STEAM_SETUP_EXE_URL: &str =
    "https://cdn.cloudflare.steamstatic.com/client/installer/SteamSetup.exe";

/// The reserved synthetic app the Wine check is run for (`STEAM_BOTTLE_RESERVED_APPNAME`): it never collides with a real
/// game.
pub const WINE_CHECK_APP_NAME: &str = "__gamelib_steam_bottle__";

/// The appId the installer's wine spawn is tracked under. Not an appId of any game: nothing watches the installer.
const INSTALLER_SPAWN_ID: &str = "steam-bottle-setup";

/// The NSIS switch that runs the installer with no window.
const SILENT: &str = "/S";

/// How long the installer may run. It takes seconds; the bound only ends a wait on one that hangs.
const INSTALLER_BOUND: Duration = Duration::from_secs(5 * 60);

/// The answer when a renderer-supplied `wineVersion` is not one of the detected engines (PD-10).
pub const UNKNOWN_BIN: &str = "unknown-bin";

/// The engine's own error code of a create that hit its cap, passed through as the TypeScript's `ProvisionBottleResult`
/// names it. Any other engine failure code is dropped: the TypeScript answered those with no code.
const CROSSOVER_CREATE_TIMEOUT: &str = "crossover-create-timeout";

/// What the setup is asked: the Setup dialog's optional bottle name and Wine engine. Strict: an unknown member is refused.
/// It derives no `Debug` (T-28-04): the engine holds a path.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProvisionArgs {
    /// The bottle's name; [`STEAM_BOTTLE_DEFAULT_NAME`] when absent.
    #[serde(default)]
    pub bottle_name: Option<String>,
    /// A `WineInstallation` the user picked. It must be a CrossOver engine GameLib detected.
    #[serde(default)]
    pub wine_version: Option<Value>,
}

/// What the setup answers: the TypeScript's `ProvisionBottleResult` less `createdHere`, which nothing read for the shared
/// bottle: `{ status, error?, errorCode? }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionAnswer {
    /// `true` for `status: 'done'`.
    pub done: bool,
    /// The error text (`status: 'error'`).
    pub error: Option<String>,
    /// The error code, when the failure has one the renderer reacts to.
    pub error_code: Option<String>,
}

impl ProvisionAnswer {
    fn done() -> ProvisionAnswer {
        ProvisionAnswer {
            done: true,
            error: None,
            error_code: None,
        }
    }

    fn failed(error: impl Into<String>) -> ProvisionAnswer {
        ProvisionAnswer {
            done: false,
            error: Some(error.into()),
            error_code: None,
        }
    }

    fn coded(code: &str, error: impl Into<String>) -> ProvisionAnswer {
        ProvisionAnswer {
            done: false,
            error: Some(error.into()),
            error_code: Some(code.to_string()),
        }
    }

    /// The wire answer: `{ status, errorCode?, error? }`, each optional member only when set.
    pub fn to_json(&self) -> Value {
        let mut out = json!({ "status": if self.done { "done" } else { "error" } });
        if let Some(code) = &self.error_code {
            out["errorCode"] = json!(code);
        }
        if let Some(error) = &self.error {
            out["error"] = json!(error);
        }
        out
    }
}

/// A name the setup refuses on top of the TypeScript's guards (PD-10): a per-game bridge bottle (`GameLibSteamBridge-<digits>`)
/// or the retired shared bridge bottle (`GameLibSteamBridge`). Compared without case, because the bottles folder is on a
/// case-insensitive volume by default and `gamelibsteambridge-206060` is the same folder. The fold stays ASCII because the
/// compared prefix is ASCII: only an exotic fold (`ſ` for `s`) could reach past it, which 96.3 review WR-06 recorded as a
/// non-goal.
fn is_bridge_bottle_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // The per-game prefix is the only form of the constant spelled here (G-95-3): the bare name is the prefix without
    // its dash, so this refuses the retired shared bottle without looking it up.
    let prefix = format!("{DEFAULT_BRIDGE_BOTTLE_NAME}-").to_ascii_lowercase();
    if lower == prefix.trim_end_matches('-') {
        return true;
    }
    lower
        .strip_prefix(&prefix)
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `requested` names the shared GOG/Epic bottle's folder (CR-01, WR-06). Two arms: the string arm compares the
/// full-Unicode lowercase forms, on every platform; on unix the filesystem arm also compares the two folders' device and
/// inode, so whatever the volume folds (APFS case and normalization form) and a symlink alias are the same folder too. The
/// filesystem arm stats only a sanitized `shared` name (an unsafe stored value falls back to the string arm, and nothing
/// outside the bottles folder is touched), and a stat that fails is "not the same": a folder that does not exist yet
/// cannot be the shared bottle's.
fn same_bottle_folder(home: &Path, requested: &str, shared: &str) -> bool {
    if requested.to_lowercase() == shared.to_lowercase() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Some(shared) = sanitize_bottle_name(shared) else {
            return false;
        };
        let stat = |name: &str| std::fs::metadata(bridge_facts::bottle_dir(home, name)).ok();
        if let (Some(a), Some(b)) = (stat(requested), stat(shared)) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    #[cfg(not(unix))]
    let _ = home;
    false
}

/// `wineVersion.type` as the TypeScript's template string printed it: `undefined` when it holds no text.
fn engine_type(wine: &Value) -> String {
    wine.get("type")
        .and_then(Value::as_str)
        .map_or_else(|| "undefined".to_string(), str::to_string)
}

/// The `bin` of the row's stored `wineVersion` (`persistedWineBins`): one entry when there is one.
pub(crate) fn persisted_wine_bins(bottled: &BottledCtx) -> Vec<String> {
    bottled
        .config
        .get("wineVersion")
        .and_then(|wine| wine.get("bin").and_then(Value::as_str).map(str::to_string))
        .filter(|bin| !bin.is_empty())
        .into_iter()
        .collect()
}

/// Stores `key` in the Steam bottle's row. A refused write is a warn line with a word; the setup goes on, as the
/// TypeScript's store `set` did not stop a setup either.
fn store(bottled: &BottledCtx, key: &str, value: Value) {
    if bottled.config.set(key, value).is_err() {
        log::warn!("Steam bottled: setup: a row write was refused ({key})");
    }
}

/// The setup over the installed contexts: `status: 'error'` with `steambridge:not-ready` before the shell installed either
/// context, with `steambridge:shutting-down` once the quit began, otherwise [`provision_with`].
pub async fn provision(args: ProvisionArgs) -> ProvisionAnswer {
    let (Some(session), Some(bottled)) = (crate::session::current(), super::current()) else {
        return ProvisionAnswer::failed(NOT_READY);
    };
    provision_with(&session, &bottled, args).await
}

/// The context's one in-flight setup slot (WR-04), held for the whole call. Releasing is in `Drop`, so a failure, a quit
/// and a panic unwinding through the setup all free it.
struct SetupSlot(Arc<AtomicBool>);

impl SetupSlot {
    /// The slot, or `None` when a setup already holds it.
    fn take(flag: &Arc<AtomicBool>) -> Option<SetupSlot> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| SetupSlot(flag.clone()))
    }
}

impl Drop for SetupSlot {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The setup over the contexts it is handed, in the TypeScript's order (see the module doc).
pub async fn provision_with(
    session: &Arc<SessionCtx>,
    bottled: &Arc<BottledCtx>,
    args: ProvisionArgs,
) -> ProvisionAnswer {
    if session.shutdown.token().is_cancelled() || bottled.shutdown.token().is_cancelled() {
        return ProvisionAnswer::failed(SHUTTING_DOWN);
    }
    // WR-04: one setup at a time per context. A second call (a second window, a retry during the fetch) would race the
    // same bottle's create and its failure cleanup and open a second installer, so it answers busy and touches nothing.
    let Some(_slot) = SetupSlot::take(&bottled.setup_in_flight) else {
        log::warn!("Steam bottled: setup: a setup is already running, refused (WR-04)");
        return ProvisionAnswer::failed(BUSY);
    };
    // Held for exactly as long as the call is in flight: a quit that begins mid-setup waits for it, within its budget.
    let _registrant = bottled.shutdown.register(REGISTRANT_NAME);
    let answer = run(session, bottled, args).await;
    if !answer.done && bottled.first_run() == Some(FirstRun::Installing) {
        bottled.set_first_run(None);
    }
    answer
}

async fn run(
    session: &Arc<SessionCtx>,
    bottled: &Arc<BottledCtx>,
    args: ProvisionArgs,
) -> ProvisionAnswer {
    let raw_name = args
        .bottle_name
        .clone()
        .unwrap_or_else(|| STEAM_BOTTLE_DEFAULT_NAME.to_string());

    // (1) Reject unsafe names before any path or argv is built (T-17-01, T-96.3-20).
    let Some(bottle_name) = sanitize_bottle_name(&raw_name).map(str::to_string) else {
        log::error!("Steam bottled: setup: rejected an unsafe bottle name (T-17-01)");
        return ProvisionAnswer::failed(format!("Invalid bottle name: \"{raw_name}\""));
    };

    // (1a) PD-10: the renderer may not name a per-game bridge bottle or the retired shared one.
    if is_bridge_bottle_name(&bottle_name) {
        log::error!("Steam bottled: setup: rejected a bridge bottle's name (PD-10)");
        return ProvisionAnswer::failed(format!("Invalid bottle name: \"{raw_name}\""));
    }

    // (1b) CR-01: never provision Steam into the shared GOG/Epic Wine bottle. Compared against the TRIMMED shared value,
    // and an unset or empty one is inert. "The same folder" is decided by `same_bottle_folder` (G-96.3-2, 96.3 review
    // WR-06): the bottles folder is on a volume that folds all of Unicode and ignores the normalization form, so an ASCII
    // fold is not enough.
    let shared = bottled.global.settings();
    if let Some(shared) = shared.get("wineCrossoverBottle").and_then(Value::as_str) {
        let shared = shared.trim();
        if !shared.is_empty() && same_bottle_folder(&bottled.user_home, &bottle_name, shared) {
            log::error!(
                "Steam bottled: setup: refusing to provision Steam into the shared GOG/Epic Wine bottle (CR-01)"
            );
            return ProvisionAnswer::failed(
                "Refusing to provision Steam into the shared Wine bottle.",
            );
        }
    }

    // (1c) CrossOver only, before any side effect.
    let mut vouched: Option<Value> = None;
    if let Some(wine) = &args.wine_version {
        if engine_type(wine) != "crossover" {
            log::error!("Steam bottled: setup: rejected a non-CrossOver engine");
            return ProvisionAnswer::failed(format!(
                "The Steam bottle requires a CrossOver engine, got \"{}\"",
                engine_type(wine)
            ));
        }
        // (1d) PD-10: the engine's `bin` must be one GameLib detected, before it is stored or used as a hint (T-96.3-19).
        // The engine is matched by `bin` alone and the DETECTED record, not the renderer's copy, is what is stored and
        // hinted (96.3 review IN-03), so a renderer-supplied `name`, `lib` or `wineserver` never reaches the row.
        let given = wine
            .get("bin")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let engines = bottled.engines.clone();
        let detected = on_plain_thread("steambridge-detect-engines", move || engines.detected())
            .await
            .unwrap_or_default();
        let found = if given.is_empty() {
            None
        } else {
            detected
                .into_iter()
                .find(|record| record.get("bin").and_then(Value::as_str) == Some(given.as_str()))
        };
        let Some(found) = found else {
            log::error!("Steam bottled: setup: rejected an engine that was not detected (PD-10)");
            return ProvisionAnswer::failed(UNKNOWN_BIN);
        };
        // The renderer said `crossover`; GameLib's own detection of that `bin` decides (IN-03).
        if engine_type(&found) != "crossover" {
            log::error!("Steam bottled: setup: rejected an engine detected as non-CrossOver");
            return ProvisionAnswer::failed(format!(
                "The Steam bottle requires a CrossOver engine, got \"{}\"",
                engine_type(&found)
            ));
        }
        vouched = Some(found);
    }

    // (1e) CrossOver is located: the vouched engine's `bin` first, then the row's own, as `crossoverBinDir` hinted.
    let mut hints: Vec<String> = Vec::new();
    if let Some(bin) = vouched
        .as_ref()
        .and_then(|wine| wine.get("bin"))
        .and_then(Value::as_str)
    {
        hints.push(bin.to_string());
    }
    hints.extend(persisted_wine_bins(bottled));
    let locator = bottled.crossover.clone();
    let located = on_plain_thread("steambridge-cx-locate", move || locator.wine(&hints))
        .await
        .ok()
        .flatten();
    let bin_dir: Option<String> = located
        .as_ref()
        .and_then(|wine| wine.get("bin").and_then(Value::as_str))
        .and_then(|bin| Path::new(bin).parent())
        .map(|dir| dir.to_string_lossy().into_owned());

    // A ready bottle with CrossOver since uninstalled still answers `done`: the missing-CrossOver error is for a create.
    let home = &bottled.user_home;
    let ready = facts::is_ready(home, &bottle_name);
    if bin_dir.is_none() && !ready {
        log::warn!("Steam bottled: setup: CrossOver was not found, nothing created");
        return ProvisionAnswer::coded(CROSSOVER_MISSING, CROSSOVER_REQUIRED_MESSAGE);
    }

    // (2) The chosen identity is persisted before the settings are composed.
    store(bottled, "bottleName", Value::String(bottle_name.clone()));
    store(
        bottled,
        "wineCrossoverBottle",
        Value::String(bottle_name.clone()),
    );
    if let Some(wine) = &vouched {
        store(bottled, "wineVersion", wine.clone());
    }

    // (3) Idempotent short-circuit: the bottle is FULLY ready (conf and steam.exe).
    if ready {
        // A literal: no path, setting, bottle name or engine location (T-28-04). Positive evidence for UAT item 13.
        log::info!("Steam bottled: setup: already provisioned, nothing installed");
        return ProvisionAnswer::done();
    }

    // From here the status poll must not take a half-written `steam.exe` for a finished setup.
    bottled.set_first_run(Some(FirstRun::Installing));

    // (4) Create the bottle, unless it was created already and only the installer is missing (the resume).
    if facts::is_provisioned(home, &bottle_name) {
        log::info!("Steam bottled: setup: resuming a half-provisioned bottle, no create");
    } else if let Some(failed) = create_bottle(session, bottled, &bottle_name, bin_dir).await {
        return failed;
    }

    // (5) The installer: fetched once per run (HTTPS only, `.part` then rename, the port's memory), then run.
    let redist = bottled.steam_support_path.join("redist");
    let installer = redist.join("SteamSetup.exe");
    if std::fs::create_dir_all(&redist).is_err() {
        log::error!("Steam bottled: setup: the installer folder could not be made");
        return ProvisionAnswer::failed(
            "Failed to download SteamSetup.exe: the installer folder could not be made",
        );
    }
    if let Err(error) = bottled.payload.fetch(STEAM_SETUP_EXE_URL, &installer).await {
        log::error!("Steam bottled: setup: the installer download failed");
        return ProvisionAnswer::failed(format!("Failed to download SteamSetup.exe: {error}"));
    }

    // (6) The Wine check, for the reserved synthetic app so it never collides with a real game (Pitfall 6).
    let composed = compose(bottled);
    if let Some(wine) = composed.corrected_wine {
        // The TypeScript getter persisted the CrossOver engine on this first read; the setup is where it is written now.
        store(bottled, "wineVersion", wine);
    }
    match bottled
        .wine_check
        .check(WINE_CHECK_APP_NAME, composed.settings.clone())
        .await
    {
        Ok(checked) => {
            let wine = checked.wine_version.filter(|w| !w.is_null()).or_else(|| {
                composed
                    .settings
                    .get("wineVersion")
                    .filter(|w| !w.is_null())
                    .cloned()
            });
            // Only a CrossOver engine is stored: the shared bottle was made by `cxbottle` and only CrossOver's own `wine`
            // can be dispatched into it (D-08). The TypeScript stored whatever the check left, which is how a GPTK engine
            // got into the row (`steam-bottle-gptk-engine-produces-broken-bottle`).
            if let (true, Some(wine)) = (checked.ok, wine) {
                if engine_type(&wine) == "crossover" {
                    store(bottled, "wineVersion", wine);
                } else {
                    log::warn!("Steam bottled: setup: the Wine check settled on a non-CrossOver engine, not stored");
                }
            }
        }
        Err(word) => {
            log::warn!("Steam bottled: setup: the Wine check step failed ({word})");
        }
    }

    // (7) The installer, silently, to its end.
    let settings = compose(bottled);
    if let Some(wine) = settings.corrected_wine.clone() {
        store(bottled, "wineVersion", wine);
    }
    let Ok(settings) = serde_json::from_value(settings.settings) else {
        log::error!("Steam bottled: setup: the Steam bottle's settings are not usable");
        return ProvisionAnswer::failed(launch_failed("bottle-settings-unusable"));
    };
    let record_nothing: PidSink = Arc::new(|_pid| {});
    let spec = WineLaunchSpec {
        app_id: INSTALLER_SPAWN_ID.to_string(),
        generation: Generation::UNTRACKED,
        settings,
        command_parts: vec![installer.to_string_lossy().into_owned(), SILENT.to_string()],
        start_folder: redist.to_string_lossy().into_owned(),
        wait: false,
        proton_verb: "run",
        skip_prefix_check: true,
        wine_log: None,
        forward_shim_trace: false,
        pid_sink: record_nothing,
        crash_sink: Arc::new(|| {}),
        // A Helper's whole group ends with GameLib, and that group can hold the bottle's wineserver, which Steam's first
        // run goes on using. Its own reason, independent of PD-02 (the Play launcher, `launch.rs`).
        spawn_class: WineSpawnClass::Game,
    };
    let child = match session.wine.spawn(spec) {
        Ok(child) => child,
        Err(word) => {
            log::error!("Steam bottled: setup: the installer could not be started ({word})");
            return ProvisionAnswer::failed(launch_failed(&word));
        }
    };
    let token = bottled.shutdown.token();
    let ended = token
        .run_until_cancelled(tokio::time::timeout(INSTALLER_BOUND, child.exit))
        .await;
    let code = match ended {
        None => return ProvisionAnswer::failed(SHUTTING_DOWN),
        Some(Err(_)) => {
            log::error!("Steam bottled: setup: the installer did not end in time");
            return ProvisionAnswer::failed(INSTALLER_TIMED_OUT);
        }
        Some(Ok(exit)) => {
            if let Some(word) = exit.error {
                log::error!("Steam bottled: setup: the installer did not run ({word})");
                return ProvisionAnswer::failed(launch_failed(&word));
            }
            exit.code
        }
    };

    // (8) The bottle is what says whether it worked, not the exit code alone.
    if !facts::is_ready(home, &bottle_name) {
        log::error!(
            "Steam bottled: setup: the installer ended (code {code:?}) and left no steam.exe"
        );
        return ProvisionAnswer::failed(INSTALLER_LEFT_NOTHING);
    }
    log::info!("Steam bottled: setup: Steam is installed (code {code:?})");

    // (9) Steam's own update and sign-in, followed by a task of its own: the setup answers now.
    first_run::start(session, bottled, &bottle_name);
    ProvisionAnswer::done()
}

/// The answer when the installer ended and Steam is not there.
const INSTALLER_LEFT_NOTHING: &str = "SteamSetup.exe ended without installing Steam";

/// The answer when the installer was still running at [`INSTALLER_BOUND`].
const INSTALLER_TIMED_OUT: &str = "SteamSetup.exe did not finish in time";

/// The failure text of an installer that could not be started.
fn launch_failed(word: &str) -> String {
    format!("Failed to launch SteamSetup.exe inside the bottle: {word}")
}

/// The Steam bottle's composed settings (`getSteamBottleSettings`), over the context's ports.
fn compose(bottled: &BottledCtx) -> facts::Composed {
    facts::settings(&*bottled.global, &*bottled.config, &*bottled.crossover)
}

/// Creates the bottle through the engine's capped CrossOver create. `None` when the bottle exists afterwards, otherwise the
/// answer to give. `bin_dir` is `Some`: the missing-CrossOver arm answered before a create was reached.
async fn create_bottle(
    session: &Arc<SessionCtx>,
    bottled: &Arc<BottledCtx>,
    bottle_name: &str,
    bin_dir: Option<String>,
) -> Option<ProvisionAnswer> {
    let Some(bin_dir) = bin_dir else {
        return Some(ProvisionAnswer::coded(
            CROSSOVER_MISSING,
            CROSSOVER_REQUIRED_MESSAGE,
        ));
    };
    let engine = session.engine.clone();
    let args = json!({ "bottleName": bottle_name, "binDir": bin_dir });
    // No `createTimeoutMs`: the engine's own 120 s cap. No cancel id: the engine ends the create itself when the app quits.
    let reply = on_plain_thread("steambridge-bottled-create", move || {
        engine.op("engine_bottle_create_crossover", args)
    })
    .await;
    let failed_text = format!("Failed to create CrossOver bottle \"{bottle_name}\"");
    match reply {
        Ok(Ok(reply)) if reply["status"] == "done" => {
            if facts::is_provisioned(&bottled.user_home, bottle_name) {
                None
            } else {
                log::error!("Steam bottled: setup: the create left no cxbottle.conf");
                Some(ProvisionAnswer::failed(failed_text))
            }
        }
        Ok(Ok(reply)) => {
            log::error!("Steam bottled: setup: the CrossOver create failed");
            let text = reply["error"].as_str().map_or(failed_text, str::to_string);
            // The TypeScript answered a failed create with no code; only the cap and a cancel are new reasons worth one.
            Some(match reply["errorCode"].as_str() {
                Some(code) if code == CROSSOVER_CREATE_TIMEOUT || code == PROVISION_ABORTED => {
                    ProvisionAnswer::coded(code, text)
                }
                _ => ProvisionAnswer::failed(text),
            })
        }
        Ok(Err(word)) => {
            log::error!("Steam bottled: setup: the CrossOver create was refused ({word})");
            Some(ProvisionAnswer::failed(format!("{failed_text}: {word}")))
        }
        Err(_) => {
            log::error!("Steam bottled: setup: the CrossOver create could not run");
            Some(ProvisionAnswer::failed(format!(
                "{failed_text}: create-unavailable"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use serde_json::json;

    use super::super::{
        BottleConfig, BottleWineCheck, CrossoverLocator, DetectedEngines, GlobalSettings,
        SetupPayload, WineCheckAnswer,
    };
    use super::*;
    use crate::ports::BridgeEngine;
    use crate::session::ports::{WineChild, WineExit, WineLaunch};

    /// Awaits `future` on a throwaway current-thread runtime.
    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("a runtime")
            .block_on(future)
    }

    fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Everything a setup did, in order, as words.
    #[derive(Default)]
    struct Journal(Mutex<Vec<String>>);

    impl Journal {
        fn add(&self, line: impl Into<String>) {
            locked(&self.0).push(line.into());
        }
        fn lines(&self) -> Vec<String> {
            locked(&self.0).clone()
        }
    }

    struct Row {
        values: Mutex<HashMap<String, Value>>,
        journal: Arc<Journal>,
    }

    impl BottleConfig for Row {
        fn get(&self, key: &str) -> Option<Value> {
            locked(&self.values).get(key).cloned()
        }
        fn set(&self, key: &str, value: Value) -> Result<(), String> {
            self.journal.add(format!("row {key}"));
            locked(&self.values).insert(key.to_string(), value);
            Ok(())
        }
    }

    struct Global(Value);

    impl GlobalSettings for Global {
        fn settings(&self) -> Value {
            self.0.clone()
        }
    }

    struct Locator(Option<String>);

    impl CrossoverLocator for Locator {
        fn wine(&self, _hints: &[String]) -> Option<Value> {
            self.0
                .as_ref()
                .map(|bin| json!({ "bin": bin, "name": "CrossOver", "type": "crossover" }))
        }
    }

    struct Engines(Vec<Value>);

    impl DetectedEngines for Engines {
        fn detected(&self) -> Vec<Value> {
            self.0.clone()
        }
    }

    /// An engine whose create seeds `cxbottle.conf` the way a real create does.
    struct Engine {
        home: PathBuf,
        journal: Arc<Journal>,
        answer: Mutex<Option<Value>>,
    }

    impl BridgeEngine for Engine {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.journal.add(format!("engine {op}"));
            if let Some(answer) = locked(&self.answer).clone() {
                return Ok(answer);
            }
            let name = args["bottleName"].as_str().unwrap_or_default();
            let dir = gamelib_steaminstall::bridge_facts::bottle_dir(&self.home, name);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").map_err(|e| e.to_string())?;
            Ok(json!({ "status": "done", "createdHere": true }))
        }
    }

    struct Payload {
        journal: Arc<Journal>,
        fails: bool,
    }

    impl SetupPayload for Payload {
        fn fetch(&self, url: &str, dest: &Path) -> BoxFuture<Result<(), String>> {
            self.journal.add(format!("fetch {url}"));
            let ok = !self.fails;
            let dest = dest.to_path_buf();
            Box::pin(async move {
                if ok {
                    fs::write(dest, "MZ").map_err(|e| e.to_string())
                } else {
                    Err("network down".to_string())
                }
            })
        }
    }

    /// A payload whose fetch parks until `release` is cancelled, so a setup can be held in flight (WR-04).
    struct HeldPayload {
        journal: Arc<Journal>,
        release: tokio_util::sync::CancellationToken,
    }

    impl SetupPayload for HeldPayload {
        fn fetch(&self, url: &str, dest: &Path) -> BoxFuture<Result<(), String>> {
            self.journal.add(format!("fetch {url}"));
            let release = self.release.clone();
            let dest = dest.to_path_buf();
            Box::pin(async move {
                release.cancelled().await;
                fs::write(dest, "MZ").map_err(|e| e.to_string())
            })
        }
    }

    struct Check {
        journal: Arc<Journal>,
    }

    impl BottleWineCheck for Check {
        fn check(
            &self,
            app_name: &str,
            settings: Value,
        ) -> BoxFuture<Result<WineCheckAnswer, String>> {
            self.journal.add(format!("check {app_name}"));
            Box::pin(async move {
                Ok(WineCheckAnswer {
                    ok: true,
                    wine_version: settings.get("wineVersion").cloned(),
                })
            })
        }
    }

    /// What one installer spawn was asked: command parts, start folder, `wait`, spawn class.
    type SpawnRecord = (Vec<String>, String, bool, WineSpawnClass);

    /// What the scripted installer does.
    #[derive(Clone, Copy, PartialEq)]
    enum Installer {
        /// Leaves `steam.exe` and exits 0.
        Installs,
        /// Exits with this code and leaves nothing.
        LeavesNothing(i32),
        /// Never ends.
        Hangs,
        /// Wine refuses to run it.
        NotRun,
    }

    struct Wine {
        home: PathBuf,
        journal: Arc<Journal>,
        specs: Mutex<Vec<SpawnRecord>>,
        /// When set, every spawn is refused with this word.
        refuse: Option<String>,
        installer: Mutex<Installer>,
    }

    impl WineLaunch for Wine {
        fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
            self.journal.add("spawn");
            if let Some(word) = &self.refuse {
                return Err(word.clone());
            }
            locked(&self.specs).push((
                spec.command_parts.clone(),
                spec.start_folder.clone(),
                spec.wait,
                spec.spawn_class,
            ));
            let never = || WineChild {
                exit: Box::pin(std::future::pending()),
            };
            if !spec.command_parts[0].ends_with("SteamSetup.exe") {
                return Ok(never());
            }
            let ended = |code, error: Option<&str>| {
                let error = error.map(str::to_string);
                Ok(WineChild {
                    exit: Box::pin(std::future::ready(WineExit { code, error })),
                })
            };
            match *locked(&self.installer) {
                Installer::Hangs => Ok(never()),
                Installer::NotRun => ended(None, Some("wine-not-run")),
                Installer::LeavesNothing(code) => ended(Some(code), None),
                Installer::Installs => {
                    let bottle = spec.settings.wine_crossover_bottle.clone();
                    let steam = gamelib_steaminstall::bridge_facts::bottle_dir(&self.home, &bottle)
                        .join("drive_c/Program Files (x86)/Steam");
                    fs::create_dir_all(&steam).unwrap();
                    fs::write(steam.join("steam.exe"), "MZ").unwrap();
                    ended(Some(0), None)
                }
            }
        }
    }

    const CX_BIN: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine";

    struct Rig {
        home: tempfile::TempDir,
        journal: Arc<Journal>,
        row: Arc<Row>,
        session: Arc<SessionCtx>,
        bottled: Arc<BottledCtx>,
        wine: Arc<Wine>,
        shutdown: Shutdown,
    }

    fn rig(global: Value, detected: Vec<Value>, payload_fails: bool) -> Rig {
        rig_with_payload(global, detected, |journal| {
            Arc::new(Payload {
                journal: journal.clone(),
                fails: payload_fails,
            })
        })
    }

    fn rig_with_payload(
        global: Value,
        detected: Vec<Value>,
        payload: impl FnOnce(&Arc<Journal>) -> Arc<dyn SetupPayload>,
    ) -> Rig {
        rig_full(global, detected, payload, None, None)
    }

    /// A darwin rig (a task handle on the current runtime, a recording raiser) whose installer spawn is refused when
    /// `refuse` is set. Run it inside `#[tokio::test(start_paused = true)]`.
    fn darwin_rig(refuse: Option<&str>) -> (Rig, Arc<Recorder>) {
        let recorder = Arc::new(Recorder::default());
        let rig = rig_full(
            cx_global(),
            Vec::new(),
            |journal| {
                Arc::new(Payload {
                    journal: journal.clone(),
                    fails: false,
                })
            },
            refuse.map(str::to_string),
            Some(recorder.clone()),
        );
        (rig, recorder)
    }

    /// A raiser whose every run answers `none` (a miss), counting the runs.
    #[derive(Default)]
    struct Recorder {
        runs: std::sync::atomic::AtomicUsize,
    }

    impl Recorder {
        fn count(&self) -> usize {
            self.runs.load(Ordering::SeqCst)
        }
    }

    impl super::super::ScriptRaiser for Recorder {
        fn run(&self, _script: &str) -> BoxFuture<Result<String, String>> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok("none".to_string()) })
        }
    }

    fn rig_full(
        global: Value,
        detected: Vec<Value>,
        payload: impl FnOnce(&Arc<Journal>) -> Arc<dyn SetupPayload>,
        refuse: Option<String>,
        darwin: Option<Arc<Recorder>>,
    ) -> Rig {
        let home = tempfile::tempdir().unwrap();
        let journal = Arc::new(Journal::default());
        let shutdown = Shutdown::new();
        let row = Arc::new(Row {
            values: Mutex::new(HashMap::new()),
            journal: journal.clone(),
        });
        let wine = Arc::new(Wine {
            home: home.path().to_path_buf(),
            journal: journal.clone(),
            specs: Mutex::new(Vec::new()),
            refuse,
            installer: Mutex::new(Installer::Installs),
        });
        let session = SessionCtx::new(shutdown.clone())
            .with_platform(if darwin.is_some() { "darwin" } else { "linux" })
            .with_user_home(home.path().to_path_buf())
            .with_engine(Arc::new(Engine {
                home: home.path().to_path_buf(),
                journal: journal.clone(),
                answer: Mutex::new(None),
            }))
            .with_wine(wine.clone());
        let session = Arc::new(if darwin.is_some() {
            session.with_task_handle(tokio::runtime::Handle::current())
        } else {
            session
        });
        let mut bottled = BottledCtx::new(shutdown.clone(), home.path().to_path_buf())
            .with_config(row.clone())
            .with_global(Arc::new(Global(global)))
            .with_crossover(Arc::new(Locator(Some(CX_BIN.to_string()))))
            .with_steam_support_path(home.path().join("steam_store"))
            .with_payload(payload(&journal))
            .with_wine_check(Arc::new(Check {
                journal: journal.clone(),
            }))
            .with_engines(Arc::new(Engines(detected)));
        if let Some(recorder) = darwin {
            bottled = bottled.with_script_raiser(recorder);
        }
        let bottled = Arc::new(bottled);
        Rig {
            home,
            journal,
            row,
            session,
            bottled,
            wine,
            shutdown,
        }
    }

    /// A detected CrossOver engine's own record.
    fn crossover_record(bin: &str) -> Value {
        json!({ "bin": bin, "name": "CrossOver", "type": "crossover" })
    }

    fn cx_global() -> Value {
        json!({ "wineVersion": { "bin": CX_BIN, "name": "CrossOver", "type": "crossover" } })
    }

    fn args(name: Option<&str>, wine: Option<Value>) -> ProvisionArgs {
        ProvisionArgs {
            bottle_name: name.map(str::to_string),
            wine_version: wine,
        }
    }

    fn run_setup(rig: &Rig, args: ProvisionArgs) -> ProvisionAnswer {
        block_on(provision_with(&rig.session, &rig.bottled, args))
    }

    #[test]
    fn a_fresh_setup_installs_steam_silently_and_then_starts_it() {
        let rig = rig(cx_global(), Vec::new(), false);
        let answer = run_setup(&rig, args(None, None));
        assert_eq!(answer, ProvisionAnswer::done());
        assert_eq!(
            rig.journal.lines(),
            [
                "row bottleName",
                "row wineCrossoverBottle",
                "engine engine_bottle_create_crossover",
                &format!("fetch {STEAM_SETUP_EXE_URL}"),
                "row wineVersion",
                "check __gamelib_steam_bottle__",
                "row wineVersion",
                "spawn",
                "spawn",
            ]
        );
        let redist = rig.home.path().join("steam_store").join("redist");
        let specs = locked(&rig.wine.specs).clone();
        let steam_exe = facts::steam_exe_path(rig.home.path(), "GameLibSteam").unwrap();
        assert_eq!(
            specs,
            [
                (
                    vec![
                        redist.join("SteamSetup.exe").to_string_lossy().into_owned(),
                        "/S".to_string()
                    ],
                    redist.to_string_lossy().into_owned(),
                    false,
                    WineSpawnClass::Game
                ),
                // Not `-silent`: the sign-in window is what this start is for.
                (
                    vec![steam_exe.to_string_lossy().into_owned()],
                    String::new(),
                    false,
                    WineSpawnClass::Game
                )
            ]
        );
        assert_eq!(rig.bottled.first_run(), Some(FirstRun::Starting));
        assert_eq!(rig.row.get("provisioned"), None, "IN-10: no flag is stored");
    }

    /// WR-04: a second setup while one is in flight answers busy and starts nothing, whatever bottle it names.
    #[tokio::test]
    async fn a_second_setup_while_one_is_in_flight_answers_busy_and_starts_nothing() {
        let release = tokio_util::sync::CancellationToken::new();
        let held = release.clone();
        let rig = rig_with_payload(cx_global(), Vec::new(), move |journal| {
            Arc::new(HeldPayload {
                journal: journal.clone(),
                release: held,
            })
        });
        let first = tokio::spawn({
            let (session, bottled) = (rig.session.clone(), rig.bottled.clone());
            async move { provision_with(&session, &bottled, args(None, None)).await }
        });
        // Wait until the first is parked in its fetch.
        for _ in 0..500 {
            if rig.journal.lines().iter().any(|l| l.starts_with("fetch ")) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let before = rig.journal.lines();
        assert!(before.iter().any(|l| l.starts_with("fetch ")), "{before:?}");

        let busy = ProvisionAnswer::failed(BUSY);
        assert_eq!(
            provision_with(&rig.session, &rig.bottled, args(None, None)).await,
            busy
        );
        assert_eq!(
            provision_with(&rig.session, &rig.bottled, args(Some("OtherSteam"), None)).await,
            busy,
            "a different name is the same Steam bottle row"
        );
        let after = rig.journal.lines();
        assert_eq!(after, before, "the busy calls touched nothing");
        assert_eq!(after.iter().filter(|l| l.starts_with("fetch ")).count(), 1);
        assert_eq!(
            after
                .iter()
                .filter(|l| *l == "engine engine_bottle_create_crossover")
                .count(),
            1
        );
        assert!(locked(&rig.wine.specs).is_empty());

        release.cancel();
        assert_eq!(first.await.unwrap(), ProvisionAnswer::done());
        // The slot is free again.
        assert_eq!(
            provision_with(&rig.session, &rig.bottled, args(None, None)).await,
            ProvisionAnswer::done()
        );
    }

    /// WR-04: the slot is released after a failure too, and two contexts never answer each other busy.
    #[tokio::test]
    async fn the_busy_slot_is_released_after_a_success_and_after_a_failure() {
        let failing = rig(cx_global(), Vec::new(), true);
        let first = provision_with(&failing.session, &failing.bottled, args(None, None)).await;
        assert!(!first.done);
        assert!(first.error.as_deref() != Some(BUSY), "{first:?}");
        let second = provision_with(&failing.session, &failing.bottled, args(None, None)).await;
        assert_eq!(second, first, "the same download failure, not busy");

        let ok = rig(cx_global(), Vec::new(), false);
        assert_eq!(
            provision_with(&ok.session, &ok.bottled, args(None, None)).await,
            ProvisionAnswer::done()
        );
        assert_eq!(
            provision_with(&ok.session, &ok.bottled, args(None, None)).await,
            ProvisionAnswer::done()
        );
    }

    #[test]
    fn an_all_whitespace_or_dotdot_name_is_refused_before_any_write() {
        for raw in ["   ", "", "..", "a/..", "a\\b"] {
            let rig = rig(cx_global(), Vec::new(), false);
            let answer = run_setup(&rig, args(Some(raw), None));
            assert_eq!(
                answer,
                ProvisionAnswer::failed(format!("Invalid bottle name: \"{raw}\"")),
                "{raw:?}"
            );
            assert!(rig.journal.lines().is_empty(), "{raw:?}");
        }
    }

    #[test]
    fn a_bridge_bottle_name_is_refused_with_no_write_and_no_spawn() {
        for raw in [
            "GameLibSteamBridge-206060",
            "GameLibSteamBridge",
            "gamelibsteambridge-206060",
            "  GameLibSteamBridge-1  ",
        ] {
            let rig = rig(cx_global(), Vec::new(), false);
            let answer = run_setup(&rig, args(Some(raw), None));
            assert_eq!(
                answer,
                ProvisionAnswer::failed(format!("Invalid bottle name: \"{raw}\"")),
                "{raw:?}"
            );
            assert!(rig.journal.lines().is_empty(), "{raw:?}: nothing happened");
            assert!(locked(&rig.wine.specs).is_empty(), "{raw:?}");
        }
        // A name that only starts like one is a different bottle and is not refused by this rule.
        assert!(!is_bridge_bottle_name("GameLibSteamBridgeX"));
        assert!(!is_bridge_bottle_name("GameLibSteamBridge-"));
        assert!(!is_bridge_bottle_name("GameLibSteamBridge-12a"));
        assert!(!is_bridge_bottle_name("GameLibSteam"));
    }

    #[test]
    fn the_shared_bottle_is_refused_by_its_trimmed_name_and_an_empty_one_blocks_nothing() {
        let rig_shared = rig(
            json!({ "wineCrossoverBottle": " GameLib " }),
            Vec::new(),
            false,
        );
        assert_eq!(
            run_setup(&rig_shared, args(Some("GameLib"), None)),
            ProvisionAnswer::failed("Refusing to provision Steam into the shared Wine bottle.")
        );
        assert!(rig_shared.journal.lines().is_empty());
        let rig_empty = rig(json!({ "wineCrossoverBottle": "  " }), Vec::new(), false);
        assert!(run_setup(&rig_empty, args(Some("GameLib"), None)).done);
    }

    /// G-96.3-2 / WR-01 / WR-06: the bottles folder is on a case-insensitive volume that folds all of Unicode, so
    /// `gamelib` and `été` are the shared `GameLib` and `Été` folders.
    #[test]
    fn the_shared_bottle_is_refused_whatever_the_case_of_its_name() {
        let refused =
            ProvisionAnswer::failed("Refusing to provision Steam into the shared Wine bottle.");
        for (shared, requested) in [
            ("GameLib", "gamelib"),
            (" gamelib ", "GAMELIB"),
            ("Été", "été"),
            ("été", "ÉTÉ"),
        ] {
            let rig_shared = rig(json!({ "wineCrossoverBottle": shared }), Vec::new(), false);
            assert_eq!(
                run_setup(&rig_shared, args(Some(requested), None)),
                refused,
                "{shared:?} vs {requested:?}"
            );
            assert!(
                rig_shared.journal.lines().is_empty(),
                "{requested:?}: nothing happened"
            );
            assert!(
                locked(&rig_shared.wine.specs).is_empty(),
                "{requested:?}: nothing spawned"
            );
        }
        // A different bottle gets past the guard and runs a fresh setup (IN-08: a concrete answer, not "anything but
        // refused", which any other failure would also satisfy).
        let rig_other = rig(
            json!({ "wineCrossoverBottle": "GameLib" }),
            Vec::new(),
            false,
        );
        assert_eq!(
            run_setup(&rig_other, args(Some("GameLibSteam"), None)),
            ProvisionAnswer::done()
        );
        assert_eq!(
            rig_other.journal.lines().first().map(String::as_str),
            Some("row bottleName")
        );
    }

    /// WR-06: a symlink alias of the shared bottle's folder is the shared bottle.
    #[cfg(unix)]
    #[test]
    fn a_symlink_alias_of_the_shared_bottle_is_refused() {
        use gamelib_steaminstall::bridge_facts::bottle_dir;
        let rig = rig(
            json!({ "wineCrossoverBottle": "Shared" }),
            Vec::new(),
            false,
        );
        let shared = bottle_dir(rig.home.path(), "Shared");
        fs::create_dir_all(&shared).unwrap();
        std::os::unix::fs::symlink(&shared, bottle_dir(rig.home.path(), "Alias")).unwrap();
        assert_eq!(
            run_setup(&rig, args(Some("Alias"), None)),
            ProvisionAnswer::failed("Refusing to provision Steam into the shared Wine bottle.")
        );
        assert!(rig.journal.lines().is_empty());
        assert!(locked(&rig.wine.specs).is_empty());
    }

    /// WR-06: APFS ignores the Unicode normalization form, so the NFD spelling of the shared NFC folder is the shared
    /// bottle. Only macOS's volume does this, so only macOS runs it.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_other_normalization_form_of_the_shared_bottle_is_refused() {
        use gamelib_steaminstall::bridge_facts::bottle_dir;
        let rig = rig(
            json!({ "wineCrossoverBottle": "Caf\u{e9}" }),
            Vec::new(),
            false,
        );
        fs::create_dir_all(bottle_dir(rig.home.path(), "Caf\u{e9}")).unwrap();
        assert_eq!(
            run_setup(&rig, args(Some("Cafe\u{301}"), None)),
            ProvisionAnswer::failed("Refusing to provision Steam into the shared Wine bottle.")
        );
        assert!(rig.journal.lines().is_empty());
        assert!(locked(&rig.wine.specs).is_empty());
    }

    /// WR-06: an unsafe stored shared name is never stat'ed (the filesystem arm takes only a sanitized one), so it is
    /// compared as text and refuses nothing here.
    #[test]
    fn an_unsafe_stored_shared_name_is_compared_as_text_only() {
        let rig = rig(
            json!({ "wineCrossoverBottle": "../GameLib" }),
            Vec::new(),
            false,
        );
        assert_eq!(
            run_setup(&rig, args(Some("GameLibSteam"), None)),
            ProvisionAnswer::done()
        );
    }

    #[test]
    fn a_wine_version_that_is_not_a_detected_engine_is_refused_and_stores_nothing() {
        let rig = rig(cx_global(), vec![crossover_record("/other/wine")], false);
        let wine = json!({ "bin": CX_BIN, "name": "CrossOver", "type": "crossover" });
        let answer = run_setup(&rig, args(None, Some(wine)));
        assert_eq!(answer, ProvisionAnswer::failed("unknown-bin"));
        assert!(
            rig.journal.lines().is_empty(),
            "stored nothing, spawned nothing"
        );
        assert_eq!(rig.row.get("wineVersion"), None);

        // No `bin` at all is no detected engine either.
        let none = rig_with_detected_cx();
        let nameless = json!({ "type": "crossover" });
        assert_eq!(
            run_setup(&none, args(None, Some(nameless))),
            ProvisionAnswer::failed("unknown-bin")
        );
    }

    fn rig_with_detected_cx() -> Rig {
        rig(cx_global(), vec![crossover_record(CX_BIN)], false)
    }

    #[test]
    fn a_detected_crossover_engine_is_stored_and_a_non_crossover_one_is_refused_first() {
        let rig = rig_with_detected_cx();
        let wine = json!({ "bin": CX_BIN, "name": "CrossOver", "type": "crossover" });
        assert!(run_setup(&rig, args(None, Some(wine.clone()))).done);
        assert_eq!(rig.row.get("wineVersion"), Some(wine));

        let toolkit = rig_with_detected_cx();
        let gptk = json!({ "bin": CX_BIN, "type": "toolkit" });
        assert_eq!(
            run_setup(&toolkit, args(None, Some(gptk))),
            ProvisionAnswer::failed(
                "The Steam bottle requires a CrossOver engine, got \"toolkit\""
            )
        );
        let untyped = rig_with_detected_cx();
        assert_eq!(
            run_setup(&untyped, args(None, Some(json!({ "bin": CX_BIN })))),
            ProvisionAnswer::failed(
                "The Steam bottle requires a CrossOver engine, got \"undefined\""
            )
        );
        assert!(toolkit.journal.lines().is_empty() && untyped.journal.lines().is_empty());
    }

    #[test]
    fn a_setup_stores_the_detected_engines_own_record_never_the_renderers_copy() {
        let detected = crossover_record(CX_BIN);
        let rig = rig(cx_global(), vec![detected.clone()], false);
        let renderer = json!({
            "bin": CX_BIN,
            "name": "Renamed",
            "type": "crossover",
            "lib": "/tmp/evil",
            "wineserver": "/tmp/evil-ws"
        });
        assert!(run_setup(&rig, args(None, Some(renderer))).done);
        assert_eq!(rig.row.get("wineVersion"), Some(detected));
    }

    #[test]
    fn a_renderer_crossover_claim_for_a_bin_detected_as_another_type_is_refused_and_stores_nothing()
    {
        let rig = rig(
            cx_global(),
            vec![json!({ "bin": CX_BIN, "name": "Wine", "type": "wine" })],
            false,
        );
        let renderer = json!({ "bin": CX_BIN, "type": "crossover" });
        assert_eq!(
            run_setup(&rig, args(None, Some(renderer))),
            ProvisionAnswer::failed("The Steam bottle requires a CrossOver engine, got \"wine\"")
        );
        assert!(rig.journal.lines().is_empty(), "stored nothing");
        assert_eq!(rig.row.get("wineVersion"), None);
    }

    /// Every way the installer can fail answers an error, starts no Steam and leaves no setup state behind.
    #[tokio::test(start_paused = true)]
    async fn an_installer_that_did_not_install_steam_is_an_error_and_starts_nothing_more() {
        for (installer, want) in [
            (
                Installer::LeavesNothing(0),
                INSTALLER_LEFT_NOTHING.to_string(),
            ),
            (
                Installer::LeavesNothing(2),
                INSTALLER_LEFT_NOTHING.to_string(),
            ),
            (Installer::NotRun, launch_failed("wine-not-run")),
        ] {
            let (rig, recorder) = darwin_rig(None);
            *locked(&rig.wine.installer) = installer;
            let answer = provision_with(&rig.session, &rig.bottled, args(None, None)).await;
            assert_eq!(answer, ProvisionAnswer::failed(want));
            assert_eq!(locked(&rig.wine.specs).len(), 1, "the installer only");
            assert_eq!(rig.bottled.first_run(), None);
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert_eq!(recorder.count(), 0, "nothing raised");
        }
        let (rig, _) = darwin_rig(Some("spawn-refused"));
        let answer = provision_with(&rig.session, &rig.bottled, args(None, None)).await;
        assert_eq!(
            answer,
            ProvisionAnswer::failed(launch_failed("spawn-refused"))
        );
        assert_eq!(rig.bottled.first_run(), None);
    }

    /// Waits until the installer is running.
    async fn installer_running(rig: &Rig) {
        for _ in 0..2_000 {
            if !locked(&rig.wine.specs).is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the installer never started: {:?}", rig.journal.lines());
    }

    #[tokio::test]
    async fn a_running_installer_reads_as_installing_and_a_quit_ends_the_wait() {
        let rig = rig(cx_global(), Vec::new(), false);
        *locked(&rig.wine.installer) = Installer::Hangs;
        let setup = tokio::spawn({
            let (session, bottled) = (rig.session.clone(), rig.bottled.clone());
            async move { provision_with(&session, &bottled, args(None, None)).await }
        });
        installer_running(&rig).await;
        assert_eq!(rig.bottled.first_run(), Some(FirstRun::Installing));
        rig.shutdown.token().cancel();
        let answer = tokio::time::timeout(Duration::from_secs(5), setup).await;
        assert_eq!(
            answer.expect("the quit ends it").unwrap(),
            ProvisionAnswer::failed(SHUTTING_DOWN)
        );
        assert_eq!(locked(&rig.wine.specs).len(), 1, "Steam is not started");
    }

    #[tokio::test(start_paused = true)]
    async fn an_installer_that_hangs_is_given_up_on_at_the_bound() {
        let (rig, _) = darwin_rig(None);
        *locked(&rig.wine.installer) = Installer::Hangs;
        let answer = provision_with(&rig.session, &rig.bottled, args(None, None)).await;
        assert_eq!(answer, ProvisionAnswer::failed(INSTALLER_TIMED_OUT));
        assert_eq!(rig.bottled.first_run(), None);
    }

    #[test]
    fn a_setup_begun_after_the_quit_answers_shutting_down_and_starts_nothing() {
        let rig = rig(cx_global(), Vec::new(), false);
        rig.shutdown.token().cancel();
        let answer = run_setup(&rig, args(None, None));
        assert_eq!(answer, ProvisionAnswer::failed("steambridge:shutting-down"));
        assert!(rig.journal.lines().is_empty());
        assert!(locked(&rig.wine.specs).is_empty());
    }

    /// 96.3 review IN-10: the setup stores no readiness flag; every reader asks `facts::is_ready`.
    #[test]
    fn a_ready_bottle_answers_done_with_nothing_started_and_no_flag_written() {
        let rig = rig(cx_global(), Vec::new(), false);
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(rig.home.path(), "GameLibSteam");
        fs::create_dir_all(dir.join("drive_c/Program Files (x86)/Steam")).unwrap();
        fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        fs::write(
            dir.join("drive_c/Program Files (x86)/Steam/steam.exe"),
            "MZ",
        )
        .unwrap();
        assert!(run_setup(&rig, args(None, None)).done);
        assert_eq!(
            rig.journal.lines(),
            ["row bottleName", "row wineCrossoverBottle"]
        );
        assert_eq!(rig.row.get("provisioned"), None);
        // A second setup writes the same two identity rows and still no flag.
        let again = run_setup(&rig, args(None, None));
        assert!(again.done);
        assert_eq!(
            rig.journal.lines()[2..],
            ["row bottleName", "row wineCrossoverBottle"]
        );
        assert_eq!(rig.row.get("provisioned"), None);
    }

    #[test]
    fn a_setup_on_a_ready_bottle_logs_already_provisioned_once_and_starts_nothing() {
        use crate::helper::test_ports::{capture_logs, captured_here, clear_captured_here};
        capture_logs();
        let rig = rig(cx_global(), Vec::new(), false);
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(rig.home.path(), "GameLibSteam");
        fs::create_dir_all(dir.join("drive_c/Program Files (x86)/Steam")).unwrap();
        fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        fs::write(
            dir.join("drive_c/Program Files (x86)/Steam/steam.exe"),
            "MZ",
        )
        .unwrap();
        // `block_on` is a current-thread runtime, so the setup logs on this thread and only its own lines are seen.
        clear_captured_here();
        assert_eq!(run_setup(&rig, args(None, None)), ProvisionAnswer::done());
        assert!(locked(&rig.wine.specs).is_empty(), "nothing was spawned");
        let logged = captured_here();
        assert_eq!(
            logged
                .iter()
                .filter(|l| l.as_str()
                    == "Steam bottled: setup: already provisioned, nothing installed")
                .count(),
            1,
            "{logged:?}"
        );
    }

    #[test]
    fn crossover_missing_is_answered_for_a_create_but_not_for_a_ready_bottle() {
        let mut rig = rig(cx_global(), Vec::new(), false);
        rig.bottled = Arc::new(
            (*rig.bottled)
                .clone()
                .with_crossover(Arc::new(Locator(None))),
        );
        let answer = run_setup(&rig, args(None, None));
        assert_eq!(
            answer,
            ProvisionAnswer::coded("crossover-missing", CROSSOVER_REQUIRED_MESSAGE)
        );
        assert!(rig.journal.lines().is_empty(), "nothing written");
    }

    #[test]
    fn a_failed_download_launches_nothing_and_the_bottle_flag_is_never_written() {
        let rig = rig(cx_global(), Vec::new(), true);
        let answer = run_setup(&rig, args(None, None));
        assert_eq!(
            answer,
            ProvisionAnswer::failed("Failed to download SteamSetup.exe: network down")
        );
        assert!(locked(&rig.wine.specs).is_empty());
        assert_eq!(rig.row.get("provisioned"), None);
    }

    #[test]
    fn a_setup_writes_no_readiness_flag_even_when_steam_exe_exists_by_the_end() {
        let rig = rig(cx_global(), Vec::new(), false);
        // The bottle exists, steam.exe appears while the installer runs (the wine spawn is where it appears).
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(rig.home.path(), "GameLibSteam");
        fs::create_dir_all(dir.join("drive_c/Program Files (x86)/Steam")).unwrap();
        fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        let exe = dir.join("drive_c/Program Files (x86)/Steam/steam.exe");
        // Not ready at the start: the file is made by the fetch port (it runs before the check and the spawn).
        struct Making(PathBuf, Arc<Journal>);
        impl SetupPayload for Making {
            fn fetch(&self, _url: &str, dest: &Path) -> BoxFuture<Result<(), String>> {
                self.1.add("fetch");
                let (exe, dest) = (self.0.clone(), dest.to_path_buf());
                Box::pin(async move {
                    fs::write(dest, "MZ").map_err(|e| e.to_string())?;
                    fs::write(exe, "MZ").map_err(|e| e.to_string())
                })
            }
        }
        let mut rig = rig;
        rig.bottled = Arc::new(
            (*rig.bottled)
                .clone()
                .with_payload(Arc::new(Making(exe, rig.journal.clone()))),
        );
        assert!(run_setup(&rig, args(None, None)).done);
        assert_eq!(rig.row.get("provisioned"), None, "IN-10: no flag is stored");
        assert!(
            !rig.journal.lines().iter().any(|l| l == "row provisioned"),
            "no readiness flag is ever written: {:?}",
            rig.journal.lines()
        );
    }

    #[test]
    fn a_wine_check_that_settles_on_a_non_crossover_engine_stores_nothing() {
        struct Gptk;
        impl BottleWineCheck for Gptk {
            fn check(
                &self,
                _app_name: &str,
                _settings: Value,
            ) -> BoxFuture<Result<WineCheckAnswer, String>> {
                Box::pin(async {
                    Ok(WineCheckAnswer {
                        ok: true,
                        wine_version: Some(json!({ "bin": "/gptk/wine", "type": "toolkit" })),
                    })
                })
            }
        }
        // No engine in the global settings and none in the row: nothing but the check's engine could be stored.
        let mut rig = rig(json!({}), Vec::new(), false);
        rig.bottled = Arc::new((*rig.bottled).clone().with_wine_check(Arc::new(Gptk)));
        assert!(run_setup(&rig, args(None, None)).done);
        let wine_writes = rig
            .journal
            .lines()
            .iter()
            .filter(|line| *line == "row wineVersion")
            .count();
        // Only the located CrossOver's correction on the first read is written; the check's GPTK engine is not.
        assert_eq!(wine_writes, 1, "{:?}", rig.journal.lines());
        assert_eq!(
            rig.row.get("wineVersion").map(|w| engine_type(&w)),
            Some("crossover".to_string())
        );
    }

    #[test]
    fn the_answer_serializes_to_the_typescript_shape() {
        assert_eq!(
            ProvisionAnswer::done().to_json(),
            json!({ "status": "done" })
        );
        assert_eq!(
            ProvisionAnswer::coded("crossover-missing", "x").to_json(),
            json!({ "status": "error", "errorCode": "crossover-missing", "error": "x" })
        );
        assert_eq!(
            ProvisionAnswer::failed("y").to_json(),
            json!({ "status": "error", "error": "y" })
        );
    }

    #[test]
    fn the_args_are_strict() {
        assert!(serde_json::from_value::<ProvisionArgs>(json!({})).is_ok());
        assert!(serde_json::from_value::<ProvisionArgs>(
            json!({ "bottleName": "A", "wineVersion": { "bin": "x" } })
        )
        .is_ok());
        assert!(serde_json::from_value::<ProvisionArgs>(json!({ "bottleName": 1 })).is_err());
        assert!(serde_json::from_value::<ProvisionArgs>(json!({ "extra": 1 })).is_err());
    }

    #[test]
    fn the_installer_url_is_https_and_names_the_valve_cdn() {
        assert!(STEAM_SETUP_EXE_URL.starts_with("https://cdn.cloudflare.steamstatic.com/"));
        assert!(STEAM_SETUP_EXE_URL.ends_with("/SteamSetup.exe"));
    }
}
