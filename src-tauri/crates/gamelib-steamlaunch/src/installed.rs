//! Launch without Steam for a game Steam installed on Windows or Linux (quick 261229-vij): the launch entry,
//! the exe under the install folder, the probes over that folder, the verdict and the launch.
//!
//! **A Windows game on Linux** (D-01, D-02) is judged by the same rules as on Windows and started only where
//! [`crate::proton`] finds the prefix Steam made and the Proton that made it. That is asked on every question
//! and at the launch, because the cached record says nothing about it.
//!
//! **Linux** (D-07). The install type is what is on disk, never appinfo alone (Steam Play can be forced on a
//! game that has a Linux build): the Linux entry's file exists, a native game; else the Windows entry's exe
//! exists, a Windows game; else there is no binary and Play uses Steam. A game whose appmanifest says the
//! Windows build was forced is a Windows game even where both builds' files are on disk. A native game is judged by a known fix
//! that says CEG, a shipped `libsteam_api.so` and the libraries its binary needs ([`crate::elf`]). It runs with
//! the system's own libraries, not in Steam's runtime: one that misses a library ends at once and gets the
//! offer to play with Steam. A Windows game's paths are matched without case where the exact name is not
//! there, as Windows would read them.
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
use gamelib_steamfiles::acf::ACF_MAX_BYTES;
use gamelib_steamfiles::kv_text::{self, Limits};
use serde_json::Value;

use crate::direct::{
    acf_buildid, cached_binary_is_gone, guarded, is_inside, judge_exe, known_fix_says_ceg,
    launch_entry_of, log_and_store, os_tags, path_text, read_cached, read_launch_appinfo,
    split_launch_arguments, start_direct, truthy, BridgeProbes, DirectHost, DirectLaunchInput,
    DirectLaunchKind, DirectLaunchVerdict, DirectRun, KnownFixDrm, LaunchEntry, LaunchPlan, PeDrm,
    PeImports, Reason, Verdict, Warning,
};
use crate::elf;
use crate::macho::{self, Links};
use crate::ports::{Files, LaunchCtx};
use crate::prod::{pe_drm_in, pe_imports_of, steam_api_dlls_in};
use crate::proton::{self, ProtonRun};
use crate::stop;

/// The `Err` of a launch this module refused before asking for a start.
const REFUSED: &str = "steamlaunch:direct-refused";

// ---------------------------------------------------------------------------------------------
// The launch entry and the files it names
// ---------------------------------------------------------------------------------------------

/// The launch entry of `appinfo` for `os` on a host that runs the game from its install folder: of the
/// entries for the public branch that are tagged for `os`, or untagged and fit it, the first by type
/// (`default`, then untyped, then any other), then a tagged one before an untagged one, then 64-bit before
/// 32-bit. The type comes before the tag so that a tagged side tool never beats the game's untagged entry.
fn installed_entry(appinfo: &Value, os: &str) -> Option<LaunchEntry> {
    let executable = |e: &Value| {
        e.get("executable")
            .and_then(Value::as_str)
            .filter(|exe| !exe.is_empty())
            .map(str::to_string)
    };
    let tagged = |e: &Value| os_tags(e).iter().any(|tag| tag == os);
    let fits = |e: &Value| {
        tagged(e)
            || (os_tags(e).is_empty() && executable(e).is_some_and(|exe| fits_untagged(os, &exe)))
    };
    let chosen = launch_entries(appinfo.pointer("/config/launch")?)
        .into_iter()
        .filter(|e| executable(e).is_some() && applies_to_branch(e, DEFAULT_LAUNCH_BRANCH))
        .filter(|e| fits(e))
        // The first of equal keys wins, so PICS order decides last.
        .min_by_key(|e| {
            let x86 = e.pointer("/config/osarch").and_then(Value::as_str) == Some("32");
            (type_rank(e), !tagged(e), x86)
        })?;
    Some(launch_entry_of(chosen, &executable(chosen)?))
}

/// Whether an untagged entry can be `os`'s: any for `windows`; for Linux, one whose name does not end in a
/// Windows type or a Mac bundle's.
fn fits_untagged(os: &str, executable: &str) -> bool {
    const NOT_LINUX: [&str; 6] = [".exe", ".bat", ".cmd", ".com", ".msi", ".app"];
    let lower = executable.to_lowercase();
    os == "windows" || !NOT_LINUX.iter().any(|end| lower.ends_with(end))
}

/// What a PICS path must be under the install folder.
#[derive(Clone, Copy)]
enum Want {
    File,
    Folder,
}

