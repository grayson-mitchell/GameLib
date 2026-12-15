//! Replays `golden/redist` (90.1-08, recorded from `depot/sharedRedist.ts`) against `redist.rs`.
//!
//! `downloadSharedRedistDepots` runs `redist::download_shared_redist_with` over `Scripted`, comparing
//! every port call (channel and arguments, in order), the result, the component labels, the depot
//! jobs (`jobs`, rebuilt from the calls the Rust made), the index file after the step (`index`), and
//! the files the step created and removed. `indexWrites` is the TS `writeFile` / `rename` pair, which a
//! Rust replay cannot spy on; the index content after the step and "no temp file left behind" (the
//! file diff) stand in for it, and the exclusive temp-then-rename write is pinned by `redist.rs`'s own
//! unit tests.
//!
//! A scripted depot job writes the depot's files under its install root, as the oracle's did (and as
//! Rust would): the depot table below is the oracle's `DEPOTS`, its installscripts the committed
//! Rust-recorded fixtures the oracle read (`bridge/__tests__/fixtures/sharedRedists`), so the
//! installscript read here is a real `gamelib-steamfiles` parse of the same bytes. A `verify_only`
//! job's `missing` is the recorded reply.

mod common;

use common::*;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_depot::JobHost;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::JobRunner;
use gamelib_steaminstall::redist::{
    classify_shared_redist, download_shared_redist_with, read_installscript, InstallScriptEntry,
    RedistArgs, SHARED_REDIST_INDEX_FILE,
};
use gamelib_steaminstall::redist_locks::depot_waiters;
use serde_json::{json, Value};

/// The cases this replay answers differently from the recording (95.1-04), each named in
/// `redist/deltas.json` with its reason. The expectation is derived from the recording by
/// [`expected_result`], never typed by hand, and no case file is edited.
const DELTAS: [&str; 3] = [
    "redist--skip-installscript-does-not-parse",
    "redist--skip-two-installscripts",
    "redist--aborted-throws",
];

/// The oracle's installscript fixtures, relative to this crate.
const FIXTURES: &str =
    "../../../src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists";

const DX_SCRIPT: &str = "_CommonRedist\\DirectX\\Jun2010\\installscript.vdf";
const VC_SCRIPT: &str = "_CommonRedist\\vcredist\\2015\\installscript.vdf";
const NET_SCRIPT: &str = "_CommonRedist\\DotNet\\4.5.2\\installscript.vdf";

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURES)
        .join(name);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("installscript fixture {}: {e}", path.display()))
}

/// The oracle's `DEPOTS`: each 228980 depot's files as its manifest lists them.
fn depot_files(depot_id: &str) -> Vec<(&'static str, String)> {
    match depot_id {
        "228986" => vec![
            (VC_SCRIPT, fixture("228986-vcredist-2015.vdf")),
            (
                "_CommonRedist\\vcredist\\2015\\Microsoft Visual C++ 2015 x86.cmd",
                "vc_redist.x86.exe /q\r\n".to_string(),
            ),
            (
                "_CommonRedist\\vcredist\\2015\\Microsoft Visual C++ 2015 x64.cmd",
                "vc_redist.x64.exe /q\r\n".to_string(),
            ),
        ],
        "228990" => vec![
            (DX_SCRIPT, fixture("228990-directx-jun2010.vdf")),
            (
                "_CommonRedist\\DirectX\\Jun2010\\DXSETUP.exe",
                "MZ".to_string(),
            ),
        ],
        "229004" => vec![
            (NET_SCRIPT, fixture("229004-dotnet-4.5.2.vdf")),
            (
                "_CommonRedist\\DotNet\\4.5.2\\Microsoft .NET Framework 4.5.2.cmd",
                "ndp452.exe /q\r\n".to_string(),
            ),
        ],
        _ => Vec::new(),
    }
}

