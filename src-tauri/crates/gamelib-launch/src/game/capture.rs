//! The private capture file a game's stdout and stderr go to, and the tailer that reads it (D-29, the
//! D-30 interim).
//!
//! The file is `<app_folder>/launches/<runner>-<safe appName>-<hash>.out` ([`launch_file_stem`]), created by GameLib
//! (mode 0600 on unix, in a `launches` folder made through `record::ensure_dir`: 0700 on unix, a symlink refused) and
//! truncated before the game is spawned. The game's two streams share the one file, so a chunk read from
//! it cannot be told apart by pipe: the runner reports every chunk as stdout.
//!
//! Lifecycle: created and truncated before the spawn; kept while the game can still be re-adopted (a
//! GameLib crash, a run dropped by the shutdown token with the game left running, a re-adopted game that
//! is still running); removed once the tail has drained it and the game is over ([`discard_capture`]). A
//! re-adopted game's capture is read only through [`open_resumable`] (the checks its writer's file passes) and
//! tailed on the handle that passed ([`tail_file`]), so a file swapped in after the check is never read.

use std::io::{self, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::watch;

use gamelib_log::{Level, Prefix};

use crate::ctx::LaunchCtx;
use crate::runner::RunnerName;

use super::record::{ensure_dir, RecordError};

/// How often the tailer looks for growth when the last read found none.
pub const TAIL_POLL: Duration = Duration::from_millis(100);

/// One read of the capture file takes up to this much, as the pipe reads of a helper run do (Pitfall 6).
pub const TAIL_READ_CHUNK: usize = 64 * 1024;

/// `name` with every character outside `[A-Za-z0-9._-]` replaced by `_`: what a file name may carry, so a
/// crafted app name cannot leave the `launches` folder (T-88.2-16).
pub fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The stem a launch's files share (its capture file and its record): `<label>-<safe tail>-<hash>`.
/// `<safe tail>` is [`safe_name`] of `name`, cut to its last 100 characters (a wine prefix path is a long
/// name). `<hash>` is the first 6 bytes of SHA-256 over the whole unsanitized name, as 12 lowercase hex
/// characters, so `a b` and `a_b`, or two long names that share their last 100, never share a file. It is
/// not a security control: 48 bits tell a library's names apart, and a crafted collision costs only a shared
/// file. The hash must stay stable: the boot scan compares a record's path with the one its fields compute,
/// so a change would orphan the records of games running across an upgrade (pinned by a test).
pub fn launch_file_stem(label: &str, name: &str) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;

    let safe = safe_name(name);
    let count = safe.chars().count();
    let tail: String = safe.chars().skip(count.saturating_sub(100)).collect();
    let digest = Sha256::digest(name.as_bytes());
    let mut hash = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(hash, "{byte:02x}");
    }
    format!("{label}-{tail}-{hash}")
}

/// `<app_folder>/launches/<runner>-<safe app name>-<hash>.out` (see [`launch_file_stem`]).
pub fn capture_file(app_folder: &Path, runner: RunnerName, app_name: &str) -> PathBuf {
    capture_file_labelled(app_folder, runner.as_str(), app_name)
}

/// [`capture_file`] for a run known by a label that is not a store runner (a wine command's `wine`).
pub fn capture_file_labelled(app_folder: &Path, label: &str, name: &str) -> PathBuf {
    app_folder
        .join("launches")
        .join(format!("{}.out", launch_file_stem(label, name)))
}

/// Every capture file a launch of `app_name` under `runner` may have written: the runner arm's, and for a
/// `sideload` also the Wine arm's (`wine-<app name>`), because a `wine` run belongs to the `sideload` session
/// of the same app name (`funnel::session::matches_run`, the rule this mirrors). It is the one place that maps
/// a launch record's fields to its capture files: a re-adopted game's output is found through it.
pub fn capture_files_of_launch(
    app_folder: &Path,
    runner: RunnerName,
    app_name: &str,
) -> Vec<PathBuf> {
    let mut files = vec![capture_file(app_folder, runner, app_name)];
    if runner == RunnerName::Sideload {
        files.push(capture_file_labelled(
            app_folder,
            crate::runner::wine_command::WINE_RUNNER,
            app_name,
        ));
    }
    files
}

