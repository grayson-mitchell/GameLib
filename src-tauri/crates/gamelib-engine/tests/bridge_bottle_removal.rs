//! The Steam bridge's per-game bottle removal (`gamelib_engine::bottles::remove_bridge`, 95.1-11, D-02,
//! OD-1, SC3) on real trees with the production removal guard: the target bottle is removed through the
//! shared core and every sibling `GameLibSteamBridge-<other>` bottle, the retired shared
//! `GameLibSteamBridge` bottle and a link's referent stay byte-identical (a tree hash taken before and
//! after). The guard is scripted only where a case needs it to change its mind (WR-09). POSIX only: the
//! bottles live under a macOS-shaped profile and the link cases need `std::os::unix`.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_engine::bottles::remove_bridge::{
    remove_bridge_bottle, remove_bridge_bottle_with, RemoveBridgeOutcome, RemoveBridgeRequest,
};
use gamelib_engine::bottles::remove_core::{CheckReply, RemovalGuard, RemoveAnswer, SafetyGuard};
use gamelib_engine::ctx::{EngineCtx, Platform};
use gamelib_engine::testing::{RecordedSpawn, RecordingLog, ScriptedSpecRunner};
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Item, Known, Reason, Request};
use serde_json::json;

use common::{sha256_hex, Profile};

/// The bottle the app removes (appId 4242).
const TARGET: &str = "GameLibSteamBridge-4242";
/// Another game's bottle.
const SIBLING: &str = "GameLibSteamBridge-5151";
/// The retired shared bridge bottle: a bridge removal can never name it.
const SHARED: &str = "GameLibSteamBridge";
const CX_BIN: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin";
const CX_ROOT: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver";

