//! The Rust replay of `golden/extra` (91-10 recorded 27 cases from the real `LegendaryGame.getExtraInfo` and
//! `LegendaryLibraryManager.getGameOverride` and `getGameSdl` over seeded legendary config trees and recorded HTTP
//! exchanges, D-13).
//!
//! A case names a seed, `golden/extra/seed/<seed>/` (a synthetic legendary config tree), an input (the language in the
//! config store, whether the app is online, a cache entry to plant first) and the one call to make. The replay copies
//! the seed under a disposable profile, builds a context over it whose engine `Fetch` is `gamelib_engine::fetch::Replay`
//! over `recorded/extra/<case>/` (so a request the recording lacks fails, and no socket is ever opened), loads the
//! account's titles as the TS harness did and runs the call through `dispatch_sync`. Per case it compares what the TS
//! recorded: the call's result (or that it threw), every request (method, URL, body and headers, the GameLib
//! User-Agent's version put where the golden has `<VERSION>`), the log lines, the cache stores' writes and the library
//! state, and the other facets (runner calls, Rust invocations, store writes and renderer messages) are empty.
//!
//! `golden/extra/deltas.json` names the one difference (Prohibition 1): where the TS logged, or threw, an axios or
//! JavaScript error object, Rust logs the same prefix and a fixed failure CATEGORY in place of the error text and the op
//! answers `<op>:failed`. The replay maps each golden error text to its category, so the delta is proved sound and the
//! category is compared rather than skipped.
//!
//! The count constant below equals the cases on disk and the committed manifest, so editing the JSON alone cannot lower
//! the bar, and each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress, Replay,
};
use gamelib_info::cache_view::CacheView;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::library;
use gamelib_legendary::stores;
use gamelib_legendary::testing::{
    fixtures_root, golden_cases, golden_dir, manifest_of, state_snapshot,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

const SLICE: &str = "extra";
/// The cases the committed `MANIFEST.json` counts (the TS oracle holds the same constant).
const EXTRA_FLOOR: usize = 27;
/// The app version the capture recorded in the GameLib User-Agent (`GameLib/0.11.0 (+...)`), put where the golden has
/// `<VERSION>`.
const VERSION: &str = "0.11.0";
/// The capture title of the live tracer case (a `getExtraInfo` over its recorded live exchanges).
const TRACER: &str = "extra--getExtraInfo--live-slug-mapping-found-and-the-api-answers";

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Level, Prefix, String)>>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap()
            .push((level, prefix, msg.to_string()));
    }
}

/// The recorded exchanges as the engine `Fetch`, remembering each request it was asked for as the golden lists it.
struct Recording {
    inner: Replay,
    seen: Mutex<Vec<Value>>,
}

impl Fetch for Recording {
    fn get(&self, req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        let headers: serde_json::Map<String, Value> = req
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        let mut entry = json!({
            "method": req.method.as_str(),
            "url": req.url,
            "headers": headers,
        });
        if let Some(body) = &req.body {
            entry["body"] = json!(String::from_utf8_lossy(body));
        }
        self.seen.lock().unwrap().push(entry);
        self.inner.get(req)
    }

    fn download<'a>(
        &'a self,
        req: FetchRequest,
        dest: &'a Path,
        progress: &'a (dyn Fn(Progress) + Send + Sync),
        cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        self.inner.download(req, dest, progress, cancel)
    }
}

