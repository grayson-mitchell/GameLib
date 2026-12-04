//! The process scan Stop and the launch watch read (90.2-11): which pids run from a Steam game's install
//! folder, each with the start stamp it was found with.
//!
//! The port of `runningFromFolder.ts` (`findPidsRunningFromFolder`, `windowsSystem32Path`, the parsers)
//! and of `scanSteamLaunchedPids` (`stopSteamLaunchedGame.ts`, the linux `/proc/<pid>/exe` filter).
//!
//! - posix: `/bin/ps -A -ww -o pid=,args=`. A pid matches when its argv\[0\] lives inside the folder, or
//!   when it is an sh-family interpreter running a script that lives there. A process that only names the
//!   folder as an argument (`tail -f <folder>/log`), a sibling folder (`Game2` beside `Game`) and every
//!   Steam helper are excluded. A ps line whose argv\[0\] is relative (`./Game.bin.osx`) is resolved by the
//!   kernel-reported executable: one bounded `lsof -d txt` on darwin, `/proc/<pid>/exe` on linux. On linux
//!   every candidate is then kept only when its `/proc/<pid>/exe` is inside the folder (so a shell
//!   launcher admitted by its args is dropped: its exe is the interpreter).
//! - win32: one PowerShell CIM listing of `<pid> <ExecutablePath>`, matched case-insensitively and
//!   separator-agnostically. The script is a constant: the folder is never interpolated into it.
//!
//! The platform is the ctx's (`LaunchCtx::platform`), never the host's, and every path rule here is plain
//! text arithmetic in that platform's syntax, so a replay runs the same on any host. Every process runs
//! through [`ProcSpawn`](crate::ports::ProcSpawn) as a `Helper` (D-19); nothing here signals anything.
//!
//! Each pid comes back with its start stamp ([`StampedKill::stamp_of`](crate::ports::StampedKill)); a pid
//! with no readable stamp is dropped, so a later signal can only reach the process the scan saw
//! (Pitfall 2, T-90.2-20).

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

pub use gamelib_proc::StampedPid;

use crate::ports::{LaunchCtx, SpawnRequest};

/// The `ps` bound (`findPidsRunningFromFolder`'s default `timeoutMs`), also the `lsof` bound.
pub const PS_TIMEOUT: Duration = Duration::from_millis(2_000);
/// The PowerShell CIM listing's bound.
pub const PROCESS_LIST_TIMEOUT: Duration = Duration::from_millis(15_000);
/// `%SystemRoot%` when the host does not say.
pub const DEFAULT_SYSTEM_ROOT: &str = "C:\\Windows";

/// The constant PowerShell script (`WINDOWS_PROCESS_LIST_SCRIPT`). `ErrorActionPreference=Stop` makes a
/// failed CIM query exit non-zero rather than look like an empty list; UTF-8 output keeps a non-ASCII
/// install folder intact.
pub const WINDOWS_PROCESS_LIST_SCRIPT: &str = concat!(
    "$ErrorActionPreference = \"Stop\"; ",
    "[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false; ",
    "Get-CimInstance -ClassName Win32_Process -Property ProcessId,ExecutablePath | ",
    "Where-Object { $_.ExecutablePath } | ",
    "ForEach-Object { \"$($_.ProcessId) $($_.ExecutablePath)\" }"
);

/// Steam client helpers that must never be signalled (`STEAM_HELPER`, matched case-insensitively
/// anywhere in the text).
const STEAM_HELPERS: &[&str] = &[
    "steam_osx",
    "steamwebhelper",
    "steamerrorreporter",
    "ipcserver",
    "gameoverlayui",
    "steam helper",
    "steam.appbundle/",
];

/// The sh-family interpreters a shell launcher may name (`SHELL_LAUNCHER`).
const SHELLS: &[&str] = &["sh", "bash", "dash", "ksh", "zsh"];