/// [`capture_file`] under the context's app folder.
pub fn capture_path(ctx: &LaunchCtx, runner: RunnerName, app_name: &str) -> PathBuf {
    capture_file(&ctx.engine.paths.app_folder, runner, app_name)
}

/// [`capture_file_labelled`] under the context's app folder.
pub fn capture_path_labelled(ctx: &LaunchCtx, label: &str, name: &str) -> PathBuf {
    capture_file_labelled(&ctx.engine.paths.app_folder, label, name)
}

/// Removes a capture file once its game is over and its tail has drained it. A regular file only: a
/// missing path is already done, and a symlink or a folder at the path is refused and left alone (never
/// followed, never recursive).
pub fn remove_capture(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => std::fs::remove_file(path),
        Ok(_) => Err(io::ErrorKind::InvalidInput.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// [`remove_capture`] that never fails the caller: a file that could not be removed is one fixed line in
/// `gamelib.log`, carrying the error kind and no path, name, pid or captured text.
pub fn discard_capture(ctx: &LaunchCtx, path: &Path) {
    if let Err(e) = remove_capture(path) {
        ctx.log_sink.general(
            Prefix::Backend,
            Level::Warning,
            &format!("Game output file not removed ({})", e.kind()),
        );
    }
}

/// The `io::Error` a refused folder is reported as: its own kind for an I/O failure, `AlreadyExists` for a
/// symlink or another non-directory where the folder belongs (the kind a regular file there gives too).
fn folder_error(e: RecordError) -> io::Error {
    match e {
        RecordError::Io(kind) => io::Error::from(kind),
        _ => io::Error::from(io::ErrorKind::AlreadyExists),
    }
}

/// Creates the capture file's folder and the file itself, empty: an earlier run's output is truncated away
/// before the game is spawned, and on unix the file is readable by its owner only. The folder is made through
/// [`ensure_dir`] (0700 on unix, a symlink refused), so it is the same whether this file or the record is
/// written first.
pub fn create_capture(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent).map_err(folder_error)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        // `mode` applies to a file this call creates; one left by an earlier run keeps its own.
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    drop(file);
    Ok(())
}

/// Turns bytes read off the file into text. A multi-byte character split across two reads waits in
/// `pending` for its rest; a byte that is not UTF-8 becomes U+FFFD. With `last` set an incomplete tail is
/// not waited for.
fn decode(pending: &mut Vec<u8>, bytes: &[u8], last: bool) -> String {
    pending.extend_from_slice(bytes);
    let mut out = String::new();
    loop {
        match std::str::from_utf8(pending) {
            Ok(text) => {
                out.push_str(text);
                pending.clear();
                return out;
            }
            Err(e) => {
                let valid = e.valid_up_to();
                // `valid_up_to` is a char boundary, so the lossy copy of the valid prefix is exact.
                out.push_str(&String::from_utf8_lossy(&pending[..valid]));
                match e.error_len() {
                    Some(bad) => {
                        out.push('\u{FFFD}');
                        pending.drain(..valid + bad);
                    }
                    None if last => {
                        out.push('\u{FFFD}');
                        pending.clear();
                        return out;
                    }
                    None => {
                        pending.drain(..valid);
                        return out;
                    }
                }
            }
        }
    }
}

/// Why a capture file is not resumed. Fixed words only (T-261128-vqs-03): a path, a pid or a file's text is
/// never part of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeRefusal {
    /// No capture file of the launch exists.
    Missing,
    /// More than one capture file of the launch exists (a sideload's runner arm and its Wine arm): it is not
    /// guessed which one the game writes.
    Ambiguous,
    /// A symlink, a folder or another file that is not a regular one.
    NotRegular,
    /// Another owner, or a mode other than the 0600 [`create_capture`] sets.
    Insecure,
    /// Shorter than the offset the record names.
    Short,
    /// Any other I/O failure.
    Io,
}

impl ResumeRefusal {
    pub fn word(self) -> &'static str {
        match self {
            ResumeRefusal::Missing => "missing",
            ResumeRefusal::Ambiguous => "ambiguous",
            ResumeRefusal::NotRegular => "not-regular",
            ResumeRefusal::Insecure => "insecure",
            ResumeRefusal::Short => "short",
            ResumeRefusal::Io => "io",
        }
    }
}