fn launch_ctx(
    root: &Path,
    recorder: Arc<Recorder>,
    fetch: Arc<dyn Fetch>,
    online: bool,
) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(gamelib_store::host::StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_fetch(fetch)
        .with_online(online)
        .with_app_version(VERSION),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(gamelib_store::host::StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

struct Rig {
    _home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    fetch: Arc<Recording>,
}

/// A rig over the case's seed, language, online flag and planted cache entry, serving the case's recorded exchanges.
fn build_rig(id: &str, golden: &Value) -> Rig {
    let input = &golden["input"];
    let home = FakeHome::new("legendary-extra-");
    let root = home.root().to_path_buf();
    let recorded = fixtures_root().join("recorded").join(SLICE).join(id);
    let fetch = Arc::new(Recording {
        inner: Replay::from_case(&recorded).unwrap_or_else(|e| panic!("{id}: {e}")),
        seen: Mutex::new(Vec::new()),
    });
    let recorder = Arc::new(Recorder::default());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    if let Some(seed) = golden["seed"].as_str() {
        copy_tree(
            &golden_dir(SLICE).join("seed").join(seed),
            &paths.config_dir,
        );
    }
    // The language lives in the global config store.
    if let Some(language) = input["language"].as_str() {
        let store = root.join("userData").join("store");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(
            store.join("config.json"),
            json!({ "language": language }).to_string(),
        )
        .unwrap();
    }
    let launch = launch_ctx(
        &root,
        recorder.clone(),
        fetch.clone(),
        input["online"].as_bool().expect("an online flag"),
    );
    let ctx = LegendaryCtx::new(launch, paths, Platform::Mac, false);
    // What the TS harness did before the call: `loadGamesInAccount`.
    library::load_games_in_account(&ctx);
    // A cache entry planted first, as the harness wrote it.
    if let Some(cached) = input.get("cached").filter(|c| !c.is_null()) {
        let key = cached["key"].as_str().expect("a cache key");
        let value = Json::from(cached["value"].clone());
        match cached["store"].as_str() {
            Some("gameinfo") => stores::set_game_info(&ctx, key, value).unwrap(),
            Some("override") => stores::set_games_override(&ctx, value).unwrap(),
            other => panic!("a cache store this replay does not know: {other:?}"),
        }
    }
    Rig {
        _home: home,
        root,
        ctx,
        recorder,
        fetch,
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

// ---------------------------------------------------------------------------------------------------------
// The call a case makes, and the fixed-text delta
// ---------------------------------------------------------------------------------------------------------

/// The op and arguments of the golden's call label (`getExtraInfo(<app>)`, `getGameOverride()`, `getGameSdl(<app>)`).
fn parse_label(label: &str) -> Result<(&'static str, Vec<Value>), String> {
    let (name, rest) = label
        .split_once('(')
        .ok_or_else(|| format!("no arguments in {label:?}"))?;
    let inner = rest
        .strip_suffix(')')
        .ok_or_else(|| format!("no closing bracket in {label:?}"))?;
    match name {
        "getExtraInfo" => Ok(("legendary_extra_info", vec![json!({ "appName": inner })])),
        "getGameOverride" if inner.is_empty() => Ok(("legendary_game_override", vec![])),
        "getGameSdl" => Ok(("legendary_game_sdl", vec![json!({ "appName": inner })])),
        other => Err(format!("a call this replay does not know: {other}")),
    }
}

/// The fixed category a golden error text maps to (the `legendary-log-fixed-text` delta): an axios error is the
/// engine's fetch category, a `TypeError` is `unexpected-shape`. Any other text is not a JavaScript error, so the
/// delta would not apply to it.
fn category_of(error: &str) -> Result<String, String> {
    if let Some(rest) = error.strip_prefix("AxiosError: Request failed with status code ") {
        let status: u16 = rest
            .parse()
            .map_err(|_| format!("no status in {error:?}"))?;
        return Ok(format!("status({status})"));
    }
    if error.starts_with("AxiosError: ") {
        return Ok("network".to_string());
    }
    if error.starts_with("TypeError: ") {
        return Ok("unexpected-shape".to_string());
    }
    Err(format!("not a JavaScript error text: {error:?}"))
}

/// The line Rust logs for one golden log line: where the TS ended the line with an error object, that error is its
/// category; every other line is the same.
fn fixed_line(text: &str) -> Result<String, String> {
    for prefix in [
        "Failed to get info from Epic API: ",
        "Error fetching Legendary API: ",
    ] {
        if let Some(error) = text.strip_prefix(prefix) {
            return Ok(format!("{prefix}{}", category_of(error)?));
        }
    }
    if let Some(rest) = text.strip_prefix("Error fetching Selective Download data for ") {
        let (app, error) = rest
            .split_once(' ')
            .ok_or_else(|| format!("no error in {text:?}"))?;
        return Ok(format!(
            "Error fetching Selective Download data for {app} {}",
            category_of(error)?
        ));
    }
    if text.starts_with("AxiosError: ") || text.starts_with("TypeError: ") {
        return category_of(text);
    }
    Ok(text.to_string())
}

/// The stores' entries as `(store file name, key)` to value, the timestamps left out.
fn cache_entries(ctx: &LegendaryCtx) -> BTreeMap<(String, String), Value> {
    let engine = &ctx.launch.engine;
    let mut out = BTreeMap::new();
    for params in [stores::GAME_INFO, stores::GAMES_OVERRIDE] {
        let view = CacheView::open(
            &engine.host,
            &engine.paths.user_data,
            params,
            engine.clock.clone(),
        )
        .expect("the cache opens");
        for (key, value) in view.entries() {
            out.insert((params.store.to_string(), key), value.to_value());
        }
    }
    out
}

/// A request as the golden lists it, with the version put in and the header names lowercased.
fn normal_request(request: &Value) -> Value {
    let headers: BTreeMap<String, String> = request["headers"]
        .as_object()
        .map(|h| {
            h.iter()
                .map(|(k, v)| {
                    (
                        k.to_ascii_lowercase(),
                        v.as_str().unwrap_or("").replace("<VERSION>", VERSION),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "method": request["method"],
        "url": request["url"],
        "headers": headers,
        "body": request.get("body").cloned().unwrap_or(Value::Null),
    })
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, golden: &Value) -> Result<(), String> {
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 14] = [
        "case",
        "fn",
        "seed",
        "input",
        "meta",
        "calls",
        "runnerCalls",
        "rustInvocations",
        "storeWrites",
        "frontend",
        "logs",
        "state",
        "requests",
        "cacheWrites",
    ];
    for key in golden
        .as_object()
        .ok_or("the case is not an object")?
        .keys()
    {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }
    // Nothing but HTTP, logs and the two caches is a facet of this slice.
    for facet in ["runnerCalls", "rustInvocations", "storeWrites", "frontend"] {
        check(golden[facet].as_array().is_some_and(Vec::is_empty), || {
            format!("the golden's {facet} is not empty")
        })?;
    }

    let rig = build_rig(id, golden);
    let calls = golden["calls"].as_array().ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay makes one", calls.len())
    })?;
    let call = &calls[0];
    let (op, args) = parse_label(call["call"].as_str().ok_or("a call label")?)?;
    let answer = dispatch_sync(op, &args, &rig.ctx);
    if let Some(threw) = call.get("threw") {
        // The TS threw an axios or JavaScript error; Rust answers a fixed error (the delta).
        category_of(threw.as_str().ok_or("a thrown text")?)?;
        check(answer == Err(format!("{op}:failed")), || {
            format!("the call answered {answer:?}, the TS threw {threw}")
        })?;
    } else {
        // A call with no result is the TS's `undefined`.
        let want = call.get("result").cloned().unwrap_or(Value::Null);
        check(answer == Ok(want.clone()), || {
            format!("the call answered {answer:?}, golden {want}")
        })?;
    }

    // Every request, in order: method, URL, body and headers.
    let want_requests: Vec<Value> = golden["requests"]
        .as_array()
        .ok_or("no requests")?
        .iter()
        .map(normal_request)
        .collect();
    let got_requests: Vec<Value> = rig
        .fetch
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(normal_request)
        .collect();
    check(want_requests == got_requests, || {
        format!("requests differ.\nRust:   {got_requests:?}\ngolden: {want_requests:?}")
    })?;
    // No request the recording lacks, and none it holds that Rust did not make.
    rig.fetch.inner.finish()?;

    // The log lines, in order, with the delta applied; none names a path or a URL (Prohibition 1).
    let want_logs = golden["logs"].as_array().ok_or("no logs")?;
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, golden has {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    let root_text = rig.root.to_string_lossy().into_owned();
    for (want, (level, prefix, text)) in want_logs.iter().zip(&got_logs) {
        let want_text = fixed_line(want["text"].as_str().ok_or("a log's text")?)?;
        check(
            want["level"] == level_name(*level)
                && want["prefix"].as_str().unwrap_or("") == prefix.as_str()
                && *text == want_text,
            || format!("log {text:?} at {level:?} ({prefix:?}), golden {want_text:?}"),
        )?;
        check(
            !text.contains(&root_text) && !text.contains("://") && !text.contains("graphql"),
            || format!("a log line names a path or a URL: {text:?}"),
        )?;
    }

    // The cache stores: what the case wrote (and the planted entry, unless the call replaced it).
    let mut want_cache: BTreeMap<(String, String), Value> = BTreeMap::new();
    if let Some(cached) = golden["input"].get("cached").filter(|c| !c.is_null()) {
        let store = match cached["store"].as_str() {
            Some("gameinfo") => "legendary_gameinfo",
            _ => "legendary_games_override",
        };
        want_cache.insert(
            (
                store.to_string(),
                cached["key"].as_str().unwrap_or("").to_string(),
            ),
            cached["value"].clone(),
        );
    }
    for write in golden["cacheWrites"].as_array().ok_or("no cacheWrites")? {
        want_cache.insert(
            (
                write["store"].as_str().ok_or("a store")?.to_string(),
                write["key"].as_str().ok_or("a key")?.to_string(),
            ),
            write["value"].clone(),
        );
    }
    let got_cache = cache_entries(&rig.ctx);
    check(got_cache == want_cache, || {
        format!("the cache stores differ.\nRust:   {got_cache:?}\ngolden: {want_cache:?}")
    })?;

    // The library state (the title is loaded on demand by the extra-info call).
    let got_state = state_snapshot(&rig.ctx).to_value();
    check(got_state == golden["state"], || {
        format!(
            "state differs.\nRust:   {got_state}\ngolden: {}",
            golden["state"]
        )
    })?;
    Ok(())
}

/// Every case of the slice (`deltas.json` and `seed` are not cases).
fn extra_cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(name, _)| name.starts_with("extra--"))
        .collect()
}

fn golden_named(id: &str) -> Value {
    extra_cases()
        .into_iter()
        .find(|(name, _)| name == id)
        .unwrap_or_else(|| panic!("no case {id}"))
        .1
}

#[test]
fn the_tracer_extra_info_over_its_recorded_live_exchanges_equals_its_golden() {
    let golden = golden_named(TRACER);
    replay_case(TRACER, &golden).unwrap_or_else(|e| panic!("{TRACER}: {e}"));

    // Beyond equality: two requests, in the recorded order, and the store written once under the namespace.
    let rig = build_rig(TRACER, &golden);
    let answer = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": "Fortnite" })],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        answer["storeUrl"],
        "https://www.epicgames.com/store/product/fortnite"
    );
    let seen = rig.fetch.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0]["method"], "POST");
    assert_eq!(seen[1]["method"], "GET");
    let cache = cache_entries(&rig.ctx);
    assert_eq!(cache.len(), 1);
    assert_eq!(
        cache.keys().next().unwrap(),
        &("legendary_gameinfo".to_string(), "fn".to_string())
    );
    assert_eq!(cache.values().next().unwrap(), &answer);
    rig.fetch.inner.finish().unwrap();
}

