//! The Wine processes a bottle's wineserver left behind (debug orphan-winedevice-stale-claim).
//!
//! `wineserver -k` signals the SERVER. When the server is already gone (it was killed, crashed, or shut
//! down while a client would not follow it), `-k` exits 1 and reaches nothing, and the clients carry on as
//! orphans of launchd: measured on CrossOver 26.3, a SIGKILLed wineserver leaves `services`, both
//! `winedevice`, `plugplay`, `svchost` and `conhost` alive indefinitely, the second `winedevice` (the host
//! of `winebus.sys`/`winehid.sys`, a CFRunLoop on its main thread) at about 1 % of a core, and a fresh
//! session's `-k` never touches them. Mac Steam tracks every process of a bridged game, so one such orphan
//! keeps "Remove <appid> from running list" from ever being logged and the Mac keeps announcing "playing".
//!
//! This module finds a bottle's own processes and ends them: SIGTERM, a bounded grace, then SIGKILL (the
//! orphans ignore SIGTERM), each pid checked against the start stamp read when it was found.
//!
//! - **Which processes are the bottle's.** Candidates are the Wine processes `ps` lists. Wine rewrites a
//!   process's visible command line to the Windows command line it was started with, so a candidate is
//!   named from that line (a Windows path, a quoted path, a unix path to a PE file such as CrossOver's
//!   `winewrapper.exe`, or the `wineserver`/`wineloader` binary) and otherwise from `ucomm`, which Wine
//!   sets to the program's file name (`cmd /c ping` shows no path at all, its `ucomm` is `cmd.exe`). A
//!   candidate belongs to the bottle when its working directory is the bottle or below it (every service
//!   process starts in `C:\windows`), or when it has a file open or mapped in the bottle's wineserver
//!   session directory (`server-<dev>-<ino>` of the prefix directory, which a game process maps too
//!   although its working directory is its install folder). Neither needs the environment, which macOS
//!   does not show for these hardened binaries.
//! - **Idle only.** [`Scope::IdleOnly`] ends nothing while a member that is not Wine plumbing is still
//!   running (a user's `winecfg`, a game the monitor did not match): the exit settle's safety property.
//!   [`Scope::All`] is for a caller whose own `wineserver -k` already declared the whole prefix dead.
//!   [`Scope::Observe`] ends nothing and only reports the members: the live-session watch uses it to learn
//!   the pid of the bottle's wineserver (the `wineserver` member), so it can later tell that the server died
//!   under a game that is still running (the bridged game keeps running headless, with no server to render or
//!   save through).
//! - **Spawns and signals.** `ps` and `lsof` are short probes through `ctx.proc` (`SpawnClass::Helper`);
//!   every signal goes through `gamelib_proc::terminate_stamped_pids`, one pid at a time, never a process
//!   group, never pid 0 or 1, never this process.

use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::ProcSpec;
use gamelib_proc::{probe, terminate_stamped_pids, StampedOutcome, StampedPid};
use serde_json::{json, Value};

use crate::bottles::lifecycle::direct_child_dir;
use crate::bottles::paths::is_inside;
use crate::ctx::{EngineCtx, Platform};

/// The cap on each probe (`ps`, `lsof`).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a SIGTERM'd process gets before SIGKILL when the caller names no grace.
pub const DEFAULT_GRACE_MS: u64 = 2_000;
/// The longest grace a caller may ask for.
pub const MAX_GRACE_MS: u64 = 10_000;

const PS: &str = "/bin/ps";
const LSOF: &str = "/usr/sbin/lsof";

/// What a Wine process is when it is only the prefix's plumbing: the server and the services every
/// session starts by itself. Anything else (a game, a launcher, `winecfg`, `cmd.exe`) is somebody's work.
const WINE_PLUMBING: &[&str] = &[
    "wineserver",
    "services.exe",
    "winedevice.exe",
    "plugplay.exe",
    "svchost.exe",
    "rpcss.exe",
    "conhost.exe",
    "explorer.exe",
    "wineboot.exe",
];

/// A process of the bottle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BottleProcess {
    pub pid: u32,
    /// `wineserver`, or the Windows program's file name in lower case (`winedevice.exe`).
    pub name: String,
}

/// Which members a reap may end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every member: the caller's own `wineserver -k` already ended the session.
    All,
    /// Members only while every one of them is Wine plumbing; otherwise nothing is signalled.
    IdleOnly,
    /// No member: nothing is signalled and nothing is logged, `found` is the answer. For a caller that only
    /// needs to know what the bottle holds (the live-session watch asks for the wineserver's pid).
    Observe,
}

