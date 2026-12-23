//! A quit during a runner clone stops it inside the exit budget and leaves the next launch able to recover (97.1-05: the
//! phase's concurrency edge for the clone, STM-05, T-97.1-15 and T-97.1-16, the Rust shutdown convention).
//!
//! The clone is one long `cp` (about 1 GB, up to 900 s). When GameLib quits, `ensure_runner` must not wait for it:
//! the shutdown token fires, the call cancels the running tool through its cancel id (`drm-runner-clone:<build>` or
//! `overlay-runner-clone:<build>`, so the engine ends the child), answers `Cancelled` within the exit budget's child grace
//! (1.5 s) and renames nothing into place. The half-made partial directory stays where it is (a 1 GB removal does not fit the
//! exit budget); the next `ensure_runner` prunes it and builds.
//!
//! The scripted `cp` here never finishes by itself, so the only way the call can answer is by racing the token. The token is a
//! local one, not the process-global one: a cancelled global token cannot be reset, and this binary holds more than one test.
//! The exit contract's other halves have no part here by design: the clone holds no registrant (its caller holds one for the
//! whole step) and spawns nothing of its own (`ProdRunTool` runs through the engine's spec runner, helper class).
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_steambridge::clone::build::{ensure_runner, prune_stale, runner_input, CloneOutcome};
use gamelib_steambridge::clone::detect::{CrossoverAllowed, NtdllFacts};
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::fs::ABANDONED_AFTER;
use gamelib_steambridge::clone::ntdll_patch::{sha256_hex, NtdllPatchResult};
use gamelib_steambridge::clone::patch_table::{NtdllPatchRow, NTDLL_PATCH_ROWS};
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::clone::verify::RunnerSource;
use gamelib_steambridge::clone::{CloneCtx, Policy};
use tokio_util::sync::CancellationToken;

const BUILD: &str = "26.3.0.39832";
const CLEAN: &str = "clean ntdll bytes";
const PATCHED: &str = "patched ntdll bytes";

/// The five keys CrossOver's loaders carry as shipped, and the dyld one a re-signed loader holds.
const KEYS: [&str; 6] = [
    "com.apple.security.cs.allow-unsigned-executable-memory",
    "com.apple.security.cs.disable-executable-page-protection",
    "com.apple.security.cs.disable-library-validation",
    "com.apple.security.device.audio-input",
    "com.apple.security.device.camera",
    "com.apple.security.cs.allow-dyld-environment-variables",
];

/// What the first `cp -c` leaves at its destination instead of the tree, before it answers 1.
enum FirstCopy {
    /// A link to this folder, in a partial that then cannot be written, so the link cannot be removed.
    LockedLink(PathBuf),
    /// Half of the tree.
    Half,
}

/// Every tool the clone core runs, scripted: `cp` copies the tree (or hangs until the test is over), the entitlement dump
/// always answers the six keys, the signer and the scrub succeed, `ps` lists what the test says.
#[derive(Default)]
struct Tools {
    hang_cp: AtomicBool,
    cp_started: AtomicBool,
    cancelled: Mutex<Vec<String>>,
    ps: Mutex<String>,
    first_copy: Mutex<Option<FirstCopy>>,
    /// Every tool run, in order.
    runs: Mutex<Vec<(String, Vec<String>)>>,
}

impl Tools {
    /// The programs run so far, in order.
    fn programs(&self) -> Vec<String> {
        let runs = self.runs.lock().unwrap();
        runs.iter().map(|(tool, _)| tool.clone()).collect()
    }

