//! The install mover on a real temp tree (91-16, D-30): the one destructive file operation GameLib itself performs in
//! this port, proved against real files, a real symlink and, when it is installed, the system `rsync`.
//!
//! Every test builds its tree under a `FakeHome` (a fresh 0700 profile, never the operator's) and moves it with the
//! production [`LaunchMover`], the spawn-async port (`gamelib-proc` Helper children) and `gamelib-safety`. What it
//! proves:
//!
//! - a move leaves the files at the destination and the old folder gone, and a symlink that pointed outside the
//!   install keeps its target (the delete never follows a link);
//! - the safety delete unlinks a symlink inside the old folder and leaves what it pointed at, a directory included;
//! - a request naming a path outside its trust root, one that is, or holds, the destination, or one that nests
//!   another install is refused and nothing is deleted;
//! - a delete the safety check refuses leaves the old folder and the move is still done, with one fixed warning.
//!
//! The Windows mover runs against a fake `robocopy` (a shell script that does what robocopy's flags document), because
//! the real one is Windows only; it proves what the mover's argv does to real files, not robocopy itself (the live
//! check is Phase 99's, D-44).
//!
//! When `rsync` is absent the move runs the `mv -f` branch, or the fallback's copy into a folder that is there, and
//! that is asserted instead; a rsync-only test prints why it is skipped. A child is the system's `rsync` or `mv`, so
//! the file is unix only.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::Rig;
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::move_install::{
    move_on_unix, removal_request, Known, LaunchMover, MoveInput, MoveOutcome, MoveSink,
    MoveSpawner, Outcome, Reason, RemovalGuard, Tri, DESTINATION_OCCUPIED, DESTINATION_OVERLAPS,
    SOURCE_PROTECTED,
};
use gamelib_launch::move_install::{move_on_windows, MoveFuture, OnData, RunOutcome, StartFailure};
use gamelib_launch::move_record::MoveRecord;
use gamelib_log::{Level, Prefix};
use gamelib_proc::SpecProcRunner;
use gamelib_testutil::{make_dir_link, require_link, LinkKind};
use serde_json::Value;
use std::time::Duration;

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

fn mover(rig: &Rig) -> LaunchMover {
    LaunchMover::new(Arc::new(rig.launch_ctx(
        Platform::Linux,
        Arc::new(SpecProcRunner),
        Arc::new(RecordingLog::new()),
    )))
}

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    common::runtime().block_on(f)
}

/// Whether the system has an `rsync` (a short synchronous probe, as the spawn convention allows). CI must have one: without
/// it the rsync-only assertions would be skipped and the tests still pass.
fn has_rsync() -> bool {
    let found = rsync_answers();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "CI has no rsync, so the rsync move would go untested"
    );
    found
}

