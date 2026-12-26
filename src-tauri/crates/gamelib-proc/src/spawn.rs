//! Spawn classes (D-15). A `Helper` is something GameLib runs for its own purposes and must clean
//! up on exit; a `Game` is the user's, and outlives GameLib.

use crate::children::{global, HelperGuard};
use crate::job::JobSlot;
use crate::probe;
use gamelib_core::child_env::{scrub, EnvBase};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnClass {
    /// Own process group (unix) or own kill-on-close Job (Windows); registered in the `ChildSet`.
    Helper,
    /// Own session on unix; never in a Job, never registered, never `kill_on_drop`.
    Game,
}

/// Spawns `cmd` as a `SpawnClass::Helper` and hands the child to the global `ChildSet`.
/// Returns its pid. The caller's stdio choices are kept; any pipe stays inside the registered
/// child.
pub fn spawn_helper(cmd: Command, label: &'static str) -> std::io::Result<u32> {
    spawn_helper_with_pipes(cmd, label).map(|(pid, _)| pid)
}

/// The caller's ends of a helper's stdio pipes (each `Some` only if the command asked for it).
#[derive(Debug, Default)]
pub struct HelperPipes {
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
}

/// As `spawn_helper`, but takes the child's piped stdin and stdout (if the caller asked for them)
/// before the child goes into the `ChildSet`, so the caller can talk to it. The pid is returned
/// only after the Windows Job assignment, so a helper can be told to start work (and spawn
/// grandchildren) once that has happened.
pub fn spawn_helper_with_pipes(
    mut cmd: Command,
    label: &'static str,
) -> std::io::Result<(u32, HelperPipes)> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // pgid == the child's own pid, so one group signal reaches the helper and every
        // descendant, and never the shell's own group.
        cmd.process_group(0);
    }
    // The AppImage's own environment is not the helper's (gamelib_core::child_env).
    scrub(&mut cmd, EnvBase::Inherited);
    let mut child = cmd.spawn()?;
    let pipes = HelperPipes {
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
    };
    // `JobSlot` is `()` off Windows, so on unix this binding is a unit value (clippy::let_unit_value)
    // by construction: the Windows build needs the Job taken from the child BEFORE the child moves
    // into the set, and the call must stay one shape on every OS.
    #[allow(clippy::let_unit_value)]
    let job = job_for(&child);
    let pid = global().register_owned(label, child, job);
    Ok((pid, pipes))
}

/// Windows: assigns the just-spawned helper to its own kill-on-close Job. Known limit: a
/// grandchild created before the assignment would escape; helpers are expected to spawn nothing
/// before they have been assigned. Elsewhere the process group set at spawn time does this job.
#[cfg(windows)]
fn job_for(child: &Child) -> JobSlot {
    use std::os::windows::io::AsRawHandle;
    crate::job::Job::create_for(child.as_raw_handle())
}

#[cfg(not(windows))]
fn job_for(_child: &Child) -> JobSlot {}

/// Windows: as `job_for`, for a tokio child (the raw handle is `None` once it has exited).
#[cfg(windows)]
fn tokio_job_for(child: &tokio::process::Child) -> JobSlot {
    child.raw_handle().and_then(crate::job::Job::create_for)
}

#[cfg(not(windows))]
fn tokio_job_for(_child: &tokio::process::Child) -> JobSlot {}

/// Spawns a tokio `cmd` as a `SpawnClass::Helper`: own process group (unix) or own kill-on-close
/// Job (Windows), `kill_on_drop(true)`, and the pid registered in the global `ChildSet` WITHOUT
/// owning the child. Move the returned `HelperGuard` into the same future or task as the child,
/// so the pid is unregistered exactly when the child is gone.
///
/// `kill_on_drop` kills the leader only; the exit path's `ChildSet::terminate_all` is what reaches
/// its descendants.
pub fn spawn_helper_tokio(
    cmd: &mut tokio::process::Command,
    label: &'static str,
) -> std::io::Result<(tokio::process::Child, HelperGuard)> {
    spawn_helper_tokio_based(cmd, label, EnvBase::Inherited)
}

