//! The in-memory Epic library: the TypeScript `LegendaryLibraryManager` of `legendary/library.ts`, the parts that
//! read legendary's files (`loadGamesInAccount`, `refreshInstalled`, `getGameInfo`, `loadFile`). The state is
//! [`crate::ctx::LibraryState`] inside the context; the file readers are in [`crate::disk`].
//!
//! The library is parsed from legendary's JSON files, not from its stdout (RESEARCH Pattern 2), so what the
//! renderer reads is exactly the `LegendaryGameInfo` of [`crate::disk::metadata::load_file`]. This module
//! writes no store: it reads the Mac arch verdicts and the cached install info through the one store owner
//! (`gamelib_store::host::StoreHost`, through the engine context), as a reader.
//!
//! Fixed (91.1-19, `golden/library/deltas.json` `force-reload-keeps-the-old-entry-and-merges-stale-install-fields`): a forced
//! reload of a title whose file is gone, unreadable or now skipped drops the entry (the TS kept the OLD one,
//! `library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry`, `...of-skipped-title-keeps-old-entry`), and a
//! forced reload reads `installed.json` again (the TS merged the install fields from its in-memory map, so a changed
//! `save_path` was stale until `refresh_installed` ran, `library--staleness--save-path-stale-until-refresh-installed`).
//!
//! Quirks copied as recorded (D-15, filed as todos; case ids of golden/library in brackets):
//! - a file named `.json` in the metadata folder adds the empty app name, and `dotted.app.name.json` adds
//!   `dotted.app.name` (`library--loadgamesinaccount--filenames`).

use std::sync::Arc;

use gamelib_core::helper_output::{Helper, CERTIFICATE_REJECTED};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::host::Origin;
use gamelib_store::json::{Json, Num, Obj};
use gamelib_store::ops::Op;
use gamelib_store::table::row_for_key;
use indexmap::IndexMap;
use serde_json::{json, Value};
use tokio::sync::watch;

use crate::command::LegendaryCommand;
use crate::ctx::{InstallInfoFlight, LegendaryCtx, LibraryState, MacArchVerdict, Platform};
use crate::disk::{self, is_truthy, member, non_nullish, opt_member, Thrown};
use crate::runner::{run_legendary, RunError, RunOptions, SeamFuture};
use crate::stores;

impl LibraryState {
    /// Every library writer ends here: moves `rev` when the write changed something. The caller holds the library lock.
    pub(crate) fn commit(&mut self, changed: bool) {
        if changed {
            self.rev += 1;
        }
    }
}

/// The keys of an installed entry the snapshot carries: the fields of `InstalledJsonMetadata` (`legendary.ts`) plus
/// nothing else.
pub const INSTALLED_INFO_KEYS: &[&str] = &[
    "app_name",
    "base_urls",
    "can_run_offline",
    "egl_guid",
    "executable",
    "install_path",
    "install_size",
    "install_tags",
    "is_dlc",
    "launch_parameters",
    "manifest_path",
    "needs_verification",
    "platform",
    "prereq_info",
    "requires_ot",
    "save_path",
    "title",
    "version",
];

/// What `legendary_library_snapshot` answers: the whole state at one `rev`, in [`LibraryState`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendarySnapshot {
    pub rev: u64,
    pub all_games: Vec<String>,
    pub games: Vec<Json>,
    pub installed: Vec<(String, Json)>,
}

impl LegendarySnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "allGames": self.all_games,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| json!({ "appName": name, "info": info.to_value() }))
                .collect::<Vec<_>>(),
        })
    }
}

/// An installed entry as the snapshot carries it: an object cut to [`INSTALLED_INFO_KEYS`], else none. A key whose value is
/// `null` is left out: legendary writes `null` for "unset" (`manifest_path` for an install made without an override
/// manifest, `save_path`, `prereq_info`), the same as an absent key (91.2-32). The state keeps the file as it is; only the
/// wire leaves the nulls out.
fn project_installed(info: &Json) -> Option<Json> {
    let Json::Obj(fields) = info else {
        return None;
    };
    let mut out = Obj::new();
    for (key, value) in fields.iter() {
        if INSTALLED_INFO_KEYS.contains(&key.as_str()) && !matches!(value, Json::Null) {
            out.insert_js(key.clone(), value.clone());
        }
    }
    Some(Json::Obj(out))
}

/// The whole library and what rides with it, at one `rev` (`legendary_library_snapshot`).
pub fn snapshot(ctx: &LegendaryCtx) -> LegendarySnapshot {
    let state = ctx.library();
    LegendarySnapshot {
        rev: state.rev,
        all_games: state.all_games.iter().cloned().collect(),
        games: state.library.values().cloned().collect(),
        installed: state
            .installed_games
            .iter()
            .filter_map(|(name, info)| Some((name.clone(), project_installed(info)?)))
            .collect(),
    }
}

/// `loadGamesInAccount`: the app name of every `metadata/*.json` into `allGames`.
///
/// The names are taken in byte order, which is the order Node's `readdirSync` answers (libuv sorts the entries
/// of a directory; a test pins this). Whatever order the directory returns them in, the set is filled the same.
pub fn load_games_in_account(ctx: &LegendaryCtx) {
    let dir = &ctx.paths.metadata_dir;
    if !dir.exists() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let mut state = ctx.library();
    let mut changed = false;
    for name in app_names_of(names) {
        changed |= state.all_games.insert(name);
    }
    state.commit(changed);
}

/// The app names the file names of the metadata folder give, in the order `readdirSync` lists them (byte
/// order): a name that does not end in `.json` is not one, and the name is the file name without that suffix.
/// An empty name (a file called `.json`) and a name that starts with `.` (a hidden file) are no app
/// (`legendary-library-ignores-empty-and-dotted-names`; the TS added both).
pub fn app_names_of(mut file_names: Vec<String>) -> Vec<String> {
    file_names.sort();
    file_names
        .into_iter()
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .filter(|name| !name.is_empty() && !name.starts_with('.'))
        .collect()
}

/// `refreshInstalled`: `installed_games` becomes `installed.json`'s entries followed by the third-party ones. A file that
/// cannot be read reads as an empty list (the TS did, golden-pinned), so the installed set empties.
pub fn refresh_installed(ctx: &LegendaryCtx) {
    apply_installed(ctx, disk::installed::read_installed(ctx));
}

/// [`refresh_installed`] for the watcher (91.1-17, T-91.1-34, `golden/library/deltas.json` `watcher-keeps-installed-on-corrupt`): a
/// `installed.json` that cannot be read as an object (legendary writes it in pieces, so a poll can land on a truncated document)
/// leaves the installed set as it was, logs the fixed line and answers false. The TS watcher would have emptied
/// the set and the next good write refilled it. True when the state was refreshed.
pub fn refresh_installed_keeping_on_failure(ctx: &LegendaryCtx) -> bool {
    match disk::installed::try_read_installed(ctx) {
        Ok(installed) => {
            apply_installed(ctx, installed);
            true
        }
        Err(failure) => {
            ctx.log(
                Level::Error,
                &format!(
                    "Corrupted installed.json file, keeping the installed games already loaded {}",
                    failure.as_str()
                ),
            );
            false
        }
    }
}

/// Replaces the installed map with `installed` and commits the change (nothing moved, no new `rev`).
fn apply_installed(ctx: &LegendaryCtx, installed: IndexMap<String, Json>) {
    let mut state = ctx.library();
    let old = std::mem::replace(&mut state.installed_games, installed);
    // In order: a map that only reordered has changed too, and `IndexMap`'s own equality ignores order.
    let changed = !old.iter().eq(state.installed_games.iter());
    state.commit(changed);
}

/// The boot sequence `init()` runs before it schedules the Mac arch sweep: the account, then the installed set.
pub fn init(ctx: &LegendaryCtx) {
    load_games_in_account(ctx);
    refresh_installed(ctx);
}

/// The whole `init()`: [`init`], then the Mac arch sweep ([`mac_arch_sweep`]). The TS scheduled the sweep 20 s later on
/// an unref'd timer so it stayed off the boot's critical path; here the boot task the shell runs this on is already
/// off it, and the sweep is bounded (at most [`MAC_ARCH_MAX_SWEEP_PROBES`] probes, one at a time, each bounded by
/// the probe seam), so there is no delay of its own: a caller that wants one sleeps first.
pub async fn init_and_sweep(ctx: &LegendaryCtx) -> Vec<(String, MacArchVerdict)> {
    init(ctx);
    mac_arch_sweep(ctx).await
}