/// `spelled` under `root`, segment by segment (either separator): `None` when it is empty, holds a `..`, a
/// drive or a colon, or a segment is not there as what it has to be (T-261229vij-01). With `fold_case` a
/// segment not there by its exact name is looked for without case in one bounded listing.
fn find_under(
    files: &dyn Files,
    root: &Path,
    spelled: &str,
    want: Want,
    fold_case: bool,
) -> Option<PathBuf> {
    let segments = executable_segments(spelled)?;
    let mut at = root.to_path_buf();
    for (i, segment) in segments.iter().enumerate() {
        let mut next = at.join(segment);
        if fold_case && files.stat(&next).is_none() {
            let wanted = segment.to_lowercase();
            let name = files
                .list_dir(&at, macho::MAX_LOCATE_ENTRIES)
                .ok()?
                .into_iter()
                .find(|name| name.to_lowercase() == wanted)?;
            next = at.join(name);
        }
        at = next;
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
/// install folder, which is what Steam does. A blank one is no folder: Windows trims trailing spaces, so it
/// would find the install folder under a name that is all spaces.
fn working_folder(
    files: &dyn Files,
    root: &Path,
    workingdir: Option<&str>,
    fold_case: bool,
) -> PathBuf {
    workingdir
        .filter(|dir| !dir.trim().is_empty())
        .and_then(|dir| find_under(files, root, dir, Want::Folder, fold_case))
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
    /// A Windows game on a disk that tells `Game.exe` from `game.exe`.
    fold_case: bool,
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
            self.fold_case,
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

/// Whether the game's appmanifest says Steam installed or runs its Windows build by force
/// (`UserConfig.platform_override_source`). `false` when the manifest is absent, does not read or parse, or
/// says anything else.
fn forced_windows(files: &dyn Files, app_id: &str, install_path: &str) -> bool {
    let Some(steamapps) = proton::steamapps_of(Path::new(install_path)) else {
        return false;
    };
    let manifest = steamapps.join(format!("appmanifest_{app_id}.acf"));
    let Ok(bytes) = files.read(&manifest, ACF_MAX_BYTES as u64) else {
        return false;
    };
    let limits = Limits {
        max_bytes: ACF_MAX_BYTES,
        max_depth: 64,
    };
    kv_text::parse(&bytes, &limits)
        .ok()
        .and_then(|pairs| {
            kv_text::merged(&pairs)
                .map("AppState")?
                .map("UserConfig")?
                .str("platform_override_source")
        })
        .is_some_and(|source| source.eq_ignore_ascii_case("windows"))
}

/// The verdict of a native Linux build, `None` when the Linux entry names no file that is there.
fn native_build(
    ctx: &LaunchCtx,
    install: &Path,
    entry: Option<&LaunchEntry>,
    running: &Cell<&'static str>,
) -> Option<Verdict> {
    let entry = entry?;
    let files = ctx.files.as_ref();
    let binary = find_under(files, install, &entry.executable, Want::File, false)?;
    running.set("linux_steam_api");
    let warning = if !macho::find_linux_steam_api_files(files, install).is_empty() {
        Warning::SteamApi
    } else {
        match elf::links_steam_api(files, &binary) {
            Links::Links => Warning::SteamApi,
            Links::Unreadable => Warning::Unknown,
            Links::Clean => Warning::None,
        }
    };
    let working_dir = working_folder(files, install, entry.workingdir.as_deref(), false);
    Some(Verdict::Applies {
        kind: DirectLaunchKind::LinuxNative,
        warning,
        launch: LaunchPlan {
            binary_path: Some(path_text(&binary)),
            args: split_launch_arguments(&entry.arguments),
            working_dir: Some(path_text(&working_dir)),
        },
    })
}

/// The verdict of a Windows build, from the probes over its Windows launch entry: no exe applies with the
/// `unknown` warning and no binary, under `kind`.
fn windows_build(
    probes: &InstalledProbes,
    kind: DirectLaunchKind,
    running: &Cell<&'static str>,
) -> Verdict {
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
                probes.fold_case,
            ))
        }),
    };
    let warning = match &exe {
        None => Warning::Unknown,
        Some(exe) => match judge_exe(probes, exe, running) {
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

/// The verdict of the game installed at `install_path`, computed now: the known fix first, then one PICS
/// read, then the build that is on disk, the native one only when the Windows build was not forced.
fn compute(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    install_path: &str,
    forced: bool,
    running: &Cell<&'static str>,
) -> Verdict {
    let linux = ctx.platform == "linux";
    let mut probes = InstalledProbes {
        app_id: app_id.to_string(),
        install: PathBuf::from(install_path),
        known_fix: Arc::clone(&host.known_fix),
        files: Arc::clone(&ctx.files),
        scans: Arc::clone(&host.pe_scans),
        entry: None,
        fold_case: linux,
    };
    running.set("known_fix_ceg");
    if probes.known_fix_ceg() {
        return Verdict::No(Reason::SteamDrm);
    }
    running.set("read_launch_entry");
    let appinfo = read_launch_appinfo(host.pics.as_ref(), ctx.network.offline(), app_id);
    let entry = |os| appinfo.as_ref().and_then(|a| installed_entry(a, os));
    probes.entry = entry("windows");
    if !linux {
        return windows_build(&probes, DirectLaunchKind::Windows, running);
    }
    let native = entry("linux").filter(|_| !forced);
    if let Some(verdict) = native_build(ctx, &probes.install, native.as_ref(), running) {
        return verdict;
    }
    if probes.resolve_bridge_exe().is_some() {
        return windows_build(&probes, DirectLaunchKind::Proton, running);
    }
    Verdict::Applies {
        kind: DirectLaunchKind::LinuxNative,
        warning: Warning::Unknown,
        launch: LaunchPlan {
            binary_path: None,
            args: split_launch_arguments(native.as_ref().map_or("", |e| e.arguments.as_str())),
            working_dir: None,
        },
    }
}

/// How Steam's prefix and Proton would run the Windows game at `install_path`, `None` when they cannot
/// (D-02).
pub(crate) fn proton_run(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    install_path: &str,
) -> Option<ProtonRun> {
    let runtime = |appid: &str| stop::resolve_install_folder(ctx, host.libraries.as_ref(), appid);
    proton::plan(ctx.files.as_ref(), &runtime, install_path, app_id)
}

/// The verdict of a game installed on this Windows or Linux host, and the input it was computed from.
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
    // The kinds a record may be of, the one a computation starts from first.
    let kinds: &[DirectLaunchKind] = if ctx.platform == "linux" {
        &[DirectLaunchKind::LinuxNative, DirectLaunchKind::Proton]
    } else {
        &[DirectLaunchKind::Windows]
    };
    let forced =
        ctx.platform == "linux" && forced_windows(ctx.files.as_ref(), app_id, &install_path);
    input.buildid = acf_buildid(ctx, host, app_id, "native");
    // Steam keeps the buildid when a game is switched between its builds, so a forced one is marked in it: a
    // record made in either state is not answered in the other.
    if forced && !input.buildid.is_empty() {
        input.buildid.push_str(" windows");
    }
    input.install_path = Some(install_path.clone());
    let held = kinds.iter().find_map(|&kind| {
        cached(ctx, app_id, &input.buildid, &install_path, kind).map(|verdict| (kind, verdict))
    });
    let (kind, verdict) = held.unwrap_or_else(|| {
        let first = kinds[0];
        let verdict = guarded(app_id, first, |running| {
            compute(ctx, host, app_id, &install_path, forced, running)
        });
        let kind = match &verdict {
            Verdict::Applies { kind, .. } => *kind,
            Verdict::No(_) => first,
        };
        log_and_store(
            ctx,
            app_id,
            kind,
            &install_path,
            &input.buildid,
            &verdict,
            i64::try_from(ctx.clock.now_ms()).unwrap_or(i64::MAX),
        );
        (kind, verdict)
    });
    input.kind = Some(kind);
    // The stored record is the game's answer. Whether there is a prefix to run it in is asked each time, so
    // the offer appears after the game's first run through Steam.
    let verdict = match verdict {
        Verdict::Applies {
            kind: DirectLaunchKind::Proton,
            ..
        } if proton_run(ctx, host, app_id, &install_path).is_none() => {
            Verdict::No(Reason::RouteUnsupported)
        }
        verdict => verdict,
    };
    (input, DirectLaunchVerdict::Answered(verdict))
}

// ---------------------------------------------------------------------------------------------
// The launch
// ---------------------------------------------------------------------------------------------

/// Starts the plan's binary when it is still a file inside the install folder, in the plan's folder when that
/// is the install folder or one inside it, else in the install folder. With `proton` the binary is the last
/// word of Steam's own command, the run has the compatibility variables and it is over when the whole tree
/// is: the first process is the runtime or Proton, not the game. The start itself, and everything after it, is
/// [`start_direct`]'s.
pub(crate) fn launch(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    app_id: &str,
    kind: DirectLaunchKind,
    install_path: &str,
    plan: &LaunchPlan,
    proton: Option<ProtonRun>,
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
    let (mut argv, env, end) = match proton {
        Some(run) => (run.command, run.env, GameEnd::Close),
        None => (Vec::new(), Vec::new(), GameEnd::Exit),
    };
    argv.push(binary.to_string());
    argv.extend(plan.args.iter().cloned());
    let run = DirectRun {
        app_id: app_id.to_string(),
        argv,
        cwd,
        env: Some(env),
        end,
    };
    start_direct(ctx, host, kind, install_path, binary, run)
}
