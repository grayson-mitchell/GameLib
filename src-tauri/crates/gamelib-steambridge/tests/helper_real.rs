//! The Rust helper spawn against the real compiled `steam-bridge-helper` (96-16: D-02, D-51-01, D-51-03, SC1).
//!
//! Every other test of the helper runs over a stand-in. This one runs the binary `pnpm build-steam-bridge` builds
//! (`bridge_helper.c`), through the production [`ProcHelperSpawner`] and [`ensure_spawned`], and replaces the
//! real-binary half of the TypeScript `helperIntegration.test.ts` (the D-51-01 tracer and the identity-only LISTEN
//! case). It proves: two appIds spawn side by side with two distinct OS-assigned ports read from their own LISTEN
//! lines, each state dir's `steam_appid.txt` holds the real appId (the identity-only fallback's holds 480 under
//! `<appId>/identity`), HEALTH and HELLO with the per-spawn secret are answered (and a wrong secret refused), every
//! relayed line carries `bridge helper [<appId>]: ` for its own appId, and a stop ends each child.
//!
//! Isolation, the isolated arm of the two-profile rule (`Skill("gamelib-conventions")`): the real helper loads
//! Steam's dylib from HOME and, given a live Steam client, registers a playing claim. So it runs under a disposable
//! fake HOME, the eight home variables of `jest.setupContainment.ts` pointing inside a 0700 temp dir, appended to
//! every spawn by a wrapping [`HelperSpawner`]; the test never reads the real HOME. This test exercises process and
//! wire behaviour, which does not depend on a populated profile, so no real-profile arm is needed. The helper runs
//! from a copy inside the fake HOME, so its command line is unique to this run and its pid can be found without
//! matching a helper GameLib itself may be running.
//!
//! It runs on macOS only (the helper is a Mach-O build, `ctx.platform` is `darwin`), and skips with a printed
//! reason when no built helper exists (research Pitfall 7).
#![cfg(target_os = "macos")]

mod helper_ports;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::helper::lines::InitOutcome;
use gamelib_steambridge::helper::ports::{
    HelperCtx, HelperProbe, HelperSpawner, OnExit, OnLine, ProbeResult, SpawnRequest,
};
use gamelib_steambridge::helper::probe::TcpHelperProbe;
use gamelib_steambridge::helper::registry::{Entry, Registry};
use gamelib_steambridge::helper::spawn::ensure_spawned;
use gamelib_steambridge::prod::{ProcHelperSpawner, SystemHelperClock};
use helper_ports::{capture_logs, captured_containing, helper_ctx, ScriptedSpawner};
use tokio_util::sync::CancellationToken;

const FIRST_APP: &str = "206060";
const SECOND_APP: &str = "1284190";
const WAIT: Duration = Duration::from_secs(20);
const GONE_WITHIN: Duration = Duration::from_secs(2);

/// The built helper: `GAMELIB_TEST_BRIDGE_HELPER`, else the one `pnpm build-steam-bridge` puts in `public/bin`.
fn built_helper_path() -> PathBuf {
    if let Some(path) = std::env::var_os("GAMELIB_TEST_BRIDGE_HELPER") {
        return PathBuf::from(path);
    }
    let arch = if std::env::consts::ARCH == "aarch64" {
        "arm64"
    } else {
        "x64"
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../public/bin")
        .join(arch)
        .join("darwin/steam-bridge-helper")
}

/// The eight home variables of `jest.setupContainment.ts`, all inside `root`.
fn fake_home_env(root: &Path) -> Vec<(String, String)> {
    let at = |sub: &str| root.join(sub).to_string_lossy().into_owned();
    vec![
        ("HOME".into(), root.to_string_lossy().into_owned()),
        ("USERPROFILE".into(), root.to_string_lossy().into_owned()),
        ("APPDATA".into(), at("AppData/Roaming")),
        ("LOCALAPPDATA".into(), at("AppData/Local")),
        ("XDG_CONFIG_HOME".into(), at(".config")),
        ("XDG_STATE_HOME".into(), at(".local/state")),
        ("XDG_DATA_HOME".into(), at(".local/share")),
        ("XDG_CACHE_HOME".into(), at(".cache")),
    ]
}

/// Appends the fake-HOME variables to every request, then spawns through the production port.
struct FakeHomeSpawner {
    inner: ProcHelperSpawner,
    env: Vec<(String, String)>,
}

impl HelperSpawner for FakeHomeSpawner {
    fn spawn(
        &self,
        mut req: SpawnRequest,
        on_line: OnLine,
        on_exit: OnExit,
        stop: CancellationToken,
    ) -> Result<(), &'static str> {
        req.env.extend(self.env.iter().cloned());
        self.inner.spawn(req, on_line, on_exit, stop)
    }
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `ps -axo pid=,command=`: the pid of the process whose command line is exactly `<program> <args>`.
fn find_pid(program: &Path, args: &str) -> Option<u32> {
    let wanted = format!("{} {args}", program.display());
    let out = Command::new("ps")
        .args(["-axo", "pid=,command="])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| {
            let (pid, command) = line.trim_start().split_once(' ')?;
            (command.trim() == wanted).then(|| pid.parse().ok())?
        })
}

