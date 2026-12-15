//! The Rust replay of `golden/library` (92-09 recorded it from the real `GOGLibraryManager`, D-13, D-18): the refresh, installed
//! overlay and mac-arch cases (92-18) through `gamelib_gog::library`, over the rig in `library_golden/mod.rs`.
//!
//! **Partition.** Every case is replayed by exactly one plan: 92-18 the `refresh--`, `overlay--` and `mac-arch--` ones (32),
//! 92-19 the library reads, 92-20 `init--` (boot init is its port; 92-09 said 92-18). A file with another prefix fails the
//! partition test naming it, and the three owners' counts total the manifest.
//!
//! **Tracer (D-20).** `refresh--darwin--single-pass` goes through `dispatch("gog_refresh")` over the real recorded exchanges
//! (the galaxy page, the gamesdb answers of Bloody Hell and Balrum, the real `auth-cached` transcript): one library write, one
//! frame.
//!
//! **Deltas.** `golden/library/deltas.json` names every deliberate difference. A difference whose delta has not been written yet
//! is held in [`PENDING_DELTAS`] (the case and the facet it skips) and printed as `pending delta: <case>`.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

mod library_golden;

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

use gamelib_core::login_window::{
    CookieRead, LoginFuture, LoginWindow, LoginWindowError, NavEvent, StorageClearReport,
};
use gamelib_gog::dispatch;
use gamelib_gog::library::refresh::{self, RefreshEnd, RefreshOptions};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use gamelib_store::json::Json;
use library_golden::{
    owner_of, replay_case, BoxFut, CaseHooks, Driven, Expect, Owner, Rig, PREFIXES_92_18,
};
use serde_json::{json, Map, Value};

/// How many cases 92-18 replays: the 22 refresh, 7 overlay and 3 mac-arch cases (`PREFIXES_92_18`, measured).
const LIBRARY_CORE_FLOOR: usize = 32;

/// A difference held out of the replay until its delta is written: the case and the facet it skips. Empty when the plan is
/// done.
const PENDING_DELTAS: &[(&str, &str)] = &[];

/// The deltas `golden/library/deltas.json` names for this replay (the file also holds 92-19's).
const DELTAS: &[&str] = &[
    "gog-gamesdb-404-keeps-cached-entry",
    "gog-install-and-game-info-reads-a-copy",
    "gog-library-log-no-response-body",
    "gog-library-reconciles-install-state-and-marks-missing-folder",
];

/// Delta `gog-library-reconciles-install-state-and-marks-missing-folder` (D-09): the cases that seed an installed game whose
/// install folder the case does not create. Each logs the one Warning when the overlay loads and the game becomes missing, which
/// the recording (made before the mark) does not hold. The two `premise: D-09` cases are the ones the recorder wrote the BEFORE
/// behaviour for (Bloody Hell's folder is `Bloody Hell x` on disk); the other ten were recorded with an installed game whose
/// folder is not there at all (the real-exchange refresh cases seed Balrum and Bloody Hell that way). The third
/// `premise: D-09` case, `offline-installer--darwin--missing-folder-skipped`, is 92-19's to replay under this key.
const D09_CASES: &[&str] = &[
    "mac-arch--darwin--cached-and-stored",
    "overlay--darwin--appname-missing-dropped",
    "overlay--darwin--folder-name-empty-survives-refresh",
    "overlay--darwin--getgameinfo-falls-back-to-store",
    "overlay--darwin--install-and-game-info-mutates-cache",
    "overlay--darwin--missing-install-folder-refresh",
    "overlay--darwin--missing-install-folder",
    "overlay--darwin--numeric-id-installed",
    "refresh--darwin--offline",
    "refresh--darwin--single-pass",
    "refresh--linux--single-pass",
    "refresh--win32--single-pass",
];

/// The Warning the overlay writes when an installed game becomes missing, up to the app name.
const MISSING_FOLDER_LINE: &str = "gog library: install folder missing for ";

/// Delta `gog-library-log-no-response-body` (T-92-90): the cases whose recorded logs quote a gamesdb response body. The TS wrote
/// `Was not able to get GamesDB data for <id> <error.response?.data>` (`[object Object]` for a JSON body); Rust writes the
/// request's category text where the body was, and never a body.
const LOG_BODY_CASES: &[&str] = &[
    "refresh--darwin--all-fetches-fail",
    "refresh--darwin--gamesdb-404",
    "refresh--darwin--partial-fetch-failure",
];

/// The start of the line both log for a failed gamesdb request.
const GAMESDB_FAILED_LINE: &str = "Was not able to get GamesDB data for ";

/// What the TS wrote after the id: its response body, a JSON object.
const BODY_TEXT: &str = " [object Object]";

// ---------------------------------------------------------------------------------------------------------
// The sign-out the recording made from inside a pass
// ---------------------------------------------------------------------------------------------------------

/// The login window the recording scripted for `refresh--darwin--sign-out-mid-pass`: a jar with no cookie, so a clear deletes
/// none.
struct EmptyJar;

