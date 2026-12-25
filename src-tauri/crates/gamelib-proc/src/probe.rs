//! Independent process probes. "Alive" means the process exists AND is not a zombie: a killed
//! child whose parent has not reaped it still has a process-table entry (a reaper-less Linux
//! container never reaps orphans), so a bare `kill(pid, 0)` would call it alive forever.

/// `true` while `pid` exists and has not exited.
pub fn is_alive(pid: u32) -> bool {
    imp::is_alive(pid)
}

/// An opaque per-process start stamp, used to detect pid reuse before signalling a pid we do not
/// own a `Child` for. `None` where the platform offers no cheap stamp or the process is gone (on
/// Windows the creation time from `GetProcessTimes`, a FILETIME as a `u64`).
pub fn start_time(pid: u32) -> Option<u64> {
    imp::start_time(pid)
}

/// `true` while any non-zombie process has process group `pgid`. A group outlives its leader while
/// any member remains, so this is how a game tree is watched after the leader has gone. `false`
/// for `pgid <= 1` (those are never a group GameLib created) and, off unix, always.
pub fn group_alive(pgid: u32) -> bool {
    match i32::try_from(pgid) {
        Ok(p) if p > 1 => imp::group_alive(pgid),
        _ => false,
    }
}

/// The non-zombie members of process group `pgid`, in no particular order. A group outlives its
/// leader while any member remains, so this is how a game tree is enumerated after the leader has
/// gone (Pitfall 10: a Wine or CrossOver launcher exits about a second in and leaves the game in
/// its group). Empty for `pgid <= 1` (never a group GameLib created) and off unix. On unix systems
/// other than Linux and macOS no portable listing exists, so the answer is empty there (documented,
/// not an error): a caller that needs members must not depend on it.
pub fn group_pids(pgid: u32) -> Vec<u32> {
    match i32::try_from(pgid) {
        Ok(p) if p > 1 => imp::group_pids(pgid),
        _ => Vec::new(),
    }
}

/// The live pids whose program file lies strictly inside `folder`, in no particular order. `folder` is resolved
/// first and the comparison is by path component, so a sibling whose name only starts the same way is not inside.
/// Empty when `folder` cannot be resolved, and always empty off macOS: the one caller looks for the program of an
/// app bundle macOS started ([`crate::opened_app`]).
pub fn pids_running_inside(folder: &std::path::Path) -> Vec<u32> {
    #[cfg(target_os = "macos")]
    {
        let Ok(folder) = folder.canonicalize() else {
            return Vec::new();
        };
        imp::all_pids()
            .into_iter()
            .filter(|&pid| {
                imp::program_of(pid)
                    .is_some_and(|program| program != folder && program.starts_with(&folder))
            })
            .filter(|&pid| is_alive(pid))
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = folder;
        Vec::new()
    }
}

/// The process group id of `pid`, `None` when the process does not exist or the call fails (and
/// off unix, where there are no process groups).
pub fn pgid_of(pid: u32) -> Option<u32> {
    imp::pgid_of(pid)
}

/// Every live descendant of `pid` by the parent chain (children, their children and so on), in no particular order,
/// from one read of the process table. A launcher that starts the game through a framework (an `NSTask` on macOS) puts
/// it in another process group, so the group alone does not name it; the parent chain still does while the chain is
/// intact. Empty off unix and when the table cannot be read. The read is a short synchronous probe (`ps` with fixed
/// arguments and no shell), which is how this crate's callers keep probes off the spawners.
pub fn descendants(pid: u32) -> Vec<u32> {
    #[cfg(unix)]
    {
        for ps in ["/bin/ps", "/usr/bin/ps"] {
            let mut cmd = std::process::Command::new(ps);
            cmd.args(["-A", "-o", "pid=,ppid="])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            gamelib_core::child_env::scrub(&mut cmd, gamelib_core::child_env::EnvBase::Inherited);
            let output = cmd.output();
            if let Ok(output) = output {
                if output.status.success() {
                    return descendants_from_table(&String::from_utf8_lossy(&output.stdout), pid);
                }
            }
        }
        Vec::new()
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        Vec::new()
    }
}