fn alive(pid: u32) -> bool {
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "pid="])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn assert_gone_within(pid: u32, what: &str) {
    let started = Instant::now();
    while alive(pid) {
        assert!(
            started.elapsed() < GONE_WITHIN,
            "{what} (pid {pid}) is still running"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Ends every helper the test started, even when an assert panics first.
struct StopAll(Arc<Registry>);

impl Drop for StopAll {
    fn drop(&mut self) {
        // Both, not `||`: the second stop must run when the first stopped something.
        if self.0.stop(FIRST_APP) | self.0.stop(SECOND_APP) {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

/// Waits until the helper has announced its port and its READY line, and answers the port. `init=ok` would mean
/// the helper reached a real Steam client, which the fake HOME is there to prevent.
fn wait_ready(entry: &Entry, what: &str) -> u16 {
    wait_for(&format!("{what}'s LISTEN and READY lines"), || {
        let state = entry.snapshot();
        state.port.is_some() && state.init_outcome.is_some()
    });
    let state = entry.snapshot();
    assert_ne!(
        state.init_outcome,
        Some(InitOutcome::Ok),
        "{what} reached a real Steam session: the fake HOME did not isolate it"
    );
    state.port.expect("port")
}

fn assert_port_in_range(port: u16) {
    assert!((1024..=65535).contains(&port), "{port}");
}

fn appid_file(state_root: &Path, sub: &str) -> String {
    let path = state_root.join(sub).join("steam_appid.txt");
    wait_for("steam_appid.txt", || path.exists());
    std::fs::read_to_string(path).expect("steam_appid.txt")
}

/// Every captured line that announces `port`.
fn listen_lines_for(port: u16) -> Vec<String> {
    captured_containing(&format!("LISTEN 127.0.0.1:{port} "))
        .into_iter()
        .map(|(_, line)| line)
        .collect()
}

#[test]
fn the_rust_spawn_talks_to_the_real_helper_two_at_once_isolated_from_the_real_profile() {
    let built = built_helper_path();
    if !built.is_file() {
        println!(
            "helper_real: skipped: no built steam-bridge-helper at {} (run pnpm build-steam-bridge)",
            built.display()
        );
        return;
    }
    capture_logs();

    // The disposable fake HOME, 0700, holding the helper copy and the state root.
    let home = tempfile::Builder::new()
        .prefix("gamelib-helper-real-home-")
        .tempdir()
        .expect("fake home");
    std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o700))
        .expect("0700 fake home");
    let helper = home.path().join("steam-bridge-helper");
    std::fs::copy(&built, &helper).expect("copies the helper into the fake home");
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755))
        .expect("executable helper");
    let state_root = home.path().join("helper-state");
    std::fs::create_dir_all(&state_root).expect("state root");

    let mut ctx: HelperCtx = helper_ctx(ScriptedSpawner::new(), &state_root);
    ctx.spawner = Arc::new(FakeHomeSpawner {
        inner: ProcHelperSpawner::new(Shutdown::new()),
        env: fake_home_env(home.path()),
    });
    ctx.clock = Arc::new(SystemHelperClock::new(Shutdown::new()));
    ctx.helper_path = Some(helper.clone());
    let registry = ctx.registry.clone();
    let _stop_all = StopAll(registry.clone());
    let probe = TcpHelperProbe;

    // Two appIds at once: two entries, two state dirs, two ports.
    let first = ensure_spawned(&ctx, FIRST_APP, false, None).expect("the first helper spawns");
    let second = ensure_spawned(&ctx, SECOND_APP, false, None).expect("the second helper spawns");
    let first_port = wait_ready(&first, FIRST_APP);
    let second_port = wait_ready(&second, SECOND_APP);
    assert_port_in_range(first_port);
    assert_port_in_range(second_port);
    assert_ne!(first_port, second_port, "one OS-assigned port per helper");

    // Each helper's own state dir holds the real appId.
    assert_eq!(appid_file(&state_root, FIRST_APP), FIRST_APP);
    assert_eq!(appid_file(&state_root, SECOND_APP), SECOND_APP);

    // Both children are in the process table under this run's own copy of the helper. (`ps` does not show a
    // process's environment here, so the isolation proof is `wait_ready`'s: no helper reached a Steam session.)
    let first_pid = find_pid(&helper, &format!("--appid {FIRST_APP} --port 0"))
        .expect("the first helper is in the process table");
    let second_pid = find_pid(&helper, &format!("--appid {SECOND_APP} --port 0"))
        .expect("the second helper is in the process table");

    // HEALTH and HELLO with the per-spawn secret are answered; a wrong secret is refused at HELLO.
    for (entry, port) in [(&first, first_port), (&second, second_port)] {
        let seen = probe.probe(port, entry.secret());
        assert!(seen.health_ok && seen.auth_ok, "{seen:?}");
        let wrong = "0".repeat(entry.secret().len());
        assert_eq!(
            probe.probe(port, &wrong),
            ProbeResult {
                health_ok: true,
                ..ProbeResult::default()
            },
            "a wrong secret answers HEALTH and is refused at HELLO"
        );
    }

    // Every relayed LISTEN line carries its own appId's prefix, once.
    for (app_id, port) in [(FIRST_APP, first_port), (SECOND_APP, second_port)] {
        let lines = listen_lines_for(port);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with(&format!("bridge helper [{app_id}]: ")),
            "{lines:?}"
        );
        assert!(lines[0].contains(&format!("appid={app_id} mode=full")));
    }
    for (_, line) in captured_containing(&format!("bridge helper [{FIRST_APP}]: ")) {
        assert!(!line.contains(&format!("appid={SECOND_APP}")), "{line}");
    }

    // A stop ends the child and empties its slot.
    assert!(registry.stop(FIRST_APP));
    assert_gone_within(first_pid, "the first helper");
    assert!(registry.has_live(), "the second helper still lives");
    assert!(probe.probe(second_port, second.secret()).auth_ok);

    // The identity-only fallback for the same appId: the helper is told 480, reports the real id, and writes 480
    // under its own `identity` dir, so it never collides with a full-mode helper's file.
    let identity =
        ensure_spawned(&ctx, FIRST_APP, true, None).expect("the identity-only helper spawns");
    assert!(identity.identity_only);
    let identity_port = wait_ready(&identity, "the identity-only helper");
    assert_port_in_range(identity_port);
    assert_eq!(
        appid_file(&state_root, &format!("{FIRST_APP}/identity")),
        "480"
    );
    let lines = listen_lines_for(identity_port);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("bridge helper [{FIRST_APP}]: ")),
        "{lines:?}"
    );
    assert!(
        lines[0].contains("appid=480 mode=identity-only"),
        "{lines:?}"
    );
    let identity_pid = find_pid(
        &helper,
        &format!("--appid 480 --port 0 --identity-only --report-appid {FIRST_APP}"),
    )
    .expect("the identity-only helper is in the process table");
    assert!(probe.probe(identity_port, identity.secret()).auth_ok);

    // Everything stops; no helper is left registered or running.
    assert!(registry.stop(FIRST_APP));
    assert!(registry.stop(SECOND_APP));
    assert_gone_within(identity_pid, "the identity-only helper");
    assert_gone_within(second_pid, "the second helper");
    assert!(!registry.has_live());
}