impl LoginWindow for EmptyJar {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies(
        &self,
        _label: String,
        _host: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies_for_domain(
        &self,
        _label: String,
        _domain: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async {
            Ok(CookieRead {
                total: 0,
                matched: Vec::new(),
            })
        })
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        Box::pin(async { Ok(false) })
    }

    fn clear_cookies(&self, _label: String, _domain: String) -> LoginFuture<u64> {
        Box::pin(async { Ok(0) })
    }

    fn clear_storage(
        &self,
        _origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }
}

struct NoopWake;

impl Wake for NoopWake {
    fn wake(self: Arc<Self>) {}
}

/// Polls `future` to its end on the calling thread. The recorded sign-out ran its whole synchronous side, and its awaits on
/// settled values, before the pass it interrupted resumed; this is that, with no runtime turn in between.
fn run_to_end<F: Future>(future: F) -> Result<F::Output, String> {
    let waker = Waker::from(Arc::new(NoopWake));
    let mut cx = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    for _ in 0..100_000 {
        if let Poll::Ready(done) = future.as_mut().poll(&mut cx) {
            return Ok(done);
        }
        std::thread::yield_now();
    }
    Err("the sign-out did not finish".to_string())
}

// ---------------------------------------------------------------------------------------------------------
// The entries
// ---------------------------------------------------------------------------------------------------------

/// `nth` of `args.clearAfter` (`apiInfoCache.set #<n>`), `None` for `every`.
fn nth_of(case: &Value, key: &str) -> Result<Option<usize>, String> {
    let text = case["input"]["args"][key]
        .as_str()
        .ok_or_else(|| format!("input.args.{key}"))?;
    let tail = text.rsplit('#').next().unwrap_or_default();
    if tail == "every" {
        Ok(None)
    } else {
        tail.parse().map(Some).map_err(|_| format!("{key}: {text}"))
    }
}

fn exec_value(end: RefreshEnd) -> Value {
    match end {
        RefreshEnd::Done => json!({ "stderr": "", "stdout": "" }),
        RefreshEnd::Cancelled => Value::Null,
    }
}

async fn drive_refresh(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let ctx = &rig.ctx;
    let host = rig.host();
    let options = RefreshOptions::default();
    let mut extra = Map::new();
    let variant = name.rsplit("--").next().unwrap_or_default();
    let result = match variant {
        "race" | "mid-batch-clear" | "clear-every-pass" => {
            let nth = nth_of(case, "clearAfter")?;
            let cleared = Arc::new(AtomicBool::new(false));
            let hook_rig = ClearHook::of(rig, cleared.clone());
            rig.after_batch_set(nth, Box::new(move || hook_rig.run()));
            let answer = dispatch("gog_refresh", &rig.refresh_args(), ctx)
                .await
                .map_err(|e| format!("{name}: {e}"))?;
            if nth.is_some() && cleared.load(Ordering::SeqCst) {
                extra.insert("cleared".to_string(), json!(true));
            }
            answer
        }
        "joined-refresh" => {
            let nth = nth_of(case, "clearAfter")?;
            let cleared = Arc::new(AtomicBool::new(false));
            let clear = ClearHook::of(rig, cleared.clone());
            let joined: Arc<Mutex<Option<BoxedEnd>>> = Arc::new(Mutex::new(None));
            let slot = joined.clone();
            let (join_ctx, join_host) = (ctx.clone(), host.clone());
            // The clear, then `refresh()` again right after it (the hook of the recording ran both).
            rig.after_batch_set(
                nth,
                Box::new(move || {
                    clear.run();
                    let again = refresh::begin(&join_ctx, &join_host, &options);
                    *slot.lock().unwrap() = Some(Box::pin(again));
                }),
            );
            let outer = refresh::begin(ctx, &host, &options);
            let first = outer.await;
            let again = joined
                .lock()
                .unwrap()
                .take()
                .ok_or("the hook never joined")?;
            let second = again.await;
            extra.insert("cleared".to_string(), json!(cleared.load(Ordering::SeqCst)));
            json!({
                "sameValue": rig.flights.load(Ordering::SeqCst) == 1,
                "first": exec_value(first),
                "second": exec_value(second),
            })
        }
        "concurrent-callers" => {
            let callers = case["input"]["args"]["callers"].as_u64().unwrap_or(3);
            let calls: Vec<_> = (0..callers)
                .map(|_| refresh::begin(ctx, &host, &options))
                .collect();
            let mut results = Vec::new();
            for call in calls {
                results.push(exec_value(call.await));
            }
            json!({
                "sameValue": rig.flights.load(Ordering::SeqCst) == 1,
                "results": results,
            })
        }
        "sign-out-mid-pass" => {
            let nth = nth_of(case, "signOutAfter")?;
            let hook = SignOutHook::of(rig);
            let for_hook = hook.clone();
            rig.after_batch_set(nth, Box::new(move || for_hook.run()));
            let answer = dispatch("gog_refresh", &rig.refresh_args(), ctx)
                .await
                .map_err(|e| format!("{name}: {e}"))?;
            if !hook.ran() {
                return Err(format!("{name}: the sign-out hook never ran"));
            }
            return Ok(Driven {
                result: answer,
                extra,
                rust_calls: 1,
            });
        }
        _ => dispatch("gog_refresh", &rig.refresh_args(), ctx)
            .await
            .map_err(|e| format!("{name}: {e}"))?,
    };
    Ok(Driven {
        result,
        extra,
        rust_calls: 0,
    })
}

