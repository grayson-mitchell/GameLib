//! The `adoption` golden family (90.2-04) replayed through `gamelib_steamlaunch::adoption` (90.2-13).
//!
//! Every case's step runs through the scripted ports (`tests/common`): each `rust` entry is answered in
//! order (one queue across every port, so the order across ports is checked too), each `spawns` entry is
//! asserted (argv, class, bound) and answered, and `emits`, `bus` and `opens` are compared. So are the
//! step's `result` members: `answer`, `terminals` (the hand-offs), `record` (the stored pending-adoption
//! record of the case's app afterwards) and `status` (the page status afterwards), and its `atMs` (the
//! sleeps the Rust made add up to the recorded step time).
//!
//! The world around the ports is the oracle's (`steamLaunchAdoption.oracle.test.ts`):
//!
//! - **The bridged sessions (ruling 5).** `seed.bridge.running` is the owner's `bridge_running` set; the
//!   scripted owner here answers its lowest appId from [`LaunchOwner::running_bridged_app_id`], and
//!   `seed.bridge.runningAppId` stays the Mac running-appId read the recording answers.
//! - **The signed-in note.** A non-null `seed.bridge.signedIn` is the note the boot already holds.
//! - **The ACF.** The seed files carry the oracle's ACF mtime (`seed.stores.acfMtimeMs`).
//!   `seed.bridge.acfReadFails` is a parse the reader refused.
//! - **Terminals.** What the route owns and this plan does not port is a hand-off recorded by name:
//!   `launch-watch` (90.2-17's watch, after a Play the restart launched), `direct-verdict` (90.2-12's
//!   verdict, asked only for a refused Play; `seed.bridge.directApplies`, `"reject"` reading as not
//!   applying), `native-uninstall` (the install crate's removal, answered with `clearPendingAdoption`)
//!   and `depot` (the native depot download the install tail follows, played from the recording).
//! - **The route around the tail and the uninstall.** The install route's own calls before and after the
//!   tail (`steamsvc_note_auth_trigger`, `steamlib_mac_arch`, `steampoll_install_start`) and the
//!   uninstall route's `steamlib_mac_arch` are made here with their recorded arguments; only
//!   `isNativeHandoff` is the tail's answer.
//! - **Two presses (STM-02-p3d).** `restart-now-concurrent` runs both presses on their own threads
//!   through a turnstile that hands each flight and poll call to the press the recording made it from,
//!   so the shared single flight's join is exercised in the recorded order.

mod common;

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, Scripted,
};
use gamelib_steamlaunch::adoption::{
    self, AcfParse, AdoptionHost, AdoptionState, SteamfilesAcfParse,
};
use gamelib_steamlaunch::direct::NoticeSeq;
use gamelib_steamlaunch::ports::{
    FlightBegin, Flights, InstallOps, LaunchCtx, LaunchOwner, LaunchStoreName, PollOps,
};
use gamelib_steamlaunch::prod::SettingsSteamLibraries;
use serde_json::{json, Map, Value};

/// The one app every adoption case is about.
const CASE_APP: &str = "900200";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The hand-offs a step made, in order.
#[derive(Default)]
struct Terminals(Mutex<Vec<Value>>);

impl Terminals {
    fn push(&self, name: &str, args: Value) {
        locked(&self.0).push(json!({ "name": name, "args": args }));
    }

    fn take(&self) -> Value {
        Value::Array(std::mem::take(&mut *locked(&self.0)))
    }
}

/// The scripted owner, with `bridge_running` read from `seed.bridge.running` (ruling 5).
struct BridgedOwner {
    inner: Arc<Scripted>,
    bridged: u32,
}

impl LaunchOwner for BridgedOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        LaunchOwner::op(&*self.inner, op, args)
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        self.inner.entry(app_id)
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        self.inner.metadata(app_id)
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        self.inner.bridge_failed(app_id)
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        Ok(self.bridged)
    }
}

/// The install crate, with the native removal a terminal (answered as the oracle answered it).
struct TerminalInstall {
    inner: Arc<Scripted>,
    terminals: Arc<Terminals>,
}

