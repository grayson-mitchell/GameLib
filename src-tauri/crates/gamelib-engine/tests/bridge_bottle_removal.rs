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
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::testing::{RecordedSpawn, RecordingLog, ScriptedSpecRunner};
use gamelib_safety::wire::Known;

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

    let outcome = remove_bridge_bottle_with(
        &ctx,
        &request("4242"),
        &gamelib_engine::bottles::remove_core::SafetyGuard,
    )
    .await;

    assert_eq!(outcome, RemoveBridgeOutcome::Removed);
    assert_eq!(removal_spawns(&runner.spawns()), Vec::<String>::new());
    assert!(!world.bottle(TARGET).exists());
    assert_eq!(world.others(), others);
}