type BoxedEnd = std::pin::Pin<Box<dyn Future<Output = RefreshEnd> + Send>>;

/// What a hook needs of the rig, owned: the hook outlives the borrow of the rig.
struct ClearHook {
    ctx: gamelib_gog::ctx::GogCtx,
    trace: Arc<library_golden::Trace>,
    cleared: Arc<AtomicBool>,
}

impl ClearHook {
    fn of(rig: &Rig, cleared: Arc<AtomicBool>) -> ClearHook {
        ClearHook {
            ctx: rig.ctx.clone(),
            trace: rig.trace.clone(),
            cleared,
        }
    }

    fn run(&self) {
        self.trace.note("clear both library caches");
        for (label, which) in [
            ("apiInfoCache", GogCache::ApiInfo),
            ("libraryStore", GogCache::Library),
        ] {
            self.trace.note(format!("store.{label}.clear"));
            let view = cache(&self.ctx, which).expect("the cache opens");
            view.set("rig-marker", Json::Null)
                .expect("the marker is written");
            view.clear().expect("the cache clears");
        }
        self.cleared.store(true, Ordering::SeqCst);
    }
}

struct SignOutHook {
    rig_ctx: gamelib_gog::ctx::GogCtx,
    trace: Arc<library_golden::Trace>,
    done: Arc<AtomicBool>,
}

impl SignOutHook {
    fn of(rig: &Rig) -> Arc<SignOutHook> {
        Arc::new(SignOutHook {
            rig_ctx: rig.ctx.clone(),
            trace: rig.trace.clone(),
            done: Arc::new(AtomicBool::new(false)),
        })
    }

    fn ran(&self) -> bool {
        self.done.load(Ordering::SeqCst)
    }
}

impl SignOutHook {
    fn run(&self) {
        // The recording's timeline: the call, then the three caches the TS logout emptied, then its lines.
        self.trace.note("GOGUser.logout");
        for label in ["apiInfoCache", "libraryStore", "installInfoStore"] {
            self.trace.note(format!("store.{label}.clear"));
        }
        let ctx = self.rig_ctx.clone().with_login_window(Arc::new(EmptyJar));
        // The sign-out itself, not the op (the op runs it in a task of its own): its credential side runs in the first poll, as
        // it did when the TS logout was called from inside the pass.
        let answered =
            run_to_end(gamelib_gog::auth::logout::logout(&ctx)).expect("the sign-out finishes");
        assert!(answered.is_ok(), "the sign-out answers null");
        for which in [GogCache::ApiInfo, GogCache::Library, GogCache::InstallInfo] {
            let left = cache(&ctx, which).expect("the cache opens").entries();
            assert!(left.is_empty(), "the sign-out left {which:?} with entries");
        }
        self.done.store(true, Ordering::SeqCst);
    }
}

async fn call_table(rig: &Rig, case: &Value) -> Result<Value, String> {
    let ctx = &rig.ctx;
    let app = case["input"]["args"]["appName"]
        .as_str()
        .unwrap_or_default();
    let mut out = Vec::new();
    for entry in case["result"].as_array().ok_or("a call table")? {
        let call = entry["call"].as_str().ok_or("a call name")?;
        rig.trace.note(format!("call {call}"));
        let answer = if call.starts_with("getListOfGames") {
            Value::Array(
                gamelib_gog::library::overlay::games_list(ctx)
                    .iter()
                    .map(Json::to_value)
                    .collect(),
            )
        } else if call == "refreshInstalled" {
            gamelib_gog::library::overlay::refresh_installed(ctx);
            Value::Null
        } else if call == "getGameInfo (unknown app)" {
            gamelib_gog::library::overlay::game_info(ctx, "unknown")
                .map_or(Value::Null, |g| g.to_value())
        } else if call.starts_with("getGameInfo") {
            gamelib_gog::library::overlay::game_info(ctx, app).map_or(Value::Null, |g| g.to_value())
        } else if call == "getInstallAndGameInfo" {
            gamelib_gog::library::overlay::install_and_game_info(ctx, app)
                .map_or(Value::Null, |g| g.to_value())
        } else if call == "refresh" {
            dispatch("gog_refresh", &rig.refresh_args(), ctx)
                .await
                .map_err(|e| format!("refresh: {e}"))?
        } else {
            return Err(format!("a call this replay does not drive: {call}"));
        };
        out.push(json!({ "call": call, "result": answer }));
    }
    Ok(Value::Array(out))
}

