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
//! `golden/extra/deltas.json` names the differences. Two cases replay under the rules of
//! `legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment` (91.1-21): the SDL
//! document served as `application/json; charset=utf-8` answers its list (the TS answered `[]` and logged an info line),
//! and a profile with no stored language asks for `en-US` where the TS put an empty segment in the URL (the recorded
//! exchange is served for the `en-US` request, and the request compared is the golden's with the segment put in).
//!
//! The first delta (Prohibition 1): where the TS logged, or threw, an axios or
//! JavaScript error object, Rust logs the same prefix and a fixed failure CATEGORY in place of the error text and the op
//! answers `<op>:failed`. The replay maps each golden error text to its category, so the delta is proved sound and the
//! category is compared rather than skipped.
//!
//! The GraphQL requests replay under the rules of `legendary-extra-info-graphql-query-interpolates-the-namespace-as-text`
//! (91.1-23): the TS pasted the namespace into the query text, the op sends it as the variable `$ns`. The golden's body is
//! put into that shape before it is compared ([`variable_form`]), and the recorded exchange is served for the op's request by
//! putting the TS body back ([`ts_form`]), so the namespace is still compared and a request that differs in anything else fails.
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
    user_agent, DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse,
    Progress, Replay,
};
use gamelib_info::cache_view::{js_date_string, CacheView};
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
/// Where the store-content requests go (`legendary-extra-store-content-sends-the-gamelib-agent`).
const STORE_CONTENT_HOST: &str = "https://store-content.ak.epicgames.com/";
/// The SDL document served as `application/json; charset=utf-8`: the TS answered `[]` (it compared the whole header), the op
/// answers the list its body holds (`legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment`).
const CHARSET_CASE: &str = "extra--getGameSdl--json-with-a-charset-is-not-application-json";
/// The entry of that body, `{"a":{"name":"A","description":"a","tags":[]}}`.
fn charset_answer() -> Value {
    json!([{ "name": "A", "description": "a", "tags": [] }])
}
/// The profile with no stored language: the TS asked `.../api//content/...`, the op asks for `en-US` (the same todo).
const NO_LANGUAGE_CASE: &str =
    "extra--getExtraInfo--no-language-configured-leaves-an-empty-path-segment";
const EMPTY_SEGMENT: &str = "/api//content/";
const EN_US_SEGMENT: &str = "/api/en-US/content/";
/// The delta of the namespace (`legendary-extra-info-graphql-query-interpolates-the-namespace-as-text`): the operation line the
/// op's queries open with, where the TS text opened with a bare `{`.
const VARIABLE_HEAD: &str = "query ($ns: String!) {";
const GRAPHQL_URL: &str = "https://launcher.store.epicgames.com/graphql";

/// The TS body of a GraphQL request (`{"query": "<text with "<ns>" pasted in>"}`) in the op's shape: the namespace put back as
/// the variable `$ns` and sent in `variables`. `None` for a body that is not one of the two TS queries.
fn variable_form(ts_body: &str) -> Option<String> {
    let body: Value = serde_json::from_str(ts_body).ok()?;
    let query = body["query"].as_str()?;
    let rest = query.strip_prefix('{')?;
    let namespace = ["namespace: \"", "sandboxId: \""]
        .iter()
        .find_map(|marker| {
            let from = query.find(marker)? + marker.len();
            Some(query[from..].split('"').next()?.to_string())
        })?;
    let rest = rest.replacen(&format!("\"{namespace}\""), "$ns", 1);
    Some(
        json!({ "query": format!("{VARIABLE_HEAD}{rest}"), "variables": { "ns": namespace } })
            .to_string(),
    )
}

/// The op's GraphQL body in the TS shape, the inverse of [`variable_form`]: the recorded exchange is pinned to the TS body byte
/// for byte, so the replay serves it for the op's request through this.
fn ts_form(op_body: &str) -> Option<String> {
    let body: Value = serde_json::from_str(op_body).ok()?;
    let namespace = body["variables"]["ns"].as_str()?;
    let rest = body["query"].as_str()?.strip_prefix(VARIABLE_HEAD)?;
    let query = format!("{{{}", rest.replacen("$ns", &format!("\"{namespace}\""), 1));
    Some(json!({ "query": query }).to_string())
}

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
    /// `(asked, recorded)`: a request whose URL holds `asked` is served the exchange recorded under `recorded` in its
    /// place (the `en-US` rule: the TS recorded the empty language segment).
    serves_as: Option<(&'static str, &'static str)>,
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
        let mut req = req;
        if let Some((asked, recorded)) = self.serves_as {
            req.url = req.url.replace(asked, recorded);
        }
        if req.url.starts_with(STORE_CONTENT_HOST) {
            // The User-Agent delta: the recorded exchange pins the TS request, which carried none.
            req.headers
                .retain(|(name, _)| !name.eq_ignore_ascii_case("user-agent"));
        }
        if req.url == GRAPHQL_URL {
            // The namespace delta: the recorded exchange holds the TS body.
            if let Some(ts) = req
                .body
                .as_deref()
                .and_then(|b| ts_form(&String::from_utf8_lossy(b)))
            {
                req.body = Some(ts.into_bytes());
            }
        }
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