/// How [`init_and_sweep_bounded`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitEnd {
    Finished,
    /// The bound passed first.
    TimedOut,
    /// An exit had begun.
    Cancelled,
}

/// [`init_and_sweep`] under a bound and the exit signal (shutdown contract rule 4: boot work is bounded): ends when
/// the init and the sweep end, when `bound` passes (the future is dropped, so a probe's child in flight is killed) or
/// when the context's shutdown token is cancelled. Answers which of the three it was, so a caller
/// does not log a timeout for an exit. A cut sweep loses nothing: a title with no recorded verdict is probed again at the next boot.
/// Both callers (the shell's boot and the `legendary_library_init` op) pass [`LIBRARY_INIT_TIMEOUT`].
pub async fn init_and_sweep_bounded(ctx: &LegendaryCtx, bound: std::time::Duration) -> InitEnd {
    let token = ctx.launch.engine.shutdown.token();
    // `biased`: an exit that has begun must win even when the init is ready on its first poll (a quiet profile has nothing to
    // await), or an unbiased `select!` picks the ready init about half the time and an exit runs the sweep (91.1-17).
    tokio::select! {
        biased;
        _ = token.cancelled() => InitEnd::Cancelled,
        outcome = tokio::time::timeout(bound, init_and_sweep(ctx)) => match outcome {
            Ok(_) => InitEnd::Finished,
            Err(_) => InitEnd::TimedOut,
        },
    }
}

/// The one bound on the whole library init and Mac arch sweep, on both routes: the shell's boot task and the
/// `legendary_library_init` op the sidecar reaches (shutdown contract rule 4: boot work is bounded).
///
/// Why 45 s: the op answers through the sidecar's generic 60 s `rustInvoke` cap (`RUST_INVOKE_TIMEOUT_MS`), so this
/// bound must end first or the two cut-offs race (WR-04 of the 91.1 review, G-91.1-4). It follows `legendary_probe`'s
/// 45 s bound. It covers twenty titles at sixteen 5 s-bounded spawns each, which usually take milliseconds. A cut
/// sweep loses nothing, because an unprobed title is probed again at the next init.
pub const LIBRARY_INIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(45);

/// The bounds on the long reads (91.2 D-51, IN-04 of the 91.1 review): the TS ran `legendary info` and `legendary list`
/// with no timeout, and the sidecar's five channels for them are unbounded (`UNBOUNDED_RUST_CHANNELS`), so a wedged
/// child or a hung request would hold its caller forever. Rust bounds them, in the layer that owns the child.
///
/// `idle` is how long a child may print nothing before it is ended (per run, so each of `get_install_info`'s up-to-four
/// runs has its own window; a child that keeps printing is never cut off). `request` is one store request of
/// `extra_info`, and `overall` is all of them together.
///
/// The lengths are [ASSUMED] (research Pitfall 6): 120 s is more than five times the longest silence measured (21.2 s),
/// and a large account's first `list` was not measured. The gate run counts `:idle-timeout` in its log (91.2-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadBounds {
    pub idle: std::time::Duration,
    pub request: std::time::Duration,
    pub overall: std::time::Duration,
}

impl ReadBounds {
    pub const DEFAULT: ReadBounds = ReadBounds {
        idle: std::time::Duration::from_secs(120),
        request: std::time::Duration::from_secs(30),
        overall: std::time::Duration::from_secs(90),
    };
}

/// The most titles one sweep probes (`MAX_SWEEP_PROBES` of `macArch/recovery.ts`).
pub const MAC_ARCH_MAX_SWEEP_PROBES: usize = 20;

/// The key the Mac arch store holds a title's verdict under (`keyOf('legendary', appName)`).
fn mac_arch_key(app_name: &str) -> String {
    format!("legendary:{app_name}")
}

/// `record(deps, 'legendary', appName, verdict)`: the verdict into the `verdicts` object of the Mac arch store, with
/// the time it was found (always overwritten: a fresh native install may be a newer build). A store that cannot be
/// opened or written is not worded, as everywhere in the crate.
fn record_mac_arch(ctx: &LegendaryCtx, app_name: &str, verdict: MacArchVerdict) {
    let Some(row) = row_for_key("store/mac-arch") else {
        return;
    };
    let Some(name) = row.name.as_deref() else {
        return;
    };
    let path = ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{name}.json"));
    let Ok(store) = ctx.launch.engine.host.open_row(row, path) else {
        return;
    };
    let mut verdicts = match store.get("verdicts") {
        Some(Json::Obj(verdicts)) => verdicts,
        _ => Obj::new(),
    };
    let mut entry = Obj::new();
    entry.insert_js("mac_arch", Json::Str(verdict.as_str().to_string()));
    entry.insert_js(
        "checkedAt",
        Json::Num(Num::U(ctx.launch.engine.clock.now_ms())),
    );
    verdicts.insert_js(mac_arch_key(app_name), Json::Obj(entry));
    let _ = store.apply(
        Op::Set {
            key: "verdicts".to_string(),
            value: Json::Obj(verdicts),
        },
        Origin::Rust,
    );
}

/// `{ ...entry, mac_arch: verdict }` on the in-memory entry: `loadFile` builds the key in its place (between
/// `thirdPartyManagedApp` and `isEAManaged`, an `undefined` value when no verdict is recorded), so a patch keeps that
/// place. The Rust entry has no such key when no verdict was recorded, so it is put where the TS object has it.
fn set_mac_arch_in_place(entry: &mut Json, verdict: MacArchVerdict) {
    let Json::Obj(fields) = entry else {
        return;
    };
    let value = Json::Str(verdict.as_str().to_string());
    if fields.get("mac_arch").is_some() {
        fields.insert_js("mac_arch", value);
        return;
    }
    let mut rebuilt = Obj::new();
    let mut put = false;
    for (key, existing) in fields.iter() {
        if !put && key == "isEAManaged" {
            rebuilt.insert_js("mac_arch", value.clone());
            put = true;
        }
        rebuilt.insert_js(key.clone(), existing.clone());
    }
    if !put {
        rebuilt.insert_js("mac_arch", value);
    }
    *fields = rebuilt;
}

/// The one-way frame that says a native Mac Epic title is 32-bit (91.2-08, D-48 bits32): `[{ appName, verdict }]` with
/// `verdict` always `"32"`. The shell's UI takes it in process and offers the Windows version (98.3-11); it holds the offer
/// until the frontend is ready, so this crate holds nothing. It has no ack, retry or outbox: a lost frame costs an offer,
/// never a state (the verdict is already recorded and applied).
pub const MAC_ARCH_VERDICT_FRAME: &str = "legendaryMacArchVerdict";

/// Sends the [`MAC_ARCH_VERDICT_FRAME`] for `app_name` when `verdict` is 32-bit. A 64-bit verdict sends nothing, and so does a
/// context with no UI (a CLI run). Never called under the library lock.
fn send_mac_arch_verdict_frame(ctx: &LegendaryCtx, app_name: &str, verdict: MacArchVerdict) {
    if verdict != MacArchVerdict::Bits32 {
        return;
    }
    if let Some(ui) = &ctx.launch.engine.ui {
        ui.send_shell_frame(
            MAC_ARCH_VERDICT_FRAME,
            vec![serde_json::json!({ "appName": app_name, "verdict": verdict.as_str() })],
        );
    }
}

/// The verdict text a title carries before a patch: the in-memory entry's `mac_arch`, else the stored list's.
fn carried_mac_arch(ctx: &LegendaryCtx, app_name: &str) -> Option<String> {
    let in_memory = ctx
        .library()
        .library
        .get(app_name)
        .and_then(|entry| opt_member(Some(entry), "mac_arch").and_then(Json::as_str))
        .map(str::to_string);
    if in_memory.is_some() {
        return in_memory;
    }
    stores::get_library(ctx).iter().find_map(|game| {
        let Json::Obj(fields) = game else {
            return None;
        };
        if !matches!(fields.get("app_name"), Some(Json::Str(name)) if name == app_name) {
            return None;
        }
        match fields.get("mac_arch") {
            Some(Json::Str(text)) => Some(text.clone()),
            _ => None,
        }
    })
}