async fn drive_overlay(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let ctx = &rig.ctx;
    let app = case["input"]["args"]["appName"]
        .as_str()
        .unwrap_or_default();
    let mut extra = Map::new();
    let is_table = case["result"]
        .as_array()
        .is_some_and(|items| items.first().is_some_and(|i| i.get("call").is_some()));
    let result = if is_table {
        call_table(rig, case).await?
    } else if name.ends_with("--install-and-game-info-mutates-cache") {
        gamelib_gog::library::overlay::refresh_installed(ctx);
        let first = gamelib_gog::library::overlay::install_and_game_info(ctx, app);
        let stored = cache(ctx, GogCache::Library)
            .map_err(|_| "no cache")?
            .get_opt("games")
            .map_or(Value::Null, |games| games.to_value());
        let second = gamelib_gog::library::overlay::install_and_game_info(ctx, app);
        extra.insert("storeAfterFirstCall".to_string(), stored);
        extra.insert(
            "libraryFile".to_string(),
            library_golden::library_file_value(rig),
        );
        json!({
            "first": first.map_or(Value::Null, |g| g.to_value()),
            "second": second.map_or(Value::Null, |g| g.to_value()),
        })
    } else {
        // `refresh()` then `getGameInfo(appName)`.
        dispatch("gog_refresh", &rig.refresh_args(), ctx)
            .await
            .map_err(|e| format!("{name}: {e}"))?;
        gamelib_gog::library::overlay::game_info(ctx, app).map_or(Value::Null, |g| g.to_value())
    };
    Ok(Driven {
        result,
        extra,
        rust_calls: 0,
    })
}

async fn drive_mac_arch(rig: &Rig, case: &Value) -> Result<Driven, String> {
    let args = &case["input"]["args"];
    let app = args["appName"].as_str().ok_or("appName")?;
    let verdict = args["verdict"].as_str().ok_or("verdict")?;
    gamelib_gog::library::overlay::refresh_installed(&rig.ctx);
    dispatch(
        "gog_apply_mac_arch",
        &[json!(app), json!(verdict)],
        &rig.ctx,
    )
    .await
    .map_err(|e| format!("gog_apply_mac_arch: {e}"))?;
    Ok(Driven {
        result: Value::Null,
        extra: Map::new(),
        rust_calls: 0,
    })
}

async fn drive(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    if name.starts_with("refresh--") {
        drive_refresh(rig, name, case).await
    } else if name.starts_with("overlay--") {
        drive_overlay(rig, name, case).await
    } else if name.starts_with("mac-arch--") {
        drive_mac_arch(rig, case).await
    } else {
        Err(format!("{name}: no entry of this replay drives this case"))
    }
}

fn drive_boxed<'a>(
    rig: &'a Rig,
    name: &'a str,
    case: &'a Value,
) -> BoxFut<'a, Result<Driven, String>> {
    Box::pin(drive(rig, name, case))
}

/// Assumption-delta 2 (the overlay is computed, never stored): the TS kept the overlay inside its in-memory entries, set when a
/// load ran, so an entry seeded or kept after the installed list moved was older than the list (`mac-arch--darwin--cached-and-stored`
/// seeds a memory entry that was never loaded). Rust computes the overlay at every read, so the in-memory entries the recording
/// shows are expected with the installed list's overlay applied; for an entry the TS had loaded that changes nothing.
fn overlay_is_computed(expected: &mut Expect) {
    let installed: Vec<Value> = expected.memory["installedGames"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let Some(library) = expected.memory["library"].as_array_mut() else {
        return;
    };
    for entry in library {
        let Some(app) = entry["app_name"].as_str().map(str::to_string) else {
            continue;
        };
        if let Some(info) = installed
            .iter()
            .find(|i| i["appName"].as_str() == Some(app.as_str()))
        {
            entry["install"] = info.clone();
            entry["is_installed"] = json!(true);
        }
    }
}

/// Delta `gog-library-log-no-response-body`: each recorded line that quotes a response body is expected with axios's text for
/// the status the recorded exchange answered (`Request failed with status code <n>`). The status is read from the recording's
/// own non-2xx gamesdb exchanges, in order, never from Rust's line; a line in a case no delta names fails.
fn no_response_body(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    let mut statuses = case["http"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|exchange| {
            exchange["request"]["url"]
                .as_str()
                .is_some_and(|url| url.contains("gamesdb.gog.com"))
        })
        .filter_map(|exchange| exchange["response"]["status"].as_u64())
        .filter(|status| !(200..300).contains(status));
    for line in &mut expected.logs {
        if line.prefix != "ExtraGameInfo" || !line.text.starts_with(GAMESDB_FAILED_LINE) {
            continue;
        }
        if !LOG_BODY_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: a response body line that no delta names: {}",
                line.text
            ));
        }
        let id = line
            .text
            .strip_prefix(GAMESDB_FAILED_LINE)
            .and_then(|rest| rest.strip_suffix(BODY_TEXT))
            .ok_or_else(|| format!("{name}: logs: a body line of another shape: {}", line.text))?
            .to_string();
        let status = statuses.next().ok_or_else(|| {
            format!("{name}: logs: a body line with no failed exchange behind it")
        })?;
        line.text = format!("{GAMESDB_FAILED_LINE}{id} Request failed with status code {status}");
    }
    Ok(())
}

