//! The overlay attach watch (`overlayAttachWatch.ts`, ported in 97.2-03): the diagnostic that reads Mac Steam's
//! `console_log.txt` for the `GameOverlay: started` line after a launch.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::shutdown::{Registrant, Shutdown};

use crate::bottled::waiting::{stamped_ms, LocalZone};

/// How often the watch reads the log (`OVERLAY_ATTACH_POLL_MS`).
pub const OVERLAY_ATTACH_POLL_MS: u64 = 1000;

/// How long the watch waits for the attach on a TCP clone (`OVERLAY_ATTACH_TIMEOUT_MS`).
pub const OVERLAY_ATTACH_TIMEOUT_MS: u64 = 10_000;

/// How long it waits on a DRM clone (`OVERLAY_ATTACH_DRM_TIMEOUT_MS`).
pub const OVERLAY_ATTACH_DRM_TIMEOUT_MS: u64 = 30_000;

/// The most bytes one read takes from the end of the log (`TAIL_BYTES`).
pub const TAIL_BYTES: u64 = 65_536;

/// How much before the launch a line may be stamped and still count (`CUTOFF_SLACK_MS`).
pub const CUTOFF_SLACK_MS: i64 = 5000;

/// The two pids of one attach line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayAttach {
    pub overlay_pid: u64,
    pub game_pid: u64,
}

/// Mac Steam's console log under `user_home`.
pub fn mac_steam_console_log_path(user_home: &Path) -> PathBuf {
    user_home
        .join("Library")
        .join("Application Support")
        .join("Steam")
        .join("logs")
        .join("console_log.txt")
}

/// The text before the path of an attach line, after the stamp: ` GameOverlay: started '`.
const LINE_HEAD: &str = " GameOverlay: started '";

/// The binary the path ends in.
const OVERLAY_BINARY: &str = "/gameoverlayui";

/// The text between the quote that closes the path and the overlay pid: `' (pid `.
const PID_OPEN: &str = "' (pid ";

/// The text between the overlay pid and the game pid: `) for game process `.
const GAME_OPEN: &str = ") for game process ";

/// The longest path the TypeScript's pattern allowed, in UTF-16 code units (`[^'\n]{1,1024}`).
const MAX_PATH_UNITS: usize = 1024;

/// One to ten ASCII digits at the start of `text` (the whole digit run), and what follows. `None` for none, or for a run of
/// eleven or more: the TypeScript's `[0-9]{1,10}` was followed by a fixed character, so a longer run never matched.
fn leading_pid(text: &str) -> Option<(u64, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=10).contains(&digits) {
        return None;
    }
    let (run, after) = text.split_at(digits);
    run.parse().ok().map(|pid| (pid, after))
}

/// The two pids of one attach line's text after the stamp (`OVERLAY_ATTACH_RE`, by hand, no pattern engine, A2):
/// ` GameOverlay: started '<path>/gameoverlayui' (pid <1-10 digits>) for game process <1-10 digits>` and nothing after.
/// The path is 1-1024 UTF-16 units with no `'`, so the first `'` ends it.
fn parse_attach_text(text: &str) -> Option<OverlayAttach> {
    let after_head = text.strip_prefix(LINE_HEAD)?;
    let quote = after_head.find('\'')?;
    let (shown, rest) = after_head.split_at(quote);
    let path = shown.strip_suffix(OVERLAY_BINARY)?;
    // `[^'\n]` also excludes a newline; a line is split on `\n`, so none can be here.
    let units = path.encode_utf16().count();
    if !(1..=MAX_PATH_UNITS).contains(&units) {
        return None;
    }
    let (overlay_pid, rest) = leading_pid(rest.strip_prefix(PID_OPEN)?)?;
    let (game_pid, rest) = leading_pid(rest.strip_prefix(GAME_OPEN)?)?;
    rest.is_empty().then_some(OverlayAttach {
        overlay_pid,
        game_pid,
    })
}

/// The attach line of a console-log tail (`findOverlayAttach`): of the stamped lines at or after `launch_started_ms` minus
/// [`CUTOFF_SLACK_MS`] (the stamp is read in `zone`; an unstamped line never counts), the one that is a
/// `GameOverlay: started '<path>/gameoverlayui' (pid N) for game process M` line. With `game_pid` the first such line of
/// that game process wins, else the first such line (Pitfall 8: Steam may attach for another game of the same launch
/// window, so the preference is the caller's to pass once its pid is known).
///
/// The TypeScript's answer also held the matched console line, which carries `/Users/<name>/...`; this answers the two pids
/// only (RESEARCH delta 1, T-28-04).
pub fn find_overlay_attach(
    tail: &str,
    launch_started_ms: i64,
    game_pid: Option<u64>,
    zone: &dyn LocalZone,
) -> Option<OverlayAttach> {
    let cutoff = launch_started_ms - CUTOFF_SLACK_MS;
    let mut first: Option<OverlayAttach> = None;
    for raw in tail.split('\n') {
        let Some((stamped, text)) = stamped_ms(raw, zone) else {
            continue;
        };
        if stamped < cutoff {
            continue;
        }
        let Some(found) = parse_attach_text(text) else {
            continue;
        };
        if game_pid.is_none_or(|wanted| found.game_pid == wanted) {
            return Some(found);
        }
        first.get_or_insert(found);
    }
    first
}