/// What a reap saw and did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReapReport {
    /// Every member found, plumbing or not.
    pub found: Vec<BottleProcess>,
    /// Members that ended inside the grace after SIGTERM.
    pub terminated: usize,
    /// Members that needed SIGKILL.
    pub killed: usize,
    /// Under [`Scope::IdleOnly`]: the names of the members that are not plumbing, which stopped the reap.
    /// Nothing was signalled when this is not empty.
    pub kept: Vec<String>,
}

impl ReapReport {
    /// The reply of the op: `{found: [{pid, name}], terminated, killed, kept: [name]}`.
    pub fn to_value(&self) -> Value {
        json!({
            "found": self.found.iter().map(|p| json!({"pid": p.pid, "name": p.name})).collect::<Vec<_>>(),
            "terminated": self.terminated,
            "killed": self.killed,
            "kept": self.kept,
        })
    }
}

/// The signalling half, a seam so a test names the pids it would end instead of ending them.
pub trait Terminator: Send + Sync + 'static {
    /// The start stamp of `pid`, `None` when it is gone.
    fn stamp(&self, pid: u32) -> Option<u64>;
    /// SIGTERM each target, wait up to `grace` (returning early when `cancelled()` answers true), then
    /// SIGKILL what is still ours and alive.
    fn terminate(
        &self,
        targets: &[StampedPid],
        grace: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Vec<(u32, StampedOutcome)>;
}

/// The real thing: `gamelib_proc::probe` and `gamelib_proc::terminate_stamped_pids`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcTerminator;

impl Terminator for ProcTerminator {
    fn stamp(&self, pid: u32) -> Option<u64> {
        probe::start_time(pid)
    }

    fn terminate(
        &self,
        targets: &[StampedPid],
        grace: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Vec<(u32, StampedOutcome)> {
        terminate_stamped_pids(targets, grace, cancelled)
    }
}

fn info(ctx: &EngineCtx, line: &str) {
    if let Some(log) = ctx.log.as_deref() {
        log.info(line);
    }
}

fn warn(ctx: &EngineCtx, line: &str) {
    if let Some(log) = ctx.log.as_deref() {
        log.warn(line);
    }
}

/// `true` for a Wine process name that is only the prefix's plumbing.
pub fn is_wine_plumbing(name: &str) -> bool {
    WINE_PLUMBING.contains(&name)
}

/// The `(pid, command)` pairs of `ps -axo pid=,command=` output.
pub fn parse_ps(stdout: &str) -> Vec<(u32, String)> {
    stdout
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let split = line.find(char::is_whitespace)?;
            let pid = line[..split].parse::<u32>().ok()?;
            let command = line[split..].trim();
            (!command.is_empty()).then(|| (pid, command.to_string()))
        })
        .collect()
}

/// The loader and server binaries of a Wine install.
const WINE_BINARIES: &[&str] = &[
    "wineserver",
    "wineloader",
    "wine-preloader",
    "wine64-preloader",
    "wine",
    "wine64",
];

/// The `(pid, ucomm)` pairs of `ps -axo pid=,ucomm=` output. `ucomm` is the name the process goes by and may hold
/// spaces, so it is everything after the pid.
pub fn parse_ps_names(stdout: &str) -> std::collections::HashMap<u32, String> {
    parse_ps(stdout).into_iter().collect()
}

/// The name of a Wine process, `None` for anything that is not one. Wine rewrites a process's visible command
/// line to the Windows command line it was started with, so the shape varies: a full Windows path
/// (`C:\windows\system32\winedevice.exe`, `Z:\Users\x\My Game\game.exe --flag`), a bare name (`cmd /c ping`),
/// a unix path to a PE file (`.../winewrapper.exe --run -- cmd`) or a Wine binary (`.../bin/wineserver`). The first
/// three cases of `command` are read in that order and give the program's file name in lower case; a command that
/// shows none of them falls back on `ucomm`, which Wine sets to the program's file name (`cmd.exe`, `ping.exe`) or
/// leaves as the loader (`wineloader`). Whether the process belongs to a prefix is never decided here: the caller
/// proves that from the files it holds.
pub fn wine_process_name(command: &str, ucomm: Option<&str>) -> Option<String> {
    if let Some(name) = name_from_command(command) {
        return Some(name);
    }
    let ucomm = ucomm?.trim();
    if ucomm.is_empty() {
        return None;
    }
    let lower = ucomm.to_ascii_lowercase();
    (lower.ends_with(".exe") || WINE_BINARIES.contains(&lower.as_str())).then_some(lower)
}

