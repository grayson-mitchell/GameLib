//! The install mover (Phase 91, STO-01; 92's gog and nile reuse it, RESEARCH Pitfall 5): the runner-agnostic half of
//! `LegendaryGame.moveInstall`, ported from `moveOnUnix` and `moveOnWindows` (`backend/utils.ts`).
//!
//! A runner's `move_install` hands [`move_on_unix`] or [`move_on_windows`] the title, its recorded install path, the
//! folder the user chose and a [`RemovalGuard`], then records the answer's path with its own library. The mover
//! knows no runner: every process it starts, every deletion it makes and every message it sends goes through a seam.
//!
//! - [`MoveSpawner`]: the rsync probe (`rsync --version`, bounded), an observed spawn, and the old folder's delete.
//!   [`LaunchMover`] is the production one: both runs are `gamelib-proc` Helper children through the spawn-async port,
//!   and the delete is `gamelib-safety`.
//! - [`MoveSink`]: the log lines and the renderer's `progressUpdate` messages.
//!
//! Unix: `rsync --version` decides gnu or openrsync (macOS 15 ships openrsync as `/usr/bin/rsync`, which rejects two
//! of GNU's flags); a probe that fails, times out or cannot start falls back to `mv -f`. An rsync move reads its
//! progress per chunk into `moving` messages, and only an exit code of exactly 0 removes the old folder. When the probe
//! fails and a real folder is at the destination, `mv -f` is not run: that folder is filled by [`copy_into`], then
//! [`copy_is_complete`] is checked, then the old folder goes through the guarded delete, as on Windows.
//!
//! **D-30, the third deliberate delta from the TypeScript** (`golden/move/deltas.json`,
//! `move-old-folder-delete-through-safety`): the TS removed the old folder with `rm -rf`. Here the old folder goes
//! through `gamelib-safety` (`check_removal`, then `remove_tree`, README section 2b): only a `Yes` deletes, a symlink is
//! unlinked and never followed, and a refusal or an `Unknown` leaves the folder in place with one fixed warning that
//! names the reason category. The move still answers done with the new path, as the TS ignored `rm`'s result.
//! Nothing in this file deletes a path itself, except the temporary file [`copy_into`] made and could not finish.
//!
//! Windows: `robocopy /E /R:2 /W:5 /NJH /NJS /NDL`, a copy with no move flag and no purge flag, its retries bounded
//! (98.2 review WR-01, `move-windows-robocopy-bounds-its-retries`). The old folder is deleted only
//! after an exit below 8, through `gamelib-safety` exactly as the unix move does (WR-02,
//! `move-windows-robocopy-copies-then-deletes-through-safety`): robocopy's move flag deletes each source file as it is
//! copied and never passes the D-30 guard, so a failed move left the install split across both folders. A failure
//! here leaves the original whole and the record still pointing at it. Robocopy's exit code is read by its bits (D-48 D,
//! `golden/move/deltas.json` `move-windows-robocopy-exit-code-is-read-by-its-bits`): below 8 is a copy that worked,
//! 8 and up (or no code) answers an error and the new path is not recorded. The TS read it inverted and answered done
//! whatever robocopy did. The TS also passed `/MIR`, which purges the destination's files the install does not have;
//! `/E` copies the subfolders and purges nothing (`move-windows-robocopy-copies-without-purging`).
//!
//! Before any file is moved, both movers ask `gamelib-safety` about the source (98.2-20,
//! `move-refuses-a-protected-or-overlapping-source`): an install folder that is or holds a protected folder, or that the
//! destination is or lies inside, is refused and nothing is probed, run or deleted. The TS asked nothing. A source that
//! holds another known install is refused the same way (98.2 security audit T-98.2-40,
//! `move-refuses-a-source-holding-another-install`); a list of installs that could not be read refuses the delete only.
//!
//! **An occupied destination is refused** (98.2 review CR-01, `move-refuses-an-occupied-destination`): every mover merges
//! into or over what is already there (rsync and robocopy write over same-named files, `mv` puts the folder inside it),
//! so a destination that exists and is not an empty folder is refused before anything is probed or run. The one way in
//! is [`MoveRecord`]: GameLib's own record, in the app data folder, that this same game's move from the same source to
//! that destination was started and never completed. The record is kept per destination, so a game with several
//! unfinished moves has one record for each. A finished move re-bases the game's other records onto its new folder,
//! removes the record of the folder it left, and removes the one-per-game file of before. `mv -f` is only run where
//! nothing is at the destination: into a folder it would put the install inside it (`<dst>/<name>`) while `<dst>` is
//! recorded. A folder the check lets through is filled by [`copy_into`] instead, and a file or a link there is refused.
//! The TS asked nothing.
//!
//! **What a killed rsync had not finished is removed before an interrupted move goes on** (quick 261230-scz): rsync and
//! the fallback's copy both leave a file they did not write where it is, so a temporary file of the run before would
//! stay in the finished install. [`move_on_unix`] removes those [`crate::move_partial`] can tell apart, only where this
//! same move's record says when it started, and before that record is written again. The delete goes through
//! `gamelib-safety` with the destination as the trust root, and whatever it answers, the move goes on.
//!
//! **A destination inside another game's install folder is refused** (`move-refuses-a-destination-inside-another-install`),
//! naming that game: uninstalling the outer game would take this one with it, so the removal guard refuses that from then
//! on. A folder that only holds other installs is a library and stays allowed.
//!
//! No log line names a path (Prohibition 1): the folders in a line are `<path>`.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use gamelib_core::process::Pipe;
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix};
use gamelib_safety::remove::{check_removal, remove_tree};
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{RemoveReply, Reply, Request, Target, TargetKind};
use regex::Regex;
use serde_json::{json, Value};

/// The safety wire types a caller builds a [`RemovalGuard`] and a scripted answer from, so a runner crate needs no
/// dependency on `gamelib-safety` of its own.
pub use gamelib_safety::tri::Tri;
pub use gamelib_safety::wire::{Known, Outcome, Reason};

use crate::ctx::LaunchCtx;
use crate::move_partial::{find_partials, is_partial};
use crate::move_record::MoveRecord;
use crate::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use crate::runner::stream::OutputSink;

/// The TS answer when the title has no recorded install path.
pub const NO_INSTALL_PATH: &str = "No install path found";

/// The answer to a move of an install folder that is a protected folder, or holds one.
pub const SOURCE_PROTECTED: &str =
    "GameLib won't move this game: its install folder is a protected folder, or holds one.";

/// The answer to a move into the folder the game is already in, or into the game's own folder.
pub const DESTINATION_OVERLAPS: &str =
    "GameLib won't move this game: the destination is the folder it is already in, or is inside it.";

/// The answer to a move onto a destination that already holds something a mover would write over or into.
pub const DESTINATION_OCCUPIED: &str =
    "GameLib won't move this game: a folder or file with its name already exists at the destination.";

/// The answer to a move whose record could not be written: without it an interrupted move could not be taken up again.
pub const RECORD_UNWRITABLE: &str =
    "GameLib won't move this game: it could not record the move in its data folder.";

/// The answer to a Windows move whose copy does not hold every file of the install.
pub const COPY_INCOMPLETE: &str =
    "GameLib kept the old install folder: not every file arrived at the destination.";

/// The answer to a move of an install folder another game's install is in.
pub const SOURCE_HOLDS_INSTALL: &str =
    "GameLib won't move this game: its install folder holds another game's install.";

/// The answer to a move into the install folder of the game `title` names (`None`: its title is not known).
pub fn destination_inside(title: Option<&str>) -> String {
    let other = title.filter(|t| !t.is_empty()).unwrap_or("another game");
    format!(
        "GameLib won't move this game: the destination is inside the install folder of {other}."
    )
}

/// `RSYNC_PROBE_TIMEOUT_MS`.
pub const RSYNC_PROBE_TIMEOUT: Duration = Duration::from_millis(5_000);

/// The most entries (files, folders and links) a [`walk_size`] visits; a bigger tree has no size. The unix fallback's
/// copy ([`copy_into`]) stops at the same count.
pub const TREE_SIZE_ENTRY_CAP: u64 = 2_000_000;

/// How much of a file [`copy_into`] reads and writes before it looks at its cancel flag again.
const COPY_CHUNK: usize = 1024 * 1024;

/// The `progressUpdate` renderer channel.
pub const PROGRESS_UPDATE: &str = "progressUpdate";

// ---------------------------------------------------------------------------------------------------------
// The seams
// ---------------------------------------------------------------------------------------------------------

/// A boxed future, so the seams are object safe.
pub type MoveFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a run's chunks are handed to, in the order the pipes delivered them (the TS `onOutput`).
pub type OnData = Arc<dyn Fn(&str) + Send + Sync>;

/// A program that could not be started. The OS's text is dropped: it can name a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartFailure;

/// What a run answered (the TS `{ code, stdout, stderr, timedOut }`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunOutcome {
    /// `None` after a timeout, an abort or a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// The processes the mover starts and the delete it makes.
pub trait MoveSpawner: Send + Sync {
    /// A bounded run with its output kept (`rsync --version`).
    fn probe<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout: Duration,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>>;

    /// A run to its end. `on_data`, when given, sees every chunk of both pipes.
    fn spawn<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        on_data: Option<OnData>,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>>;

    /// Whether every file under `source` is at `destination` with the same size ([`copy_is_complete`]), asked before the
    /// Windows move removes what it copied (WR-02). `false` keeps the source.
    fn copy_complete<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool>;

    /// Copies what is missing of `source` into the folder `destination` ([`copy_into`]), for the `mv -f` fallback that
    /// meets a folder it may write into. Deletes nothing of the source. `false` is a copy that stopped, whatever the
    /// cause: the source stays whole. The default answers `false`: a spawner that cannot copy refuses.
    fn copy_into<'a>(&'a self, _source: &'a str, _destination: &'a str) -> MoveFuture<'a, bool> {
        Box::pin(async { false })
    }

    /// `gamelib_safety::remove::check_removal`: read-only.
    fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply>;

    /// `gamelib_safety::remove::remove_tree`: re-checks every target itself, then deletes.
    fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply>;
}

/// Where the mover's log lines and renderer messages go.
pub trait MoveSink: Send + Sync {
    /// A line for `gamelib.log` under `prefix`. The text names no path.
    fn log(&self, level: Level, prefix: Prefix, text: &str);
    /// The renderer's `progressUpdate` payload.
    fn progress(&self, payload: Value);
}

/// What the caller knows that the mover cannot: the other installs the delete must not touch. The destination and the
/// folder the user chose are protected by the mover itself.
#[derive(Debug, Clone)]
pub struct RemovalGuard {
    /// The title's own key among `known_installs` (its entry is not a sibling).
    pub self_key: String,
    /// The keys of records that are part of this title (an Epic DLC installs into its base game's folder and is recorded
    /// on its own): neither the check before a move nor the delete of the old folder reads them as another game.
    pub same_game: Vec<String>,
    /// Every install this runner knows (`None`: the list could not be read, and the delete refuses).
    pub known_installs: Option<Vec<Known>>,
    /// The title of each known install by its key, for a refusal that names the other game. A key may be missing.
    pub known_titles: BTreeMap<String, String>,
    /// Folders no delete may take or contain (the user's home, a store's root).
    pub protected_roots: Vec<String>,
    /// A folder the old install must lie strictly inside, when the caller has one that is not derived from the
    /// install itself.
    pub trust_root: Option<String>,
}

/// One move.
pub struct MoveInput<'a> {
    pub app_name: &'a str,
    /// The runner's name in the `progressUpdate` payload.
    pub runner: &'a str,
    pub title: &'a str,
    /// The recorded install path (the TS `install.install_path`): absent or empty is [`NO_INSTALL_PATH`].
    pub install_path: Option<&'a str>,
    /// The parent folder the user chose; the install's own folder name is appended.
    pub new_install_path: &'a str,
    pub guard: &'a RemovalGuard,
    /// GameLib's app data folder, where the [`MoveRecord`] of a move in progress is kept.
    pub app_folder: &'a Path,
    /// This move puts back the files the call just moved out (the undo of a move whose new path could not be
    /// recorded): its destination is the old folder, which may still hold what the delete left there.
    pub putting_back: bool,
}

/// The TS `{ status: 'done', installPath } | { status: 'error', error }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveOutcome {
    Done { install_path: String },
    Error { error: String },
}

// ---------------------------------------------------------------------------------------------------------
// Paths and log text
// ---------------------------------------------------------------------------------------------------------

/// Node's `path.join(newInstallPath, basename(install_path))` with the target platform's rules (posix for rsync and
/// mv, win32 for robocopy), never the host's: the TS ran on the platform it moved on, where `path` is that platform's
/// own. `None` for a path with no folder name (a filesystem root, one that ends in `..`): the TS would have moved
/// the root itself.
fn destination_of(windows: bool, new_base: &str, install_path: &str) -> Option<String> {
    let name = folder_name(windows, install_path)?;
    Some(crate::runner::call_runner::join_path(
        windows, new_base, name,
    ))
}

/// The folder a resumed move of `from` is asked to go into, so that it lands in `to` again: `to` without its last
/// folder name (no trailing separator, except at a root), and only when [`destination_of`] that folder is exactly `to`.
/// `None` for a `to` such a move would not compute again, which includes one with another folder name than `from`. This
/// is the one place that turns a record back into a move.
pub fn resume_folder(windows: bool, from: &str, to: &str) -> Option<String> {
    let is_sep = |c: char| c == '/' || (windows && c == '\\');
    let cut = to.rfind(is_sep)?;
    let mut base = to[..cut].to_string();
    // A root keeps its separator: nothing is left of `/`, and a bare drive (`C:`) names the drive's current folder.
    let bare_drive = windows && base.len() == 2 && base.ends_with(':');
    if base.is_empty() || bare_drive {
        base.push_str(&to[cut..=cut]);
    }
    (destination_of(windows, &base, from).as_deref() == Some(to)).then_some(base)
}

/// What std's `Path::file_name` answers for `path` on the target platform. Posix splits on `/` only; win32 splits on
/// `/` and on a backslash. Trailing separators and `.` segments are ignored. `None` for an empty path, a root (`/`,
/// a lone separator, a drive spec or a UNC root) and a path whose last segment is `..`.
fn folder_name(windows: bool, path: &str) -> Option<&str> {
    let is_sep = |c: char| c == '/' || (windows && c == '\\');
    let rest = if windows {
        strip_win32_root(path)
    } else {
        path
    };
    let last = rest
        .split(is_sep)
        .rfind(|segment| !segment.is_empty() && *segment != ".")?;
    (last != "..").then_some(last)
}

/// `path` without its win32 root: a drive spec (`C:`) or a UNC root (two leading separators, a server and a share).
fn strip_win32_root(path: &str) -> &str {
    let is_sep = |c: char| c == '/' || c == '\\';
    let bytes = path.as_bytes();
    let sep = |i: usize| bytes.get(i).is_some_and(|b| *b == b'/' || *b == b'\\');
    if sep(0) && sep(1) && bytes.get(2).is_some() && !sep(2) {
        let after = &path[2..];
        let Some(end_of_server) = after.find(is_sep) else {
            return "";
        };
        let share = after[end_of_server..].trim_start_matches(is_sep);
        return match share.find(is_sep) {
            Some(end_of_share) => &share[end_of_share..],
            None => "",
        };
    }
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return &path[2..];
    }
    path
}

/// `text` with each of `paths` replaced by `<path>`, longest first, so a folder inside another is not left half named.
pub fn scrub_paths(text: &str, paths: &[&str]) -> String {
    let mut sorted: Vec<&str> = paths.iter().copied().filter(|p| !p.is_empty()).collect();
    sorted.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut out = text.to_string();
    for path in sorted {
        out = out.replace(path, "<path>");
    }
    out
}

// ---------------------------------------------------------------------------------------------------------
// The progress parsers
// ---------------------------------------------------------------------------------------------------------

/// JS `\s`, spelled out so it matches whatever Unicode features the build unifies into `regex`.
const JS_SPACE: &str = r"\t\n\x{0B}\x{0C}\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

fn bytes_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!("^[{JS_SPACE}]+([0-9]+)")).expect("bytes pattern"))
}

fn eta_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("([0-9]+:[0-9]{2}:[0-9]{2})").expect("eta pattern"))
}

fn percent_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("([0-9]+)%").expect("percent pattern"))
}

fn robocopy_percent_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"([0-9]+)(?:\.[0-9]+)?%").expect("robocopy percent pattern"))
}

fn robocopy_file_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"([A-Za-z0-9_.:\\]+)$").expect("robocopy file pattern"))
}