/// `applyLegendaryMacArch(deps, appName, verdict)` (quick 261029-t39): patches the in-memory entry and the persisted
/// `legendary_library` list IN PLACE by app name (never rebuilt from the map: at boot the map may be only partly
/// loaded), then pushes the updated entry to the renderer live (`pushGameToLibrary`). Each of the two patches happens
/// only when the title is there; a title in neither is a no-op with no push.
///
/// A quirk copied as recorded (`library--applymacarch--stored-only-pushes-the-old-entry`): the push is the in-memory
/// entry, else the stored entry the TS read BEFORE it patched it, so for a title that is stored but not loaded the
/// renderer is handed an entry without the verdict.
///
/// The in-memory patch is one library write: it bumps `rev` ([`LibraryState::commit`]).
///
/// A 32-bit verdict for a title that did not already carry `"32"` also sends the one-way [`MAC_ARCH_VERDICT_FRAME`] (the
/// sweep and the `legendary_apply_mac_arch` op both come through here); a 64-bit verdict sends none.
pub fn apply_mac_arch(ctx: &LegendaryCtx, app_name: &str, verdict: MacArchVerdict) {
    apply_mac_arch_offering(ctx, app_name, verdict, false);
}

/// [`apply_mac_arch`], with `offer_again`: send the 32-bit frame even for a title that already carried `"32"`. A fresh install
/// asks for it, because the TS install's check queued the Windows offer on every 32-bit verdict it found (91.2-24).
fn apply_mac_arch_offering(
    ctx: &LegendaryCtx,
    app_name: &str,
    verdict: MacArchVerdict,
    offer_again: bool,
) {
    let was_32 = !offer_again
        && carried_mac_arch(ctx, app_name).as_deref() == Some(MacArchVerdict::Bits32.as_str());
    let memory = {
        let mut state = ctx.library();
        let mut changed = false;
        if let Some(entry) = state.library.get_mut(app_name) {
            let before = entry.clone();
            set_mac_arch_in_place(entry, verdict);
            changed = *entry != before;
        }
        state.commit(changed);
        state.library.get(app_name).cloned()
    };

    let mut stored = stores::get_library(ctx);
    let index = stored.iter().position(|game| {
        matches!(game, Json::Obj(fields)
            if matches!(fields.get("app_name"), Some(Json::Str(name)) if name == app_name))
    });
    let entry = index.map(|i| stored[i].clone());
    if let (Some(i), Some(Json::Obj(fields))) = (index, entry.as_ref()) {
        let mut patched = fields.clone();
        patched.insert_js("mac_arch", Json::Str(verdict.as_str().to_string()));
        stored[i] = Json::Obj(patched);
        if stores::set_library(ctx, stored).is_err() {
            ctx.log(Level::Warning, "Failed to store the game list");
        }
    }

    if let Some(updated) = memory.or(entry) {
        ctx.launch
            .engine
            .emitter
            .emit("pushGameToLibrary", vec![updated.to_value()]);
    }

    // D-48 bits32: the shell queues the Windows reinstall offer. One offer per verdict change, as the TS sweep (which only
    // probed a title with no recorded verdict); it does not depend on the title being in the library, because the TS offer
    // asked the manager for the title's Windows build, not the entry.
    if !was_32 {
        send_mac_arch_verdict_frame(ctx, app_name, verdict);
    }
}

/// The Mac arch sweep `init()` schedules (`scheduleMacArchSweep`): the installed titles of the Mac platform without a
/// recorded verdict, at most [`MAC_ARCH_MAX_SWEEP_PROBES`] of them, probed one at a time through the context's probe
/// seam. A verdict is recorded in the Mac arch store, applied ([`apply_mac_arch`]) and logged
/// (`macArch: <app> native build is <32|64>-bit`); an inconclusive probe changes nothing. A host that is not a Mac, a
/// context with no probe installed and an exit that began all end it at once.
///
/// Answers the verdicts it applied, in order. The TS then queued the "install the Windows version" offer for every
/// `32` (`offerWindowsReinstall`: a dialog, an uninstall and a queued install); that flow is the shell's, and
/// [`apply_mac_arch`] tells it with the [`MAC_ARCH_VERDICT_FRAME`] frame (91.2-08), so the boot needs nothing
/// from this answer. A title with no install path is skipped (the TS threw
/// inside the probe and logged `macArch: check failed`).
pub async fn mac_arch_sweep(ctx: &LegendaryCtx) -> Vec<(String, MacArchVerdict)> {
    let mut applied = Vec::new();
    if ctx.platform != Platform::Mac || !ctx.has_mac_arch_probe() {
        return applied;
    }
    let candidates: Vec<(String, String, Option<String>)> = ctx
        .library()
        .installed_games
        .iter()
        .filter_map(|(app, info)| {
            if !matches!(opt_member(Some(info), "platform"), Some(Json::Str(p)) if p == "Mac") {
                return None;
            }
            let install_path = opt_member(Some(info), "install_path")?
                .as_str()?
                .to_string();
            let executable = opt_member(Some(info), "executable")
                .and_then(Json::as_str)
                .map(str::to_string);
            Some((app.clone(), install_path, executable))
        })
        .filter(|(app, _, _)| recorded_mac_arch(ctx, app).is_none())
        .take(MAC_ARCH_MAX_SWEEP_PROBES)
        .collect();
    let token = ctx.launch.engine.shutdown.token();
    for (app, install_path, executable) in candidates {
        if token.is_cancelled() {
            break;
        }
        let Some(verdict) =
            probe_title(ctx, &app, &install_path, executable.as_deref(), false).await
        else {
            continue;
        };
        applied.push((app, verdict));
    }
    applied
}

/// The one-title body the sweep and a finished install share: probe the title through the context's probe seam (bounded
/// by the seam), record the verdict in the Mac arch store (always overwriting: a fresh native install may be a newer
/// build), apply it ([`apply_mac_arch`], which sends the 32-bit frame) and log it. An inconclusive probe changes nothing and
/// answers `None`. `offer_again` is [`apply_mac_arch_offering`]'s.
async fn probe_title(
    ctx: &LegendaryCtx,
    app: &str,
    install_path: &str,
    executable: Option<&str>,
    offer_again: bool,
) -> Option<MacArchVerdict> {
    let verdict = ctx
        .mac_arch_probe()
        .verdict(app, install_path, executable)
        .await?;
    record_mac_arch(ctx, app, verdict);
    apply_mac_arch_offering(ctx, app, verdict, offer_again);
    ctx.log(
        Level::Info,
        &format!("macArch: {app} native build is {}-bit", verdict.as_str()),
    );
    Some(verdict)
}

/// The post-step of a done Mac install (91.2-24, D-48 batch B; the TS router's `checkMacArch`): the installed list is read
/// again, then the title's native build is probed once, whatever verdict it already has (the sweep skips a title with a
/// verdict, a reinstall may be a newer build). A 32-bit verdict reaches the sidecar's Windows-reinstall offer through
/// [`MAC_ARCH_VERDICT_FRAME`], on every install that finds one, as the TS check did. A host that is not a Mac, a context with no probe,
/// an exit that began and a title with no install path (the TS returned before it probed) probe nothing; an inconclusive
/// probe records nothing. It is awaited in the install op, under the probe seam's own bound, with no task of its own.
pub(crate) async fn check_installed_mac_arch(
    ctx: &LegendaryCtx,
    app_name: &str,
) -> Option<MacArchVerdict> {
    if ctx.platform != Platform::Mac || !ctx.has_mac_arch_probe() {
        return None;
    }
    let (install_path, executable) = {
        let state = ctx.library();
        let info = state.installed_games.get(app_name);
        let install_path = opt_member(info, "install_path")?.as_str()?.to_string();
        let executable = opt_member(info, "executable")
            .and_then(Json::as_str)
            .map(str::to_string);
        (install_path, executable)
    };
    if install_path.is_empty() || ctx.launch.engine.shutdown.token().is_cancelled() {
        return None;
    }
    probe_title(ctx, app_name, &install_path, executable.as_deref(), true).await
}

/// `recordedMacArch(deps, 'legendary', appName)`: the verdict the Mac arch store holds for this title, if any.
/// Any failure to read it is "no verdict", as in the TS.
pub fn recorded_mac_arch(ctx: &LegendaryCtx, app_name: &str) -> Option<Json> {
    let row = row_for_key("store/mac-arch")?;
    let path = ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{}.json", row.name.as_deref()?));
    let store = ctx.launch.engine.host.open_row(row, path).ok()?;
    let verdicts = store.get("verdicts")?;
    let entry = opt_member(Some(&verdicts), &format!("legendary:{app_name}"))?;
    opt_member(Some(entry), "mac_arch").cloned()
}

