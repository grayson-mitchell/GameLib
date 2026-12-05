// The Unix single-instance guard: a socket file in the `0700` application-support directory,
// decided by connect-first, bind-second under a short start lock (quick 261203-7g1).
//
// Self-contained on purpose: std, `libc` and the `shell_eprintln!` macro only, with no
// `use super::*` outside the test module. That is what lets a scratch crate compile this exact
// file for the Linux and macOS targets from a Windows machine (cross-target clippy), since the
// whole shell crate needs GTK and a C cross-compiler.

use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a cold start waits for another cold start's connect-remove-bind sequence. That
/// sequence takes well under a millisecond, so 2 s means the holder is stuck. Boot work must be
/// bounded (the Rust shutdown contract, rule 4), and a timeout falls back to the pre-lock
/// behaviour rather than refusing to start.
const START_LOCK_WAIT: Duration = Duration::from_secs(2);

/// How often a waiting cold start retries the lock. `flock` is only ever called with `LOCK_NB`,
/// because a blocking call has no deadline.
const START_LOCK_POLL: Duration = Duration::from_millis(10);

/// Outcome of a single-instance acquisition attempt. `Primary` holds the bound listener the
/// accept loop in `main()`'s `.setup()` closure will service; `PrimaryWithoutListener` behaves
/// identically to a primary process (spawns the sidecar, opens the window) but has no socket
/// to accept connections on -- the FAIL-OPEN path (T-34.5-G6-24) for every recoverable
/// failure: no resolvable home directory, a directory-creation failure, or a bind failure.
/// `Secondary` means another instance is already alive and listening.
pub(crate) enum SingleInstanceRole {
    Primary(UnixListener),
    PrimaryWithoutListener,
    Secondary,
}

/// An exclusive `flock` on the lock file that sits beside the socket (`gamelib-single-instance.lock`
/// in production). It serialises the connect, remove and bind sequence of two simultaneous cold
/// starts: without it both can fail the first connect, and the second one then unlinks the socket
/// the first one just bound, so two full instances run over one profile.
///
/// The lock file is never deleted. Removing it would let one process lock the old inode while
/// another locks a new file of the same name, and both would think they hold the lock.
///
/// Release is an explicit `LOCK_UN`, not only a close. A `flock` belongs to the open file
/// description, so a descriptor that a child process inherited (or that was duplicated) would
/// keep the lock held after this process closed its own copy. The std `File` opens with
/// close-on-exec, which stops an `exec`ed child from inheriting it, but the unlock does not rely
/// on that.
struct StartLock {
    file: std::fs::File,
}

impl StartLock {
    /// Takes the lock, polling with `LOCK_NB` until `wait` has passed. Returns `TimedOut` when
    /// the lock stayed held for the whole wait. Any error other than "held" (the file cannot be
    /// opened, the filesystem has no `flock`) is returned at once: waiting would not help.
    fn acquire(path: &Path, wait: Duration) -> io::Result<StartLock> {
        // Write access is needed for an exclusive lock on NFS. `truncate(false)` is explicit:
        // the file is empty and stays so, and an existing one is never emptied.
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        let deadline = Instant::now() + wait;
        loop {
            // SAFETY: `file` owns a valid open descriptor for the whole call. `flock` only reads
            // the descriptor and the flag word, and writes nothing through any pointer.
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                return Ok(StartLock { file });
            }
            let err = io::Error::last_os_error();
            if !start_lock_error_is_retryable(&err) {
                return Err(err);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the single-instance start lock stayed held",
                ));
            }
            std::thread::sleep(START_LOCK_POLL);
        }
    }
}