/// The host facts a scan reads that no `ports.rs` port carries (that file is frozen; a missing port is a
/// narrow trait in its own module). The shell implements it over the OS (`prod::HostProcFacts`); a
/// replay answers from its recorded world.
pub trait ProcFacts: Send + Sync + 'static {
    /// linux: the target of `/proc/<pid>/exe`, `None` when unreadable.
    fn read_exe(&self, pid: u32) -> Option<String>;
    /// The real path of `path`, or `path` unchanged when it cannot be resolved.
    fn realpath(&self, path: &str) -> String;
    /// Windows: `%SystemRoot%` as read by the host, `None` for [`DEFAULT_SYSTEM_ROOT`]. The crate reads
    /// no environment of its own.
    fn system_root(&self) -> Option<String>;
}

/// JavaScript `\s`: Unicode white space plus the BOM.
fn js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// A character JavaScript's `.` does not match.
fn js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_steam_helper(text: &str) -> bool {
    let lower = text.to_lowercase();
    STEAM_HELPERS.iter().any(|helper| lower.contains(helper))
}

/// `pid` from the digit text of a listing, when it is a pid GameLib could ever signal.
fn parse_pid(digits: &str) -> Option<u32> {
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| u32::try_from(n).ok())
}

// ---------------------------------------------------------------------------------------------
// Path rules (plain text, in the replayed platform's syntax)
// ---------------------------------------------------------------------------------------------

/// `normalizeFolder` (posix `path.resolve`): an absolute folder with `.`, `..` and repeated separators
/// resolved and no trailing separator. Refuses an empty, relative or root folder, so it can never match
/// everything.
pub fn normalize_posix_folder(folder: &str) -> Result<String, String> {
    if folder.is_empty() {
        return Err("folder is empty".to_string());
    }
    if !folder.starts_with('/') {
        return Err(format!("folder is not absolute: {folder}"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(format!("folder is not a usable absolute path: {folder}"));
    }
    Ok(format!("/{}", parts.join("/")))
}

/// A win32 path's root and the rest: `C:\` for a drive-absolute path, `\\server\share\` for a UNC path.
/// `None` for a relative, drive-relative (`C:Game`) or driveless rooted (`\Game`) path.
fn win32_root(path: &str) -> Option<(String, &str)> {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return Some((path[..3].to_string(), &path[3..]));
    }
    let rest = path.strip_prefix("\\\\")?;
    let mut segments = rest.splitn(3, '\\');
    let server = segments.next().filter(|s| !s.is_empty())?;
    let share = segments.next().filter(|s| !s.is_empty())?;
    let tail = segments.next().unwrap_or("");
    Some((format!("\\\\{server}\\{share}\\"), tail))
}

/// `win32.resolve` for an absolute path: `/` read as `\`, `.`, `..` and repeated separators resolved,
/// the root kept. `None` when the path is not absolute in win32 terms.
fn win32_resolve(path: &str) -> Option<String> {
    let path = path.replace('/', "\\");
    let (root, rest) = win32_root(&path)?;
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    Some(format!("{root}{}", parts.join("\\")))
}

/// `normalizeWindowsFolder`: the resolved folder with no trailing separator. Refuses an empty,
/// relative, drive-relative or root folder. A driveless rooted folder (`\Game`), which Node would place
/// on the cwd's drive, is refused too: the folder always comes from a drive-absolute library.
pub fn normalize_windows_folder(folder: &str) -> Result<String, String> {
    if folder.is_empty() {
        return Err("folder is empty".to_string());
    }
    let Some(mut normalized) = win32_resolve(folder) else {
        return Err(format!("folder is not absolute: {folder}"));
    };
    let root = win32_root(&normalized).map(|(root, _)| root);
    while normalized.len() > 1 && normalized.ends_with('\\') {
        normalized.pop();
    }
    let at_root = root
        .as_deref()
        .is_none_or(|root| normalized == root || format!("{normalized}\\") == root);
    if at_root {
        return Err(format!("folder is not a usable absolute path: {folder}"));
    }
    Ok(normalized)
}

/// `windowsSystem32Path`: an absolute path under `%SystemRoot%\System32`, never a PATH lookup.
pub fn windows_system32_path(system_root: Option<&str>, parts: &[&str]) -> String {
    let root = system_root.unwrap_or(DEFAULT_SYSTEM_ROOT);
    let joined = std::iter::once(root)
        .chain(std::iter::once("System32"))
        .chain(parts.iter().copied())
        .collect::<Vec<_>>()
        .join("\\");
    win32_resolve(&joined).unwrap_or(joined)
}

// ---------------------------------------------------------------------------------------------
// The listing parsers
// ---------------------------------------------------------------------------------------------

/// `PS_LINE` (`/^\s*(\d+)\s+(.+)$/`): the pid digits and the args text of one `ps` line.
fn ps_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches(js_space);
    let digits_end = line
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map_or(line.len(), |(i, _)| i);
    if digits_end == 0 {
        return None;
    }
    let (digits, rest) = line.split_at(digits_end);
    let after_space = rest.trim_start_matches(js_space);
    let spaces = &rest[..rest.len() - after_space.len()];
    let args = if !after_space.is_empty() {
        after_space
    } else {
        // `\s+` gives a character back for `(.+)` when nothing follows the spaces.
        let last = spaces.chars().last()?;
        if spaces.chars().count() < 2 {
            return None;
        }
        &spaces[spaces.len() - last.len_utf8()..]
    };
    if spaces.is_empty() || args.is_empty() || args.chars().any(js_line_terminator) {
        return None;
    }
    Some((digits, args))
}