/// `loadFile` into the state: the entry the metadata makes replaces (or adds) the library's. `Ok(false)` is the
/// TS's `false` (a title it skips, or a file it could not parse and logged), and leaves the library as it was.
///
/// A write sets `changed`; the caller commits it ([`LibraryState::commit`]) once its own loop is done, so a
/// sweep over a whole account is one `rev`, not one per title.
fn load_file_into(
    ctx: &LegendaryCtx,
    state: &mut LibraryState,
    changed: &mut bool,
    app_name: &str,
) -> Result<bool, Thrown> {
    let mac_arch = recorded_mac_arch(ctx, app_name);
    match disk::metadata::load_file(ctx, &state.installed_games, mac_arch.as_ref(), app_name)? {
        Some(entry) => {
            let same = state.library.get(app_name) == Some(&entry);
            state.library.insert(app_name.to_string(), entry);
            if !same {
                *changed = true;
            }
            Ok(true)
        }
        None => Ok(false),
    }
}

/// `getGameInfo(appName, forceReload)`: `Ok(None)` when the title is not in the account (with the warning) or
/// has no loaded entry (a skipped or unreadable file). It loads the file on a miss, or when forced.
///
/// A forced reload (91.1-19, `golden/library/deltas.json` `force-reload-keeps-the-old-entry-and-merges-stale-install-fields`)
/// first reads `installed.json` again, so the install fields of the entry are the file's and not a stale map's, and drops
/// the entry when its file is gone, unreadable or now skipped (Unreal Engine content, a mod, a mobile-only title), where
/// the TS answered the entry from before the reload. An `installed.json` that cannot be read leaves the installed set as it was.
pub fn game_info(
    ctx: &LegendaryCtx,
    app_name: &str,
    force_reload: bool,
) -> Result<Option<Json>, Thrown> {
    if !ctx.library().all_games.contains(app_name) {
        ctx.log(
            Level::Warning,
            &format!("Requested game {app_name} was not found in library"),
        );
        return Ok(None);
    }
    if force_reload {
        refresh_installed_keeping_on_failure(ctx);
    }
    let mut state = ctx.library();
    // We have the game, but info wasn't loaded yet.
    if !state.library.contains_key(app_name) || force_reload {
        let mut changed = false;
        let loaded = load_file_into(ctx, &mut state, &mut changed, app_name);
        if force_reload
            && matches!(loaded, Ok(false))
            && state.library.shift_remove(app_name).is_some()
        {
            changed = true;
        }
        state.commit(changed);
        loaded?;
    }
    Ok(state.library.get(app_name).cloned())
}

/// `installState(appName, state)`. `true` reloads the file (`loadFile`; the answer is ignored, as in the TS).
/// `false` marks the loaded entry not installed, with an empty `install`, and drops the installed record; a title
/// that was never loaded is an exception in the TS (it sets a property of `undefined`) and changes nothing.
pub fn install_state(ctx: &LegendaryCtx, app_name: &str, installed: bool) -> Result<(), Thrown> {
    let mut state = ctx.library();
    let mut changed = false;
    if installed {
        // This assumes that fileName and appName are same. If that changes, this will break.
        let loaded = load_file_into(ctx, &mut state, &mut changed, app_name);
        state.commit(changed);
        loaded?;
        return Ok(());
    }
    let Some(Json::Obj(entry)) = state.library.get_mut(app_name) else {
        return Err(Thrown);
    };
    let before = entry.clone();
    entry.insert_js("is_installed", Json::Bool(false));
    entry.insert_js("install", Json::Obj(Obj::new()));
    changed |= *entry != before;
    changed |= state.installed_games.shift_remove(app_name).is_some();
    state.commit(changed);
    Ok(())
}

/// The refusal text of [`clear_cache`] for a scope that is neither `all` nor `gameinfo`: fixed, never echoing the scope.
pub const CLEAR_CACHE_BAD_SCOPE: &str = "legendary_clear_cache:bad-args";
/// The text of [`clear_cache`] when a store could not be emptied (the cache may remain): fixed, never a path.
pub const CLEAR_CACHE_STORE_UNAVAILABLE: &str = "legendary_clear_cache:store-unavailable";

/// `clearCache(deps, 'legendary')`'s three store clears (91.2-10, research gap 2). `all` empties the install info, the library
/// and the game info (what the TS cleared on a version change and from Settings); `gameinfo` empties the game info only (a
/// language change). Anything else is refused with [`CLEAR_CACHE_BAD_SCOPE`] and nothing is touched. Only these three cache
/// stores are opened: `user.json`, `installed.json` and the game folders are never reached. Every store is tried even when an
/// earlier one fails, and a failure is [`CLEAR_CACHE_STORE_UNAVAILABLE`]. Clearing an empty store is a success. The in-memory
/// library is not touched, as the TS clear did not: the next refresh repopulates the stores either way.
pub fn clear_cache(ctx: &LegendaryCtx, scope: &str) -> Result<(), String> {
    let stores: &[gamelib_info::cache_view::CacheParams] = match scope {
        "all" => &[stores::INSTALL_INFO, stores::LIBRARY, stores::GAME_INFO],
        "gameinfo" => &[stores::GAME_INFO],
        _ => return Err(CLEAR_CACHE_BAD_SCOPE.to_string()),
    };
    let mut held = true;
    for params in stores {
        held &= stores::clear(ctx, *params).is_ok();
    }
    if held {
        Ok(())
    } else {
        ctx.log(
            Level::Error,
            "Legendary cache clear: a cache could not be cleared",
        );
        Err(CLEAR_CACHE_STORE_UNAVAILABLE.to_string())
    }
}

/// `legendary cleanup` (`startLegendaryCleanup`, 91.2-10): the same run the logout starts, with the same abort id and options
/// (`auth::logout::cleanup_options`) and the D-51 idle bound the TS fire-and-forget run did not have. A second run under the
/// shared abort id ends the first (the runner's own rule). A run that could not start answers the runner's fixed text; a
/// legendary exit code is not read, as the TS never read it.
pub async fn cleanup(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<(), String> {
    cleanup_bounded(ctx, host, &ReadBounds::DEFAULT).await
}

/// [`cleanup`] with the idle bound given.
pub async fn cleanup_bounded(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    bounds: &ReadBounds,
) -> Result<(), String> {
    let options = RunOptions {
        idle_timeout: Some(bounds.idle),
        ..crate::auth::logout::cleanup_options()
    };
    run_legendary(
        ctx,
        &LegendaryCommand::plain("cleanup"),
        options,
        host,
        Arc::new(NullSink),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.text().to_string())
}

/// Node's `path.dirname(path)` for an absolute path, with the target platform's rules (the TS ran on the platform it
/// moved on, where `path` is that platform's own), never the host's. Posix splits on `/` only; win32 splits on either
/// separator and keeps the root with its separator (`C:\`, a lone backslash, the UNC root). A trailing separator is
/// ignored. A path that has no parent answers its root, and posix answers `.` for a path with no `/`.
pub fn dirname(windows: bool, path: &str) -> String {
    if windows {
        dirname_win32(path)
    } else {
        dirname_posix(path)
    }
}

fn dirname_posix(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return if path.starts_with('/') { "/" } else { "." }.to_string();
    }
    match trimmed.rfind('/') {
        None => ".".to_string(),
        Some(i) => {
            let head = trimmed[..i].trim_end_matches('/');
            if head.is_empty() {
                "/".to_string()
            } else {
                head.to_string()
            }
        }
    }
}

fn dirname_win32(path: &str) -> String {
    let is_sep = |c: char| c == '/' || c == '\\';
    let bytes = path.as_bytes();
    let sep = |i: usize| bytes.get(i).is_some_and(|b| *b == b'/' || *b == b'\\');
    // The root's length in bytes, and whether it ends in a separator already.
    let root_len = if sep(0) && sep(1) && bytes.get(2).is_some() && !sep(2) {
        // `\\server\share`: the second segment ends the root, else the whole text is the root.
        let after = &path[2..];
        match after.find(is_sep) {
            None => path.len(),
            Some(end_of_server) => {
                let share_start = 2
                    + end_of_server
                    + after[end_of_server..]
                        .find(|c: char| !is_sep(c))
                        .unwrap_or(after.len() - end_of_server);
                match path[share_start..].find(is_sep) {
                    None => path.len(),
                    Some(end_of_share) => share_start + end_of_share + 1,
                }
            }
        }
    } else if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        if sep(2) {
            3
        } else {
            2
        }
    } else if sep(0) {
        1
    } else {
        0
    };
    let root = &path[..root_len.min(path.len())];
    let rest = &path[root.len()..];
    let trimmed = rest.trim_end_matches(is_sep);
    match trimmed.rfind(is_sep) {
        Some(i) => {
            let head = trimmed[..i].trim_end_matches(is_sep);
            if head.is_empty() && !root.is_empty() {
                root.to_string()
            } else {
                format!("{root}{head}")
            }
        }
        None if root.is_empty() => ".".to_string(),
        None => root.to_string(),
    }
}