fn name_from_command(command: &str) -> Option<String> {
    let command = command.trim();
    // A quoted program path (a path with spaces): whatever follows the closing quote is its arguments.
    if let Some(quoted) = command.strip_prefix('"') {
        return name_of_path(quoted.split('"').next()?);
    }
    let bytes = command.as_bytes();
    if bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        if bytes[2] != b'\\' && bytes[2] != b'/' {
            return None;
        }
        // ASCII lower-casing keeps every byte offset, so `end` indexes `command` too.
        let lower = command.to_ascii_lowercase();
        let end = lower
            .find(".exe")
            .map(|i| i + 4)
            .unwrap_or_else(|| command.find(' ').unwrap_or(command.len()));
        let name = command[..end].rsplit(['\\', '/']).next()?;
        return (!name.is_empty()).then(|| name.to_ascii_lowercase());
    }
    name_of_path(command.split_whitespace().next()?)
}

/// The Wine program a path names: a Wine binary by its own name, a Windows program by its file name in lower
/// case, anything else `None`.
fn name_of_path(path: &str) -> Option<String> {
    let base = path.rsplit(['\\', '/']).next()?;
    if WINE_BINARIES.contains(&base) {
        return Some(base.to_string());
    }
    let lower = base.to_ascii_lowercase();
    (lower.len() > 4 && lower.ends_with(".exe")).then_some(lower)
}

/// What `lsof -F pfn` printed for each pid: the `(fd, name)` pairs. `fd` is lsof's own word (`cwd`,
/// `txt`, `14u`).
pub fn parse_lsof(stdout: &str) -> Vec<(u32, Vec<(String, String)>)> {
    let mut out: Vec<(u32, Vec<(String, String)>)> = Vec::new();
    let mut fd = String::new();
    for line in stdout.lines() {
        let (tag, rest) = line.split_at(line.chars().next().map_or(0, char::len_utf8));
        match tag {
            "p" => {
                if let Ok(pid) = rest.parse::<u32>() {
                    out.push((pid, Vec::new()));
                    fd.clear();
                }
            }
            "f" => fd = rest.to_string(),
            "n" => {
                if let Some((_, files)) = out.last_mut() {
                    files.push((fd.clone(), rest.to_string()));
                }
            }
            _ => {}
        }
    }
    out
}

/// What identifies a prefix's processes: its directory (lexical and resolved) and the wineserver session
/// directory name wine derives from the directory's device and inode.
#[derive(Debug, Clone)]
pub struct PrefixIdentity {
    dirs: Vec<String>,
    session: Option<String>,
}

impl PrefixIdentity {
    pub fn new(dir: &str, session: Option<String>) -> PrefixIdentity {
        let mut dirs = vec![dir.trim_end_matches('/').to_string()];
        if let Ok(real) = std::fs::canonicalize(dir) {
            let real = real.to_string_lossy().trim_end_matches('/').to_string();
            if !dirs.contains(&real) {
                dirs.push(real);
            }
        }
        PrefixIdentity { dirs, session }
    }

    /// The identity of the prefix directory `dir`.
    pub fn of_dir(dir: &str) -> PrefixIdentity {
        PrefixIdentity::new(dir, session_name(dir))
    }

    /// `true` when `files` (one process's `lsof` entries) show a working directory in the prefix, or a file
    /// in the prefix's wineserver session directory.
    pub fn owns(&self, files: &[(String, String)]) -> bool {
        files.iter().any(|(fd, name)| {
            let cwd_here = fd == "cwd"
                && self
                    .dirs
                    .iter()
                    .any(|dir| name.trim_end_matches('/') == dir || is_inside(dir, name));
            let in_session = self.session.as_ref().is_some_and(|s| {
                name.contains(&format!("/{s}/")) || name.ends_with(&format!("/{s}"))
            });
            cwd_here || in_session
        })
    }
}

