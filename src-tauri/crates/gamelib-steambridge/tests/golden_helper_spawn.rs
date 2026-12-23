//! The `helper_spawn` family (96-03) replayed through `helper::spawn::ensure_spawned` and the registry over a
//! scripted spawner (96-06, D-02, SC1): the recorded TypeScript `helperSpawn.ts` and `helperRegistry.ts`.
//!
//! Each case is a list of steps over one helper context (a temp state root, a `ScriptedSpawner`, a virtual
//! clock). A step is one of: `spawn` (`ensure_spawned`), `chunks` (a timeline of pipe chunks, an exit or a
//! close, delivered through the callbacks the spawner stored), `stop`, `hasLive`,
//! `getConnection` and `classifyInitFlatError`. After each step the test compares what the recording holds:
//! the entry state, the relay lines with their level, the spawn request (argv, cwd, env keys), the state dir
//! and its mode, and each registry answer. An op this file does not know fails the replay.
//!
//! Three differences from the recording are deliberate and listed in `helper_spawn/deltas.json`, each case
//! with its reason and a tag the replay checks:
//!
//! - `[spawn-line]`: the Rust spawn line drops the helper path and the pinned dylib path (T-28-04). The TS line
//!   named both. The replay applies the one transform (strip ` from <HELPER>`, strip the pin) to the recorded
//!   text and compares.
//! - `[unregister]`: the recording counts a process-table unregister per stopped handle. The Rust helper is
//!   spawned through `gamelib-proc`, which owns the registration; the scripted spawner makes none.
//! - `[close]`: Node reports a pipe's `close` apart from the child's `exit`, and the TS flushed the carried
//!   partial lines on `close`. The Rust spawner drains both pipes before it reports the exit, and the exit
//!   handler flushes (unit-tested in `spawn.rs`), so there is no separate Rust close event. The replay
//!   completes the partial line of each pipe with a newline, which relays the same line text.
//!
//! A case is listed iff the replay needed one of these to make it equal, so a listed case that did not need it
//! and a needed one nobody listed both fail. Anything else that differs is a bug in the port, not a delta
//! (the standing rule: fix the quirk, do not copy it).
//!
//! The logger is process-wide, so every test that spawns takes `TURN` and reads only what it captured.

mod common;
mod helper_ports;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};

use common::{load_family, report, Case};
use gamelib_core::process::Pipe;
use gamelib_steambridge::helper::lines::{classify_init_flat_error, InitFlatCause, InitOutcome};
use gamelib_steambridge::helper::ports::{HelperCtx, HelperExit};
use gamelib_steambridge::helper::registry::Entry;
use gamelib_steambridge::helper::spawn::ensure_spawned;
use helper_ports::{helper_ctx, ScriptedSpawner};
use serde_json::{json, Value};

/// The floor this test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
/// 98.5-06: 35 -> 34, the `shutdownAll` case left with `Registry::stop_all` (its caller was the sidecar's EOF hook).
const HELPER_SPAWN_FLOOR: usize = 34;

/// The packaged helper the recording's `<HELPER>` stands for.
const HELPER_BIN: &str = "/fixed/bin/steam-bridge-helper";

/// The env the TS harness's fake ambient environment held: the recorded `envKeys` are these plus the additions.
const AMBIENT_ENV_KEYS: [&str; 1] = ["PATH"];

/// The tags a delta reason carries, one per difference this replay applies.
const TAG_SPAWN_LINE: &str = "spawn-line";
const TAG_UNREGISTER: &str = "unregister";
const TAG_CLOSE: &str = "close";

// ---------------------------------------------------------------------------------------------
// The capturing logger
// ---------------------------------------------------------------------------------------------

struct Capture;