impl InstallOps for TerminalInstall {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "steaminstall_uninstall_native" {
            self.terminals
                .push("native-uninstall", json!({ "mode": args["mode"] }));
            return Ok(json!({ "stdout": "", "stderr": "", "clearPendingAdoption": true }));
        }
        InstallOps::op(&*self.inner, op, args)
    }
}

/// The ACF parse, refused when the oracle made its read fail.
struct CaseAcfParse {
    fails: bool,
}

impl AcfParse for CaseAcfParse {
    fn parse(&self, content: &[u8]) -> Result<(Option<u32>, String), String> {
        if self.fails {
            return Err("oracle: acf read fails".to_string());
        }
        SteamfilesAcfParse.parse(content)
    }
}

thread_local! {
    /// Which press this thread is (1 or 2); 0 outside the concurrent case.
    static PRESS: Cell<u8> = const { Cell::new(0) };
}

/// Flight and poll calls handed out in the recorded press order. An empty order passes straight through.
struct Turnstile {
    inner: Arc<Scripted>,
    order: Vec<u8>,
    pos: Mutex<usize>,
    turned: Condvar,
}

impl Turnstile {
    fn turn<T>(&self, call: impl FnOnce() -> T) -> T {
        if self.order.is_empty() {
            return call();
        }
        let press = PRESS.with(Cell::get);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut pos = locked(&self.pos);
        while *pos < self.order.len() && self.order[*pos] != press {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                // Out of turn: the scripted queue reports the mismatch.
                break;
            }
            pos = self
                .turned
                .wait_timeout(pos, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        let out = call();
        *pos += 1;
        self.turned.notify_all();
        out
    }
}

impl Flights for Turnstile {
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String> {
        self.turn(|| Flights::begin(&*self.inner, runner, app_name))
    }

    fn wait(&self, join_id: &str) -> Result<Value, String> {
        self.turn(|| self.inner.wait(join_id))
    }

    fn end(&self, flight_id: &str, result: Value) -> bool {
        self.turn(|| self.inner.end(flight_id, result))
    }
}

impl PollOps for Turnstile {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.turn(|| PollOps::op(&*self.inner, op, args))
    }
}

/// The press each recorded rust call of a concurrent step came from: the first `begin` is press 1, the
/// second press 2, the join's `wait` press 2, everything else press 1 (the leader).
fn press_order(step: &GoldenStep) -> Vec<u8> {
    let mut begins = 0;
    step.rust
        .iter()
        .map(|call| match call.channel.as_str() {
            "launch_flight_begin" => {
                begins += 1;
                begins
            }
            "launch_flight_wait" => 2,
            _ => 1,
        })
        .collect()
}

/// The lowest appId of `seed.bridge.running` (`bridge_running`), 0 when none.
fn bridged_app_id(case: &GoldenCase) -> u32 {
    case.seed.bridge["running"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["appId"].as_str()?.parse::<u32>().ok())
        .min()
        .unwrap_or(0)
}

/// Gives every seed file the oracle's ACF mtime.
fn set_seed_mtimes(case: &GoldenCase, home: &FakeHome) {
    let Some(ms) = case.seed.stores.get("acfMtimeMs").and_then(Value::as_u64) else {
        return;
    };
    let when = SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
    for relative in case.seed.files.keys() {
        let path = relative
            .split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part));
        fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(when))
            .unwrap_or_else(|e| panic!("set the mtime of {relative}: {e}"));
    }
}

/// The recorded arguments of the step's first `channel` call, `<HOME>` expanded.
fn recorded_args(step: &GoldenStep, home: &FakeHome, channel: &str) -> Option<Value> {
    step.rust
        .iter()
        .find(|c| c.channel == channel)
        .map(|c| home.expand(c.args.first().unwrap_or(&Value::Null)))
}

struct World {
    terminals: Arc<Terminals>,
    direct_applies: bool,
}

fn app_of(step: &GoldenStep) -> String {
    step.input["appId"].as_str().unwrap_or(CASE_APP).to_string()
}