/// `Number(digits)` as JSON: an integer when it fits, else the nearest double.
fn js_number(digits: &str) -> Value {
    if let Ok(whole) = digits.parse::<u64>() {
        return json!(whole);
    }
    digits
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

/// One rsync progress chunk's reading: the progress fields of the `moving` message.
#[derive(Debug, Clone, PartialEq)]
pub struct RsyncProgress {
    pub percent: Value,
    pub eta: String,
    pub bytes: String,
    pub file: String,
}

/// The per-chunk reading of rsync's output. Several lines can arrive in one chunk, so every line is read; `file` is
/// the last file name seen, kept across chunks in `current_file`. A line is a file name unless it holds a `%` or a
/// `:` or starts with a space (the TS comment: pretty hacky, kept as is).
pub fn parse_rsync_chunk(data: &str, current_file: &mut String) -> RsyncProgress {
    let mut percent = json!(0);
    let mut eta = String::new();
    let mut bytes = "0".to_string();
    for line in data.trim_matches(is_js_space).split('\n') {
        let is_filename = !line.contains('%') && !line.contains(':') && !line.starts_with(' ');
        if is_filename {
            *current_file = line.to_string();
            percent = json!(0);
            eta = String::new();
            bytes = "0".to_string();
        } else {
            if let Some(m) = bytes_re().captures(line).and_then(|c| c.get(1)) {
                let size: f64 = m.as_str().parse().unwrap_or(f64::NAN);
                bytes = gamelib_info::sysinfo::format::filesize(size, true);
            }
            if let Some(m) = eta_re().captures(line).and_then(|c| c.get(1)) {
                eta = m.as_str().to_string();
            }
            if let Some(m) = percent_re().captures(line).and_then(|c| c.get(1)) {
                percent = js_number(m.as_str());
            }
        }
    }
    RsyncProgress {
        percent,
        eta,
        bytes,
        file: current_file.clone(),
    }
}

/// One robocopy chunk's reading: the first `<n>[.<m>]%` in it and the file name its end spells (`current_file` keeps the
/// last one seen). The percent is the current file's, and robocopy reports no bytes moved and no ETA.
pub fn parse_robocopy_chunk(data: &str, current_file: &mut String) -> (Value, String) {
    let percent = robocopy_percent_re()
        .captures(data)
        .and_then(|c| c.get(1))
        .map_or_else(|| json!(0), |m| js_number(m.as_str()));
    if let Some(m) = robocopy_file_re().captures(data).and_then(|c| c.get(1)) {
        *current_file = m.as_str().to_string();
    }
    (percent, current_file.clone())
}

/// The summed size of the files under `root`, symlinks neither followed nor counted. `None` for a folder that cannot be
/// read, one that holds more than `cap` entries, or a walk `cancel` stopped.
pub fn walk_size(root: &Path, cap: u64, cancel: &AtomicBool) -> Option<u64> {
    let mut total: u64 = 0;
    let mut seen: u64 = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?;
            seen += 1;
            if seen > cap || cancel.load(Ordering::Relaxed) {
                return None;
            }
            let kind = entry.file_type().ok()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                total = total.saturating_add(entry.metadata().ok()?.len());
            }
        }
    }
    Some(total)
}

/// Whether every file under `source` is at `destination` as a file of the same size, and every folder as a folder. A link
/// in the source is not followed (the delete unlinks it and never reaches what it names), but where what it names can be
/// reached something must stand at the destination. A link at the destination does not stand in for a file or a folder:
/// it could name the source itself. `false` for anything that cannot be read, and for a walk `cancel` stopped.
pub fn copy_is_complete(source: &Path, destination: &Path, cancel: &AtomicBool) -> bool {
    let mut pending = vec![(source.to_path_buf(), destination.to_path_buf())];
    while let Some((from, to)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&from) else {
            return false;
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let Ok(entry) = entry else {
                return false;
            };
            let Ok(kind) = entry.file_type() else {
                return false;
            };
            let there = to.join(entry.file_name());
            let arrived = std::fs::symlink_metadata(&there);
            let present = if kind.is_dir() {
                let folder = arrived.is_ok_and(|there| there.is_dir());
                pending.push((entry.path(), there));
                folder
            } else if kind.is_file() {
                let Ok(metadata) = entry.metadata() else {
                    return false;
                };
                arrived.is_ok_and(|there| there.is_file() && there.len() == metadata.len())
            } else {
                arrived.is_ok() || std::fs::metadata(entry.path()).is_err()
            };
            if !present {
                return false;
            }
        }
    }
    true
}

/// Names the temporary files [`copy_into`] writes, so two never share a name in one process.
static COPY_SERIAL: AtomicU64 = AtomicU64::new(0);

/// Copies what is missing of `source` into the folder `destination`, for the unix fallback when the destination is a
/// folder it may write into. It follows no link and deletes nothing of the source or of the destination.
///
/// - `destination` must be a real folder (not a link); otherwise nothing is written and the answer is `false`.
/// - A source folder is created where nothing stands and entered where a real folder does; anything else at its name
///   stops the copy. Its permissions are set after the walk, so a read-only source folder does not stop its own files.
/// - A source file is copied where nothing stands. A regular file of the same size is left (it has arrived, by
///   [`copy_is_complete`]'s own test). A regular file that is **shorter** is replaced: only a copy cut off mid-file looks
///   like that, and keeping it would fail the completeness check on every repeat. A longer file, a folder, a link or
///   anything else at the name stops the copy.
/// - A source link is recreated with the same target text where nothing stands, and left where a link with that target
///   stands; anything else stops the copy. Any other kind of source entry (fifo, socket, device) stops it.
/// - A file is written to a fresh `.gamelib-copy-<pid>-<serial>` file in its folder (`create_new`, so it never opens
///   what is there) and renamed onto its name. `rename` replaces the name itself and never writes through a link. That
///   temporary file, when the copy fails before the rename, is the only path this function ever removes.
/// - Permissions and modification time are set on the temporary file, best effort: a filesystem that cannot hold them
///   (exFAT) must not stop a move, just as `mv` does not stop for them.
///
/// `false` for anything it could not do, for more than `cap` entries, and for a walk `cancel` stopped (checked before
/// each entry and between 1 MiB chunks).
pub fn copy_into(source: &Path, destination: &Path, cap: u64, cancel: &AtomicBool) -> bool {
    walk_copy(
        source,
        destination,
        cap,
        &|| cancel.load(Ordering::Relaxed),
        Standing::Resume,
        None,
    )
}

/// Puts back into the install folder whatever only the folder an interrupted move left behind still holds (quick
/// 261230-l01): on unix `rsync --remove-source-files` takes each file out of the install once it has arrived.
///
/// As [`copy_into`], except that the install's own file is the current one: every file and every link that already stands
/// there stays exactly as it is, whatever its size or target. A folder meets a folder or nothing, a file a file or
/// nothing and a link a link or nothing; anything else stops it. `install` may be a link the user made, so it is
/// resolved; no link below either root is followed. It deletes nothing but its own unfinished temporary file.
///
/// One kind of file that only the leftover holds does not go back: what rsync had not finished
/// ([`crate::move_partial`]), whose real file is in one of the two folders. `started` is when the leftover's move was
/// recorded; `None` puts every such file back like any other.
///
/// `false` for anything it could not do, for more than `cap` entries, and when `stopped` answered `true`.
pub fn put_back_missing(
    leftover: &Path,
    install: &Path,
    cap: u64,
    stopped: &dyn Fn() -> bool,
    started: Option<SystemTime>,
) -> bool {
    if !std::fs::symlink_metadata(leftover).is_ok_and(|there| there.file_type().is_dir()) {
        return false;
    }
    let Ok(install) = std::fs::canonicalize(install) else {
        return false;
    };
    walk_copy(leftover, &install, cap, stopped, Standing::Keep, started)
}

/// What [`walk_copy`] does with a file or a link that already stands at the destination.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// The destination is an unfinished copy of the source: [`copy_into`].
    Resume,
    /// What stands at the destination is the current one: [`put_back_missing`].
    Keep,
}

/// The one walk of [`copy_into`] and [`put_back_missing`].
fn walk_copy(
    source: &Path,
    destination: &Path,
    cap: u64,
    stopped: &dyn Fn() -> bool,
    rule: Standing,
    started: Option<SystemTime>,
) -> bool {
    if !std::fs::symlink_metadata(destination).is_ok_and(|there| there.file_type().is_dir()) {
        return false;
    }
    let mut buffer = vec![0u8; COPY_CHUNK];
    let mut seen: u64 = 0;
    let mut made_folders: Vec<(PathBuf, std::fs::Permissions)> = Vec::new();
    let mut pending = vec![(source.to_path_buf(), destination.to_path_buf())];
    while let Some((from, to)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&from) else {
            return false;
        };
        for entry in entries {
            if stopped() {
                return false;
            }
            let Ok(entry) = entry else {
                return false;
            };
            seen += 1;
            if seen > cap {
                return false;
            }
            let (Ok(kind), Ok(metadata)) = (entry.file_type(), entry.metadata()) else {
                return false;
            };
            let there = to.join(entry.file_name());
            let standing = match std::fs::symlink_metadata(&there) {
                Ok(standing) => Some((standing.file_type(), standing.len())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => return false,
            };
            let copied = if kind.is_dir() {
                match standing {
                    None => {
                        if std::fs::create_dir(&there).is_err() {
                            return false;
                        }
                        made_folders.push((there.clone(), metadata.permissions()));
                        pending.push((entry.path(), there));
                        true
                    }
                    Some((there_kind, _)) if there_kind.is_dir() => {
                        pending.push((entry.path(), there));
                        true
                    }
                    Some(_) => false,
                }
            } else if kind.is_file() {
                match standing {
                    // What rsync had not finished is done with as it is: it goes when the leftover does.
                    None if started.is_some_and(|started| {
                        is_partial(&entry.path(), &metadata, &to, started)
                    }) =>
                    {
                        true
                    }
                    None => copy_one_file(&entry.path(), &there, &metadata, stopped, &mut buffer),
                    Some((there_kind, length)) if there_kind.is_file() => {
                        if rule == Standing::Keep {
                            true
                        } else if length < metadata.len() {
                            copy_one_file(&entry.path(), &there, &metadata, stopped, &mut buffer)
                        } else {
                            length == metadata.len()
                        }
                    }
                    Some(_) => false,
                }
            } else if kind.is_symlink() {
                match standing {
                    Some((there_kind, _)) if rule == Standing::Keep => there_kind.is_symlink(),
                    standing => {
                        copy_one_link(&entry.path(), &there, standing.map(|(kind, _)| kind))
                    }
                }
            } else {
                false
            };
            if !copied {
                return false;
            }
        }
    }
    // Children before parents: a source folder without the owner's write or search bit is set only now.
    for (folder, permissions) in made_folders.into_iter().rev() {
        let _ = std::fs::set_permissions(folder, permissions);
    }
    true
}

/// One file of [`copy_into`]: written whole to a fresh temporary file beside `to`, then renamed onto it.
fn copy_one_file(
    from: &Path,
    to: &Path,
    metadata: &std::fs::Metadata,
    stopped: &dyn Fn() -> bool,
    buffer: &mut [u8],
) -> bool {
    use std::io::{Read, Write};
    let Some(folder) = to.parent() else {
        return false;
    };
    let Ok(mut input) = std::fs::File::open(from) else {
        return false;
    };
    let serial = COPY_SERIAL.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(".gamelib-copy-{}-{serial}", std::process::id()));
    let Ok(mut output) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
    else {
        return false;
    };
    let written = (|| {
        loop {
            if stopped() {
                return false;
            }
            match input.read(buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if output.write_all(&buffer[..read]).is_err() {
                        return false;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        let _ = output.set_permissions(metadata.permissions());
        if let Ok(modified) = metadata.modified() {
            let _ = output.set_modified(modified);
        }
        true
    })();
    drop(output);
    if written && std::fs::rename(&temporary, to).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&temporary);
    false
}

/// One link of [`copy_into`]: recreated with the same target text where nothing stands, left where a link with that
/// target stands, and anything else stops the copy.
fn copy_one_link(from: &Path, to: &Path, standing: Option<std::fs::FileType>) -> bool {
    let Ok(target) = std::fs::read_link(from) else {
        return false;
    };
    match standing {
        None => make_link(&target, to),
        Some(kind) if kind.is_symlink() => {
            std::fs::read_link(to).is_ok_and(|there| there == target)
        }
        Some(_) => false,
    }
}

#[cfg(unix)]
fn make_link(target: &Path, at: &Path) -> bool {
    std::os::unix::fs::symlink(target, at).is_ok()
}

#[cfg(not(unix))]
fn make_link(_target: &Path, _at: &Path) -> bool {
    false
}

/// Stops a blocking walk when the future that started it is dropped (the op was aborted).
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------------------------------------
// The delete of the old folder (D-30)
// ---------------------------------------------------------------------------------------------------------

/// The request that asks `gamelib-safety` about the old install: one `GameInstall` target. The destination and the
/// folder the user chose are protected (a target that is, or contains, either is refused), as is whatever the caller
/// protects; the other installs the caller knows are the known installs.
pub fn removal_request(
    guard: &RemovalGuard,
    app_name: &str,
    old_install_path: &str,
    destination: &str,
    new_install_path: &str,
) -> Request {
    let mut protected_roots = guard.protected_roots.clone();
    protected_roots.push(destination.to_string());
    protected_roots.push(new_install_path.to_string());
    Request {
        targets: vec![Target {
            id: app_name.to_string(),
            path: old_install_path.to_string(),
            kind: TargetKind::GameInstall,
            trust_root: guard.trust_root.clone(),
            executable: None,
        }],
        known_installs: guard.known_installs.as_ref().map(|known| {
            known
                .iter()
                .filter(|other| !guard.same_game.contains(&other.key))
                .cloned()
                .collect()
        }),
        self_key: Some(guard.self_key.clone()),
        protected_roots,
    }
}

/// The closed-set category of the first item that did not get a `Yes` (the kebab-case name the safety wire uses).
fn reason_category(items: &[gamelib_safety::wire::Item]) -> String {
    items
        .iter()
        .find(|item| item.verdict != Tri::Yes)
        .and_then(|item| serde_json::to_value(item.reason).ok())
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

/// A path with a root and no drive (`\Games\x` on Windows) as the movers would read it: against the current drive.
/// The guard takes absolute paths only. A path that is already absolute, or has no root, is kept, so a relative one is
/// still refused. On a POSIX host every rooted path is absolute.
pub(crate) fn on_current_drive(path: String) -> String {
    let read = std::path::Path::new(&path);
    if read.has_root() && !read.is_absolute() {
        // `join` of a rooted path with no drive keeps the base's drive and replaces the rest.
        if let Ok(current) = std::env::current_dir() {
            return current.join(read).to_string_lossy().into_owned();
        }
    }
    path
}

/// Whether another known install is `path` or lies inside it ([`another_install`]).
fn holds_another_install(guard: &RemovalGuard, path: &str, anchor: &str) -> bool {
    another_install(guard, path, anchor, Reason::NestedKnownInstall).is_some()
}

/// The key of the first other known install that stands to `path` as `relation` says; this title's own records do not
/// count. One question per install, so one that cannot be placed does not hide the rest, and a list that could not be
/// read answers none. `anchor` is a folder `path` does not hold, so that the guard has a protected root to judge against.
fn another_install<'g>(
    guard: &'g RemovalGuard,
    path: &str,
    anchor: &str,
    relation: Reason,
) -> Option<&'g str> {
    let known = guard.known_installs.as_ref()?;
    let protected_roots: Vec<String> = guard
        .protected_roots
        .iter()
        .map(String::as_str)
        .chain([anchor])
        .map(|root| on_current_drive(root.to_string()))
        .collect();
    known
        .iter()
        .filter(|other| other.key != guard.self_key && !guard.same_game.contains(&other.key))
        // A sideloaded game's folder is only the one its program is in: it may be a library shared with other games.
        .filter(|other| {
            relation != Reason::InsideKnownInstall || !other.key.starts_with("sideload:")
        })
        .find(|other| {
            let request = Request {
                targets: vec![Target {
                    id: guard.self_key.clone(),
                    path: on_current_drive(path.to_string()),
                    kind: TargetKind::GameInstall,
                    trust_root: None,
                    executable: None,
                }],
                known_installs: Some(vec![Known {
                    key: other.key.clone(),
                    path: on_current_drive(other.path.clone()),
                }]),
                self_key: Some(guard.self_key.clone()),
                protected_roots: protected_roots.clone(),
            };
            check_removal(&request, CaseMode::Auto)
                .items
                .iter()
                .any(|item| item.reason == relation)
        })
        .map(|other| other.key.as_str())
}