    fn answer(&self, tool: &str, args: &[String]) -> ToolRun {
        let ok = ToolRun::done("");
        match (tool, args.first().map(String::as_str)) {
            ("/usr/bin/codesign", Some("-d")) => {
                let mut xml =
                    String::from("<?xml version=\"1.0\"?>\n<plist version=\"1.0\">\n<dict>\n");
                for key in KEYS {
                    xml.push_str(&format!("\t<key>{key}</key>\n\t<true/>\n"));
                }
                xml.push_str("</dict>\n</plist>\n");
                ToolRun::done(&xml)
            }
            ("/usr/bin/codesign", Some("-dv")) => ToolRun {
                code: Some(1),
                stderr: "code object is not signed at all".to_string(),
                ..ToolRun::default()
            },
            ("/bin/ps", _) => ToolRun::done(&self.ps.lock().unwrap()),
            ("/bin/cp", flag) => {
                let [.., src, dest] = args else {
                    return ToolRun::default();
                };
                let (src, dest) = (Path::new(src), Path::new(dest));
                if flag == Some("-c") {
                    if let Some(planted) = self.first_copy.lock().unwrap().as_ref() {
                        plant(planted, dest);
                        return ToolRun {
                            code: Some(1),
                            ..ToolRun::default()
                        };
                    }
                }
                // As the real `cp`: a destination that is a directory, links followed, receives the copy as a child.
                let target = if dest.is_dir() {
                    dest.join(src.file_name().expect("a source name"))
                } else {
                    dest.to_path_buf()
                };
                copy_tree(src, &target).expect("copy the installed tree");
                ok
            }
            _ => ok,
        }
    }
}

impl RunToolPort for Tools {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        _timeout_ms: u64,
        _cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        self.runs
            .lock()
            .unwrap()
            .push((tool.to_string(), args.clone()));
        if tool == "/bin/cp" && self.hang_cp.load(Ordering::SeqCst) {
            self.cp_started.store(true, Ordering::SeqCst);
            // A copy that never finishes: only the token can end the call that waits for it.
            return Box::pin(std::future::pending());
        }
        let answer = self.answer(tool, &args);
        Box::pin(async move { answer })
    }

    fn cancel(&self, cancel_id: &str) {
        self.cancelled.lock().unwrap().push(cancel_id.to_string());
    }
}

fn plant(planted: &FirstCopy, dest: &Path) {
    match planted {
        FirstCopy::LockedLink(victim) => {
            symlink(victim, dest).expect("plant the link");
            let partial = dest.parent().expect("the partial");
            fs::set_permissions(partial, fs::Permissions::from_mode(0o500))
                .expect("lock the partial");
        }
        FirstCopy::Half => write(&dest.join("half-copied"), "x", 0o644),
    }
}

fn copy_tree(src: &Path, dest: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        symlink(fs::read_link(src)?, dest)
    } else if meta.is_dir() {
        fs::create_dir(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dest.join(entry.file_name()))?;
        }
        fs::set_permissions(dest, meta.permissions())
    } else {
        fs::copy(src, dest)?;
        fs::File::options()
            .write(true)
            .open(dest)?
            .set_modified(meta.modified()?)?;
        Ok(())
    }
}

fn write(path: &Path, text: &str, mode: u32) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("make a directory");
    fs::write(path, text).expect("write a file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set a mode");
}

/// A world: the installed CrossOver, the DRM component and GameLib's app folder, in a scratch directory.
struct World {
    _scratch: tempfile::TempDir,
    app_folder: PathBuf,
    cx_root: PathBuf,
    component: PathBuf,
}

fn world() -> World {
    let scratch = tempfile::tempdir().expect("a scratch folder");
    let root = fs::canonicalize(scratch.path()).expect("a real path");
    let app = root.join("Applications/CrossOver.app");
    let cx = app.join("Contents/SharedSupport/CrossOver");
    let hosted = cx.join("CrossOver-Hosted Application");
    for name in ["wine", "wineloader", "wineserver"] {
        write(&hosted.join(name), name, 0o755);
    }
    symlink("CrossOver-Hosted Application", cx.join("bin")).expect("the bin link");
    write(&cx.join("lib/wine/x86_64-unix/wine"), "loader bytes", 0o755);
    write(&cx.join("lib/wine/x86_64-windows/ntdll.dll"), CLEAN, 0o644);
    write(&cx.join("share/wine/wine.inf"), "inf", 0o644);
    let component = root.join(format!(
        "GameLib/steam-bridge/drm/component/steamclient-layer-cx{BUILD}"
    ));
    write(&component.join("lsteamclient.dll"), "dll bytes", 0o644);
    write(&component.join("lsteamclient.so"), "so bytes", 0o644);
    write(
        &component.join(format!("detour-cx{BUILD}.bin")),
        "payload",
        0o644,
    );
    World {
        app_folder: root.join("GameLib"),
        cx_root: cx,
        component,
        _scratch: scratch,
    }
}