fn refusal_of(e: &io::Error) -> ResumeRefusal {
    if e.kind() == io::ErrorKind::NotFound {
        return ResumeRefusal::Missing;
    }
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::ELOOP) {
        // `O_NOFOLLOW` met a symlink: swapped in between the first look and the open.
        return ResumeRefusal::NotRegular;
    }
    ResumeRefusal::Io
}

/// Opens a capture file for resuming, mirroring `record::read_record`: a regular file (never followed through a
/// symlink), and on the opened handle itself (so a swap after the first look is caught) a regular file that on
/// unix the current user owns with mode exactly 0600 (what [`create_capture`] sets), at least `offset` long.
/// The handle that passed is the one to tail.
pub fn open_resumable(path: &Path, offset: u64) -> Result<std::fs::File, ResumeRefusal> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| refusal_of(&e))?;
    if !meta.file_type().is_file() {
        return Err(ResumeRefusal::NotRegular);
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).map_err(|e| refusal_of(&e))?;
    let meta = file.metadata().map_err(|e| refusal_of(&e))?;
    if !meta.file_type().is_file() {
        return Err(ResumeRefusal::NotRegular);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // SAFETY: `geteuid` takes no arguments, touches no memory and cannot fail.
        let me = unsafe { libc::geteuid() };
        if meta.uid() != me || meta.permissions().mode() & 0o777 != 0o600 {
            return Err(ResumeRefusal::Insecure);
        }
    }
    if meta.len() < offset {
        return Err(ResumeRefusal::Short);
    }
    Ok(file)
}

