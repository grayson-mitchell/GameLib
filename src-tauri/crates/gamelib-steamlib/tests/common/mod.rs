//! Shared fixtures for the steamlib tests: a fake profile, a pinned clock, a recording host and the
//! golden loaders.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::CacheView;
use gamelib_steamlib::owner::{HostPlatform, Owner, OwnerHost};
use gamelib_steamlib::persist::{STEAM_LIBRARY, STEAM_SYNC};
use gamelib_steampoll::host::Notification;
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
    pub notes: Mutex<Vec<Notification>>,
    pub logs: Mutex<Vec<String>>,
    pub platform: HostPlatform,
}

impl Recording {
    pub fn new(platform: HostPlatform) -> Arc<Recording> {
        Arc::new(Recording {
            emits: Mutex::new(Vec::new()),
            notes: Mutex::new(Vec::new()),
            logs: Mutex::new(Vec::new()),
            platform,
        })
    }
    pub fn take_emits(&self) -> Vec<(String, Vec<Value>)> {
        std::mem::take(&mut *self.emits.lock().unwrap())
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