fn rsync_answers() -> bool {
    std::process::Command::new("rsync")
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// An install: files, a nested folder, and a symlink to a file that lives outside it.
struct Tree {
    old: PathBuf,
    new_base: PathBuf,
    outside_file: PathBuf,
    /// GameLib's app data folder, where the record of a move in progress goes.
    app_folder: PathBuf,
}

fn build_tree(rig: &Rig) -> Tree {
    let root = rig.root();
    let old = root.join("Games").join("Oracle");
    fs::create_dir_all(old.join("data").join("nested")).unwrap();
    fs::write(old.join("Game.sh"), "#!/bin/sh\n").unwrap();
    fs::write(old.join("data").join("pak0.bin"), vec![7u8; 4096]).unwrap();
    fs::write(old.join("data").join("nested").join("deep.txt"), "deep\n").unwrap();
    let outside = root.join("Elsewhere");
    fs::create_dir_all(&outside).unwrap();
    let outside_file = outside.join("secret.txt");
    fs::write(&outside_file, "not part of the install\n").unwrap();
    std::os::unix::fs::symlink(&outside_file, old.join("outside-link")).unwrap();
    let new_base = root.join("Moved");
    fs::create_dir_all(&new_base).unwrap();
    Tree {
        old,
        new_base,
        outside_file,
        app_folder: root.join("App"),
    }
}

fn guard(rig: &Rig, others: Vec<Known>) -> RemovalGuard {
    RemovalGuard {
        self_key: "legendary:oracle".to_string(),
        same_game: Vec::new(),
        known_installs: Some(others),
        known_titles: Default::default(),
        protected_roots: vec![rig.root().to_string_lossy().into_owned()],
        trust_root: None,
    }
}

fn input<'a>(tree: &'a Tree, guard: &'a RemovalGuard) -> MoveInput<'a> {
    MoveInput {
        app_name: "oracle",
        runner: "legendary",
        title: "Oracle",
        install_path: tree.old.to_str(),
        new_install_path: tree.new_base.to_str().unwrap(),
        guard,
        app_folder: &tree.app_folder,
        putting_back: false,
    }
}

fn warnings(sink: &Recorded) -> Vec<String> {
    sink.logs
        .lock()
        .unwrap()
        .iter()
        .filter(|(level, _, _)| *level == Level::Warning)
        .map(|(_, _, text)| text.clone())
        .collect()
}

/// A real move: the files land at the destination, the old folder is gone, and the symlink's target is untouched.
#[test]
fn a_real_move_leaves_the_files_at_the_destination_and_the_old_folder_gone() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    // A sibling install the delete must not touch, and the known list says so.
    let other = rig.root().join("Games").join("Other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("keep.txt"), "another game\n").unwrap();
    let guard = guard(
        &rig,
        vec![Known {
            key: "legendary:other".into(),
            path: other.to_string_lossy().into_owned(),
        }],
    );
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();
    let mover = mover(&rig);

    let got = block_on(move_on_unix(&mover, &sink, &input(&tree, &guard))).unwrap();

    let destination = tree.new_base.join("Oracle");
    assert_eq!(
        got,
        MoveOutcome::Done {
            install_path: destination.to_string_lossy().into_owned()
        }
    );
    // The destination holds the install.
    assert_eq!(
        fs::read(destination.join("data").join("pak0.bin")).unwrap(),
        vec![7u8; 4096]
    );
    assert_eq!(
        fs::read_to_string(destination.join("data").join("nested").join("deep.txt")).unwrap(),
        "deep\n"
    );
    assert!(destination.join("Game.sh").is_file());
    // The old folder is gone.
    assert!(!tree.old.exists(), "the old install folder is still there");
    // What the symlink pointed at survives, and so does the other game.
    assert_eq!(
        fs::read_to_string(&tree.outside_file).unwrap(),
        "not part of the install\n"
    );
    assert!(other.join("keep.txt").is_file());
    // The folder the user chose is still there, and nothing above it was touched.
    assert!(tree.new_base.is_dir());
    assert!(rig.root().join("Games").is_dir());
    assert!(warnings(&recorded).is_empty(), "{:?}", warnings(&recorded));
    if has_rsync() {
        // rsync reported its progress as it went.
        assert!(!recorded.progress.lock().unwrap().is_empty());
    } else {
        eprintln!("rsync is absent: the mv -f branch ran and was asserted instead");
    }
}

/// The safety delete over a folder that still holds a symlink (to a directory and to a file): the links are unlinked
/// and what they point at is left (D-15).
#[test]
fn the_safety_delete_unlinks_a_symlink_inside_the_old_folder_and_never_follows_it() {
    let rig = Rig::new();
    let old = rig.root().join("Games").join("Oracle");
    fs::create_dir_all(old.join("data")).unwrap();
    fs::write(old.join("data").join("pak0.bin"), "x").unwrap();
    let outside_dir = rig.root().join("OutsideDir");
    fs::create_dir_all(&outside_dir).unwrap();
    fs::write(outside_dir.join("precious.txt"), "precious\n").unwrap();
    let dir_link = old.join("dir-link");
    if !require_link(
        make_dir_link(&outside_dir, &dir_link, LinkKind::Symlink),
        "a symlink to a directory",
        std::env::var_os("CI").is_some(),
    ) {
        return;
    }
    let outside_file = rig.root().join("outside.txt");
    fs::write(&outside_file, "outside\n").unwrap();
    std::os::unix::fs::symlink(&outside_file, old.join("file-link")).unwrap();

    let guard = guard(&rig, Vec::new());
    let request = removal_request(
        &guard,
        "oracle",
        old.to_str().unwrap(),
        rig.root().join("Moved").join("Oracle").to_str().unwrap(),
        rig.root().join("Moved").to_str().unwrap(),
    );
    let mover = mover(&rig);
    let check = block_on(mover.check_removal(&request));
    assert_eq!(check.overall, Tri::Yes, "{check:?}");
    let removed = block_on(mover.remove_tree(&request));
    assert_eq!(removed.outcome, Outcome::Removed, "{removed:?}");

    assert!(!old.exists(), "the old folder is still there");
    assert_eq!(
        fs::read_to_string(outside_dir.join("precious.txt")).unwrap(),
        "precious\n",
        "the delete followed a directory link"
    );
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), "outside\n");
}

/// A target the guard must refuse: nothing is deleted, whatever the reason.
fn refuses(rig: &Rig, guard: &RemovalGuard, target: &Path, want: Reason) {
    let request = removal_request(
        guard,
        "oracle",
        target.to_str().unwrap(),
        rig.root().join("Moved").join("Oracle").to_str().unwrap(),
        rig.root().join("Moved").to_str().unwrap(),
    );
    let mover = mover(rig);
    let check = block_on(mover.check_removal(&request));
    assert_eq!(check.overall, Tri::No, "{check:?}");
    assert_eq!(check.items[0].reason, want, "{check:?}");
    let removed = block_on(mover.remove_tree(&request));
    assert_eq!(removed.outcome, Outcome::Refused, "{removed:?}");
    assert!(target.exists(), "a refused delete removed {target:?}");
}

/// A request naming a path outside the old install's trust root, a path that is the destination or holds it, one that
/// nests another install and the home folder itself are each refused with their reason, and nothing is deleted.
#[test]
fn a_request_outside_its_trust_root_or_over_something_protected_is_refused() {
    let rig = Rig::new();
    let tree = build_tree(&rig);

    // Outside the trust root the caller names.
    let mut rooted = guard(&rig, Vec::new());
    rooted.trust_root = Some(rig.root().join("Games").to_string_lossy().into_owned());
    refuses(
        &rig,
        &rooted,
        tree.outside_file.parent().unwrap(),
        Reason::OutsideTrustRoot,
    );
    refuses(
        &rig,
        &rooted,
        &rig.root().join("Games"),
        Reason::IsTrustRoot,
    );

    // The home folder (a protected root) and the folder the user chose (its destination's parent).
    let plain = guard(&rig, Vec::new());
    refuses(&rig, &plain, rig.root(), Reason::IsProtectedRoot);
    refuses(&rig, &plain, &tree.new_base, Reason::IsProtectedRoot);

    // An install that nests another install.
    let nested = guard(
        &rig,
        vec![Known {
            key: "legendary:inner".into(),
            path: tree.old.join("data").to_string_lossy().into_owned(),
        }],
    );
    refuses(&rig, &nested, &tree.old, Reason::NestedKnownInstall);

    // A path that is not absolute, and a list of installs that could not be read.
    let relative = removal_request(&plain, "oracle", "Games/Oracle", "/x/Oracle", "/x");
    let mover = mover(&rig);
    let check = block_on(mover.check_removal(&relative));
    assert_eq!(check.overall, Tri::No, "{check:?}");
    let mut unreadable = guard(&rig, Vec::new());
    unreadable.known_installs = None;
    let request = removal_request(
        &unreadable,
        "oracle",
        tree.old.to_str().unwrap(),
        "/x/Oracle",
        "/x",
    );
    let check = block_on(mover.check_removal(&request));
    assert_eq!(check.overall, Tri::Unknown, "{check:?}");
    let removed = block_on(mover.remove_tree(&request));
    assert_eq!(removed.outcome, Outcome::Refused, "{removed:?}");
    assert!(tree.old.join("Game.sh").is_file());
}

