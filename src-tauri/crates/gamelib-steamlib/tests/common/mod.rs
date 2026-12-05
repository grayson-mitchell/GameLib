//! Shared fixtures for the steamlib tests: a fake profile, a pinned clock, a recording host and the
//! golden loaders.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::CacheView;
use gamelib_steamlib::owner::{HostPlatform, KnownFixReport, Owner, OwnerHost};
use gamelib_steamlib::persist::{STEAM_LIBRARY, STEAM_SYNC};
use gamelib_steampoll::host::Notification;
use gamelib_store::atomic::write_atomic;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json, Num};
use gamelib_testutil::FakeHome;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::runtime::Handle;

/// 2026-11-29T12:00:00Z, the instant every golden was recorded at.
pub const PINNED_NOW_MS: u64 = 1_795_953_600_000;

pub struct FixedClock(pub AtomicU64);

impl FixedClock {
    pub fn pinned() -> Arc<FixedClock> {
        Arc::new(FixedClock(AtomicU64::new(PINNED_NOW_MS)))
    }
    pub fn set(&self, ms: u64) {
        self.0.store(ms, Ordering::SeqCst);
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// An `OwnerHost` that records what it is given.
pub struct Recording {
    pub emits: Mutex<Vec<(String, Vec<Value>)>>,
    /// One-way frames to the sidecar, in order.
    pub frames: Mutex<Vec<(String, Vec<Value>)>>,
    /// `steamLibraryChanged` frames, in order. They are the mirror writer's, written on its own thread,
    /// so they are kept apart from `frames` (the owner's ordered effects).
    pub mirror_frames: Mutex<Vec<Value>>,
    /// Known-fix reports, in order.
    pub reports: Mutex<Vec<KnownFixReport>>,
    pub notes: Mutex<Vec<Notification>>,
    pub logs: Mutex<Vec<String>>,
    pub platform: HostPlatform,
}

impl Recording {
    pub fn new(platform: HostPlatform) -> Arc<Recording> {
        Arc::new(Recording {
            emits: Mutex::new(Vec::new()),
            frames: Mutex::new(Vec::new()),
            mirror_frames: Mutex::new(Vec::new()),
            reports: Mutex::new(Vec::new()),
            notes: Mutex::new(Vec::new()),
            logs: Mutex::new(Vec::new()),
            platform,
        })
    }
    pub fn take_emits(&self) -> Vec<(String, Vec<Value>)> {
        std::mem::take(&mut *self.emits.lock().unwrap())
    }
    pub fn take_frames(&self) -> Vec<(String, Vec<Value>)> {
        std::mem::take(&mut *self.frames.lock().unwrap())
    }
    pub fn take_mirror_frames(&self) -> Vec<Value> {
        std::mem::take(&mut *self.mirror_frames.lock().unwrap())
    }
    pub fn take_reports(&self) -> Vec<KnownFixReport> {
        std::mem::take(&mut *self.reports.lock().unwrap())
    }
    pub fn log_lines(&self) -> Vec<String> {
        self.logs.lock().unwrap().clone()
    }
}

impl OwnerHost for Recording {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        self.emits.lock().unwrap().push((channel.to_string(), args));
    }
    fn notify(&self, n: Notification) {
        self.notes.lock().unwrap().push(n);
    }
    fn send_frame(&self, channel: &str, args: Vec<Value>) {
        if channel == gamelib_steamlib::mirror::MIRROR_FRAME_CHANNEL {
            self.mirror_frames
                .lock()
                .unwrap()
                .extend(args.into_iter().take(1));
            return;
        }
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
    fn report_known_fix(&self, report: KnownFixReport) {
        self.reports.lock().unwrap().push(report);
    }
    fn host_platform(&self) -> HostPlatform {
        self.platform
    }
    fn log(&self, line: &str) {
        self.logs.lock().unwrap().push(line.to_string());
    }
}

/// A fake profile with a store host on it.
pub struct Fixture {
    pub home: FakeHome,
    pub host: Arc<StoreHost>,
    pub user_data: PathBuf,
    pub clock: Arc<FixedClock>,
    pub recording: Arc<Recording>,
}

impl Fixture {
    pub fn new(platform: HostPlatform) -> Fixture {
        Fixture::with_host(StoreHost::new(), platform)
    }

    pub fn with_host(host: StoreHost, platform: HostPlatform) -> Fixture {
        let home = FakeHome::new("gamelib-steamlib-");
        let user_data = home.root().join("userData");
        Fixture {
            home,
            host: Arc::new(host),
            user_data,
            clock: FixedClock::pinned(),
            recording: Recording::new(platform),
        }
    }

    /// Writes the seed the way the TS oracle did: `games` always, `syncedAt` when the case has one, both
    /// at the pinned clock.
    pub fn seed(&self, library: &[Json], synced_at: Option<u64>) {
        let clock: Arc<dyn Clock> = self.clock.clone();
        let lib = CacheView::open(&self.host, &self.user_data, STEAM_LIBRARY, clock.clone())
            .expect("open library");
        lib.set("games", Json::Arr(library.to_vec()))
            .expect("seed games");
        if let Some(ms) = synced_at {
            let sync =
                CacheView::open(&self.host, &self.user_data, STEAM_SYNC, clock).expect("open sync");
            sync.set("syncedAt", Json::Num(Num::U(ms)))
                .expect("seed syncedAt");
        }
    }

    pub fn open(&self, handle: Handle) -> Owner {
        let clock: Arc<dyn Clock> = self.clock.clone();
        let owner_host: Arc<dyn OwnerHost> = self.recording.clone();
        Owner::open(
            self.host.clone(),
            &self.user_data,
            clock,
            owner_host,
            handle,
        )
        .expect("open owner")
    }

    /// The exact text of `store_cache/<name>.json`, `None` when the file does not exist.
    pub fn file_text(&self, name: &str) -> Option<String> {
        let path = self
            .user_data
            .join("store_cache")
            .join(format!("{name}.json"));
        std::fs::read_to_string(path).ok()
    }
}

pub fn sha256_hex(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn golden_dir(slice: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(slice)
}

pub fn parse_file(path: &Path) -> Json {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

/// Every case of a slice as `(case id, case)`, sorted by id. MANIFEST, deltas and cases are not cases.
pub fn slice_cases(slice: &str) -> Vec<(String, Json)> {
    let dir = golden_dir(slice);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
        let path = entry.expect("dir entry").path();
        let Some(stem) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if path.extension().and_then(|e| e.to_str()) != Some("json")
            || matches!(stem.as_str(), "MANIFEST" | "deltas" | "cases")
        {
            continue;
        }
        out.push((stem, parse_file(&path)));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// `(count, floor)` of a slice's MANIFEST.
pub fn manifest(slice: &str) -> (u64, u64) {
    let m = parse_file(&golden_dir(slice).join("MANIFEST.json"));
    (
        as_u64(m.get("count").expect("count")),
        as_u64(m.get("floor").expect("floor")),
    )
}

/// The case ids a slice's `deltas.json` names (empty when the file does not exist).
pub fn delta_ids(slice: &str) -> BTreeSet<String> {
    let path = golden_dir(slice).join("deltas.json");
    if !path.exists() {
        return BTreeSet::new();
    }
    match parse_file(&path) {
        Json::Obj(o) => o.iter().map(|(k, _)| k.clone()).collect(),
        other => panic!("deltas.json is not an object: {other:?}"),
    }
}

pub fn as_u64(v: &Json) -> u64 {
    match v {
        Json::Num(Num::U(n)) => *n,
        other => panic!("not an unsigned integer: {other:?}"),
    }
}

pub fn jstr<'a>(v: &'a Json, key: &str) -> &'a str {
    v.get(key)
        .and_then(Json::as_str)
        .unwrap_or_else(|| panic!("missing string `{key}`"))
}

pub fn jarr<'a>(v: &'a Json, key: &str) -> &'a [Json] {
    v.get(key)
        .and_then(Json::as_array)
        .unwrap_or_else(|| panic!("missing array `{key}`"))
}

/// `Some(&str)` when `key` is a string; `None` for absent or `null`.
pub fn jopt_str<'a>(v: &'a Json, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Json::as_str)
}

