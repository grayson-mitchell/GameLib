//! The gog store accessors (92-14, T-92-70): the five caches keep their TS lifespans, each `gog_store` file opens
//! through its row in the shared store table, and a write goes through the host per key as `Origin::Rust`.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::launch_ctx_timed;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_store::host::{OpSummary, Origin, StoreChange};
use gamelib_store::json::Json;
use gamelib_store::table::{row_for_key, table};
use gamelib_testutil::FakeHome;

/// 2026-12-12T00:00:00Z.
const START_MS: u64 = 1_796_947_200_000;
const MINUTE_MS: u64 = 60 * 1000;

struct Fixture {
    _home: FakeHome,
    clock: Arc<FixedClock>,
    ctx: GogCtx,
}

fn fixture() -> Fixture {
    let home = FakeHome::new("gog-stores-");
    let root = home.root().to_path_buf();
    let clock = Arc::new(FixedClock::new(START_MS));
    let launch = launch_ctx_timed(&root, &root, Shutdown::new(), None, None, clock.clone());
    let ctx = GogCtx::new(
        launch,
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Linux,
    );
    Fixture {
        _home: home,
        clock,
        ctx,
    }
}

fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

/// The lifespans of `gog/stores.ts`: `undefined` is the `CacheStore` default of 360 minutes, `null` is no expiry.
const LIFESPANS: [(GogCache, &str, Option<u64>); 5] = [
    (GogCache::ApiInfo, "gog_api_info", Some(360)),
    (GogCache::Library, "gog_library", None),
    (GogCache::Achievements, "gog_achievements", None),
    (GogCache::InstallInfo, "gog_install_info", Some(360)),
    (
        GogCache::PlaytimeSyncQueue,
        "gog_playtime_sync_queue",
        Some(360),
    ),
];

#[test]
fn the_five_caches_carry_the_ts_names_and_lifespans() {
    assert_eq!(GogCache::ALL.len(), LIFESPANS.len());
    for (which, name, lifespan) in LIFESPANS {
        let params = which.params();
        assert_eq!(params.store, name);
        assert_eq!(params.lifespan_min, lifespan, "{name}");
    }
}

#[test]
fn an_expiring_cache_drops_an_entry_after_360_minutes_and_the_others_never_do() {
    for (which, name, lifespan) in LIFESPANS {
        let fx = fixture();
        let view = cache(&fx.ctx, which).unwrap_or_else(|_| panic!("{name} opens"));
        view.set("k", text("v")).unwrap();
        assert_eq!(view.get_opt("k"), Some(text("v")), "{name}: fresh");

        fx.clock.advance(359 * MINUTE_MS);
        assert_eq!(view.get_opt("k"), Some(text("v")), "{name}: 359 minutes");

        fx.clock.advance(2 * MINUTE_MS);
        match lifespan {
            Some(_) => {
                assert_eq!(view.get_opt("k"), None, "{name}: 361 minutes");
                // Both keys went: the value and its timestamp.
                assert!(!view.has("k"), "{name}: the value is deleted");
            }
            None => {
                fx.clock.advance(10 * 365 * 24 * 60 * MINUTE_MS);
                assert_eq!(view.get_opt("k"), Some(text("v")), "{name}: never expires");
            }
        }
    }
}

#[test]
fn every_gog_store_file_and_cache_has_its_row_and_no_row_is_missing() {
    let mut files: Vec<String> = GogStore::ALL.iter().map(|s| s.row_key()).collect();
    files.sort();
    let mut table_files: Vec<String> = table()
        .iter()
        .filter(|r| r.dir == "gog_store")
        .map(|r| r.key.clone())
        .collect();
    table_files.sort();
    assert_eq!(files, table_files, "the gog_store rows are the four stores");
    let mut caches: Vec<String> = GogCache::ALL
        .iter()
        .map(|c| format!("store_cache/{}", c.params().store))
        .collect();
    caches.sort();
    let mut table_caches: Vec<String> = table()
        .iter()
        .filter(|r| r.key.starts_with("store_cache/gog_"))
        .map(|r| r.key.clone())
        .collect();
    table_caches.sort();
    assert_eq!(
        caches, table_caches,
        "the gog cache rows are the five caches"
    );
    // `auth.json` is gogdl's, never a store.
    assert!(row_for_key("gog_store/auth").is_none());
}