fn usable_pid(digits: &str, exclude: &[u32]) -> Option<u32> {
    parse_pid(digits).filter(|pid| *pid > 1 && !exclude.contains(pid))
}

/// The length of a `SHELL_LAUNCHER` match at the start of `args`, if any: an optional `/dir/`, an
/// sh-family interpreter, white space, then any number of `-flags` each followed by white space.
fn shell_launcher_len(args: &str) -> Option<usize> {
    let token_end = args.find(js_space).unwrap_or(args.len());
    let token = &args[..token_end];
    let name = if token.starts_with('/') {
        &token[token.rfind('/')? + 1..]
    } else {
        token
    };
    if !SHELLS.contains(&name) || token_end == args.len() {
        return None;
    }
    let mut at = token_end + space_run(&args[token_end..]);
    loop {
        let rest = &args[at..];
        let Some(flags) = rest.strip_prefix('-') else {
            break;
        };
        let letters = flags
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(flags.len());
        if letters == 0 {
            break;
        }
        let spaces = space_run(&flags[letters..]);
        if spaces == 0 {
            break;
        }
        at += 1 + letters + spaces;
    }
    Some(at)
}

/// The byte length of the white-space run that starts `text`.
fn space_run(text: &str) -> usize {
    text.len() - text.trim_start_matches(js_space).len()
}

/// `psOutputPidsInFolder`: the pids of `ps -o pid=,args=` output that belong to `folder`, sorted.
pub fn ps_output_pids_in_folder(
    output: &str,
    folder: &str,
    exclude: &[u32],
) -> Result<Vec<u32>, String> {
    let prefix = format!("{}/", normalize_posix_folder(folder)?);
    let mut pids = BTreeSet::new();
    for line in output.split('\n') {
        let Some((digits, args)) = ps_line(line) else {
            continue;
        };
        let Some(pid) = usable_pid(digits, exclude) else {
            continue;
        };
        if !args.starts_with(&prefix) {
            let launched =
                shell_launcher_len(args).is_some_and(|len| args[len..].starts_with(&prefix));
            if !launched {
                continue;
            }
        }
        if is_steam_helper(args) {
            continue;
        }
        pids.insert(pid);
    }
    Ok(pids.into_iter().collect())
}

/// `psOutputRelativeArgvPids`: the pids whose argv\[0\] is a relative path with a separator
/// (`./Game.bin.osx`), which only their real executable can place. `-zsh`, `login`, absolute paths and
/// Steam helpers are excluded.
pub fn ps_output_relative_argv_pids(output: &str, exclude: &[u32]) -> Vec<u32> {
    let mut pids = BTreeSet::new();
    for line in output.split('\n') {
        let Some((digits, args)) = ps_line(line) else {
            continue;
        };
        let Some(pid) = usable_pid(digits, exclude) else {
            continue;
        };
        let argv0 = args.split(js_space).next().unwrap_or("");
        if argv0.starts_with('/') || !argv0.contains('/') || is_steam_helper(args) {
            continue;
        }
        pids.insert(pid);
    }
    pids.into_iter().collect()
}