fn crossover(world: &World, policy: Policy) -> CrossoverAllowed {
    let ntdll = (policy == Policy::Drm).then(|| {
        let patched: &'static str = Box::leak(sha256_hex(PATCHED.as_bytes()).into_boxed_str());
        let row = NtdllPatchRow {
            patched_sha256: patched,
            ..NTDLL_PATCH_ROWS[0].clone()
        };
        NtdllFacts {
            clean_sha256: sha256_hex(CLEAN.as_bytes()),
            row: Box::leak(Box::new(row)),
        }
    });
    CrossoverAllowed {
        app_path: world
            .cx_root
            .ancestors()
            .nth(3)
            .expect("the app")
            .to_string_lossy()
            .into_owned(),
        cx_root: world.cx_root.to_string_lossy().into_owned(),
        bin_dir: world.cx_root.join("bin").to_string_lossy().into_owned(),
        crossover_build: BUILD.to_string(),
        ntdll,
        supported_builds: Vec::new(),
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Sets the directory's mtime back two hours, past `ABANDONED_AFTER`: the leftover of a process that died long ago.
fn backdate(dir: &Path) {
    let at = std::time::SystemTime::now() - 2 * ABANDONED_AFTER;
    fs::File::open(dir)
        .expect("open the directory")
        .set_modified(at)
        .expect("set the directory's mtime");
}

/// One `ensure_runner` for `policy` over `world`'s CrossOver.
async fn ensure(
    world: &World,
    policy: Policy,
    tools: &Tools,
    flights: &RunnerFlights,
    token: &CancellationToken,
) -> CloneOutcome {
    let runner = runner_input(
        policy,
        &world.app_folder,
        crossover(world, policy),
        (policy == Policy::Drm).then(|| world.component.clone()),
    )
    .expect("a runner input");
    let clock = || 1_795_953_600_000;
    let name = || "XyZ789".to_string();
    let patch = |_: &[u8], _: &[u8], _: &NtdllPatchRow<'_>| NtdllPatchResult::Patched {
        bytes: PATCHED.as_bytes().to_vec(),
        sha256: sha256_hex(PATCHED.as_bytes()),
    };
    let mut ctx = CloneCtx::new(tools, flights, token, &clock);
    ctx.partial_suffix = &name;
    ctx.apply_patch = &patch;
    ensure_runner(&ctx, policy, &runner).await
}

/// The runners root `policy` builds into.
fn runners_of(world: &World, policy: Policy) -> PathBuf {
    let runner = runner_input(policy, &world.app_folder, crossover(world, policy), None)
        .expect("a runner input");
    PathBuf::from(&runner.runners_root)
}

/// The scratch directory `world` lives in.
fn scratch_of(world: &World) -> &Path {
    world.app_folder.parent().expect("the scratch directory")
}

type Entry = (PathBuf, u32, std::time::SystemTime, Vec<u8>);

/// `path` and everything under it, links never followed: mode, modification time, and the bytes or the link's target.
fn snapshot(path: &Path) -> Vec<Entry> {
    let meta = fs::symlink_metadata(path).expect("stat an entry");
    let content = if meta.file_type().is_symlink() {
        let target = fs::read_link(path).expect("read a link");
        target.into_os_string().into_encoded_bytes()
    } else if meta.is_file() {
        fs::read(path).expect("read a file")
    } else {
        Vec::new()
    };
    let mut out = vec![(
        path.to_path_buf(),
        meta.mode(),
        meta.modified().expect("a modification time"),
        content,
    )];
    if meta.is_dir() {
        for name in names_in(path) {
            out.extend(snapshot(&path.join(name)));
        }
    }
    out
}

/// The installed CrossOver's inner folder is a link, swapped in after detection: nothing behind it changes (WR-05).
async fn a_linked_root_is_never_written_through(policy: Policy, step: &'static str) {
    let world = world();
    let moved = scratch_of(&world).join("Elsewhere/CrossOver");
    fs::create_dir_all(moved.parent().expect("a parent")).expect("make a directory");
    fs::rename(&world.cx_root, &moved).expect("move the tree");
    symlink(&moved, &world.cx_root).expect("link it back");
    let before = snapshot(&moved);

    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let live = CancellationToken::new();
    let outcome = ensure(&world, policy, &tools, &flights, &live).await;

    assert!(
        snapshot(&moved) == before,
        "the tree behind the link changed"
    );
    assert_eq!(
        outcome,
        CloneOutcome::Failed {
            step,
            cause: "clone root is not a real directory".to_string(),
        }
    );
    assert_eq!(tools.programs(), vec!["/bin/cp".to_string()]);
    let link = fs::symlink_metadata(&world.cx_root).expect("the link");
    assert!(link.file_type().is_symlink(), "the link is still there");
    assert!(
        names_in(&runners_of(&world, policy)).is_empty(),
        "the cleanup removed the clone's link, not what it points at"
    );
}

/// A link the first copy left behind, which cannot be removed: the plain copy does not run into it (WR-05).
async fn a_leftover_link_gets_no_second_copy(policy: Policy, step: &'static str) {
    let world = world();
    // A file this process made is owned by its effective user, and root writes through a 0500 directory.
    if fs::metadata(&world.cx_root).expect("stat").uid() == 0 {
        println!("skipped: root can remove from a 0500 directory");
        return;
    }
    let victim = scratch_of(&world).join("victim");
    write(&victim.join("keep"), "mine", 0o644);
    let before = snapshot(&victim);

    let tools = Tools::default();
    *tools.first_copy.lock().unwrap() = Some(FirstCopy::LockedLink(victim.clone()));
    let flights = RunnerFlights::new();
    let live = CancellationToken::new();
    let outcome = ensure(&world, policy, &tools, &flights, &live).await;
    // The scratch directory has to be removable again.
    let runners = runners_of(&world, policy);
    for name in names_in(&runners) {
        fs::set_permissions(runners.join(name), fs::Permissions::from_mode(0o700))
            .expect("unlock the partial");
    }

    assert!(snapshot(&victim) == before, "the victim changed");
    assert_eq!(tools.programs(), vec!["/bin/cp".to_string()]);
    assert_eq!(
        outcome,
        CloneOutcome::Failed {
            step,
            cause: "clone failed (the first copy could not be cleared)".to_string(),
        }
    );
}

#[tokio::test]
async fn a_drm_clone_never_writes_through_a_linked_crossover_root() {
    a_linked_root_is_never_written_through(Policy::Drm, "runner-clone").await;
}

#[tokio::test]
async fn an_overlay_clone_never_writes_through_a_linked_crossover_root() {
    a_linked_root_is_never_written_through(Policy::Overlay, "clone").await;
}

#[tokio::test]
async fn a_drm_clone_never_copies_into_a_link_its_first_copy_left() {
    a_leftover_link_gets_no_second_copy(Policy::Drm, "runner-clone").await;
}

#[tokio::test]
async fn an_overlay_clone_never_copies_into_a_link_its_first_copy_left() {
    a_leftover_link_gets_no_second_copy(Policy::Overlay, "clone").await;
}

/// What a quit during a clone does, and what the next launch does about it, for `policy`.
async fn quit_during_a_clone_then_the_next_launch(policy: Policy, cancel_id: &str) {
    let world = world();
    let runner = runner_input(
        policy,
        &world.app_folder,
        crossover(&world, policy),
        (policy == Policy::Drm).then(|| world.component.clone()),
    )
    .expect("a runner input");
    let runners = PathBuf::from(&runner.runners_root);
    let tools = Tools::default();
    tools.hang_cp.store(true, Ordering::SeqCst);
    let flights = RunnerFlights::new();
    let shutdown = Shutdown::new();
    let token = shutdown.token();
    let clock = || 1_795_953_600_000;
    let first_name = || "AbC123".to_string();
    let patch = |_: &[u8], _: &[u8], row: &NtdllPatchRow<'_>| {
        assert_eq!(row.patched_sha256, sha256_hex(PATCHED.as_bytes()));
        NtdllPatchResult::Patched {
            bytes: PATCHED.as_bytes().to_vec(),
            sha256: sha256_hex(PATCHED.as_bytes()),
        }
    };
    let mut ctx = CloneCtx::new(&tools, &flights, &token, &clock);
    ctx.partial_suffix = &first_name;
    ctx.apply_patch = &patch;

    // The quit begins once the clone's cp is running.
    let quit = async {
        let began = Instant::now();
        while !tools.cp_started.load(Ordering::SeqCst) {
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "the clone never reached its cp"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        token.cancel();
        Instant::now()
    };
    let (outcome, quit_at) = tokio::join!(ensure_runner(&ctx, policy, &runner), quit);
    let answered_after = quit_at.elapsed();

    assert_eq!(outcome, CloneOutcome::Cancelled);
    assert!(
        answered_after < ExitBudget::DEFAULT.child_grace,
        "the call answered {answered_after:?} after the quit, past the exit budget's child grace"
    );
    assert_eq!(
        *tools.cancelled.lock().unwrap(),
        vec![cancel_id.to_string()],
        "the running cp is cancelled through its cancel id, once"
    );
    // Nothing was renamed into place; the half-made partial is left for the next launch.
    assert_eq!(
        names_in(&runners),
        vec![format!(".crossover-{BUILD}.partial-AbC123")]
    );
    assert!(flights.in_flight_keys().is_empty(), "the flight is over");

    // A call that begins after the quit starts nothing.
    let late = ensure_runner(&ctx, policy, &runner).await;
    assert_eq!(late, CloneOutcome::Cancelled);
    assert_eq!(names_in(&runners).len(), 1, "no second partial was made");

    // The next launch: a live token, a cp that finishes. The leftover partial is pruned and the runner is built. The
    // partial models what a dead process left long ago: a prune leaves one that was touched within the hour alone (WR-01).
    backdate(&runners.join(format!(".crossover-{BUILD}.partial-AbC123")));
    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let live = CancellationToken::new();
    let second_name = || "XyZ789".to_string();
    let mut next = CloneCtx::new(&tools, &flights, &live, &clock);
    next.partial_suffix = &second_name;
    next.apply_patch = &patch;
    let CloneOutcome::Ready(ready) = ensure_runner(&next, policy, &runner).await else {
        panic!("the next launch did not build the runner");
    };
    assert_eq!(ready.source, RunnerSource::Clone);
    assert_eq!(
        ready.pruned,
        vec![format!(".crossover-{BUILD}.partial-AbC123")],
        "the leftover partial is pruned"
    );
    assert_eq!(names_in(&runners), vec![format!("crossover-{BUILD}")]);
}

/// A partial a writer touched within the hour survives the prune, current build or another, and one past the hour does not
/// (WR-01: the TypeScript `runnerClone.ts` shares the runners root and these names until 97.3).
async fn young_partials_survive_and_old_ones_go(policy: Policy) {
    let world = world();
    let runner = runner_input(
        policy,
        &world.app_folder,
        crossover(&world, policy),
        (policy == Policy::Drm).then(|| world.component.clone()),
    )
    .expect("a runner input");
    let runners = PathBuf::from(&runner.runners_root);
    let young_here = format!(".crossover-{BUILD}.partial-Young1");
    let young_other = ".crossover-25.1.0.1.partial-Young2".to_string();
    let old_here = format!(".crossover-{BUILD}.partial-Old111");
    let old_other = ".crossover-25.1.0.1.partial-Old222".to_string();
    for name in [&young_here, &young_other, &old_here, &old_other] {
        fs::create_dir_all(runners.join(name).join("inner")).expect("seed a partial");
    }
    backdate(&runners.join(&old_here));
    backdate(&runners.join(&old_other));

    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let live = CancellationToken::new();
    let clock = || 1_795_953_600_000;
    let name = || "XyZ789".to_string();
    let patch = |_: &[u8], _: &[u8], _: &NtdllPatchRow<'_>| NtdllPatchResult::Patched {
        bytes: PATCHED.as_bytes().to_vec(),
        sha256: sha256_hex(PATCHED.as_bytes()),
    };
    let mut ctx = CloneCtx::new(&tools, &flights, &live, &clock);
    ctx.partial_suffix = &name;
    ctx.apply_patch = &patch;
    let CloneOutcome::Ready(ready) = ensure_runner(&ctx, policy, &runner).await else {
        panic!("the runner was not built");
    };
    let mut gone = vec![old_here, old_other];
    gone.sort();
    assert_eq!(ready.pruned, gone, "only the abandoned partials are pruned");
    let mut kept = vec![young_here, young_other, format!("crossover-{BUILD}")];
    kept.sort();
    assert_eq!(names_in(&runners), kept);
}