pub fn text_of(v: &Json) -> String {
    String::from_utf8(json::to_compact_bytes(v)).expect("utf8")
}

/// The seed of a case: its library entries and its `syncedAt`.
pub fn seed_of(case: &Json) -> (Vec<Json>, Option<u64>) {
    let seed = case.get("seed").expect("seed");
    let library = jarr(seed, "library").to_vec();
    let synced_at = seed.get("syncedAt").map(as_u64);
    (library, synced_at)
}

impl Fixture {
    /// [`Fixture::open`] against an explicit shutdown registry, so a test can cancel and drain it
    /// without touching the process-wide one.
    /// Opens an owner whose host is `owner_host` instead of the fixture's recorder.
    pub fn open_with_host_and_shutdown(
        &self,
        handle: Handle,
        shutdown: gamelib_core::shutdown::Shutdown,
        owner_host: Arc<dyn OwnerHost>,
    ) -> Owner {
        let clock: Arc<dyn Clock> = self.clock.clone();
        Owner::open_with_shutdown(
            self.host.clone(),
            &self.user_data,
            clock,
            owner_host,
            handle,
            shutdown,
        )
        .expect("open owner")
    }

    pub fn open_with_shutdown(
        &self,
        handle: Handle,
        shutdown: gamelib_core::shutdown::Shutdown,
    ) -> Owner {
        let clock: Arc<dyn Clock> = self.clock.clone();
        let owner_host: Arc<dyn OwnerHost> = self.recording.clone();
        Owner::open_with_shutdown(
            self.host.clone(),
            &self.user_data,
            clock,
            owner_host,
            handle,
            shutdown,
        )
        .expect("open owner")
    }
}

