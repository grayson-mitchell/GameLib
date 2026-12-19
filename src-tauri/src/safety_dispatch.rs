//! Handlers for the two `safety_*` rustInvoke channels (Phase 82 D-07). Each validates through its
//! generated Args struct then passes straight to the Tauri-free `gamelib-safety` crate. No logging
//! of paths or titles (T-28-04): the crate's replies carry closed-set reasons and caller ids only.
//!
//! Phase 85 plan 15 (T-85-38): a removal can delete store files the shell owns (a reset deletes
//! `GamesConfig/` and `config.json`; an uninstall deletes `GamesConfig/<app>.json`). The store frame
//! worker is paused across the delete, and when the reply's outcome is `removed` or `failed` (a
//! failed removal may already have deleted an earlier target) every `app-data` target is evicted:
//! open stores at or under it take no more writes
//! (`StoreHost::evict_path`) and frames already queued for them are refused `evicted`
//! (`store_dispatch::evict_queued`), so neither the queue nor the exit drain recreates a deleted
//! settings file. A refused removal deleted nothing and evicts nothing.

use super::*;
use gamelib_gog::census::GogCensus;
use gamelib_gog::ctx::GogCtx;
use gamelib_legendary::census::LegendaryCensus;
use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_nile::ctx::NileCtx;
use gamelib_nile::library::census::NileCensus;
use gamelib_safety::census::{
    collect_known_installs, known_install_key, title_for_known_key, CensusSource,
};
use gamelib_safety::wire::Known;
use gamelib_sideload::ctx::SideloadCtx;
use gamelib_sideload::library::SideloadCensus;
use gamelib_steamlib::census::SteamCensus;
use gamelib_steamlib::owner::Owner;
use std::path::PathBuf;

/// The five stores' own contexts a census reads (92.3-13). Each is `None` until its store's context is installed; a census over a
/// set with a hole is `None` (fail closed: a store nobody read is a store that may hold the folder).
pub(crate) struct CensusStores<'a> {
    pub(crate) legendary: Option<&'a LegendaryCtx>,
    pub(crate) gog: Option<&'a GogCtx>,
    pub(crate) nile: Option<&'a NileCtx>,
    pub(crate) sideload: Option<&'a SideloadCtx>,
    pub(crate) steam: Option<&'a Owner>,
}

/// Runs `f` over the five census sources in the order Epic, GOG, Amazon, sideload, Steam (the order of `known_installs` in the
/// answer, nothing else). `None` when any store has no context yet.
fn with_sources<R>(
    stores: &CensusStores<'_>,
    f: impl FnOnce(&[&dyn CensusSource]) -> R,
) -> Option<R> {
    let legendary = LegendaryCensus(stores.legendary?);
    let gog = GogCensus(stores.gog?);
    let nile = NileCensus(stores.nile?);
    let sideload = SideloadCensus(stores.sideload?);
    let steam = SteamCensus(stores.steam?);
    let sources: [&dyn CensusSource; 5] = [&legendary, &gog, &nile, &sideload, &steam];
    Some(f(&sources))
}

/// The removal census of `runner`'s game `app_name` over `stores`: every other store's install, the game itself left out
/// (`self_key = <runner>:<appName>`, 92.2-21 `## Census contract`). `None` is "a source could not be read", sent as
/// `knownInstalls: null`, which the guard refuses (`known-installs-unreadable`).
pub(crate) fn census_over(
    stores: &CensusStores<'_>,
    runner: &str,
    app_name: &str,
) -> Option<Vec<Known>> {
    let self_key = known_install_key(runner, app_name);
    with_sources(stores, |sources| {
        collect_known_installs(sources, Some(&self_key))
    })
    .flatten()
}

/// Every installed game over `stores`, none left out: what a Steam route's removal facts carry (the Steam crate drops the
/// game's own entry). `None` is "a source could not be read", as [`census_over`].
pub(crate) fn census_all(stores: &CensusStores<'_>) -> Option<Vec<Known>> {
    with_sources(stores, |sources| collect_known_installs(sources, None)).flatten()
}

/// The title of the game each key of `known` names, for the refusal notice (`knownTitles`): the key-to-title object. A key whose
/// title cannot be placed is left out, as the TypeScript left it.
pub(crate) fn titles_over(stores: &CensusStores<'_>, known: &[Known]) -> Value {
    let mut titles = serde_json::Map::new();
    with_sources(stores, |sources| {
        for item in known {
            if let Some(title) = title_for_known_key(sources, &item.key) {
                titles.insert(item.key.clone(), Value::String(title));
            }
        }
    });
    Value::Object(titles)
}