/// As `spawn_helper_tokio`, for a command that was cleared (`env_clear`) by its caller: say so with
/// [`EnvBase::Cleared`], so the AppImage's variables are not added back to it.
pub fn spawn_helper_tokio_based(
    cmd: &mut tokio::process::Command,
    label: &'static str,
    base: EnvBase,
) -> std::io::Result<(tokio::process::Child, HelperGuard)> {
    #[cfg(unix)]
    cmd.process_group(0);
    cmd.kill_on_drop(true);
    scrub(cmd.as_std_mut(), base);
    let child = cmd.spawn()?;
    let pid = child
        .id()
        .ok_or_else(|| std::io::Error::other("helper exited before it could be registered"))?;
    // `JobSlot` is `()` off Windows, so on unix this argument is a unit value (clippy::unit_arg); a
    // `let` binding instead trips clippy::let_unit_value. The Job must be taken from the child before
    // `child` moves into the return tuple, and the call stays one shape on every OS.
    #[allow(clippy::unit_arg)]
    global().register_pid(label, pid, tokio_job_for(&child));
    Ok((child, HelperGuard::new(pid)))
}

/// How one command of `run_exit_helpers` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitHelperEnd {
    /// The leader ended by itself: its exit code, `None` when a signal ended it.
    Exited(Option<i32>),
    /// Still running when the poll deadline passed; it and its whole group were ended.
    Overran,
    /// The command could not be started.
    SpawnFailed,
}

/// One command's answer from `run_exit_helpers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitHelperRun {
    /// `None` when the command could not be started.
    pub pid: Option<u32>,
    pub end: ExitHelperEnd,
}