/// A one-entry library the persistence tests change.
pub fn game(app_id: &str) -> Json {
    parse_text(&format!(
        r#"{{"runner":"steam","app_name":"{app_id}","title":"Test Game {app_id}","art_cover":"","art_square":"","is_installed":false,"install":{{}},"canRunOffline":false}}"#
    ))
}

pub fn parse_text(text: &str) -> Json {
    json::parse(text.as_bytes()).expect("parse json text")
}

/// Prints a summary line past libtest's capture. `println!` is captured for a passing test, and the
/// plans' verify commands grep for these lines in a plain `cargo test` run; a direct write to the
/// stdout handle is not captured.
pub fn report(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

// ---------------------------------------------------------------------------------------------
// Reconcile and uninstall replays
// ---------------------------------------------------------------------------------------------

/// An `OwnerHost` that keeps pushes, status updates and notifications in the one order they were
/// delivered in, a notification as the oracle recorded it (`notification:show`, title and the text key).
pub struct Timeline {
    pub events: Mutex<Vec<(String, Vec<Value>)>>,
    pub logs: Mutex<Vec<String>>,
    pub platform: HostPlatform,
}

impl Timeline {
    pub fn new(platform: HostPlatform) -> Arc<Timeline> {
        Arc::new(Timeline {
            events: Mutex::new(Vec::new()),
            logs: Mutex::new(Vec::new()),
            platform,
        })
    }
    pub fn take(&self) -> Vec<(String, Vec<Value>)> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }
    pub fn log_lines(&self) -> Vec<String> {
        self.logs.lock().unwrap().clone()
    }
}