/// A move whose delete the guard refuses is still done (the files are at the destination), the old folder stays, and
/// the log carries the one fixed warning with the reason category.
#[test]
fn a_refused_delete_after_a_real_move_leaves_the_old_folder_with_one_warning() {
    if !has_rsync() {
        eprintln!(
            "SKIPPED: rsync is absent, and a refused delete only happens after an rsync move"
        );
        return;
    }
    let rig = Rig::new();
    let tree = build_tree(&rig);
    // The list of installs could not be read: the files move, and the delete refuses.
    let mut guard = guard(&rig, Vec::new());
    guard.known_installs = None;
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();
    let mover = mover(&rig);

    let got = block_on(move_on_unix(&mover, &sink, &input(&tree, &guard))).unwrap();

    let destination = tree.new_base.join("Oracle");
    assert_eq!(
        got,
        MoveOutcome::Done {
            install_path: destination.to_string_lossy().into_owned()
        }
    );
    assert!(destination.join("Game.sh").is_file());
    // `--remove-source-files` took the files; the folder skeleton is what the refused delete left.
    assert!(tree.old.is_dir(), "the refused delete removed the folder");
    assert_eq!(
        warnings(&recorded),
        ["Left the old install folder in place: known-installs-unreadable"]
    );
    // What the symlink pointed at survives.
    assert!(tree.outside_file.is_file());
}

/// With a move that failed the old folder is never asked about: a chosen "folder" that is a regular file makes rsync
/// (and `mv`) fail.
#[test]
fn a_move_that_failed_keeps_the_old_folder() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    fs::remove_dir_all(&tree.new_base).unwrap();
    fs::write(&tree.new_base, "a file, not a folder\n").unwrap();
    let guard = guard(&rig, Vec::new());
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();
    let mover = mover(&rig);

    let got = block_on(move_on_unix(&mover, &sink, &input(&tree, &guard))).unwrap();

    assert!(
        matches!(got, MoveOutcome::Error { .. }),
        "a move into a path that is a file was {got:?}"
    );
    assert!(tree.old.join("Game.sh").is_file());
    assert!(tree.old.join("data").join("pak0.bin").is_file());
    assert!(tree.outside_file.is_file());
}

// ---------------------------------------------------------------------------------------------------------
// The source check before any file is moved (98.2-20)
// ---------------------------------------------------------------------------------------------------------

/// Every file of [`build_tree`]'s install is where it was built.
fn assert_untouched(tree: &Tree, what: &str) {
    for file in ["Game.sh", "data/pak0.bin", "data/nested/deep.txt"] {
        assert!(tree.old.join(file).is_file(), "{what}: {file} left");
    }
    assert!(tree.old.join("outside-link").exists(), "{what}");
    assert!(tree.outside_file.is_file(), "{what}");
}

/// Both movers over one request, each of which must refuse it with `want` and move nothing.
fn both_refuse(rig: &Rig, tree: &Tree, request: &MoveInput<'_>, want: &str, what: &str) {
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();

    let got = block_on(move_on_unix(&mover(rig), &sink, request)).unwrap();
    assert_eq!(
        got,
        MoveOutcome::Error {
            error: want.to_string()
        },
        "{what} (unix)"
    );
    assert_untouched(tree, what);

    let got = block_on(move_on_windows(
        &FakeRobocopyMover::new(rig),
        &sink,
        request,
    ))
    .unwrap();
    assert_eq!(
        got,
        MoveOutcome::Error {
            error: want.to_string()
        },
        "{what} (windows)"
    );
    assert_untouched(tree, what);
    assert!(recorded.progress.lock().unwrap().is_empty(), "{what}");
}

/// A recorded install path that is a protected folder, or holds one, or is a link to such a folder, would have that
/// folder's files moved before the delete guard was ever asked. Nothing moves.
#[test]
fn a_source_that_is_or_holds_a_protected_folder_is_never_moved() {
    for (what, protected) in [("is the root", "."), ("holds the root", "data/nested")] {
        let rig = Rig::new();
        let tree = build_tree(&rig);
        let mut guard = guard(&rig, Vec::new());
        guard
            .protected_roots
            .push(tree.old.join(protected).to_string_lossy().into_owned());
        both_refuse(&rig, &tree, &input(&tree, &guard), SOURCE_PROTECTED, what);
        assert_eq!(fs::read_dir(&tree.new_base).unwrap().count(), 0, "{what}");
    }

    // The recorded path is a link; the folder it names is the protected one.
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let mut guard = guard(&rig, Vec::new());
    guard
        .protected_roots
        .push(tree.old.to_string_lossy().into_owned());
    let link = rig.root().join("Linked");
    std::os::unix::fs::symlink(&tree.old, &link).unwrap();
    let mut through_the_link = input(&tree, &guard);
    through_the_link.install_path = link.to_str();
    both_refuse(
        &rig,
        &tree,
        &through_the_link,
        SOURCE_PROTECTED,
        "a link to the root",
    );
}