/// The installed records a case seeds whose folder the case does not create (`dirs`, or a file under it), by app name, once each.
fn seeded_missing_folders(case: &Value) -> Vec<String> {
    let seed = &case["input"]["seed"];
    let dirs: Vec<&str> = seed["dirs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let files: Vec<&str> = seed["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, _)| path.as_str())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    for record in seed["installed"].as_array().into_iter().flatten() {
        let Some(app) = record["appName"].as_str().filter(|a| !a.is_empty()) else {
            continue;
        };
        let Some(path) = record["install_path"].as_str().filter(|p| !p.is_empty()) else {
            continue;
        };
        let exists = dirs.contains(&path)
            || files
                .iter()
                .any(|file| file.starts_with(&format!("{path}/")));
        if !exists && !seen.iter().any(|s| s == app) {
            seen.push(app.to_string());
        }
    }
    seen
}

/// Delta `gog-library-reconciles-install-state-and-marks-missing-folder`: every installed record the case seeds whose folder the
/// case does not create is one Warning Rust writes (once, when it becomes missing) beyond the recording's lines. A case
/// that seeds one and is not named by the delta fails.
fn missing_folder_warnings(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    for app in seeded_missing_folders(case) {
        if !D09_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: an installed game with no folder that no delta names: {app}"
            ));
        }
        expected.extra_logs.push((
            "warning".to_string(),
            "Gog".to_string(),
            format!("{MISSING_FOLDER_LINE}{app}"),
        ));
    }
    Ok(())
}

/// What a case is expected to show, with the deltas applied.
fn expect(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    overlay_is_computed(expected);
    no_response_body(name, case, expected)?;
    missing_folder_warnings(name, case, expected)?;
    for (case, facet) in PENDING_DELTAS {
        if *case == name {
            expected.pending.push(facet);
        }
    }
    Ok(())
}

fn hooks() -> CaseHooks {
    CaseHooks {
        drive: drive_boxed,
        expect,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

fn core_cases() -> Vec<(String, Value)> {
    golden_cases("library")
        .into_iter()
        .filter(|(name, _)| owner_of(name) == Some(Owner::P92_18))
        .collect()
}

/// Every golden/library file has one owner, and the three owners' counts total the manifest.
fn check_partition(names: &[String]) -> Result<(usize, usize, usize), String> {
    let mut counts = (0, 0, 0);
    for name in names {
        match owner_of(name) {
            Some(Owner::P92_18) => counts.0 += 1,
            Some(Owner::P92_19) => counts.1 += 1,
            Some(Owner::P92_20) => counts.2 += 1,
            None => return Err(format!("{name}: a golden/library case with no owner")),
        }
    }
    Ok(counts)
}

#[test]
fn every_case_has_one_owner_and_the_owners_total_the_manifest() {
    let names: Vec<String> = golden_cases("library")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let (core, reads, init) = check_partition(&names).unwrap_or_else(|e| panic!("{e}"));
    let (count, _) = manifest_of(&golden_dir("library"));
    assert_eq!(
        core + reads + init,
        count,
        "the owners' counts total the manifest"
    );
    assert_eq!(core, LIBRARY_CORE_FLOOR, "92-18's cases, measured");
    assert_eq!(init, 14, "92-20's init cases");
    let mut planted = names.clone();
    planted.push("sideload--darwin--x".to_string());
    let err = check_partition(&planted).unwrap_err();
    assert!(err.contains("sideload--darwin--x"), "{err}");
}

#[test]
fn the_manifest_counts_the_cases_on_disk_and_its_floor_is_92_09s() {
    let (count, floor) = manifest_of(&golden_dir("library"));
    assert_eq!(golden_cases("library").len(), count);
    assert_eq!(
        floor, 93,
        "the manifest floor is 92-09's and is never lowered"
    );
}

#[test]
fn the_core_prefixes_are_the_three_the_plan_names() {
    assert_eq!(PREFIXES_92_18, ["refresh--", "overlay--", "mac-arch--"]);
}

#[tokio::test(start_paused = true)]
async fn tracer_gog_refresh_over_the_real_exchanges_writes_the_library_once_and_sends_one_frame() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "refresh--darwin--single-pass")
        .expect("the tracer case");
    let report = replay_case(&name, &case, &hooks())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report.frames, 1, "one library write, one frame");
    println!("tracer {name} frames={}", report.frames);
}