/// `server-<dev>-<ino>` (both lower-case hex): the name of the directory wine keeps a prefix's wineserver
/// session in, derived from the prefix directory's device and inode.
#[cfg(unix)]
pub fn session_name(dir: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(dir).ok()?;
    Some(format!("server-{:x}-{:x}", meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
pub fn session_name(_dir: &str) -> Option<String> {
    None
}

/// `ps` then `lsof`: the processes that belong to the prefix `identity`. `None` when a probe could not run
/// (nothing is then known, and the caller must not act on it).
async fn members(ctx: &EngineCtx, identity: &PrefixIdentity) -> Option<Vec<BottleProcess>> {
    let mut ps = ProcSpec::new("engine-bottle-reap-ps", PS);
    ps.argv = vec!["-ww".into(), "-axo".into(), "pid=,command=".into()];
    ps.timeout = Some(PROBE_TIMEOUT);
    let listed = ctx.proc.run(ps, None).await;
    if listed.code != Some(0) {
        return None;
    }
    let mut ps_names = ProcSpec::new("engine-bottle-reap-ps-names", PS);
    ps_names.argv = vec!["-ww".into(), "-axo".into(), "pid=,ucomm=".into()];
    ps_names.timeout = Some(PROBE_TIMEOUT);
    let named = ctx.proc.run(ps_names, None).await;
    if named.code != Some(0) {
        return None;
    }
    let ucomms = parse_ps_names(&named.stdout);
    let me = std::process::id();
    let candidates: Vec<BottleProcess> = parse_ps(&listed.stdout)
        .into_iter()
        .filter(|(pid, _)| *pid > 1 && *pid != me)
        .filter_map(|(pid, command)| {
            wine_process_name(&command, ucomms.get(&pid).map(String::as_str))
                .map(|name| BottleProcess { pid, name })
        })
        .collect();
    if candidates.is_empty() {
        return Some(Vec::new());
    }
    let pids = candidates
        .iter()
        .map(|c| c.pid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut lsof = ProcSpec::new("engine-bottle-reap-lsof", LSOF);
    lsof.argv = vec![
        "-n".into(),
        "-P".into(),
        "-F".into(),
        "pfn".into(),
        "-p".into(),
        pids,
    ];
    lsof.timeout = Some(PROBE_TIMEOUT);
    let opened = ctx.proc.run(lsof, None).await;
    // lsof exits 1 when a listed pid vanished before it looked; what it printed is still true.
    if opened.stdout.is_empty() {
        return if opened.code == Some(0) || opened.code == Some(1) {
            Some(Vec::new())
        } else {
            None
        };
    }
    let opened = parse_lsof(&opened.stdout);
    let mut found: Vec<BottleProcess> = candidates
        .into_iter()
        .filter(|candidate| {
            opened
                .iter()
                .find(|(pid, _)| *pid == candidate.pid)
                .is_some_and(|(_, files)| identity.owns(files))
        })
        .collect();
    found.sort_by_key(|p| p.pid);
    Some(found)
}

/// The members of the bottle `bottle_name`. `None` for an unsafe name, off macOS, or when a probe failed.
pub async fn bottle_members(ctx: &EngineCtx, bottle_name: &str) -> Option<Vec<BottleProcess>> {
    if ctx.platform != Platform::Mac {
        return None;
    }
    let dir = direct_child_dir(ctx, bottle_name)?;
    members(ctx, &PrefixIdentity::of_dir(&dir)).await
}

/// Ends the members of the bottle `bottle_name` that `scope` allows. Never fails: an unsafe name, a platform
/// that is not macOS and a probe that could not run each answer an empty report and signal nothing.
///
/// Registrants and bounds: the caller (`guarded`) holds the shutdown registrant; the signalling waits at most
/// `grace` (clamped to [`MAX_GRACE_MS`]) and stops waiting as soon as the shutdown token is cancelled, so
/// exit never waits on it.
pub async fn reap_bottle_survivors(
    ctx: &EngineCtx,
    bottle_name: &str,
    scope: Scope,
    grace: Duration,
    terminator: Arc<dyn Terminator>,
) -> ReapReport {
    let mut report = ReapReport::default();
    if ctx.platform != Platform::Mac {
        return report;
    }
    let Some(dir) = direct_child_dir(ctx, bottle_name) else {
        warn(
            ctx,
            &format!("reapBottleSurvivors: refusing unsafe bottle \"{bottle_name}\""),
        );
        return report;
    };
    let identity = PrefixIdentity::of_dir(&dir);
    let Some(found) = members(ctx, &identity).await else {
        warn(
            ctx,
            &format!(
                "reapBottleSurvivors: could not list the Wine processes of bottle \"{bottle_name}\""
            ),
        );
        return report;
    };
    report.found = found;
    if report.found.is_empty() || scope == Scope::Observe {
        return report;
    }
    if scope == Scope::IdleOnly {
        report.kept = report
            .found
            .iter()
            .filter(|p| !is_wine_plumbing(&p.name))
            .map(|p| p.name.clone())
            .collect();
        if !report.kept.is_empty() {
            info(
                ctx,
                &format!(
                    "reapBottleSurvivors: bottle \"{bottle_name}\" still runs {}; leaving its Wine processes alone",
                    report.kept.join(", ")
                ),
            );
            return report;
        }
    }
    let targets: Vec<StampedPid> = report
        .found
        .iter()
        .filter_map(|p| {
            terminator
                .stamp(p.pid)
                .map(|stamp| StampedPid { pid: p.pid, stamp })
        })
        .collect();
    if targets.is_empty() {
        return report;
    }
    let token = ctx.shutdown.token();
    let grace = grace.min(Duration::from_millis(MAX_GRACE_MS));
    let outcomes = {
        let terminator = terminator.clone();
        let targets = targets.clone();
        tokio::task::spawn_blocking(move || {
            terminator.terminate(&targets, grace, &|| token.is_cancelled())
        })
        .await
        .unwrap_or_default()
    };
    let mut ended: Vec<String> = Vec::new();
    for (pid, outcome) in &outcomes {
        let how = match outcome {
            StampedOutcome::Terminated => {
                report.terminated += 1;
                "SIGTERM"
            }
            StampedOutcome::Killed => {
                report.killed += 1;
                "SIGKILL"
            }
            _ => continue,
        };
        let name = report
            .found
            .iter()
            .find(|p| p.pid == *pid)
            .map_or("?", |p| p.name.as_str());
        ended.push(format!("{name} pid {pid} ({how})"));
    }
    if !ended.is_empty() {
        info(
            ctx,
            &format!(
                "reapBottleSurvivors: bottle \"{bottle_name}\": ended {} Wine process(es) that outlived the session: {}",
                ended.len(),
                ended.join(", ")
            ),
        );
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_lines_become_pid_and_command() {
        let out = "    1 /sbin/launchd\n28279 C:\\windows\\system32\\services.exe \n  911 /usr/bin/zsh -l\nxx bad\n\n";
        assert_eq!(
            parse_ps(out),
            vec![
                (1, "/sbin/launchd".to_string()),
                (28279, "C:\\windows\\system32\\services.exe".to_string()),
                (911, "/usr/bin/zsh -l".to_string()),
            ]
        );
    }

    #[test]
    fn windows_programs_and_the_server_are_wine_processes_and_nothing_else_is() {
        for (command, name) in [
            ("C:\\windows\\system32\\winedevice.exe", "winedevice.exe"),
            ("C:\\windows\\system32\\SVCHOST.EXE -k LocalServiceNetworkRestricted", "svchost.exe"),
            ("Z:\\Users\\a b\\My Game\\Game.exe --windowed -x", "game.exe"),
            ("C:/windows/system32/services.exe", "services.exe"),
            (
                "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/../../bin/wineserver",
                "wineserver",
            ),
            ("/x/bin/wineserver -k", "wineserver"),
            ("/x/wineloader", "wineloader"),
            // a unix path to a PE file: the CrossOver wrapper that lives as long as the game
            (
                "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/x86_64-windows/winewrapper.exe --run -- cmd /c ping",
                "winewrapper.exe",
            ),
            ("\"/x/Some Dir/Tool.EXE\" -a", "tool.exe"),
            ("\"C:\\Program Files\\Some Game\\Game.exe\" -windowed", "game.exe"),
            ("\"/x/bin/wineserver\" -f", "wineserver"),
            // a bare program name with its extension, as a title can show it
            ("LongGameNameThatIsLong-Win64-Shipping.exe -x", "longgamenamethatislong-win64-shipping.exe"),
        ] {
            assert_eq!(wine_process_name(command, None).as_deref(), Some(name), "{command}");
        }
        for command in [
            "/bin/zsh -c echo C:\\windows\\system32\\winedevice.exe",
            "/usr/bin/grep winedevice",
            "/Applications/CrossOver.app/Contents/MacOS/CrossOver",
            "/usr/bin/mono-sgen Foo.exe",
            "C:",
            "C:foo.exe",
            "",
        ] {
            assert_eq!(wine_process_name(command, None), None, "{command}");
            assert_eq!(wine_process_name(command, Some("zsh")), None, "{command}");
        }
    }

    #[test]
    fn a_bare_title_is_named_by_ucomm_which_wine_sets_to_the_programs_file_name() {
        // Wine shows `cmd /c ping` and `ping -n 100` with no path, and sets ucomm to `cmd.exe` and `ping.exe`.
        for (command, ucomm, name) in [
            ("cmd /c ping -n 100 127.0.0.1 ", "cmd.exe", "cmd.exe"),
            ("ping -n 100 127.0.0.1 ", "ping.exe", "ping.exe"),
            ("start /unix /x/y", "START.EXE", "start.exe"),
            ("something odd", "wineloader", "wineloader"),
            ("something odd", "wine64-preloader", "wine64-preloader"),
        ] {
            assert_eq!(
                wine_process_name(command, Some(ucomm)).as_deref(),
                Some(name),
                "{command}"
            );
            assert_eq!(
                wine_process_name(command, None),
                None,
                "{command} has no name of its own"
            );
        }
        // A native program is never named by what it is called.
        for (command, ucomm) in [
            ("/usr/bin/vim notes.txt", "vim"),
            ("ping -c 1 host", "ping"),
            ("Google Chrome Helper --x", "Google Chrome Helper"),
            ("cmd", ""),
        ] {
            assert_eq!(wine_process_name(command, Some(ucomm)), None, "{command}");
        }
    }

    #[test]
    fn ucomm_lines_become_pid_and_name_with_spaces_kept() {
        let out = "  1 launchd\n 40 Google Chrome Helper\n 77 cmd.exe\nxx bad\n";
        let parsed = parse_ps_names(out);
        assert_eq!(parsed.get(&1).map(String::as_str), Some("launchd"));
        assert_eq!(
            parsed.get(&40).map(String::as_str),
            Some("Google Chrome Helper")
        );
        assert_eq!(parsed.get(&77).map(String::as_str), Some("cmd.exe"));
        assert_eq!(parsed.len(), 3);
    }

    #[test]
    fn only_the_servers_own_services_are_plumbing() {
        for name in [
            "wineserver",
            "winedevice.exe",
            "services.exe",
            "plugplay.exe",
            "svchost.exe",
        ] {
            assert!(is_wine_plumbing(name), "{name}");
        }
        for name in [
            "winecfg.exe",
            "game.exe",
            "cmd.exe",
            "g1r-win64-shipping.exe",
            "wine",
            "wineloader",
        ] {
            assert!(!is_wine_plumbing(name), "{name}");
        }
    }

    #[test]
    fn lsof_output_is_read_per_pid_with_each_files_fd_word() {
        let out = "p100\nfcwd\nn/b/drive_c/windows\nftxt\nn/x/ntdll.so\nf14u\nn->(none)\np200\nfcwd\nn/other\n";
        let parsed = parse_lsof(out);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, 100);
        assert_eq!(
            parsed[0].1,
            vec![
                ("cwd".to_string(), "/b/drive_c/windows".to_string()),
                ("txt".to_string(), "/x/ntdll.so".to_string()),
                ("14u".to_string(), "->(none)".to_string()),
            ]
        );
        assert_eq!(
            parsed[1],
            (200, vec![("cwd".to_string(), "/other".to_string())])
        );
    }

    fn files(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn a_process_belongs_by_its_working_directory_or_its_session_directory_and_by_nothing_else() {
        let id = PrefixIdentity::new("/h/Bottles/G", Some("server-1000011-66f630f".to_string()));
        // cwd in the prefix (the service processes)
        assert!(id.owns(&files(&[("cwd", "/h/Bottles/G/drive_c/windows")])));
        assert!(id.owns(&files(&[("cwd", "/h/Bottles/G")])));
        // a mapped file in the session directory (a game whose cwd is its install folder)
        assert!(id.owns(&files(&[
            ("cwd", "/Steam/steamapps/common/Game"),
            (
                "txt",
                "/private/tmp/.wine-501/server-1000011-66f630f/tmpmap-698c766f"
            ),
        ])));
        // a sibling bottle whose name merely starts with this one's, another prefix's session, a
        // non-cwd file under the bottle
        assert!(!id.owns(&files(&[("cwd", "/h/Bottles/G2/drive_c/windows")])));
        assert!(!id.owns(&files(&[("cwd", "/h/Bottles/GG")])));
        assert!(!id.owns(&files(&[(
            "txt",
            "/private/tmp/.wine-501/server-1000011-66f630e/tmpmap-1"
        )])));
        assert!(!id.owns(&files(&[(
            "txt",
            "/h/Bottles/G/drive_c/windows/system32/x.dll"
        )])));
        assert!(!id.owns(&files(&[("cwd", "/")])));
    }
}