/// `rsync --remove-source-files` removes a file the destination already holds, and a destination that is the source
/// holds every one: picking the folder the game is already in emptied the install (measured with macOS openrsync).
#[test]
fn a_destination_that_is_the_install_or_inside_it_moves_nothing() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let guard = guard(&rig, Vec::new());
    let parent = tree.old.parent().unwrap().to_path_buf();
    // A folder whose entry for this game is a link back to the install.
    let linked_base = rig.root().join("LinkedBase");
    fs::create_dir_all(&linked_base).unwrap();
    std::os::unix::fs::symlink(&tree.old, linked_base.join("Oracle")).unwrap();

    for (what, chosen) in [
        ("the folder it is in", parent),
        ("the install itself", tree.old.clone()),
        ("a folder inside it", tree.old.join("data")),
        ("a link back to it", linked_base),
    ] {
        let mut request = input(&tree, &guard);
        request.new_install_path = chosen.to_str().unwrap();
        both_refuse(&rig, &tree, &request, DESTINATION_OVERLAPS, what);
    }
}

// ---------------------------------------------------------------------------------------------------------
// The Windows mover over a fake robocopy (D-48 D)
// ---------------------------------------------------------------------------------------------------------

/// A miniature robocopy: `<src> <dst> [/MIR] [/E] ...`. The destination arrives in win32 form, which the script turns
/// back into a path. `/MIR` purges what the source does not have, as the real flag does; `/E` alone copies and purges
/// nothing. The mover passes no move flag (WR-02), so the fake has none: the old folder goes only through
/// `gamelib-safety`. It prints a half-way progress line and its file in one write (two writes can reach the mover as two
/// chunks, and the second would carry no percent) and exits with `__EXIT__` (1, files copied, unless a test asks
/// for another code).
///
/// WR-60: this script deletes files, so it fails closed. `__ROOT__` is replaced with the rig's root when
/// [`FakeRobocopyMover::new`] writes the script (no environment is needed, so a spawn with a cleared environment
/// still has it). `set -eu` stops it on an unset operand; a missing or empty operand, a path with a `..` part, or a
/// source or destination outside the root exits 16 before any mkdir, cp or rm, so an argv regression that empties an
/// operand can never reach `rm -rf /*`.
const FAKE_ROBOCOPY: &str = r#"#!/bin/sh
set -eu
root='__ROOT__'
if [ "$#" -lt 2 ] || [ -z "${1:-}" ] || [ -z "${2:-}" ]; then
  echo "fake robocopy: both operands are required" >&2
  exit 16