/// The descendants of `root` in a `pid ppid` table (one pair per line, as `ps -o pid=,ppid=` prints it): a breadth-first
/// walk over the parent-to-child edges with a visited set, so any depth is followed and a cycle ends. Numbers only: a
/// line that does not parse as exactly two unsigned numbers is skipped. `root` itself is never in the answer.
pub fn descendants_from_table(table: &str, root: u32) -> Vec<u32> {
    let mut children: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for line in table.lines() {
        let mut words = line.split_whitespace();
        let (Some(pid), Some(ppid), None) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let (Ok(pid), Ok(ppid)) = (pid.parse::<u32>(), ppid.parse::<u32>()) else {
            continue;
        };
        children.entry(ppid).or_default().push(pid);
    }
    let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::from([root]);
    let mut found = Vec::new();
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(parent) = queue.pop_front() {
        for child in children.get(&parent).into_iter().flatten() {
            if seen.insert(*child) {
                found.push(*child);
                queue.push_back(*child);
            }
        }
    }
    found
}

/// The pid of the wineserver serving the Wine prefix directory `prefix`, `None` when none is (and off
/// unix). Wine keeps a prefix's server in `/tmp/.wine-<uid>/server-<dev>-<ino>`, named from the prefix
/// directory's device and inode, and the server holds a write lock on the `lock` file there for as long
/// as it lives. This asks the kernel who holds that lock, as `wineserver -k` does: it starts nothing and
/// signals nothing.
#[cfg(unix)]
pub fn wineserver_pid(prefix: &std::path::Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(prefix).ok()?;
    // SAFETY: getuid takes no arguments and cannot fail.
    let uid = unsafe { libc::getuid() };
    let dir = format!("/tmp/.wine-{uid}/server-{:x}-{:x}", meta.dev(), meta.ino());
    write_lock_holder(&std::path::Path::new(&dir).join("lock"))
}

#[cfg(not(unix))]
pub fn wineserver_pid(_prefix: &std::path::Path) -> Option<u32> {
    None
}

/// The pid of the process holding a write lock on the first byte of the file at `path`, `None` when
/// there is no such file or no such lock. A lock this process holds itself is not reported.
#[cfg(unix)]
fn write_lock_holder(path: &std::path::Path) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: `flock` is plain data and all-zero is a valid value.
    let mut query: libc::flock = unsafe { std::mem::zeroed() };
    query.l_type = libc::F_WRLCK as _;
    query.l_whence = libc::SEEK_SET as _;
    query.l_start = 0;
    query.l_len = 1;
    // SAFETY: `F_GETLK` reads and writes only the `flock` it is handed, and `file` stays open for the call.
    let answered = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &mut query) };
    if answered == -1 || query.l_type == libc::F_UNLCK as libc::c_short {
        return None;
    }
    u32::try_from(query.l_pid).ok().filter(|pid| *pid > 1)
}