#[tokio::test]
async fn a_young_partial_survives_the_prune_and_an_old_one_does_not() {
    young_partials_survive_and_old_ones_go(Policy::Drm).await;
    young_partials_survive_and_old_ones_go(Policy::Overlay).await;
}

#[tokio::test]
async fn a_quit_during_a_drm_clone_cancels_its_cp_and_the_next_launch_recovers() {
    quit_during_a_clone_then_the_next_launch(Policy::Drm, "drm-runner-clone:26.3.0.39832").await;
}

#[tokio::test]
async fn a_quit_during_an_overlay_clone_cancels_its_cp_and_the_next_launch_recovers() {
    quit_during_a_clone_then_the_next_launch(Policy::Overlay, "overlay-runner-clone:26.3.0.39832")
        .await;
}

/// How many files a tree that is to be removed holds.
const FILES: usize = 200;

fn many_files(dir: &Path) {
    for i in 0..FILES {
        write(&dir.join(format!("f{i}")), "x", 0o644);
    }
}

/// Begins a quit on its first poll. The scripted tools answer at once, so joined after a call it runs at the call's first
/// yield, which is the removal the call waits for.
async fn quit(token: &CancellationToken) {
    token.cancel();
}

/// WR-02: a quit during the prune ends it at once and starts no further removal.
async fn a_quit_during_the_prune_starts_no_further_removal(policy: Policy) {
    let world = world();
    let runners = runners_of(&world, policy);
    let names = ["25.0.0.1", "25.0.0.2", "25.0.0.3"].map(|build| format!("crossover-{build}"));
    for name in &names {
        many_files(&runners.join(name));
    }
    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();
    let clock = || 1_795_953_600_000;
    let ctx = CloneCtx::new(&tools, &flights, &token, &clock);
    let root = runners.to_string_lossy().into_owned();

    let (pruned, ()) = tokio::join!(prune_stale(&ctx, policy, &root, BUILD), quit(&token));

    assert_eq!(pruned.pruned, Vec::<String>::new());
    assert_eq!(pruned.skipped, names.to_vec());
    for name in &names[1..] {
        assert_eq!(names_in(&runners.join(name)).len(), FILES, "{name}");
    }
}