/// One family count: every 92-18 case, at the floor.
#[tokio::test(start_paused = true)]
async fn golden_library_replays_every_92_18_case_at_the_floor() {
    let cases = core_cases();
    let mut compared = 0;
    for (name, case) in &cases {
        replay_case(name, case, &hooks())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        compared += 1;
    }
    assert_eq!(compared, cases.len());
    assert_floor("golden/library core replay", compared, LIBRARY_CORE_FLOOR);
}

/// Nothing is held out of the replay: every difference is a named delta with its reason.
#[test]
fn pending_deltas_is_empty() {
    assert!(PENDING_DELTAS.is_empty(), "{PENDING_DELTAS:?}");
}

/// D-09: the cases `D09_CASES` names are exactly the ones that seed an installed record with no folder behind it.
#[test]
fn the_d09_delta_names_the_cases_that_seed_an_installed_game_with_no_folder() {
    let found: Vec<String> = golden_cases("library")
        .into_iter()
        .filter(|(name, _)| owner_of(name) == Some(Owner::P92_18))
        .filter(|(_, case)| !seeded_missing_folders(case).is_empty())
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, D09_CASES);
}

/// D-09, the Bloody Hell case: the game reads installed with the path its record has, the record and the path are untouched,
/// it is in `missingInstallFolders` (the snapshot and the frame), and the Warning is written once however often the overlay loads.
#[tokio::test(start_paused = true)]
async fn a_missing_install_folder_is_marked_and_nothing_else_moves() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "overlay--darwin--missing-install-folder")
        .expect("the D-09 case");
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let ctx = &rig.ctx;
    let record_before = store(ctx, GogStore::Installed)
        .unwrap()
        .get("installed")
        .unwrap();
    drive(&rig, &name, &case).await.expect("the case drives");
    gamelib_gog::library::overlay::refresh_installed(ctx);
    gamelib_gog::library::overlay::refresh_installed(ctx);

    let snapshot = gamelib_gog::mirror::snapshot(ctx);
    assert_eq!(snapshot.missing_install_folders, ["1542190742"]);
    let game = gamelib_gog::library::overlay::game_info(ctx, "1542190742").expect("the game");
    assert_eq!(game.get("is_installed"), Some(&Json::Bool(true)));
    let path = game
        .get("install")
        .and_then(|install| install.get("install_path"))
        .and_then(Json::as_str)
        .expect("the recorded path");
    assert!(path.ends_with("Games/GameLib/Bloody Hell"), "{path}");
    assert!(!std::path::Path::new(path).exists());
    assert_eq!(
        store(ctx, GogStore::Installed)
            .unwrap()
            .get("installed")
            .unwrap(),
        record_before,
        "the record is kept as the file has it, path included"
    );
    let warnings = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text == "gog library: install folder missing for 1542190742")
        .count();
    assert_eq!(
        warnings, 1,
        "one Warning when it became missing, not one per load"
    );
}

/// D-09, the other way: a persisted entry that still says installed with no record reads not installed, and the redistributables
/// entry, which has no record by design, keeps reading installed.
#[tokio::test(start_paused = true)]
async fn a_stale_installed_flag_with_no_record_reads_not_installed() {
    let (name, mut case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "overlay--darwin--missing-install-folder")
        .expect("the D-09 case");
    let mut stale = cached_alpha();
    stale["is_installed"] = json!(true);
    stale["install"] = json!({ "is_dlc": false, "install_path": "/gone", "platform": "windows" });
    let mut dlc = cached_alpha();
    dlc["app_name"] = json!("1000000009");
    dlc["is_installed"] = json!(true);
    dlc["install"] = json!({ "is_dlc": true });
    let redist = json!({
        "app_name": "gog-redist", "runner": "gog", "title": "Galaxy Common Redistributables",
        "install": { "is_dlc": true }, "is_installed": true
    });
    case["input"]["seed"]["library"] = json!([stale, dlc, redist]);
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    gamelib_gog::library::overlay::refresh_installed(&rig.ctx);
    let list = gamelib_gog::library::overlay::games_list(&rig.ctx);
    let by_name = |app: &str| {
        list.iter()
            .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app))
            .unwrap_or_else(|| panic!("{app}"))
            .to_value()
    };
    let alpha = by_name("1000000001");
    assert_eq!(alpha["is_installed"], false);
    assert_eq!(
        alpha["install"],
        json!({ "is_dlc": false }),
        "no install data of a game that is not installed"
    );
    let dlc = by_name("1000000009");
    assert_eq!(dlc["is_installed"], false);
    assert_eq!(
        dlc["install"],
        json!({ "is_dlc": true }),
        "a DLC stays a DLC"
    );
    let redist = by_name("gog-redist");
    assert_eq!(redist["is_installed"], true);
    assert_eq!(redist["install"], json!({ "is_dlc": true }));
    // The persisted list is not rewritten.
    let stored = cache(&rig.ctx, GogCache::Library)
        .unwrap()
        .get_opt("games")
        .unwrap();
    assert_eq!(
        stored.as_array().unwrap()[0].get("is_installed"),
        Some(&Json::Bool(true))
    );
}