/// Windows: the creation time of the process `handle` names, read through that handle so a caller
/// holding it can check a stamp and then act on the very same process.
#[cfg(windows)]
pub(crate) fn creation_time(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<u64> {
    imp::creation_time(handle)
}

/// Windows: whether the process `handle` names has exited, by a zero-timeout wait on it (`Some(true)`
/// signalled, `Some(false)` still running, `None` when the wait could not be made). The held-leader
/// walk in `kill_tree.rs` reads liveness through it.
#[cfg(windows)]
pub(crate) fn handle_exited(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<bool> {
    imp::handle_exited(handle)
}

#[cfg(target_os = "linux")]
mod imp {
    /// The part of `/proc/<pid>/stat` after the last ')' (the comm field may itself contain
    /// parentheses and spaces). Field 3 (state) is its first token.
    fn stat_after_comm(pid: u32) -> Option<String> {
        let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let i = s.rfind(')')?;
        Some(s[i + 1..].to_string())
    }

    pub fn is_alive(pid: u32) -> bool {
        match stat_after_comm(pid) {
            Some(rest) => !matches!(rest.trim_start().chars().next(), Some('Z') | Some('X')),
            None => false,
        }
    }

    pub fn start_time(pid: u32) -> Option<u64> {
        // Field 22 (starttime) is token 19 after the state field (field 3 is token 0).
        stat_after_comm(pid)?
            .split_whitespace()
            .nth(19)?
            .parse()
            .ok()
    }

    /// Field 5 (pgrp) is token 2 after the comm field (state is token 0, ppid token 1). Zombies
    /// (Z) and the dead (X) do not count: a killed member nobody has reaped yet is not alive.
    pub fn group_pids(pgid: u32) -> Vec<u32> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        let mut members: Vec<u32> = dir
            .flatten()
            .filter_map(|entry| {
                let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
                let rest = stat_after_comm(pid)?;
                let mut fields = rest.split_whitespace();
                let state = fields.next();
                let pgrp = fields.nth(1).and_then(|f| f.parse::<u32>().ok());
                (!matches!(state, Some("Z") | Some("X")) && pgrp == Some(pgid)).then_some(pid)
            })
            .collect();
        members.sort_unstable();
        members
    }

    pub fn group_alive(pgid: u32) -> bool {
        !group_pids(pgid).is_empty()
    }

    pub fn pgid_of(pid: u32) -> Option<u32> {
        let rest = stat_after_comm(pid)?;
        rest.split_whitespace().nth(2)?.parse().ok()
    }
}

#[cfg(target_os = "macos")]
mod imp {
    fn bsd_info(pid: u32) -> Option<libc::proc_bsdinfo> {
        // SAFETY: proc_bsdinfo is plain-old-data (all-zero is valid); proc_pidinfo writes at most
        // `size` bytes into it and returns the number of bytes written (<= 0 on failure).
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let n = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                &mut info as *mut libc::proc_bsdinfo as *mut libc::c_void,
                size,
            )
        };
        if n == size {
            Some(info)
        } else {
            None
        }
    }

    pub fn is_alive(pid: u32) -> bool {
        match bsd_info(pid) {
            Some(info) => info.pbi_status != libc::SZOMB,
            None => false,
        }
    }

    pub fn start_time(pid: u32) -> Option<u64> {
        let info = bsd_info(pid)?;
        Some(info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
    }

    /// `PROC_ALL_PIDS` and `PROC_PGRP_ONLY` from `<sys/proc_info.h>`, the `proc_listpids` selectors (the second
    /// takes a process group id as `typeinfo`); libc 0.2.186 exports neither.
    const PROC_ALL_PIDS: u32 = 1;
    const PROC_PGRP_ONLY: u32 = 2;

    /// The pids `proc_listpids` answers for one selector, zombies included.
    fn list_pids(selector: u32, typeinfo: u32) -> Vec<u32> {
        let unit = std::mem::size_of::<libc::c_int>();
        // SAFETY: a null buffer with size 0 only asks for the byte count `proc_listpids` needs.
        let needed = unsafe { libc::proc_listpids(selector, typeinfo, std::ptr::null_mut(), 0) };
        if needed <= 0 {
            return Vec::new();
        }
        // Headroom for processes forked between the two calls.
        let cap = needed as usize / unit + 8;
        let mut pids: Vec<libc::c_int> = vec![0; cap];
        // SAFETY: `pids` is `cap * unit` writable bytes and `proc_listpids` writes at most the
        // size it is given; it returns the number of bytes written (<= 0 on failure).
        let written = unsafe {
            libc::proc_listpids(
                selector,
                typeinfo,
                pids.as_mut_ptr() as *mut libc::c_void,
                (cap * unit) as libc::c_int,
            )
        };
        if written <= 0 {
            return Vec::new();
        }
        let count = (written as usize / unit).min(cap);
        pids[..count]
            .iter()
            .filter(|&&p| p > 0)
            .map(|&p| p as u32)
            .collect()
    }

    /// Lists the pids whose process group is `pgid` and keeps the ones that are not zombies.
    pub fn group_pids(pgid: u32) -> Vec<u32> {
        let mut members: Vec<u32> = list_pids(PROC_PGRP_ONLY, pgid)
            .into_iter()
            .filter(|&p| is_alive(p))
            .collect();
        members.sort_unstable();
        members
    }

    /// Every pid in the process table.
    pub fn all_pids() -> Vec<u32> {
        list_pids(PROC_ALL_PIDS, 0)
    }

    /// The resolved path of the program `pid` runs; `None` when the process is gone or is not ours to read.
    pub fn program_of(pid: u32) -> Option<std::path::PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: `path` is `path.len()` writable bytes and `proc_pidpath` writes at most the size it is
        // given; it returns the length of the path written (<= 0 on failure).
        let len = unsafe {
            libc::proc_pidpath(
                pid as libc::c_int,
                path.as_mut_ptr() as *mut libc::c_void,
                path.len() as u32,
            )
        };
        let len = usize::try_from(len).ok().filter(|&len| len > 0)?;
        path.truncate(len);
        Some(std::ffi::OsString::from_vec(path).into())
    }

    pub fn group_alive(pgid: u32) -> bool {
        !group_pids(pgid).is_empty()
    }

    pub fn pgid_of(pid: u32) -> Option<u32> {
        // SAFETY: getpgid takes a plain pid and returns -1 on error; no pointers.
        let r = unsafe { libc::getpgid(pid as libc::pid_t) };
        u32::try_from(r).ok()
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
mod imp {
    pub fn is_alive(pid: u32) -> bool {
        // SAFETY: signal 0 only probes existence; no pointers.
        let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    pub fn start_time(_pid: u32) -> Option<u64> {
        None
    }

    /// No portable listing of a group's members here: empty (see `probe::group_pids`).
    pub fn group_pids(_pgid: u32) -> Vec<u32> {
        Vec::new()
    }

    pub fn pgid_of(pid: u32) -> Option<u32> {
        // SAFETY: getpgid takes a plain pid and returns -1 on error; no pointers.
        let r = unsafe { libc::getpgid(pid as libc::pid_t) };
        u32::try_from(r).ok()
    }

    /// `kill(-pgid, 0)` probes the whole group; EPERM means it exists but is not ours to signal.
    /// A zombie cannot be told apart here, so this can over-report on a reaper-less system.
    pub fn group_alive(pgid: u32) -> bool {
        // SAFETY: signal 0 only probes existence; `pgid` was checked to be > 1 by the caller.
        let r = unsafe { libc::kill(-(pgid as libc::pid_t), 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{
        CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };

    /// `STILL_ACTIVE` as `GetExitCodeProcess` reports it. 259 is also a legal exit code, so a process
    /// that exited with it reads as running here: the zero-timeout wait ([`handle_exited`]) is
    /// preferred, and this read is only the fallback for a handle the wait could not be made on.
    const STILL_ACTIVE_CODE: u32 = 259;

    /// Whether the process `handle` names has exited, by a zero-timeout wait on it: `Some(true)`
    /// signalled (exited), `Some(false)` still running, `None` when the wait could not be made (a
    /// handle opened without `SYNCHRONIZE`, say). Unlike the exit-code read it cannot mistake a
    /// legal exit code of 259 for a running process.
    pub fn handle_exited(handle: HANDLE) -> Option<bool> {
        // SAFETY: `handle` is a valid handle supplied by the caller; a zero timeout never blocks.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => Some(true),
            WAIT_TIMEOUT => Some(false),
            _ => None,
        }
    }

    /// The old liveness read: the exit code answers `STILL_ACTIVE` while the process runs.
    fn exit_code_says_alive(handle: HANDLE) -> bool {
        let mut code: u32 = 0;
        // SAFETY: `handle` is a valid process handle and `code` outlives the call.
        let ok = unsafe { GetExitCodeProcess(handle, &mut code) };
        ok != 0 && code == STILL_ACTIVE_CODE
    }

    pub fn is_alive(pid: u32) -> bool {
        // SAFETY: OpenProcess takes plain values and returns null on failure; the handle is
        // closed below and never escapes this function.
        let h = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if !h.is_null() {
            let alive = match handle_exited(h) {
                Some(exited) => !exited,
                None => exit_code_says_alive(h),
            };
            // SAFETY: `h` was opened above and is closed exactly once.
            unsafe { CloseHandle(h) };
            return alive;
        }
        // A process that grants query but not synchronize rights: the exit-code read.
        // SAFETY: as above.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return false;
        }
        let alive = exit_code_says_alive(h);
        // SAFETY: `h` was opened above and is closed exactly once.
        unsafe { CloseHandle(h) };
        alive
    }

    pub fn start_time(pid: u32) -> Option<u64> {
        // SAFETY: OpenProcess takes plain values and returns null on failure; the handle is
        // closed below and never escapes this function.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return None;
        }
        let t = creation_time(h);
        // SAFETY: `h` was opened above and is closed exactly once.
        unsafe { CloseHandle(h) };
        t
    }

    /// The creation FILETIME of the process `handle` names (it needs query rights), 100 ns ticks
    /// since 1601 as one `u64`. `None` when the call fails.
    pub fn creation_time(handle: HANDLE) -> Option<u64> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: `handle` is a valid process handle supplied by the caller and the four
        // FILETIMEs outlive the call.
        let ok =
            unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) };
        (ok != 0)
            .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    /// Windows has no process groups; a game tree there is a Job (88.2-06).
    pub fn group_alive(_pgid: u32) -> bool {
        false
    }

    pub fn group_pids(_pgid: u32) -> Vec<u32> {
        Vec::new()
    }

    pub fn pgid_of(_pid: u32) -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn the_listing_of_a_folder_holds_what_runs_from_inside_it_only() {
        let exe = std::env::current_exe().expect("the test binary");
        let folder = exe.parent().expect("its folder");
        assert!(pids_running_inside(folder).contains(&std::process::id()));
        // The program itself is not inside itself.
        assert!(!pids_running_inside(&exe).contains(&std::process::id()));
        let empty =
            std::env::temp_dir().join(format!("gamelib-probe-empty-{}", std::process::id()));
        std::fs::create_dir_all(&empty).expect("an empty folder");
        let found = pids_running_inside(&empty);
        std::fs::remove_dir(&empty).expect("remove the empty folder");
        assert_eq!(found, Vec::<u32>::new());
    }

    #[test]
    fn the_table_walk_follows_any_depth_skips_bad_lines_and_survives_a_cycle() {
        let table =
            "  10   1\n 11 10\n  12 11 \n13 12\nnot a line\n14\n15 x\n16 10 extra\n20 99\n 21 20\n";
        let mut found = descendants_from_table(table, 10);
        found.sort();
        assert_eq!(found, [11, 12, 13]);
        // A cycle (a corrupt table) ends, and the root is never its own descendant.
        let mut cycle = descendants_from_table("2 1\n3 2\n1 3\n", 1);
        cycle.sort();
        assert_eq!(cycle, [2, 3]);
        assert!(descendants_from_table("", 5).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_live_table_names_a_child_this_test_started() {
        let home = gamelib_testutil::FakeHome::new("gamelib-proc-probe-");
        let mut cmd = std::process::Command::new("/bin/sleep");
        cmd.arg("30")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        home.apply(&mut cmd);
        let mut child = cmd.spawn().expect("spawn sleep");
        let found = descendants(std::process::id());
        let _ = child.kill();
        let _ = child.wait();
        assert!(found.contains(&child.id()), "{found:?}");
    }

    #[test]
    fn this_process_is_alive() {
        assert!(is_alive(std::process::id()));
    }

    #[test]
    fn a_reaped_child_is_not_alive() {
        #[cfg(unix)]
        let mut cmd = std::process::Command::new("/bin/sh");
        #[cfg(unix)]
        cmd.args(["-c", "exit 0"]);
        #[cfg(windows)]
        let mut cmd = std::process::Command::new("cmd");
        #[cfg(windows)]
        cmd.args(["/C", "exit 0"]);
        let mut child = cmd.spawn().expect("spawn");
        let pid = child.id();
        child.wait().expect("wait");
        assert!(!is_alive(pid));
    }

    #[test]
    fn group_alive_refuses_the_pgids_that_are_never_ours() {
        for bad in [0, 1, u32::MAX] {
            assert!(!group_alive(bad), "pgid {bad}");
        }
    }

    #[test]
    fn this_process_has_a_start_stamp_that_is_stable() {
        let pid = std::process::id();
        let first = start_time(pid);
        assert!(first.is_some_and(|t| t > 0), "own start stamp readable");
        assert_eq!(start_time(pid), first);
    }

    /// WR-07: 259 is `STILL_ACTIVE` as `GetExitCodeProcess` reports it, and also a legal exit code. A
    /// process that exited with it is over. The `Child` stays held so the pid cannot be recycled.
    #[cfg(windows)]
    #[test]
    fn an_exit_code_of_259_is_not_alive() {
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "exit 259"])
            .spawn()
            .expect("spawn");
        let pid = child.id();
        let status = child.wait().expect("wait");
        assert_eq!(status.code(), Some(259));
        assert!(
            !is_alive(pid),
            "a process that exited with 259 is not alive"
        );
    }

    #[test]
    fn group_pids_refuses_the_pgids_that_are_never_ours() {
        for bad in [0, 1, u32::MAX] {
            assert!(group_pids(bad).is_empty(), "pgid {bad}");
        }
    }

    /// The variable that turns [`hold_a_write_lock_for_the_parent`] into the other process of the test below.
    #[cfg(unix)]
    const LOCK_PATH_VAR: &str = "GAMELIB_PROC_TEST_LOCK_PATH";

    /// Not a test of its own: the child of the test below. It write-locks the named file as a wineserver
    /// locks its `lock`, says so, and holds the lock until its stdin closes.
    #[cfg(unix)]
    #[test]
    #[ignore = "run by a_write_lock_names_the_process_that_holds_it, as its child"]
    fn hold_a_write_lock_for_the_parent() {
        use std::io::{Read, Write};
        use std::os::unix::io::AsRawFd;
        let Ok(path) = std::env::var(LOCK_PATH_VAR) else {
            return;
        };
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open the lock file");
        // SAFETY: `flock` is plain data and all-zero is a valid value.
        let mut lock: libc::flock = unsafe { std::mem::zeroed() };
        lock.l_type = libc::F_WRLCK as _;
        lock.l_whence = libc::SEEK_SET as _;
        lock.l_len = 1;
        // SAFETY: `F_SETLK` reads only the `flock` it is handed, and `file` stays open for the call.
        let taken = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock) };
        assert_ne!(taken, -1, "the lock was not taken");
        let mut out = std::io::stderr();
        out.write_all(b"locked\n").expect("say so");
        out.flush().expect("flush");
        let mut rest = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut rest);
    }

    #[cfg(unix)]
    #[test]
    fn a_write_lock_names_the_process_that_holds_it() {
        use std::io::{BufRead, BufReader};
        let path = std::env::temp_dir().join(format!("gamelib-proc-lock-{}", std::process::id()));
        std::fs::write(&path, b"").expect("a lock file");
        assert_eq!(write_lock_holder(&path), None, "nobody holds it yet");

        let mut child = std::process::Command::new(std::env::current_exe().expect("this binary"))
            .args([
                "probe::tests::hold_a_write_lock_for_the_parent",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env(LOCK_PATH_VAR, &path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn the holder");
        let said = BufReader::new(child.stderr.take().expect("its stderr"))
            .lines()
            .map_while(Result::ok)
            .any(|line| line.contains("locked"));
        let held = write_lock_holder(&path);
        drop(child.stdin.take());
        let status = child.wait().expect("reap the holder");
        let after = write_lock_holder(&path);
        let _ = std::fs::remove_file(&path);

        assert!(said, "the holder never took the lock");
        assert_eq!(held, Some(child.id()));
        assert!(status.success());
        assert_eq!(after, None, "a lock goes with its process");
    }

    #[cfg(unix)]
    #[test]
    fn a_prefix_that_does_not_exist_has_no_wineserver() {
        assert_eq!(
            wineserver_pid(std::path::Path::new("/nonexistent/gamelib-proc-no-prefix")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn pgid_of_reads_this_processs_group_and_none_for_a_missing_pid() {
        // SAFETY: getpgrp takes no arguments and cannot fail.
        let own = unsafe { libc::getpgrp() } as u32;
        assert_eq!(pgid_of(std::process::id()), Some(own));
        assert!(
            group_pids(own).contains(&std::process::id()),
            "the test process is a member of its own group"
        );
        assert_eq!(pgid_of(u32::MAX), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_fresh_group_is_alive_and_a_killed_one_is_not() {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "sleep 30"])
            .process_group(0)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn /bin/sh");
        let pgid = child.id();
        assert!(group_alive(pgid), "a fresh group is alive");
        crate::kill_tree::kill_process_group(pgid as i32).expect("kill the group");
        // The killed leader is still a zombie until it is reaped, and a zombie is not alive.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while group_alive(pgid) {
            assert!(
                std::time::Instant::now() < deadline,
                "group still alive after SIGKILL"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        child.wait().expect("reap");
        assert!(!group_alive(pgid), "an empty group is not alive");
    }
}