/// WR-02: a quit during the removal of a refused cached runner ends the call, and a later call over the same flights waits
/// for that removal, so it cannot delete the runner the later call builds.
async fn a_quit_while_a_refused_runner_is_removed(policy: Policy) {
    let world = world();
    let runners = runners_of(&world, policy);
    let runner_dir = runners.join(format!("crossover-{BUILD}"));
    many_files(&runner_dir);
    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();

    let (outcome, ()) = tokio::join!(
        ensure(&world, policy, &tools, &flights, &token),
        quit(&token)
    );
    assert_eq!(outcome, CloneOutcome::Cancelled);
    assert!(!tools.programs().contains(&"/bin/cp".to_string()));
    assert!(names_in(&runners)
        .iter()
        .all(|name| !name.contains(".partial-")));

    let live = CancellationToken::new();
    let CloneOutcome::Ready(built) = ensure(&world, policy, &tools, &flights, &live).await else {
        panic!("the next call did not build the runner");
    };
    assert_eq!(built.source, RunnerSource::Clone);
    let CloneOutcome::Ready(cached) = ensure(&world, policy, &tools, &flights, &live).await else {
        panic!("the runner was deleted after it was built");
    };
    assert_eq!(cached.source, RunnerSource::Cache);
}

/// WR-02: a quit while the partial of a build that failed its checks is removed answers `Cancelled`, not `Failed`.
async fn a_quit_while_a_failed_build_is_removed(policy: Policy) {
    let world = world();
    fs::remove_file(world.cx_root.join("bin")).expect("remove the bin link");
    symlink("elsewhere", world.cx_root.join("bin")).expect("point the bin link elsewhere");
    let tools = Tools::default();
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();

    let (outcome, ()) = tokio::join!(
        ensure(&world, policy, &tools, &flights, &token),
        quit(&token)
    );
    assert_eq!(outcome, CloneOutcome::Cancelled);
}