/// Opens every gog file and cache once and reads it back: a missing file is an empty store.
#[test]
fn each_gog_store_opens_through_its_row() {
    let fx = fixture();
    for which in GogStore::ALL {
        let opened = store(&fx.ctx, which).unwrap_or_else(|_| panic!("{} opens", which.name()));
        assert_eq!(opened.get("absent"), None, "{}", which.name());
    }
    for which in GogCache::ALL {
        assert!(cache(&fx.ctx, which).is_ok(), "{}", which.params().store);
    }
}

type Seen = Arc<Mutex<Vec<(OpSummary, Origin)>>>;

fn watch(store: &gamelib_store::host::Store) -> Seen {
    let seen: Seen = Arc::default();
    let sink = seen.clone();
    store.on_change(Box::new(move |change: &StoreChange| {
        sink.lock()
            .unwrap()
            .push((change.op.clone(), change.origin));
    }));
    seen
}

fn wait_for_events(seen: &Seen, count: usize) -> Vec<(OpSummary, Origin)> {
    let started = Instant::now();
    loop {
        let now = seen.lock().unwrap().clone();
        if now.len() >= count {
            return now;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{} of {count} change events arrived",
            now.len()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_gog_store_write_is_one_key_as_origin_rust() {
    let fx = fixture();
    let config = store(&fx.ctx, GogStore::Config).unwrap();
    let seen = watch(&config);
    config.set("userData.username", text("someone")).unwrap();
    let events = wait_for_events(&seen, 1);
    assert_eq!(
        events,
        vec![(
            OpSummary::Set {
                key: "userData.username".to_string()
            },
            Origin::Rust
        )]
    );
    // The same handle is shared: a second accessor call sees the write.
    let again = store(&fx.ctx, GogStore::Config).unwrap();
    assert_eq!(again.get("userData.username"), Some(text("someone")));
    assert!(fx.ctx.paths.store_dir.join("config.json").exists());
}

#[test]
fn a_cache_write_is_two_keys_as_origin_rust() {
    let fx = fixture();
    let view = cache(&fx.ctx, GogCache::InstallInfo).unwrap();
    // The cache's own file, opened again through the host, is the same shared store: watch it.
    let engine = &fx.ctx.launch.engine;
    let shared = engine
        .host
        .open_cache(
            &engine.paths.user_data.join("store_cache"),
            "gog_install_info",
        )
        .unwrap();
    let seen = watch(&shared);
    view.set("1313144493", text("info")).unwrap();
    let events = wait_for_events(&seen, 2);
    assert_eq!(
        events,
        vec![
            (
                OpSummary::Set {
                    key: "1313144493".to_string()
                },
                Origin::Rust
            ),
            (
                OpSummary::Set {
                    key: "__timestamp.1313144493".to_string()
                },
                Origin::Rust
            ),
        ]
    );
}

/// Pins what `open_row` does with a corrupt `saveTimestamps.json` (the TS store sets `clearInvalidConfig: true`).
///
/// **A difference 92-22 owns.** The TS store resets an unparseable file to empty and carries on, so the next save-sync
/// timestamp write succeeds. The host never overwrites a file it could not read (FND-06, 85 D-05): the store opens
/// read-only (`read_only()` is set), reads as empty, copies the bytes aside as `saveTimestamps.corrupt.<time>.json`
/// and refuses every write with `PermissionDenied` until the file is readable again. So the save-sync flow must treat a
/// refused timestamp write as a failure it survives (and say nothing about the path), where the TS never met one.
#[test]
fn a_corrupt_save_timestamps_file_opens_read_only_and_is_never_overwritten() {
    let fx = fixture();
    std::fs::create_dir_all(&fx.ctx.paths.store_dir).unwrap();
    let path = fx.ctx.paths.store_dir.join("saveTimestamps.json");
    let corrupt = "{ this is not json";
    std::fs::write(&path, corrupt).unwrap();

    let opened = store(&fx.ctx, GogStore::SaveTimestamps).expect("a corrupt file still opens");
    assert!(opened.read_only().is_some(), "it opens read-only");
    assert_eq!(opened.get("1000000001"), None, "it reads as empty");
    let refused = opened.set("1000000001", text("1")).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        corrupt,
        "the corrupt bytes stay where they were"
    );
    let copies: Vec<_> = std::fs::read_dir(&fx.ctx.paths.store_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("saveTimestamps.corrupt.") && n.ends_with(".json"))
        .collect();
    assert_eq!(copies.len(), 1, "one copy aside: {copies:?}");
    let copy = fx.ctx.paths.store_dir.join(&copies[0]);
    assert_eq!(std::fs::read_to_string(copy).unwrap(), corrupt);
}