/// Delta `gog-install-and-game-info-reads-a-copy` (quirk (c) of 92-09): a read answers a copy. Whatever the caller does to the
/// answer, the persisted list, its file and the in-memory library are as the read found them, and the next read is the same.
#[tokio::test(start_paused = true)]
async fn reading_install_info_never_mutates_the_library_cache() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "overlay--darwin--install-and-game-info-mutates-cache")
        .expect("the quirk (c) case");
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let ctx = &rig.ctx;
    let file = ctx
        .launch
        .engine
        .paths
        .user_data
        .join("store_cache/gog_library.json");
    let before = std::fs::read(&file).expect("the seeded library file");
    let stored_before = cache(ctx, GogCache::Library).unwrap().get_opt("games");
    gamelib_gog::library::overlay::refresh_installed(ctx);

    let first = gamelib_gog::library::overlay::install_and_game_info(ctx, "1000000001")
        .expect("the installed game");
    assert_eq!(
        first.get("is_installed"),
        Some(&Json::Bool(true)),
        "the answer carries the overlay"
    );
    assert!(first
        .get("install")
        .and_then(|i| i.get("install_path"))
        .is_some());

    // The caller changes what it was given.
    let mut mine = first.clone();
    if let Json::Obj(fields) = &mut mine {
        fields.insert_js("title", Json::Str("Changed".to_string()));
        fields.insert_js("is_installed", Json::Bool(false));
        fields.remove("install");
    }
    assert_ne!(mine, first);

    let second = gamelib_gog::library::overlay::install_and_game_info(ctx, "1000000001").unwrap();
    assert_eq!(second, first, "the next read is the first read again");
    let via_game_info = gamelib_gog::library::overlay::game_info(ctx, "1000000001").unwrap();
    assert_eq!(via_game_info, first);

    let stored = cache(ctx, GogCache::Library).unwrap().get_opt("games");
    assert_eq!(
        stored, stored_before,
        "the persisted list carries no install field"
    );
    let entry = stored.unwrap();
    let entry = &entry.as_array().unwrap()[0];
    assert_eq!(entry.get("is_installed"), Some(&Json::Bool(false)));
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "the library file is byte for byte as it was"
    );
    assert!(
        ctx.library().lock().library.is_empty(),
        "a read of the persisted list adds nothing to the in-memory library"
    );
}

/// The persisted entry of Alpha (`libraryOf` of the recorder) under another title, so a kept entry is told from a fetched one.
fn cached_alpha() -> Value {
    json!({
        "runner": "gog", "developer": "Oracle Studio", "app_name": "1000000001", "folder_name": "",
        "install": { "is_dlc": false }, "is_installed": false, "title": "Cached Alpha", "canRunOffline": true
    })
}

/// Delta `gog-gamesdb-404-keeps-cached-entry`: with Alpha cached, the 404 case writes the cached Alpha and the fetched Beta, in
/// the order GOG listed them, and neither retries nor waits; with nothing cached the game is absent, as the recording has it.
#[tokio::test(start_paused = true)]
async fn a_gamesdb_404_keeps_the_cached_entry() {
    let (name, mut case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "refresh--darwin--gamesdb-404")
        .expect("the 404 case");
    case["input"]["seed"]["library"] = json!([cached_alpha()]);
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let answer = dispatch("gog_refresh", &rig.refresh_args(), &rig.ctx)
        .await
        .expect("the refresh answers");
    assert_eq!(answer, json!({ "stderr": "", "stdout": "" }));
    rig.replay
        .finish()
        .expect("exactly the recorded requests: no retry of the 404");
    let games = cache(&rig.ctx, GogCache::Library)
        .unwrap()
        .get_opt("games")
        .expect("the library was written")
        .to_value();
    let titles: Vec<&str> = games
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["title"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        titles,
        [
            "Galaxy Common Redistributables",
            "Cached Alpha",
            "Oracle Beta"
        ]
    );
    assert!(
        !rig.trace
            .all()
            .iter()
            .any(|event| event.starts_with("sleep")),
        "a 404 is not retried"
    );
    let retries = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text.starts_with("Error getting gamesdb data"))
        .count();
    assert_eq!(retries, 0);
}

/// A 404 for the only game counts toward the all-fail check: the cached library is kept and nothing is written.
#[tokio::test(start_paused = true)]
async fn a_gamesdb_404_for_every_game_keeps_the_cached_library_byte_for_byte() {
    let (name, mut case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "refresh--darwin--gamesdb-404")
        .expect("the 404 case");
    case["input"]["seed"]["library"] = json!([cached_alpha()]);
    // Only Alpha is listed, and GOG says it is gone.
    let exchanges = case["http"].as_array_mut().unwrap();
    exchanges.truncate(2);
    exchanges[0]["response"]["body"] = json!(
        r#"{"items":[{"platform_id":"gog","external_id":"1000000001","certificate":"<TOKEN>"}]}"#
    );
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let file = rig
        .ctx
        .launch
        .engine
        .paths
        .user_data
        .join("store_cache/gog_library.json");
    let before = std::fs::read(&file).expect("the seeded library file");
    dispatch("gog_refresh", &rig.refresh_args(), &rig.ctx)
        .await
        .expect("the refresh answers");
    rig.replay.finish().expect("the recorded requests");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "the library file is as it was"
    );
    assert!(rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.text
            == "Could not get data for any of the 1 GOG games, keeping the cached library"));
}