/// WR-02: a quit while the half copy of the first `cp` is removed starts no second copy.
async fn a_quit_between_the_two_copies(policy: Policy) {
    let world = world();
    let tools = Tools::default();
    *tools.first_copy.lock().unwrap() = Some(FirstCopy::Half);
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();

    let (outcome, ()) = tokio::join!(
        ensure(&world, policy, &tools, &flights, &token),
        quit(&token)
    );
    assert_eq!(outcome, CloneOutcome::Cancelled);
    assert_eq!(tools.programs(), vec!["/bin/cp".to_string()]);
}

#[tokio::test]
async fn a_quit_during_a_drm_prune_starts_no_further_removal() {
    a_quit_during_the_prune_starts_no_further_removal(Policy::Drm).await;
}

#[tokio::test]
async fn a_quit_during_an_overlay_prune_starts_no_further_removal() {
    a_quit_during_the_prune_starts_no_further_removal(Policy::Overlay).await;
}

#[tokio::test]
async fn a_quit_while_a_refused_drm_runner_is_removed_is_cancelled_and_recovers() {
    a_quit_while_a_refused_runner_is_removed(Policy::Drm).await;
}

#[tokio::test]
async fn a_quit_while_a_refused_overlay_runner_is_removed_is_cancelled_and_recovers() {
    a_quit_while_a_refused_runner_is_removed(Policy::Overlay).await;
}

#[tokio::test]
async fn a_quit_while_a_failed_drm_build_is_removed_is_cancelled() {
    a_quit_while_a_failed_build_is_removed(Policy::Drm).await;
}

#[tokio::test]
async fn a_quit_while_a_failed_overlay_build_is_removed_is_cancelled() {
    a_quit_while_a_failed_build_is_removed(Policy::Overlay).await;
}

#[tokio::test]
async fn a_quit_between_the_two_drm_copies_starts_no_second_copy() {
    a_quit_between_the_two_copies(Policy::Drm).await;
}

#[tokio::test]
async fn a_quit_between_the_two_overlay_copies_starts_no_second_copy() {
    a_quit_between_the_two_copies(Policy::Overlay).await;
}

#[test]
fn the_clone_never_outlives_the_exit_budgets_child_grace() {
    // The call's own bound for a cp that will not end is under the grace the exit gives children, so the exit path
    // never waits on it.
    assert!(
        gamelib_steambridge::clone::build::CANCEL_GRACE < ExitBudget::DEFAULT.child_grace,
        "the cancel grace must fit inside the exit budget's child grace"
    );
}