/// The recording's `<HOME>/...` paths spelled with this host's separator: a run on Windows joins with
/// `\`, as the TS `join` there would have.
fn host_separators(value: &Value) -> Value {
    match value {
        Value::String(s) if cfg!(windows) => match s.strip_prefix("<HOME>/") {
            Some(rest) => Value::String(format!("<HOME>\\{}", rest.replace('/', "\\"))),
            None => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(host_separators).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), host_separators(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The oracle's `createUuidNamer`: the n-th id a case asks for is `<UUID-n>`.
fn uuid_namer() -> impl Fn() -> String {
    let next = Mutex::new(0u32);
    move || {
        let mut n = next.lock().unwrap();
        *n += 1;
        format!("<UUID-{n}>")
    }
}

/// `Scripted`'s depot runner, plus what the oracle's scripted jobs did: each call is recorded in the
/// oracle's `JobRecord` shape, and a completed `install` / `select_files` job writes its depot's files
/// (only the selected ones for `select_files`) under the job's install root.
struct RedistJobs {
    inner: Arc<Scripted>,
    run: Mutex<u64>,
    jobs: Arc<Mutex<Vec<Value>>>,
    /// Every job's start and end as `<run>:<channel>[:<mode>]:start|end`, in the order they happened
    /// (shared between the calls of a threaded replay).
    timeline: Arc<Mutex<Vec<String>>>,
    /// Called as a job is about to run, with its run, channel and mode: a threaded replay parks a call
    /// here to force the interleaving it wants to observe.
    gate: Option<Gate>,
}

type Gate = Box<dyn Fn(u64, &str, &str) + Send + Sync>;

impl RedistJobs {
    fn new(inner: Arc<Scripted>) -> Arc<RedistJobs> {
        RedistJobs::threaded(
            inner,
            1,
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(Mutex::new(Vec::new())),
            None,
        )
    }

    /// One call of a threaded replay: its run number, and the job record and timeline both calls share.
    fn threaded(
        inner: Arc<Scripted>,
        run: u64,
        jobs: Arc<Mutex<Vec<Value>>>,
        timeline: Arc<Mutex<Vec<String>>>,
        gate: Option<Gate>,
    ) -> Arc<RedistJobs> {
        Arc::new(RedistJobs {
            inner,
            run: Mutex::new(run),
            jobs,
            timeline,
            gate,
        })
    }

    fn take_jobs(&self) -> Vec<Value> {
        std::mem::take(&mut *self.jobs.lock().unwrap())
    }
}

/// Polls `cond` until it holds. False when it did not within ten seconds (a hung replay is a problem,
/// not a hang).
fn wait_until(cond: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

impl JobRunner for RedistJobs {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        let depot_id = request["depots"][0]["depotId"].clone();
        let mut record =
            json!({ "run": *self.run.lock().unwrap(), "channel": op, "depotId": depot_id });
        if op == "depot_job_run" {
            record["mode"] = request["mode"].clone();
            if request["selectPaths"].is_array() {
                record["selectPaths"] = request["selectPaths"].clone();
            }
        }
        let run = *self.run.lock().unwrap();
        let mode = request["mode"].as_str().unwrap_or_default().to_string();
        let mark = format!(
            "{run}:{op}{}",
            if mode.is_empty() {
                String::new()
            } else {
                format!(":{mode}")
            }
        );
        self.jobs.lock().unwrap().push(record);
        if let Some(gate) = &self.gate {
            gate(run, op, &mode);
        }
        self.timeline.lock().unwrap().push(format!("{mark}:start"));
        let reply = JobRunner::run(&*self.inner, op, request, host);
        self.timeline.lock().unwrap().push(format!("{mark}:end"));
        let reply = reply?;
        let completed = reply["status"] == "completed";
        if op == "depot_job_run" && completed && request["mode"] != "verify_only" {
            let root = PathBuf::from(request["installRoot"].as_str().unwrap_or_default());
            let wanted: Option<Vec<&str>> = request["selectPaths"]
                .as_array()
                .map(|p| p.iter().filter_map(Value::as_str).collect());
            for (filename, content) in depot_files(depot_id.as_str().unwrap_or_default()) {
                if wanted.as_ref().is_some_and(|w| !w.contains(&filename)) {
                    continue;
                }
                let target = filename.split('\\').fold(root.clone(), |p, s| p.join(s));
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::write(&target, content).unwrap();
            }
        }
        Ok(reply)
    }

    fn cancel(&self, job_id: &str) -> bool {
        JobRunner::cancel(&*self.inner, job_id)
    }
}

/// Every file under `root`, as `<HOME>`-spelled paths.
fn files_under(home: &FakeHome) -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut BTreeSet<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path);
            }
        }
    }
    let mut paths = BTreeSet::new();
    walk(home.path(), &mut paths);
    paths
        .into_iter()
        .map(|p| home.normalise(&json!(p.to_string_lossy())))
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn sorted_strings(values: Vec<Value>) -> Vec<String> {
    let mut out: Vec<String> = values
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    out.sort();
    out
}