/// The check before any file is moved (98.2-20): why this install folder must not be moved, `None` when it may be.
///
/// The movers take the source's files (`rsync --remove-source-files`, `mv -f`, the fallback's copy followed by the
/// delete, a robocopy followed by the delete), so
/// the delete guard's answer afterwards comes too late for them. Two questions go to `gamelib-safety` here, read-only and
/// over the recorded path and, when it is a link, the folder it names: is it a protected folder or does it hold one, and
/// does it hold the destination or the folder the user chose. The second is data loss on its own: a destination that is
/// the source holds every file already, and rsync then removes each one. A path the guard cannot read is refused too.
/// Last, does it hold another known install ([`holds_another_install`]): its files would be moved with this game's. A
/// list that could not be read is not a refusal here; the delete refuses it.
fn source_refusal(
    windows: bool,
    guard: &RemovalGuard,
    app_name: &str,
    old_install_path: &str,
    new_install_path: &str,
) -> Option<(&'static str, String)> {
    // The destination as this host's filesystem reads it: the movers' own on every real run.
    let destination = destination_of(cfg!(windows), new_install_path, old_install_path);
    let mut sources = vec![old_install_path.to_string()];
    if let Ok(named) = std::fs::canonicalize(old_install_path) {
        sources.push(named.to_string_lossy().into_owned());
    }
    let asked = [
        (SOURCE_PROTECTED, guard.protected_roots.clone()),
        (
            DESTINATION_OVERLAPS,
            destination
                .into_iter()
                .chain([new_install_path.to_string()])
                .collect(),
        ),
    ];
    for (answer, protected_roots) in asked {
        // A caller that protects nothing asks nothing: the guard reads an empty list as no anchor at all.
        if protected_roots.is_empty() {
            continue;
        }
        let request = Request {
            targets: sources
                .iter()
                .map(|path| Target {
                    id: app_name.to_string(),
                    path: on_current_drive(path.clone()),
                    kind: TargetKind::GameInstall,
                    trust_root: None,
                    executable: None,
                })
                .collect(),
            known_installs: Some(Vec::new()),
            self_key: Some(guard.self_key.clone()),
            protected_roots: protected_roots.into_iter().map(on_current_drive).collect(),
        };
        let reply = check_removal(&request, CaseMode::Auto);
        // A host cannot read another platform's paths: only a replay on a POSIX host asks about a win32 one.
        let unreadable_here = windows
            && !cfg!(windows)
            && reply
                .items
                .iter()
                .all(|item| matches!(item.reason, Reason::NotAbsolute | Reason::NoTrustRoot));
        if !reply.overall.allows() && !unreadable_here {
            return Some((answer, reason_category(&reply.items)));
        }
    }
    if sources
        .iter()
        .any(|source| holds_another_install(guard, source, new_install_path))
    {
        return Some((SOURCE_HOLDS_INSTALL, "nested-known-install".to_string()));
    }
    None
}

/// [`source_refusal`] as the movers answer it: one warning with the reason category, and the fixed error.
fn refuse_source(
    sink: &dyn MoveSink,
    windows: bool,
    input: &MoveInput<'_>,
    old_install_path: &str,
) -> Option<MoveOutcome> {
    let (answer, category) = source_refusal(
        windows,
        input.guard,
        input.app_name,
        old_install_path,
        input.new_install_path,
    )?;
    Some(refuse(sink, answer, &category))
}

/// Whether something other than an empty folder is at `path`. A folder that cannot be listed counts.
fn occupied(path: &Path) -> bool {
    match std::fs::read_dir(path) {
        Ok(mut entries) => entries.next().is_some(),
        Err(_) => std::fs::symlink_metadata(path).is_ok(),
    }
}

/// The destination of one move as this host's filesystem reads it, and the move's record.
struct Arrival<'a> {
    host: PathBuf,
    record: MoveRecord<'a>,
}

impl<'a> Arrival<'a> {
    fn new(input: &MoveInput<'a>, install_path: &'a str, destination: &'a str) -> Arrival<'a> {
        let host = destination_of(cfg!(windows), input.new_install_path, install_path)
            .unwrap_or_else(|| destination.to_string());
        Arrival {
            host: PathBuf::from(host),
            record: MoveRecord {
                app_folder: input.app_folder,
                runner: input.runner,
                app_name: input.app_name,
                from: install_path,
                to: destination,
            },
        }
    }

    /// Whether the mover may write into what is already at the destination: the way back, or its own unfinished move.
    /// A record outlives what it was written over, so another game recorded there since still refuses.
    fn may_merge(&self, input: &MoveInput<'_>) -> bool {
        input.putting_back
            || (self.record.matches()
                && !holds_another_install(
                    input.guard,
                    &self.host.to_string_lossy(),
                    input.new_install_path,
                ))
    }

    /// Refuses a destination strictly inside another game's install folder, before anything is probed or run. The way
    /// back and this game's own unfinished move there go on: part of the install is there already.
    fn refuse_inside_another(
        &self,
        sink: &dyn MoveSink,
        input: &MoveInput<'_>,
    ) -> Option<MoveOutcome> {
        if input.putting_back {
            return None;
        }
        let key = another_install(
            input.guard,
            &self.host.to_string_lossy(),
            input.new_install_path,
            Reason::InsideKnownInstall,
        )?;
        if self.record.matches() {
            return None;
        }
        let title = input.guard.known_titles.get(key).map(String::as_str);
        Some(refuse(
            sink,
            &destination_inside(title),
            "inside-known-install",
        ))
    }

    /// The check before anything is probed or run (CR-01).
    fn refuse_occupied(&self, sink: &dyn MoveSink, input: &MoveInput<'_>) -> Option<MoveOutcome> {
        if !occupied(&self.host) || self.may_merge(input) {
            return None;
        }
        Some(refuse(sink, DESTINATION_OCCUPIED, "destination-occupied"))
    }

    /// Removes what a killed rsync had not finished at the destination ([`find_partials`]), before this run moves
    /// anything: [`Arrival::record_start`] refreshes the date those files are judged against, so this comes first.
    /// Nothing happens unless the record of this same move says when it started, and no other known install is in the
    /// destination: the way back alone does not let it in. The delete is one `remove_tree` call with the destination as
    /// the trust root (D-30). Whatever it answers, the move goes on.
    async fn remove_partials(
        &self,
        spawner: &dyn MoveSpawner,
        sink: &dyn MoveSink,
        input: &MoveInput<'_>,
        install_path: &str,
    ) {
        let Some(started) = self.record.started() else {
            return;
        };
        let destination = self.host.to_string_lossy().into_owned();
        if holds_another_install(input.guard, &destination, input.new_install_path) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        // Dropped with this future: an aborted op stops the walk within one entry.
        let _stop = CancelOnDrop(Arc::clone(&cancel));
        let host = self.host.clone();
        let source = PathBuf::from(install_path);
        let found = tokio::task::spawn_blocking(move || {
            find_partials(&host, &source, started, TREE_SIZE_ENTRY_CAP, &|| {
                cancel.load(Ordering::Relaxed)
            })
        })
        .await
        .unwrap_or_default();
        // A path that is not UTF-8 is left: a lossy copy of it would name something else.
        let targets: Vec<Target> = found
            .iter()
            .filter_map(|path| path.to_str())
            .enumerate()
            .map(|(index, path)| Target {
                id: format!("partial-{index}"),
                path: path.to_string(),
                kind: TargetKind::GameInstall,
                trust_root: Some(destination.clone()),
                executable: None,
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let count = targets.len();
        let request = Request {
            targets,
            known_installs: input.guard.known_installs.clone(),
            self_key: Some(input.guard.self_key.clone()),
            protected_roots: input.guard.protected_roots.clone(),
        };
        let removed = spawner.remove_tree(&request).await;
        if removed.outcome == Outcome::Removed {
            sink.log(
                Level::Info,
                Prefix::Backend,
                &format!("Removed unfinished temporary files from the destination: {count}"),
            );
        } else {
            sink.log(
                Level::Warning,
                Prefix::Backend,
                &format!(
                    "Left unfinished temporary files at the destination: {}",
                    reason_category(&removed.items)
                ),
            );
        }
    }

    /// Writes the record, before the first file moves. `Some` is the refusal of a move that cannot be recorded.
    fn record_start(&self, sink: &dyn MoveSink) -> Option<MoveOutcome> {
        match self.record.write() {
            Ok(()) => None,
            Err(_) => Some(refuse(sink, RECORD_UNWRITABLE, "record-unwritable")),
        }
    }

    /// After a move that did not complete: with nothing at the destination there is nothing to take up again, and a
    /// record left behind would later vouch for whatever else turned up there.
    fn forget_if_nothing_arrived(&self) {
        if !occupied(&self.host) {
            self.record.clear();
        }
    }
}

/// A refusal made before any file moved: one warning with a fixed category, and the fixed error.
fn refuse(sink: &dyn MoveSink, answer: &str, category: &str) -> MoveOutcome {
    sink.log(
        Level::Warning,
        Prefix::Backend,
        &format!("Refused to move the install folder: {category}"),
    );
    MoveOutcome::Error {
        error: answer.to_string(),
    }
}

/// Removes the old install after a move that exited 0: `check_removal`, then `remove_tree`. Anything but a removal is
/// one warning with the reason category, and nothing else (the move is still done).
async fn remove_old_install(spawner: &dyn MoveSpawner, sink: &dyn MoveSink, request: &Request) {
    let warn = |category: &str| {
        sink.log(
            Level::Warning,
            Prefix::Backend,
            &format!("Left the old install folder in place: {category}"),
        );
    };
    let verdict = spawner.check_removal(request).await;
    if !verdict.overall.allows() {
        warn(&reason_category(&verdict.items));
        return;
    }
    let removed = spawner.remove_tree(request).await;
    if removed.outcome != Outcome::Removed {
        warn(&reason_category(&removed.items));
    }
}

// ---------------------------------------------------------------------------------------------------------
// The two moves
// ---------------------------------------------------------------------------------------------------------

/// `moveOnUnix`. `Err` is a program that could not be started where the TS rejected (the rsync or mv run itself).
pub async fn move_on_unix(
    spawner: &dyn MoveSpawner,
    sink: &Arc<dyn MoveSink>,
    input: &MoveInput<'_>,
) -> Result<MoveOutcome, StartFailure> {
    let Some(install_path) = input.install_path.filter(|p| !p.is_empty()) else {
        return Ok(no_install_path());
    };
    let Some(destination) = destination_of(false, input.new_install_path, install_path) else {
        return Ok(no_install_path());
    };
    if let Some(refused) = refuse_source(sink.as_ref(), false, input, install_path) {
        return Ok(refused);
    }
    let arrival = Arrival::new(input, install_path, &destination);
    if let Some(refused) = arrival.refuse_inside_another(sink.as_ref(), input) {
        return Ok(refused);
    }
    if let Some(refused) = arrival.refuse_occupied(sink.as_ref(), input) {
        return Ok(refused);
    }
    arrival
        .remove_partials(spawner, sink.as_ref(), input, install_path)
        .await;

    // D-35-19-07: probe the implementation, not the existence (macOS 15 ships openrsync as rsync).
    let probe_args = vec!["--version".to_string()];
    let flavour = match spawner
        .probe("rsync", &probe_args, RSYNC_PROBE_TIMEOUT)
        .await
    {
        Ok(probe) if probe.timed_out => {
            sink.log(
                Level::Error,
                Prefix::Gog,
                "Error: rsync --version timed out",
            );
            None
        }
        Ok(probe) if probe.code != Some(0) => {
            // The TS read the code in its template: a null (a signal) prints as `null`.
            let code = probe
                .code
                .map_or_else(|| "null".to_string(), |c| c.to_string());
            sink.log(
                Level::Error,
                Prefix::Gog,
                &format!("Error: rsync --version exited with code {code}"),
            );
            None
        }
        Ok(probe) => Some(if probe.stdout.to_lowercase().contains("openrsync") {
            "openrsync"
        } else {
            "gnu"
        }),
        Err(StartFailure) => {
            sink.log(
                Level::Error,
                Prefix::Gog,
                "Error: rsync could not be started",
            );
            None
        }
    };

    let Some(flavour) = flavour else {
        let mv_args = vec![
            "-f".to_string(),
            install_path.to_string(),
            destination.clone(),
        ];
        // `mv` cannot merge: into a folder that is there it would nest the install, so it is never handed one.
        if let Ok(there) = std::fs::symlink_metadata(&arrival.host) {
            if there.file_type().is_dir() {
                // CR-01 again: the probe can take 5 s, and a folder something else filled in that time is not ours.
                if let Some(refused) = arrival.refuse_occupied(sink.as_ref(), input) {
                    return Ok(refused);
                }
                return Ok(fill_existing_folder(
                    spawner,
                    sink.as_ref(),
                    input,
                    &arrival,
                    install_path,
                    destination.clone(),
                )
                .await);
            }
            return Ok(refuse(
                sink.as_ref(),
                DESTINATION_OCCUPIED,
                "destination-exists",
            ));
        }
        if let Some(refused) = arrival.record_start(sink.as_ref()) {
            return Ok(refused);
        }
        let moved = match spawner.spawn("mv", &mv_args, None).await {
            Ok(moved) => moved,
            Err(failure) => {
                arrival.forget_if_nothing_arrived();
                return Err(failure);
            }
        };
        // D-35-19-08: any failure is a non-zero exit, not specifically 1.
        if moved.code == Some(0) {
            arrival.record.complete();
            return Ok(MoveOutcome::Done {
                install_path: destination,
            });
        }
        arrival.forget_if_nothing_arrived();
        let paths = [install_path, destination.as_str(), input.new_install_path];
        sink.log(
            Level::Error,
            Prefix::Backend,
            &format!("Error: {}", scrub_paths(&moved.stderr, &paths)),
        );
        return Ok(MoveOutcome::Error {
            error: moved.stderr,
        });
    };

    let origin = format!("{install_path}/");
    // `--no-human-readable` is load-bearing on GNU: without it the digits are grouped and the byte parse reads "12".
    // openrsync implements neither that flag nor `--info=`, and prints plain digits already.
    let rsync_flags: &[&str] = if flavour == "openrsync" {
        &[
            "--archive",
            "--compress",
            "--remove-source-files",
            "--progress",
        ]
    } else {
        &[
            "--archive",
            "--compress",
            "--no-human-readable",
            "--remove-source-files",
            "--info=name,progress",
        ]
    };
    sink.log(
        Level::Info,
        Prefix::Backend,
        &format!(
            "moving command ({flavour}): rsync {} <path> <path> ",
            rsync_flags.join(" ")
        ),
    );
    let mut rsync_args: Vec<String> = rsync_flags.iter().map(|f| (*f).to_string()).collect();
    rsync_args.push(origin.clone());
    rsync_args.push(destination.clone());

    let current_file = Arc::new(Mutex::new(String::new()));
    let observer: OnData = {
        let sink = Arc::clone(sink);
        let payload_base = (input.app_name.to_string(), input.runner.to_string());
        Arc::new(move |data: &str| {
            let mut file = current_file.lock().unwrap_or_else(|e| e.into_inner());
            let read = parse_rsync_chunk(data, &mut file);
            sink.progress(json!({
                "appName": payload_base.0,
                "runner": payload_base.1,
                "status": "moving",
                "progress": {
                    "percent": read.percent,
                    "eta": read.eta,
                    "bytes": read.bytes,
                    "file": read.file
                }
            }));
        })
    };
    if let Some(refused) = arrival.record_start(sink.as_ref()) {
        return Ok(refused);
    }
    let ran = match spawner.spawn("rsync", &rsync_args, Some(observer)).await {
        Ok(ran) => ran,
        Err(failure) => {
            arrival.forget_if_nothing_arrived();
            return Err(failure);
        }
    };

    // D-35-19-08: the old folder goes only on unambiguous success. A partial transfer (23) or a signal (null) is an
    // error and keeps the original.
    if ran.code != Some(0) {
        arrival.forget_if_nothing_arrived();
        let paths = [
            origin.as_str(),
            install_path,
            destination.as_str(),
            input.new_install_path,
        ];
        sink.log(
            Level::Error,
            Prefix::Backend,
            &format!("Error: {}", scrub_paths(&ran.stderr, &paths)),
        );
        return Ok(MoveOutcome::Error { error: ran.stderr });
    }
    sink.log(
        Level::Info,
        Prefix::Backend,
        &format!("Finished Moving {}", input.title),
    );
    // D-30: through gamelib-safety, never `rm -rf`.
    let request = removal_request(
        input.guard,
        input.app_name,
        install_path,
        &destination,
        input.new_install_path,
    );
    remove_old_install(spawner, sink.as_ref(), &request).await;
    arrival.record.complete();
    Ok(MoveOutcome::Done {
        install_path: destination,
    })
}

/// The fallback's copy into a folder that is there: written into the destination itself (so the recorded path is where
/// the files are), checked, and only then is the old folder removed through `gamelib-safety`, as on Windows (WR-02).
async fn fill_existing_folder(
    spawner: &dyn MoveSpawner,
    sink: &dyn MoveSink,
    input: &MoveInput<'_>,
    arrival: &Arrival<'_>,
    install_path: &str,
    destination: String,
) -> MoveOutcome {
    if let Some(refused) = arrival.record_start(sink) {
        return refused;
    }
    sink.log(
        Level::Info,
        Prefix::Backend,
        "moving command (copy): <path> <path>",
    );
    let host = arrival.host.to_string_lossy();
    if !spawner.copy_into(install_path, &host).await {
        arrival.forget_if_nothing_arrived();
        sink.log(
            Level::Error,
            Prefix::Backend,
            "Error: the copy stopped before every file arrived; the old folder is kept",
        );
        return MoveOutcome::Error {
            error: COPY_INCOMPLETE.to_string(),
        };
    }
    if !spawner.copy_complete(install_path, &host).await {
        sink.log(
            Level::Error,
            Prefix::Backend,
            "Error: the copy does not hold every file; the old folder is kept",
        );
        return MoveOutcome::Error {
            error: COPY_INCOMPLETE.to_string(),
        };
    }
    sink.log(
        Level::Info,
        Prefix::Backend,
        &format!("Finished Moving {}", input.title),
    );
    // D-30: the copy deleted nothing, so the old folder goes through gamelib-safety.
    let request = removal_request(
        input.guard,
        input.app_name,
        install_path,
        &destination,
        input.new_install_path,
    );
    remove_old_install(spawner, sink, &request).await;
    arrival.record.complete();
    MoveOutcome::Done {
        install_path: destination,
    }
}

fn no_install_path() -> MoveOutcome {
    MoveOutcome::Error {
        error: NO_INSTALL_PATH.to_string(),
    }
}

/// `moveOnWindows`: robocopy copies the folder and its progress is read from its output; only after a good exit is the
/// old folder removed, through `gamelib-safety` (WR-02, D-30). The exit code is read by its bits (below 8 is done, 8 and
/// up answers an error, deletes nothing, and the caller records nothing, D-48 D).
pub async fn move_on_windows(
    spawner: &dyn MoveSpawner,
    sink: &Arc<dyn MoveSink>,
    input: &MoveInput<'_>,
) -> Result<MoveOutcome, StartFailure> {
    let Some(install_path) = input.install_path.filter(|p| !p.is_empty()) else {
        return Ok(no_install_path());
    };
    let Some(destination) = destination_of(true, input.new_install_path, install_path) else {
        return Ok(no_install_path());
    };
    if let Some(refused) = refuse_source(sink.as_ref(), true, input, install_path) {
        return Ok(refused);
    }
    let arrival = Arrival::new(input, install_path, &destination);
    if let Some(refused) = arrival.refuse_inside_another(sink.as_ref(), input) {
        return Ok(refused);
    }
    if let Some(refused) = arrival.refuse_occupied(sink.as_ref(), input) {
        return Ok(refused);
    }

    let args: Vec<String> = [
        install_path,
        destination.as_str(),
        "/E",
        // WR-01: robocopy's own defaults are 1,000,000 retries 30 s apart, so one file held open kept the move
        // "moving" for good. A file that still fails gives an exit of 8 or more, which keeps the source.
        "/R:2",
        "/W:5",
        "/NJH",
        "/NJS",
        "/NDL",
    ]
    .iter()
    .map(|a| (*a).to_string())
    .collect();

    let current_file = Arc::new(Mutex::new(String::new()));
    let observer: OnData = {
        let sink = Arc::clone(sink);
        let app_name = input.app_name.to_string();
        let runner = input.runner.to_string();
        Arc::new(move |data: &str| {
            let mut file = current_file.lock().unwrap_or_else(|e| e.into_inner());
            let (percent, file) = parse_robocopy_chunk(data, &mut file);
            // Robocopy's percent runs 0 to 100 for each file, so no figure for the whole tree can be derived from it
            // (91 review WR-02): the bytes and the ETA stay blank.
            sink.progress(json!({
                "appName": app_name,
                "runner": runner,
                "status": "moving",
                "progress": { "percent": percent, "file": file, "bytes": "", "eta": "" }
            }));
        })
    };
    if let Some(refused) = arrival.record_start(sink.as_ref()) {
        return Ok(refused);
    }
    let ran = match spawner.spawn("robocopy", &args, Some(observer)).await {
        Ok(ran) => ran,
        Err(failure) => {
            arrival.forget_if_nothing_arrived();
            return Err(failure);
        }
    };
    // D-48 D: robocopy's code is a bit set; below 8 is a move that worked (0 nothing to copy, 1 files copied, and the
    // combinations with extras and mismatches), 8 and up is a failure. A run with no code (a signal, an abort) failed.
    if !robocopy_succeeded(ran.code) {
        arrival.forget_if_nothing_arrived();
        let error = format!(
            "robocopy exited with code {}",
            ran.code
                .map_or_else(|| "null".to_string(), |c| c.to_string())
        );
        sink.log(Level::Error, Prefix::Backend, &format!("Error: {error}"));
        return Ok(MoveOutcome::Error { error });
    }
    // WR-02: the exit code alone does not say every file arrived (bit 4 is a mismatch that was skipped, and a run ended
    // from outside exits with whatever code its killer passed), so the source goes only when the copy holds it all.
    if !spawner
        .copy_complete(install_path, &arrival.host.to_string_lossy())
        .await
    {
        sink.log(
            Level::Error,
            Prefix::Backend,
            "Error: the copy does not hold every file; the old folder is kept",
        );
        return Ok(MoveOutcome::Error {
            error: COPY_INCOMPLETE.to_string(),
        });
    }
    sink.log(
        Level::Info,
        Prefix::Backend,
        &format!("Finished Moving {}", input.title),
    );
    // WR-02, D-30: robocopy only copied, so the old folder goes through gamelib-safety, never robocopy's move flag.
    let request = removal_request(
        input.guard,
        input.app_name,
        install_path,
        &destination,
        input.new_install_path,
    );
    remove_old_install(spawner, sink.as_ref(), &request).await;
    arrival.record.complete();
    Ok(MoveOutcome::Done {
        install_path: destination,
    })
}

/// Robocopy's exit code read by its bits: every code below 8 is a success.
fn robocopy_succeeded(code: Option<i32>) -> bool {
    matches!(code, Some(c) if (0..8).contains(&c))
}

// ---------------------------------------------------------------------------------------------------------
// The production spawner
// ---------------------------------------------------------------------------------------------------------

/// The production [`MoveSpawner`]: the spawn-async port (`SpawnClass::Helper` children through `gamelib-proc`) and
/// `gamelib-safety`. The deletes run on the blocking pool; the op that called holds the shutdown registrant.
pub struct LaunchMover {
    launch: Arc<LaunchCtx>,
}

impl LaunchMover {
    pub fn new(launch: Arc<LaunchCtx>) -> LaunchMover {
        LaunchMover { launch }
    }

    async fn run(
        &self,
        command: &str,
        args: &[String],
        timeout: Option<Duration>,
        on_data: Option<OnData>,
    ) -> Result<RunOutcome, StartFailure> {
        let call = SpawnAsyncArgs {
            stream_id: String::new(),
            command: command.to_string(),
            args: args.to_vec(),
            cwd: None,
            env: None,
            timeout_ms: timeout.map(|t| t.as_secs_f64() * 1000.0),
            windows_hide: true,
            observe: on_data.is_some(),
        };
        let sink: Arc<dyn OutputSink> = match on_data {
            Some(on_data) => Arc::new(CallbackSink(on_data)),
            None => Arc::new(crate::runner::stream::NullSink),
        };
        // The spawn seam's text is the OS's and can name a path: it is not kept.
        match spawn_async(&self.launch, call, sink).await {
            Ok(result) => Ok(RunOutcome {
                code: result.code,
                stdout: result.stdout,
                stderr: result.stderr,
                timed_out: result.timed_out,
            }),
            Err(_) => Err(StartFailure),
        }
    }
}

/// An [`OutputSink`] over the mover's callback.
struct CallbackSink(OnData);

impl OutputSink for CallbackSink {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        (self.0)(text);
    }
}

impl MoveSpawner for LaunchMover {
    fn probe<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout: Duration,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(self.run(command, args, Some(timeout), None))
    }

    fn spawn<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        on_data: Option<OnData>,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(self.run(command, args, None, on_data))
    }