/// The name the watch holds on the app-wide shutdown for as long as it is in flight (D-09).
pub const WATCH_REGISTRANT: &str = "steambridge-overlay-watch";

/// What one watch is asked to do (`watchOverlayAttach`'s options).
pub struct AttachWatchRequest {
    /// The appId: one to ten ASCII digits, else the watch reads nothing.
    pub app_id: String,
    /// Mac Steam's `console_log.txt` ([`mac_steam_console_log_path`]).
    pub console_log: PathBuf,
    /// When the launch started, in Unix milliseconds.
    pub launch_started_ms: i64,
    /// The game process to prefer when more than one attach line is in the window.
    pub game_pid: Option<u64>,
    /// How long to watch, `None` for [`OVERLAY_ATTACH_TIMEOUT_MS`]; clamped to 1 to 60 s.
    pub timeout_ms: Option<u64>,
}

/// What the watch reaches outside itself for: the log's tail and the zone its stamps are written in.
pub trait AttachWatchPorts: Send + Sync + 'static {
    /// At most `max` bytes from the end of the file at `path`, as text; empty for a file that cannot be read.
    fn read_tail(&self, path: &Path, max: u64) -> String;
    /// The zone the log's stamps are in.
    fn zone(&self) -> &dyn LocalZone;
}

/// The production ports: the bottled monitor's own tail reader, and the zone the shell fills.
pub struct ProdAttachWatchPorts {
    zone: Arc<dyn LocalZone>,
}

impl ProdAttachWatchPorts {
    pub fn new(zone: Arc<dyn LocalZone>) -> ProdAttachWatchPorts {
        ProdAttachWatchPorts { zone }
    }
}

impl AttachWatchPorts for ProdAttachWatchPorts {
    fn read_tail(&self, path: &Path, max: u64) -> String {
        crate::bottled::waiting::read_tail(path, max)
    }

    fn zone(&self) -> &dyn LocalZone {
        self.zone.as_ref()
    }
}

/// How a watch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachOutcome {
    /// The overlay UI attached to the game.
    Attached {
        overlay_pid: u64,
        game_pid: u64,
        elapsed_ms: u64,
    },
    /// The window passed (or the appId was not one) with no attach.
    NotAttached,
    /// The quit began.
    Aborted,
}

/// The shortest and longest a watch may run (`MIN_TIMEOUT_MS`, `MAX_TIMEOUT_MS`).
const MIN_TIMEOUT_MS: u64 = 1000;
const MAX_TIMEOUT_MS: u64 = 60_000;