/// A profile with `seed` copied into the legendary config tree, `language` in the config store and a context whose
/// engine serves `fetch`, with the account's titles loaded as the TS harness did (`loadGamesInAccount`).
fn assemble(
    seed: Option<&str>,
    language: Option<&str>,
    online: bool,
    fetch: Arc<dyn Fetch>,
) -> (FakeHome, PathBuf, LegendaryCtx, Arc<Recorder>) {
    let home = FakeHome::new("legendary-extra-");
    let root = home.root().to_path_buf();
    let recorder = Arc::new(Recorder::default());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    if let Some(seed) = seed {
        copy_tree(
            &golden_dir(SLICE).join("seed").join(seed),
            &paths.config_dir,
        );
    }
    // The language lives in the global config store.
    if let Some(language) = language {
        let store = root.join("userData").join("store");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(
            store.join("config.json"),
            json!({ "language": language }).to_string(),
        )
        .unwrap();
    }
    let launch = launch_ctx(&root, recorder.clone(), fetch, online);
    let ctx = LegendaryCtx::new(launch, paths, Platform::Mac, false);
    library::load_games_in_account(&ctx);
    (home, root, ctx, recorder)
}

/// A rig over the case's seed, language, online flag and planted cache entry, serving the case's recorded exchanges.
fn build_rig(id: &str, golden: &Value) -> Rig {
    let input = &golden["input"];
    let recorded = fixtures_root().join("recorded").join(SLICE).join(id);
    let fetch = Arc::new(Recording {
        inner: Replay::from_case(&recorded).unwrap_or_else(|e| panic!("{id}: {e}")),
        seen: Mutex::new(Vec::new()),
        serves_as: (id == NO_LANGUAGE_CASE).then_some((EN_US_SEGMENT, EMPTY_SEGMENT)),
    });
    let (home, root, ctx, recorder) = assemble(
        golden["seed"].as_str(),
        input["language"].as_str(),
        input["online"].as_bool().expect("an online flag"),
        fetch.clone(),
    );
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
        let want = if id == CHARSET_CASE {
            charset_answer()
        } else {
            call.get("result").cloned().unwrap_or(Value::Null)
        };
        check(answer == Ok(want.clone()), || {
            format!("the call answered {answer:?}, golden {want}")
        })?;
    }

    // Every request, in order: method, URL, body and headers.
    let want_requests: Vec<Value> = golden["requests"]
        .as_array()
        .ok_or("no requests")?
        .iter()
        .map(|request| {
            let mut request = normal_request(request);
            if request["url"] == GRAPHQL_URL {
                // The namespace delta: the op sends the namespace as a variable.
                // A body that is not one of the two TS queries stays as it is, and so fails the comparison.
                if let Some(op) = request["body"].as_str().and_then(variable_form) {
                    request["body"] = json!(op);
                }
            }
            if request["url"]
                .as_str()
                .is_some_and(|url| url.starts_with(STORE_CONTENT_HOST))
            {
                // The User-Agent delta: the golden's store-content request carries none, the op's carries the GameLib one.
                request["headers"]["user-agent"] = json!(user_agent(VERSION));
            }
            if id == NO_LANGUAGE_CASE {
                let url = request["url"]
                    .as_str()
                    .unwrap_or("")
                    .replace(EMPTY_SEGMENT, EN_US_SEGMENT);
                request["url"] = json!(url);
            }
            request
        })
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
    let mut want_logs = golden["logs"].as_array().ok_or("no logs")?.clone();
    if id == CHARSET_CASE {
        // The op found the data, so it logs no "No Selective Download data found" line.
        let dropped = want_logs.pop();
        check(
            dropped.is_some_and(|l| {
                l["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("No Selective Download data found"))
            }),
            || "the golden's last line is not the one the op no longer logs".to_string(),
        )?;
    }
    let want_logs = &want_logs;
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

// ---------------------------------------------------------------------------------------------------------
// Every case, and the other branches
// ---------------------------------------------------------------------------------------------------------

#[test]
fn every_extra_case_replays_at_the_floor() {
    let cases = extra_cases();
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(cases.len(), count, "cases on disk against MANIFEST.count");
    assert!(
        cases.len() >= EXTRA_FLOOR,
        "{} cases, the floor is {EXTRA_FLOOR}",
        cases.len()
    );
    let mut failures = Vec::new();
    for (id, golden) in &cases {
        if let Err(error) = replay_case(id, golden) {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // `--show-output` prints this line for the plan's verify.
    println!("golden extra: compared {} floor {EXTRA_FLOOR}", cases.len());
    assert!(floor <= cases.len());
}

/// The corpus holds the three functions, the eighteen extra-info branches the plan names (cache, offline, no namespace,
/// the slug mapping and its fallbacks, the four language renames, the sandbox fallback and its empties) and a
/// failure branch of each of the override and SDL fetches.
#[test]
fn the_corpus_covers_every_op_and_branch() {
    let cases = extra_cases();
    let of = |function: &str| cases.iter().filter(|(_, g)| g["fn"] == function).count();
    assert!(
        of("getExtraInfo") >= 18,
        "{} extra-info cases",
        of("getExtraInfo")
    );
    assert!(
        of("getGameOverride") >= 4,
        "{} override cases",
        of("getGameOverride")
    );
    assert!(of("getGameSdl") >= 5, "{} sdl cases", of("getGameSdl"));
    for language in ["pt-BR", "zh-CN", "es-ES", "/fr/", "api//content"] {
        assert!(
            cases.iter().any(|(_, g)| g["requests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["url"].as_str().unwrap_or("").contains(language))),
            "no case reaches the {language} URL"
        );
    }
    assert!(cases
        .iter()
        .any(|(_, g)| g["calls"][0].get("threw").is_some()));
    assert!(cases
        .iter()
        .any(|(_, g)| g["input"]["online"] == json!(false)));
}

#[test]
fn a_planted_mismatch_in_the_other_branches_fails_the_replay() {
    let edits: Vec<(&str, &str, Vec<&str>, Value)> = vec![
        (
            "extra--getGameOverride--failure-is-rethrown-after-a-warning",
            "the thrown text no longer a JavaScript error",
            vec!["calls", "0", "threw"],
            json!("oops"),
        ),
        (
            "extra--getGameOverride--failure-is-rethrown-after-a-warning",
            "the warning's category",
            vec!["logs", "0", "text"],
            json!("Error fetching Legendary API: TypeError: x"),
        ),
        (
            "extra--getGameOverride--cached-makes-no-request",
            "a cache write the call did not make",
            vec!["cacheWrites"],
            json!([{ "store": "legendary_games_override", "key": "other", "value": {} }]),
        ),
        (
            "extra--getGameOverride--live-fetched-and-stored",
            "the stored overrides",
            vec!["cacheWrites", "0", "value"],
            json!({}),
        ),
        (
            "extra--getGameSdl--synthetic-json-answer-moves-required-to-the-front",
            "the required flag",
            vec!["calls", "0", "result", "0", "required"],
            json!(false),
        ),
        (
            "extra--getGameSdl--json-with-a-charset-is-not-application-json",
            "the request",
            vec!["requests", "0", "url"],
            json!("https://heroic.legendary.gl/v1/sdl/other.json"),
        ),
        (
            "extra--getGameSdl--failure-answers-empty-after-a-warning",
            "the failure category",
            vec!["logs", "0", "text"],
            json!("Error fetching Selective Download data for cafe0000000000000000000000000001 AxiosError: connect ECONNREFUSED x"),
        ),
        (
            "extra--getExtraInfo--every-fetch-failing-answers-the-empty-info",
            "the slug failure's category",
            vec!["logs", "0", "text"],
            json!("TypeError: Cannot read properties of undefined (reading 'x')"),
        ),
        (
            "extra--getExtraInfo--language-es-maps-to-es-ES",
            "the language segment",
            vec!["requests", "1", "url"],
            json!("https://store-content.ak.epicgames.com/api/es/content/products/oracle-quest-slug"),
        ),
        (
            "extra--getExtraInfo--api-without-a-product-home-falls-back-to-the-sandbox-query",
            "the sandbox query's text",
            vec!["requests", "2", "body"],
            json!("{\"query\":\"{}\"}"),
        ),
        (
            "extra--getExtraInfo--offline-answers-the-empty-info-with-no-request",
            "a request that was never made",
            vec!["requests"],
            json!([{ "method": "GET", "url": "https://store-content.ak.epicgames.com/api/en/content/products/x", "headers": {} }]),
        ),
        (
            "extra--getExtraInfo--cached-by-namespace-makes-no-request",
            "the cached answer",
            vec!["calls", "0", "result", "about", "description"],
            json!("other"),
        ),
        (
            "extra--getExtraInfo--no-namespace-answers-the-empty-info",
            "the empty info",
            vec!["calls", "0", "result", "storeUrl"],
            json!("x"),
        ),
    ];
    for (id, what, path, with) in edits {
        let golden = golden_named(id);
        assert_eq!(replay_case(id, &golden), Ok(()), "{id} replays as recorded");
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(id, &edited).is_err(),
            "a planted mismatch in {what} ({id}) was not seen"
        );
    }
}

#[test]
fn deltas_names_the_one_difference() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&String> = deltas.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "legendary-extra-info-graphql-query-interpolates-the-namespace-as-text",
            "legendary-extra-info-requests-time-out",
            "legendary-extra-non-string-slug-is-no-slug",
            "legendary-extra-slug-is-encoded-per-segment",
            "legendary-extra-store-content-sends-the-gamelib-agent",
            "legendary-log-fixed-text",
            "legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment"
        ]
    );
    let graphql = deltas
        .get("legendary-extra-info-graphql-query-interpolates-the-namespace-as-text")
        .and_then(Value::as_str)
        .unwrap();
    assert!(graphql.contains("$ns") && graphql.contains("variables"));
    let sdl = deltas
        .get("legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment")
        .and_then(Value::as_str)
        .unwrap();
    for case in [CHARSET_CASE, NO_LANGUAGE_CASE] {
        let name = case.strip_prefix("extra--").unwrap();
        assert!(sdl.contains(name), "the delta does not name {name}");
    }
    assert!(deltas
        .as_object()
        .unwrap()
        .values()
        .all(|v| v.as_str().is_some_and(|t| t.len() > 80)));
}

/// The namespace delta is sound: each recorded GraphQL body goes to the op's shape and back to the recorded bytes, the op's
/// shape holds the namespace only as the variable, and a golden whose namespace is changed fails the replay (the namespace is
/// compared, not skipped).
#[test]
fn the_namespace_delta_round_trips_and_a_changed_namespace_fails_the_replay() {
    let mut seen = 0;
    for (id, golden) in golden_cases(SLICE) {
        for request in golden["requests"].as_array().into_iter().flatten() {
            if request["url"] != GRAPHQL_URL {
                continue;
            }
            let ts = request["body"].as_str().unwrap();
            let op =
                variable_form(ts).expect("a recorded GraphQL body is one of the two TS queries");
            assert_eq!(
                ts_form(&op).as_deref(),
                Some(ts),
                "{id}: the body does not round trip"
            );
            let op: Value = serde_json::from_str(&op).unwrap();
            let namespace = op["variables"]["ns"].as_str().unwrap();
            assert!(
                !namespace.is_empty() && !op["query"].as_str().unwrap().contains(namespace),
                "{id}"
            );
            seen += 1;
        }
    }
    assert!(seen >= 14, "{seen} recorded GraphQL requests");
    // A hand-made body: the inverse puts a namespace holding a quote back as the TS pasted it, and a body of another shape is none.
    assert_eq!(variable_form("{\"query\":\"nothing\"}"), None);
    assert_eq!(ts_form("{\"query\":\"{ }\"}"), None);
    // The namespace of the tracer's slug request, changed in the golden: the replay sees the difference.
    let golden = golden_named(TRACER);
    assert_eq!(replay_case(TRACER, &golden), Ok(()));
    let mut edited = golden.clone();
    let body = edited["requests"][0]["body"].as_str().unwrap().to_string();
    assert!(body.contains("\\\"fn\\\""), "{body}");
    edited["requests"][0]["body"] = json!(body.replacen("\\\"fn\\\"", "\\\"other\\\"", 1));
    assert!(replay_case(TRACER, &edited).is_err());
}

// ---------------------------------------------------------------------------------------------------------
// Branches the corpus does not record: scripted answers
// ---------------------------------------------------------------------------------------------------------

/// One queued answer: status, headers, body text.
type Answer = (u16, Vec<(String, String)>, String);

/// A `Fetch` that answers from a queue, remembering each request, for answers no recording holds. A request with
/// nothing queued is a network failure.
struct StubFetch {
    answers: Mutex<std::collections::VecDeque<Answer>>,
    seen: Mutex<Vec<Value>>,
}

impl StubFetch {
    fn new(answers: Vec<(u16, &str, &str)>) -> Arc<StubFetch> {
        Arc::new(StubFetch {
            answers: Mutex::new(
                answers
                    .into_iter()
                    .map(|(status, content_type, body)| {
                        let headers = if content_type.is_empty() {
                            Vec::new()
                        } else {
                            vec![("content-type".to_string(), content_type.to_string())]
                        };
                        (status, headers, body.to_string())
                    })
                    .collect(),
            ),
            seen: Mutex::new(Vec::new()),
        })
    }

    fn urls(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["url"].as_str().unwrap().to_string())
            .collect()
    }
}