/// [`census_over`] over the process's installed contexts.
pub(crate) fn census_for(runner: &str, app_name: &str) -> Option<Vec<Known>> {
    with_installed_stores(|stores| census_over(stores, runner, app_name))
}

/// [`titles_over`] over the process's installed contexts.
pub(crate) fn titles_for(known: &[Known]) -> Value {
    with_installed_stores(|stores| titles_over(stores, known))
}

/// Runs `f` over the process's installed contexts; a store with no context yet is a `None` field of the set.
pub(crate) fn with_installed_stores<R>(f: impl FnOnce(&CensusStores<'_>) -> R) -> R {
    let owner = gamelib_steamlib::dispatch::facade::current();
    let stores = CensusStores {
        legendary: crate::legendary_dispatch::legendary_ctx().map(|c| &**c),
        gog: crate::gog_dispatch::gog_ctx().map(|c| &**c),
        nile: crate::nile_dispatch::nile_ctx().map(|c| &**c),
        sideload: crate::sideload_dispatch::sideload_ctx().map(|c| &**c),
        steam: owner.as_ref(),
    };
    f(&stores)
}

/// One removal or move op that reads a census: the runner whose game goes, the argument that holds the census object and whether
/// that object also carries `knownTitles` (the crates' `deny_unknown_fields` decide: Epic's move and Amazon's move take none).
struct CensusOp {
    op: &'static str,
    runner: &'static str,
    /// The index of the argument that carries `knownInstalls`: the third argument of the GOG and Amazon ops, the one object of the
    /// Epic move and the sideload uninstall (whose app name is its `appName`).
    slot: usize,
    titles: bool,
}

/// Every op that deletes or moves an install folder under the census guard. `legendary_uninstall`, `nile_uninstall` and the two
/// force-uninstalls delete no install folder through the guard, so none takes one.
const CENSUS_OPS: &[CensusOp] = &[
    CensusOp {
        op: "gog_uninstall",
        runner: "gog",
        slot: 2,
        titles: true,
    },
    CensusOp {
        op: "gog_move_install",
        runner: "gog",
        slot: 2,
        titles: true,
    },
    CensusOp {
        op: "legendary_move_install",
        runner: "legendary",
        slot: 0,
        titles: false,
    },
    CensusOp {
        op: "nile_move_install",
        runner: "nile",
        slot: 2,
        titles: false,
    },
    CensusOp {
        op: "sideload_uninstall",
        runner: "sideload",
        slot: 0,
        titles: true,
    },
];

/// The app name a census op's arguments name: the first argument as text, or its `appName`.
fn app_name_of(args: &[Value]) -> Option<&str> {
    let first = args.first()?;
    first
        .as_str()
        .or_else(|| first.get("appName").and_then(Value::as_str))
}

/// The injection (92.3-13, T-92.3-38): for a removal or move op, the arguments the sidecar sent with the census the shell built
/// from all five stores. Any `knownInstalls` or `knownTitles` the sidecar sent is dropped first, so a removal never runs on a census
/// the sidecar supplied; a call whose app name cannot be read gets `knownInstalls: null` (refused). `None` only for an op that
/// takes no census. An argument that is not the shape the op reads is left for the op's own decode, which refuses it with the fixed
/// `<op>:bad-args`. `protectedRoots` stay the sidecar's, passed through (82 FND-02 D-08).
pub(crate) fn inject_census(op: &str, args: &[Value]) -> Option<Vec<Value>> {
    with_installed_stores(|stores| inject_census_over(stores, op, args))
}

/// [`inject_census`] over given contexts.
pub(crate) fn inject_census_over(
    stores: &CensusStores<'_>,
    op: &str,
    args: &[Value],
) -> Option<Vec<Value>> {
    let spec = CENSUS_OPS.iter().find(|c| c.op == op)?;
    let known = app_name_of(args).and_then(|app| census_over(stores, spec.runner, app));
    let mut out = args.to_vec();
    let Some(slot) = out.get_mut(spec.slot).and_then(Value::as_object_mut) else {
        return Some(out);
    };
    slot.remove("knownInstalls");
    slot.remove("knownTitles");
    match known {
        Some(known) => {
            if spec.titles {
                slot.insert("knownTitles".to_string(), titles_over(stores, &known));
            }
            slot.insert(
                "knownInstalls".to_string(),
                serde_json::to_value(&known).unwrap_or(Value::Null),
            );
        }
        None => {
            slot.insert("knownInstalls".to_string(), Value::Null);
        }
    }
    Some(out)
}

pub(crate) fn rpc_safety_check_removal(args: &[Value]) -> Result<Value, String> {
    SafetyCheckRemovalArgs::from_args(args)?;
    gamelib_safety::dispatch("safety_check_removal", args)
}

pub(crate) fn rpc_safety_remove_tree(args: &[Value]) -> Result<Value, String> {
    SafetyRemoveTreeArgs::from_args(args)?;
    // Held until the eviction below is done: no queued store write lands between the two. Only a
    // removal that holds an `app-data` target can delete a store file, so any other removal (a game
    // install or a Wine prefix, possibly many GB) must not stop every store from persisting for the
    // length of the delete (B-WR-04).
    let _paused = has_app_data_target(args).then(crate::store_dispatch::pause_for_removal);
    let reply = gamelib_safety::dispatch("safety_remove_tree", args)?;
    for target in removed_app_data_targets(args, &reply) {
        crate::store_boot::host().evict_path(&target);
        crate::store_dispatch::evict_queued(&target);
    }
    Ok(reply)
}

/// Whether the request names an `app-data` target, the only kind that can delete a store file.
fn has_app_data_target(args: &[Value]) -> bool {
    args.first()
        .and_then(|req| req.get("targets"))
        .and_then(Value::as_array)
        .is_some_and(|targets| {
            targets
                .iter()
                .any(|t| t.get("kind").and_then(Value::as_str) == Some("app-data"))
        })
}

/// The `app-data` target paths of a removal whose outcome is `removed` or `failed`; none for a
/// `refused` one, which deleted nothing. A `failed` removal may have deleted an earlier target, and
/// eviction is idempotent and cheap (a later open reads the files as they are), so over-evicting on
/// a partial result is harmless where under-evicting lets a queued write recreate the file the user
/// just reset (B-WR-05).
fn removed_app_data_targets(args: &[Value], reply: &Value) -> Vec<PathBuf> {
    if !matches!(
        reply.get("outcome").and_then(Value::as_str),
        Some("removed" | "failed")
    ) {
        return Vec::new();
    }
    args.first()
        .and_then(|req| req.get("targets"))
        .and_then(Value::as_array)
        .map(|targets| {
            targets
                .iter()
                .filter(|t| t.get("kind").and_then(Value::as_str) == Some("app-data"))
                .filter_map(|t| t.get("path").and_then(Value::as_str))
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::store_dispatch::{Config, Dispatcher, EventSink, LogSink};
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::{Origin, StoreHost};
    use gamelib_store::json::{parse, Json};
    use gamelib_store::ops::Op;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::fs;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    fn request(targets: Value) -> Vec<Value> {
        vec![json!({ "targets": targets, "knownInstalls": [], "protectedRoots": [] })]
    }

    fn app_data(id: &str, path: &Path, root: &Path) -> Value {
        json!({ "id": id, "path": path.to_string_lossy(), "kind": "app-data",
                "trustRoot": root.to_string_lossy() })
    }

    #[test]
    fn safety_removed_app_data_targets_are_listed_for_a_removed_or_failed_outcome() {
        let args = request(json!([
            { "id": "a", "path": "/x/GamesConfig", "kind": "app-data", "trustRoot": "/x" },
            { "id": "b", "path": "/x/pfx", "kind": "prefix" },
            { "id": "c", "path": "/x/config.json", "kind": "app-data", "trustRoot": "/x" }
        ]));
        for outcome in ["removed", "failed"] {
            assert_eq!(
                removed_app_data_targets(&args, &json!({ "outcome": outcome })),
                vec![
                    PathBuf::from("/x/GamesConfig"),
                    PathBuf::from("/x/config.json")
                ],
                "{outcome}"
            );
        }
        assert!(removed_app_data_targets(&args, &json!({ "outcome": "refused" })).is_empty());
        assert!(removed_app_data_targets(&args, &json!({})).is_empty());
        assert!(removed_app_data_targets(&[], &json!({ "outcome": "removed" })).is_empty());
    }

    #[test]
    fn safety_only_a_request_with_an_app_data_target_pauses_the_store_worker() {
        let with = request(json!([
            { "id": "a", "path": "/x/pfx", "kind": "prefix" },
            { "id": "b", "path": "/x/GamesConfig", "kind": "app-data", "trustRoot": "/x" }
        ]));
        assert!(has_app_data_target(&with));
        let without = request(json!([
            { "id": "a", "path": "/x/pfx", "kind": "prefix" },
            { "id": "b", "path": "/x/game", "kind": "install" }
        ]));
        assert!(!has_app_data_target(&without));
        assert!(!has_app_data_target(&[]));
        assert!(!has_app_data_target(&[json!({})]));
    }

    /// A dispatcher over `home` (every family is Rust's, 85-21), and the events it answered.
    fn rig(home: &FakeHome, host: &Arc<StoreHost>) -> (Arc<Dispatcher>, Arc<Mutex<Vec<Value>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let e = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |v| e.lock().unwrap().push(v));
        let log: LogSink = Arc::new(|_| {});
        let dispatcher = Dispatcher::new(
            Arc::clone(host),
            Config {
                user_data: home.root().to_path_buf(),
            },
            Shutdown::new(),
            sink,
            log,
        );
        (dispatcher, events)
    }

    fn replace_frame(seq: u64, store: &str, body: &str) -> Value {
        json!({ "kind": "store", "seq": seq, "store": store, "op": "replace", "valueJson": body })
    }

    fn send(d: &Arc<Dispatcher>, v: Value) {
        let len = serde_json::to_string(&v).unwrap().len();
        d.enqueue(len, v);
    }

    /// Waits until the host's event queue has run everything queued so far. The dispatcher posts
    /// each answer through `host.post`, so `wait_idle` alone can return before it reaches `events`.
    fn delivered(host: &StoreHost) {
        let (tx, rx) = std::sync::mpsc::channel();
        host.post(Box::new(move || {
            let _ = tx.send(());
        }));
        rx.recv_timeout(Duration::from_secs(10))
            .expect("the host's event queue drained");
    }

    fn obj(text: &str) -> gamelib_store::json::Obj {
        match parse(text.as_bytes()).unwrap() {
            Json::Obj(o) => o,
            _ => unreachable!(),
        }
    }

    /// T-85-38 end to end on one dispatcher and host: an open document and a queued write for
    /// it, a real `remove_tree` of its directory under the pause, then the eviction. The queued
    /// write is refused `evicted`, the open store refuses writes, the drain recreates nothing, and a
    /// write sent after the eviction (a new game config) is applied.
    #[test]
    fn safety_a_removed_app_data_target_evicts_open_and_queued_stores_and_nothing_is_recreated() {
        let home = FakeHome::new("gamelib-safety-evict-");
        let host = Arc::new(StoreHost::new());
        let (dispatcher, events) = rig(&home, &host);
        let games = home.root().join("GamesConfig");
        let doc = games.join("480.json");
        let body = r#"{"480":{"maxSharpness":1},"version":"v2","explicit":true}"#;
        send(&dispatcher, replace_frame(1, "GamesConfig/480", body));
        assert!(dispatcher.wait_idle(Duration::from_secs(10)));
        assert!(doc.is_file());
        let open = host.open_doc("GamesConfig/480", doc.clone()).unwrap();

        // Paused: a write queued now is not applied before the removal and the eviction.
        let pause = dispatcher.pause(Duration::from_secs(5));
        send(&dispatcher, replace_frame(2, "GamesConfig/480", body));
        send(
            &dispatcher,
            replace_frame(3, "settings/global", r#"{"version":"v2"}"#),
        );
        let args = request(json!([app_data("settings", &games, home.root())]));
        let reply = gamelib_safety::dispatch("safety_remove_tree", &args).unwrap();
        assert_eq!(reply["outcome"], "removed");
        let targets = removed_app_data_targets(&args, &reply);
        assert_eq!(targets, vec![games.clone()]);
        for t in &targets {
            assert_eq!(host.evict_path(t), 1);
            assert_eq!(
                dispatcher.evict_queued(t),
                1,
                "only the GamesConfig frame is doomed"
            );
        }
        drop(pause);
        assert!(dispatcher.wait_idle(Duration::from_secs(10)));

        assert!(
            !doc.exists(),
            "the queued write did not recreate the deleted document"
        );
        assert!(
            home.root().join("config.json").is_file(),
            "an unrelated store still writes"
        );
        delivered(&host);
        let answers: Vec<(u64, String, Option<String>)> = events
            .lock()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["originSeq"].as_u64().unwrap(),
                    e["op"].as_str().unwrap().to_string(),
                    e["reason"].as_str().map(str::to_string),
                )
            })
            .collect();
        assert_eq!(
            answers,
            vec![
                (1, "applied".to_string(), None),
                (2, "refused".to_string(), Some("evicted".to_string())),
                (3, "applied".to_string(), None),
            ]
        );
        // The store that was open refuses writes and creates nothing.
        assert!(open.apply(Op::Replace(obj(body)), Origin::Rust).is_err());
        assert!(!doc.exists());

        // A write sent after the eviction is a new document: it is applied.
        send(&dispatcher, replace_frame(4, "GamesConfig/480", body));
        assert!(dispatcher.wait_idle(Duration::from_secs(10)));
        assert!(doc.is_file());
    }

    #[test]
    fn safety_a_refused_removal_evicts_nothing() {
        let home = FakeHome::new("gamelib-safety-evict-");
        let host = Arc::new(StoreHost::new());
        let (dispatcher, events) = rig(&home, &host);
        let config = home.root().join("config.json");
        send(
            &dispatcher,
            replace_frame(1, "settings/global", r#"{"version":"v2"}"#),
        );
        assert!(dispatcher.wait_idle(Duration::from_secs(10)));
        // The trust root itself is refused (`is-trust-root`): nothing is deleted.
        let args = request(json!([app_data("config", home.root(), home.root())]));
        let reply = gamelib_safety::dispatch("safety_remove_tree", &args).unwrap();
        assert_eq!(reply["outcome"], "refused");
        assert!(removed_app_data_targets(&args, &reply).is_empty());
        assert!(config.is_file());
        send(
            &dispatcher,
            replace_frame(2, "settings/global", r#"{"version":"v2","a":1}"#),
        );
        assert!(dispatcher.wait_idle(Duration::from_secs(10)));
        delivered(&host);
        let last = events.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last["op"], "applied");
    }

    /// The production entry with no host installed and no dispatcher configured (a unit test of
    /// this module): the removal still runs and nothing panics.
    #[test]
    fn safety_rpc_remove_tree_without_a_configured_dispatcher_still_removes() {
        let home = FakeHome::new("gamelib-safety-evict-");
        let target = home.root().join("GamesConfig");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("1.json"), "{}").unwrap();
        let reply =
            rpc_safety_remove_tree(&request(json!([app_data("s", &target, home.root())]))).unwrap();
        assert_eq!(reply["outcome"], "removed");
        assert!(!target.exists());
    }

    // ---- the removal census the shell builds (92.3-13, T-92.3-38, T-92.3-39) ----
    //
    // Isolated by default (the two-profile rule's first half): every store lives under one `FakeHome`, with synthetic installs. The
    // populated real-profile arm is the operator's: `92.3-HUMAN-UAT.md` item 4, pending.

    use crate::legendary_dispatch::tests::{launch_over_with_emitter, SeenFrames};
    use gamelib_steamlib::owner::{KnownFixReport, OwnerHost};
    use gamelib_steamlib::persist::PersistClass;

    /// An owner host that does nothing: the census reads the owner's entries and nothing else.
    struct QuietHost;

    impl OwnerHost for QuietHost {
        fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
        fn notify(&self, _n: gamelib_steampoll::host::Notification) {}
        fn send_frame(&self, _channel: &str, _args: Vec<Value>) {}
        fn report_known_fix(&self, _report: KnownFixReport) {}
        fn log(&self, _line: &str) {}
    }

    /// A frontend emitter that keeps every message (the refusal notice goes to the renderer), so a test reads what the user saw.
    struct Emit(SeenFrames);

    impl gamelib_core::emitter::FrontendEmitter for Emit {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((channel.to_string(), args));
        }
    }

    fn library_entry(app: &str, title: &str, install: Value) -> Json {
        Json::from(json!({
            "app_name": app, "title": title, "is_installed": true, "install": install
        }))
    }

    /// The five stores over one fake home, each holding one synthetic install; `sideload_exe` is the sideloaded game's executable.
    pub(crate) struct Stores {
        pub(crate) legendary: Arc<LegendaryCtx>,
        pub(crate) gog: Arc<GogCtx>,
        pub(crate) nile: Arc<NileCtx>,
        pub(crate) sideload: Arc<SideloadCtx>,
        pub(crate) steam: Owner,
        seen: SeenFrames,
    }

    impl Stores {
        pub(crate) fn borrowed(&self) -> CensusStores<'_> {
            CensusStores {
                legendary: Some(&self.legendary),
                gog: Some(&self.gog),
                nile: Some(&self.nile),
                sideload: Some(&self.sideload),
                steam: Some(&self.steam),
            }
        }
    }

    /// One install in every store: Epic `legendary:l1`, GOG `gog:g1`, Amazon `nile:n1`, Steam `steam:440` and the sideloaded
    /// `sideload:s1`, whose executable is `sideload_exe`.
    pub(crate) fn five_stores(home: &FakeHome, gog_folder: &str, sideload_exe: &str) -> Stores {
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let root = home.root();
        let legendary = crate::legendary_dispatch::tests::bare_ctx(home);
        legendary.library().library.insert(
            "l1".to_string(),
            library_entry(
                "l1",
                "Epic One",
                json!({ "install_path": "/games/epic/l1" }),
            ),
        );
        let gog = crate::gog_dispatch::tests::bare_ctx(home);
        {
            let mut library = gog.library().lock();
            library.library.insert(
                "g1".to_string(),
                Json::from(json!({ "app_name": "g1", "title": "GOG One", "is_installed": false, "install": {} })),
            );
            library.installed_games.insert(
                "g1".to_string(),
                Json::from(json!({ "appName": "g1", "install_path": gog_folder })),
            );
        }
        let nile = crate::nile_dispatch::tests::bare_ctx(home);
        nile.library().lock().library.insert(
            "n1".to_string(),
            library_entry(
                "n1",
                "Amazon One",
                json!({ "install_path": "/games/amazon/n1" }),
            ),
        );
        let dir = root.join("userData").join("sideload_apps");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("library.json"),
            json!({ "games": [{
                "runner": "sideload", "app_name": "s1", "title": "Sideload One",
                "install": { "executable": sideload_exe, "platform": "linux", "is_dlc": false },
                "is_installed": true, "canRunOffline": true
            }] })
            .to_string(),
        )
        .unwrap();
        let sideload = Arc::new(crate::sideload_dispatch::build_ctx(
            launch_over_with_emitter(root, None, Some(Arc::new(Emit(Arc::clone(&seen))))),
            gamelib_sideload::ctx::Platform::Linux,
        ));
        let steam = Owner::open_with_shutdown(
            Arc::new(StoreHost::new()),
            &root.join("steamUserData"),
            Arc::new(gamelib_core::clock::SystemClock),
            Arc::new(QuietHost),
            gamelib_steampoll::runtime::handle(),
            Shutdown::new(),
        )
        .expect("a steam owner over the fake home");
        steam.replace_entries(
            vec![library_entry(
                "440",
                "Steam One",
                json!({ "install_path": "/games/steam/440" }),
            )],
            PersistClass::Skip,
        );
        Stores {
            legendary,
            gog,
            nile,
            sideload,
            steam,
            seen,
        }
    }

    fn pairs(known: &[Known]) -> Vec<(&str, &str)> {
        known
            .iter()
            .map(|k| (k.key.as_str(), k.path.as_str()))
            .collect()
    }

    #[test]
    fn safety_census_over_all_five_stores_leaves_the_removed_game_out_and_keeps_the_source_order() {
        let home = FakeHome::new("gamelib-census-five-");
        let stores = five_stores(&home, "/games/gog/g1", "/games/side/s1/run");
        let borrowed = stores.borrowed();
        // GOG's `g1` is the game removed: the other four stores answer, in the order Epic, Amazon, sideload, Steam.
        let known = census_over(&borrowed, "gog", "g1").expect("every store readable");
        assert_eq!(
            pairs(&known),
            vec![
                ("legendary:l1", "/games/epic/l1"),
                ("nile:n1", "/games/amazon/n1"),
                ("sideload:s1", "/games/side/s1"),
                ("steam:440", "/games/steam/440"),
            ]
        );
        // The same app name under another runner stays: only `<runner>:<appName>` is excluded.
        let all = census_over(&borrowed, "legendary", "g1").expect("readable");
        assert_eq!(all.len(), 5);
        let titles = titles_over(&borrowed, &known);
        assert_eq!(titles["legendary:l1"], json!("Epic One"));
        assert_eq!(titles["sideload:s1"], json!("Sideload One"));
        assert_eq!(titles["steam:440"], json!("Steam One"));
    }

    #[test]
    fn safety_census_is_none_when_a_store_is_missing_or_a_list_cannot_be_read() {
        let home = FakeHome::new("gamelib-census-unreadable-");
        let stores = five_stores(&home, "/games/gog/g1", "/games/side/s1/run");
        // A store with no context yet is a store nobody read.
        let mut hole = stores.borrowed();
        hole.steam = None;
        assert!(census_over(&hole, "gog", "g1").is_none());
        // A malformed entry (no app name) in one store's list makes the whole census unreadable.
        stores.nile.library().lock().library.insert(
            "bad".to_string(),
            Json::from(json!({ "is_installed": true })),
        );
        assert!(census_over(&stores.borrowed(), "gog", "g1").is_none());
    }

    /// The three stores whose library map is filled by an async boot task, before that task ran (97.3 review WR-31): the
    /// installs their `installed.json` names are in the census anyway, and a file that cannot be read is `None`, never "no
    /// installs".
    #[test]
    fn safety_census_before_the_boot_load_reads_the_installed_records_and_fails_closed() {
        let home = FakeHome::new("gamelib-census-boot-");
        let stores = five_stores(&home, "/games/gog/g1", "/games/side/s1/run");
        // As at boot: nothing loaded in any of the three.
        stores.legendary.library().library.clear();
        {
            let mut library = stores.gog.library().lock();
            library.library.clear();
            library.installed_games.clear();
        }
        stores.nile.library().lock().library.clear();
        let files = [
            (
                &stores.legendary.paths.installed_json,
                json!({ "l2": { "install_path": "/games/epic/l2", "title": "Epic Two" } }),
            ),
            (
                &stores.gog.paths.installed_json,
                json!({ "installed": [{ "appName": "g2", "install_path": "/games/gog/g2" }] }),
            ),
            (
                &stores.nile.paths.installed_json,
                json!([{ "id": "n2", "path": "/games/amazon/n2" }]),
            ),
        ];
        for (path, records) in &files {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, records.to_string()).unwrap();
        }
        // nile's `library.json` is unreadable, so no boot load would ever fill its map.
        fs::write(&stores.nile.paths.library_json, "{ truncated").unwrap();
        let known = census_over(&stores.borrowed(), "sideload", "s1").expect("readable");
        assert_eq!(
            pairs(&known),
            vec![
                ("legendary:l2", "/games/epic/l2"),
                ("gog:g2", "/games/gog/g2"),
                ("nile:n2", "/games/amazon/n2"),
                ("steam:440", "/games/steam/440"),
            ]
        );
        for (path, records) in &files {
            fs::write(path, "{ truncated").unwrap();
            assert!(
                census_over(&stores.borrowed(), "sideload", "s1").is_none(),
                "a corrupt {} was read as no installs",
                path.display()
            );
            fs::write(path, records.to_string()).unwrap();
        }
    }

    /// Every census op, as the sidecar would send it with a census of its own.
    fn sidecar_calls() -> Vec<(&'static str, Vec<Value>)> {
        let theirs = json!([{ "key": "sidecar:made-up", "path": "/anywhere" }]);
        vec![
            (
                "gog_uninstall",
                vec![
                    json!("g1"),
                    json!({}),
                    json!({ "knownInstalls": theirs, "knownTitles": { "sidecar:made-up": "X" }, "protectedRoots": ["/p"] }),
                ],
            ),
            (
                "gog_move_install",
                vec![
                    json!("g1"),
                    json!("/new"),
                    json!({ "knownInstalls": theirs }),
                ],
            ),
            (
                "legendary_move_install",
                vec![json!({ "appName": "l1", "newInstallPath": "/new", "knownInstalls": theirs })],
            ),
            (
                "nile_move_install",
                vec![
                    json!("n1"),
                    json!("/new"),
                    json!({ "knownInstalls": theirs, "protectedRoots": ["/p"] }),
                ],
            ),
            (
                "sideload_uninstall",
                vec![
                    json!({ "appName": "s1", "deleteFiles": true, "knownInstalls": theirs, "knownTitles": { "sidecar:made-up": "X" } }),
                ],
            ),
        ]
    }

    #[test]
    fn safety_a_census_the_sidecar_sent_is_replaced_by_the_shells_in_every_removal_and_move_op() {
        let home = FakeHome::new("gamelib-census-inject-");
        let stores = five_stores(&home, "/games/gog/g1", "/games/side/s1/run");
        let borrowed = stores.borrowed();
        for (op, args) in sidecar_calls() {
            let out = inject_census_over(&borrowed, op, &args).unwrap_or_else(|| panic!("{op}"));
            assert_eq!(out.len(), args.len(), "{op}: the arity is the sidecar's");
            let slot = out
                .iter()
                .find(|a| a.get("knownInstalls").is_some())
                .expect(op);
            let installs = slot["knownInstalls"].as_array().expect(op);
            assert_eq!(installs.len(), 4, "{op}: the other four stores' installs");
            assert!(
                !installs.iter().any(|k| k["key"] == "sidecar:made-up"),
                "{op}: the sidecar's census was used"
            );
            let titled = slot.get("knownTitles").is_some();
            assert_eq!(
                titled,
                matches!(
                    op,
                    "gog_uninstall" | "gog_move_install" | "sideload_uninstall"
                ),
                "{op}: knownTitles only where the crate reads them"
            );
            if titled {
                assert!(slot["knownTitles"].get("sidecar:made-up").is_none(), "{op}");
            }
        }
        // `protectedRoots` stay the sidecar's, passed through (82 FND-02 D-08).
        let (op, args) = &sidecar_calls()[3];
        let out = inject_census_over(&borrowed, op, args).unwrap();
        assert_eq!(out[2]["protectedRoots"], json!(["/p"]));
    }

    #[test]
    fn safety_an_unreadable_census_is_sent_as_null_and_nile_move_install_refuses_to_move() {
        let home = FakeHome::new("gamelib-census-null-");
        let stores = five_stores(&home, "/games/gog/g1", "/games/side/s1/run");
        let mut hole = stores.borrowed();
        hole.sideload = None;
        for (op, args) in sidecar_calls() {
            let out = inject_census_over(&hole, op, &args).unwrap();
            let slot = out
                .iter()
                .find(|a| a.get("knownInstalls").is_some())
                .expect(op);
            assert!(slot["knownInstalls"].is_null(), "{op}");
            assert!(slot.get("knownTitles").is_none(), "{op}");
        }
        // The Amazon move over that census moves nothing (delta `nile-move-refuses-without-a-census`): the old folder stays.
        let old = home.root().join("Games").join("Amazon").join("n1");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("data.bin"), b"x").unwrap();
        stores.nile.library().lock().library.insert(
            "n1".to_string(),
            library_entry(
                "n1",
                "Amazon One",
                json!({ "install_path": old.to_string_lossy() }),
            ),
        );
        let (op, args) = sidecar_calls().remove(3);
        let injected = inject_census_over(&hole, op, &args).unwrap();
        assert!(injected[2]["knownInstalls"].is_null());
        let answer = crate::nile_dispatch::rpc_nile_op_over(
            Some(&stores.nile),
            op,
            &injected,
            || panic!("nile_move_install takes no runner host"),
            || panic!("nile_move_install takes no prepare host"),
        )
        .unwrap();
        assert_eq!(answer["status"], json!("error"), "{answer:?}");
        assert!(
            old.join("data.bin").is_file(),
            "nothing moved or was deleted"
        );
    }

    /// The five-store refusal, on an isolated populated profile: removing a sideloaded app whose folder holds ANOTHER store's install
    /// is refused, names that game's title in the notice and deletes nothing.
    #[test]
    fn safety_a_sideload_removal_whose_folder_holds_another_stores_install_is_refused_and_names_that_game(
    ) {
        let home = FakeHome::new("gamelib-census-refusal-");
        let side_folder = home.root().join("Games").join("Side");
        let gog_folder = side_folder.join("gog-inside");
        fs::create_dir_all(&gog_folder).unwrap();
        fs::write(gog_folder.join("g.dat"), b"x").unwrap();
        let exe = side_folder.join("run.sh");
        fs::write(&exe, b"#!/bin/sh\n").unwrap();
        let stores = five_stores(&home, &gog_folder.to_string_lossy(), &exe.to_string_lossy());
        let args = vec![json!({ "appName": "s1", "deleteFiles": true, "protectedRoots": [] })];
        let injected = inject_census_over(&stores.borrowed(), "sideload_uninstall", &args).unwrap();
        assert_eq!(
            injected[0]["knownTitles"]["gog:g1"],
            json!("GOG One"),
            "the census names the GOG game's title"
        );
        let answer = crate::sideload_dispatch::rpc_sideload_op_over(
            Some(&stores.sideload),
            "sideload_uninstall",
            &injected,
            || panic!("an uninstall takes no host"),
        )
        .unwrap();
        assert_eq!(answer["refused"], json!(true), "{answer:?}");
        assert!(gog_folder.join("g.dat").is_file(), "nothing was deleted");
        assert!(exe.is_file(), "the sideloaded game's own files stay too");
        let frames = stores.seen.lock().unwrap();
        let notice = frames
            .iter()
            .find(|(channel, _)| channel == "removalRefusedNotice")
            .expect("the refusal notice was sent");
        assert_eq!(notice.1[0]["otherTitle"], json!("GOG One"));
    }

    #[test]
    fn safety_a_sideload_removal_whose_folder_holds_no_other_install_passes_the_guard() {
        let home = FakeHome::new("gamelib-census-pass-");
        let side_folder = home.root().join("Games").join("Lonely");
        fs::create_dir_all(&side_folder).unwrap();
        let exe = side_folder.join("run.sh");
        fs::write(&exe, b"#!/bin/sh\n").unwrap();
        // The GOG install lives elsewhere, so the folder holds nobody else.
        let stores = five_stores(&home, "/games/gog/g1", &exe.to_string_lossy());
        let args = vec![json!({ "appName": "s1", "deleteFiles": true, "protectedRoots": [] })];
        let injected = inject_census_over(&stores.borrowed(), "sideload_uninstall", &args).unwrap();
        let answer = crate::sideload_dispatch::rpc_sideload_op_over(
            Some(&stores.sideload),
            "sideload_uninstall",
            &injected,
            || panic!("an uninstall takes no host"),
        )
        .unwrap();
        assert!(
            answer.get("refused").is_none_or(|v| v == &json!(false)),
            "{answer:?}"
        );
        assert!(!side_folder.exists(), "the game's own folder went");
    }

    #[test]
    fn safety_a_census_over_the_process_with_no_context_installed_is_null_not_empty() {
        // The process-wide contexts are unset in a unit test: the production composer fails closed.
        assert!(census_for("gog", "g1").is_none());
        assert_eq!(titles_for(&[]), json!({}));
        let (op, args) = &sidecar_calls()[0];
        let out = inject_census(op, args).expect("a census op");
        assert!(out[2]["knownInstalls"].is_null());
        assert!(inject_census("gog_repair", &[json!("g1")]).is_none());
    }
}