/// Sets `install_path` of an entry's `install` object (the TS `entry.install.install_path = newPath`), keeping the
/// key's place when it is there.
fn set_install_path(entry: &mut Json, new_path: &str) {
    if let Json::Obj(fields) = entry {
        if let Some(Json::Obj(install)) = fields.get_mut("install") {
            install.insert_js("install_path", Json::Str(new_path.to_string()));
        }
    }
}

/// The other installed records that are DLC at `install_path`: legendary installs a DLC into its base game's folder and
/// records it on its own, so these are part of the title there.
pub(crate) fn dlc_installed_at(
    ctx: &LegendaryCtx,
    app_name: &str,
    install_path: Option<&str>,
) -> Vec<String> {
    let Some(install_path) = install_path.filter(|path| !path.is_empty()) else {
        return Vec::new();
    };
    ctx.library()
        .installed_games
        .iter()
        .filter(|(app, entry)| {
            app.as_str() != app_name
                && matches!(opt_member(Some(entry), "is_dlc"), Some(Json::Bool(true)))
                && opt_member(Some(entry), "install_path").and_then(Json::as_str)
                    == Some(install_path)
        })
        .map(|(app, _)| app.clone())
        .collect()
}

/// `changeGameInstallPath(appName, newPath)`: the in-memory library entry and installed record take the new path (a
/// warning for each that is not there), then `legendary move <app> <dirname(newPath)> --skip-move` tells legendary
/// where the install now is, under the app name's abort id. Nothing is moved: legendary does not touch the files
/// with `--skip-move`, and the files are the caller's to move (91-16). A failed run is logged.
///
/// `new_path` is an absolute path (the op checked it). `Err` is a run that could not start.
pub async fn change_install_path(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    new_path: &str,
) -> Result<(), RunError> {
    change_install_path_checked(ctx, host, app_name, new_path)
        .await
        .map(|_| ())
}

/// [`change_install_path`] that hands back what legendary said when `--skip-move` failed (the failure is logged as
/// always), so a caller that moved the files can put them back (91.2-23, D-48 D). `Ok(None)` is a recorded path.
///
/// The title's installed DLC lies in the same folder under records of its own, which `legendary move` leaves alone. Once
/// the title is recorded each of them is too. One that legendary could not record is logged and keeps its old path here
/// as it does there; the title's move is still good, so that is not a failure of this call.
pub async fn change_install_path_checked(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    new_path: &str,
) -> Result<Option<String>, RunError> {
    let old_path = {
        let state = ctx.library();
        opt_member(state.installed_games.get(app_name), "install_path")
            .and_then(Json::as_str)
            .map(str::to_string)
    };
    let dlc = dlc_installed_at(ctx, app_name, old_path.as_deref());

    record_install_path(ctx, app_name, new_path);
    if let Some(error) = run_skip_move(ctx, host, app_name, app_name, new_path).await? {
        return Ok(Some(error));
    }
    for dlc_name in &dlc {
        match run_skip_move(ctx, host, app_name, dlc_name, new_path).await {
            Ok(None) => record_dlc_path(ctx, dlc_name, new_path),
            // The run logged it.
            Ok(Some(_)) => {}
            Err(e) => ctx.log(
                Level::Error,
                &format!("Failed to set install path for {dlc_name}: {}", e.text()),
            ),
        }
    }
    Ok(None)
}

/// `legendary move <app> <dirname(newPath)> --skip-move`, under `abort_id`. `Ok(Some)` is what legendary said when it
/// failed, which is logged.
async fn run_skip_move(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    abort_id: &str,
    app_name: &str,
    new_path: &str,
) -> Result<Option<String>, RunError> {
    let command = LegendaryCommand::move_game(
        app_name,
        &dirname(ctx.platform == Platform::Windows, new_path),
    )
    .flag("--skip-move");
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(abort_id.to_string()),
            ..RunOptions::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await?;
    if let Some(error) = res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to set install path for {app_name}: {error}"),
        );
        return Ok(Some(error));
    }
    Ok(None)
}

/// The in-memory half of [`change_install_path`]: the library entry and the installed record take `new_path` (a warning
/// for each that is not there). Legendary is not told.
pub fn record_install_path(ctx: &LegendaryCtx, app_name: &str, new_path: &str) {
    let mut state = ctx.library();
    let mut changed = false;
    match state.library.get_mut(app_name) {
        Some(entry) => {
            let before = entry.clone();
            set_install_path(entry, new_path);
            changed |= *entry != before;
        }
        None => ctx.log(
            Level::Warning,
            &format!("library game info not found in changeGameInstallPath for {app_name}"),
        ),
    }
    match state.installed_games.get_mut(app_name) {
        Some(Json::Obj(installed)) => {
            let before = installed.clone();
            installed.insert_js("install_path", Json::Str(new_path.to_string()));
            changed |= *installed != before;
        }
        Some(_) => {}
        None => ctx.log(
            Level::Warning,
            &format!("installed game info not found in changeGameInstallPath for {app_name}"),
        ),
    }
    state.commit(changed);
}

/// GameLib's record of a DLC takes `new_path`, and so does its library entry when it has one (most DLC have none).
fn record_dlc_path(ctx: &LegendaryCtx, dlc_name: &str, new_path: &str) {
    let mut state = ctx.library();
    if let Some(entry) = state.library.get_mut(dlc_name) {
        set_install_path(entry, new_path);
    }
    if let Some(Json::Obj(installed)) = state.installed_games.get_mut(dlc_name) {
        installed.insert_js("install_path", Json::Str(new_path.to_string()));
    }
    state.commit(true);
}

/// `Array.from(library.values())`: the list `refresh` persists and `getListOfGames` answers.
pub fn games_list(ctx: &LegendaryCtx) -> Vec<Json> {
    ctx.library().library.values().cloned().collect()
}

// ---------------------------------------------------------------------------------------------------------
// The cached install info
// ---------------------------------------------------------------------------------------------------------

/// How long a `CacheStore` entry lives (`max_value_lifespan` defaults to six hours), in minutes.
const CACHE_LIFESPAN_MINUTES: f64 = 360.0;