#[test]
fn the_floor_equals_the_manifest() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(floor, EXTRA_FLOOR, "MANIFEST floor");
    assert_eq!(count, EXTRA_FLOOR, "MANIFEST count");
    assert_eq!(extra_cases().len(), EXTRA_FLOOR, "cases on disk");
}

// ---------------------------------------------------------------------------------------------------------
// The comparison can fail (82 D-05)
// ---------------------------------------------------------------------------------------------------------

/// `golden` with the value at `path` (object keys and array indices) replaced, or added when the last key is absent.
fn planted(golden: &Value, path: &[&str], with: Value) -> Value {
    let mut edited = golden.clone();
    let (last, parents) = path.split_last().expect("a path");
    let mut at = &mut edited;
    for step in parents {
        at = match step.parse::<usize>() {
            Ok(index) => at.get_mut(index),
            Err(_) => at.get_mut(*step),
        }
        .unwrap_or_else(|| panic!("no {step} in the golden at {path:?}"));
    }
    match last.parse::<usize>() {
        Ok(index) => *at.get_mut(index).expect("an index of the golden") = with,
        Err(_) => {
            at.as_object_mut()
                .expect("an object of the golden")
                .insert((*last).to_string(), with);
        }
    }
    edited
}

#[test]
fn a_planted_mismatch_in_any_part_of_the_tracer_fails_the_replay() {
    let golden = golden_named(TRACER);
    assert_eq!(replay_case(TRACER, &golden), Ok(()));
    let edits: Vec<(&str, Vec<&str>, Value)> = vec![
        (
            "the answer",
            vec!["calls", "0", "result", "storeUrl"],
            json!("x"),
        ),
        (
            "the answer's requirements",
            vec!["calls", "0", "result", "reqs"],
            json!([]),
        ),
        (
            "a request's method",
            vec!["requests", "0", "method"],
            json!("GET"),
        ),
        (
            "a request's URL",
            vec!["requests", "1", "url"],
            json!("https://store-content.ak.epicgames.com/api/en/content/products/fortnite"),
        ),
        (
            "a request's body",
            vec!["requests", "0", "body"],
            json!("{}"),
        ),
        (
            "a pinned header",
            vec!["requests", "0", "headers", "User-Agent"],
            json!("axios/1.0"),
        ),
        (
            "a request's headers",
            vec!["requests", "1", "headers", "Accept"],
            json!("*/*"),
        ),
        ("a missing request", vec!["requests"], json!([])),
        (
            "a log line",
            vec!["logs", "0", "text"],
            json!("Getting Info from the Epic API"),
        ),
        ("a log level", vec!["logs", "0", "level"], json!("warning")),
        ("a missing log line", vec!["logs"], json!([])),
        ("the store's write", vec!["cacheWrites"], json!([])),
        (
            "the store's key",
            vec!["cacheWrites", "0", "key"],
            json!("other"),
        ),
        (
            "the store's value",
            vec!["cacheWrites", "0", "value", "storeUrl"],
            json!("x"),
        ),
        ("the library state", vec!["state", "allGames"], json!([])),
        ("an extra facet", vec!["runnerCalls"], json!([{}])),
    ];
    for (what, path, with) in edits {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}