/// The install route around the tail (`installRouteShell.ts` after a native depot download).
fn install_tail(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    world: &World,
    step: &GoldenStep,
    home: &FakeHome,
) -> Value {
    let app_id = app_of(step);
    if let Some(args) = recorded_args(step, home, "steamsvc_note_auth_trigger") {
        let _ = ctx.auth.note(args["trigger"].as_str().unwrap_or_default());
    }
    if let Some(args) = recorded_args(step, home, "steamlib_mac_arch") {
        let _ = ctx.owner.mac_arch(args);
    }
    let depot = step.result["terminals"]
        .as_array()
        .and_then(|t| t.iter().find(|t| t["name"] == "depot"))
        .cloned()
        .unwrap_or(Value::Null);
    world.terminals.push("depot", depot["args"].clone());
    let manifest = home.expand(&depot["args"]["reply"]["handoff"]["manifestPath"]);
    let adopted =
        adoption::adoption_tail(ctx, host, &app_id, manifest.as_str().unwrap_or_default());
    if let Some(mut args) = recorded_args(step, home, "steampoll_install_start") {
        args["options"]["isNativeHandoff"] = json!(!adopted);
        let _ = ctx.poll.op("steampoll_install_start", args);
    }
    depot["args"]["reply"]["result"].clone()
}

/// The uninstall route (`uninstallRouteShell.ts`): the unadopted removal, else the delegated one.
fn uninstall(ctx: &LaunchCtx, host: &AdoptionHost, step: &GoldenStep, home: &FakeHome) -> Value {
    let app_id = app_of(step);
    if let Some(args) = recorded_args(step, home, "steamlib_mac_arch") {
        let _ = ctx.owner.mac_arch(args);
    }
    let roots = recorded_args(step, home, "steampoll_acf_read_state")
        .map(|a| a["roots"].clone())
        .unwrap_or(Value::Null);
    match adoption::uninstall_unadopted(ctx, host, &app_id, &roots, "direct", &Map::new) {
        Some(result) => result,
        None => adoption::uninstall_native(ctx, host, &app_id, "delegate", Map::new()),
    }
}