    fn copy_complete<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool> {
        Box::pin(async move {
            let cancel = Arc::new(AtomicBool::new(false));
            let _stop = CancelOnDrop(Arc::clone(&cancel));
            let source = PathBuf::from(source);
            let destination = PathBuf::from(destination);
            tokio::task::spawn_blocking(move || copy_is_complete(&source, &destination, &cancel))
                .await
                .unwrap_or(false)
        })
    }

    fn copy_into<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool> {
        Box::pin(async move {
            let cancel = Arc::new(AtomicBool::new(false));
            // Dropped with this future: an aborted op stops the copy within one entry or one chunk.
            let _stop = CancelOnDrop(Arc::clone(&cancel));
            let source = PathBuf::from(source);
            let destination = PathBuf::from(destination);
            tokio::task::spawn_blocking(move || {
                copy_into(&source, &destination, TREE_SIZE_ENTRY_CAP, &cancel)
            })
            .await
            .unwrap_or(false)
        })
    }

    fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply> {
        Box::pin(async move {
            let request = request.clone();
            tokio::task::spawn_blocking(move || check_removal(&request, CaseMode::Auto))
                .await
                .unwrap_or(Reply {
                    overall: Tri::Unknown,
                    items: Vec::new(),
                })
        })
    }

    fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
        Box::pin(async move {
            let request = request.clone();
            tokio::task::spawn_blocking(move || remove_tree(&request, CaseMode::Auto))
                .await
                .unwrap_or(RemoveReply {
                    overall: Tri::Unknown,
                    items: Vec::new(),
                    outcome: Outcome::Failed,
                })
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted spawner (tests)
// ---------------------------------------------------------------------------------------------------------

/// A [`MoveSpawner`] that spawns and deletes nothing: each run is answered from a script and each call is recorded, so a
/// replay compares the argv, the timeouts and the safety requests with what the TypeScript recorded.
#[cfg(feature = "testing")]
pub mod scripted {
    use super::*;
    use std::collections::VecDeque;

    /// What one scripted run does.
    #[derive(Debug, Clone)]
    pub struct ScriptedRun {
        /// The chunks the observer sees, in order.
        pub chunks: Vec<(Pipe, String)>,
        pub code: Option<i32>,
        /// Text added to the stderr the result carries, after the stderr chunks.
        pub stderr: String,
        pub timed_out: bool,
        /// The program could not be started.
        pub cannot_start: bool,
    }

    impl ScriptedRun {
        /// A run that exits with `code` and prints nothing.
        pub fn exiting(code: Option<i32>) -> ScriptedRun {
            ScriptedRun {
                chunks: Vec::new(),
                code,
                stderr: String::new(),
                timed_out: false,
                cannot_start: false,
            }
        }

        pub fn with_chunks(mut self, chunks: Vec<(Pipe, String)>) -> ScriptedRun {
            self.chunks = chunks;
            self
        }

        pub fn with_stderr(mut self, stderr: &str) -> ScriptedRun {
            self.stderr = stderr.to_string();
            self
        }

        pub fn timing_out(mut self) -> ScriptedRun {
            self.timed_out = true;
            self.code = None;
            self
        }

        pub fn not_started() -> ScriptedRun {
            ScriptedRun {
                cannot_start: true,
                ..ScriptedRun::exiting(None)
            }
        }
    }

    /// What `check_removal` and `remove_tree` answer.
    #[derive(Debug, Clone)]
    pub struct ScriptedRemoval {
        pub check: Tri,
        pub check_reason: Reason,
        pub outcome: Outcome,
    }

    impl Default for ScriptedRemoval {
        fn default() -> ScriptedRemoval {
            ScriptedRemoval {
                check: Tri::Yes,
                check_reason: Reason::Ok,
                outcome: Outcome::Removed,
            }
        }
    }

    /// One call the mover made.
    #[derive(Debug, Clone, PartialEq)]
    pub enum MoveCall {
        Probe {
            command: String,
            args: Vec<String>,
            timeout_ms: u128,
        },
        Spawn {
            command: String,
            args: Vec<String>,
        },
        Check(Value),
        Remove(Value),
    }

    #[derive(Default)]
    struct State {
        probes: VecDeque<ScriptedRun>,
        spawns: VecDeque<ScriptedRun>,
        calls: Vec<MoveCall>,
        misses: Vec<MoveCall>,
    }

    pub struct ScriptedMover {
        state: Mutex<State>,
        removal: ScriptedRemoval,
        /// What `copy_complete` and `copy_into` answer; not recorded calls.
        incomplete_copy: bool,
    }

    fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    impl ScriptedMover {
        pub fn new() -> ScriptedMover {
            ScriptedMover {
                state: Mutex::new(State::default()),
                removal: ScriptedRemoval::default(),
                incomplete_copy: false,
            }
        }

        /// The copy check finds a file missing at the destination, and the fallback's copy stops (by default the copy
        /// holds everything).
        pub fn with_incomplete_copy(mut self) -> ScriptedMover {
            self.incomplete_copy = true;
            self
        }

        /// The next probe is answered with `run`.
        pub fn probing(self, run: ScriptedRun) -> ScriptedMover {
            locked(&self.state).probes.push_back(run);
            self
        }

        /// The next spawn is answered with `run`.
        pub fn spawning(self, run: ScriptedRun) -> ScriptedMover {
            locked(&self.state).spawns.push_back(run);
            self
        }

        pub fn removing(mut self, removal: ScriptedRemoval) -> ScriptedMover {
            self.removal = removal;
            self
        }

        /// Every call so far, in order.
        pub fn calls(&self) -> Vec<MoveCall> {
            locked(&self.state).calls.clone()
        }

        /// Every call no script step answered: a default answer would hide a missing script.
        pub fn misses(&self) -> Vec<MoveCall> {
            locked(&self.state).misses.clone()
        }

        /// How many scripted runs were never used.
        pub fn unconsumed(&self) -> usize {
            let state = locked(&self.state);
            state.probes.len() + state.spawns.len()
        }

        fn answer(run: ScriptedRun, on_data: Option<&OnData>) -> Result<RunOutcome, StartFailure> {
            if run.cannot_start {
                return Err(StartFailure);
            }
            let mut stdout = String::new();
            let mut stderr = String::new();
            for (pipe, text) in &run.chunks {
                if let Some(on_data) = on_data {
                    on_data(text);
                }
                match pipe {
                    Pipe::Stdout => stdout.push_str(text),
                    Pipe::Stderr => stderr.push_str(text),
                }
            }
            stderr.push_str(&run.stderr);
            Ok(RunOutcome {
                code: run.code,
                stdout,
                stderr,
                timed_out: run.timed_out,
            })
        }
    }

    impl Default for ScriptedMover {
        fn default() -> ScriptedMover {
            ScriptedMover::new()
        }
    }

    impl MoveSpawner for ScriptedMover {
        fn probe<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            timeout: Duration,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            let call = MoveCall::Probe {
                command: command.to_string(),
                args: args.to_vec(),
                timeout_ms: timeout.as_millis(),
            };
            let mut state = locked(&self.state);
            state.calls.push(call.clone());
            let answer = match state.probes.pop_front() {
                Some(run) => ScriptedMover::answer(run, None),
                None => {
                    state.misses.push(call);
                    Err(StartFailure)
                }
            };
            Box::pin(async move { answer })
        }

        fn spawn<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            on_data: Option<OnData>,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            let call = MoveCall::Spawn {
                command: command.to_string(),
                args: args.to_vec(),
            };
            let mut state = locked(&self.state);
            state.calls.push(call.clone());
            let answer = match state.spawns.pop_front() {
                Some(run) => ScriptedMover::answer(run, on_data.as_ref()),
                None => {
                    state.misses.push(call);
                    Err(StartFailure)
                }
            };
            Box::pin(async move { answer })
        }

        fn copy_complete<'a>(
            &'a self,
            _source: &'a str,
            _destination: &'a str,
        ) -> MoveFuture<'a, bool> {
            let complete = !self.incomplete_copy;
            Box::pin(async move { complete })
        }