/// `lsofExecutablePaths` (`lsof -F pn -d txt`): each pid's first `txt` name, the kernel-reported
/// executable. Never fails.
pub fn lsof_executable_paths(output: &str) -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let mut pid: Option<u32> = None;
    let mut saw_txt = false;
    for line in output.split('\n') {
        let mut chars = line.chars();
        let Some(tag) = chars.next() else {
            continue;
        };
        let value = chars.as_str();
        match tag {
            'p' => {
                pid = (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| parse_pid(value))
                    .flatten();
                saw_txt = false;
            }
            'f' => saw_txt = value == "txt",
            'n' => {
                if let Some(pid) = pid {
                    if saw_txt && !value.is_empty() {
                        out.entry(pid).or_insert_with(|| value.to_string());
                    }
                }
                saw_txt = false;
            }
            _ => {}
        }
    }
    out
}

/// `windowsProcessListPidsInFolder`: the pids of the CIM `<pid> <ExecutablePath>` listing whose
/// executable lives inside `folder`, sorted. Case-insensitive and separator-agnostic; a `\\?\` prefix
/// before a drive is ignored.
pub fn windows_process_list_pids_in_folder(
    output: &str,
    folder: &str,
    exclude: &[u32],
) -> Result<Vec<u32>, String> {
    let prefix = format!("{}\\", normalize_windows_folder(folder)?.to_lowercase());
    let mut pids = BTreeSet::new();
    for line in output.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.trim_start_matches(js_space);
        let digits_end = line
            .char_indices()
            .find(|(_, c)| !c.is_ascii_digit())
            .map_or(line.len(), |(i, _)| i);
        if digits_end == 0 {
            continue;
        }
        let (digits, rest) = line.split_at(digits_end);
        let exe = rest.trim_start_matches(js_space);
        if exe.len() == rest.len() {
            continue;
        }
        let exe = exe.trim_end_matches(js_space);
        if exe.is_empty() || exe.chars().any(js_line_terminator) {
            continue;
        }
        let Some(pid) = parse_pid(digits).filter(|pid| *pid > 0 && !exclude.contains(pid)) else {
            continue;
        };
        let mut exe = exe.replace('/', "\\");
        let unc_drive = exe.strip_prefix("\\\\?\\").is_some_and(|rest| {
            let b = rest.as_bytes();
            b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
        });
        if unc_drive {
            exe.drain(..4);
        }
        if !exe.to_lowercase().starts_with(&prefix) || is_steam_helper(&exe) {
            continue;
        }
        pids.insert(pid);
    }
    Ok(pids.into_iter().collect())
}

// ---------------------------------------------------------------------------------------------
// The scan
// ---------------------------------------------------------------------------------------------

/// The text of a failed listing (`ps failed (code 1)`, `process list failed (code null, timed out)`).
fn listing_failed(what: &str, code: Option<i32>, timed_out: bool) -> String {
    let code = code.map_or_else(|| "null".to_string(), |c| c.to_string());
    let timed = if timed_out { ", timed out" } else { "" };
    format!("{what} failed (code {code}{timed})")
}

