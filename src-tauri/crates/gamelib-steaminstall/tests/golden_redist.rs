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

use gamelib_depot::JobHost;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::JobRunner;
use gamelib_steaminstall::redist::{
    download_shared_redist_with, RedistArgs, SHARED_REDIST_INDEX_FILE,
};
use serde_json::{json, Value};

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
    jobs: Mutex<Vec<Value>>,
}

impl RedistJobs {
    fn new(inner: Arc<Scripted>) -> Arc<RedistJobs> {
        Arc::new(RedistJobs {
            inner,
            run: Mutex::new(1),
            jobs: Mutex::new(Vec::new()),
        })
    }

    fn take_jobs(&self) -> Vec<Value> {
        std::mem::take(&mut *self.jobs.lock().unwrap())
    }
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
        self.jobs.lock().unwrap().push(record);
        let reply = JobRunner::run(&*self.inner, op, request, host)?;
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
    compare(&mut problems, "result", &recorded["result"], &result);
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

fn replay(case: &Case) -> Vec<String> {
    let case = Case {
        id: case.id.clone(),
        value: host_separators(&case.value),
    };
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let got = match step.op() {
            "downloadSharedRedistDepots" => replay_download(&case, step),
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