/// The delta names exactly the cases whose recorded logs quote a gamesdb response body, so it cannot hide a difference it does
/// not name.
#[test]
fn the_log_body_delta_names_the_cases_whose_recorded_logs_quote_a_response_body() {
    let found: Vec<String> = golden_cases("library")
        .into_iter()
        .filter(|(_, case)| {
            case["logs"].as_array().into_iter().flatten().any(|l| {
                l["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with(GAMESDB_FAILED_LINE))
            })
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, LOG_BODY_CASES);
}

/// A body line in a case no delta names fails the replay, and a body is never expected in Rust's own line.
#[tokio::test(start_paused = true)]
async fn a_response_body_line_in_an_unnamed_case_fails() {
    let (_, mut case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "refresh--darwin--gamesdb-404")
        .expect("the 404 case");
    case["case"] = json!("refresh--darwin--gamesdb-404-unnamed");
    let err = replay_case("refresh--darwin--gamesdb-404-unnamed", &case, &hooks())
        .await
        .expect_err("no delta names it");
    assert!(err.contains("no delta names"), "{err}");
}

#[test]
fn deltas_json_names_exactly_the_deltas_this_file_names() {
    let bytes = std::fs::read(golden_dir("library").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    // 92-19 adds its own keys to this file (`golden_library_reads.rs` pins the whole set), so this replay holds that every delta
    // it names is there, and that every key it does not name belongs to 92-19.
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    for wanted in DELTAS {
        assert!(
            keys.contains(wanted),
            "deltas.json names {wanted}, which this replay uses"
        );
    }
    for key in &keys {
        assert!(
            DELTAS.contains(key) || key.starts_with("gog-"),
            "{key}: a key of no replay"
        );
    }
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

/// 82 D-05: the comparison is proved able to fail. A copy of a case with one field edited fails naming the case and the
/// field, for each facet the replay compares.
#[tokio::test(start_paused = true)]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("library");
    let find = |wanted: &str| {
        cases
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("{wanted}"))
    };
    type Edit = fn(&mut Value);
    let edits: [(&str, &str, Edit); 14] = [
        ("refresh--darwin--single-pass", "result", |c| {
            c["result"] = json!({ "stderr": "x", "stdout": "" });
        }),
        ("refresh--darwin--single-pass", "runnerCalls", |c| {
            c["runnerCalls"][0]["commandParts"][2] = json!("auth-other");
        }),
        ("refresh--darwin--single-pass", "timeline", |c| {
            c["timeline"][3] = json!("store.apiInfoCache.commit");
        }),
        ("refresh--darwin--single-pass", "logs", |c| {
            c["logs"][0]["text"] = json!("Getting the GOG library");
        }),
        ("refresh--darwin--single-pass", "http", |c| {
            c["http"][1]["request"]["url"] =
                json!("https://gamesdb.gog.com/platforms/gog/external_releases/1");
        }),
        ("refresh--darwin--single-pass", "runnerLog", |c| {
            c["runnerLog"][0] = json!("gog: Games List:\n\nTotal: 0\n");
        }),
        ("refresh--darwin--single-pass", "store.after", |c| {
            c["store"]["after"]["apiInfoCache"] = json!({});
        }),
        ("refresh--darwin--single-pass", "memory", |c| {
            c["memory"]["library"][0]["title"] = json!("Other");
        }),
        ("refresh--darwin--all-fetches-fail", "sleeps", |c| {
            c["sleeps"][0] = json!(1000);
        }),
        ("refresh--darwin--race", "extra", |c| {
            c["extra"] = json!({});
        }),
        ("mac-arch--darwin--cached-and-stored", "emits", |c| {
            c["emits"][0]["payload"]["mac_arch"] = json!("32");
        }),
        ("overlay--darwin--numeric-id-installed", "result", |c| {
            c["result"][2]["result"][0]["title"] = json!("Other");
        }),
        (
            "overlay--darwin--install-and-game-info-mutates-cache",
            "extra",
            |c| {
                c["extra"]["storeAfterFirstCall"][0]["is_installed"] = json!(true);
            },
        ),
        ("refresh--darwin--single-pass", "store.before", |c| {
            c["store"]["before"]["installed"] = json!([]);
        }),
    ];
    for (name, field, edit) in edits {
        let original = find(name);
        // The unedited copy replays.
        replay_case(name, &original, &hooks())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let mut copy = original;
        edit(&mut copy);
        let err = replay_case(name, &copy, &hooks()).await.expect_err(field);
        assert!(err.contains(name) && err.contains(field), "{field}: {err}");
    }
}