fi
src="$1"
dst=$(printf '%s' "$2" | tr '\\' '/')
shift 2
for operand in "$src" "$dst"; do
  case "$operand" in
    */../*|*/..|../*) echo "fake robocopy: refusing a path with a .. part: $operand" >&2; exit 16 ;;
  esac
  case "$operand" in
    "$root"/*) ;;
    *) echo "fake robocopy: refusing a path outside its root: $operand" >&2; exit 16 ;;
  esac
done
mir=0
for flag in "$@"; do
  case "$flag" in
    /MIR) mir=1 ;;
  esac
done
mkdir -p "$dst"
if [ "$mir" = 1 ]; then rm -rf "$dst"/* "$dst"/.[!.]*; fi
cp -R "$src"/. "$dst"/
printf '  50%%\r%s' "$dst/pak0.bin"
exit __EXIT__
"#;

/// The production mover with `robocopy` answered by [`FAKE_ROBOCOPY`].
struct FakeRobocopyMover {
    inner: LaunchMover,
    script: PathBuf,
}

impl FakeRobocopyMover {
    fn new(rig: &Rig) -> FakeRobocopyMover {
        FakeRobocopyMover::exiting(rig, 1)
    }

    /// The fake made to exit with `code` after its copy (8 is a failed robocopy).
    fn exiting(rig: &Rig, code: i32) -> FakeRobocopyMover {
        let script = rig.root().join("fake-robocopy.sh");
        let root = rig.root().to_str().unwrap().to_string();
        assert!(
            !root.contains('\''),
            "the rig root cannot be single-quoted into the script: {root}"
        );
        fs::write(
            &script,
            FAKE_ROBOCOPY
                .replace("__ROOT__", &root)
                .replace("__EXIT__", &code.to_string()),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        FakeRobocopyMover {
            inner: mover(rig),
            script,
        }
    }
}

impl MoveSpawner for FakeRobocopyMover {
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
        assert_eq!(command, "robocopy");
        let script = self.script.to_str().unwrap();
        self.inner.spawn(script, args, on_data)
    }

    fn copy_complete<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool> {
        self.inner.copy_complete(source, destination)
    }

    fn check_removal<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::Reply> {
        self.inner.check_removal(request)
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::RemoveReply> {
        self.inner.remove_tree(request)
    }
}

/// The production mover with rsync unable to start (Linux without rsync), so the move takes the `mv -f` fallback. What
/// it is asked to spawn is kept, so a test can see that no `mv` ran.
struct FallbackMover {
    inner: LaunchMover,
    spawned: Mutex<Vec<String>>,
}

impl FallbackMover {
    fn new(rig: &Rig) -> FallbackMover {
        FallbackMover {
            inner: mover(rig),
            spawned: Mutex::new(Vec::new()),
        }
    }

    fn spawned(&self) -> Vec<String> {
        self.spawned.lock().unwrap().clone()
    }
}

impl MoveSpawner for FallbackMover {
    fn probe<'a>(
        &'a self,
        _command: &'a str,
        _args: &'a [String],
        _timeout: Duration,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(async { Err(StartFailure) })
    }

    fn spawn<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        on_data: Option<OnData>,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        self.spawned
            .lock()
            .unwrap()
            .push(format!("{command} {}", args.join(" ")));
        self.inner.spawn(command, args, on_data)
    }

    fn copy_complete<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool> {
        self.inner.copy_complete(source, destination)
    }

    fn copy_into<'a>(&'a self, source: &'a str, destination: &'a str) -> MoveFuture<'a, bool> {
        self.inner.copy_into(source, destination)
    }

    fn check_removal<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::Reply> {
        self.inner.check_removal(request)
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::RemoveReply> {
        self.inner.remove_tree(request)
    }
}

/// The move the fake robocopy sees: the same install, the mover's real argv.
fn windows_move(rig: &Rig, tree: &Tree) -> (MoveOutcome, PathBuf) {
    windows_move_with(rig, tree, FakeRobocopyMover::new(rig))
}

fn windows_move_with(rig: &Rig, tree: &Tree, mover: FakeRobocopyMover) -> (MoveOutcome, PathBuf) {
    let guard = guard(rig, Vec::new());
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded;
    let got = block_on(move_on_windows(&mover, &sink, &input(tree, &guard))).unwrap();
    (got, tree.new_base.join("Oracle"))
}

/// D-48 D, the prohibition: a file already in the destination that the install does not have survives the move. The
/// control runs the same fake with `/MIR`, which purges it, so the survival is the argv's doing.
#[test]
fn a_windows_move_never_deletes_a_file_the_destination_already_holds() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let destination = tree.new_base.join("Oracle");
    // Only this game's own unfinished move is ever copied into (CR-01): a first run that copied and then failed.
    let (first, _) = windows_move_with(&rig, &tree, FakeRobocopyMover::exiting(&rig, 8));
    assert!(matches!(first, MoveOutcome::Error { .. }), "{first:?}");
    fs::create_dir_all(destination.join("saves")).unwrap();
    fs::write(
        destination.join("saves").join("slot1.sav"),
        "the user's own\n",
    )
    .unwrap();
    fs::write(destination.join("notes.txt"), "kept\n").unwrap();

    let (got, _) = windows_move(&rig, &tree);

    // The destination as the mover answers it is win32 text; the files are where the unix form says.
    assert!(
        matches!(got, MoveOutcome::Done { .. }),
        "a robocopy exit of 1 is done: {got:?}"
    );
    assert!(destination.join("saves").join("slot1.sav").is_file());
    assert!(destination.join("notes.txt").is_file());
    // What the install brought arrived, and the guarded delete (not robocopy) removed the source.
    assert!(destination.join("data").join("pak0.bin").is_file());
    assert!(destination
        .join("data")
        .join("nested")
        .join("deep.txt")
        .is_file());
    assert!(
        !tree.old.exists(),
        "the safety delete removes the old folder"
    );

    // Control: the old argv would have purged both.
    let control = Rig::new();
    let tree = build_tree(&control);
    let destination = tree.new_base.join("Oracle");
    fs::create_dir_all(&destination).unwrap();
    fs::write(destination.join("notes.txt"), "lost\n").unwrap();
    let script = FakeRobocopyMover::new(&control).script;
    // WR-60: an isolated environment (`env_clear` plus PATH only), the fake needs nothing else.
    let status = std::process::Command::new(&script)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .arg(&tree.old)
        .arg(&destination)
        .args(["/MIR", "/NJH", "/NJS", "/NDL"])
        .output()
        .unwrap()
        .status;
    assert_eq!(status.code(), Some(1));
    assert!(
        !destination.join("notes.txt").exists(),
        "the control did not purge: the fake cannot tell /MIR from /E"
    );
}

/// 91 review WR-02: through the production mover every progress message has blank bytes and a blank ETA. The percent is not
/// asserted: how the pipe splits the fake's output into chunks is not fixed.
#[test]
fn a_windows_move_progress_has_blank_bytes_and_a_blank_eta() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let guard = guard(&rig, Vec::new());
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();
    let mover = FakeRobocopyMover::new(&rig);

    let got = block_on(move_on_windows(&mover, &sink, &input(&tree, &guard))).unwrap();

    assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    let progress = recorded.progress.lock().unwrap();
    assert!(!progress.is_empty(), "no progress was sent");
    for message in progress.iter() {
        assert_eq!(message["progress"]["bytes"], "", "{message}");
        assert_eq!(message["progress"]["eta"], "", "{message}");
    }
}

/// Run the fake directly, in an isolated environment (WR-60), and return its exit code and stderr.
fn run_fake(script: &Path, args: &[&std::ffi::OsStr]) -> (Option<i32>, String) {
    let out = std::process::Command::new(script)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// WR-60: a missing or empty operand is refused with exit 16 and nothing under the rig root changes. The empty-operand
/// run passes no flag, so no `rm` is on its path even if the refusal failed.
#[test]
fn the_fake_robocopy_refuses_a_missing_operand_and_deletes_nothing() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let script = FakeRobocopyMover::new(&rig).script;

    let (code, stderr) = run_fake(&script, &[tree.old.as_os_str(), std::ffi::OsStr::new("")]);
    assert_eq!(code, Some(16), "an empty destination: {stderr}");
    let (code, stderr) = run_fake(&script, &[tree.old.as_os_str()]);
    assert_eq!(code, Some(16), "one operand: {stderr}");
    let (code, stderr) = run_fake(&script, &[]);
    assert_eq!(code, Some(16), "no operand: {stderr}");

    assert!(tree.old.join("Game.sh").is_file());
    assert!(tree.old.join("data").join("pak0.bin").is_file());
    assert!(tree.outside_file.is_file());
    assert_eq!(
        fs::read_dir(&tree.new_base).unwrap().count(),
        0,
        "the refusal created something in the destination base"
    );
}

/// WR-60: a path outside the fake's root is refused with exit 16 and the sentinel in the other rig survives. Both
/// operands point at a second rig's temporary root, never at `/` or the home folder.
#[test]
fn the_fake_robocopy_refuses_a_path_outside_its_root() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let script = FakeRobocopyMover::new(&rig).script;
    let other = Rig::new();
    let other_tree = build_tree(&other);
    let sentinel = other_tree.new_base.join("sentinel.txt");
    fs::write(&sentinel, "must survive\n").unwrap();

    // A destination outside the root, with the purge flag.
    let (code, stderr) = run_fake(
        &script,
        &[
            tree.old.as_os_str(),
            other_tree.new_base.as_os_str(),
            std::ffi::OsStr::new("/MIR"),
        ],
    );
    assert_eq!(code, Some(16), "a destination outside the root: {stderr}");
    assert!(sentinel.is_file(), "the purge ran outside the root");

    // A source outside the root, with the move flag.
    let (code, stderr) = run_fake(
        &script,
        &[
            other_tree.old.as_os_str(),
            tree.new_base.as_os_str(),
            std::ffi::OsStr::new("/MOVE"),
        ],
    );
    assert_eq!(code, Some(16), "a source outside the root: {stderr}");
    assert!(other_tree.old.join("Game.sh").is_file());

    // A path that climbs out of the root through `..` is refused too.
    let climbing = tree.old.join("..").join("..").join("..");
    let (code, stderr) = run_fake(
        &script,
        &[
            tree.old.as_os_str(),
            climbing.as_os_str(),
            std::ffi::OsStr::new("/MIR"),
        ],
    );
    assert_eq!(code, Some(16), "a path with a .. part: {stderr}");
    assert!(tree.old.join("Game.sh").is_file());
}

/// WR-02: a good copy leaves the files at the destination, and the old folder is removed by the guarded delete (the
/// fake has no move flag, so nothing but `gamelib-safety` can have removed it). A symlink out of the install keeps its
/// target.
#[test]
fn a_windows_move_copies_then_the_guarded_delete_removes_the_old_folder() {
    let rig = Rig::new();
    let tree = build_tree(&rig);

    let (got, destination) = windows_move(&rig, &tree);

    assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    assert!(destination.join("Game.sh").is_file());
    assert!(destination.join("data").join("pak0.bin").is_file());
    assert!(!tree.old.exists(), "the old folder was not deleted");
    assert!(tree.outside_file.is_file(), "the delete followed a link");
}

/// WR-02: a robocopy that exits 8 after its copy answers an error and deletes nothing: every file of the old install is
/// still there and the answer carries no path to record, so the install is whole where it was.
#[test]
fn a_failed_windows_copy_keeps_every_file_of_the_old_install() {
    let rig = Rig::new();
    let tree = build_tree(&rig);

    let (got, _) = windows_move_with(&rig, &tree, FakeRobocopyMover::exiting(&rig, 8));

    assert!(
        matches!(&got, MoveOutcome::Error { error } if error == "robocopy exited with code 8"),
        "{got:?}"
    );
    assert!(tree.old.join("Game.sh").is_file());
    assert!(tree.old.join("data").join("pak0.bin").is_file());
    assert!(tree
        .old
        .join("data")
        .join("nested")
        .join("deep.txt")
        .is_file());
    assert!(tree.old.join("outside-link").exists());
    assert!(tree.outside_file.is_file());
}

// ---------------------------------------------------------------------------------------------------------
// An occupied destination (98.2 review CR-01)
// ---------------------------------------------------------------------------------------------------------

/// Another store's copy of the game often uses the same folder name. A move never merges into it: nothing moves and
/// neither folder changes.
#[test]
fn a_destination_that_already_holds_files_is_never_merged_into() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let destination = tree.new_base.join("Oracle");
    fs::create_dir_all(&destination).unwrap();
    fs::write(destination.join("Game.sh"), "the other store's\n").unwrap();
    let guard = guard(&rig, Vec::new());

    both_refuse(
        &rig,
        &tree,
        &input(&tree, &guard),
        DESTINATION_OCCUPIED,
        "an occupied destination",
    );
    assert_eq!(
        fs::read_to_string(destination.join("Game.sh")).unwrap(),
        "the other store's\n"
    );
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 1);
}

/// An interrupted move goes on into what it left, and only that: GameLib's own record, kept in the app data folder,
/// names the game, the source and the destination. A completed move leaves no record.
#[test]
fn an_interrupted_move_is_taken_up_again_only_by_its_own_record() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let destination = tree.new_base.join("Oracle");
    let guard = guard(&rig, Vec::new());
    let request = input(&tree, &guard);
    // The record holds the destination as the mover answers it: win32 text from the Windows mover.
    let win32 = destination.to_str().unwrap().replace('/', "\\");
    let record = MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: tree.old.to_str().unwrap(),
        to: &win32,
    };

    // A robocopy that fails after its copy: the destination is left occupied, and the record is there.
    let (got, _) = windows_move_with(&rig, &tree, FakeRobocopyMover::exiting(&rig, 8));
    assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
    assert!(record.matches(), "the unfinished move left no record");
    assert!(!destination.join(".gamelib").exists());

    // Another game, and the same game from another folder, are still refused.
    let other_app = MoveInput {
        app_name: "other",
        ..input(&tree, &guard)
    };
    both_refuse(
        &rig,
        &tree,
        &other_app,
        DESTINATION_OCCUPIED,
        "another game",
    );
    let elsewhere = rig.root().join("Copy").join("Oracle");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("Game.sh"), "another copy\n").unwrap();
    let other_source = MoveInput {
        install_path: elsewhere.to_str(),
        ..input(&tree, &guard)
    };
    both_refuse(
        &rig,
        &tree,
        &other_source,
        DESTINATION_OCCUPIED,
        "another source",
    );

    // The same move goes on, completes and clears its record.
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded;
    let got = block_on(move_on_windows(
        &FakeRobocopyMover::new(&rig),
        &sink,
        &request,
    ))
    .unwrap();
    assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    assert!(!tree.old.exists());
    assert!(destination.join("data").join("pak0.bin").is_file());
    assert!(!record.file().exists(), "a completed move kept its record");
}

/// The user's decision (quick 261223-hqo): one record per destination. A second interrupted move of the game into
/// another folder leaves both leftovers recorded, and finishing into the first removes only its own record.
#[test]
fn a_second_interrupted_move_elsewhere_keeps_both_leftovers() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let other_base = rig.root().join("Other");
    fs::create_dir_all(&other_base).unwrap();
    let guard = guard(&rig, Vec::new());
    let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
    let win32 = |base: &Path| base.join("Oracle").to_str().unwrap().replace('/', "\\");
    let moved = win32(&tree.new_base);
    let other = win32(&other_base);
    let record = |to: &str| -> bool {
        MoveRecord {
            app_folder: &tree.app_folder,
            runner: "legendary",
            app_name: "oracle",
            from: tree.old.to_str().unwrap(),
            to,
        }
        .matches()
    };
    let file_of = |to: &str| {
        MoveRecord {
            app_folder: &tree.app_folder,
            runner: "legendary",
            app_name: "oracle",
            from: tree.old.to_str().unwrap(),
            to,
        }
        .file()
    };

    let (first, _) = windows_move_with(&rig, &tree, FakeRobocopyMover::exiting(&rig, 8));
    assert!(matches!(first, MoveOutcome::Error { .. }), "{first:?}");
    let elsewhere = MoveInput {
        new_install_path: other_base.to_str().unwrap(),
        ..input(&tree, &guard)
    };
    let second = block_on(move_on_windows(
        &FakeRobocopyMover::exiting(&rig, 8),
        &sink,
        &elsewhere,
    ))
    .unwrap();
    assert!(matches!(second, MoveOutcome::Error { .. }), "{second:?}");
    assert!(record(&moved), "the second move replaced the first record");
    assert!(record(&other));

    let (done, _) = windows_move_with(&rig, &tree, FakeRobocopyMover::new(&rig));
    let MoveOutcome::Done { install_path } = &done else {
        panic!("{done:?}");
    };
    assert!(!tree.old.exists());
    assert!(tree
        .new_base
        .join("Oracle")
        .join("data")
        .join("pak0.bin")
        .is_file());
    assert!(!file_of(&moved).exists());
    assert!(file_of(&other).exists());
    // The game now lives where the move took it, and the other leftover's record follows it there.
    assert!(MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: install_path,
        to: &other,
    }
    .matches());
}

/// The same over the real rsync, or the fallback's copy where rsync is absent: what a cut-off transfer left is
/// completed, not refused.
#[test]
fn a_recorded_rsync_move_completes_into_what_it_left() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let destination = tree.new_base.join("Oracle");
    fs::create_dir_all(&destination).unwrap();
    fs::write(destination.join("Game.sh"), "#!/bin/sh\n").unwrap();
    let record = MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: tree.old.to_str().unwrap(),
        to: destination.to_str().unwrap(),
    };
    record.write().unwrap();
    let guard = guard(&rig, Vec::new());
    let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());

    let got = block_on(move_on_unix(&mover(&rig), &sink, &input(&tree, &guard))).unwrap();

    assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    assert!(!tree.old.exists());
    assert!(destination.join("data").join("pak0.bin").is_file());
    assert!(!record.file().exists());
}

/// Writes `bytes` to `path` and dates it `seconds` after the epoch.
fn put_dated(path: &Path, bytes: &[u8], seconds: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

/// Finishes a recorded move into a destination that holds the two shapes of partial file a killed rsync leaves (quick
/// 261230-scz) and three files that only look like one. The two go; the three stay.
fn finishes_without_the_partial_files(rig: &Rig, spawner: &dyn MoveSpawner) {
    const RECORDED_AT: u64 = 1_700_000_000;
    let after = RECORDED_AT + 60;
    let tree = build_tree(rig);
    // A file of the game whose name has the shape, in the source and cut short at the destination.
    let of_the_game = Path::new("data").join(".pak0.bin.InSrc1");
    fs::write(tree.old.join(&of_the_game), [3u8; 200]).unwrap();

    let destination = tree.new_base.join("Oracle");
    let data = destination.join("data");
    let gnu = data.join("nested").join(".deep.txt.Ab3dE9");
    let openrsync = data.join(".pak0.bin.Tm0MBfH9zq");
    let older = data.join(".pak0.bin.0ld0000001");
    let alone = data.join(".missing.bin.Ab3dE9XyZ0");
    put_dated(&gnu, b"de", after);
    put_dated(&openrsync, &[7u8; 100], after);
    put_dated(&older, &[7u8; 100], RECORDED_AT - 1);
    put_dated(&alone, b"mine", after);
    put_dated(&destination.join(&of_the_game), &[3u8; 50], after);

    let record = MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: tree.old.to_str().unwrap(),
        to: destination.to_str().unwrap(),
    };
    record.write().unwrap();
    fs::File::options()
        .write(true)
        .open(record.file())
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(RECORDED_AT))
        .unwrap();
    let guard = guard(rig, Vec::new());
    let recorded = Arc::new(Recorded::default());
    let sink: Arc<dyn MoveSink> = recorded.clone();

    let got = block_on(move_on_unix(spawner, &sink, &input(&tree, &guard))).unwrap();

    assert!(matches!(got, MoveOutcome::Done { .. }), "{got:?}");
    assert!(!gnu.exists(), "the 6-character partial file is still there");
    assert!(
        !openrsync.exists(),
        "the 10-character partial file is still there"
    );
    assert_eq!(fs::read(&older).unwrap(), [7u8; 100]);
    assert_eq!(fs::read(&alone).unwrap(), b"mine");
    assert_eq!(
        fs::read(destination.join(&of_the_game)).unwrap(),
        [3u8; 200]
    );
    assert_eq!(fs::read(data.join("pak0.bin")).unwrap(), vec![7u8; 4096]);
    assert_eq!(
        fs::read_to_string(data.join("nested").join("deep.txt")).unwrap(),
        "deep\n"
    );
    assert!(destination.join("Game.sh").is_file());
    assert_eq!(
        fs::read_link(destination.join("outside-link")).unwrap(),
        tree.outside_file
    );
    assert!(!tree.old.exists(), "the old install folder is still there");
    assert!(!record.file().exists(), "a completed move kept its record");
    assert!(warnings(&recorded).is_empty(), "{:?}", warnings(&recorded));
    assert!(recorded.logs.lock().unwrap().iter().any(|(_, _, text)| {
        text == "Removed unfinished temporary files from the destination: 2"
    }));
}

#[test]
fn finishing_a_move_over_rsync_takes_out_the_partial_files() {
    let rig = Rig::new();
    finishes_without_the_partial_files(&rig, &mover(&rig));
}

#[test]
fn finishing_a_move_with_the_fallback_copy_takes_out_the_partial_files() {
    let rig = Rig::new();
    let fallback = FallbackMover::new(&rig);
    finishes_without_the_partial_files(&rig, &fallback);
    assert!(
        fallback.spawned().is_empty(),
        "mv ran: {:?}",
        fallback.spawned()
    );
}

/// What a cross-filesystem `mv` leaves when it is cut off is taken up by the fallback's copy, into the folder itself.
#[test]
fn an_interrupted_fallback_move_is_taken_up_again_into_the_folder_it_left() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new();
    let tree = build_tree(&rig);
    fs::write(tree.old.join("data").join("run.sh"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(
        tree.old.join("data").join("run.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let destination = tree.new_base.join("Oracle");
    // What the cut-off copy left: a whole file, a file cut short under its real name, and one the install lacks.
    fs::create_dir_all(destination.join("data")).unwrap();
    fs::write(destination.join("Game.sh"), "#!/bin/sh\n").unwrap();
    fs::write(destination.join("data").join("pak0.bin"), vec![7u8; 100]).unwrap();
    fs::write(destination.join("notes.txt"), "mine\n").unwrap();
    let record = MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: tree.old.to_str().unwrap(),
        to: destination.to_str().unwrap(),
    };
    record.write().unwrap();
    let guard = guard(&rig, Vec::new());
    let sink: Arc<dyn MoveSink> = Arc::new(Recorded::default());
    let fallback = FallbackMover::new(&rig);

    let got = block_on(move_on_unix(&fallback, &sink, &input(&tree, &guard))).unwrap();

    assert_eq!(
        got,
        MoveOutcome::Done {
            install_path: destination.to_str().unwrap().to_string()
        }
    );
    assert_eq!(
        fs::read(destination.join("data").join("pak0.bin")).unwrap(),
        vec![7u8; 4096]
    );
    assert_eq!(
        fs::read_to_string(destination.join("data").join("nested").join("deep.txt")).unwrap(),
        "deep\n"
    );
    assert_eq!(
        fs::read_to_string(destination.join("Game.sh")).unwrap(),
        "#!/bin/sh\n"
    );
    let run = fs::metadata(destination.join("data").join("run.sh")).unwrap();
    assert_ne!(run.permissions().mode() & 0o111, 0, "run.sh lost its mode");
    let link = destination.join("outside-link");
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&link).unwrap(), tree.outside_file);
    assert_eq!(
        fs::read_to_string(&tree.outside_file).unwrap(),
        "not part of the install\n"
    );
    assert_eq!(
        fs::read_to_string(destination.join("notes.txt")).unwrap(),
        "mine\n"
    );
    assert!(!destination.join("Oracle").exists(), "the install nested");
    assert!(!tree.old.exists());
    assert!(!record.file().exists());
    assert!(
        fallback.spawned().is_empty(),
        "mv ran: {:?}",
        fallback.spawned()
    );
    for folder in [destination.clone(), destination.join("data")] {
        for entry in fs::read_dir(&folder).unwrap() {
            let name = entry.unwrap().file_name();
            assert!(
                !name.to_string_lossy().starts_with(".gamelib-copy-"),
                "a temporary file was left in {folder:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The copy is checked before the source goes (98.2 review WR-02)
// ---------------------------------------------------------------------------------------------------------

/// A robocopy that answers success with a file not copied (a mismatch of a file against a folder, which it reports as
/// exit bit 4, or a run ended from outside with code 1) must not cost that file: the old folder is kept whole.
#[test]
fn a_windows_move_that_did_not_copy_every_file_keeps_the_old_folder() {
    let rig = Rig::new();
    let tree = build_tree(&rig);
    let destination = tree.new_base.join("Oracle");
    // A folder stands where the install has a file, so that file never arrives.
    fs::create_dir_all(destination.join("Game.sh")).unwrap();
    MoveRecord {
        app_folder: &tree.app_folder,
        runner: "legendary",
        app_name: "oracle",
        from: tree.old.to_str().unwrap(),
        to: &destination.to_str().unwrap().replace('/', "\\"),
    }
    .write()
    .unwrap();

    let (got, _) = windows_move(&rig, &tree);

    assert!(matches!(got, MoveOutcome::Error { .. }), "{got:?}");
    assert!(tree.old.join("Game.sh").is_file(), "the file is gone");
    assert!(tree.old.join("data").join("pak0.bin").is_file());
}

// ---------------------------------------------------------------------------------------------------------
// Another install inside the source (98.2 security audit T-98.2-40)
// ---------------------------------------------------------------------------------------------------------

/// The movers take everything under the source before the delete guard is asked, so a source holding another game is
/// refused before anything moves. So is a source that is the very folder another game is recorded at.
#[test]
fn a_source_that_holds_another_install_is_never_moved() {
    for (what, inside) in [("a folder inside it", "data"), ("the same folder", ".")] {
        let rig = Rig::new();
        let tree = build_tree(&rig);
        let guard = guard(
            &rig,
            vec![Known {
                key: "gog:inner".into(),
                path: tree.old.join(inside).to_string_lossy().into_owned(),
            }],
        );
        both_refuse(
            &rig,
            &tree,
            &input(&tree, &guard),
            "GameLib won't move this game: its install folder holds another game's install.",
            what,
        );
        assert_eq!(fs::read_dir(&tree.new_base).unwrap().count(), 0, "{what}");
    }
}