impl OwnerHost for Timeline {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        self.events
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
    fn notify(&self, n: Notification) {
        use gamelib_steampoll::host::NotifyText;
        let text = |t: &NotifyText| match t {
            NotifyText::Literal(s) => s.clone(),
            NotifyText::Key { key, .. } => key.clone(),
        };
        self.events.lock().unwrap().push((
            "notification:show".to_string(),
            vec![serde_json::json!({"title": text(&n.title), "body": text(&n.body)})],
        ));
    }
    fn send_frame(&self, channel: &str, args: Vec<Value>) {
        // The mirror writer's frames arrive on its own thread: not part of this ordered timeline.
        if channel == gamelib_steamlib::mirror::MIRROR_FRAME_CHANNEL {
            return;
        }
        self.events
            .lock()
            .unwrap()
            .push((format!("frame:{channel}"), args));
    }
    fn report_known_fix(&self, report: KnownFixReport) {
        self.events.lock().unwrap().push((
            "knownFixReport".to_string(),
            vec![serde_json::json!({
                "appId": report.app_id,
                "key": report.key,
                "op": report.op.as_str(),
                "detector": report.detector,
            })],
        ));
    }
    fn host_platform(&self) -> HostPlatform {
        self.platform
    }
    fn log(&self, line: &str) {
        self.logs.lock().unwrap().push(line.to_string());
    }
}

impl Fixture {
    /// [`Fixture::open`] against a host of the test's own.
    pub fn open_with_host(&self, handle: Handle, owner_host: Arc<dyn OwnerHost>) -> Owner {
        let clock: Arc<dyn Clock> = self.clock.clone();
        Owner::open(
            self.host.clone(),
            &self.user_data,
            clock,
            owner_host,
            handle,
        )
        .expect("open owner")
    }

    /// Writes `steam_metadata` as the TS oracle did: one `CacheStore.set` per appId, at the pinned clock.
    pub fn seed_metadata(&self, entries: &[(String, Json)]) {
        use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
        const META: CacheParams = CacheParams {
            store: "steam_metadata",
            lifespan_min: None,
            invalidate: InvalidateCheck::Never,
        };
        let clock: Arc<dyn Clock> = self.clock.clone();
        let view =
            CacheView::open(&self.host, &self.user_data, META, clock).expect("open metadata");
        for (app_id, entry) in entries {
            view.set(app_id, entry.clone()).expect("seed metadata");
        }
    }
}