impl Fetch for StubFetch {
    fn get(&self, req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        self.seen.lock().unwrap().push(json!({
            "url": req.url,
            "method": req.method.as_str(),
            "headers": req
                .headers
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), json!(v)))
                .collect::<serde_json::Map<String, Value>>(),
        }));
        let next = self.answers.lock().unwrap().pop_front();
        Box::pin(async move {
            match next {
                Some((status, headers, body)) => Ok(FetchResponse {
                    status,
                    headers,
                    body: body.into_bytes(),
                }),
                None => Err(FetchError::Network),
            }
        })
    }

    fn download<'a>(
        &'a self,
        _req: FetchRequest,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(Progress) + Send + Sync),
        _cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        Box::pin(async { Err(FetchError::Io) })
    }
}

fn stub_rig(
    answers: Vec<(u16, &str, &str)>,
) -> (FakeHome, LegendaryCtx, Arc<StubFetch>, Arc<Recorder>) {
    let fetch = StubFetch::new(answers);
    let (home, _root, ctx, recorder) = assemble(Some("game-made-up"), None, true, fetch.clone());
    (home, ctx, fetch, recorder)
}

fn lines(recorder: &Recorder) -> Vec<(Level, String)> {
    recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, _, text)| (*level, text.clone()))
        .collect()
}