fn drive(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    world: &World,
    step: &GoldenStep,
    home: &FakeHome,
) -> Value {
    let app_id = app_of(step);
    match step.op.as_str() {
        "status" => adoption::adoption_status(ctx, host, &app_id).to_json(),
        "restart-now" => json!(adoption::restart_now(ctx, host, &app_id).as_str()),
        "restart-now-concurrent" => {
            let presses = step.input["presses"].as_u64().unwrap_or(2) as u8;
            let answers: Vec<Value> = std::thread::scope(|scope| {
                let handles: Vec<_> = (1..=presses)
                    .map(|press| {
                        let app_id = app_id.clone();
                        scope.spawn(move || {
                            PRESS.with(|p| p.set(press));
                            json!(adoption::restart_now(ctx, host, &app_id).as_str())
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or(Value::Null))
                    .collect()
            });
            Value::Array(answers)
        }
        "open-steam" => {
            adoption::open_steam(ctx, &app_id);
            Value::Null
        }
        "play-gate" => {
            let verdict = || {
                world
                    .terminals
                    .push("direct-verdict", json!({ "appId": app_id }));
                world.direct_applies
            };
            let gate = adoption::play_gate(ctx, host, &app_id, &verdict);
            if gate == adoption::PlayGate::Launched {
                world
                    .terminals
                    .push("launch-watch", json!({ "appId": app_id }));
            }
            json!(gate.as_str())
        }
        "adoption-frame" => {
            adoption::on_adoption_state(ctx, host, &step.input["payload"]);
            Value::Null
        }
        "boot-resume" => json!(adoption::boot_rewatch(ctx, host)),
        "boot-migrate" => json!(adoption::boot_migrate(ctx, host)),
        "install-tail" => install_tail(ctx, host, world, step, home),
        "uninstall" => uninstall(ctx, host, step, home),
        other => panic!("adoption op {other} is not replayed"),
    }
}

fn replay(case: &GoldenCase) -> Vec<String> {
    replay_with(case, false)
}

/// [`replay`], with exit begun before the first step when `cancel` (every sleep answers cancelled).
fn replay_with(case: &GoldenCase, cancel: bool) -> Vec<String> {
    let home = FakeHome::for_case(case);
    set_seed_mtimes(case, &home);
    let scripted = Scripted::new(case, &home);
    let terminals = Arc::new(Terminals::default());
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.owner = Arc::new(BridgedOwner {
        inner: scripted.clone(),
        bridged: bridged_app_id(case),
    });
    ctx.install = Arc::new(TerminalInstall {
        inner: scripted.clone(),
        terminals: terminals.clone(),
    });
    let steam_path = home.expand(&case.seed.config["settings"]["defaultSteamPath"]);
    let state = Arc::new(AdoptionState::new());
    if let Some(signed_in) = case.seed.bridge["signedIn"].as_bool() {
        state.set_signed_in(CASE_APP, Some(signed_in));
    }
    let host = AdoptionHost {
        state,
        notice_seq: Arc::new(NoticeSeq::new()),
        libraries: Arc::new(SettingsSteamLibraries::new(Box::new(move || {
            steam_path.as_str().map(str::to_string)
        }))),
        acf: Arc::new(CaseAcfParse {
            fails: case.seed.bridge["acfReadFails"] == Value::Bool(true),
        }),
        system_root: None,
    };
    let world = World {
        terminals,
        direct_applies: case.seed.bridge["directApplies"] == Value::Bool(true),
    };

    if cancel {
        scripted.cancel();
    }
    let mut problems = Vec::new();
    let mut prev_at = 0;
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        let order = if step.op == "restart-now-concurrent" {
            press_order(step)
        } else {
            Vec::new()
        };
        let turnstile = Arc::new(Turnstile {
            inner: scripted.clone(),
            order,
            pos: Mutex::new(0),
            turned: Condvar::new(),
        });
        ctx.flights = turnstile.clone();
        ctx.poll = turnstile;
        scripted.begin(step);
        let answer = home.normalise(&drive(&ctx, &host, &world, step, &home));

        if answer != step.result["answer"] {
            problems.push(format!(
                "{at}: answer recorded {}, the Rust answered {answer}",
                step.result["answer"]
            ));
        }
        let made = home.normalise(&world.terminals.take());
        if made != step.result["terminals"] {
            problems.push(format!(
                "{at}: terminals recorded {}, the Rust made {made}",
                step.result["terminals"]
            ));
        }
        let record = home.normalise(
            &scripted
                .store(LaunchStoreName::PendingAdoption)
                .get(CASE_APP)
                .cloned()
                .unwrap_or(Value::Null),
        );
        if record != step.result["record"] {
            problems.push(format!(
                "{at}: record recorded {}, the Rust left {record}",
                step.result["record"]
            ));
        }
        let status = adoption::adoption_status(&ctx, &host, CASE_APP).to_json();
        if status != step.result["status"] {
            problems.push(format!(
                "{at}: status recorded {}, the Rust left {status}",
                step.result["status"]
            ));
        }
        let slept: u64 = scripted.sleeps().iter().map(|d| d.as_millis() as u64).sum();
        if slept != step.at_ms.saturating_sub(prev_at) {
            problems.push(format!(
                "{at}: settled at {} ms in the recording, the Rust slept {slept} ms",
                step.at_ms
            ));
        }
        prev_at = step.at_ms;
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

fn family() -> (Vec<GoldenCase>, common::Manifest) {
    load_family_in(&golden_root(), "adoption")
}

fn replay_where(keep: impl Fn(&str) -> bool) -> usize {
    let (cases, _) = family();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in cases.iter().filter(|c| keep(&c.case)) {
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    compared
}

/// The tracer: a pending record, Steam quits 12 s after `steam://exit`, Steam is reopened in front, the
/// record cleared and unwatched, the flight settled with the restart value.
#[test]
fn restart_now_quits_and_relaunches() {
    let n = replay_where(|c| c == "adoption--restart-now-quits-and-relaunches");
    assert_eq!(n, 1, "the tracer case exists");
}

/// Every Restart Steam now case: the refusals in order, the bridged sessions, the 30 s bound, the 1026
/// waiting edge and the two-press join.
#[test]
fn restart_cases_do_what_the_typescript_did() {
    let n = replay_where(|c| c.starts_with("adoption--restart-"));
    assert!(n >= 19, "the restart cases ran: {n}");
}

/// Quick 261230-vqa: the relaunch after a Steam restart carries the user's launch arguments, and is opened in front.
#[test]
fn the_play_gates_relaunch_carries_the_users_arguments() {
    let (cases, _) = family();
    let mut case = cases
        .into_iter()
        .find(|c| c.case == "adoption--play-restart-launched")
        .expect("the relaunch case");
    case.seed.config["gameSettings"] = json!({ "launcherArgs": "-windowed" });
    let mut patched = 0;
    for spawn in case.steps.iter_mut().flat_map(|s| s.spawns.iter_mut()) {
        let Some(app_id) = spawn
            .argv
            .last()
            .and_then(|url| url.strip_prefix("steam://rungameid/"))
            .map(str::to_string)
        else {
            continue;
        };
        spawn.argv = vec![
            "/usr/bin/open".to_string(),
            format!("steam://run/{app_id}//-windowed/"),
        ];
        patched += 1;
    }
    assert_eq!(patched, 1, "one relaunch");
    let problems = replay(&case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every recorded case.
#[test]
fn every_adoption_case_does_what_the_typescript_did() {
    let (cases, manifest) = family();
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, manifest.count, "every manifest case ran");
    }
    report("adoption", compared, manifest.floor);
}

/// The ACF snapshot reads the seeded manifest at the oracle's mtime (the replay's own precondition).
#[test]
fn the_seeded_acf_carries_the_oracle_mtime() {
    let (cases, _) = family();
    let case = cases
        .iter()
        .find(|c| c.case == "adoption--install-tail-records-and-watches")
        .expect("the case exists");
    let home = FakeHome::for_case(case);
    set_seed_mtimes(case, &home);
    let path = home
        .path()
        .join("Library/Application Support/Steam/steamapps/appmanifest_900200.acf");
    let modified = fs::metadata(Path::new(&path))
        .and_then(|m| m.modified())
        .expect("mtime");
    let ms = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("after the epoch")
        .as_millis();
    assert_eq!(ms, 1_795_950_000_000);
}

/// D-19: a quit wait cut short by exit relaunches nothing, keeps the record and says `done`; the flight
/// still settles. Against the tracer's recording, the only differences are the missing relaunch, the
/// missing clear (unwatch and page status) and the sleeps that never ran.
#[test]
fn a_cancelled_quit_wait_relaunches_nothing_and_keeps_the_record() {
    let (cases, _) = family();
    let case = cases
        .iter()
        .find(|c| c.case == "adoption--restart-now-quits-and-relaunches")
        .expect("the tracer case exists");
    let problems = replay_with(case, true);
    let has = |needle: &str| problems.iter().any(|p| p.contains(needle));
    assert!(
        has("answer recorded \"relaunched\", the Rust answered \"error\""),
        "{problems:#?}"
    );
    assert!(
        has("opens: recorded [\"steam://open/main\"], the Rust made []"),
        "{problems:#?}"
    );
    assert!(has("record recorded null"), "{problems:#?}");
    // The clear never ran, so the flight's settle comes where the recording holds the unwatch.
    assert!(
        has("the next recorded call is steampoll_adoption_unwatch with [{\"appId\":\"900200\"}], the Rust made launch_flight_end"),
        "the flight settles: {problems:#?}"
    );
    // `steam-starting` and `done` were both sent; only the page-status push (the clear) is missing.
    assert!(
        has("the Rust made [{\"args\":[{\"appName\":\"900200\",\"runner\":\"steam\",\"status\":\"steam-starting\"}],\"channel\":\"gameStatusUpdate\"},{\"args\":[{\"appName\":\"900200\",\"runner\":\"steam\",\"status\":\"done\"}],\"channel\":\"gameStatusUpdate\"}]"),
        "{problems:#?}"
    );
}