impl Drop for StartLock {
    fn drop(&mut self) {
        // SAFETY: `self.file` still owns a valid open descriptor here (the field drops after
        // this body). `LOCK_UN` releases this open file description's lock whether or not a
        // duplicate of the descriptor is still open elsewhere.
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// True for the two errors that mean "try again": the lock is held by someone else
/// (`EWOULDBLOCK`) or the call was interrupted (`EINTR`). Everything else, such as `ENOLCK`,
/// `EOPNOTSUPP`, `ENOSYS` or `EBADF`, means the lock cannot be had at all on this filesystem.
fn start_lock_error_is_retryable(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

/// Acquires this process's single-instance role at `socket_path`. Connect-first, bind-second:
/// a successful `UnixStream::connect` means another instance is alive and listening, so this
/// process is `Secondary`. Any connect failure -- including a stale socket left behind by a
/// crashed instance, which fails with `ConnectionRefused` -- removes the old socket file
/// (best-effort; its own result is not load-bearing, since either the file existed and is now
/// gone, or it never existed) and attempts to bind fresh.
///
/// START LOCK (quick 261203-7g1): the first connect runs without any lock, so a second launch
/// against a running GameLib never waits for one. Only a cold start continues: it takes an
/// exclusive `flock` on the sibling `.lock` file, connects again (another cold start may have
/// won while this one waited), then removes, binds and tightens the socket, and releases the
/// lock. The lock is held only until `bind` returns (std's `bind` also listens), never for the
/// process lifetime: a lifetime lock could be kept alive by a child that inherited the
/// descriptor and outlived GameLib, which would make GameLib unlaunchable. The wait is bounded
/// at 2 s. When the lock cannot be had (timeout, an unopenable file, a filesystem without
/// `flock`) one WARN is logged and the sequence runs without it, which is exactly the
/// pre-lock behaviour, so the fallback is never worse than before.
///
/// FAIL OPEN, NEVER FAIL CLOSED (T-34.5-G6-24): a bind failure returns
/// `PrimaryWithoutListener`, never an error -- a guard that cannot acquire its socket must
/// never make the app unlaunchable. On a successful bind, the socket file's permissions are
/// tightened to `0600` (best-effort; a chmod failure is logged and the guard proceeds anyway
/// -- the real enforcement of T-34.5-G6-20 is the `0700` parent directory the caller creates
/// before this function ever runs, not this belt-and-braces call).
pub(crate) fn acquire_single_instance(socket_path: &Path) -> SingleInstanceRole {
    acquire_with(socket_path, START_LOCK_WAIT, &|| {})
}

/// `acquire_single_instance` with the lock wait and a hook injected. `before_bind` runs after the
/// second connect and before the remove, and exists only so a test can hold two cold starts
/// between "both saw no listener" and "one of them binds". Production passes a no-op.
fn acquire_with(
    socket_path: &Path,
    lock_wait: Duration,
    before_bind: &dyn Fn(),
) -> SingleInstanceRole {
    if UnixStream::connect(socket_path).is_ok() {
        return SingleInstanceRole::Secondary;
    }

    // Held until this function returns. A bare `_` would drop it at once.
    let _start_lock = match StartLock::acquire(&socket_path.with_extension("lock"), lock_wait) {
        Ok(lock) => Some(lock),
        Err(e) => {
            shell_eprintln!(
                "[shell] WARN: single-instance start lock unavailable ({e}) -- continuing without it (fail-open, T-34.5-G6-24)"
            );
            None
        }
    };

    if UnixStream::connect(socket_path).is_ok() {
        return SingleInstanceRole::Secondary;
    }

    before_bind();

    let _ = std::fs::remove_file(socket_path);

    match UnixListener::bind(socket_path) {
        Ok(listener) => {
            if let Err(e) =
                std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))
            {
                shell_eprintln!(
                    "[shell] WARN: failed to set single-instance socket permissions to 0600: {e}"
                );
            }
            SingleInstanceRole::Primary(listener)
        }
        Err(e) => {
            shell_eprintln!(
                "[shell] WARN: single-instance socket bind failed ({e}) -- continuing as primary without a listener (fail-open, T-34.5-G6-24)"
            );
            SingleInstanceRole::PrimaryWithoutListener
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Barrier};

    const LINK: &str = "gamelib://launch?appName=22000&runner=steam";

    /// Two cold starts begin together on a barrier. Each `before_bind` entry is counted and held
    /// until a second entry arrives or `meet_for` passes: the todo's barrier between connect and
    /// bind. Returns both roles and how many threads reached the bind.
    fn race(
        sock: &Path,
        lock_wait: Duration,
        meet_for: Duration,
    ) -> (Vec<SingleInstanceRole>, usize) {
        let barrier = Barrier::new(2);
        let entered = AtomicUsize::new(0);
        let hook = || {
            entered.fetch_add(1, Ordering::SeqCst);
            let until = Instant::now() + meet_for;
            while entered.load(Ordering::SeqCst) < 2 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let roles = std::thread::scope(|s| {
            let a = s.spawn(|| {
                barrier.wait();
                acquire_with(sock, lock_wait, &hook)
            });
            let b = s.spawn(|| {
                barrier.wait();
                acquire_with(sock, lock_wait, &hook)
            });
            vec![a.join().unwrap(), b.join().unwrap()]
        });
        (roles, entered.load(Ordering::SeqCst))
    }

    fn secondaries(roles: &[SingleInstanceRole]) -> usize {
        roles
            .iter()
            .filter(|r| matches!(r, SingleInstanceRole::Secondary))
            .count()
    }

    /// Reads a winner's listener the way the real accept loop does: a capped reader, one line,
    /// an empty or failed connection skipped. Sends the first real line it sees.
    fn read_like_the_accept_loop(listener: UnixListener) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else { continue };
                let mut reader = BufReader::new(stream.take(4096));
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => continue,
                    Ok(_) => {}
                }
                let _ = tx.send(line.trim().to_string());
                return;
            }
        });
        rx
    }

    fn check_two_cold_starts_give_one_primary(stale: bool) {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        if stale {
            // Bound, then dropped: the file stays on disk and refuses connections.
            drop(UnixListener::bind(&sock).expect("bind the stale socket"));
            assert!(sock.exists());
        }
        let (roles, entered) = race(&sock, Duration::from_secs(30), Duration::from_millis(300));
        assert_eq!(entered, 1, "only one cold start may reach the bind");
        assert_eq!(secondaries(&roles), 1);
        let winner = roles
            .into_iter()
            .find_map(|r| match r {
                SingleInstanceRole::Primary(l) => Some(l),
                _ => None,
            })
            .expect("exactly one Primary");

        // The loser's deep link is written before the winner has started accepting.
        let mut loser = UnixStream::connect(&sock).expect("the loser connects");
        writeln!(loser, "{LINK}").unwrap();
        drop(loser);
        let rx = read_like_the_accept_loop(winner);
        let got = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the winner reads the loser's link");
        assert_eq!(got, LINK);
    }

    #[test]
    fn two_cold_starts_give_one_primary_and_the_loser_reaches_it() {
        check_two_cold_starts_give_one_primary(false);
        check_two_cold_starts_give_one_primary(true);
    }

    #[test]
    fn without_the_lock_both_cold_starts_reach_the_bind() {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        // A directory where the lock file should be: the lock cannot be opened, so the guard
        // fails open and the two cold starts race exactly as they did before the lock.
        std::fs::create_dir(sock.with_extension("lock")).unwrap();
        let (roles, entered) = race(&sock, Duration::from_secs(30), Duration::from_secs(10));
        assert_eq!(entered, 2, "without the lock both reach the bind");
        assert_eq!(secondaries(&roles), 0);
    }

    #[test]
    fn a_stuck_lock_holder_delays_a_cold_start_only_until_the_deadline() {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        let _held = StartLock::acquire(&sock.with_extension("lock"), Duration::ZERO)
            .expect("the test takes the lock");
        let started = Instant::now();
        let role = acquire_with(&sock, Duration::from_millis(200), &|| {});
        let took = started.elapsed();
        assert!(matches!(role, SingleInstanceRole::Primary(_)));
        assert!(took >= Duration::from_millis(200), "waited only {took:?}");
        assert!(took < Duration::from_secs(10), "waited {took:?}");
    }

    #[test]
    fn a_running_instance_is_found_without_waiting_for_the_lock() {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        let _running = UnixListener::bind(&sock).unwrap();
        let _held = StartLock::acquire(&sock.with_extension("lock"), Duration::ZERO)
            .expect("the test takes the lock");
        let started = Instant::now();
        let role = acquire_with(&sock, Duration::from_secs(60), &|| {});
        assert!(matches!(role, SingleInstanceRole::Secondary));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn an_inherited_descriptor_does_not_keep_the_lock() {
        let home = FakeHome::new("si-");
        let lock_path = home.root().join("s.lock");
        let lock = StartLock::acquire(&lock_path, Duration::ZERO).unwrap();
        // A duplicate shares the open file description, as a forked child's descriptor does.
        let inherited = lock.file.try_clone().unwrap();
        drop(lock);
        let again = StartLock::acquire(&lock_path, Duration::ZERO);
        assert!(again.is_ok(), "the lock stayed held by the duplicate");
        drop(inherited);
    }

    #[test]
    fn a_bind_failure_is_still_a_primary_without_a_listener() {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        // A non-empty directory: the connect, the remove and the bind all fail.
        std::fs::create_dir(&sock).unwrap();
        std::fs::write(sock.join("keep"), b"x").unwrap();
        let role = acquire_with(&sock, Duration::from_secs(5), &|| {});
        assert!(matches!(role, SingleInstanceRole::PrimaryWithoutListener));
        assert!(
            StartLock::acquire(&sock.with_extension("lock"), Duration::ZERO).is_ok(),
            "the lock must be free again"
        );
    }

    #[test]
    fn the_lock_is_released_and_its_file_stays() {
        let home = FakeHome::new("si-");
        let sock = home.root().join("s.sock");
        let role = acquire_with(&sock, Duration::from_secs(5), &|| {});
        assert!(matches!(role, SingleInstanceRole::Primary(_)));
        let lock_path = sock.with_extension("lock");
        assert!(StartLock::acquire(&lock_path, Duration::ZERO).is_ok());
        let mode = std::fs::metadata(&lock_path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(role);
    }

    #[test]
    fn only_a_held_lock_is_worth_waiting_for() {
        let retry = |code: i32| start_lock_error_is_retryable(&io::Error::from_raw_os_error(code));
        assert!(retry(libc::EWOULDBLOCK));
        assert!(retry(libc::EINTR));
        assert!(!retry(libc::ENOLCK));
        assert!(!retry(libc::EOPNOTSUPP));
        assert!(!retry(libc::ENOSYS));
        assert!(!retry(libc::EBADF));
    }
}