        fn copy_into<'a>(
            &'a self,
            _source: &'a str,
            _destination: &'a str,
        ) -> MoveFuture<'a, bool> {
            let copied = !self.incomplete_copy;
            Box::pin(async move { copied })
        }

        fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply> {
            locked(&self.state).calls.push(MoveCall::Check(
                serde_json::to_value(request).unwrap_or(Value::Null),
            ));
            let reply = Reply {
                overall: self.removal.check,
                items: vec![gamelib_safety::wire::Item {
                    id: request
                        .targets
                        .first()
                        .map(|t| t.id.clone())
                        .unwrap_or_default(),
                    verdict: self.removal.check,
                    reason: self.removal.check_reason,
                    other_key: None,
                    is_link: false,
                    absent: false,
                }],
            };
            Box::pin(async move { reply })
        }

        fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
            locked(&self.state).calls.push(MoveCall::Remove(
                serde_json::to_value(request).unwrap_or(Value::Null),
            ));
            let failed = self.removal.outcome == Outcome::Failed;
            let reply = RemoveReply {
                overall: Tri::Yes,
                items: vec![gamelib_safety::wire::Item {
                    id: request
                        .targets
                        .first()
                        .map(|t| t.id.clone())
                        .unwrap_or_default(),
                    verdict: if failed { Tri::No } else { Tri::Yes },
                    reason: if failed {
                        Reason::DeleteFailed
                    } else {
                        Reason::Ok
                    },
                    other_key: None,
                    is_link: false,
                    absent: false,
                }],
                outcome: self.removal.outcome,
            };
            Box::pin(async move { reply })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scripted::{MoveCall, ScriptedMover, ScriptedRemoval, ScriptedRun};
    use super::*;

    #[derive(Default)]
    struct Recorded {
        logs: Mutex<Vec<(Level, Prefix, String)>>,
        progress: Mutex<Vec<Value>>,
    }

    impl MoveSink for Recorded {
        fn log(&self, level: Level, prefix: Prefix, text: &str) {
            self.logs
                .lock()
                .unwrap()
                .push((level, prefix, text.to_string()));
        }
        fn progress(&self, payload: Value) {
            self.progress.lock().unwrap().push(payload);
        }
    }

    fn guard() -> RemovalGuard {
        RemovalGuard {
            self_key: "legendary:app".to_string(),
            same_game: Vec::new(),
            known_installs: Some(Vec::new()),
            known_titles: BTreeMap::new(),
            protected_roots: Vec::new(),
            trust_root: None,
        }
    }

    fn app_folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn input<'a>(
        guard: &'a RemovalGuard,
        install_path: Option<&'a str>,
        app: &'a tempfile::TempDir,
    ) -> MoveInput<'a> {
        MoveInput {
            app_name: "app",
            runner: "legendary",
            title: "A Game",
            install_path,
            new_install_path: "/new",
            guard,
            app_folder: app.path(),
            putting_back: false,
        }
    }

    fn block_on<F: Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn a_gnu_progress_chunk_reads_a_file_name_then_the_progress_lines() {
        let mut file = String::new();
        let first = parse_rsync_chunk("data/pak0.bin\n", &mut file);
        assert_eq!(
            first,
            RsyncProgress {
                percent: json!(0),
                eta: String::new(),
                bytes: "0".into(),
                file: "data/pak0.bin".into()
            }
        );
        // The chunk is trimmed first, so a lone progress line loses its leading spaces and its byte count (the TS).
        let lone = parse_rsync_chunk(
            "     12582912  25%   10.50MB/s    0:00:03 (xfr#1, to-chk=2/4)\n",
            &mut file,
        );
        assert_eq!(lone.percent, json!(25));
        assert_eq!(lone.eta, "0:00:03");
        assert_eq!(lone.bytes, "0");
        assert_eq!(lone.file, "data/pak0.bin");
    }

    #[test]
    fn an_openrsync_chunk_with_a_name_and_a_progress_line_reads_both() {
        let mut file = String::new();
        let both = parse_rsync_chunk(
            "data/pak1.bin\n     25165824 100%   11.00MB/s    0:00:00 (xfr#2, to-chk=1/4)\n",
            &mut file,
        );
        assert_eq!(both.percent, json!(100));
        assert_eq!(both.eta, "0:00:00");
        assert_eq!(both.bytes, "24 MiB");
        assert_eq!(both.file, "data/pak1.bin");
    }

    #[test]
    fn a_line_with_a_colon_and_no_percent_is_not_a_file_name() {
        // The TS rule: a name holds no `%` and no `:` and does not start with a space.
        let mut file = "kept.bin".to_string();
        let read = parse_rsync_chunk("note: something 0:00:03", &mut file);
        assert_eq!(read.file, "kept.bin");
        assert_eq!(read.eta, "0:00:03");
        assert_eq!(read.percent, json!(0));
    }

    #[test]
    fn a_filename_line_resets_the_metrics_of_the_chunk() {
        let mut file = String::new();
        let read = parse_rsync_chunk("     100  50%   1MB/s    0:00:01\nnext.bin\n", &mut file);
        assert_eq!(read.percent, json!(0));
        assert_eq!(read.eta, "");
        assert_eq!(read.bytes, "0");
        assert_eq!(read.file, "next.bin");
    }

    #[test]
    fn a_robocopy_chunk_reads_the_first_percent_and_the_name_it_ends_with() {
        let mut file = String::new();
        let (percent, name) = parse_robocopy_chunk("\n  0.0%\r  25%\r  100%\r", &mut file);
        assert_eq!(percent, json!(0));
        assert_eq!(name, "");
        let (percent, name) = parse_robocopy_chunk("C:\\Games\\Oracle\\data\\pak0.bin", &mut file);
        assert_eq!(percent, json!(0));
        assert_eq!(name, "C:\\Games\\Oracle\\data\\pak0.bin");
        // A chunk that spells no name keeps the last one.
        let (percent, name) = parse_robocopy_chunk("  50%\r", &mut file);
        assert_eq!(percent, json!(50));
        assert_eq!(name, "C:\\Games\\Oracle\\data\\pak0.bin");
    }

    #[test]
    fn scrubbing_names_the_longer_path_first() {
        assert_eq!(
            scrub_paths("a /x/y/z b /x/y c", &["/x/y", "/x/y/z"]),
            "a <path> b <path> c"
        );
    }

    #[test]
    fn a_missing_install_path_or_a_folder_without_a_name_is_the_ts_error() {
        let guard = guard();
        let app = app_folder();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let mover = ScriptedMover::new();
        for path in [None, Some(""), Some("/")] {
            let got = block_on(move_on_unix(&mover, &sink, &input(&guard, path, &app))).unwrap();
            assert_eq!(got, no_install_path());
            let got = block_on(move_on_windows(&mover, &sink, &input(&guard, path, &app))).unwrap();
            assert_eq!(got, no_install_path());
        }
        assert!(mover.calls().is_empty());
    }

    /// The destination and the answered path are joined for the platform the move runs on, never the host (G-91-1 G2).
    #[test]
    fn the_destination_is_joined_for_the_target_platform_on_every_host() {
        let guard = guard();
        let app = app_folder();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let with_base = |base: &'static str, install: &'static str| MoveInput {
            app_name: "app",
            runner: "legendary",
            title: "A Game",
            install_path: Some(install),
            new_install_path: base,
            guard: &guard,
            app_folder: app.path(),
            putting_back: false,
        };

        // robocopy: win32 rules, a UNC root kept, forward slashes and a trailing separator accepted.
        for (base, install, want) in [
            (
                "\\\\nas\\games",
                "C:\\Games\\Old\\app",
                "\\\\nas\\games\\app",
            ),
            ("D:/Moved", "C:\\Games\\Old\\app", "D:\\Moved\\app"),
            ("/new", "C:\\Games\\app\\", "\\new\\app"),
            ("/new", "//server/share/Games/app", "\\new\\app"),
        ] {
            // A Windows host asks the share itself, and a server that does not answer refuses the move.
            let unc = |path: &str| path.starts_with("\\\\") || path.starts_with("//");
            if cfg!(windows) && (unc(base) || unc(install)) {
                continue;
            }
            let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(1)));
            let got = block_on(move_on_windows(&mover, &sink, &with_base(base, install))).unwrap();
            assert_eq!(
                got,
                MoveOutcome::Done {
                    install_path: want.into()
                },
                "{base} {install}"
            );
            let calls = mover.calls();
            assert!(
                matches!(&calls[0], MoveCall::Spawn { command, args } if command == "robocopy" && args[1] == want),
                "{base} {install}: {calls:?}"
            );
        }
        // A root has no folder name: nothing runs.
        for install in ["C:\\", "\\\\server\\share"] {
            let mover = ScriptedMover::new();
            let got =
                block_on(move_on_windows(&mover, &sink, &with_base("/new", install))).unwrap();
            assert_eq!(got, no_install_path(), "{install}");
            assert!(mover.calls().is_empty(), "{install}");
        }

        // mv: posix rules, a trailing slash accepted, a `..` leaf has no name.
        let mover = ScriptedMover::new()
            .probing(ScriptedRun::exiting(Some(127)))
            .spawning(ScriptedRun::exiting(Some(0)));
        let got = block_on(move_on_unix(&mover, &sink, &with_base("/new", "/old/app/"))).unwrap();
        assert_eq!(
            got,
            MoveOutcome::Done {
                install_path: "/new/app".into()
            }
        );
        let calls = mover.calls();
        assert!(
            matches!(&calls[1], MoveCall::Spawn { command, args } if command == "mv" && args[2] == "/new/app"),
            "{calls:?}"
        );
        let mover = ScriptedMover::new();
        let got = block_on(move_on_unix(&mover, &sink, &with_base("/new", "/old/.."))).unwrap();
        assert_eq!(got, no_install_path());
        assert!(mover.calls().is_empty());
    }

    #[test]
    fn a_good_rsync_removes_the_old_folder_through_the_safety_calls() {
        let guard = guard();
        let app = app_folder();
        let recorded = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded.clone();
        let mover = ScriptedMover::new()
            .probing(ScriptedRun::exiting(Some(0)).with_chunks(vec![(
                Pipe::Stdout,
                "rsync  version 3.2.7  protocol version 31\n".into(),
            )]))
            .spawning(
                ScriptedRun::exiting(Some(0))
                    .with_chunks(vec![(Pipe::Stdout, "data/a.bin\n".into())]),
            );
        let got = block_on(move_on_unix(
            &mover,
            &sink,
            &input(&guard, Some("/old/app"), &app),
        ))
        .unwrap();
        assert_eq!(
            got,
            MoveOutcome::Done {
                install_path: "/new/app".into()
            }
        );
        let calls = mover.calls();
        assert!(matches!(
            &calls[0],
            MoveCall::Probe {
                timeout_ms: 5000,
                ..
            }
        ));
        assert!(matches!(&calls[1], MoveCall::Spawn { command, .. } if command == "rsync"));
        let MoveCall::Check(check) = &calls[2] else {
            panic!("the delete starts with the check: {calls:?}")
        };
        assert!(matches!(&calls[3], MoveCall::Remove(remove) if remove == check));
        assert_eq!(calls.len(), 4);
        assert_eq!(check["targets"][0]["path"], "/old/app");
        assert_eq!(check["targets"][0]["kind"], "game-install");
        assert_eq!(check["protectedRoots"], json!(["/new/app", "/new"]));
        assert_eq!(check["selfKey"], "legendary:app");
        let progress = recorded.progress.lock().unwrap();
        assert_eq!(progress.len(), 1);
        assert_eq!(progress[0]["progress"]["file"], "data/a.bin");
    }

    #[test]
    fn a_refused_delete_leaves_the_old_folder_with_one_warning_and_the_move_is_done() {
        let guard = guard();
        let app = app_folder();
        for (check, reason, text) in [
            (Tri::No, Reason::NestedKnownInstall, "nested-known-install"),
            (
                Tri::Unknown,
                Reason::KnownInstallsUnreadable,
                "known-installs-unreadable",
            ),
        ] {
            let recorded = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded.clone();
            let mover = ScriptedMover::new()
                .probing(
                    ScriptedRun::exiting(Some(0))
                        .with_chunks(vec![(Pipe::Stdout, "rsync  version 3.2.7\n".into())]),
                )
                .spawning(ScriptedRun::exiting(Some(0)))
                .removing(ScriptedRemoval {
                    check,
                    check_reason: reason,
                    ..ScriptedRemoval::default()
                });
            let got = block_on(move_on_unix(
                &mover,
                &sink,
                &input(&guard, Some("/old/app"), &app),
            ))
            .unwrap();
            assert_eq!(
                got,
                MoveOutcome::Done {
                    install_path: "/new/app".into()
                }
            );
            // The check ran, the delete did not.
            assert!(mover
                .calls()
                .iter()
                .all(|c| !matches!(c, MoveCall::Remove(_))));
            let logs = recorded.logs.lock().unwrap();
            let warnings: Vec<&String> = logs
                .iter()
                .filter(|(level, _, _)| *level == Level::Warning)
                .map(|(_, _, text)| text)
                .collect();
            assert_eq!(
                warnings,
                [&format!("Left the old install folder in place: {text}")]
            );
        }
    }

    #[test]
    fn a_failed_rsync_never_reaches_the_delete() {
        let guard = guard();
        let app = app_folder();
        let recorded = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded.clone();
        for code in [Some(23), None, Some(1)] {
            let mover = ScriptedMover::new()
                .probing(
                    ScriptedRun::exiting(Some(0))
                        .with_chunks(vec![(Pipe::Stdout, "rsync  version 3.2.7\n".into())]),
                )
                .spawning(ScriptedRun::exiting(code).with_stderr("rsync error /old/app\n"));
            let got = block_on(move_on_unix(
                &mover,
                &sink,
                &input(&guard, Some("/old/app"), &app),
            ))
            .unwrap();
            assert_eq!(
                got,
                MoveOutcome::Error {
                    error: "rsync error /old/app\n".into()
                }
            );
            assert!(mover
                .calls()
                .iter()
                .all(|c| !matches!(c, MoveCall::Check(_) | MoveCall::Remove(_))));
        }
        // The line names no path.
        let logs = recorded.logs.lock().unwrap();
        assert!(logs
            .iter()
            .any(|(_, _, text)| text == "Error: rsync error <path>\n"));
    }

    #[test]
    fn a_failing_probe_falls_back_to_mv() {
        let guard = guard();
        let app = app_folder();
        let recorded = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded.clone();
        for probe in [
            ScriptedRun::exiting(Some(127)),
            ScriptedRun::exiting(None).timing_out(),
            ScriptedRun::not_started(),
        ] {
            let mover = ScriptedMover::new()
                .probing(probe)
                .spawning(ScriptedRun::exiting(Some(0)));
            let got = block_on(move_on_unix(
                &mover,
                &sink,
                &input(&guard, Some("/old/app"), &app),
            ))
            .unwrap();
            assert_eq!(
                got,
                MoveOutcome::Done {
                    install_path: "/new/app".into()
                }
            );
            let calls = mover.calls();
            assert!(
                matches!(&calls[1], MoveCall::Spawn { command, args } if command == "mv" && args == &["-f", "/old/app", "/new/app"])
            );
            assert_eq!(calls.len(), 2);
        }
    }

    /// 91 review WR-02: robocopy's percent is per file, so two files that each reach 100% send blank bytes and a blank ETA.
    #[test]
    fn a_robocopy_chunk_sends_blank_bytes_and_a_blank_eta() {
        let guard = guard();
        let app = app_folder();
        let recorded = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded.clone();
        let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(1)).with_chunks(vec![
            (Pipe::Stdout, "C:\\Games\\app\\one.bin".to_string()),
            (Pipe::Stdout, "\n  100%\r".to_string()),
            (Pipe::Stdout, "C:\\Games\\app\\two.bin".to_string()),
            (Pipe::Stdout, "\n  100%\r".to_string()),
        ]));
        let got = block_on(move_on_windows(
            &mover,
            &sink,
            &input(&guard, Some("/old/app"), &app),
        ))
        .unwrap();
        assert!(matches!(got, MoveOutcome::Done { .. }));
        let progress = recorded.progress.lock().unwrap();
        assert_eq!(progress.len(), 4);
        assert_eq!(progress[3]["progress"]["percent"], json!(100));
        assert_eq!(
            progress[3]["progress"]["file"],
            json!("C:\\Games\\app\\two.bin")
        );
        for message in progress.iter() {
            assert_eq!(message["progress"]["bytes"], json!(""), "{message}");
            assert_eq!(message["progress"]["eta"], json!(""), "{message}");
        }
    }

    #[test]
    fn the_size_walk_sums_files_follows_no_link_and_gives_up_past_its_cap() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a").join("b")).unwrap();
        std::fs::write(root.join("one.bin"), vec![0u8; 600]).unwrap();
        std::fs::write(root.join("a").join("b").join("two.bin"), vec![0u8; 400]).unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("big.bin"), vec![0u8; 9999]).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), root.join("link-to-dir")).unwrap();
            std::os::unix::fs::symlink(outside.path().join("big.bin"), root.join("link")).unwrap();
        }
        let go = AtomicBool::new(false);
        assert_eq!(walk_size(root, TREE_SIZE_ENTRY_CAP, &go), Some(1000));
        // Entries: one.bin, a, b, two.bin (and the two links on unix): a cap below that is no size.
        assert_eq!(walk_size(root, 3, &go), None);
        assert_eq!(
            walk_size(&root.join("missing"), TREE_SIZE_ENTRY_CAP, &go),
            None
        );
        let stop = AtomicBool::new(true);
        assert_eq!(walk_size(root, TREE_SIZE_ENTRY_CAP, &stop), None);
    }

    /// D-48 D and WR-02: the argv copies the subfolders and has neither a purge flag nor the move flag, so a file already
    /// in the destination that the install does not have survives (the TS passed `/MIR`) and robocopy deletes nothing
    /// itself (the old folder goes through gamelib-safety after a good exit).
    #[test]
    fn the_robocopy_argv_copies_with_e_and_never_purges() {
        let guard = guard();
        let app = app_folder();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(1)));
        block_on(move_on_windows(
            &mover,
            &sink,
            &input(&guard, Some("/old/app"), &app),
        ))
        .unwrap();
        let calls = mover.calls();
        let MoveCall::Spawn { command, args } = &calls[0] else {
            panic!("a robocopy run expected first: {calls:?}")
        };
        assert_eq!(command, "robocopy");
        assert_eq!(
            args,
            &[
                "/old/app",
                "\\new\\app",
                "/E",
                "/R:2",
                "/W:5",
                "/NJH",
                "/NJS",
                "/NDL"
            ]
        );
        for purge in [concat!("/M", "IR"), "/PURGE", concat!("/MO", "VE")] {
            assert!(
                !args.iter().any(|a| a.eq_ignore_ascii_case(purge)),
                "{purge}"
            );
        }
    }

    /// D-48 D: robocopy's exit code is a bit set, not a boolean. Every code below 8 is a move that worked (0 nothing to
    /// copy, 1 files copied, 2 extras, 3 and 7 combinations: a re-run into a destination that already holds the files
    /// is among them); 8 and up, or a run with no code, failed.
    #[test]
    fn a_robocopy_exit_code_is_read_by_its_bits() {
        let guard = guard();
        let app = app_folder();
        for code in [Some(0), Some(1), Some(2), Some(3), Some(7)] {
            let recorded = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded.clone();
            let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(code));
            let got = block_on(move_on_windows(
                &mover,
                &sink,
                &input(&guard, Some("/old/app"), &app),
            ))
            .unwrap();
            // Node's `path.win32.join('/new', 'app')`, whatever host this runs on.
            assert_eq!(
                got,
                MoveOutcome::Done {
                    install_path: "\\new\\app".into()
                },
                "{code:?}"
            );
            let calls = mover.calls();
            // WR-02: robocopy copied; the old folder goes through the safety check and the removal, in that order.
            assert_eq!(calls.len(), 3, "{code:?}: {calls:?}");
            assert!(
                matches!(&calls[0], MoveCall::Spawn { args, .. } if args[1] == "\\new\\app"),
                "robocopy's destination is the answered path"
            );
            let MoveCall::Check(check) = &calls[1] else {
                panic!("{code:?}: the safety check follows the copy: {calls:?}")
            };
            assert!(matches!(&calls[2], MoveCall::Remove(remove) if remove == check));
            assert_eq!(check["targets"][0]["path"], "/old/app");
            assert_eq!(check["targets"][0]["kind"], "game-install");
            assert_eq!(check["protectedRoots"], json!(["\\new\\app", "/new"]));
            let logs = recorded.logs.lock().unwrap();
            assert_eq!(
                *logs,
                [(
                    Level::Info,
                    Prefix::Backend,
                    "Finished Moving A Game".to_string()
                )],
                "{code:?}"
            );
        }
    }

    #[test]
    fn a_robocopy_exit_of_eight_or_more_is_an_error_and_names_the_code() {
        let guard = guard();
        let app = app_folder();
        for (code, text) in [
            (Some(8), "robocopy exited with code 8"),
            (Some(16), "robocopy exited with code 16"),
            (None, "robocopy exited with code null"),
        ] {
            let recorded = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded.clone();
            let mover = ScriptedMover::new()
                .spawning(ScriptedRun::exiting(code).with_stderr("ERROR 5 Access is denied.\n"));
            let got = block_on(move_on_windows(
                &mover,
                &sink,
                &input(&guard, Some("/old/app"), &app),
            ))
            .unwrap();
            assert_eq!(
                got,
                MoveOutcome::Error {
                    error: text.to_string()
                },
                "{code:?}"
            );
            let logs = recorded.logs.lock().unwrap();
            assert_eq!(
                *logs,
                [(Level::Error, Prefix::Backend, format!("Error: {text}"))],
                "{code:?}: no Finished Moving line"
            );
            assert_eq!(
                mover.calls().len(),
                1,
                "{code:?}: no safety call, nothing deletes"
            );
        }
    }

    /// WR-02: a copy that worked but a delete the safety check refuses leaves the old folder with the one fixed warning,
    /// and the move is still done (as the unix move is).
    #[test]
    fn a_refused_windows_delete_leaves_the_old_folder_with_one_warning_and_the_move_is_done() {
        let guard = guard();
        let app = app_folder();
        let recorded = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded.clone();
        let mover = ScriptedMover::new()
            .spawning(ScriptedRun::exiting(Some(1)))
            .removing(ScriptedRemoval {
                check: Tri::No,
                check_reason: Reason::NestedKnownInstall,
                ..ScriptedRemoval::default()
            });
        let got = block_on(move_on_windows(
            &mover,
            &sink,
            &input(&guard, Some("/old/app"), &app),
        ))
        .unwrap();
        assert_eq!(
            got,
            MoveOutcome::Done {
                install_path: "\\new\\app".into()
            }
        );
        let calls = mover.calls();
        assert_eq!(
            calls.len(),
            2,
            "the check ran, the delete did not: {calls:?}"
        );
        assert!(matches!(&calls[1], MoveCall::Check(_)));
        let logs = recorded.logs.lock().unwrap();
        let warnings: Vec<&String> = logs
            .iter()
            .filter(|(level, _, _)| *level == Level::Warning)
            .map(|(_, _, text)| text)
            .collect();
        assert_eq!(
            warnings,
            ["Left the old install folder in place: nested-known-install"]
        );
    }

    /// A temporary folder holding an install and a destination, with paths that are absolute on this host.
    struct Folders {
        root: tempfile::TempDir,
        old: String,
        base: String,
    }

    fn folders() -> Folders {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("old").join("app");
        let base = root.path().join("new");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("a.bin"), "a").unwrap();
        std::fs::create_dir_all(&base).unwrap();
        Folders {
            old: old.to_str().unwrap().to_string(),
            base: base.to_str().unwrap().to_string(),
            root,
        }
    }

    impl Folders {
        fn input<'a>(&'a self, guard: &'a RemovalGuard) -> MoveInput<'a> {
            MoveInput {
                app_name: "app",
                runner: "legendary",
                title: "A Game",
                install_path: Some(&self.old),
                new_install_path: &self.base,
                guard,
                app_folder: self.root.path(),
                putting_back: false,
            }
        }

        fn destination(&self) -> PathBuf {
            Path::new(&self.base).join("app")
        }

        fn records(&self) -> usize {
            std::fs::read_dir(self.root.path().join(crate::move_record::MOVE_RECORDS_DIR))
                .map(|entries| entries.count())
                .unwrap_or(0)
        }
    }

    fn rsync_found() -> ScriptedRun {
        ScriptedRun::exiting(Some(0))
            .with_chunks(vec![(Pipe::Stdout, "rsync  version 3.2.7\n".into())])
    }

    fn occupied_error() -> MoveOutcome {
        MoveOutcome::Error {
            error: DESTINATION_OCCUPIED.to_string(),
        }
    }

    #[test]
    fn a_destination_that_is_not_an_empty_folder_runs_nothing_on_either_mover() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        for what in ["a folder with a file", "a folder with a folder", "a file"] {
            let folders = folders();
            let destination = folders.destination();
            match what {
                "a file" => std::fs::write(&destination, "x").unwrap(),
                "a folder with a file" => {
                    std::fs::create_dir(&destination).unwrap();
                    std::fs::write(destination.join("theirs.bin"), "theirs").unwrap();
                }
                _ => std::fs::create_dir_all(destination.join("sub")).unwrap(),
            }
            let mover = ScriptedMover::new();
            let input = folders.input(&guard);
            assert_eq!(
                block_on(move_on_unix(&mover, &sink, &input)).unwrap(),
                occupied_error(),
                "{what}"
            );
            assert_eq!(
                block_on(move_on_windows(&mover, &sink, &input)).unwrap(),
                occupied_error(),
                "{what}"
            );
            assert!(mover.calls().is_empty(), "{what}: {:?}", mover.calls());
            assert_eq!(folders.records(), 0, "{what}");
        }
    }

    /// The fallback never hands `mv` a folder that is there (it would nest the install): a folder CR-01 lets a mover
    /// write into is filled in-process, then the old folder goes through the guarded delete.
    ///
    /// Unix only: the rsync probe and the `mv` fallback are [`move_on_unix`]'s own. Windows moves with robocopy, which
    /// merges, and never runs this mover; over a `C:\\` folder its posix destination rule builds a path no host holds.
    #[cfg(unix)]
    #[test]
    fn the_fallback_fills_a_folder_it_may_merge_into_and_never_hands_mv_an_existing_one() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let record = |folders: &Folders| {
            MoveRecord {
                app_folder: folders.root.path(),
                runner: "legendary",
                app_name: "app",
                from: &folders.old,
                to: folders.destination().to_str().unwrap(),
            }
            .write()
            .unwrap();
        };
        let kinds = |mover: &ScriptedMover| -> Vec<&'static str> {
            mover
                .calls()
                .iter()
                .map(|call| match call {
                    MoveCall::Probe { .. } => "probe",
                    MoveCall::Spawn { .. } => "spawn",
                    MoveCall::Check(_) => "check",
                    MoveCall::Remove(_) => "remove",
                })
                .collect()
        };

        // (i) The game's own recorded folder, holding part of the copy.
        let folders = self::folders();
        std::fs::create_dir(folders.destination()).unwrap();
        std::fs::write(folders.destination().join("a.bin"), "a").unwrap();
        record(&folders);
        let mover = ScriptedMover::new().probing(ScriptedRun::exiting(Some(127)));
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert_eq!(
            got,
            MoveOutcome::Done {
                install_path: folders.destination().to_str().unwrap().to_string()
            }
        );
        assert_eq!(kinds(&mover), ["probe", "check", "remove"], "no mv");
        assert_eq!(folders.records(), 0);

        // (ii) The put-back goes into an unrecorded folder that has files in it.
        let folders = self::folders();
        std::fs::create_dir(folders.destination()).unwrap();
        std::fs::write(folders.destination().join("a.bin"), "a").unwrap();
        let mover = ScriptedMover::new().probing(ScriptedRun::exiting(Some(127)));
        let putting_back = MoveInput {
            putting_back: true,
            ..folders.input(&guard)
        };
        let got = block_on(move_on_unix(&mover, &sink, &putting_back)).unwrap();
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
        assert_eq!(kinds(&mover), ["probe", "check", "remove"]);

        // (iii) A recorded FILE is still refused, after the probe.
        let folders = self::folders();
        std::fs::write(folders.destination(), "x").unwrap();
        record(&folders);
        let mover = ScriptedMover::new().probing(ScriptedRun::exiting(Some(127)));
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert_eq!(got, occupied_error());
        assert_eq!(kinds(&mover), ["probe"]);

        // (iv) A copy that stops answers COPY_INCOMPLETE, keeps the source and keeps the record.
        let folders = self::folders();
        std::fs::create_dir(folders.destination()).unwrap();
        std::fs::write(folders.destination().join("a.bin"), "a").unwrap();
        record(&folders);
        let mover = ScriptedMover::new()
            .probing(ScriptedRun::exiting(Some(127)))
            .with_incomplete_copy();
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert_eq!(
            got,
            MoveOutcome::Error {
                error: COPY_INCOMPLETE.to_string()
            }
        );
        assert_eq!(kinds(&mover), ["probe"]);
        assert!(host_matches(&folders, &folders.old, &folders.base));

        // (v) An unrecorded EMPTY folder: a fallback move cut off right after `mv` made it, whose record was then cleared.
        {
            let folders = self::folders();
            std::fs::create_dir(folders.destination()).unwrap();
            let mover = ScriptedMover::new().probing(ScriptedRun::exiting(Some(127)));
            let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
            assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
            assert_eq!(kinds(&mover), ["probe", "check", "remove"]);
            assert_eq!(folders.records(), 0);
        }

        // (vi) A link to an empty folder is not a folder to copy into: refused after the probe, nothing written.
        #[cfg(unix)]
        {
            let folders = self::folders();
            let elsewhere = folders.root.path().join("elsewhere");
            std::fs::create_dir(&elsewhere).unwrap();
            std::os::unix::fs::symlink(&elsewhere, folders.destination()).unwrap();
            let mover = ScriptedMover::new().probing(ScriptedRun::exiting(Some(127)));
            let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
            assert_eq!(got, occupied_error());
            assert_eq!(kinds(&mover), ["probe"]);
            assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
        }

        // (vii) An empty folder that something else fills while the rsync probe runs is refused, not copied into.
        {
            struct Filling {
                inner: ScriptedMover,
                at: PathBuf,
            }
            impl MoveSpawner for Filling {
                fn probe<'a>(
                    &'a self,
                    command: &'a str,
                    args: &'a [String],
                    timeout: Duration,
                ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
                    std::fs::write(self.at.join("theirs.bin"), "theirs").unwrap();
                    self.inner.probe(command, args, timeout)
                }
                fn spawn<'a>(
                    &'a self,
                    command: &'a str,
                    args: &'a [String],
                    on_data: Option<OnData>,
                ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
                    self.inner.spawn(command, args, on_data)
                }
                fn copy_complete<'a>(&'a self, s: &'a str, d: &'a str) -> MoveFuture<'a, bool> {
                    self.inner.copy_complete(s, d)
                }
                fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply> {
                    self.inner.check_removal(request)
                }
                fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
                    self.inner.remove_tree(request)
                }
            }
            let folders = self::folders();
            std::fs::create_dir(folders.destination()).unwrap();
            let filling = Filling {
                inner: ScriptedMover::new().probing(ScriptedRun::exiting(Some(127))),
                at: folders.destination(),
            };
            let got = block_on(move_on_unix(&filling, &sink, &folders.input(&guard))).unwrap();
            assert_eq!(got, occupied_error());
            assert_eq!(kinds(&filling.inner), ["probe"]);
            assert_eq!(folders.records(), 0);
            assert!(folders.destination().join("theirs.bin").is_file());
        }

        // rsync copies into an empty folder.
        let folders = self::folders();
        std::fs::create_dir(folders.destination()).unwrap();
        let mover = ScriptedMover::new()
            .probing(rsync_found())
            .spawning(ScriptedRun::exiting(Some(0)));
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    }

    /// Every entry under `root` as text: its relative path, its kind and its bytes or link target.
    fn snapshot(root: &Path) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            let mut names: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            names.sort();
            for path in names {
                let name = path.strip_prefix(base).unwrap().display().to_string();
                let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
                if kind.is_dir() {
                    out.push(format!("{name}/"));
                    walk(&path, base, out);
                } else if kind.is_symlink() {
                    out.push(format!(
                        "{name} -> {}",
                        std::fs::read_link(&path).unwrap().display()
                    ));
                } else {
                    out.push(format!("{name}: {:?}", std::fs::read(&path).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }

    /// A source and an empty destination folder in one temporary folder.
    fn copy_pair() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("src");
        let destination = root.path().join("dst");
        std::fs::create_dir(&source).unwrap();
        std::fs::create_dir(&destination).unwrap();
        (root, source, destination)
    }

    fn copy_all(source: &Path, destination: &Path) -> bool {
        copy_into(
            source,
            destination,
            TREE_SIZE_ENTRY_CAP,
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn copy_into_fills_what_is_missing_replaces_a_cut_off_file_and_leaves_the_rest() {
        let (_root, source, destination) = copy_pair();
        let whole = vec![1u8; 4096];
        std::fs::write(source.join("a.bin"), &whole).unwrap();
        std::fs::create_dir(source.join("sub")).unwrap();
        std::fs::write(source.join("sub").join("b.txt"), "b\n").unwrap();
        std::fs::write(source.join("same.bin"), [b'S'; 10]).unwrap();
        std::fs::write(source.join("run.sh"), "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                source.join("run.sh"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
            std::os::unix::fs::symlink("a.bin", source.join("l")).unwrap();
        }
        std::fs::write(destination.join("a.bin"), &whole[..100]).unwrap();
        std::fs::write(destination.join("same.bin"), [b'D'; 10]).unwrap();
        std::fs::write(destination.join("theirs.txt"), "theirs\n").unwrap();
        let before = snapshot(&source);

        assert!(copy_all(&source, &destination));

        assert_eq!(std::fs::read(destination.join("a.bin")).unwrap(), whole);
        assert_eq!(
            std::fs::read_to_string(destination.join("sub").join("b.txt")).unwrap(),
            "b\n"
        );
        assert_eq!(
            std::fs::read(destination.join("same.bin")).unwrap(),
            [b'D'; 10],
            "a file of the same size has arrived and is left"
        );
        assert_eq!(
            std::fs::read_to_string(destination.join("theirs.txt")).unwrap(),
            "theirs\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(destination.join("run.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
            assert_eq!(
                std::fs::read_link(destination.join("l")).unwrap(),
                Path::new("a.bin")
            );
        }
        assert!(
            snapshot(&destination)
                .iter()
                .all(|entry| !entry.contains(".gamelib-copy-")),
            "a temporary file was left: {:?}",
            snapshot(&destination)
        );
        assert_eq!(snapshot(&source), before, "the source is untouched");
    }

    #[cfg(unix)]
    #[test]
    fn copy_into_stops_where_a_name_is_something_else_and_writes_through_no_link() {
        use std::os::unix::fs::symlink;
        let outside_file = |root: &Path| {
            let file = root.join("outside.txt");
            std::fs::write(&file, "outside\n").unwrap();
            file
        };
        let outside_folder = |root: &Path| {
            let folder = root.join("outside");
            std::fs::create_dir(&folder).unwrap();
            folder
        };

        // A longer file is not a cut-off copy.
        let (_root, source, destination) = copy_pair();
        std::fs::write(source.join("a.bin"), [1u8; 10]).unwrap();
        std::fs::write(destination.join("a.bin"), [2u8; 20]).unwrap();
        let before = snapshot(&source);
        assert!(!copy_all(&source, &destination));
        assert_eq!(std::fs::read(destination.join("a.bin")).unwrap(), [2u8; 20]);
        assert_eq!(snapshot(&source), before);

        // A folder where the source has a file.
        let (_root, source, destination) = copy_pair();
        std::fs::write(source.join("a.bin"), "a").unwrap();
        std::fs::create_dir(destination.join("a.bin")).unwrap();
        assert!(!copy_all(&source, &destination));
        assert!(destination.join("a.bin").is_dir());

        // A file where the source has a folder.
        let (_root, source, destination) = copy_pair();
        std::fs::create_dir(source.join("sub")).unwrap();
        std::fs::write(source.join("sub").join("x"), "x").unwrap();
        std::fs::write(destination.join("sub"), "file").unwrap();
        assert!(!copy_all(&source, &destination));
        assert_eq!(
            std::fs::read_to_string(destination.join("sub")).unwrap(),
            "file"
        );

        // A link to an outside file where the source has a file: nothing is written through it.
        let (root, source, destination) = copy_pair();
        let outside = outside_file(root.path());
        std::fs::write(source.join("a.bin"), vec![9u8; 4096]).unwrap();
        symlink(&outside, destination.join("a.bin")).unwrap();
        assert!(!copy_all(&source, &destination));
        assert!(std::fs::symlink_metadata(destination.join("a.bin"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "outside\n");

        // A link to an outside empty folder where the source has a folder.
        let (root, source, destination) = copy_pair();
        let outside = outside_folder(root.path());
        std::fs::create_dir(source.join("sub")).unwrap();
        std::fs::write(source.join("sub").join("x"), "x").unwrap();
        symlink(&outside, destination.join("sub")).unwrap();
        assert!(!copy_all(&source, &destination));
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);

        // A link with another target where the source has a link.
        let (_root, source, destination) = copy_pair();
        symlink("one", source.join("l")).unwrap();
        symlink("two", destination.join("l")).unwrap();
        assert!(!copy_all(&source, &destination));
        assert_eq!(
            std::fs::read_link(destination.join("l")).unwrap(),
            Path::new("two")
        );

        // A link where the source has a link, with the same target, is left and counts.
        let (_root, source, destination) = copy_pair();
        symlink("one", source.join("l")).unwrap();
        symlink("one", destination.join("l")).unwrap();
        assert!(copy_all(&source, &destination));

        // The destination root itself a link to an empty folder.
        let (root, source, _destination) = copy_pair();
        let outside = outside_folder(root.path());
        let linked = root.path().join("linked");
        symlink(&outside, &linked).unwrap();
        std::fs::write(source.join("a.bin"), "a").unwrap();
        assert!(!copy_all(&source, &linked));
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    }

    #[test]
    fn copy_into_stops_past_its_cap_or_when_cancelled() {
        let (_root, source, destination) = copy_pair();
        std::fs::write(source.join("a.bin"), "a").unwrap();
        std::fs::write(source.join("b.bin"), "b").unwrap();
        let before = snapshot(&source);
        assert!(!copy_into(
            &source,
            &destination,
            1,
            &AtomicBool::new(false)
        ));
        assert!(copy_into(&source, &destination, 2, &AtomicBool::new(false)));
        assert_eq!(snapshot(&source), before, "the source is untouched");

        let (_root, source, destination) = copy_pair();
        std::fs::write(source.join("a.bin"), "a").unwrap();
        assert!(!copy_into(
            &source,
            &destination,
            TREE_SIZE_ENTRY_CAP,
            &AtomicBool::new(true)
        ));
        assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 0);
        assert_eq!(snapshot(&source).len(), 1);
    }

    /// A mover whose run writes into the destination and notes whether the record was there first.
    struct Arriving<'a> {
        inner: ScriptedMover,
        folders: &'a Folders,
        recorded_first: AtomicBool,
    }

    impl MoveSpawner for Arriving<'_> {
        fn probe<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            timeout: Duration,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            self.inner.probe(command, args, timeout)
        }

        fn spawn<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            on_data: Option<OnData>,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            self.recorded_first
                .store(self.folders.records() == 1, Ordering::Relaxed);
            // Where this command writes: robocopy takes `source destination /switches`, rsync and `mv` end in it.
            let named = if command == "robocopy" {
                args.get(1)
            } else {
                args.last()
            };
            let arriving_at = named.map_or_else(|| self.folders.destination(), PathBuf::from);
            std::fs::create_dir_all(&arriving_at).unwrap();
            std::fs::write(arriving_at.join("a.bin"), "a").unwrap();
            self.inner.spawn(command, args, on_data)
        }

        fn copy_complete<'a>(
            &'a self,
            source: &'a str,
            destination: &'a str,
        ) -> MoveFuture<'a, bool> {
            self.inner.copy_complete(source, destination)
        }

        fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply> {
            self.inner.check_removal(request)
        }

        fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
            self.inner.remove_tree(request)
        }
    }

    #[test]
    fn the_record_is_written_before_the_first_file_and_cleared_only_when_the_move_completes() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let arriving = |code| Arriving {
            inner: ScriptedMover::new()
                .probing(rsync_found())
                .spawning(ScriptedRun::exiting(Some(code))),
            folders: &folders,
            recorded_first: AtomicBool::new(false),
        };

        // 23 fails under both: a partial rsync transfer, and a robocopy code of 8 or more.
        let failed = arriving(23);
        let got = move_on_host(&failed, &sink, &folders.input(&guard));
        assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
        assert!(failed.recorded_first.load(Ordering::Relaxed));
        assert_eq!(folders.records(), 1, "an unfinished move keeps its record");

        let good = arriving(0);
        let got = move_on_host(&good, &sink, &folders.input(&guard));
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
        assert_eq!(folders.records(), 0);
    }

    /// The mover this host's production runs (the runners choose it by their platform): robocopy on Windows, rsync or
    /// `mv` elsewhere. The record tests use real folders, whose paths only the host's own mover reads.
    fn move_on_host(
        spawner: &dyn MoveSpawner,
        sink: &Arc<dyn MoveSink>,
        input: &MoveInput<'_>,
    ) -> MoveOutcome {
        if cfg!(windows) {
            block_on(move_on_windows(spawner, sink, input)).unwrap()
        } else {
            block_on(move_on_unix(spawner, sink, input)).unwrap()
        }
    }

    /// The destination text this host's mover records for the game moved from `from` into `base`.
    fn host_destination(from: &str, base: &str) -> String {
        destination_of(cfg!(windows), base, from).unwrap()
    }

    fn host_matches(folders: &Folders, from: &str, base: &str) -> bool {
        let to = host_destination(from, base);
        MoveRecord {
            app_folder: folders.root.path(),
            runner: "legendary",
            app_name: "app",
            from,
            to: &to,
        }
        .matches()
    }

    fn host_record_file(folders: &Folders, from: &str, base: &str) -> PathBuf {
        let to = host_destination(from, base);
        MoveRecord {
            app_folder: folders.root.path(),
            runner: "legendary",
            app_name: "app",
            from,
            to: &to,
        }
        .file()
    }

    /// This host's move of `from` into `base`, run through [`Arriving`], whose rsync or robocopy exits with `code`.
    fn arriving_move(folders: &Folders, from: &str, base: &str, code: i32) -> MoveOutcome {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let arriving = Arriving {
            inner: ScriptedMover::new()
                .probing(rsync_found())
                .spawning(ScriptedRun::exiting(Some(code))),
            folders,
            recorded_first: AtomicBool::new(false),
        };
        let input = MoveInput {
            install_path: Some(from),
            new_install_path: base,
            ..folders.input(&guard)
        };
        move_on_host(&arriving, &sink, &input)
    }

    /// The user's decision (quick 261223-hqo): a record per destination, so a second move of the game somewhere else
    /// leaves the first attempt's record alone.
    #[test]
    fn a_second_move_to_another_folder_keeps_the_first_attempts_record() {
        let folders = folders();
        let other = folders.root.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let other = other.to_str().unwrap().to_string();

        let got = arriving_move(&folders, &folders.old, &folders.base, 23);
        assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
        assert_eq!(folders.records(), 1);
        let got = arriving_move(&folders, &folders.old, &other, 23);
        assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
        assert_eq!(folders.records(), 2, "the second move replaced the first");
        assert!(host_matches(&folders, &folders.old, &folders.base));
        assert!(host_matches(&folders, &folders.old, &other));

        let got = arriving_move(&folders, &folders.old, &folders.base, 0);
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
        assert!(!host_record_file(&folders, &folders.old, &folders.base).exists());
        assert!(host_record_file(&folders, &folders.old, &other).exists());
        assert_eq!(folders.records(), 1);
    }

    /// After the game moved on from a leftover, a move from its new folder into the other leftover resumes, and a move
    /// from the old folder is refused: the record follows the install.
    #[test]
    fn a_move_from_the_new_folder_into_the_other_leftover_resumes() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let other = folders.root.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let other = other.to_str().unwrap().to_string();

        arriving_move(&folders, &folders.old, &folders.base, 23);
        arriving_move(&folders, &folders.old, &other, 23);
        let MoveOutcome::Done { install_path } =
            arriving_move(&folders, &folders.old, &folders.base, 0)
        else {
            panic!("the move into the first leftover did not finish");
        };

        let mover = ScriptedMover::new().probing(rsync_found());
        let from_old = MoveInput {
            new_install_path: &other,
            ..folders.input(&guard)
        };
        assert_eq!(move_on_host(&mover, &sink, &from_old), occupied_error());
        assert!(mover.calls().is_empty(), "{:?}", mover.calls());

        let got = arriving_move(&folders, &install_path, &other, 0);
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
        assert_eq!(folders.records(), 0);
    }

    /// No back-compat (no users yet): the one-per-game file of before vouches for nothing.
    #[test]
    fn the_one_per_game_record_of_before_never_vouches() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        std::fs::create_dir_all(folders.destination()).unwrap();
        std::fs::write(folders.destination().join("theirs.bin"), "theirs").unwrap();
        let records = folders
            .root
            .path()
            .join(crate::move_record::MOVE_RECORDS_DIR);
        std::fs::create_dir_all(&records).unwrap();
        std::fs::write(
            records.join("legendary-app.json"),
            json!({
                "runner": "legendary",
                "appName": "app",
                "from": folders.old,
                "to": folders.destination().to_str().unwrap(),
            })
            .to_string(),
        )
        .unwrap();
        let mover = ScriptedMover::new().probing(rsync_found());
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert_eq!(got, occupied_error());
        assert!(mover.calls().is_empty(), "{:?}", mover.calls());
    }

    /// With nothing at the destination there is nothing to take up again: a record left behind would later vouch for
    /// whatever else turned up there.
    #[test]
    fn a_move_that_failed_with_nothing_at_the_destination_leaves_no_record() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let mover = ScriptedMover::new()
            .probing(rsync_found())
            .spawning(ScriptedRun::exiting(Some(23)));
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();
        assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
        assert_eq!(folders.records(), 0);

        let mover = ScriptedMover::new().spawning(ScriptedRun::not_started());
        assert_eq!(
            block_on(move_on_windows(&mover, &sink, &folders.input(&guard))),
            Err(StartFailure)
        );
        assert_eq!(folders.records(), 0);
    }

    /// The undo of a move goes back into the old folder, which may still hold what the delete left.
    #[test]
    fn putting_the_files_back_goes_into_the_old_folder() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        std::fs::create_dir_all(folders.destination().join("left-behind")).unwrap();
        let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(1)));
        let back = MoveInput {
            putting_back: true,
            ..folders.input(&guard)
        };
        let got = block_on(move_on_windows(&mover, &sink, &back)).unwrap();
        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    }

    #[test]
    fn a_move_that_cannot_be_recorded_runs_nothing() {
        let guard = guard();
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let not_a_folder = folders.root.path().join("file");
        std::fs::write(&not_a_folder, "x").unwrap();
        let input = MoveInput {
            app_folder: &not_a_folder,
            ..folders.input(&guard)
        };
        let mover = ScriptedMover::new().probing(rsync_found());
        let want = MoveOutcome::Error {
            error: RECORD_UNWRITABLE.to_string(),
        };
        assert_eq!(block_on(move_on_unix(&mover, &sink, &input)).unwrap(), want);
        assert_eq!(
            block_on(move_on_windows(&mover, &sink, &input)).unwrap(),
            want
        );
        assert_eq!(mover.calls().len(), 1, "the probe only");
    }

    /// WR-02: an exit below 8 with a file not at the destination keeps the source and records nothing.
    #[test]
    fn an_incomplete_copy_answers_an_error_and_never_reaches_the_delete() {
        let guard = guard();
        let folders = folders();
        for code in [Some(1), Some(4), Some(5)] {
            let recorded = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded.clone();
            let mover = ScriptedMover::new()
                .spawning(ScriptedRun::exiting(code))
                .with_incomplete_copy();
            let got = block_on(move_on_windows(&mover, &sink, &folders.input(&guard))).unwrap();
            assert_eq!(
                got,
                MoveOutcome::Error {
                    error: COPY_INCOMPLETE.to_string()
                },
                "{code:?}"
            );
            assert_eq!(mover.calls().len(), 1, "{code:?}: nothing is deleted");
            assert_eq!(
                *recorded.logs.lock().unwrap(),
                [(
                    Level::Error,
                    Prefix::Backend,
                    "Error: the copy does not hold every file; the old folder is kept".to_string()
                )]
            );
        }
    }

    #[test]
    fn a_copy_is_complete_only_when_every_file_is_there_with_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let destination = dir.path().join("destination");
        for root in [&source, &destination] {
            std::fs::create_dir_all(root.join("data").join("empty")).unwrap();
            std::fs::write(root.join("game.bin"), "12345").unwrap();
            std::fs::write(root.join("data").join("pak"), "123").unwrap();
        }
        // More at the destination than in the source is fine.
        std::fs::write(destination.join("extra"), "x").unwrap();
        let go = AtomicBool::new(false);
        let complete = || copy_is_complete(&source, &destination, &go);
        assert!(complete());

        std::fs::write(destination.join("data").join("pak"), "12").unwrap();
        assert!(!complete(), "a file of another size");
        std::fs::remove_file(destination.join("data").join("pak")).unwrap();
        assert!(!complete(), "a missing file");
        std::fs::create_dir(destination.join("data").join("pak")).unwrap();
        assert!(!complete(), "a folder where the file should be");
        std::fs::remove_dir(destination.join("data").join("pak")).unwrap();
        std::fs::write(destination.join("data").join("pak"), "123").unwrap();
        std::fs::remove_dir(destination.join("data").join("empty")).unwrap();
        assert!(!complete(), "a missing folder");
        std::fs::create_dir(destination.join("data").join("empty")).unwrap();
        assert!(complete());

        #[cfg(unix)]
        {
            // A link at the destination is not a copy: this one names the source itself.
            std::fs::remove_file(destination.join("game.bin")).unwrap();
            std::os::unix::fs::symlink(source.join("game.bin"), destination.join("game.bin"))
                .unwrap();
            assert!(!complete(), "a link where the file should be");
        }
        assert!(!copy_is_complete(
            &dir.path().join("absent"),
            &destination,
            &go
        ));
        assert!(!copy_is_complete(
            &source,
            &destination,
            &AtomicBool::new(true)
        ));
    }

    /// T-98.2-40: another install in the source refuses the move on both movers; this title's own DLC records and a
    /// list that could not be read do not.
    #[test]
    fn another_install_in_the_source_runs_nothing() {
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let inner = Path::new(&folders.old).join("inner");
        std::fs::create_dir(&inner).unwrap();
        let known = |key: &str| Known {
            key: key.to_string(),
            path: inner.to_str().unwrap().to_string(),
        };
        let mut held = guard();
        held.known_installs = Some(vec![known("gog:inner")]);
        let want = MoveOutcome::Error {
            error: SOURCE_HOLDS_INSTALL.to_string(),
        };
        let mover = ScriptedMover::new();
        let input = folders.input(&held);
        assert_eq!(block_on(move_on_unix(&mover, &sink, &input)).unwrap(), want);
        assert_eq!(
            block_on(move_on_windows(&mover, &sink, &input)).unwrap(),
            want
        );
        assert!(mover.calls().is_empty(), "{:?}", mover.calls());

        let mut dlc = guard();
        dlc.known_installs = Some(vec![known("legendary:dlc")]);
        dlc.same_game = vec!["legendary:dlc".to_string()];
        let mut unreadable = guard();
        unreadable.known_installs = None;
        for allowed in [dlc, unreadable] {
            let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(8)));
            let got = block_on(move_on_windows(&mover, &sink, &folders.input(&allowed))).unwrap();
            assert_eq!(mover.calls().len(), 1, "robocopy ran: {got:?}");
        }
    }

    /// A record left by a move that failed does not vouch for another game installed at the destination since.
    #[test]
    fn a_recorded_destination_another_game_now_holds_is_refused() {
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let destination = folders.destination();
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(destination.join("theirs.bin"), "theirs").unwrap();
        MoveRecord {
            app_folder: folders.root.path(),
            runner: "legendary",
            app_name: "app",
            from: &folders.old,
            to: destination.to_str().unwrap(),
        }
        .write()
        .unwrap();
        let mut taken = guard();
        taken.known_installs = Some(vec![Known {
            key: "gog:theirs".to_string(),
            path: destination.to_str().unwrap().to_string(),
        }]);
        let mover = ScriptedMover::new().probing(rsync_found());
        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&taken))).unwrap();
        assert_eq!(got, occupied_error());
        assert!(mover.calls().is_empty(), "{:?}", mover.calls());
    }

    /// Sets the date of the file at `path` to `seconds` after the epoch.
    #[cfg(unix)]
    fn dated(path: &Path, seconds: u64) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }

    /// The date the record of [`recorded`] has.
    #[cfg(unix)]
    const RECORDED_AT: u64 = 1_700_000_000;

    /// Writes the record of this move of `folders`, dated [`RECORDED_AT`], and answers its file.
    #[cfg(unix)]
    fn recorded(folders: &Folders) -> PathBuf {
        let destination = folders.destination();
        let record = MoveRecord {
            app_folder: folders.root.path(),
            runner: "legendary",
            app_name: "app",
            from: &folders.old,
            to: destination.to_str().unwrap(),
        };
        record.write().unwrap();
        dated(&record.file(), RECORDED_AT);
        record.file()
    }

    /// What a killed rsync left of `a.bin` in the destination of `folders`, written a minute after [`RECORDED_AT`].
    #[cfg(unix)]
    fn left_partial(folders: &Folders) -> PathBuf {
        let partial = folders.destination().join(".a.bin.Tm0MBfH9zq");
        std::fs::create_dir_all(folders.destination()).unwrap();
        std::fs::write(&partial, "a").unwrap();
        dated(&partial, RECORDED_AT + 60);
        partial
    }

    #[cfg(unix)]
    fn call_kinds(calls: &[MoveCall]) -> Vec<&'static str> {
        calls
            .iter()
            .map(|call| match call {
                MoveCall::Probe { .. } => "probe",
                MoveCall::Spawn { .. } => "spawn",
                MoveCall::Check(_) => "check",
                MoveCall::Remove(_) => "remove",
            })
            .collect()
    }

    /// The request a delete or a check was asked with.
    #[cfg(unix)]
    fn asked(call: &MoveCall) -> Request {
        let (MoveCall::Check(request) | MoveCall::Remove(request)) = call else {
            panic!("{call:?}");
        };
        serde_json::from_value(request.clone()).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_resumed_move_removes_the_partial_file_before_anything_runs() {
        let guard = guard();
        let recorded_logs = Arc::new(Recorded::default());
        let sink: Arc<dyn MoveSink> = recorded_logs.clone();
        let folders = folders();
        let partial = left_partial(&folders);
        recorded(&folders);
        let mover = ScriptedMover::new()
            .probing(rsync_found())
            .spawning(ScriptedRun::exiting(Some(0)));

        let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();

        assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
        let calls = mover.calls();
        assert_eq!(
            call_kinds(&calls),
            ["remove", "probe", "spawn", "check", "remove"]
        );
        let destination = folders.destination().to_str().unwrap().to_string();
        let removal = asked(&calls[0]);
        assert_eq!(removal.targets.len(), 1);
        assert_eq!(removal.targets[0].path, partial.to_str().unwrap());
        assert_eq!(removal.targets[0].kind, TargetKind::GameInstall);
        assert_eq!(
            removal.targets[0].trust_root.as_deref(),
            Some(destination.as_str())
        );
        assert_eq!(removal.self_key.as_deref(), Some("legendary:app"));
        assert_eq!(removal.known_installs.map(|known| known.len()), Some(0));
        assert!(matches!(&calls[2], MoveCall::Spawn { command, .. } if command == "rsync"));
        assert_eq!(asked(&calls[4]).targets[0].path, folders.old);
        let logs = recorded_logs.logs.lock().unwrap();
        assert!(logs.iter().any(|(level, _, text)| *level == Level::Info
            && text == "Removed unfinished temporary files from the destination: 1"));
        assert!(logs.iter().all(|(level, _, _)| *level != Level::Warning));
    }

    /// [`ScriptedMover`], but its first delete answers `outcome` for `reason`.
    #[cfg(unix)]
    struct FirstRemoval {
        inner: ScriptedMover,
        answer: Mutex<Option<(Outcome, Reason)>>,
    }

    #[cfg(unix)]
    impl MoveSpawner for FirstRemoval {
        fn probe<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            timeout: Duration,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            self.inner.probe(command, args, timeout)
        }

        fn spawn<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            on_data: Option<OnData>,
        ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
            self.inner.spawn(command, args, on_data)
        }

        fn copy_complete<'a>(
            &'a self,
            source: &'a str,
            destination: &'a str,
        ) -> MoveFuture<'a, bool> {
            self.inner.copy_complete(source, destination)
        }

        fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, Reply> {
            self.inner.check_removal(request)
        }

        fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
            let scripted = self.inner.remove_tree(request);
            let Some((outcome, reason)) = self.answer.lock().unwrap().take() else {
                return scripted;
            };
            Box::pin(async move {
                let mut reply = scripted.await;
                reply.outcome = outcome;
                reply.items[0].verdict = Tri::No;
                reply.items[0].reason = reason;
                reply
            })
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_partial_file_that_cannot_be_removed_stops_nothing() {
        let guard = guard();
        for (outcome, reason, category) in [
            (
                Outcome::Refused,
                Reason::OutsideTrustRoot,
                "outside-trust-root",
            ),
            (Outcome::Failed, Reason::DeleteFailed, "delete-failed"),
        ] {
            let recorded_logs = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded_logs.clone();
            let folders = folders();
            left_partial(&folders);
            recorded(&folders);
            let mover = FirstRemoval {
                inner: ScriptedMover::new()
                    .probing(rsync_found())
                    .spawning(ScriptedRun::exiting(Some(0))),
                answer: Mutex::new(Some((outcome, reason))),
            };

            let got = block_on(move_on_unix(&mover, &sink, &folders.input(&guard))).unwrap();

            assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
            assert_eq!(
                call_kinds(&mover.inner.calls()),
                ["remove", "probe", "spawn", "check", "remove"]
            );
            let logs = recorded_logs.logs.lock().unwrap();
            let warnings: Vec<&str> = logs
                .iter()
                .filter(|(level, _, _)| *level == Level::Warning)
                .map(|(_, _, text)| text.as_str())
                .collect();
            assert_eq!(
                warnings,
                [format!(
                    "Left unfinished temporary files at the destination: {category}"
                )]
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_removed_without_a_record_that_vouches_for_the_destination() {
        for case in [
            "no record",
            "an unreadable record",
            "another install in the destination",
            "nothing left over",
        ] {
            let mut guard = guard();
            let recorded_logs = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded_logs.clone();
            let folders = folders();
            let partial = left_partial(&folders);
            match case {
                "an unreadable record" => {
                    let file = recorded(&folders);
                    std::fs::write(&file, "not json").unwrap();
                    dated(&file, RECORDED_AT);
                }
                "another install in the destination" => {
                    recorded(&folders);
                    let inner = folders.destination().join("inner");
                    std::fs::create_dir(&inner).unwrap();
                    guard.known_installs = Some(vec![Known {
                        key: "gog:inner".to_string(),
                        path: inner.to_str().unwrap().to_string(),
                    }]);
                }
                "nothing left over" => {
                    recorded(&folders);
                    std::fs::remove_file(&partial).unwrap();
                    std::fs::write(folders.destination().join("a.bin"), "a").unwrap();
                }
                _ => {}
            }
            let mover = ScriptedMover::new()
                .probing(rsync_found())
                .spawning(ScriptedRun::exiting(Some(0)));
            let input = MoveInput {
                // The way back gets into an occupied folder with no record; the record cases do not need it.
                putting_back: case != "nothing left over",
                ..folders.input(&guard)
            };

            let got = block_on(move_on_unix(&mover, &sink, &input)).unwrap();

            assert!(matches!(got, MoveOutcome::Done { .. }), "{case}: {got:?}");
            assert_eq!(
                call_kinds(&mover.calls()),
                ["probe", "spawn", "check", "remove"],
                "{case}"
            );
            assert_eq!(partial.exists(), case != "nothing left over", "{case}");
            let logs = recorded_logs.logs.lock().unwrap();
            assert!(
                logs.iter()
                    .all(|(_, _, text)| !text.contains("temporary files")),
                "{case}: {logs:?}",
                logs = *logs
            );
        }
    }

    /// Another store's game in `<root>/new`, and the guard of a move whose chosen folder is `folders.base`.
    fn another_game_at(path: &Path, key: &str) -> RemovalGuard {
        let mut guard = guard();
        guard.known_installs = Some(vec![Known {
            key: key.to_string(),
            path: path.to_str().unwrap().to_string(),
        }]);
        guard.known_titles = BTreeMap::from([(key.to_string(), "Other Game".to_string())]);
        guard
    }

    /// A destination in another game's install folder, at any depth, runs nothing on either mover and names that game.
    #[test]
    fn a_destination_inside_another_games_install_is_refused_by_name() {
        let mut folders = folders();
        let outer = PathBuf::from(&folders.base);
        let deeper = outer.join("mods");
        std::fs::create_dir(&deeper).unwrap();
        let mut untitled = another_game_at(&outer, "gog:other");
        untitled.known_titles.clear();
        for (base, guard, name) in [
            (&outer, another_game_at(&outer, "gog:other"), "Other Game"),
            (&deeper, another_game_at(&outer, "gog:other"), "Other Game"),
            (&outer, untitled, "another game"),
        ] {
            folders.base = base.to_str().unwrap().to_string();
            let recorded = Arc::new(Recorded::default());
            let sink: Arc<dyn MoveSink> = recorded.clone();
            let mover = ScriptedMover::new();
            let input = folders.input(&guard);
            let want = MoveOutcome::Error {
                error: format!(
                    "GameLib won't move this game: the destination is inside the install folder of {name}."
                ),
            };
            assert_eq!(block_on(move_on_unix(&mover, &sink, &input)).unwrap(), want);
            assert_eq!(
                block_on(move_on_windows(&mover, &sink, &input)).unwrap(),
                want
            );
            assert!(mover.calls().is_empty(), "{:?}", mover.calls());
            assert!(!folders.destination().exists());
            for (_, _, line) in recorded.logs.lock().unwrap().iter() {
                assert_eq!(
                    line,
                    "Refused to move the install folder: inside-known-install"
                );
            }
        }
    }

    /// A folder other games are installed in is a library: moving next to them runs, also when one of them is a
    /// sideloaded program that lies in the library folder itself.
    #[test]
    fn a_shared_library_folder_takes_another_game() {
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let library = PathBuf::from(&folders.base);
        let sibling = library.join("app2");
        std::fs::create_dir(&sibling).unwrap();
        for guard in [
            another_game_at(&sibling, "gog:other"),
            another_game_at(&library, "sideload:other"),
        ] {
            let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(8)));
            let got = block_on(move_on_windows(&mover, &sink, &folders.input(&guard))).unwrap();
            assert_eq!(mover.calls().len(), 1, "robocopy ran: {got:?}");
        }
    }

    /// Part of the install is at the destination already: a recorded unfinished move there, and the way back, go on.
    #[test]
    fn a_move_begun_inside_another_games_install_can_be_finished() {
        let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
        let folders = folders();
        let guard = another_game_at(Path::new(&folders.base), "gog:other");
        let destination = folders.destination();
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(destination.join("a.bin"), "a").unwrap();
        let runs = |input: &MoveInput<'_>| {
            let mover = ScriptedMover::new().spawning(ScriptedRun::exiting(Some(8)));
            block_on(move_on_windows(&mover, &sink, input)).unwrap();
            mover.calls().len()
        };
        let mut input = folders.input(&guard);
        assert_eq!(runs(&input), 0);
        input.putting_back = true;
        assert_eq!(runs(&input), 1, "the way back");
        input.putting_back = false;
        MoveRecord {
            app_folder: folders.root.path(),
            runner: "legendary",
            app_name: "app",
            from: &folders.old,
            to: destination_of(true, &folders.base, &folders.old)
                .unwrap()
                .as_str(),
        }
        .write()
        .unwrap();
        assert_eq!(runs(&input), 1, "its own unfinished move");
    }

    #[test]
    fn resume_folder_gives_back_the_picked_folder_and_the_move_into_it_matches_the_record() {
        for (windows, picked, from) in [
            (false, "/mnt/other disk", "/x/old/My Game"),
            (false, "/", "/x/old/game"),
            (true, "D:\\Games", "C:\\Old\\game"),
            (true, "D:\\", "C:\\Old\\game"),
            (true, "\\\\server\\share", "C:\\Old\\game"),
        ] {
            let folder = app_folder();
            let to = destination_of(windows, picked, from).unwrap();
            let record = |to| MoveRecord {
                app_folder: folder.path(),
                runner: "legendary",
                app_name: "app",
                from,
                to,
            };
            record(&to).write().unwrap();

            let resumed = resume_folder(windows, from, &to);

            assert_eq!(resumed.as_deref(), Some(picked), "{to}");
            let again = destination_of(windows, &resumed.unwrap(), from).unwrap();
            assert!(record(&again).matches(), "{again}");
        }
    }

    #[test]
    fn resume_folder_answers_none_for_a_destination_that_move_would_not_compute() {
        for (from, to) in [
            ("/x/old/other", "/mnt/other/game"),
            ("/x/old/game", "game"),
            ("/x/old/game", "/mnt/other/./game"),
            ("/", "/mnt/other/game"),
        ] {
            assert_eq!(resume_folder(false, from, to), None, "{from} {to}");
        }
    }
}