const APP_NAME: &str = "cafe0000000000000000000000000001";

#[test]
fn an_sdl_document_lists_array_index_keys_first_and_puts_required_first() {
    let doc = r#"{"b":{"name":"B","description":"d","tags":["t"]},
                  "2":{"name":"Two"},"__required":{"name":"Core","description":"c","tags":[""]},
                  "1":{"name":"One"}}"#;
    let (_home, ctx, _fetch, recorder) = stub_rig(vec![(200, "application/json", doc)]);
    let answer = dispatch_sync(
        "legendary_game_sdl",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    )
    .unwrap();
    // JavaScript lists "1" and "2" before "b" and "__required"; the required entry is then moved to the front.
    assert_eq!(
        answer,
        json!([
            { "name": "Core", "description": "c", "tags": [""], "required": true },
            { "name": "One" },
            { "name": "Two" },
            { "name": "B", "description": "d", "tags": ["t"] },
        ])
    );
    assert!(lines(&recorder).is_empty());
}

#[test]
fn sdl_documents_the_ts_threw_on_answer_empty_after_a_fixed_warning() {
    for (content_type, body, why) in [
        ("application/json", "null", "a null document"),
        ("application/json", r#"{"a":null}"#, "a null entry"),
    ] {
        let (_home, ctx, _fetch, recorder) = stub_rig(vec![(200, content_type, body)]);
        let answer = dispatch_sync(
            "legendary_game_sdl",
            &[json!({ "appName": APP_NAME })],
            &ctx,
        );
        assert_eq!(answer, Ok(json!([])), "{why}");
        assert_eq!(
            lines(&recorder),
            vec![(
                Level::Warning,
                format!("Error fetching Selective Download data for {APP_NAME} unexpected-shape")
            )],
            "{why}"
        );
    }
    // A primitive entry has none of the three fields; a document that is a number has no entries.
    let (_home, ctx, _fetch, _recorder) = stub_rig(vec![(200, "application/json", r#"{"a":5}"#)]);
    assert_eq!(
        dispatch_sync(
            "legendary_game_sdl",
            &[json!({ "appName": APP_NAME })],
            &ctx
        ),
        Ok(json!([{}]))
    );
    let (_home, ctx, _fetch, _recorder) = stub_rig(vec![(200, "application/json", "7")]);
    assert_eq!(
        dispatch_sync(
            "legendary_game_sdl",
            &[json!({ "appName": APP_NAME })],
            &ctx
        ),
        Ok(json!([]))
    );
    // No content type at all is not `application/json`.
    let (_home, ctx, _fetch, recorder) = stub_rig(vec![(200, "", "{}")]);
    assert_eq!(
        dispatch_sync(
            "legendary_game_sdl",
            &[json!({ "appName": APP_NAME })],
            &ctx
        ),
        Ok(json!([]))
    );
    assert_eq!(
        lines(&recorder),
        vec![(
            Level::Info,
            format!("No Selective Download data found for {APP_NAME}")
        )]
    );
}

#[test]
fn an_override_answer_is_returned_as_it_is_and_stored_only_when_truthy() {
    // `game_overrides: 0` is answered, not stored.
    let (_home, ctx, _fetch, recorder) =
        stub_rig(vec![(200, "application/json", r#"{"game_overrides":0}"#)]);
    assert_eq!(
        dispatch_sync("legendary_game_override", &[], &ctx),
        Ok(json!(0))
    );
    assert!(cache_entries(&ctx).is_empty());
    assert!(lines(&recorder).is_empty());
    // A document that is `null` is a `TypeError`: warned in fixed text, then an error.
    let (_home, ctx, _fetch, recorder) = stub_rig(vec![(200, "application/json", "null")]);
    assert_eq!(
        dispatch_sync("legendary_game_override", &[], &ctx),
        Err("legendary_game_override:failed".to_string())
    );
    assert_eq!(
        lines(&recorder),
        vec![(
            Level::Warning,
            "Error fetching Legendary API: unexpected-shape".to_string()
        )]
    );
    // A text that is not JSON is axios's string: no `game_overrides` on it, answered as `undefined`.
    let (_home, ctx, _fetch, _recorder) = stub_rig(vec![(200, "text/html", "<html>")]);
    assert_eq!(
        dispatch_sync("legendary_game_override", &[], &ctx),
        Ok(Value::Null)
    );
    assert!(cache_entries(&ctx).is_empty());
}

#[test]
fn extra_info_reads_a_non_array_page_list_and_the_sandbox() {
    let slug_answer = r#"{"data":{"Catalog":{"catalogNs":{"mappings":[
        {"pageType":"other","pageSlug":"no"},{"pageType":"productHome","pageSlug":"oracle-slug"}]}}}}"#;
    // `pages` is an object: it has no `find`, so the API page is a `TypeError`.
    let page_answer = r#"{"pages":{}}"#;
    let sandbox_answer = r#"{"data":{"Product":{"sandbox":{"configuration":[{"configs":{
        "shortDescription":"short","technicalRequirements":{"windows":[{"title":"OS"}]}}}]}}}}"#;
    let (_home, ctx, fetch, recorder) = stub_rig(vec![
        (200, "application/json", slug_answer),
        (200, "application/json", page_answer),
        (200, "application/json", sandbox_answer),
    ]);
    let answer = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    );
    assert_eq!(
        answer,
        Ok(json!({
            "about": { "description": "short", "shortDescription": "" },
            "reqs": [{ "title": "OS" }],
            "storeUrl": "https://www.epicgames.com/store/product/oracle-slug"
        }))
    );
    // None stored is `en-US`, not an empty segment.
    assert_eq!(
        fetch.urls()[1],
        "https://store-content.ak.epicgames.com/api/en-US/content/products/oracle-slug"
    );
    assert_eq!(
        lines(&recorder),
        vec![
            (Level::Info, "Getting Info from Epic API".to_string()),
            (
                Level::Error,
                "Failed to get info from Epic API: unexpected-shape".to_string()
            ),
        ]
    );
    // The answer is stored under the namespace and served from the store without another request.
    let again = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    );
    assert_eq!(again, answer);
    assert_eq!(fetch.urls().len(), 3);
}