/// Days from 1970-01-01 to a civil date (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `new Date(text).getTime()` for the two shapes a cache timestamp can have: the `Date()` text the TS store
/// writes (`Sun Nov 29 2026 14:03:22 GMT+0100 (Central European Standard Time)`) and an ISO 8601 text. `None`
/// is `NaN` (any other text): an unreadable timestamp is never "expired", exactly as `NaN > lifespan` is false.
/// An ISO text without an offset is read as UTC.
pub fn parse_js_date_ms(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let text = text.trim();
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if let [_, month, day, year, time, zone, ..] = tokens.as_slice() {
        let month = MONTHS.iter().position(|m| m == month)? as i64 + 1;
        let offset_minutes = match zone.strip_prefix("GMT")? {
            "" => 0,
            o if o.len() == 5 && o.is_ascii() && (o.starts_with('+') || o.starts_with('-')) => {
                let sign = if o.starts_with('-') { -1 } else { 1 };
                let hours: i64 = o[1..3].parse().ok()?;
                let minutes: i64 = o[3..5].parse().ok()?;
                sign * (hours * 60 + minutes)
            }
            _ => return None,
        };
        let mut clock = time.split(':');
        let (h, m, s): (i64, i64, i64) = (
            clock.next()?.parse().ok()?,
            clock.next()?.parse().ok()?,
            clock.next()?.parse().ok()?,
        );
        let days = days_from_civil(year.parse().ok()?, month, day.parse().ok()?);
        return Some(((days * 86_400 + h * 3_600 + m * 60 + s) - offset_minutes * 60) * 1_000);
    }
    // ISO: YYYY-MM-DD[THH:mm[:ss[.sss]]][Z|(+|-)HH:mm]
    let (date, rest) = match text.split_once('T') {
        Some((date, rest)) => (date, Some(rest)),
        None => (text, None),
    };
    let mut parts = date.split('-');
    let (year, month, day): (i64, i64, i64) = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    let mut seconds = days_from_civil(year, month, day) * 86_400;
    let mut millis = 0;
    if let Some(rest) = rest {
        let (clock, offset) = match rest.find(['Z', '+', '-']) {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let mut fields = clock.split(':');
        let h: i64 = fields.next()?.parse().ok()?;
        let m: i64 = fields.next()?.parse().ok()?;
        let s_text = fields.next().unwrap_or("0");
        let (s, fraction) = s_text.split_once('.').unwrap_or((s_text, "0"));
        let s: i64 = s.parse().ok()?;
        millis = format!("{fraction:0<3}")[..3].parse::<i64>().ok()?;
        seconds += h * 3_600 + m * 60 + s;
        if let Some(sign @ ('+' | '-')) = offset.chars().next() {
            let (oh, om) = offset[1..].split_once(':')?;
            let minutes = oh.parse::<i64>().ok()? * 60 + om.parse::<i64>().ok()?;
            seconds -= if sign == '-' { -minutes } else { minutes } * 60;
        }
    }
    Some(seconds * 1_000 + millis)
}

/// `legendary_install_info`'s entry for `app_name`, read as `CacheStore.get` reads it: absent when the key or its
/// `__timestamp.<key>` is missing or empty, and absent once the entry is older than six hours (the TS also deletes
/// it, a write this module does not make). The entry is returned whole, whether or not it holds a manifest.
pub fn cached_install_info(ctx: &LegendaryCtx, app_name: &str) -> Option<Json> {
    let row = row_for_key("store_cache/legendary_install_info")?;
    let path = ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{}.json", row.name.as_deref()?));
    let store = ctx.launch.engine.host.open_row(row, path).ok()?;
    let entry = store.get(app_name)?;
    let stamp = store.get(&format!("__timestamp.{app_name}"));
    if !is_truthy(stamp.as_ref()) {
        return None;
    }
    let written_ms = match stamp.as_ref()? {
        Json::Str(text) => parse_js_date_ms(text),
        number @ Json::Num(_) => number.as_f64().map(|n| n as i64),
        _ => None,
    };
    if let Some(written_ms) = written_ms {
        let elapsed_ms = ctx.launch.engine.clock.now_ms() as i64 - written_ms;
        if elapsed_ms as f64 / 1_000.0 / 60.0 > CACHE_LIFESPAN_MINUTES {
            return None;
        }
    }
    Some(entry)
}

/// Why `launch_options` has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOptionsError {
    /// `getInstallInfo` threw (legendary's answer was not usable after the retries, or the run could not start):
    /// the TS thrown message, as `get_install_info` words it.
    InstallInfo(String),
    /// A JavaScript exception the TS let escape.
    Thrown,
}

/// `getLaunchOptions(appName)`: the options of the game (from `getInstallInfo`, which runs `legendary info` when
/// the cache has no usable entry), then one per DLC that is itself launchable (an installed DLC with an
/// executable) or adds command-line parameters (`AdditionalCommandLine` of its metadata). A title that is not
/// installed, or is managed by a third-party launcher, has none.
pub async fn launch_options(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<Vec<Json>, LaunchOptionsError> {
    launch_options_bounded(ctx, host, app_name, &ReadBounds::DEFAULT).await
}

/// [`launch_options`] with the long read's bounds given (a test passes short ones).
pub async fn launch_options_bounded(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    bounds: &ReadBounds,
) -> Result<Vec<Json>, LaunchOptionsError> {
    let info = game_info(ctx, app_name, false).map_err(|_| LaunchOptionsError::Thrown)?;
    let install_platform = info
        .as_ref()
        .and_then(|i| opt_member(opt_member(Some(i), "install"), "platform").cloned());
    let managed = info
        .as_ref()
        .is_some_and(|i| is_truthy(opt_member(Some(i), "thirdPartyManagedApp")));
    if !is_truthy(install_platform.as_ref()) || managed {
        return Ok(Vec::new());
    }
    drop(info);

    // `await this.getInstallInfo(appName, installPlatform)`: the cached branch, else `legendary info`.
    // (`install.platform` is a platform name; any other truthy value is not one `legendary info` can be asked about.)
    let Some(Json::Str(platform_text)) = install_platform else {
        return Err(LaunchOptionsError::Thrown);
    };
    let install_info = get_install_info_bounded(ctx, host, app_name, &platform_text, bounds)
        .await
        .map_err(LaunchOptionsError::InstallInfo)?;

    let thrown = |_: Thrown| LaunchOptionsError::Thrown;
    let game = member(Some(&install_info), "game").map_err(thrown)?;
    let Some(Json::Arr(base_options)) = member(game, "launch_options").map_err(thrown)? else {
        return Err(LaunchOptionsError::Thrown);
    };
    let mut options: Vec<Json> = base_options.clone();
    let Some(Json::Arr(owned_dlc)) = member(game, "owned_dlc").map_err(thrown)? else {
        return Err(LaunchOptionsError::Thrown);
    };

    // Some DLCs are also launch-able.
    for dlc in owned_dlc {
        let dlc_app = member(Some(dlc), "app_name").map_err(thrown)?;
        let dlc_title = member(Some(dlc), "title").map_err(thrown)?;
        // `installedGames.get(dlc.app_name)`: no entry (or one that is falsy) skips the DLC.
        let installed_info = match dlc_app {
            Some(Json::Str(name)) => ctx.library().installed_games.get(name).cloned(),
            _ => None,
        };
        if !is_truthy(installed_info.as_ref()) {
            continue;
        }
        // If the DLC itself is executable it is an option of its own, and its AdditionalCommandLine is not
        // looked at (the one example found, Unreal Editor for Fortnite, suggests so).
        if is_truthy(opt_member(installed_info.as_ref(), "executable")) {
            let mut option = Obj::new();
            option.insert_js("type", Json::Str("dlc".to_string()));
            if let Some(app) = dlc_app {
                option.insert_js("dlcAppName", app.clone());
            }
            if let Some(title) = dlc_title {
                option.insert_js("dlcTitle", title.clone());
            }
            options.push(Json::Obj(option));
            continue;
        }

        // Otherwise, if it specifies additional command-line parameters for the main game, it is a basic option.
        let Some(Json::Str(dlc_name)) = dlc_app else {
            continue;
        };
        let metadata = match disk::metadata::read_game_metadata(&ctx.paths, dlc_name) {
            Ok(metadata) => Some(metadata),
            Err(failure) => {
                ctx.log(
                    Level::Warning,
                    &format!(
                        "Failed to load DLC metadata for {dlc_name} (base game is {app_name}): {}",
                        failure.as_str()
                    ),
                );
                None
            }
        };
        // `metadata?.metadata.customAttributes?.AdditionalCommandLine`
        let Some(document) = non_nullish(metadata.as_ref()) else {
            continue;
        };
        let attributes =
            member(opt_member(Some(document), "metadata"), "customAttributes").map_err(thrown)?;
        let command_line = opt_member(attributes, "AdditionalCommandLine");
        if !is_truthy(command_line) {
            continue;
        }
        let mut option = Obj::new();
        option.insert_js("type", Json::Str("basic".to_string()));
        if let Some(title) = dlc_title {
            option.insert_js("name", title.clone());
        }
        if let Some(parameters) = member(command_line, "value").map_err(thrown)? {
            option.insert_js("parameters", parameters.clone());
        }
        options.push(Json::Obj(option));
    }
    Ok(options)
}

// ---------------------------------------------------------------------------------------------------------
// The reads that run legendary: install info, refresh and the update check
// ---------------------------------------------------------------------------------------------------------

/// The fixed leaf the TS error chain ends in where the JS engine worded it (`SyntaxError: <engine text>` for output
/// that is not JSON, `TypeError: ...` for JSON `null`): Rust names the category only (Prohibition 1, recorded in
/// `golden/library_runner/deltas.json`). Either of the two is [`CERTIFICATE_REJECTED`] instead when the run also said
/// it refused a server's certificate (quick 261231-dm2).
const LEAF_INVALID_JSON: &str = "invalid-json";
const LEAF_UNEXPECTED_SHAPE: &str = "unexpected-shape";
/// A cache write that failed (the TS `CacheStore.set` does not throw, so this is unreachable there).
const LEAF_STORE_UNAVAILABLE: &str = "store-unavailable";

/// `Failed to parse install info for <app> with: <inner>`: every exception inside `getInstallInfo`'s `try` ends up
/// in this one wrapper.
fn install_info_failure(app_name: &str, inner: &str) -> String {
    format!("Failed to parse install info for {app_name} with: {inner}")
}

/// How many times `legendary info` is asked again for an answer with no manifest: the initial run and three retries,
/// four runs in all, as the TS recorded (`retries` undefined counted down 3, 2, 1).
const INFO_RETRIES: u32 = 3;

/// What one pass of `getInstallInfo` came to: an answer (or the error that ends the call), or an answer with no manifest
/// that the caller may ask for again.
enum InfoPass {
    Done(Result<Json, String>),
    NoManifest,
}

/// `getInstallInfo(appName, installPlatform)`: the cached install info when it has a manifest, else the answer of
/// `legendary info <app> --json --platform <platform>` (with `--offline` when Epic is offline), cached when it has a
/// manifest and asked again, up to three more times, when it has none.
///
/// `Err` is `Failed to parse install info for <app> with: ...`, worded once. The TS wrapped the error of the level
/// below at every retry level (`golden/library_runner/deltas.json` `info-runs-four-times-for-a-manifest-less-answer`); here
/// the retries are a loop, so the error that ends the call is the one run's own. A run that could not even start (an
/// argument or binary the TS threw on, outside its `try`) is the run error's fixed text.
pub fn get_install_info<'a>(
    ctx: &'a LegendaryCtx,
    host: &'a RunnerHost,
    app_name: &'a str,
    install_platform: &'a str,
) -> SeamFuture<'a, Result<Json, String>> {
    get_install_info_bounded(ctx, host, app_name, install_platform, &ReadBounds::DEFAULT)
}