/// Runs short `SpawnClass::Helper` commands from inside an exit drain, concurrently, and answers
/// each one's end in input order. This is exit work: it never reads the shutdown token, because its
/// caller is a drain, which runs after the token is cancelled, and `bound` is that drain's share of
/// the one exit budget. `ProcSpec` runs through `SpecProcRunner` are refused once the token is
/// cancelled ("a run asked for after the exit began is not started"), which is why this exists.
///
/// The call holds a `gamelib_core::shutdown::global()` registrant named `label` until it returns,
/// so an overrun is named in `still running at exit deadline`. Each command gets null stdio, its
/// own process group (unix) or kill-on-close Job (Windows), and a `ChildSet` entry under `label`,
/// so the exit's children stage and the unix reaper still reach it if the caller is abandoned. A
/// command still running when the poll deadline passes (`bound` less a grace of `bound / 5`, at
/// most 200 ms) is ended through `ChildSet::terminate_one` (its whole group, then a kill) and
/// answered `Overran`; nothing of the call stays registered afterwards.
///
/// The commands are the caller's; no shell is run here.
pub fn run_exit_helpers(
    cmds: Vec<Command>,
    label: &'static str,
    bound: Duration,
) -> Vec<ExitHelperRun> {
    use crate::children;
    // Held for the whole call, first: the drain that is waiting on this call names it if it overruns.
    let _held = gamelib_core::shutdown::global().register(label);
    let started = Instant::now();
    let grace = (bound / 5).min(Duration::from_millis(200));
    let poll_deadline = started + bound.saturating_sub(grace);

    // A started command reads `Overran` until it is seen to exit: that is what it is if the poll ends first.
    let mut answers: Vec<ExitHelperRun> = Vec::with_capacity(cmds.len());
    // (input index, pid, child) of every command still running.
    let mut live: Vec<(usize, u32, Child)> = Vec::new();
    for (index, mut cmd) in cmds.into_iter().enumerate() {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        scrub(&mut cmd, EnvBase::Inherited);
        match cmd.spawn() {
            Ok(child) => {
                let pid = child.id();
                // `JobSlot` is `()` off Windows (clippy::let_unit_value); the Job is taken before
                // the child is parked, as in `spawn_helper_with_pipes`.
                #[allow(clippy::let_unit_value)]
                let job = job_for(&child);
                children::global().register_pid(label, pid, job);
                answers.push(ExitHelperRun {
                    pid: Some(pid),
                    end: ExitHelperEnd::Overran,
                });
                live.push((index, pid, child));
            }
            Err(err) => {
                crate::diag::diag(&format!("exit helper '{label}': spawn failed: {err}"));
                answers.push(ExitHelperRun {
                    pid: None,
                    end: ExitHelperEnd::SpawnFailed,
                });
            }
        }
    }

    while !live.is_empty() {
        live.retain_mut(|(index, pid, child)| match child.try_wait() {
            Ok(Some(status)) => {
                // Reaped by `try_wait`; the entry goes with it.
                children::global().unregister(*pid);
                answers[*index].end = ExitHelperEnd::Exited(status.code());
                false
            }
            Ok(None) => true,
            Err(err) => {
                crate::diag::diag(&format!("exit helper '{label}': try_wait failed: {err}"));
                true
            }
        });
        if live.is_empty() || Instant::now() >= poll_deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    for (_, pid, mut child) in live {
        children::global().terminate_one(pid, grace);
        // The group is gone; reap the leader. A leader that is somehow still there gets one direct
        // kill (not a signal sent by pid) so the wait below cannot outlast the bound.
        if !matches!(child.try_wait(), Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
        // `terminate_one` answered false if something else already took the entry; either way the
        // pid must not stay registered.
        children::global().unregister(pid);
    }

    answers
}

/// Spawns `cmd` as a `SpawnClass::Game`: the user's process, which outlives GameLib.
///
/// stdin is null; stdout and stderr go to null, or are appended to `log`. Never a pipe back to
/// GameLib: a game holding the read end of a pipe whose writer died can take SIGPIPE (Pitfall 5).
/// On unix the child starts its own session (`setsid`), so neither a group signal aimed at
/// GameLib nor the closing of GameLib's terminal reaches it. It is never put in a Job, never
/// registered in the `ChildSet` and never `kill_on_drop`.
pub fn spawn_game(cmd: Command, log: Option<&Path>) -> std::io::Result<Child> {
    spawn_game_based(cmd, log, EnvBase::Inherited)
}

/// As `spawn_game`, for a command whose caller cleared the environment (`env_clear`) and then set
/// all of it: say so with [`EnvBase::Cleared`].
pub fn spawn_game_based(
    mut cmd: Command,
    log: Option<&Path>,
    base: EnvBase,
) -> std::io::Result<Child> {
    prepare_game(&mut cmd, log, base)?;
    cmd.spawn()
}

/// Starts the first of `cmds` that spawns, as a `SpawnClass::Game` (own session, null stdio, not
/// registered: a browser or a Steam client started this way outlives GameLib), and reaps it on a
/// detached thread that holds no registrant. Only a command that cannot be started (a missing
/// program) moves on to the next; one that starts and then fails does not. The error is the last
/// spawn error, or "no command to start" for an empty list. The environment is cleaned as for any
/// game (`gamelib_core::child_env`), which is the point: the system opener and what it starts must
/// not inherit the AppImage's variables.
pub fn spawn_first_detached(cmds: Vec<Command>) -> std::io::Result<()> {
    let mut last = std::io::Error::other("no command to start");
    for cmd in cmds {
        match spawn_game(cmd, None) {
            Ok(mut child) => {
                // If the thread cannot start, the child is reaped when GameLib exits.
                let _ = std::thread::Builder::new()
                    .name("opener-reap".into())
                    .spawn(move || {
                        let _ = child.wait();
                    });
                return Ok(());
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The stdio, environment and session setup every `SpawnClass::Game` spawn shares.
fn prepare_game(cmd: &mut Command, log: Option<&Path>, base: EnvBase) -> std::io::Result<()> {
    // Values the game's own settings put on the command stay; the AppImage's do not.
    scrub(cmd, base);
    cmd.stdin(Stdio::null());
    match log {
        Some(path) => {
            let out = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?;
            let err = out.try_clone()?;
            cmd.stdout(Stdio::from(out)).stderr(Stdio::from(err));
        }
        None => {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: the closure runs between fork and exec and calls only `setsid` (async-signal-
        // safe) and `last_os_error` (reads errno); it allocates nothing.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    Ok(())
}

/// Windows: spawns the game outside GameLib's own Job, so a Job that kills on close (one GameLib
/// was started in) cannot take the game with it. When that Job forbids breakaway the spawn is
/// refused with access denied, and the game is created plainly instead, inside the parent's Job.
/// `hide_console` starts it without a console window. This replaces any creation flags the caller
/// set on `cmd`.
#[cfg(windows)]
fn spawn_outside_parent_job(cmd: &mut Command, hide_console: bool) -> std::io::Result<Child> {
    use crate::spec::creation_flags;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;

    cmd.creation_flags(creation_flags(CREATE_BREAKAWAY_FROM_JOB, hide_console));
    match cmd.spawn() {
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            crate::diag::diag("game spawn: breakaway refused; created inside the parent's job");
            cmd.creation_flags(creation_flags(0, hide_console));
            cmd.spawn()
        }
        other => other,
    }
}

#[cfg(not(windows))]
fn spawn_outside_parent_job(cmd: &mut Command, _hide_console: bool) -> std::io::Result<Child> {
    cmd.spawn()
}

/// A running `SpawnClass::Game` child that GameLib can later prove is the same process.
///
/// Built by `spawn_game_tracked`, which sets the game up as `spawn_game` does: own session on unix,
/// never in the `ChildSet`, never `kill_on_drop`, and no pipe to the game. On Windows the game is
/// created outside GameLib's Job and put in its own named Game Job, which does not kill on close.
/// Dropping the handle does not touch the game.
#[derive(Debug)]
pub struct GameHandle {
    child: Child,
    /// The game leader's pid; on unix also its process group id (it is its own session leader).
    pub pid: u32,
    /// `probe::start_time(pid)` read right after the spawn: what a later pid-only kill checks
    /// before it signals anything. `None` for a game that had already exited by the time it was
    /// read (and, on macOS, for an exited leader that is still a zombie).
    pub stamp: Option<u64>,
    /// Windows: the game's named Game Job, `None` when it could not be created (the kill is then
    /// leader-only). Nothing on unix, where the group is the tree.
    #[cfg(windows)]
    job: Option<crate::job::GameJob>,
}

/// As `spawn_game`, returning a `GameHandle` that carries the leader's pid and start stamp.
///
/// Windows: the game is created with `CREATE_BREAKAWAY_FROM_JOB` (plainly when the parent's Job
/// refuses that), then put in the Job `Local\GameLib-Game-<pid>-<stamp>`, created without
/// kill-on-close. A descendant the game creates before the assignment is not in the Job.
pub fn spawn_game_tracked(cmd: Command, log: Option<&Path>) -> std::io::Result<GameHandle> {
    spawn_game_tracked_based(cmd, log, EnvBase::Inherited)
}

/// As `spawn_game_tracked`, for a command whose caller cleared the environment (`env_clear`) and
/// then set all of it: say so with [`EnvBase::Cleared`].
pub fn spawn_game_tracked_based(
    cmd: Command,
    log: Option<&Path>,
    base: EnvBase,
) -> std::io::Result<GameHandle> {
    spawn_game_tracked_console(cmd, log, base, false)
}

/// As `spawn_game_tracked_based`; `hide_console` starts the program without a console window on
/// Windows (`CREATE_NO_WINDOW`) and does nothing elsewhere. A console program it starts then has no
/// window either; a GUI program is not affected.
pub fn spawn_game_tracked_console(
    mut cmd: Command,
    log: Option<&Path>,
    base: EnvBase,
    hide_console: bool,
) -> std::io::Result<GameHandle> {
    prepare_game(&mut cmd, log, base)?;
    let child = spawn_outside_parent_job(&mut cmd, hide_console)?;
    let pid = child.id();
    let stamp = probe::start_time(pid);
    #[cfg(windows)]
    let job = {
        use std::os::windows::io::AsRawHandle;
        match stamp {
            Some(stamp) => crate::job::GameJob::create_for(child.as_raw_handle(), pid, stamp),
            None => {
                crate::diag::diag("game job: no start stamp for the game; leader-only kill");
                None
            }
        }
    };
    Ok(GameHandle {
        child,
        pid,
        stamp,
        #[cfg(windows)]
        job,
    })
}

impl GameHandle {
    /// Blocks until the leader has exited WITHOUT reaping it (unix: `waitid` with `WNOWAIT`), so
    /// the leader stays a zombie and its pid, and so its process group id, cannot be recycled
    /// while the handle can still signal the group. The handle never needs a stamp read for that:
    /// it owns the unreaped leader. (Measured: Linux's `start_time` still reads the zombie, macOS's
    /// `proc_pidinfo` does not, so a pid-only kill of a game whose leader has exited answers
    /// `Gone` there.) Retried on EINTR. Off unix there is no pid recycling to guard against while
    /// the handle is held, and this is a plain `wait`.
    pub fn wait_leader_exit(&mut self) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            loop {
                // SAFETY: an all-zero `siginfo_t` is valid; `waitid` fills it in for a child of
                // this process, and `WNOWAIT` leaves that child's exit status to be reaped later.
                let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
                let r = unsafe {
                    libc::waitid(
                        libc::P_PID,
                        self.pid as libc::id_t,
                        &mut info,
                        libc::WEXITED | libc::WNOWAIT,
                    )
                };
                if r == 0 {
                    return Ok(());
                }
                let err = std::io::Error::last_os_error();
                if err.kind() != std::io::ErrorKind::Interrupted {
                    return Err(err);
                }
            }
        }
        #[cfg(not(unix))]
        {
            self.child.wait().map(|_| ())
        }
    }

    /// Whether any process of the game's tree is still running. Unix: any member of the leader's
    /// own session and group; the leader's zombie does not count, so this is the answer after the
    /// leader has exited. Windows: the Game Job's active process count, or the leader's liveness
    /// when the game has no Job.
    pub fn group_alive(&self) -> bool {
        #[cfg(unix)]
        {
            probe::group_alive(self.pid)
        }
        #[cfg(windows)]
        {
            match self.job.as_ref().and_then(|job| job.active_processes()) {
                Some(active) => active > 0,
                // No Job (or no answer from it): the handle's open process handle pins the pid, so
                // the leader's liveness is the best that can be said.
                None => probe::is_alive(self.pid),
            }
        }
    }

    /// Ends the whole game tree through this handle, polling `group_alive` up to `grace`. Unix: SIGTERM to the
    /// group, SIGKILL if members remain after `grace`, then what descends from the leader outside its group (a
    /// launcher that starts the game in a process group of its own, Balrum's `/bin/sh` script) is ended too, each
    /// proven by pid and start stamp again before every signal (`kill_tree::end_game_tree`, shared with
    /// `kill_game_tree`). No stamp of the leader is read, because the handle owns the leader and, unless it was
    /// reaped, its pid cannot have been recycled (see `wait_leader_exit`), so the descendants read from it are its
    /// own; a process that does not descend from it is never signalled. Windows: there is no graceful signal, so
    /// the Game Job is terminated outright (the leader alone through `Child::kill` when the game has no Job) and
    /// `grace` only bounds the wait for the tree to end. `Gone` when the tree is already gone.
    pub fn kill_tree(&mut self, grace: std::time::Duration) -> crate::kill_tree::KillOutcome {
        #[cfg(unix)]
        {
            match i32::try_from(self.pid) {
                Ok(pgid) => crate::kill_tree::end_game_tree(self.pid, pgid, grace),
                Err(_) => crate::kill_tree::KillOutcome::Gone,
            }
        }
        #[cfg(windows)]
        {
            if !self.group_alive() {
                return crate::kill_tree::KillOutcome::Gone;
            }
            let jobbed = self.job.as_ref().is_some_and(|job| job.terminate());
            if !jobbed {
                if let Err(e) = self.child.kill() {
                    crate::diag::diag(&format!("game leader: Child::kill failed: {e}"));
                }
            }
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline && self.group_alive() {
                std::thread::sleep(Duration::from_millis(20));
            }
            crate::kill_tree::KillOutcome::Killed
        }
    }

    /// Reaps the leader. Call it only after the game's tree is gone (`group_alive()` false): on
    /// unix, until the leader is reaped its pid, and so its pgid, cannot be recycled. On Windows
    /// this drops the handle's hold on the process.
    pub fn reap(mut self) -> std::io::Result<()> {
        self.child.wait().map(|_| ())
    }

    /// As `reap`, answering the leader's exit status, through a borrow so a handle shared with a
    /// registry can be reaped where it sits. Blocks until the leader has exited: call it only after
    /// the leader is known to be gone (`probe::is_alive(pid)` false), when it returns at once.
    pub fn reap_status(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait()
    }
}

#[cfg(all(test, unix))]
mod first_detached_tests {
    use super::*;

    fn wait_for(path: &Path) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if path.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn spawn_first_detached_skips_a_missing_program_and_starts_the_next() {
        let dir = gamelib_testutil::FakeHome::new("gamelib-first-detached-");
        let marker = dir.root().join("started");
        let mut ok = Command::new("/bin/sh");
        ok.arg("-c")
            .arg("echo started > \"$1\"")
            .arg("sh")
            .arg(&marker);
        let cmds = vec![Command::new("gamelib-no-such-opener-program"), ok];
        spawn_first_detached(cmds).expect("the second command starts");
        assert!(wait_for(&marker), "the second command ran");
    }

    #[test]
    fn spawn_first_detached_does_not_start_a_later_command_after_one_started() {
        let dir = gamelib_testutil::FakeHome::new("gamelib-first-detached-");
        let (a, b) = (dir.root().join("a"), dir.root().join("b"));
        let touch = |p: &Path| {
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg("echo x > \"$1\"").arg("sh").arg(p);
            c
        };
        spawn_first_detached(vec![touch(&a), touch(&b)]).expect("starts");
        assert!(wait_for(&a));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!b.exists(), "only the first command that starts is run");
    }

    #[test]
    fn spawn_first_detached_reports_the_last_error_when_none_starts_and_for_an_empty_list() {
        let err = spawn_first_detached(vec![
            Command::new("gamelib-no-such-opener-a"),
            Command::new("gamelib-no-such-opener-b"),
        ])
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert!(spawn_first_detached(Vec::new()).is_err());
    }
}