/// An answer that is an empty product page for the store-content request and an empty sandbox for the GraphQL one.
const BOTH_EMPTY: &str = r#"{"pages":[],"data":{"Product":{"sandbox":{"configuration":[]}}}}"#;

/// Runs `legendary_extra_info` where the slug query answers `slug_json` as the `pageSlug`, the product page has no
/// `productHome` page and the sandbox has no configuration; the URLs asked and the log lines.
fn extra_info_for_slug(slug_json: &str) -> (Vec<String>, Vec<(Level, String)>) {
    let slug_answer = format!(
        r#"{{"data":{{"Catalog":{{"catalogNs":{{"mappings":[{{"pageType":"productHome","pageSlug":{slug_json}}}]}}}}}}}}"#
    );
    let (_home, ctx, fetch, recorder) = stub_rig(vec![
        (200, "application/json", &slug_answer),
        (200, "application/json", BOTH_EMPTY),
        (200, "application/json", BOTH_EMPTY),
    ]);
    let _ = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    );
    (fetch.urls(), lines(&recorder))
}

const STORE_CONTENT: &str = "https://store-content.ak.epicgames.com/api/en-US/content/products/";

/// D-52a (`legendary-extra-slug-is-encoded-per-segment`): the slug reaches the store-content URL percent-encoded per
/// path segment, an edition slug keeps its slash, and an already-encoded slug is encoded again.
#[test]
fn the_store_content_url_carries_the_slug_encoded_per_path_segment() {
    for (slug, path) in [
        ("my game", "my%20game"),
        ("game/edition", "game/edition"),
        ("a?b#c", "a%3Fb%23c"),
        ("a%20b", "a%2520b"),
        ("caf\u{e9}", "caf%C3%A9"),
    ] {
        let (urls, _) = extra_info_for_slug(&serde_json::to_string(slug).unwrap());
        assert_eq!(urls[1], format!("{STORE_CONTENT}{path}"), "{slug:?}");
    }
}