fn cache_dir(case: &Case, home: &FakeHome) -> PathBuf {
    let text = case
        .seed_config()
        .and_then(|c| c["cacheSteamappsDir"].as_str())
        .unwrap_or_default();
    PathBuf::from(home.expand_text(text))
}

fn read_index_file(cache: &Path) -> Value {
    fs::read_to_string(cache.join(SHARED_REDIST_INDEX_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn compare(problems: &mut Vec<String>, what: &str, recorded: &Value, rust: &Value) {
    if recorded != rust {
        problems.push(format!(
            "{what} differs\n    recorded {recorded}\n    rust     {rust}"
        ));
    }
}

/// One `downloadSharedRedistDepots` call over `scripted` with `jobs` as its depot runner.
fn call(
    case: &Case,
    home: &FakeHome,
    scripted: &Arc<Scripted>,
    jobs: &Arc<RedistJobs>,
    input: &Value,
    new_id: &dyn Fn() -> String,
) -> (Value, Vec<String>) {
    let mut ctx = build_ctx(case, scripted, home);
    ctx.jobs = jobs.clone();
    let args = RedistArgs {
        game_app_id: input["gameAppId"].as_str().unwrap_or_default().to_string(),
        cache_steamapps_dir: cache_dir(case, home),
        opt_in_depot_ids: input["optInDepotIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        allow_logon: input["allowLogon"] == json!(true),
    };
    let cancel = CancelToken::new();
    if input["aborted"] == json!(true) {
        cancel.cancel();
    }
    let components = Mutex::new(Vec::new());
    let on_component = |label: &str| components.lock().unwrap().push(label.to_string());
    let result = match download_shared_redist_with(&ctx, &args, &cancel, new_id, &on_component) {
        Ok(v) => v,
        Err(e) => e.to_value(),
    };
    (home.normalise(&result), components.into_inner().unwrap())
}

/// What the Rust answers for `case`'s recorded result: the recording itself, or for a [`DELTAS`] case
/// the recording with the documented change applied.
///
/// - Two installscripts and an installscript that does not parse: the depots the recording lists under
///   `skipped` are listed under `failed` instead (a manifest-shaped problem is retried next launch).
///   An unsafe installscript path stays `skipped` and is not a delta.
/// - An abort: the recording threw `DepotPlanAbortedError`; the Rust answers status `aborted` with no
///   depots and nothing skipped, and every declared depot known at the abort under `failed`. The abort
///   recorded here lands before the game's appinfo read (the recording holds no product-info read), so
///   no depot is known yet.
fn expected_result(case: &Case, step: &Step) -> Value {
    let recorded = &step.result()["result"];
    if !DELTAS.contains(&case.id.as_str()) {
        return recorded.clone();
    }
    if recorded["threw"] == json!("DepotPlanAbortedError") {
        let read_appinfo = step
            .rust()
            .iter()
            .any(|e| e["channel"] == json!("steamcm_product_info"));
        assert!(
            !read_appinfo,
            "{}: the abort is after an appinfo read",
            case.id
        );
        return json!({ "status": "aborted", "depots": [], "failed": [], "skipped": [] });
    }
    let mut failed = recorded["failed"].as_array().cloned().unwrap_or_default();
    failed.extend(recorded["skipped"].as_array().cloned().unwrap_or_default());
    let mut out = recorded.clone();
    out["failed"] = json!(failed);
    out["skipped"] = json!([]);
    out
}

fn replay_download(case: &Case, step: &Step) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let jobs = RedistJobs::new(scripted.clone());
    let cache = cache_dir(case, &home);
    let before = files_under(&home);
    let mut problems = Vec::new();

    scripted.begin(step);
    let (result, components) = call(case, &home, &scripted, &jobs, step.input(), &uuid_namer());
    let recorded = step.result();
    compare(
        &mut problems,
        "result",
        &expected_result(case, step),
        &result,
    );
    compare(
        &mut problems,
        "components",
        &recorded["components"],
        &json!(components),
    );
    compare(
        &mut problems,
        "jobs",
        &recorded["jobs"],
        &json!(jobs.take_jobs()),
    );
    compare(
        &mut problems,
        "index",
        &recorded["index"],
        &read_index_file(&cache),
    );
    let after = files_under(&home);
    compare(
        &mut problems,
        "files.created",
        &json!(sorted_strings(step.files_created())),
        &json!(after.difference(&before).collect::<Vec<_>>()),
    );
    compare(
        &mut problems,
        "files.removed",
        &json!(sorted_strings(step.files_removed())),
        &json!(before.difference(&after).collect::<Vec<_>>()),
    );
    if let Err(p) = scripted.finish() {
        problems.extend(p);
    }
    problems
}

/// The recorded calls of a `downloadConcurrent` step split into its two calls, each call's CM reads
/// on its own lease, and each call's job ids in the order it asked for them.
///
/// 95.1-04 (SC1): the TS ran the two calls concurrently and serialised the locked section of a depot
/// with its in-process FIFO lock; the second call's jobs waited for the first's. The Rust op now takes
/// the same lock (`redist_locks`, depot then index), and [`replay_concurrent`] runs the two calls on
/// two threads. The recording interleaves the calls' CM reads and sends them all on the latest lease
/// (a session-shim artefact), so each read is given back to its call: the n-th identical read belongs
/// to call n, a depot call to the run its `jobs` record names, a release to the call whose lease it
/// names, and each call's reads go out on that call's own lease.
fn split_concurrent(step: &Step) -> Vec<(Vec<Value>, Vec<String>)> {
    let jobs = step.result()["jobs"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut runs: Vec<Vec<Value>> = vec![Vec::new(), Vec::new()];
    let mut leases = [0u64; 2];
    let mut acquires = 0usize;
    let mut depot_calls = 0usize;
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for entry in step.rust() {
        let channel = entry["channel"].as_str().unwrap_or_default().to_string();
        let run = match channel.as_str() {
            "steamsvc_session_acquire" | "steamsvc_session_acquire_open" => {
                acquires += 1;
                leases[acquires - 1] = entry["reply"]["leaseId"].as_u64().unwrap_or(0);
                acquires
            }
            "steamcm_session_release" => {
                let lease = entry["args"][0]["leaseId"].as_u64().unwrap_or(0);
                leases.iter().position(|l| *l == lease).map_or(1, |i| i + 1)
            }
            "depot_manifest_summary" | "depot_job_run" => {
                depot_calls += 1;
                jobs[depot_calls - 1]["run"].as_u64().unwrap_or(1) as usize
            }
            _ => {
                let n = seen
                    .entry(format!("{channel}{}", entry["args"]))
                    .or_insert(0);
                *n += 1;
                *n
            }
        };
        runs[run - 1].push(entry);
    }
    runs.into_iter()
        .enumerate()
        .map(|(k, entries)| {
            let mut ids = Vec::new();
            let entries = entries
                .into_iter()
                .map(|mut e| {
                    let channel = e["channel"].as_str().unwrap_or_default().to_string();
                    if channel.starts_with("steamcm_") && channel != "steamcm_session_release" {
                        e["args"][0]["leaseId"] = json!(leases[k]);
                    }
                    if let Some(id) = e["args"][0]["jobId"].as_str() {
                        ids.push(id.strip_prefix("summary-228980-").unwrap_or(id).to_string());
                    }
                    e
                })
                .collect();
            (entries, ids)
        })
        .collect()
}

/// What one thread of [`replay_concurrent`] answers.
struct CallOutcome {
    result: Value,
    components: Vec<String>,
    problems: Vec<String>,
}

/// The two recorded calls on two threads (SC1), each over its own scripted ports and job runner, the
/// calls sharing the profile, the cache and the process-wide lock table. Two parks force the contention
/// the recording holds: call 2 does not ask for its manifest summary until call 1 is inside the depot
/// lock (its first locked job has started), and call 1's full download does not start until call 2 is
/// queued on that lock. What is asserted is the recording: each call's jobs in its own order, the
/// global `depot_job_run` order (call 1's `select_files` and `install`, then call 2's `verify_only`),
/// and that call 2's first locked job started only after call 1's last one had ended. Without the lock
/// call 2 would read the index before call 1 wrote it and run other jobs, so the replay reports it.
fn replay_concurrent(case: &Case, step: &Step) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let cache = cache_dir(case, &home);
    let before = files_under(&home);
    let recorded = step.result();
    let mut problems = Vec::new();

    let depot = recorded["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|j| j["channel"] == "depot_job_run")
        .and_then(|j| j["depotId"].as_str())
        .unwrap_or_default()
        .to_string();
    let jobs_log = Arc::new(Mutex::new(Vec::new()));
    let timeline = Arc::new(Mutex::new(Vec::<String>::new()));
    let calls = split_concurrent(step);

    let outcomes: Vec<CallOutcome> = std::thread::scope(|scope| {
        let handles: Vec<_> = calls
            .into_iter()
            .enumerate()
            .map(|(k, (rust, ids))| {
                let (home, cache, depot) = (&home, &cache, depot.clone());
                let (jobs_log, timeline) = (jobs_log.clone(), timeline.clone());
                scope.spawn(move || {
                    let run = k as u64 + 1;
                    let mut problems = Vec::new();
                    let gate_timeline = timeline.clone();
                    let gate_cache = cache.clone();
                    let gate: Gate = Box::new(move |run, op, mode| {
                        let parked = match (run, op, mode) {
                            // Call 2 asks for its summary once call 1 is in the lock.
                            (2, "depot_manifest_summary", _) => wait_until(|| {
                                gate_timeline
                                    .lock()
                                    .unwrap()
                                    .iter()
                                    .any(|e| e == "1:depot_job_run:select_files:start")
                            }),
                            // Call 1 downloads once call 2 is queued behind it.
                            (1, "depot_job_run", "install") => {
                                wait_until(|| depot_waiters(&gate_cache, &depot) >= 1)
                            }
                            _ => true,
                        };
                        assert!(
                            parked,
                            "run {run} {op} {mode}: the other call never arrived"
                        );
                    });
                    let scripted = Scripted::new(case, home);
                    let jobs =
                        RedistJobs::threaded(scripted.clone(), run, jobs_log, timeline, Some(gate));
                    let run_step = Step {
                        value: json!({
                            "op": "downloadSharedRedistDepots",
                            "input": step.input(),
                            "result": recorded["results"][k],
                            "rust": rust,
                            "emits": [], "bus": [], "opens": [], "spawns": [],
                            "atMs": step.at_ms(),
                        }),
                    };
                    let queue = Mutex::new(std::collections::VecDeque::from(ids));
                    let new_id = || queue.lock().unwrap().pop_front().unwrap_or_default();
                    scripted.begin(&run_step);
                    let (result, components) =
                        call(case, home, &scripted, &jobs, step.input(), &new_id);
                    if let Err(p) = scripted.finish() {
                        problems.extend(p.into_iter().map(|p| format!("call {run}: {p}")));
                    }
                    CallOutcome {
                        result,
                        components,
                        problems,
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a replay thread panicked"))
            .collect()
    });

    for (k, outcome) in outcomes.into_iter().enumerate() {
        let at = format!("call {}", k + 1);
        compare(
            &mut problems,
            &format!("{at} result"),
            &recorded["results"][k],
            &outcome.result,
        );
        compare(
            &mut problems,
            &format!("{at} components"),
            &recorded["components"][k],
            &json!(outcome.components),
        );
        problems.extend(outcome.problems);
    }

    // Each call's jobs, in that call's own order.
    let ran = jobs_log.lock().unwrap().clone();
    let of_run = |jobs: &[Value], run: u64| -> Vec<Value> {
        jobs.iter()
            .filter(|j| j["run"] == json!(run))
            .cloned()
            .collect()
    };
    let want: Vec<Value> = recorded["jobs"].as_array().cloned().unwrap_or_default();
    for run in [1, 2] {
        compare(
            &mut problems,
            &format!("call {run} jobs"),
            &json!(of_run(&want, run)),
            &json!(of_run(&ran, run)),
        );
    }
    // The locked section's global order: the recorded `depot_job_run` order.
    let locked = |jobs: &[Value]| -> Vec<Value> {
        jobs.iter()
            .filter(|j| j["channel"] == "depot_job_run")
            .cloned()
            .collect()
    };
    compare(
        &mut problems,
        "depot_job_run order",
        &json!(locked(&want)),
        &json!(locked(&ran)),
    );
    // Call 2's first locked job starts only after call 1's last one has ended.
    let timeline = timeline.lock().unwrap().clone();
    let last_end_1 = timeline
        .iter()
        .rposition(|e| e.starts_with("1:depot_job_run:") && e.ends_with(":end"));
    let first_start_2 = timeline
        .iter()
        .position(|e| e.starts_with("2:depot_job_run:") && e.ends_with(":start"));
    match (last_end_1, first_start_2) {
        (Some(end), Some(start)) if end < start => {}
        other => problems.push(format!(
            "call 2's first locked job did not wait for call 1's last ({other:?} in {timeline:?})"
        )),
    }

    compare(
        &mut problems,
        "index",
        &recorded["index"],
        &read_index_file(&cache),
    );
    let after = files_under(&home);
    compare(
        &mut problems,
        "files.created",
        &json!(sorted_strings(step.files_created())),
        &json!(after.difference(&before).collect::<Vec<_>>()),
    );
    problems
}

/// `readInstallScript` over a seeded file: a real `gamelib-steamfiles` parse.
fn replay_read(case: &Case, step: &Step) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let path = home.expand(step.input())["path"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let got = read_installscript(Path::new(&path))
        .map(|entries| serde_json::to_value(entries).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    let mut problems = Vec::new();
    compare(&mut problems, "result", step.result(), &got);
    problems
}

/// `classifySharedRedist` over one recorded vector.
fn replay_classify(step: &Step) -> Vec<String> {
    let input = step.input();
    let entries: Option<Vec<InstallScriptEntry>> =
        match serde_json::from_value(input["entries"].clone()) {
            Ok(entries) => entries,
            Err(e) => return vec![format!("vector {}: entries: {e}", input["vector"])],
        };
    let got = classify_shared_redist(
        input["scriptPath"].as_str().unwrap_or_default(),
        entries.as_deref(),
    );
    let mut problems = Vec::new();
    compare(
        &mut problems,
        &format!("vector {}", input["vector"]),
        step.result(),
        &serde_json::to_value(got).unwrap_or(Value::Null),
    );
    problems
}

fn replay(case: &Case) -> Vec<String> {
    let case = Case {
        id: case.id.clone(),
        value: host_separators(&case.value),
    };
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let got = match step.op() {
            "downloadSharedRedistDepots" => replay_download(&case, step),
            "downloadConcurrent" => replay_concurrent(&case, step),
            "readInstallScript" => replay_read(&case, step),
            "classifySharedRedist" => replay_classify(step),
            other => vec![format!("unknown op {other}")],
        };
        problems.extend(
            got.into_iter()
                .map(|p| format!("step {i} {}: {p}", step.op())),
        );
    }
    problems
}

/// The tracer: the declared-ids ok case, with its two index writes.
#[test]
fn the_declared_ids_ok_case_downloads_and_indexes_as_the_typescript_did() {
    let (cases, _) = load_family("redist").expect("golden/redist loads");
    let case = cases
        .iter()
        .find(|c| c.id == "redist--ok-declared-directx-vcredist")
        .expect("the ok case is recorded");
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every case: offline, none, the policy skips, each `failed` path, the abort, the index cases, the
/// two calls for one cache, the installscript read and the 24 classifier vectors.
#[test]
fn every_redist_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("redist").expect("golden/redist loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("redist", cases.len(), manifest.floor);
}

/// `redist/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason that
/// names 95.1-04, and none of the unsafe-path case (it stays `skipped`).
#[test]
fn the_documented_redist_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(GOLDEN_ROOT)
        .join("redist")
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("redist/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    assert!(!named.contains(&"redist--skip-unsafe-installscript-path"));
    for (case, reason) in deltas {
        assert!(
            reason
                .as_str()
                .is_some_and(|r| r.len() > 80 && r.contains("95.1-04")),
            "{case}: a delta carries its reason"
        );
    }
}