/// One to ten ASCII digits (`^[0-9]{1,10}$`): the whole text, so a trailing newline is not one.
fn is_app_id(text: &str) -> bool {
    (1..=10).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// The watch (`watchOverlayAttach`): reads the tail of Mac Steam's console log once a second, at most
/// `ceil(timeout / 1000)` times with the timeout clamped to 1-60 s, until [`find_overlay_attach`] finds the attach line.
/// It logs exactly one line, `overlay attach: attached ... after <ms>ms` or `overlay attach: not attached within <n>s`, and
/// nothing once the quit has begun.
///
/// **The Rust shutdown contract (D-09).** The watch holds a [`WATCH_REGISTRANT`] on `shutdown` for its whole life and races
/// every wait, the tail read included, against the shutdown token, so a quit ends it at once (`Aborted`); the read itself
/// is one bounded tail ([`TAIL_BYTES`]) on a blocking thread. It starts nothing at boot and spawns no process. A watch asked
/// after the quit began answers `Aborted` without reading.
///
/// **Diagnostic only.** The answer never counts as bridge-verified evidence (the strict bridge-verified criterion).
///
/// **Logs (T-28-04, RESEARCH delta 1).** The appId, two pids and milliseconds only: the TypeScript also logged the matched
/// console line, which holds `/Users/<name>/...`; it is neither kept nor logged here.
pub async fn watch_overlay_attach(
    request: AttachWatchRequest,
    ports: Arc<dyn AttachWatchPorts>,
    shutdown: Shutdown,
) -> AttachOutcome {
    if !is_app_id(&request.app_id) {
        return AttachOutcome::NotAttached;
    }
    // Taken first and held to the end: a quit waits for the watch, and the watch ends itself at the cancel.
    let registrant = shutdown.register(WATCH_REGISTRANT);
    watch_overlay_attach_registered(request, ports, shutdown, registrant).await
}

/// [`watch_overlay_attach`] for a caller that took the [`WATCH_REGISTRANT`] itself, before it spawned the watch (97.2 IN-03: a
/// registrant taken inside the spawned future is not held until the task's first poll, so a drain started between the spawn
/// and that poll would not see the watch). `registrant` is held to the end of the watch, however it ends.
pub async fn watch_overlay_attach_registered(
    request: AttachWatchRequest,
    ports: Arc<dyn AttachWatchPorts>,
    shutdown: Shutdown,
    registrant: Registrant,
) -> AttachOutcome {
    let _registrant = registrant;
    if !is_app_id(&request.app_id) {
        return AttachOutcome::NotAttached;
    }
    let token = shutdown.token();
    if token.is_cancelled() {
        return AttachOutcome::Aborted;
    }
    let timeout = request
        .timeout_ms
        .unwrap_or(OVERLAY_ATTACH_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    let max_reads = timeout.div_ceil(OVERLAY_ATTACH_POLL_MS);
    let started = tokio::time::Instant::now();
    let mut reads = 0;
    while reads < max_reads {
        reads += 1;
        let tail = {
            let ports = Arc::clone(&ports);
            let path = request.console_log.clone();
            let read = tokio::task::spawn_blocking(move || ports.read_tail(&path, TAIL_BYTES));
            tokio::select! {
                biased;
                () = token.cancelled() => return AttachOutcome::Aborted,
                joined = read => match joined {
                    Ok(tail) => tail,
                    // A read that panicked is no signal: the watch ends without a line, as the TypeScript's catch did.
                    Err(_) => return AttachOutcome::NotAttached,
                },
            }
        };
        if token.is_cancelled() {
            return AttachOutcome::Aborted;
        }
        if let Some(found) = find_overlay_attach(
            &tail,
            request.launch_started_ms,
            request.game_pid,
            ports.zone(),
        ) {
            let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            log::info!(
                "SteamGame: appId {} overlay attach: attached gameoverlayui pid={} game pid={} after {elapsed_ms}ms",
                request.app_id,
                found.overlay_pid,
                found.game_pid
            );
            return AttachOutcome::Attached {
                overlay_pid: found.overlay_pid,
                game_pid: found.game_pid,
                elapsed_ms,
            };
        }
        if reads >= max_reads {
            break;
        }
        tokio::select! {
            biased;
            () = token.cancelled() => return AttachOutcome::Aborted,
            () = tokio::time::sleep(Duration::from_millis(OVERLAY_ATTACH_POLL_MS)) => {}
        }
    }
    if token.is_cancelled() {
        return AttachOutcome::Aborted;
    }
    // `Math.round(timeout / 1000)`: half rounds up.
    log::info!(
        "SteamGame: appId {} overlay attach: not attached within {}s",
        request.app_id,
        (timeout + 500) / 1000
    );
    AttachOutcome::NotAttached
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct Utc;

    impl LocalZone for Utc {
        fn offset_secs(&self, _unix_secs: i64) -> i64 {
            0
        }
    }

    /// Ports that count the reads and never hold a match.
    struct Counting {
        reads: AtomicUsize,
    }

    impl AttachWatchPorts for Counting {
        fn read_tail(&self, _path: &Path, _max: u64) -> String {
            self.reads.fetch_add(1, Ordering::SeqCst);
            String::new()
        }

        fn zone(&self) -> &dyn LocalZone {
            &Utc
        }
    }

    fn request(app_id: &str) -> AttachWatchRequest {
        AttachWatchRequest {
            app_id: app_id.to_string(),
            console_log: PathBuf::from("/h/console_log.txt"),
            launch_started_ms: 0,
            game_pid: None,
            timeout_ms: None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_bad_app_id_reads_nothing_and_takes_no_registrant() {
        let shutdown = Shutdown::new();
        let ports = Arc::new(Counting {
            reads: AtomicUsize::new(0),
        });
        for bad in ["", "abc", "12345678901", "620\n", " 620"] {
            let answer = watch_overlay_attach(request(bad), ports.clone(), shutdown.clone()).await;
            assert_eq!(answer, AttachOutcome::NotAttached, "{bad:?}");
        }
        assert_eq!(ports.reads.load(Ordering::SeqCst), 0);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_watch_asked_after_the_quit_began_is_aborted_without_a_read() {
        let shutdown = Shutdown::new();
        let _ = shutdown.drain(Duration::ZERO);
        let ports = Arc::new(Counting {
            reads: AtomicUsize::new(0),
        });
        let answer = watch_overlay_attach(request("620"), ports.clone(), shutdown.clone()).await;
        assert_eq!(answer, AttachOutcome::Aborted);
        assert_eq!(ports.reads.load(Ordering::SeqCst), 0);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_watch_that_finds_nothing_ends_after_ten_reads_and_releases_its_name() {
        let shutdown = Shutdown::new();
        let ports = Arc::new(Counting {
            reads: AtomicUsize::new(0),
        });
        let answer = watch_overlay_attach(request("620"), ports.clone(), shutdown.clone()).await;
        assert_eq!(answer, AttachOutcome::NotAttached);
        assert_eq!(ports.reads.load(Ordering::SeqCst), 10);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn the_console_log_is_under_mac_steams_support_folder() {
        assert_eq!(
            mac_steam_console_log_path(Path::new("/h")),
            PathBuf::from("/h/Library/Application Support/Steam/logs/console_log.txt")
        );
    }
}