/// [`get_install_info`] with the long read's bounds given: every one of its runs has its own idle window (D-51), and a
/// run that is silent for it ends the call with the run's `legendary_info:idle-timeout`.
///
/// Single flight (quick 261220-gss): callers for one (`app_name`, `install_platform`) that overlap share one cache
/// check, one Epic status check, one set of runs and one answer. The first caller leads and runs inline in its own
/// future; no task, thread or timer is started. The bounds are not part of the key, so a caller that joins takes the
/// leader's. If the leader's future is dropped, a waiter goes back to the table and may lead its own run.
pub fn get_install_info_bounded<'a>(
    ctx: &'a LegendaryCtx,
    host: &'a RunnerHost,
    app_name: &'a str,
    install_platform: &'a str,
    bounds: &'a ReadBounds,
) -> SeamFuture<'a, Result<Json, String>> {
    Box::pin(async move {
        let key = (app_name.to_string(), install_platform.to_string());
        loop {
            // The table is locked only inside this block, never across an await.
            let turn = {
                let mut flights = ctx.install_info_flights();
                match flights.by_key.get(&key) {
                    Some(flight) => Turn::Follow(flight.result.clone()),
                    None => {
                        let serial = flights.next_serial;
                        flights.next_serial += 1;
                        let (answer, result) = watch::channel(None);
                        flights
                            .by_key
                            .insert(key.clone(), InstallInfoFlight { serial, result });
                        Turn::Lead(serial, answer)
                    }
                }
            };
            match turn {
                Turn::Follow(mut result) => {
                    ctx.log(
                        Level::Debug,
                        &format!(
                            "Waiting for the 'legendary info' run already in flight for {app_name}"
                        ),
                    );
                    let arrived = result
                        .wait_for(Option::is_some)
                        .await
                        .map(|value| value.clone());
                    // Closed with no value: the leader was dropped, so take another turn.
                    if let Ok(Some(answer)) = arrived {
                        return answer;
                    }
                }
                Turn::Lead(serial, sender) => {
                    // Declared after `sender`, so it drops first: the entry is gone before a waiter sees the
                    // channel close.
                    let entry = FlightEntry {
                        ctx,
                        key: &key,
                        serial,
                    };
                    let answer =
                        install_info_with_retries(ctx, host, app_name, install_platform, bounds)
                            .await;
                    // The entry goes before the answer is sent: a call made from here on is a new flight.
                    drop(entry);
                    sender.send_replace(Some(answer.clone()));
                    return answer;
                }
            }
        }
    })
}

/// What a call of [`get_install_info_bounded`] is in its single flight.
enum Turn {
    /// Waits for the leader's answer.
    Follow(watch::Receiver<Option<Result<Json, String>>>),
    /// Leads the flight with this serial and sends its answer.
    Lead(u64, watch::Sender<Option<Result<Json, String>>>),
}

/// The leader's hold on its table entry: dropped with the answer in hand, or with the leader's future.
struct FlightEntry<'a> {
    ctx: &'a LegendaryCtx,
    key: &'a (String, String),
    serial: u64,
}

impl Drop for FlightEntry<'_> {
    fn drop(&mut self) {
        let mut flights = self.ctx.install_info_flights();
        if flights
            .by_key
            .get(self.key)
            .is_some_and(|flight| flight.serial == self.serial)
        {
            flights.by_key.remove(self.key);
        }
    }
}

/// The retry loop of `getInstallInfo`: passes until one has an answer, or up to three more when one has no manifest.
async fn install_info_with_retries(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    install_platform: &str,
    bounds: &ReadBounds,
) -> Result<Json, String> {
    let mut retries_left = INFO_RETRIES;
    loop {
        match install_info_pass(ctx, host, app_name, install_platform, bounds).await {
            InfoPass::Done(answer) => return answer,
            InfoPass::NoManifest if retries_left > 0 => {
                retries_left -= 1;
                ctx.log_as(
                    Prefix::General,
                    Level::Warning,
                    &format!(
                        "Install info for {app_name} does not include manifest data. Retrying."
                    ),
                );
            }
            InfoPass::NoManifest => {
                return Err(install_info_failure(
                    app_name,
                    &format!(
                        "Error: Install info for {app_name} does not include manifest data after {INFO_RETRIES} retries."
                    ),
                ));
            }
        }
    }
}

/// One pass of `getInstallInfo`: the cache check, then one `legendary info` run.
async fn install_info_pass(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    install_platform: &str,
    bounds: &ReadBounds,
) -> InfoPass {
    // `cache && cache.manifest`
    if let Some(cache) = stores::get_install_info(ctx, app_name) {
        if is_truthy(opt_member(Some(&cache), "manifest")) {
            ctx.log(Level::Debug, "Using cached install info");
            return InfoPass::Done(Ok(cache));
        }
    }

    ctx.log(Level::Info, "Getting more details with 'legendary info'");
    let mut command = LegendaryCommand::info(app_name).flag("--json");
    // The builder keeps an empty text (91.1-13), and an installed title may have no recorded platform.
    if !install_platform.is_empty() {
        command = command.text("--platform", install_platform);
    }
    if ctx.epic().offline().await {
        command = command.flag("--offline");
    }
    let options = RunOptions {
        abort_id: Some(app_name.to_string()),
        idle_timeout: Some(bounds.idle),
        ..RunOptions::default()
    };
    // The result of a failed run holds none of legendary's text: only the stream does.
    let heard = WatchedSink::new(Helper::Legendary, Arc::new(NullSink));
    let res = match run_legendary(ctx, &command, options, host, heard.clone()).await {
        Ok(res) => res,
        Err(e) => return InfoPass::Done(Err(e.text().to_string())),
    };

    if let Some(error) = &res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to get more details: {error}"),
        );
    }
    // An answer that cannot be read: a refused certificate names itself, anything else is `leaf`.
    let unread = |leaf: &str| {
        let leaf = if heard.heard().certificate {
            CERTIFICATE_REJECTED
        } else {
            leaf
        };
        InfoPass::Done(Err(install_info_failure(app_name, leaf)))
    };
    let Ok(info) = gamelib_store::json::parse(res.stdout.as_bytes()) else {
        return unread(LEAF_INVALID_JSON);
    };
    // `info.manifest`: a property read of `null` throws, any other value reads it as `undefined` or a value.
    let manifest = match &info {
        Json::Null => return unread(LEAF_UNEXPECTED_SHAPE),
        other => is_truthy(opt_member(Some(other), "manifest")),
    };
    if !manifest {
        return InfoPass::NoManifest;
    }
    InfoPass::Done(
        match stores::set_install_info(ctx, app_name, info.clone()) {
            Ok(()) => Ok(info),
            Err(_) => Err(install_info_failure(app_name, LEAF_STORE_UNAVAILABLE)),
        },
    )
}

