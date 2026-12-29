//! Launch without Steam for a game Steam installed on Windows or Linux (quick 261229-vij): the launch entry,
//! the exe under the install folder, the probes over that folder, the verdict and the launch.
//!
//! On Windows the game's own exe is started, judged by the same rules as a bridge install (D-05): a known fix
//! that says CEG, then the exe's SteamStub section and CEG markers, its Steam API imports and the
//! `steam_api(64).dll` files the folder ships. The cache, the statuses, the follow, the notices and the
//! scripts are [`crate::direct`]'s.
//!
//! An exe that must run as administrator is not started here: GameLib never asks for elevation, so the launch
//! goes to Steam, which does.
//!
//! Nothing here writes: no steam_api file is written, replaced or emulated, no app id file is written and no
//! app id is set (D-04, the DRM boundary).

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_launch::game::end::GameEnd;
use gamelib_steambridge::launch_exe::{
    applies_to_branch, executable_segments, launch_entries, type_rank, DEFAULT_LAUNCH_BRANCH,
};
use gamelib_steambridge::ports::PeScans;
use serde_json::Value;

use crate::direct::{
    acf_buildid, cached_binary_is_gone, guarded, is_inside, judge_exe, known_fix_says_ceg,
    launch_entry_of, log_and_store, os_tags, path_text, read_cached, read_launch_appinfo,
    split_launch_arguments, start_direct, truthy, BridgeProbes, DirectHost, DirectLaunchInput,
    DirectLaunchKind, DirectLaunchVerdict, DirectRun, KnownFixDrm, LaunchEntry, LaunchPlan, PeDrm,
    PeImports, Reason, Verdict, Warning,
};
use crate::ports::{Files, LaunchCtx};
use crate::prod::{pe_drm_in, pe_imports_of, steam_api_dlls_in};

/// The `Err` of a launch this module refused before asking for a start.
const REFUSED: &str = "steamlaunch:direct-refused";

// ---------------------------------------------------------------------------------------------
// The launch entry and the files it names
// ---------------------------------------------------------------------------------------------

/// The launch entry of `appinfo` for `os` on a host that runs the game from its install folder: of the
/// entries for the public branch, the `default` type first, then an untyped one, a 64-bit one before a 32-bit
/// one of the same type; the first tagged for `os`, else the first untagged one that fits it.
fn installed_entry(appinfo: &Value, os: &str) -> Option<LaunchEntry> {
    let executable = |e: &Value| {
        e.get("executable")
            .and_then(Value::as_str)
            .filter(|exe| !exe.is_empty())
            .map(str::to_string)
    };
    let mut entries: Vec<&Value> = launch_entries(appinfo.pointer("/config/launch")?)
        .into_iter()
        .filter(|e| executable(e).is_some() && applies_to_branch(e, DEFAULT_LAUNCH_BRANCH))
        .collect();
    entries.sort_by_key(|e| {
        let x86 = e.pointer("/config/osarch").and_then(Value::as_str) == Some("32");
        (type_rank(e), x86)
    });
    let chosen = entries
        .iter()
        .find(|e| os_tags(e).iter().any(|tag| tag == os))
        .or_else(|| {
            entries
                .iter()
                .find(|e| os_tags(e).is_empty() && os == "windows")
        })?;
    Some(launch_entry_of(chosen, &executable(chosen)?))
}

/// What a PICS path must be under the install folder.
#[derive(Clone, Copy)]
enum Want {
    File,
    Folder,
}

/// `spelled` under `root`, segment by segment (either separator): `None` when it is empty, holds a `..`, a
/// drive or a colon, or a segment is not there as what it has to be (T-261229vij-01).
fn find_under(files: &dyn Files, root: &Path, spelled: &str, want: Want) -> Option<PathBuf> {
    let segments = executable_segments(spelled)?;
    let mut at = root.to_path_buf();
    for (i, segment) in segments.iter().enumerate() {
        at.push(segment);
        let stat = files.stat(&at)?;
        let fits = match want {
            Want::File if i + 1 == segments.len() => stat.is_file,
            _ => stat.is_dir,
        };
        if !fits {
            return None;
        }
    }
    Some(at)
}