/// Every entry under `root` as `path|kind|mode|sha256-or-link-target`, sorted: two trees are equal
/// exactly when every path, kind, mode, file content and link target is.
fn tree(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let mode = meta.permissions().mode() & 0o7777;
            if meta.file_type().is_symlink() {
                let target = std::fs::read_link(&path).unwrap();
                out.push(format!("{rel}|link|{mode:o}|{}", target.to_string_lossy()));
            } else if meta.is_dir() {
                out.push(format!("{rel}|dir|{mode:o}|"));
                walk(base, &path, out);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.push(format!("{rel}|file|{mode:o}|{}", sha256_hex(&bytes)));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn seed(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn crossover_marker() -> String {
    format!(
        r#"{{"kind":"crossover","id":"crossover","wineserverBin":"{CX_BIN}/wineserver","version":1}}"#
    )
}

/// A bottle with files of its own and a CrossOver engine marker.
fn make_bottle(profile: &Profile, name: &str) {
    let dir = profile.bottles_root().join(name);
    seed(
        &dir.join("cxbottle.conf"),
        &format!("[Bottle]\nname={name}\n"),
    );
    seed(&dir.join("system.reg"), &format!("reg of {name}"));
    seed(
        &dir.join("drive_c/Program Files (x86)/Steam/save.dat"),
        name,
    );
    seed(&dir.join(".gamelib-engine.json"), &crossover_marker());
}

fn ok() -> SpecOutput {
    SpecOutput {
        code: Some(0),
        ..SpecOutput::default()
    }
}

/// A runner whose `cxbottle` really deletes the bottle directory, as CrossOver does.
struct DeletingCxbottle {
    inner: Arc<ScriptedSpecRunner>,
    dir: std::path::PathBuf,
}

impl SpecRunner for DeletingCxbottle {
    fn run(&self, spec: ProcSpec, on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        if spec.program.ends_with("/cxbottle") {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
        self.inner.run(spec, on_line)
    }
}

/// The scripted runner a CrossOver removal expects: the wineserver kill and `cxbottle --delete`.
fn crossover_runner(name: &str) -> Arc<ScriptedSpecRunner> {
    Arc::new(
        ScriptedSpecRunner::new(Vec::new())
            .on(&format!("{CX_BIN}/wineserver"), &["-k"], ok())
            .on(
                &format!("{CX_BIN}/cxbottle"),
                &["--bottle", name, "--delete", "--force"],
                ok(),
            ),
    )
}

/// The one probe the survivor reap makes when `ps` is not scripted: the listing fails, so nothing is
/// known and nothing is signalled. Every removal of a bottle that is not a link makes it.
const REAP_PROBE: &str = "/bin/ps -ww -axo pid=,command=";

fn programs(spawns: &[RecordedSpawn]) -> Vec<String> {
    spawns
        .iter()
        .map(|s| format!("{} {}", s.program, s.argv.join(" ")))
        .collect()
}

/// The spawns the removal itself made: the reap's `ps` and `lsof` probes left out.
fn removal_spawns(spawns: &[RecordedSpawn]) -> Vec<String> {
    programs(spawns)
        .into_iter()
        .filter(|p| !p.starts_with("/bin/ps ") && !p.starts_with("/usr/sbin/lsof "))
        .collect()
}

struct World {
    profile: Profile,
    log: Arc<RecordingLog>,
}

impl World {
    /// The target bottle, a sibling bridge bottle and the retired shared bottle, all CrossOver bottles,
    /// plus a file at the Bottles root.
    fn new() -> World {
        let profile = Profile::new();
        for name in [TARGET, SIBLING, SHARED] {
            make_bottle(&profile, name);
        }
        seed(&profile.bottles_root().join("not-a-bottle.txt"), "stray");
        World {
            profile,
            log: Arc::new(RecordingLog::new()),
        }
    }

    fn bottle(&self, name: &str) -> std::path::PathBuf {
        self.profile.bottles_root().join(name)
    }

    /// A context over `runner`, with CrossOver found at [`CX_BIN`] when `crossover` is set.
    fn ctx_over(&self, runner: Arc<dyn SpecRunner>, crossover: bool) -> EngineCtx {
        let ctx = self.profile.ctx_with(self.log.clone(), Some(runner));
        if !crossover {
            return ctx;
        }
        ctx.with_crossover_bin_dir(Arc::new(|| Box::pin(async { Some(CX_BIN.to_string()) })))
    }

    /// The trees of everything under the Bottles root except the target.
    fn others(&self) -> Vec<(String, Vec<String>)> {
        let mut names: Vec<String> = std::fs::read_dir(self.profile.bottles_root())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != TARGET)
            .collect();
        names.sort();
        let root = self.profile.bottles_root();
        names
            .into_iter()
            .map(|n| {
                let at = root.join(&n);
                let t = if std::fs::symlink_metadata(&at).unwrap().is_dir() {
                    tree(&at)
                } else {
                    vec![format!("file {}", sha256_hex(&std::fs::read(&at).unwrap()))]
                };
                (n, t)
            })
            .collect()
    }
}

/// A request for `app_id` with an empty (readable) known-installs list.
fn request(app_id: &str) -> RemoveBridgeRequest {
    RemoveBridgeRequest {
        app_id: app_id.to_string(),
        known_installs: Some(Vec::<Known>::new()),
        self_key: Some(format!("steam:{app_id}")),
        protected_roots: Vec::new(),
        protected_names: Vec::new(),
    }
}

#[tokio::test]
async fn a_bridge_bottle_is_removed_through_the_core_and_every_other_bottle_is_byte_identical() {
    let world = World::new();
    let inner = crossover_runner(TARGET);
    let runner = Arc::new(DeletingCxbottle {
        inner: inner.clone(),
        dir: world.bottle(TARGET),
    });
    let ctx = world.ctx_over(runner, true);
    let others = world.others();

    let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

    assert_eq!(
        outcome.to_value(),
        serde_json::json!({"outcome": "removed"})
    );
    assert!(std::fs::symlink_metadata(world.bottle(TARGET)).is_err());
    assert_eq!(world.others(), others);
    // The stop, then (after the reap's probe) cxbottle: no spawn names the sibling or the shared bottle.
    let spawns = inner.spawns();
    assert_eq!(
        removal_spawns(&spawns),
        [
            format!("{CX_BIN}/wineserver -k"),
            format!("{CX_BIN}/cxbottle --bottle {TARGET} --delete --force"),
        ]
    );
    assert!(
        programs(&spawns)
            .iter()
            .all(|p| !p.contains(SIBLING) && !p.contains(&format!("{SHARED} "))),
        "{:?}",
        programs(&spawns)
    );
    let wineserver = &spawns[0];
    assert_eq!(
        wineserver.env_set.get("WINEPREFIX"),
        Some(&world.bottle(TARGET).to_string_lossy().into_owned())
    );
    assert_eq!(
        wineserver.env_set.get("CX_ROOT").map(String::as_str),
        Some(CX_ROOT)
    );
    // The reap ran between the stop and cxbottle.
    assert_eq!(programs(&spawns)[1], REAP_PROBE);
}

#[tokio::test]
async fn the_guard_alone_removes_a_bottle_when_no_crossover_is_found() {
    let world = World::new();
    let runner = Arc::new(ScriptedSpecRunner::new(Vec::new()));
    let ctx = world.ctx_over(runner.clone(), false);
    let others = world.others();

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), Arc::new(SafetyGuard)).await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert_eq!(removal_spawns(&runner.spawns()), Vec::<String>::new());
    assert!(!world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}

// ---------------------------------------------------------------------------------------------
// The arms: WR-09, the reap, links, refusals, absent, the name rule, look-alike names
// ---------------------------------------------------------------------------------------------

/// A guard whose check answers are scripted in order (`Yes` once they run out), counting what the core
/// asks of it. Its delete is the production guard's, so what it removes is really removed.
struct ScriptedGuard {
    checks: std::sync::Mutex<std::collections::VecDeque<(Tri, Reason)>>,
    asked: std::sync::atomic::AtomicUsize,
    removed: std::sync::atomic::AtomicUsize,
}

impl ScriptedGuard {
    fn new(answers: &[(Tri, Reason)]) -> ScriptedGuard {
        ScriptedGuard {
            checks: std::sync::Mutex::new(answers.iter().copied().collect()),
            asked: std::sync::atomic::AtomicUsize::new(0),
            removed: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn checks_asked(&self) -> usize {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn removes_asked(&self) -> usize {
        self.removed.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl RemovalGuard for ScriptedGuard {
    fn check(&self, req: &Request) -> CheckReply {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (verdict, reason) = self
            .checks
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or((Tri::Yes, Reason::Ok));
        // The production answer carries `absent` and `is_link`; only the verdict is scripted.
        let mut reply = SafetyGuard.check(req);
        reply.items = vec![Item {
            verdict,
            reason,
            ..reply.items[0].clone()
        }];
        reply.overall = verdict;
        reply
    }

    fn remove(&self, req: &Request) -> RemoveAnswer {
        self.removed
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        SafetyGuard.remove(req)
    }
}

#[tokio::test]
async fn a_guard_that_objects_after_cxbottle_answers_failed_and_deletes_nothing_more() {
    let world = World::new();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let others = world.others();
    // Yes before anything is spawned, then no once cxbottle has run (WR-09).
    let guard = Arc::new(ScriptedGuard::new(&[
        (Tri::Yes, Reason::Ok),
        (Tri::No, Reason::InsideKnownInstall),
    ]));

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), guard.clone()).await;

    assert_eq!(
        outcome,
        RemoveBridgeOutcome::Failed {
            reason: "guard-objects-after-cxbottle"
        }
    );
    assert_eq!(outcome.to_value()["outcome"], "failed");
    assert_eq!(guard.checks_asked(), 2);
    assert_eq!(guard.removes_asked(), 0, "no delete follows the objection");
    // cxbottle did run: the second look is what stopped the delete, not a missing spawn.
    assert_eq!(
        removal_spawns(&runner.spawns()).last().map(String::as_str),
        Some(format!("{CX_BIN}/cxbottle --bottle {TARGET} --delete --force").as_str())
    );
    // The scripted cxbottle deleted nothing and neither did anything else.
    assert!(world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}

/// A guard whose delete claims success and deletes nothing.
struct LyingGuard;

impl RemovalGuard for LyingGuard {
    fn check(&self, req: &Request) -> CheckReply {
        SafetyGuard.check(req)
    }

    fn remove(&self, req: &Request) -> RemoveAnswer {
        RemoveAnswer {
            overall: Tri::Yes,
            items: SafetyGuard.check(req).items,
            outcome: gamelib_safety::wire::Outcome::Removed,
        }
    }
}

#[tokio::test]
async fn a_delete_that_says_removed_and_leaves_the_bottle_is_failed_still_present() {
    let world = World::new();
    let ctx = world.ctx_over(Arc::new(ScriptedSpecRunner::new(Vec::new())), false);
    let others = world.others();

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), Arc::new(LyingGuard)).await;

    assert_eq!(
        outcome,
        RemoveBridgeOutcome::Failed {
            reason: "still-present"
        }
    );
    assert!(world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}

/// A guard that records, at the moment of the delete, which registrants are held and which thread runs
/// it. The drain cancels this context's token, which nothing after the delete reads.
struct ProbeGuard {
    shutdown: gamelib_core::shutdown::Shutdown,
    at_delete: std::sync::Mutex<Option<(Vec<&'static str>, std::thread::ThreadId)>>,
}

impl RemovalGuard for ProbeGuard {
    fn check(&self, req: &Request) -> CheckReply {
        SafetyGuard.check(req)
    }

    fn remove(&self, req: &Request) -> RemoveAnswer {
        let held = self.shutdown.drain(std::time::Duration::ZERO);
        *self.at_delete.lock().unwrap() = Some((held, std::thread::current().id()));
        SafetyGuard.remove(req)
    }
}

/// 95.1 WR-02: exit waits only for work that holds a registrant, and a `remove_tree` over a whole bottle
/// is the longest step of a removal and blocks its thread.
#[tokio::test]
async fn the_guarded_delete_holds_the_removal_registrant_and_runs_off_the_async_thread() {
    let test_thread = std::thread::current().id();
    let world = World::new();
    let ctx = world.ctx_over(crossover_runner(TARGET), true);
    let guard = Arc::new(ProbeGuard {
        shutdown: ctx.shutdown.clone(),
        at_delete: std::sync::Mutex::new(None),
    });

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), guard.clone()).await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert!(!world.bottle(TARGET).exists());
    let (held, thread) = guard
        .at_delete
        .lock()
        .unwrap()
        .take()
        .expect("the delete ran");
    let registered = held.contains(&"engine-bottle-remove");
    let off_thread = thread != test_thread;
    assert!(
        registered && off_thread,
        "registrant held at the delete: {registered} ({held:?}); delete off the async thread: {off_thread}"
    );
}

#[tokio::test]
async fn a_refusing_scripted_guard_is_reached_only_through_the_seam_and_nothing_is_spawned() {
    let world = World::new();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let target = tree(&world.bottle(TARGET));
    let others = world.others();
    let guard = Arc::new(ScriptedGuard::new(&[(Tri::No, Reason::InsideKnownInstall)]));

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), guard.clone()).await;

    assert_eq!(
        outcome,
        RemoveBridgeOutcome::Refused {
            reason: "inside-known-install",
            other_key: None
        }
    );
    assert_eq!(guard.checks_asked(), 1);
    assert_eq!(guard.removes_asked(), 0);
    assert!(runner.spawns().is_empty());
    assert_eq!(tree(&world.bottle(TARGET)), target);
    assert_eq!(world.others(), others);
}

/// A shell that leaves on SIGTERM, standing in for a Wine process that outlived its wineserver.
fn spawn_idle() -> std::process::Child {
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg("while :; do sleep 1; done")
        .spawn()
        .unwrap()
}

fn gone(child: &mut std::process::Child) -> bool {
    for _ in 0..60 {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

#[tokio::test]
async fn the_bottles_survivors_are_reaped_after_the_wineserver_stop_and_another_bottles_are_not() {
    let world = World::new();
    let mut orphan = spawn_idle();
    let mut bystander = spawn_idle();
    let (orphan_pid, bystander_pid) = (orphan.id(), bystander.id());
    let own = world.bottle(TARGET).to_string_lossy().into_owned();
    let other = world.bottle(SIBLING).to_string_lossy().into_owned();
    let ps_commands = format!(
        "{orphan_pid:>6} C:\\windows\\system32\\winedevice.exe\n{bystander_pid:>6} C:\\windows\\system32\\winedevice.exe\n"
    );
    let ps_names = format!("{orphan_pid:>6} winedevice.exe\n{bystander_pid:>6} winedevice.exe\n");
    let lsof = format!(
        "p{orphan_pid}\nfcwd\nn{own}/drive_c/windows\np{bystander_pid}\nfcwd\nn{other}/drive_c/windows\n"
    );
    let probe = |stdout: &str| SpecOutput {
        code: Some(0),
        stdout: stdout.to_string(),
        ..SpecOutput::default()
    };
    let runner = Arc::new(
        ScriptedSpecRunner::new(Vec::new())
            .on(&format!("{CX_BIN}/wineserver"), &["-k"], ok())
            .on(
                "/bin/ps",
                &["-ww", "-axo", "pid=,command="],
                probe(&ps_commands),
            )
            .on("/bin/ps", &["-ww", "-axo", "pid=,ucomm="], probe(&ps_names))
            .on_program("/usr/sbin/lsof", probe(&lsof))
            .on(
                &format!("{CX_BIN}/cxbottle"),
                &["--bottle", TARGET, "--delete", "--force"],
                ok(),
            ),
    );
    let ctx = world.ctx_over(runner.clone(), true);
    let others = world.others();

    // The production guard and the production terminator: the orphan is really ended.
    let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

    let orphan_gone = gone(&mut orphan);
    let bystander_alive = bystander.try_wait().unwrap().is_none();
    let _ = orphan.kill();
    let _ = bystander.kill();
    let _ = bystander.wait();
    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert!(orphan_gone, "the survivor of the bottle was ended");
    assert!(bystander_alive, "another bottle's process was not touched");
    // The order: the stop, then the reap's two listings and the lsof, then cxbottle.
    let seen = programs(&runner.spawns());
    assert_eq!(seen.first(), Some(&format!("{CX_BIN}/wineserver -k")));
    assert!(seen[1].starts_with("/bin/ps "), "{seen:?}");
    assert!(seen[3].starts_with("/usr/sbin/lsof "), "{seen:?}");
    assert_eq!(
        seen.last(),
        Some(&format!(
            "{CX_BIN}/cxbottle --bottle {TARGET} --delete --force"
        ))
    );
    assert!(!world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn a_bottle_that_is_a_link_is_only_unlinked_and_its_referent_keeps_every_byte() {
    let world = World::new();
    // The referent is a CrossOver bottle outside the Bottles root: a stray stop or cxbottle would hit it.
    let referent = world.profile.root().join("precious-referent");
    make_bottle(&world.profile, "referent-source");
    std::fs::rename(world.bottle("referent-source"), &referent).unwrap();
    std::fs::remove_dir_all(world.bottle(TARGET)).unwrap();
    std::os::unix::fs::symlink(&referent, world.bottle(TARGET)).unwrap();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let referent_before = tree(&referent);
    let others = world.others();

    let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert!(
        runner.spawns().is_empty(),
        "no stop, no reap, no cxbottle for a link: {:?}",
        programs(&runner.spawns())
    );
    assert!(std::fs::symlink_metadata(world.bottle(TARGET)).is_err());
    assert_eq!(tree(&referent), referent_before);
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn a_link_inside_the_bottle_aimed_at_a_sibling_is_unlinked_not_followed() {
    let world = World::new();
    std::os::unix::fs::symlink(
        world.bottle(SIBLING),
        world.bottle(TARGET).join("drive_c/escape"),
    )
    .unwrap();
    let ctx = world.ctx_over(Arc::new(ScriptedSpecRunner::new(Vec::new())), false);
    let others = world.others();

    let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert!(!world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn absent_known_installs_make_the_guard_refuse_and_nothing_changes() {
    let world = World::new();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let target = tree(&world.bottle(TARGET));
    let others = world.others();
    let mut req = request("4242");
    req.known_installs = None;

    let outcome = remove_bridge_bottle(&ctx, &req).await;

    assert_eq!(
        outcome.to_value(),
        json!({"outcome": "refused", "reason": "known-installs-unreadable"})
    );
    assert!(runner.spawns().is_empty());
    assert_eq!(tree(&world.bottle(TARGET)), target);
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn another_stores_game_inside_the_bottle_refuses_with_its_key_before_any_spawn() {
    let world = World::new();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let target = tree(&world.bottle(TARGET));
    let others = world.others();
    let mut req = request("4242");
    req.known_installs = Some(vec![Known {
        key: "gog:gog-1".to_string(),
        path: world
            .bottle(TARGET)
            .join("drive_c/Games/Other")
            .to_string_lossy()
            .into_owned(),
    }]);

    let outcome = remove_bridge_bottle(&ctx, &req).await;

    assert_eq!(
        outcome.to_value(),
        json!({"outcome": "refused", "reason": "nested-known-install", "otherKey": "gog:gog-1"})
    );
    assert!(runner.spawns().is_empty());
    assert_eq!(tree(&world.bottle(TARGET)), target);
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn an_absent_bottle_answers_absent_without_a_spawn_or_a_guard_call() {
    let world = World::new();
    std::fs::remove_dir_all(world.bottle(TARGET)).unwrap();
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let others = world.others();
    let guard = Arc::new(ScriptedGuard::new(&[]));

    let outcome = remove_bridge_bottle_with(&ctx, &request("4242"), guard.clone()).await;

    assert_eq!(outcome.to_value(), json!({"outcome": "absent"}));
    assert_eq!(guard.checks_asked(), 0);
    assert!(runner.spawns().is_empty());
    assert_eq!(world.others(), others);
}

#[tokio::test]
async fn names_that_are_not_a_bridge_bottle_are_invalid_and_touch_nothing() {
    let cases: [(&str, Vec<&str>, &str); 9] = [
        ("12a", vec![], "bad-app-id"),
        ("", vec![], "bad-app-id"),
        (" ", vec![], "bad-app-id"),
        ("../1", vec![], "bad-app-id"),
        ("4242/..", vec![], "bad-app-id"),
        ("4242\n", vec![], "bad-app-id"),
        // Full-width digits are not ASCII digits (the TS `\d` is ASCII).
        ("\u{ff14}\u{ff12}\u{ff14}\u{ff12}", vec![], "bad-app-id"),
        // The caller's protected names, trimmed as the TS trims them.
        ("4242", vec!["GameLibSteamBridge-4242"], "protected-name"),
        (
            "4242",
            vec!["  GameLibSteamBridge-4242  "],
            "protected-name",
        ),
    ];
    for (app_id, protected, reason) in cases {
        let world = World::new();
        let runner = crossover_runner(TARGET);
        let ctx = world.ctx_over(runner.clone(), true);
        let target = tree(&world.bottle(TARGET));
        let others = world.others();
        let mut req = request(app_id);
        req.protected_names = protected.iter().map(|s| s.to_string()).collect();

        let outcome = remove_bridge_bottle(&ctx, &req).await;

        assert_eq!(
            outcome.to_value(),
            json!({"outcome": "invalid", "reason": reason}),
            "appId {app_id:?}"
        );
        assert!(runner.spawns().is_empty(), "appId {app_id:?}");
        assert_eq!(tree(&world.bottle(TARGET)), target, "appId {app_id:?}");
        assert_eq!(world.others(), others, "appId {app_id:?}");
    }
}

#[tokio::test]
async fn a_host_that_is_not_macos_answers_invalid_unsupported_platform() {
    for platform in [Platform::Linux, Platform::Windows] {
        let world = World::new();
        let runner = crossover_runner(TARGET);
        let mut ctx = world.ctx_over(runner.clone(), true);
        ctx.platform = platform;
        let before = (tree(&world.bottle(TARGET)), world.others());

        let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

        assert_eq!(
            outcome.to_value(),
            json!({"outcome": "invalid", "reason": "unsupported-platform"})
        );
        assert!(runner.spawns().is_empty());
        assert_eq!((tree(&world.bottle(TARGET)), world.others()), before);
    }
}

#[tokio::test]
async fn the_retired_shared_bottle_and_lookalike_names_are_never_reached() {
    let world = World::new();
    // Normalisation and look-alike spellings of the target's name: a combining mark after the digits (the
    // NFD-shaped spelling), full-width digits (the NFKC-equivalent spelling), a longer and a shorter
    // appId, a suffix, and another store's per-game name.
    let lookalikes = [
        "GameLibSteamBridge-4242\u{301}",
        "GameLibSteamBridge-\u{ff14}\u{ff12}\u{ff14}\u{ff12}",
        "GameLibSteamBridge-424",
        "GameLibSteamBridge-42420",
        "GameLibSteamBridge-4242-x",
        "GameLibSteamBridge-4242.bak",
        "GameLib-gog-4242",
    ];
    for name in lookalikes {
        make_bottle(&world.profile, name);
    }
    let inner = crossover_runner(TARGET);
    let ctx = world.ctx_over(
        Arc::new(DeletingCxbottle {
            inner: inner.clone(),
            dir: world.bottle(TARGET),
        }),
        true,
    );
    let others = world.others();

    let outcome = remove_bridge_bottle(&ctx, &request("4242")).await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert!(!world.bottle(TARGET).exists());
    // The shared bottle's every byte, and each look-alike's, as before.
    assert_eq!(world.others(), others);
    assert!(world.bottle(SHARED).exists());
    assert!(
        inner
            .spawns()
            .iter()
            .all(|s| !s.argv.iter().any(|a| a == SHARED)),
        "no spawn names the shared bottle: {:?}",
        programs(&inner.spawns())
    );
}

/// 96.3-06 (Pitfall 7): the shared Steam bottle `GameLibSteam` hosts the Windows Steam client, so a per-game removal can
/// never name it. A per-game bottle is `GameLibSteamBridge-<digits>`, so the shared name, padded or not, is no appId at
/// all: it is refused as `bad-app-id` before anything is spawned or touched, and the bottle keeps every byte.
#[tokio::test]
async fn the_shared_steam_bottle_name_padded_or_not_names_no_bridge_bottle_and_touches_nothing() {
    use gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME;

    assert_eq!(STEAM_BOTTLE_DEFAULT_NAME, "GameLibSteam");
    let world = World::new();
    make_bottle(&world.profile, STEAM_BOTTLE_DEFAULT_NAME);
    let shared = world.bottle(STEAM_BOTTLE_DEFAULT_NAME);
    let runner = crossover_runner(TARGET);
    let ctx = world.ctx_over(runner.clone(), true);
    let before = tree(&shared);
    let others = world.others();

    for padded in [
        STEAM_BOTTLE_DEFAULT_NAME,
        " GameLibSteam ",
        "GameLibSteam ",
        " GameLibSteam",
        "GameLibSteam\n",
    ] {
        // As the appId, alone and with itself in the caller's protected names: neither reaches the shared bottle.
        let alone = request(padded);
        let mut protected = request(padded);
        protected.protected_names = vec![padded.to_string()];
        for req in [alone, protected] {
            assert_eq!(
                remove_bridge_bottle(&ctx, &req).await.to_value(),
                json!({"outcome": "invalid", "reason": "bad-app-id"}),
                "appId {padded:?}"
            );
        }
        assert!(runner.spawns().is_empty(), "{padded:?}");
        assert_eq!(tree(&shared), before, "{padded:?}");
    }
    assert_eq!(world.others(), others);
}