/// The capture file of a re-adopted launch, opened for resuming at `offset`: exactly one of the launch's
/// candidate files ([`capture_files_of_launch`]) may exist, whatever its type. None is [`ResumeRefusal::Missing`],
/// two are [`ResumeRefusal::Ambiguous`]; neither is guessed at.
pub fn resumable_capture(
    app_folder: &Path,
    runner: RunnerName,
    app_name: &str,
    offset: u64,
) -> Result<std::fs::File, ResumeRefusal> {
    let mut found: Option<PathBuf> = None;
    for path in capture_files_of_launch(app_folder, runner, app_name) {
        match std::fs::symlink_metadata(&path) {
            Ok(_) => {
                if found.is_some() {
                    return Err(ResumeRefusal::Ambiguous);
                }
                found = Some(path);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(ResumeRefusal::Io),
        }
    }
    let path = found.ok_or(ResumeRefusal::Missing)?;
    open_resumable(&path, offset)
}

/// Reads `path` from `offset` on, handing each read (up to [`TAIL_READ_CHUNK`] bytes) to `on_chunk`, and
/// polls every [`TAIL_POLL`] for more. When `done` turns true (or its sender is dropped) it drains what is
/// left, to the end of the file, and returns the offset it reached. Dropping the future stops the tail.
/// `on_offset` is told how far the handed-on text reaches into the file (see [`tail_file`]).
pub async fn tail<F, G>(
    path: &Path,
    offset: u64,
    on_chunk: F,
    on_offset: G,
    mut done: watch::Receiver<bool>,
) -> u64
where
    F: FnMut(&str),
    G: FnMut(u64),
{
    let mut closed = false;
    let file = loop {
        match tokio::fs::File::open(path).await {
            Ok(file) => break file,
            Err(_) => {
                if *done.borrow() || closed {
                    return offset;
                }
                tokio::select! {
                    _ = tokio::time::sleep(TAIL_POLL) => {}
                    changed = done.changed() => closed = changed.is_err(),
                }
            }
        }
    };
    tail_file(file, offset, on_chunk, on_offset, done).await
}

/// [`tail`] over a file already opened (a re-adopted game's, through [`open_resumable`]). `on_offset` is told
/// how far the text handed to `on_chunk` reaches into the file: after every read that handed text on, on every
/// idle poll, and once at the end. The offset is always at a character boundary: bytes of a multi-byte
/// character still waiting for their rest are not counted. Its last report equals the returned value.
pub async fn tail_file<F, G>(
    mut file: tokio::fs::File,
    offset: u64,
    mut on_chunk: F,
    mut on_offset: G,
    mut done: watch::Receiver<bool>,
) -> u64
where
    F: FnMut(&str),
    G: FnMut(u64),
{
    let mut closed = false;
    let mut position = offset;
    if offset > 0 && file.seek(SeekFrom::Start(offset)).await.is_err() {
        return offset;
    }
    let mut buffer = vec![0u8; TAIL_READ_CHUNK];
    let mut pending: Vec<u8> = Vec::new();
    loop {
        // Sampled before the read, so a read that finds nothing after `done` is the end of the file.
        let finished = *done.borrow() || closed;
        let read = file.read(&mut buffer).await.unwrap_or(0);
        if read > 0 {
            position += read as u64;
            let text = decode(&mut pending, &buffer[..read], false);
            if !text.is_empty() {
                on_chunk(&text);
                on_offset(position - pending.len() as u64);
            }
            continue;
        }
        if finished {
            break;
        }
        on_offset(position - pending.len() as u64);
        tokio::select! {
            _ = tokio::time::sleep(TAIL_POLL) => {}
            changed = done.changed() => closed = changed.is_err(),
        }
    }
    if !pending.is_empty() {
        let text = decode(&mut pending, &[], true);
        if !text.is_empty() {
            on_chunk(&text);
        }
    }
    on_offset(position);
    position
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_crafted_app_name_cannot_leave_the_launches_folder() {
        assert_eq!(safe_name("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(safe_name("a b\\c:d"), "a_b_c_d");
        assert_eq!(safe_name("Game-1.2_x"), "Game-1.2_x");
        let path = capture_file(Path::new("/app"), RunnerName::Gog, "../x");
        assert_eq!(
            path,
            Path::new("/app")
                .join("launches")
                .join("gog-.._x-d6b96a97d147.out")
        );
        assert_eq!(
            path.parent(),
            Some(Path::new("/app").join("launches").as_path())
        );
    }

    #[test]
    fn the_launch_file_stem_is_pinned() {
        // A change of the hash would orphan the records of games running across an upgrade: the boot scan
        // compares a record's path with the one its fields compute.
        assert_eq!(launch_file_stem("gog", "a b"), "gog-a_b-c8687a08aa5d");
        assert_eq!(launch_file_stem("gog", "a_b"), "gog-a_b-648fa9b31bc7");
    }

    #[test]
    fn distinct_names_get_distinct_launch_files() {
        let app = Path::new("/app");
        let one = capture_file(app, RunnerName::Gog, "a b");
        let two = capture_file(app, RunnerName::Gog, "a_b");
        assert_ne!(one, two);
        assert_eq!(one, capture_file(app, RunnerName::Gog, "a b"));
        // Two names over 100 characters that share their last 100 stay apart: the hash covers the whole name.
        let tail = "x".repeat(100);
        let long_a = capture_file(app, RunnerName::Gog, &format!("a{tail}"));
        let long_b = capture_file(app, RunnerName::Gog, &format!("b{tail}"));
        assert_ne!(long_a, long_b);
        assert_eq!(long_a.parent(), Some(app.join("launches").as_path()));
    }

    #[test]
    fn a_launch_has_one_capture_per_arm() {
        let app = Path::new("/app");
        assert_eq!(
            capture_files_of_launch(app, RunnerName::Sideload, "alpha"),
            vec![
                capture_file(app, RunnerName::Sideload, "alpha"),
                capture_file_labelled(app, crate::runner::wine_command::WINE_RUNNER, "alpha"),
            ]
        );
        assert_eq!(
            capture_files_of_launch(app, RunnerName::Gog, "alpha"),
            vec![capture_file(app, RunnerName::Gog, "alpha")]
        );
    }

    #[test]
    fn a_drained_capture_is_removed_and_only_a_regular_file_is() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("gog-x.out");
        std::fs::write(&path, "output").expect("write");
        remove_capture(&path).expect("removes a regular file");
        assert!(!path.exists());
        remove_capture(&path).expect("a missing path is already done");
        // A folder at the path is refused, not removed.
        let folder = dir.path().join("gog-folder.out");
        std::fs::create_dir(&folder).expect("folder");
        assert_eq!(
            remove_capture(&folder).expect_err("refused").kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(folder.is_dir());
        #[cfg(unix)]
        {
            let victim = dir.path().join("victim.txt");
            std::fs::write(&victim, b"keep").expect("victim");
            let link = dir.path().join("gog-link.out");
            std::os::unix::fs::symlink(&victim, &link).expect("symlink");
            assert_eq!(
                remove_capture(&link).expect_err("refused").kind(),
                io::ErrorKind::InvalidInput
            );
            assert_eq!(std::fs::read(&victim).expect("victim"), b"keep");
            assert!(link.symlink_metadata().is_ok());
        }
    }

    #[test]
    fn a_character_split_across_two_reads_is_held_for_its_rest() {
        let bytes = "é".as_bytes();
        let mut pending = Vec::new();
        assert_eq!(decode(&mut pending, &bytes[..1], false), "");
        assert_eq!(decode(&mut pending, &bytes[1..], false), "é");
        assert!(pending.is_empty());
        // At the end of the file the rest is not coming.
        assert_eq!(decode(&mut pending, &bytes[..1], false), "");
        assert_eq!(decode(&mut pending, &[], true), "\u{FFFD}");
        // A byte that can never be UTF-8 is replaced and the text after it kept.
        assert_eq!(decode(&mut Vec::new(), b"a\xFFb", false), "a\u{FFFD}b");
    }

    #[cfg(unix)]
    #[test]
    fn the_capture_file_is_private_and_truncated() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("launches").join("gog-x.out");
        create_capture(&path).expect("create");
        std::fs::write(&path, "old output").expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        create_capture(&path).expect("recreate");
        assert_eq!(std::fs::read(&path).expect("read"), b"");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_capture_file_made_first_makes_its_folder_and_on_unix_the_folder_is_0700() {
        let dir = tempfile::tempdir().expect("tempdir");
        let launches = dir.path().join("launches");
        let path = launches.join("gog-x.out");
        create_capture(&path).expect("create");
        assert!(launches.is_dir());
        assert_eq!(std::fs::read(&path).expect("read"), b"");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&launches)
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_launches_folder_is_refused_and_nothing_is_written_through_it() {
        use std::os::unix::fs::PermissionsExt;
        let elsewhere = tempfile::tempdir().expect("elsewhere");
        std::fs::set_permissions(elsewhere.path(), std::fs::Permissions::from_mode(0o755))
            .expect("chmod");
        let app = tempfile::tempdir().expect("app");
        std::os::unix::fs::symlink(elsewhere.path(), app.path().join("launches")).expect("link");
        let path = app.path().join("launches").join("gog-x.out");
        let err = create_capture(&path).expect_err("refused");
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read_dir(elsewhere.path())
                .expect("elsewhere")
                .count(),
            0
        );
        // The tighten never acts through a link: the target keeps its own mode.
        let mode = std::fs::metadata(elsewhere.path())
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_0755_launches_folder_is_tightened_to_0700_by_the_capture_file() {
        use std::os::unix::fs::PermissionsExt;
        let app = tempfile::tempdir().expect("app");
        let launches = app.path().join("launches");
        std::fs::create_dir(&launches).expect("launches");
        std::fs::set_permissions(&launches, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        create_capture(&launches.join("gog-x.out")).expect("create");
        let mode = std::fs::metadata(&launches)
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[tokio::test]
    async fn the_tail_follows_growth_and_drains_after_done() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("out");
        std::fs::write(&path, "one\n").expect("write");
        let (done_tx, done_rx) = watch::channel(false);
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let sink = seen.clone();
        let task_path = path.clone();
        let task = tokio::spawn(async move {
            tail(
                &task_path,
                0,
                move |text| sink.lock().unwrap().push_str(text),
                |_| {},
                done_rx,
            )
            .await
        });
        // More output arrives while the tail polls, and a last write lands as `done` is set.
        tokio::time::sleep(Duration::from_millis(250)).await;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open");
        file.write_all(b"two\n").expect("append");
        file.write_all(b"three\n").expect("append");
        done_tx.send(true).expect("done");
        let end = task.await.expect("join");
        assert_eq!(*seen.lock().unwrap(), "one\ntwo\nthree\n");
        assert_eq!(end, "one\ntwo\nthree\n".len() as u64);
    }

    #[tokio::test]
    async fn a_tail_over_a_missing_file_ends_when_done() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (done_tx, done_rx) = watch::channel(false);
        done_tx.send(true).expect("done");
        let end = tail(&dir.path().join("never"), 7, |_| {}, |_| {}, done_rx).await;
        assert_eq!(end, 7);
    }

    #[test]
    fn a_capture_passes_the_resume_checks_only_when_it_is_its_writers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("launches").join("gog-x.out");
        create_capture(&path).expect("create");
        std::fs::write(&path, "0123456789").expect("write");
        // Ours, regular and private: it opens at any offset up to its length, and is short past it.
        assert!(open_resumable(&path, 0).is_ok());
        assert!(open_resumable(&path, 10).is_ok());
        assert_eq!(open_resumable(&path, 11).err(), Some(ResumeRefusal::Short));
        assert_eq!(
            open_resumable(&dir.path().join("none.out"), 0).err(),
            Some(ResumeRefusal::Missing)
        );
        // A folder is not a regular file.
        let folder = dir.path().join("folder.out");
        std::fs::create_dir(&folder).expect("folder");
        assert_eq!(
            open_resumable(&folder, 0).err(),
            Some(ResumeRefusal::NotRegular)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // A symlink is never followed, and what it points at is untouched.
            let victim = dir.path().join("victim.txt");
            std::fs::write(&victim, b"secret\n").expect("victim");
            let link = dir.path().join("link.out");
            std::os::unix::fs::symlink(&victim, &link).expect("symlink");
            assert_eq!(
                open_resumable(&link, 0).err(),
                Some(ResumeRefusal::NotRegular)
            );
            assert_eq!(std::fs::read(&victim).expect("victim"), b"secret\n");
            // Readable by others is not what create_capture makes.
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
            assert_eq!(
                open_resumable(&path, 0).err(),
                Some(ResumeRefusal::Insecure)
            );
        }
    }

    #[test]
    fn exactly_one_candidate_capture_may_exist_for_a_resume() {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path();
        assert_eq!(
            resumable_capture(app, RunnerName::Sideload, "alpha", 0).err(),
            Some(ResumeRefusal::Missing)
        );
        let runner_arm = capture_file(app, RunnerName::Sideload, "alpha");
        create_capture(&runner_arm).expect("create");
        assert!(resumable_capture(app, RunnerName::Sideload, "alpha", 0).is_ok());
        let wine_arm =
            capture_file_labelled(app, crate::runner::wine_command::WINE_RUNNER, "alpha");
        create_capture(&wine_arm).expect("create");
        assert_eq!(
            resumable_capture(app, RunnerName::Sideload, "alpha", 0).err(),
            Some(ResumeRefusal::Ambiguous)
        );
    }

    #[tokio::test]
    async fn the_tail_hands_on_offsets_at_character_boundaries() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("out");
        let e = "é".as_bytes();
        let mut first = b"ab".to_vec();
        first.push(e[0]);
        std::fs::write(&path, &first).expect("write");
        let (done_tx, done_rx) = watch::channel(false);
        let reports = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u64>::new()));
        let sink = reports.clone();
        let file = tokio::fs::File::open(&path).await.expect("open");
        let task = tokio::spawn(async move {
            tail_file(
                file,
                0,
                |_| {},
                move |offset| sink.lock().unwrap().push(offset),
                done_rx,
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(
            reports.lock().unwrap().last().copied(),
            Some(2),
            "the first byte of a split character is not counted"
        );
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open");
        file.write_all(&e[1..]).expect("append");
        file.write_all(b"cd").expect("append");
        done_tx.send(true).expect("done");
        let end = task.await.expect("join");
        let reports = reports.lock().unwrap();
        assert_eq!(end, 6);
        assert_eq!(reports.last().copied(), Some(end));
        assert!(
            reports.iter().all(|r| matches!(r, 0 | 2 | 4 | 5 | 6)),
            "{reports:?}"
        );
        assert!(!reports.contains(&3), "{reports:?}");
    }
}