/// `value` with every string leaf passed through `f` (object keys are left as they are).
pub fn map_strings(value: &Json, f: &dyn Fn(&str) -> String) -> Json {
    match value {
        Json::Str(s) => Json::Str(f(s)),
        Json::Arr(items) => Json::Arr(items.iter().map(|v| map_strings(v, f)).collect()),
        Json::Obj(o) => {
            let mut out = gamelib_store::json::Obj::new();
            for (k, v) in o.iter() {
                out.insert_js(k, map_strings(v, f));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

/// The metadata entries of a case's seed, `(appId, entry)` in the order the case lists them.
pub fn seed_metadata_of(case: &Json) -> Vec<(String, Json)> {
    match case.get("seed").and_then(|s| s.get("metadata")) {
        Some(Json::Obj(o)) => o.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => Vec::new(),
    }
}

/// A step's recorded pushes, status updates and notifications, in order.
pub fn golden_events(step: &Json) -> Vec<(String, Vec<Value>)> {
    jarr(step, "emits")
        .iter()
        .map(|e| {
            (
                jstr(e, "channel").to_string(),
                jarr(e, "args").iter().map(Json::to_value).collect(),
            )
        })
        .collect()
}

/// The reports the golden's Rust-side calls name, as the owner hands them to the shell.
pub fn golden_reports(step: &Json) -> Vec<(String, String, String, String)> {
    jarr(step, "rust")
        .iter()
        .filter(|r| jstr(r, "channel") == "knownfix_report_detected")
        .map(|r| {
            let a = &jarr(r, "args")[0];
            (
                jstr(a, "appId").to_string(),
                jstr(a, "key").to_string(),
                jstr(a, "op").to_string(),
                jstr(a, "detector").to_string(),
            )
        })
        .collect()
}

pub fn reports_of(reports: &[KnownFixReport]) -> Vec<(String, String, String, String)> {
    reports
        .iter()
        .map(|r| {
            (
                r.app_id.clone(),
                r.key.to_string(),
                r.op.as_str().to_string(),
                r.detector.to_string(),
            )
        })
        .collect()
}

/// `(count, floor)`-free sha of a store file's text with the profile root written as `<HOME>`.
pub fn sha_normalised(text: &str, home: &str) -> String {
    sha256_hex(&text.replace(home, "<HOME>"))
}

/// A string the owner holds, in the spelling the recordings use: the profile root is `<HOME>` and, on
/// Windows, a string that starts with `<HOME>` has its separators as the (POSIX) recording had them.
pub fn recorded_str(s: &str, home: &str) -> String {
    let swapped = s.replace(home, "<HOME>");
    if cfg!(windows) && swapped.starts_with("<HOME>") {
        swapped.replace('\\', "/")
    } else {
        swapped
    }
}

/// The inverse of [`recorded_str`], for a seed: `<HOME>` becomes the profile root and, on Windows, the
/// separators of a string that starts with `<HOME>` become the host's.
pub fn live_str(s: &str, home: &str) -> String {
    match s.strip_prefix("<HOME>") {
        Some(rest) if cfg!(windows) => format!("{home}{}", rest.replace('/', "\\")),
        _ => s.replace("<HOME>", home),
    }
}

/// The sha of a store file's text in the recorded spelling. On unix that is the raw text with the profile
/// root swapped (the stronger check). On Windows the text holds escaped backslashes, so the digest is taken
/// from the parsed file mapped through [`recorded_str`] and rendered as a store file is.
pub fn sha_recorded(text: &str, home: &str) -> String {
    if !cfg!(windows) {
        return sha_normalised(text, home);
    }
    let mapped = map_strings(&parse_text(text), &|s| recorded_str(s, home));
    sha256_hex(&String::from_utf8(json::to_store_bytes(&mapped)).expect("utf8"))
}

/// The `steam_library` text a step leaves when the owner writes `games`: the recorded file with its `games`
/// replaced, rendered as a store file is. It first asserts that the recorded file itself renders to the
/// recorded digest, so the expectation is tied to the recording and not to this crate's own writer. Every
/// recorded step has the digest of its recorded file, so where `games` is what the TS held the text is the
/// recorded one and where the owner deliberately writes more it is the text of that write.
pub fn library_text_after(step: &Json, games: &[Json]) -> String {
    let recorded = step
        .get("files")
        .and_then(|f| f.get("steam_library"))
        .expect("the recorded steam_library file");
    let rendered = String::from_utf8(json::to_store_bytes(recorded)).expect("utf8");
    assert_eq!(
        Some(sha256_hex(&rendered).as_str()),
        step.get("fileSha256")
            .and_then(|s| jopt_str(s, "steam_library")),
        "the recorded file renders to its recorded digest"
    );
    let Json::Obj(mut file) = recorded.clone() else {
        panic!("the recorded steam_library file is not an object");
    };
    file.insert_js("games", Json::Arr(games.to_vec()));
    String::from_utf8(json::to_store_bytes(&Json::Obj(file))).expect("utf8")
}

// How many writes reach each file

#[derive(Default)]
pub struct Counts {
    pub library: AtomicUsize,
    pub sync: AtomicUsize,
    pub metadata: AtomicUsize,
}

impl Counts {
    pub fn reset(&self) {
        for c in [&self.library, &self.sync, &self.metadata] {
            c.store(0, Ordering::SeqCst);
        }
    }
    pub fn of(&self, name: &str) -> usize {
        match name {
            "steam_library" => &self.library,
            "steam_sync" => &self.sync,
            _ => &self.metadata,
        }
        .load(Ordering::SeqCst)
    }
}

pub fn counting_host(counts: &Arc<Counts>) -> StoreHost {
    let counts = Arc::clone(counts);
    StoreHost::with_writer(Arc::new(move |path, bytes, durability| {
        match path.file_name().and_then(|n| n.to_str()) {
            Some("steam_library.json") => counts.library.fetch_add(1, Ordering::SeqCst),
            Some("steam_sync.json") => counts.sync.fetch_add(1, Ordering::SeqCst),
            Some("steam_metadata.json") => counts.metadata.fetch_add(1, Ordering::SeqCst),
            _ => 0,
        };
        write_atomic(path, bytes, durability)
    }))
}