/// The folder a game runs in: the entry's `workingdir` when it is a folder inside the install, else the
/// install folder, which is what Steam does.
fn working_folder(files: &dyn Files, root: &Path, workingdir: Option<&str>) -> PathBuf {
    workingdir
        .and_then(|dir| find_under(files, root, dir, Want::Folder))
        .unwrap_or_else(|| root.to_path_buf())
}

// ---------------------------------------------------------------------------------------------
// The probes
// ---------------------------------------------------------------------------------------------

/// [`BridgeProbes`] over an install folder: the known-fix port, the launch entry already read, the exe under
/// the folder and the PE scans.
struct InstalledProbes {
    app_id: String,
    install: PathBuf,
    known_fix: Arc<dyn KnownFixDrm>,
    files: Arc<dyn Files>,
    scans: Arc<dyn PeScans>,
    entry: Option<LaunchEntry>,
}

impl BridgeProbes for InstalledProbes {
    fn known_fix_ceg(&self) -> bool {
        known_fix_says_ceg(self.known_fix.as_ref(), &self.app_id)
    }

    fn read_launch_entry(&self, _os: &str) -> Option<LaunchEntry> {
        self.entry.clone()
    }

    fn resolve_bridge_exe(&self) -> Option<PathBuf> {
        let entry = self.entry.as_ref()?;
        find_under(
            self.files.as_ref(),
            &self.install,
            &entry.executable,
            Want::File,
        )
    }

    fn pe_drm(&self, exe: &Path) -> Option<PeDrm> {
        pe_drm_in(self.scans.as_ref(), &self.install, exe)
    }

    fn pe_imports(&self, exe: &Path) -> PeImports {
        pe_imports_of(self.scans.as_ref(), &self.app_id, exe)
    }

    fn pe_steam_api_dlls(&self, exe: &Path) -> usize {
        steam_api_dlls_in(&self.install, &self.install, exe)
    }
}

// ---------------------------------------------------------------------------------------------
// The verdict
// ---------------------------------------------------------------------------------------------