/// D-52a: a slug with an empty, `.` or `..` segment makes no store-content request, logs once, and the op carries on
/// to the sandbox query as it does for a product page that has no page.
#[test]
fn a_slug_that_would_change_the_url_shape_makes_no_store_content_request() {
    for slug in ["../x", "a//b", ".", "..", "a/./b", "/a", "a/", ""] {
        let (urls, log) = extra_info_for_slug(&serde_json::to_string(slug).unwrap());
        assert!(
            urls.iter().all(|url| !url.contains("store-content")),
            "{slug:?}: {urls:?}"
        );
        assert_eq!(
            urls.len(),
            2,
            "{slug:?}: the slug query and the sandbox query: {urls:?}"
        );
        let refused = log
            .iter()
            .filter(|(level, text)| {
                *level == Level::Error
                    && text == "Failed to get info from Epic API: unexpected-shape"
            })
            .count();
        assert_eq!(refused, 1, "{slug:?}: {log:?}");
    }
}

/// D-52a (`legendary-extra-non-string-slug-is-no-slug`): a `pageSlug` that is not a JSON string (a number, object,
/// array, bool or null) is not printed as its JavaScript text. It counts as no slug: no store-content request, one
/// fixed log line, and the sandbox query answers with the title's own slug in `storeUrl`.
#[test]
fn a_page_slug_that_is_not_text_is_no_slug_and_makes_no_store_content_request() {
    for slug_json in ["42", "{}", "[1]", "[]", "true", "null"] {
        let (urls, log) = extra_info_for_slug(slug_json);
        assert!(
            urls.iter().all(|url| !url.contains("store-content")),
            "{slug_json}: {urls:?}"
        );
        assert_eq!(
            urls.len(),
            2,
            "{slug_json}: the slug query and the sandbox query: {urls:?}"
        );
        let logged = log
            .iter()
            .filter(|(level, text)| *level == Level::Error && text == "unexpected-shape")
            .count();
        assert_eq!(logged, 1, "{slug_json}: {log:?}");
        assert!(
            log.iter()
                .all(|(_, text)| !text.contains(slug_json) || text == "unexpected-shape"),
            "{slug_json}: {log:?}"
        );
    }
    // A mapping with no `pageSlug` at all is the same.
    let (urls, _) = {
        let answer =
            r#"{"data":{"Catalog":{"catalogNs":{"mappings":[{"pageType":"productHome"}]}}}}"#;
        let (_home, ctx, fetch, recorder) = stub_rig(vec![
            (200, "application/json", answer),
            (200, "application/json", BOTH_EMPTY),
        ]);
        let _ = dispatch_sync(
            "legendary_extra_info",
            &[json!({ "appName": APP_NAME })],
            &ctx,
        );
        (fetch.urls(), lines(&recorder))
    };
    assert!(
        urls.iter().all(|url| !url.contains("store-content")),
        "{urls:?}"
    );
}