static CAPTURE: Capture = Capture;
static CAPTURED: Mutex<Vec<(String, log::Level, String)>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();
static TURN: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((
            record.target().to_string(),
            record.level(),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

fn install_logger() {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn clear_logs() {
    locked(&CAPTURED).clear();
}

/// What the crate logged since the last [`clear_logs`], as `{ level, message }`.
fn crate_logs() -> Vec<Value> {
    locked(&CAPTURED)
        .iter()
        .filter(|(target, _, _)| target.starts_with("gamelib_steambridge"))
        .map(|(_, level, message)| {
            let level = match level {
                log::Level::Info => "info",
                log::Level::Warn => "warn",
                _ => "other",
            };
            json!({ "level": level, "message": message })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// One case's world
// ---------------------------------------------------------------------------------------------

struct World {
    root: tempfile::TempDir,
    spawner: Arc<ScriptedSpawner>,
    ctx: HelperCtx,
    /// The entry each spawn built, in spawn order (the global spawn index).
    entries: Vec<Arc<Entry>>,
    /// The first LISTEN port each spawn showed: the TS `portReady` promise settles once, on the first one, while
    /// the entry's `port` follows the latest (a model of the promise, not a Rust behaviour).
    first_port: Vec<Option<u16>>,
    /// The differences this replay applied.
    tags: BTreeSet<&'static str>,
    deltas: bool,
}

impl World {
    fn new(deltas: bool) -> World {
        let root = tempfile::tempdir().expect("temp state root");
        let spawner = ScriptedSpawner::new();
        let mut ctx = helper_ctx(spawner.clone(), root.path());
        ctx.helper_path = Some(PathBuf::from(HELPER_BIN));
        World {
            root,
            spawner,
            ctx,
            entries: Vec::new(),
            first_port: Vec::new(),
            tags: BTreeSet::new(),
            deltas,
        }
    }

    /// A path with the state root spelled the way the recording spells it, separators included (the Rust joins the state
    /// directory for the host).
    fn norm(&self, text: &str) -> String {
        text.replace(self.root.path().to_string_lossy().as_ref(), "<STATE>")
            .replace(std::path::MAIN_SEPARATOR, "/")
    }

    fn state_path(&self, recorded: &str) -> PathBuf {
        PathBuf::from(recorded.replace("<STATE>", self.root.path().to_string_lossy().as_ref()))
    }

    fn in_map(&self, entry: &Arc<Entry>) -> bool {
        self.ctx
            .registry
            .get(&entry.app_id)
            .is_some_and(|held| Arc::ptr_eq(&held, entry))
    }

    /// The recording's `entry` object for `entry`.
    fn entry_json(&self, entry: &Arc<Entry>) -> Value {
        let state = entry.snapshot();
        let settled = self
            .entries
            .iter()
            .position(|e| Arc::ptr_eq(e, entry))
            .and_then(|at| self.first_port.get(at).copied().flatten())
            .or(state.port);
        let outcome = state.init_outcome.map(|o| match o {
            InitOutcome::Ok => "ok",
            InitOutcome::Failed => "failed",
            InitOutcome::DylibMissing => "dylib-missing",
        });
        let port_ready = match settled {
            Some(port) => json!(port),
            None if state.exited => Value::Null,
            None => json!("pending"),
        };
        let init_ready = match (outcome, state.exited) {
            (Some(_), _) => json!(true),
            (None, true) => json!(false),
            (None, false) => json!("pending"),
        };
        json!({
            "appId": entry.app_id,
            "port": state.port,
            "initOutcome": outcome,
            "initError": state.init_error,
            "identityOnly": entry.identity_only,
            "inMap": self.in_map(entry),
            "portReady": port_ready,
            "initReady": init_ready,
        })
    }

    /// Notes the first LISTEN port of spawn `index`, after each delivery.
    fn note_port(&mut self, index: usize) {
        self.first_port.resize(self.entries.len(), None);
        let port = self.entries[index].snapshot().port;
        if self.first_port[index].is_none() {
            self.first_port[index] = port;
        }
    }

    /// The spawn index of the newest spawn for `app_id`.
    fn latest_for(&self, app_id: &str) -> Result<usize, String> {
        self.entries
            .iter()
            .rposition(|e| e.app_id == app_id)
            .ok_or_else(|| format!("no spawn for appId {app_id}"))
    }

    /// The per-appId ordinal of the spawn whose entry the map holds for `app_id`, `null` when none.
    fn map_holds(&self, app_id: &str) -> Value {
        let Some(held) = self.ctx.registry.get(app_id) else {
            return Value::Null;
        };
        let mut ordinal = 0usize;
        for entry in &self.entries {
            if entry.app_id != app_id {
                continue;
            }
            if Arc::ptr_eq(entry, &held) {
                return json!(ordinal);
            }
            ordinal += 1;
        }
        Value::Null
    }

    /// The recorded relay-line `logs` list as the Rust lines are expected to read, with the spawn-line
    /// transform applied when deltas are on.
    fn expected_logs(&mut self, recorded: &[Value], pin: Option<&str>) -> Vec<Value> {
        recorded
            .iter()
            .map(|log| {
                let message = log["message"].as_str().unwrap_or_default();
                if !self.deltas || !message.starts_with("ensureHelperSpawned: spawning") {
                    return log.clone();
                }
                let mut changed = message.replace(" from <HELPER>", "");
                if let Some(pin) = pin.filter(|p| !p.is_empty()) {
                    changed = changed.replace(&format!(" {pin}"), "");
                }
                if changed != message {
                    self.tags.insert(TAG_SPAWN_LINE);
                }
                json!({ "level": log["level"], "message": changed })
            })
            .collect()
    }

    /// Every spawned handle with its kills so far, as the recording's `handles`: a kill is the stop token having
    /// fired.
    fn handles(&mut self, recorded: &[Value]) -> Vec<Value> {
        let tokens = self.spawner.stop_tokens();
        let mut handles = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            let fired = token.is_cancelled();
            let id = format!(
                "{}-{}",
                self.spawner.requests()[index].label,
                self.entries[index].app_id
            );
            // The recorded unregister count is the TS process table's; see the module doc.
            let recorded_unregisters = recorded
                .iter()
                .find(|h| h["index"] == json!(index))
                .map_or(0, |h| h["unregisters"].as_u64().unwrap_or(0));
            let unregisters = if self.deltas && recorded_unregisters > 0 {
                self.tags.insert(TAG_UNREGISTER);
                recorded_unregisters
            } else {
                0
            };
            handles.push(json!({
                "index": index,
                "id": id,
                "kills": if fired { vec![Value::Null] } else { Vec::new() },
                "unregisters": unregisters,
            }));
        }
        handles
    }
}

fn expect_eq(what: &str, actual: &Value, recorded: &Value) -> Result<(), String> {
    if actual == recorded {
        Ok(())
    } else {
        Err(format!(
            "{what}: the Rust answered {actual}, the recording holds {recorded}"
        ))
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

// ---------------------------------------------------------------------------------------------
// The steps
// ---------------------------------------------------------------------------------------------

fn run_spawn(world: &mut World, step: &Value) -> Result<(), String> {
    let input = &step["input"];
    let app_id = input["appId"].as_str().ok_or("spawn: no appId")?;
    let identity = input["identityOnly"].as_bool().unwrap_or(false);
    let pin: Option<PathBuf> = input["steamApiDylib"].as_str().map(PathBuf::from);
    let live_before = world.ctx.registry.get(app_id);
    let requests_before = world.spawner.requests().len();
    clear_logs();
    let entry = ensure_spawned(&world.ctx, app_id, identity, pin.as_deref())
        .map_err(|e| format!("spawn {app_id}: ensure_spawned refused with {}", e.word()))?;
    let reused = live_before.is_some_and(|e| Arc::ptr_eq(&e, &entry));
    if !reused {
        world.entries.push(entry.clone());
    }
    let result = &step["result"];
    expect_eq("spawn entry", &world.entry_json(&entry), &result["entry"])?;
    expect_eq(
        "reusedLiveEntry",
        &json!(reused),
        &result["reusedLiveEntry"],
    )?;
    expect_eq(
        "spawnCount",
        &json!(world.spawner.requests().len()),
        &result["spawnCount"],
    )?;

    let new_requests: Vec<_> = world
        .spawner
        .requests()
        .into_iter()
        .skip(requests_before)
        .collect();

    // The state dir: created for a new spawn (mode 0700 on unix), untouched for a reused one.
    let mkdirs = array(&result["mkdirs"]);
    expect_eq(
        "mkdirs count",
        &json!(new_requests.len()),
        &json!(mkdirs.len()),
    )?;
    for (dir, request) in mkdirs.iter().zip(&new_requests) {
        let want = world.state_path(dir["path"].as_str().ok_or("mkdir: no path")?);
        if request.cwd != want || !want.is_dir() {
            return Err(format!(
                "mkdir: the cwd is {}, the recording holds {}",
                world.norm(&request.cwd.to_string_lossy()),
                dir["path"]
            ));
        }
        #[cfg(unix)]
        if dir["mode"] == json!("0700") {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&want)
                .map_err(|e| e.to_string())?
                .permissions()
                .mode()
                & 0o777;
            if mode != 0o700 {
                return Err(format!("mkdir: mode {mode:o}, the recording holds 0700"));
            }
        }
    }

    // The spawn request, as the recording's `spawns` entry.
    let spawns = array(&step["spawns"]);
    expect_eq(
        "spawn request count",
        &json!(new_requests.len()),
        &json!(spawns.len()),
    )?;
    for (recorded, request) in spawns.iter().zip(&new_requests) {
        let mut argv = vec![if request.program == Path::new(HELPER_BIN) {
            "<HELPER>".to_string()
        } else {
            request.program.to_string_lossy().into_owned()
        }];
        argv.extend(request.argv.iter().cloned());
        expect_eq("spawn argv", &json!(argv), &recorded["argv"])?;
        let mut env_keys: BTreeSet<String> =
            AMBIENT_ENV_KEYS.iter().map(|k| k.to_string()).collect();
        env_keys.extend(request.env.iter().map(|(k, _)| k.clone()));
        let reply = &recorded["reply"];
        expect_eq(
            "spawn id",
            &json!(format!("{}-{}", request.label, app_id)),
            &reply["id"],
        )?;
        expect_eq(
            "spawn cwd",
            &json!(world.norm(&request.cwd.to_string_lossy())),
            &reply["cwd"],
        )?;
        expect_eq(
            "spawn env keys",
            &json!(env_keys.into_iter().collect::<Vec<_>>()),
            &reply["envKeys"],
        )?;
        // The TS passed the whole environment; the Rust passes additions over the inherited one: the same env.
        expect_eq("spawn replaceEnv", &json!(true), &reply["replaceEnv"])?;
    }

    let want = world.expected_logs(
        array(&result["logs"]),
        pin.as_deref().and_then(Path::to_str),
    );
    expect_eq("spawn logs", &json!(crate_logs()), &json!(want))
}

fn run_chunks(world: &mut World, step: &Value) -> Result<(), String> {
    let input = &step["input"];
    let app_id = input["appId"].as_str().ok_or("chunks: no appId")?;
    let index = match input["handle"].as_u64() {
        Some(n) => usize::try_from(n).map_err(|e| e.to_string())?,
        None => world.latest_for(app_id)?,
    };
    let entry = world
        .entries
        .get(index)
        .ok_or_else(|| format!("chunks: no spawn number {index}"))?
        .clone();
    clear_logs();
    for item in array(&input["timeline"]) {
        if let Some(chunk) = item["chunk"].as_str() {
            let pipe = match item["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => return Err(format!("chunks: unknown pipe {other:?}")),
            };
            world.spawner.deliver(index, pipe, chunk);
            world.note_port(index);
        } else if item.get("exit").is_some() {
            let exit = &item["exit"];
            if !exit["signal"].is_null() {
                return Err("chunks: a recorded signal exit has no replay".to_string());
            }
            world.spawner.exit(
                index,
                HelperExit {
                    code: exit["code"].as_i64().and_then(|c| i32::try_from(c).ok()),
                    signal: None,
                },
            );
        } else if item.get("close").is_some() {
            // [close]: see the module doc.
            if world.deltas {
                world.tags.insert(TAG_CLOSE);
                world.spawner.deliver(index, Pipe::Stdout, "\n");
                world.spawner.deliver(index, Pipe::Stderr, "\n");
            }
        } else {
            return Err(format!("chunks: unknown timeline item {item}"));
        }
    }
    let result = &step["result"];
    expect_eq("chunks entry", &world.entry_json(&entry), &result["entry"])?;
    expect_eq(
        "mapHoldsSpawn",
        &world.map_holds(&entry.app_id),
        &result["mapHoldsSpawn"],
    )?;
    expect_eq("chunks logs", &json!(crate_logs()), &result["logs"])
}

fn run_stop(world: &mut World, step: &Value) -> Result<(), String> {
    clear_logs();
    let app_id = step["input"]["appId"].as_str().ok_or("stop: no appId")?;
    world.ctx.registry.stop(app_id);
    let result = &step["result"];
    let handles = world.handles(array(&result["handles"]));
    expect_eq("stop handles", &json!(handles), &result["handles"])?;
    expect_eq("stop logs", &json!(crate_logs()), &result["logs"])
}

fn run_get_connection(world: &World, step: &Value) -> Result<(), String> {
    let app_id = step["input"]["appId"]
        .as_str()
        .ok_or("getConnection: no appId")?;
    let actual = match world.ctx.registry.connection(app_id) {
        None => Value::Null,
        Some((port, secret)) => {
            let entry = world
                .ctx
                .registry
                .get(app_id)
                .ok_or("connection without an entry")?;
            if secret != entry.secret()
                || secret.len() != 64
                || !secret.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(
                    "getConnection: the secret is not the entry's 64-hex secret".to_string()
                );
            }
            json!({ "port": port, "secret": "<secret>" })
        }
    };
    expect_eq("connection", &actual, &step["result"]["connection"])
}

fn run_classify(step: &Value) -> Result<(), String> {
    let outcomes: Vec<Value> = array(&step["input"]["vectors"])
        .iter()
        .map(|v| {
            let answer = match classify_init_flat_error(v.as_str()) {
                InitFlatCause::SteamNotRunning => "steam-not-running",
                InitFlatCause::SteamNotSignedIn => "steam-not-signed-in",
                InitFlatCause::Other => "other",
            };
            json!({ "input": v, "answer": answer })
        })
        .collect();
    expect_eq(
        "classifyInitFlatError",
        &json!(outcomes),
        &step["result"]["outcomes"],
    )
}

/// Replays one case value. `Ok` carries the tags of the differences it applied.
fn replay_value(value: &Value, deltas: bool) -> Result<BTreeSet<&'static str>, String> {
    install_logger();
    let _turn = locked(&TURN);
    let mut world = World::new(deltas);
    for (n, step) in array(&value["steps"]).iter().enumerate() {
        let op = step["op"].as_str().unwrap_or_default();
        for member in ["rust", "emits", "bus", "opens"] {
            if !array(&step[member]).is_empty() {
                return Err(format!(
                    "step {n} ({op}): `{member}` is not empty; no replay reads it"
                ));
            }
        }
        let outcome = match op {
            "spawn" => run_spawn(&mut world, step),
            "chunks" => run_chunks(&mut world, step),
            "stop" => run_stop(&mut world, step),
            "hasLive" => expect_eq(
                "hasLive",
                &json!(world.ctx.registry.has_live()),
                &step["result"]["value"],
            ),
            "getConnection" => run_get_connection(&world, step),
            "classifyInitFlatError" => run_classify(step),
            other => Err(format!("unknown op `{other}`")),
        };
        outcome.map_err(|problem| format!("step {n} ({op}): {problem}"))?;
    }
    Ok(world.tags)
}

fn replay(case: &Case) -> BTreeSet<&'static str> {
    replay_value(&case.value, true).unwrap_or_else(|problem| panic!("{}: {problem}", case.id))
}

// ---------------------------------------------------------------------------------------------
// The deltas
// ---------------------------------------------------------------------------------------------

/// Holds the cases found to differ against the documented ones: each must name exactly the other.
fn check_deltas(found: &[&str], documented: &[&str]) -> Result<(), String> {
    let mut found = found.to_vec();
    let mut documented = documented.to_vec();
    found.sort_unstable();
    documented.sort_unstable();
    for case in &documented {
        if !found.contains(case) {
            return Err(format!(
                "{case} is documented as a delta but does not differ"
            ));
        }
    }
    for case in &found {
        if !documented.contains(case) {
            return Err(format!(
                "{case} differs from the recording but is not documented"
            ));
        }
    }
    Ok(())
}

fn documented_deltas() -> serde_json::Map<String, Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("helper_spawn")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("helper_spawn/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    deltas
        .as_object()
        .expect("deltas.json is an object")
        .clone()
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

fn case_named(id: &str) -> Case {
    let (cases, _) = load_family("helper_spawn").expect("the helper_spawn family loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no recorded case {id}"))
}

/// The tracer: the full-mode case (spawn, LISTEN, READY, a relay line) equals its recording.
#[test]
fn the_full_mode_spawn_case_replays_through_spawn_lines_and_relay() {
    let case = case_named("helper_spawn--full-unpinned-listen-ready-relay");
    let tags = replay(&case);
    assert_eq!(tags, BTreeSet::from([TAG_SPAWN_LINE]));
}

/// Every case replays and equals its recording, none deferred; the cases that needed a delta are exactly the
/// documented ones, each documented with a reason that names the difference.
#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("helper_spawn").expect("the helper_spawn family loads");
    assert!(manifest.count >= HELPER_SPAWN_FLOOR && manifest.floor >= HELPER_SPAWN_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let documented = documented_deltas();
    let mut replayed = 0usize;
    let mut found: Vec<&str> = Vec::new();
    for case in &cases {
        let tags = replay(case);
        replayed += 1;
        if tags.is_empty() {
            continue;
        }
        found.push(case.id.as_str());
        let reason = documented
            .get(&case.id)
            .and_then(Value::as_str)
            .unwrap_or_default();
        for tag in &tags {
            assert!(
                reason.contains(&format!("[{tag}]")),
                "{}: the reason does not carry the [{tag}] tag",
                case.id
            );
        }
        for tag in [TAG_SPAWN_LINE, TAG_UNREGISTER, TAG_CLOSE] {
            assert!(
                !reason.contains(&format!("[{tag}]")) || tags.contains(tag),
                "{}: the reason names [{tag}] but the replay did not need it",
                case.id
            );
        }
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= HELPER_SPAWN_FLOOR,
        "{replayed} replayed, below the floor"
    );
    let named: Vec<&str> = documented.keys().map(String::as_str).collect();
    if let Err(problem) = check_deltas(&found, &named) {
        panic!("the cases that differ are not the documented ones: {problem}");
    }
    report("helper_spawn", replayed, HELPER_SPAWN_FLOOR);
}

/// `deltas.json`: every entry is a recorded case and carries a written reason.
#[test]
fn every_documented_delta_is_a_recorded_case_with_a_reason() {
    let (cases, _) = load_family("helper_spawn").expect("the helper_spawn family loads");
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for (case, reason) in &documented_deltas() {
        assert!(ids.contains(case.as_str()), "{case} is not a recorded case");
        assert!(
            reason.as_str().unwrap_or_default().len() > 80,
            "{case}: a delta carries its reason"
        );
    }
}

/// A deltas entry naming a case that does not differ fails the check, and so does a difference nobody listed.
#[test]
fn a_planted_delta_that_does_not_differ_or_a_difference_not_listed_fails_the_check() {
    let found = ["a", "b"];
    assert_eq!(check_deltas(&found, &["b", "a"]), Ok(()));
    let problem = check_deltas(&found, &["a", "b", "c"]).expect_err("a non-difference fails");
    assert!(problem.contains("c is documented") && problem.contains("does not differ"));
    let problem = check_deltas(&found, &["a"]).expect_err("an unlisted difference fails");
    assert!(problem.contains("b differs") && problem.contains("not documented"));
}

/// With the deltas off the spawn-line cases fail: the Rust line really does differ from the recorded TS one.
#[test]
fn without_the_delta_the_spawn_line_differs() {
    let case = case_named("helper_spawn--full-pinned");
    let problem = replay_value(&case.value, false).expect_err("the TS line named both paths");
    assert!(problem.contains("spawn logs"), "{problem}");
}

/// A planted mutation of a recorded case fails the replay: a changed level, a dropped relay line and a
/// changed port each name what differs.
#[test]
fn a_mutated_case_fails_the_replay() {
    let case = case_named("helper_spawn--full-unpinned-listen-ready-relay");
    assert!(
        replay_value(&case.value, true).is_ok(),
        "the unmutated case replays"
    );

    let mut level = case.value.clone();
    level["steps"][1]["result"]["logs"][0]["level"] = json!("info");
    let problem = replay_value(&level, true).expect_err("a stderr line recorded at info");
    assert!(problem.contains("chunks logs"), "{problem}");

    let mut dropped = case.value.clone();
    dropped["steps"][2]["result"]["logs"] = json!([]);
    let problem = replay_value(&dropped, true).expect_err("a missing relay line");
    assert!(problem.contains("chunks logs"), "{problem}");

    let mut port = case.value.clone();
    port["steps"][1]["result"]["entry"]["port"] = json!(64322);
    let problem = replay_value(&port, true).expect_err("another port");
    assert!(problem.contains("chunks entry"), "{problem}");

    let mut argv = case.value.clone();
    argv["steps"][0]["spawns"][0]["argv"][1] = json!("--appId");
    let problem = replay_value(&argv, true).expect_err("another argv");
    assert!(problem.contains("spawn argv"), "{problem}");
}

/// An op nobody replays fails rather than passing silently.
#[test]
fn an_unknown_op_fails_the_replay() {
    let case = case_named("helper_spawn--identity-only");
    let mut value = case.value.clone();
    value["steps"][0]["op"] = json!("teleport");
    let problem = replay_value(&value, true).expect_err("an unknown op");
    assert!(problem.contains("unknown op"), "{problem}");
}