/// `refreshLegendary`: `legendary list --third-party` (abort id `legendary-refresh`). Skipped, with a warning, when Epic is offline.
///
/// The TS ended it with `refreshInstalled()`, and `refresh` called it again after reloading the account, so `installed.json` and the
/// third-party list were read twice and a corrupt one logged twice (91.1-19, `refresh-reads-installed-json-twice`). Only the
/// call in [`refresh`] stays: nothing reads `installed_games` between the two, and the one in `refresh` is after the account reload.
async fn refresh_legendary(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    bounds: &ReadBounds,
) -> Result<(), RunError> {
    ctx.log(Level::Info, "Refreshing Epic Games...");
    if ctx.epic().offline().await {
        ctx.log_as(
            Prefix::Backend,
            Level::Warning,
            "Epic is Offline right now, cannot update game list!",
        );
        return Ok(());
    }
    let command = LegendaryCommand::plain("list").flag("--third-party");
    let options = RunOptions {
        abort_id: Some("legendary-refresh".to_string()),
        idle_timeout: Some(bounds.idle),
        ..RunOptions::default()
    };
    let res = run_legendary(ctx, &command, options, host, Arc::new(NullSink)).await?;
    if let Some(error) = &res.error {
        ctx.log(Level::Error, &format!("Failed to refresh library: {error}"));
    }
    Ok(())
}

/// `loadAll`: `loadFile` for every title of the account, in the order they were read. A file the TS threw on stops
/// the sweep (the entries loaded before it stay): `Err(Thrown)`.
fn load_all(ctx: &LegendaryCtx) -> Result<(), Thrown> {
    if !ctx.paths.metadata_dir.exists() {
        return Ok(());
    }
    let mut state = ctx.library();
    let names: Vec<String> = state.all_games.iter().cloned().collect();
    let mut changed = false;
    let mut result = Ok(());
    for name in names {
        if let Err(thrown) = load_file_into(ctx, &mut state, &mut changed, &name) {
            // The entries loaded before it stay, and are committed.
            result = Err(thrown);
            break;
        }
    }
    state.commit(changed);
    result
}

/// `refresh()`: the game list of the account. Not signed in (no `user.json`) answers without running anything, so
/// legendary's empty-config traceback never reaches the runner's error handler (Pitfall 3). Otherwise: `legendary
/// list --third-party` (unless Epic is offline), the account and installed set reloaded from disk, every title's
/// file loaded, and the list written to the `legendary_library` store.
///
/// `Err` is a run that could not start; the TS `refresh` rejected with it.
pub async fn refresh(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<(), RunError> {
    refresh_bounded(ctx, host, &ReadBounds::DEFAULT).await
}

/// [`refresh`] with the long read's bounds given: a `legendary list` silent for the idle bound ends the call with
/// `legendary_list:idle-timeout` before anything is reloaded or stored.
pub async fn refresh_bounded(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    bounds: &ReadBounds,
) -> Result<(), RunError> {
    ctx.log(Level::Info, "Refreshing library...");
    if !disk::user::is_logged_in(&ctx.paths) {
        return Ok(());
    }

    refresh_legendary(ctx, host, bounds).await?;
    load_games_in_account(ctx);
    refresh_installed(ctx);

    if load_all(ctx).is_err() {
        // The TS logged the error object (`TypeError: Cannot destructure ...`); the fixed category stands for it.
        ctx.log(Level::Error, LEAF_UNEXPECTED_SHAPE);
    }
    let games = games_list(ctx);
    let count = games.len();
    if stores::set_library(ctx, games).is_err() {
        ctx.log(Level::Warning, "Failed to store the game list");
    }
    ctx.log(
        Level::Info,
        &format!("Game list updated, got {count} games & DLCs"),
    );
    Ok(())
}

/// Why `list_updateable` has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckError {
    /// The run could not start.
    Run(RunError),
    /// A JavaScript exception the TS let escape (an unexpected shape in `installed.json` or `assets.json`).
    Thrown,
}

/// `listUpdateableGames()`: the games with a newer build, each with the version on offer. Empty when not signed in, when the app is offline,
/// when Epic is offline, when the run is aborted or fails (the failure is logged); otherwise `assets.json`, which
/// `legendary list` has just refreshed, against `installed.json` ([`disk::assets::check`]).
pub async fn list_updateable(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
) -> Result<Vec<disk::assets::Updateable>, UpdateCheckError> {
    list_updateable_bounded(ctx, host, &ReadBounds::DEFAULT).await
}

/// [`list_updateable`] with the long read's bounds given (a silent `legendary list` is the run's idle timeout).
pub async fn list_updateable_bounded(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    bounds: &ReadBounds,
) -> Result<Vec<disk::assets::Updateable>, UpdateCheckError> {
    if !disk::user::is_logged_in(&ctx.paths) || !ctx.launch.engine.is_online() {
        return Ok(Vec::new());
    }
    if ctx.epic().offline().await {
        ctx.log_as(
            Prefix::Backend,
            Level::Warning,
            "Epic servers are offline, cannot check for game updates",
        );
        return Ok(Vec::new());
    }

    let command = LegendaryCommand::plain("list").flag("--third-party");
    let options = RunOptions {
        abort_id: Some("legendary-check-updates".to_string()),
        log_message_prefix: Some("Checking for game updates".to_string()),
        idle_timeout: Some(bounds.idle),
        ..RunOptions::default()
    };
    let res = run_legendary(ctx, &command, options, host, Arc::new(NullSink))
        .await
        .map_err(UpdateCheckError::Run)?;
    if res.abort == Some(true) {
        return Ok(Vec::new());
    }
    if let Some(error) = &res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to check for game updates: {error}"),
        );
        return Ok(Vec::new());
    }
    disk::assets::check(ctx).map_err(|_| UpdateCheckError::Thrown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names_come_in_byte_order_whatever_order_the_directory_listed() {
        let listed = |names: &[&str]| app_names_of(names.iter().map(|n| n.to_string()).collect());
        let want = vec!["Alpha", "Zed", "beta", "dotted.app.name"];
        for order in [
            vec![
                "Zed.json",
                "beta.json",
                ".json",
                "notes.txt",
                "Alpha.json",
                "dotted.app.name.json",
            ],
            vec![
                "dotted.app.name.json",
                "Alpha.json",
                "notes.txt",
                ".json",
                "beta.json",
                "Zed.json",
            ],
        ] {
            assert_eq!(listed(&order), want, "{order:?}");
        }
    }

    #[test]
    fn an_empty_or_dotted_name_is_no_app_name() {
        // `legendary-library-ignores-empty-and-dotted-names`: `.json` (the empty name) and `.hidden.json` add nothing.
        let listed = |names: &[&str]| app_names_of(names.iter().map(|n| n.to_string()).collect());
        assert_eq!(
            listed(&[".json", ".hidden.json", "A.json", "B.json", "..json"]),
            ["A", "B"]
        );
        // Listing the same folder twice is the same list.
        let names = [".json", "B.json", "A.json", ".hidden.json"];
        assert_eq!(listed(&names), listed(&names));
    }

    #[test]
    fn a_js_date_text_reads_as_the_instant_it_names() {
        // 2026-11-29T13:03:22Z, recorded from node (`Date.UTC(2026, 10, 29, 13, 3, 22)`).
        let utc = 1_795_957_402_000;
        for text in [
            "Sun Nov 29 2026 14:03:22 GMT+0100 (Central European Standard Time)",
            "Sun Nov 29 2026 13:03:22 GMT+0000 (Coordinated Universal Time)",
            "Sun Nov 29 2026 08:03:22 GMT-0500 (Eastern Standard Time)",
            "2026-11-29T13:03:22Z",
            "2026-11-29T13:03:22.000+00:00",
            "2026-11-29T14:03:22+01:00",
        ] {
            assert_eq!(parse_js_date_ms(text), Some(utc), "{text}");
        }
        assert_eq!(parse_js_date_ms("1970-01-01"), Some(0));
        assert_eq!(parse_js_date_ms("not a date"), None);
        assert_eq!(parse_js_date_ms(""), None);
    }

    #[test]
    fn dirname_is_everything_before_the_last_component() {
        assert_eq!(dirname(false, "/Games/Moved/Oracle Normal"), "/Games/Moved");
        assert_eq!(
            dirname(false, "/Games/Moved/Oracle Normal/"),
            "/Games/Moved"
        );
        assert_eq!(dirname(false, "/Games"), "/");
        assert_eq!(dirname(false, "/"), "/");
        assert_eq!(dirname(false, "Games"), ".");
    }

    #[test]
    fn dirname_follows_node_win32_dirname() {
        for (path, want) in [
            ("\\var\\x\\Moved\\app", "\\var\\x\\Moved"),
            ("C:\\Games\\app", "C:\\Games"),
            ("C:\\Games\\app\\", "C:\\Games"),
            ("C:\\Games", "C:\\"),
            ("\\\\server\\share\\Games\\app", "\\\\server\\share\\Games"),
        ] {
            assert_eq!(dirname(true, path), want, "{path}");
        }
    }
}