/// D-54 (`legendary-extra-store-content-sends-the-gamelib-agent`): the store-content GET carries the GameLib User-Agent,
/// the same value the other Epic GETs send.
#[test]
fn the_store_content_request_carries_the_gamelib_user_agent() {
    let (_home, ctx, fetch, _recorder) = stub_rig(vec![
        (
            200,
            "application/json",
            r#"{"data":{"Catalog":{"catalogNs":{"mappings":[{"pageType":"productHome","pageSlug":"oracle-slug"}]}}}}"#,
        ),
        (200, "application/json", BOTH_EMPTY),
        (200, "application/json", BOTH_EMPTY),
    ]);
    let _ = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    );
    let seen = fetch.seen.lock().unwrap().clone();
    let store_content = seen
        .iter()
        .find(|r| r["url"].as_str().unwrap().starts_with(STORE_CONTENT_HOST))
        .expect("a store-content request");
    assert_eq!(
        store_content["headers"]["user-agent"],
        json!(user_agent(VERSION))
    );
    assert!(user_agent(VERSION).starts_with("GameLib/"));
}

#[test]
fn a_title_not_in_the_account_answers_the_empty_info_after_two_lines() {
    let id = "extra--getExtraInfo--offline-answers-the-empty-info-with-no-request";
    let rig = build_rig(id, &golden_named(id));
    let answer = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": "nothing-here" })],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        answer,
        json!({ "about": { "description": "", "shortDescription": "" }, "reqs": [], "storeUrl": "" })
    );
    let seen = lines(&rig.recorder);
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[0],
        (
            Level::Warning,
            "Requested game nothing-here was not found in library".to_string()
        )
    );
    assert_eq!(
        seen[1],
        (
            Level::Error,
            "Could not get game info for nothing-here, returning empty object. Something is probably gonna go wrong soon"
                .to_string()
        )
    );
    rig.fetch.inner.finish().unwrap();
}