/// `resolveRelativeArgvPids`: the `candidates` whose kernel-reported executable is inside `folder` (or
/// its real path). darwin: one bounded `lsof` over only the candidates; linux: `/proc/<pid>/exe`.
/// Never fails: a failed lookup is "no relative matches".
fn resolve_relative_argv_pids(
    ctx: &LaunchCtx,
    facts: &dyn ProcFacts,
    folder: &str,
    candidates: &[u32],
    bound: Duration,
) -> Vec<u32> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let Ok(normalized) = normalize_posix_folder(folder) else {
        return Vec::new();
    };
    let mut roots = vec![format!("{normalized}/")];
    if let Ok(real) = normalize_posix_folder(&facts.realpath(folder)) {
        roots.push(format!("{real}/"));
    }
    let in_folder = |exe: Option<&str>| {
        exe.is_some_and(|exe| roots.iter().any(|r| exe.starts_with(r)) && !is_steam_helper(exe))
    };
    match ctx.platform {
        "darwin" => {
            let pids = candidates
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let argv = [
                "/usr/sbin/lsof",
                "-a",
                "-nP",
                "-p",
                &pids,
                "-d",
                "txt",
                "-F",
                "pn",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let out =
                ctx.spawner
                    .spawn(SpawnRequest::helper_output("steamlaunch-lsof", argv, bound));
            // lsof exits 1 when a listed pid has exited.
            if out.timed_out || !matches!(out.code, Some(0) | Some(1)) {
                return Vec::new();
            }
            let exes = lsof_executable_paths(&out.stdout);
            candidates
                .iter()
                .copied()
                .filter(|pid| in_folder(exes.get(pid).map(String::as_str)))
                .collect()
        }
        "linux" => candidates
            .iter()
            .copied()
            .filter(|pid| {
                let exe = facts.read_exe(*pid);
                in_folder(exe.as_deref().map(strip_deleted))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `/proc/<pid>/exe` of a deleted file ends in ` (deleted)`.
fn strip_deleted(exe: &str) -> &str {
    exe.strip_suffix(" (deleted)").unwrap_or(exe)
}

/// `findPidsRunningFromFolder`: the pids running from `folder`, sorted, without GameLib's own. A failed
/// listing or a folder that cannot be matched safely is an `Err` (its text is the outcome's `error`).
pub fn find_pids_running_from_folder(
    ctx: &LaunchCtx,
    facts: &dyn ProcFacts,
    folder: &str,
) -> Result<Vec<u32>, String> {
    find_pids_running_from_folder_within(ctx, facts, folder, None)
}

/// [`find_pids_running_from_folder`] with the TS `timeoutMs` option: `bound` is the bound of every
/// listing the scan runs (`ps` and `lsof` on posix, the CIM listing on win32), `None` for the defaults
/// ([`PS_TIMEOUT`], [`PROCESS_LIST_TIMEOUT`]). The launch watch passes its `psTimeoutMs` (90.2-10).
pub fn find_pids_running_from_folder_within(
    ctx: &LaunchCtx,
    facts: &dyn ProcFacts,
    folder: &str,
    bound: Option<Duration>,
) -> Result<Vec<u32>, String> {
    let exclude = &ctx.self_pids;
    if ctx.platform == "win32" {
        normalize_windows_folder(folder)?;
        let root = facts.system_root();
        let argv = vec![
            windows_system32_path(
                root.as_deref(),
                &["WindowsPowerShell", "v1.0", "powershell.exe"],
            ),
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string(),
            WINDOWS_PROCESS_LIST_SCRIPT.to_string(),
        ];
        let out = ctx.spawner.spawn(SpawnRequest::helper_output(
            "steamlaunch-process-list",
            argv,
            bound.unwrap_or(PROCESS_LIST_TIMEOUT),
        ));
        if out.timed_out || out.code != Some(0) {
            return Err(listing_failed("process list", out.code, out.timed_out));
        }
        return windows_process_list_pids_in_folder(&out.stdout, folder, exclude);
    }
    normalize_posix_folder(folder)?;
    let bound = bound.unwrap_or(PS_TIMEOUT);
    let argv = ["/bin/ps", "-A", "-ww", "-o", "pid=,args="]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let out = ctx
        .spawner
        .spawn(SpawnRequest::helper_output("steamlaunch-ps", argv, bound));
    if out.timed_out || out.code != Some(0) {
        return Err(listing_failed("ps", out.code, out.timed_out));
    }
    let direct = ps_output_pids_in_folder(&out.stdout, folder, exclude)?;
    let candidates: Vec<u32> = ps_output_relative_argv_pids(&out.stdout, exclude)
        .into_iter()
        .filter(|pid| !direct.contains(pid))
        .collect();
    if candidates.is_empty() {
        return Ok(direct);
    }
    let resolved = resolve_relative_argv_pids(ctx, facts, folder, &candidates, bound);
    let all: BTreeSet<u32> = direct.into_iter().chain(resolved).collect();
    Ok(all.into_iter().collect())
}

/// `scanSteamLaunchedPids`, stamped: the pids running from `folder` (with the linux `/proc/<pid>/exe`
/// filter), each with the start stamp [`StampedKill::stamp_of`](crate::ports::StampedKill::stamp_of)
/// reads now. A pid whose stamp cannot be read is dropped. Shared by Stop and the launch watch.
pub fn pids_running_from_folder(
    ctx: &LaunchCtx,
    facts: &dyn ProcFacts,
    folder: &str,
) -> Result<Vec<StampedPid>, String> {
    pids_running_from_folder_within(ctx, facts, folder, None)
}

/// [`pids_running_from_folder`] with an explicit listing bound (the TS `psTimeoutMs`, see
/// [`find_pids_running_from_folder_within`]).
pub fn pids_running_from_folder_within(
    ctx: &LaunchCtx,
    facts: &dyn ProcFacts,
    folder: &str,
    bound: Option<Duration>,
) -> Result<Vec<StampedPid>, String> {
    let mut pids = find_pids_running_from_folder_within(ctx, facts, folder, bound)?;
    if ctx.platform == "linux" {
        let real = facts.realpath(folder);
        let roots = [format!("{folder}/"), format!("{real}/")];
        pids.retain(|pid| {
            facts
                .read_exe(*pid)
                .is_some_and(|exe| roots.iter().any(|r| strip_deleted(&exe).starts_with(r)))
        });
    }
    Ok(pids
        .into_iter()
        .filter_map(|pid| {
            Some(StampedPid {
                pid,
                stamp: ctx.kill.stamp_of(pid)?,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_folder_rules() {
        assert_eq!(normalize_posix_folder("/a/b/../c/").unwrap(), "/a/c");
        assert!(normalize_posix_folder("/").is_err());
        assert!(normalize_posix_folder("a/b").is_err());
        assert!(normalize_posix_folder("").is_err());
    }

    #[test]
    fn windows_folder_rules() {
        assert_eq!(
            normalize_windows_folder("C:\\Steam/steamapps/common/Game\\").unwrap(),
            "C:\\Steam\\steamapps\\common\\Game"
        );
        assert!(normalize_windows_folder("C:\\").is_err());
        assert!(normalize_windows_folder("C:Game").is_err());
        assert!(normalize_windows_folder("\\Game").is_err());
        assert_eq!(
            windows_system32_path(None, &["taskkill.exe"]),
            "C:\\Windows\\System32\\taskkill.exe"
        );
    }

    #[test]
    fn ps_rules() {
        let out = "  10 /g/Game/bin\n11 /bin/bash -e /g/Game/run.sh\n12 /usr/bin/tail -f /g/Game/log\n\
                   13 /g/Game2/x\n14 /g/Game/steamwebhelper\n1 /g/Game/init\n15 zsh -c source x /g/Game/y\n";
        assert_eq!(
            ps_output_pids_in_folder(out, "/g/Game", &[]).unwrap(),
            vec![10, 11]
        );
        assert_eq!(
            ps_output_pids_in_folder(out, "/g/Game", &[10]).unwrap(),
            vec![11]
        );
        let rel = "20 ./Game.bin.osx\n21 -zsh\n22 ../bin/x arg\n";
        assert_eq!(ps_output_relative_argv_pids(rel, &[]), vec![20, 22]);
    }

    #[test]
    fn lsof_first_txt_name() {
        let out = "p5\nfcwd\nn/x\nftxt\nn/g/Game/bin\nftxt\nn/usr/lib/dyld\np6\nftxt\nn/other\n";
        let exes = lsof_executable_paths(out);
        assert_eq!(exes.get(&5).map(String::as_str), Some("/g/Game/bin"));
        assert_eq!(exes.get(&6).map(String::as_str), Some("/other"));
    }

    #[test]
    fn windows_listing_rules() {
        let out = "42 C:\\Steam\\steamapps\\common\\Game\\Game.exe\r\n\
                   43 \\\\?\\c:/steam/STEAMAPPS/common/game/x.exe \r\n\
                   44 C:\\Steam\\steamapps\\common\\Game2\\y.exe\r\n\
                   0 C:\\Steam\\steamapps\\common\\Game\\z.exe\r\n";
        assert_eq!(
            windows_process_list_pids_in_folder(out, "C:\\Steam/steamapps/common/Game", &[])
                .unwrap(),
            vec![42, 43]
        );
    }
}