/// The install folder the library names, `None` unless the game is installed with a path.
fn installed_folder(ctx: &LaunchCtx, app_id: &str) -> Option<String> {
    let entry = ctx.owner.entry(app_id)?;
    if !truthy(entry.get("is_installed")) {
        return None;
    }
    entry
        .pointer("/install/install_path")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

/// The cached verdict of this kind, unless the binary it names is gone.
fn cached(
    ctx: &LaunchCtx,
    app_id: &str,
    buildid: &str,
    install_path: &str,
    kind: DirectLaunchKind,
) -> Option<Verdict> {
    let cached = read_cached(ctx, app_id, buildid, install_path, kind)?;
    if cached_binary_is_gone(ctx, &cached) {
        log::info!(
            "cached direct-launch verdict for appId {app_id} names a binary that is gone; recomputing"
        );
        return None;
    }
    Some(cached)
}

/// The verdict of a Windows build installed at `install_path`, computed now.
fn compute_windows_build(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    install_path: &str,
    kind: DirectLaunchKind,
    running: &Cell<&'static str>,
) -> Verdict {
    let mut probes = InstalledProbes {
        app_id: app_id.to_string(),
        install: PathBuf::from(install_path),
        known_fix: Arc::clone(&host.known_fix),
        files: Arc::clone(&ctx.files),
        scans: Arc::clone(&host.pe_scans),
        entry: None,
    };
    running.set("known_fix_ceg");
    if probes.known_fix_ceg() {
        return Verdict::No(Reason::SteamDrm);
    }
    running.set("read_launch_entry");
    probes.entry = read_launch_appinfo(host.pics.as_ref(), ctx.network.offline(), app_id)
        .and_then(|appinfo| installed_entry(&appinfo, "windows"));
    let entry = probes.read_launch_entry("windows");
    running.set("resolve_bridge_exe");
    let exe = probes.resolve_bridge_exe();
    let launch = LaunchPlan {
        binary_path: exe.as_deref().map(path_text),
        args: split_launch_arguments(entry.as_ref().map_or("", |e| e.arguments.as_str())),
        working_dir: exe.is_some().then(|| {
            path_text(&working_folder(
                probes.files.as_ref(),
                &probes.install,
                entry.as_ref().and_then(|e| e.workingdir.as_deref()),
            ))
        }),
    };
    let warning = match &exe {
        None => Warning::Unknown,
        Some(exe) => match judge_exe(&probes, exe, running) {
            None => return Verdict::No(Reason::SteamDrm),
            Some(warning) => warning,
        },
    };
    Verdict::Applies {
        kind,
        warning,
        launch,
    }
}

/// The verdict of a game installed on this Windows host, and the input it was computed from.
pub(crate) fn verdict(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
) -> (DirectLaunchInput, DirectLaunchVerdict) {
    let mut input = DirectLaunchInput {
        app_id: app_id.to_string(),
        host: ctx.platform.to_string(),
        kind: None,
        install_path: None,
        buildid: String::new(),
    };
    let Some(install_path) = installed_folder(ctx, app_id) else {
        let no = Verdict::No(Reason::RouteUnsupported);
        return (input, DirectLaunchVerdict::Answered(no));
    };
    let kind = DirectLaunchKind::Windows;
    input.buildid = acf_buildid(ctx, host, app_id, "native");
    input.kind = Some(kind);
    input.install_path = Some(install_path.clone());
    let verdict = cached(ctx, app_id, &input.buildid, &install_path, kind).unwrap_or_else(|| {
        let verdict = guarded(app_id, kind, |running| {
            compute_windows_build(ctx, host, app_id, &install_path, kind, running)
        });
        log_and_store(
            ctx,
            app_id,
            kind,
            &install_path,
            &input.buildid,
            &verdict,
            i64::try_from(ctx.clock.now_ms()).unwrap_or(i64::MAX),
        );
        verdict
    });
    (input, DirectLaunchVerdict::Answered(verdict))
}

// ---------------------------------------------------------------------------------------------
// The launch
// ---------------------------------------------------------------------------------------------

/// Starts the plan's binary when it is still a file inside the install folder, in the plan's folder when that
/// is the install folder or one inside it, else in the install folder. The start itself, and everything after
/// it, is [`start_direct`]'s.
pub(crate) fn launch(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    app_id: &str,
    kind: DirectLaunchKind,
    install_path: &str,
    plan: &LaunchPlan,
) -> Result<(), String> {
    let root = Path::new(install_path);
    let Some(binary) = plan.binary_path.as_deref().filter(|b| is_inside(root, b)) else {
        log::warn!(
            "direct launch refused for appId {app_id}: binary is outside the install folder"
        );
        return Err(REFUSED.to_string());
    };
    if !ctx.files.stat(Path::new(binary)).is_some_and(|s| s.is_file) {
        log::warn!("direct launch refused for appId {app_id}: binary is missing");
        return Err(REFUSED.to_string());
    }
    let cwd = plan
        .working_dir
        .as_deref()
        .filter(|dir| Path::new(dir) == root || is_inside(root, dir))
        .map(PathBuf::from)
        .filter(|dir| ctx.files.stat(dir).is_some_and(|s| s.is_dir))
        .unwrap_or_else(|| root.to_path_buf());
    let mut argv = vec![binary.to_string()];
    argv.extend(plan.args.iter().cloned());
    let run = DirectRun {
        app_id: app_id.to_string(),
        argv,
        cwd,
        env: Some(Vec::new()),
        end: GameEnd::Exit,
    };
    start_direct(ctx, host, kind, install_path, binary, run)
}