/// Writes a cached override's timestamp `days` days into the past.
fn age_override(ctx: &LegendaryCtx, days: i64) {
    let engine = &ctx.launch.engine;
    let store = engine
        .host
        .open_cache(
            &engine.paths.user_data.join("store_cache"),
            "legendary_games_override",
        )
        .unwrap();
    let stamp = js_date_string(engine.clock.now_ms() as i64 - days * 86_400_000);
    store
        .set("__timestamp.gamesOverride", Json::Str(stamp))
        .unwrap();
}

#[test]
fn a_cached_override_is_served_at_six_days_and_refetched_at_eight() {
    // Six days old: inside the seven-day lifespan, so no request (the case has none recorded).
    let id = "extra--getGameOverride--cached-makes-no-request";
    let golden = golden_named(id);
    let rig = build_rig(id, &golden);
    age_override(&rig.ctx, 6);
    assert_eq!(
        dispatch_sync("legendary_game_override", &[], &rig.ctx),
        Ok(golden["calls"][0]["result"].clone())
    );
    rig.fetch.inner.finish().unwrap();

    // Eight days old: expired, so the recorded fetch runs and its answer replaces the store.
    let id = "extra--getGameOverride--live-fetched-and-stored";
    let golden = golden_named(id);
    let rig = build_rig(id, &golden);
    stores::set_games_override(&rig.ctx, Json::from(json!({ "stale": true }))).unwrap();
    age_override(&rig.ctx, 8);
    let want = golden["calls"][0]["result"].clone();
    assert_eq!(
        dispatch_sync("legendary_game_override", &[], &rig.ctx),
        Ok(want.clone())
    );
    rig.fetch.inner.finish().unwrap();
    let cache = cache_entries(&rig.ctx);
    assert_eq!(
        cache.values().collect::<Vec<_>>(),
        vec![&want],
        "the refetched overrides replaced the stale ones"
    );
}

#[test]
fn bad_arguments_never_reach_the_network() {
    let (_home, ctx, fetch, _recorder) = stub_rig(vec![]);
    for name in [
        "a/b", "a\\b", "a?x=1", "a#b", "a%2fb", "a b", "a\nb", "a\0b",
    ] {
        assert_eq!(
            dispatch_sync("legendary_game_sdl", &[json!({ "appName": name })], &ctx),
            Err("legendary_game_sdl:bad-args".to_string()),
            "{name:?}"
        );
    }
    for name in ["a/b", "a\\b", "a\0b"] {
        assert_eq!(
            dispatch_sync("legendary_extra_info", &[json!({ "appName": name })], &ctx),
            Err("legendary_extra_info:bad-args".to_string()),
            "{name:?}"
        );
    }
    for (op, args) in [
        ("legendary_game_override", vec![json!(1)]),
        ("legendary_game_sdl", vec![]),
        (
            "legendary_game_sdl",
            vec![json!({ "appName": "a", "x": 1 })],
        ),
        ("legendary_extra_info", vec![json!({ "app": "a" })]),
    ] {
        assert_eq!(
            dispatch_sync(op, &args, &ctx),
            Err(format!("{op}:bad-args"))
        );
    }
    assert!(fetch.urls().is_empty());
}

#[test]
fn a_falsy_cached_value_is_not_served() {
    // `if (cachedExtraInfo)`: a stored `0` (or `""`, `false`, `null`) is falsy, so the fetch runs.
    let page = r#"{"pages":[{"type":"productHome","data":{"about":{"description":"fresh"},
        "requirements":{"systems":[{"details":[]}]},"meta":{"releaseDate":"2020-01-02T03:04:05.678Z"}}}]}"#;
    let slug = r#"{"data":{"Catalog":{"catalogNs":{"mappings":[]}}}}"#;
    let (_home, ctx, fetch, _recorder) = stub_rig(vec![
        (200, "application/json", slug),
        (200, "application/json", page),
    ]);
    stores::set_game_info(&ctx, "oracle-namespace", Json::from(json!(0))).unwrap();
    let answer = dispatch_sync(
        "legendary_extra_info",
        &[json!({ "appName": APP_NAME })],
        &ctx,
    )
    .unwrap();
    assert_eq!(fetch.urls().len(), 2);
    // The title's own slug ("Oracle Quest" without a mapping), and the release date cut at 19 UTF-16 units.
    assert_eq!(
        fetch.urls()[1],
        "https://store-content.ak.epicgames.com/api/en-US/content/products/oracle-quest"
    );
    assert_eq!(answer["releaseDate"], "2020-01-02T03:04:05");
    assert_eq!(answer["about"], json!({ "description": "fresh" }));
}
