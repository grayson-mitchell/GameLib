//! Replays `golden/reconcile` (21 cases) and the four `init` cases of `golden/resume` against the owner's
//! reconcile.
//!
//! The reconcile cases run over real manifests: each step writes the ACFs of its world into a fake profile
//! (the native library `<HOME>/steam-lib`, the Steam bottle, the legacy bridge bottle) and the owner reads
//! them back through `gamelib-steamfiles`, exactly as it reads a user's. The oracle records the profile root
//! as `<HOME>`, so a seed's `<HOME>` is the fake profile's root going in and the root is `<HOME>` again on
//! every string compared coming out. Paths are compared as the oracle recorded them (POSIX): on Windows the
//! separators of a string that starts with `<HOME>` are swapped on the way in and out (`live_str`,
//! `recorded_str`), and a file's digest is taken from the parsed file in the recorded spelling
//! (`sha_recorded`), so every replay runs on every OS.
//!
//! What a step is replayed as:
//!
//! - `refreshInstallState` is `ReconcileMode::Focus`; `restoreLocalSteamLibrary` is
//!   `ReconcileMode::RestoreLocal` (the owner always holds the library, so both of the oracle's
//!   arms are one push of every entry followed by the diff).
//! - `init` is the resume surface alone, with the cache-load pushes (one per stored game) set aside:
//!   the owner serves the store at open and the renderer hydrates from it, so boot pushes only what it
//!   surfaces (Pitfall 10). This is the init() parity subset.
//!
//! The one thing the owner does that the TS boot did not is run the install-state diff once at boot (A6,
//! the delta `boot-runs-install-diff`). `boot_is_the_surface_then_the_diff_the_goldens_compose` checks it
//! against an expectation built only from the goldens: the init step, then the focus step the oracle
//! recorded after it. The diff's clear keeps the resume marker over a native manifest that is not fully
//! installed where the TS wrote `install: {}` (the delta `reconcile-clear-keeps-the-resume-marker`, quick
//! 261204-wqi), and the expected bytes of a step that moves are derived from its frozen recording
//! (`reconcile_replay::derive_step`).

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::reconcile::{
    InstalledMap, ReconcileFs, ReconcileInput, ReconcileMode, SteampollFs, RECONCILE_BOUND_MS,
};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_store::json::Json;
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// The count the test carries itself (the oracle's `RECONCILE_FLOOR`): lowering `MANIFEST.json` alone
/// cannot weaken it.
const RECONCILE_FLOOR: usize = 21;
/// The `init` cases of `golden/resume`.
const RESUME_INIT_FLOOR: usize = 4;
/// An app on the bridge allowlist (`BRIDGE_APP` of the oracle).
const BRIDGE_APP: &str = "206060";
const APP: &str = "1000";
/// The recorded reconcile cases whose library bytes the owner writes where the TS did not: the boot surface
/// persists the marker it pushes (the delta `surface-persists-the-marker`, quick 261203-chy). Any difference
/// from a recorded digest in a case named neither here nor in [`CLEAR_KEEPS_MARKER_CASES`] fails the replay.
const SURFACE_PERSIST_CASES: [&str; 3] = [
    "reconcile--crash-mid-install-incomplete",
    "reconcile--crash-mid-update-incomplete",
    "reconcile--init-sequence",
];
/// The recorded reconcile cases where the diff's clear keeps the resume marker over a native manifest that is
/// not fully installed, where the TS wrote `install: {}` (the delta `reconcile-clear-keeps-the-resume-marker`,
/// quick 261204-wqi). The replay derives their expectation from the recording and asserts that exactly these
/// cases move.
const CLEAR_KEEPS_MARKER_CASES: [&str; 1] = ["reconcile--crash-mid-update-incomplete"];

// ---------------------------------------------------------------------------------------------
// Counting the writes that reach each file
// ---------------------------------------------------------------------------------------------

/// The value writes (not the `__timestamp.` frames of the same write) the TS made to one store.
fn ts_value_writes(step: &Json, store: &str) -> usize {
    jarr(step, "storeWrites")
        .iter()
        .filter(|w| jstr(w, "store") == store && !jstr(w, "key").starts_with("__timestamp."))
        .count()
}

// ---------------------------------------------------------------------------------------------
// The shared compare
// ---------------------------------------------------------------------------------------------

/// `value` with the profile root written as `<HOME>`.
fn norm_value(value: &Value, home: &str) -> Value {
    match value {
        Value::String(s) => Value::String(recorded_str(s, home)),
        Value::Array(items) => Value::Array(items.iter().map(|v| norm_value(v, home)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), norm_value(v, home)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn norm_events(events: Vec<(String, Vec<Value>)>, home: &str) -> Vec<(String, Vec<Value>)> {
    events
        .into_iter()
        .map(|(channel, args)| (channel, args.iter().map(|a| norm_value(a, home)).collect()))
        .collect()
}

/// The files of a store as text, for the "did the bytes move" rule of the write counts.
fn texts(fx: &Fixture) -> HashMap<&'static str, Option<String>> {
    ["steam_library", "steam_sync", "steam_metadata"]
        .into_iter()
        .map(|name| (name, fx.file_text(name)))
        .collect()
}

/// What one replayed step left behind, compared with what the oracle recorded for the step.
struct Expect<'a> {
    id: &'a str,
    n: usize,
    step: &'a Json,
    home: &'a str,
    /// The library the step must leave: the recorded `libraryAfter`, or its derivation for a named delta.
    library: &'a [Json],
    /// The case is a named delta: its library bytes may differ from the recording.
    delta: bool,
}

impl Expect<'_> {
    fn library(&self, owner: &Owner) {
        let held: Vec<Json> = owner
            .snapshot()
            .games
            .iter()
            .map(|e| map_strings(e, &|s| recorded_str(s, self.home)))
            .collect();
        assert_eq!(
            held.as_slice(),
            self.library,
            "{}: step {}: library",
            self.id,
            self.n
        );
    }

    fn events(&self, got: Vec<(String, Vec<Value>)>, want: Vec<(String, Vec<Value>)>) {
        assert_eq!(
            norm_events(got, self.home),
            want,
            "{}: step {}: pushes, statuses and notifications in order",
            self.id,
            self.n
        );
    }

    /// The bytes of every file the oracle digested, and how many writes reached each.
    ///
    /// A reconcile writes the library once however many entries it corrected (the writes coalesce), where
    /// the TS wrote once per correction; so the count is "one write if the bytes moved and the TS wrote,
    /// none otherwise".
    ///
    /// The library's expected bytes are the recorded file with its `games` replaced by the expected library
    /// (what the oracle recorded as `libraryAfter`, or its derivation). For a case that is not a named delta that must be the
    /// recorded digest, so a difference cannot pass unnamed; a delta writes the bytes of its own write,
    /// once. Returns whether this step's library bytes differ from the recording.
    fn files(
        &self,
        fx: &Fixture,
        counts: &Counts,
        before: &HashMap<&'static str, Option<String>>,
    ) -> bool {
        let sha = self.step.get("fileSha256").expect("fileSha256");
        let mut differs = false;
        for (name, store) in [
            ("steam_library", "store_cache/steam_library"),
            ("steam_sync", "store_cache/steam_sync"),
            ("steam_metadata", "store_cache/steam_metadata"),
        ] {
            let now = fx.file_text(name);
            let recorded = jopt_str(sha, name).map(str::to_string);
            let want_sha = if name == "steam_library" {
                let text = library_text_after(self.step, self.library);
                let built = Some(sha256_hex(&text));
                differs = built != recorded;
                assert!(
                    self.delta || !differs,
                    "{}: step {}: the library bytes differ from the recording and no deltas.json names the case",
                    self.id,
                    self.n
                );
                built
            } else {
                recorded
            };
            assert_eq!(
                now.as_deref().map(|t| sha_recorded(t, self.home)),
                want_sha,
                "{}: step {}: bytes of {name}",
                self.id,
                self.n
            );
            let want = if now == before[name] {
                0
            } else if self.delta && name == "steam_library" {
                1
            } else {
                ts_value_writes(self.step, store).min(1)
            };
            assert_eq!(
                counts.of(name),
                want,
                "{}: step {}: writes of {name}",
                self.id,
                self.n
            );
        }
        counts.reset();
        differs
    }
}

// ---------------------------------------------------------------------------------------------
// The world a reconcile step runs over: real manifests in a fake profile
// ---------------------------------------------------------------------------------------------

mod world {
    use std::fs;
    use std::path::{Path, PathBuf};

    use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};

    use super::*;

    pub struct Acf {
        pub app_id: String,
        pub installdir: String,
        pub size_on_disk: String,
        pub buildid: Option<String>,
        pub state_flags: u64,
    }

    pub struct World {
        pub native: Vec<Acf>,
        pub bottle: Option<Vec<Acf>>,
        pub bridge: Option<Vec<Acf>>,
        pub scan_unavailable: bool,
        pub live_polls: Vec<String>,
    }

    fn acfs_of(list: &Json) -> Vec<Acf> {
        list.as_array()
            .expect("an array of manifests")
            .iter()
            .map(|a| Acf {
                app_id: jstr(a, "appId").to_string(),
                installdir: jstr(a, "installdir").to_string(),
                size_on_disk: jstr(a, "sizeOnDisk").to_string(),
                buildid: jopt_str(a, "buildid").map(str::to_string),
                state_flags: as_u64(a.get("stateFlags").expect("stateFlags")),
            })
            .collect()
    }

    pub fn world_of(input: &Json) -> World {
        let w = input.get("world").expect("world");
        World {
            native: w.get("native").map(acfs_of).unwrap_or_default(),
            bottle: w.get("bottle").map(acfs_of),
            bridge: w.get("bridge").map(acfs_of),
            scan_unavailable: w.get("scanUnavailable") == Some(&Json::Bool(true)),
            live_polls: w
                .get("livePolls")
                .and_then(Json::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    pub fn steam_root(home: &Path) -> PathBuf {
        home.join("Steam")
    }

    fn native_dir(home: &Path) -> PathBuf {
        home.join("steam-lib").join("steamapps")
    }

    fn bottle_dir(home: &Path, bottle: &str) -> PathBuf {
        home.join("Library")
            .join("Application Support")
            .join("CrossOver")
            .join("Bottles")
            .join(bottle)
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
    }

    pub fn bottle_root(home: &Path) -> PathBuf {
        bottle_dir(home, "GameLibSteam")
    }

    pub fn bridge_root(home: &Path) -> PathBuf {
        bottle_dir(home, "GameLibSteamBridge")
    }

    fn write_acfs(dir: &Path, acfs: &[Acf]) {
        fs::create_dir_all(dir).expect("create steamapps");
        for entry in fs::read_dir(dir).expect("read steamapps").flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("appmanifest_")
            {
                fs::remove_file(entry.path()).expect("clear manifest");
            }
        }
        for a in acfs {
            write_app_manifest(
                dir,
                &AppManifestParams {
                    app_id: a.app_id.clone(),
                    installdir: a.installdir.clone(),
                    name: format!("Test Game {}", a.app_id),
                    size_on_disk: a.size_on_disk.clone(),
                    buildid: a.buildid.clone(),
                    last_owner: None,
                    state_flags: Some(a.state_flags.to_string()),
                    bytes: None,
                    beta_key: None,
                    installed_depots: Vec::new(),
                },
                1_700_000_000,
            )
            .expect("write manifest");
        }
    }

    /// Writes the world and returns the roots a call over it is given. A bottle or bridge root is `Some`
    /// only when the world provisions it, as the TS provisions its bottles.
    pub fn write_world(home: &Path, w: &World) -> PollRoots {
        let steamapps = steam_root(home).join("steamapps");
        fs::create_dir_all(&steamapps).expect("create steam root");
        let vdf = steamapps.join("libraryfolders.vdf");
        // A manifest scan that cannot be answered: the library list is a directory, so reading it is an
        // I/O failure (not an absent file), which the install-state readers refuse to take as "nothing".
        let _ = fs::remove_file(&vdf);
        let _ = fs::remove_dir(&vdf);
        if w.scan_unavailable {
            fs::create_dir_all(&vdf).expect("a directory where the list should be");
        } else {
            let lib = home.join("steam-lib");
            // A VDF string escapes its backslashes, which only a Windows path has.
            let path = lib.display().to_string().replace('\\', "\\\\");
            fs::write(
                &vdf,
                format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{path}\"\n}}\n}}\n"),
            )
            .expect("write libraryfolders.vdf");
        }
        write_acfs(&native_dir(home), &w.native);
        let bottle = w.bottle.as_ref().map(|acfs| {
            write_acfs(&bottle_root(home), acfs);
            bottle_root(home)
        });
        let bridge = w.bridge.as_ref().map(|acfs| {
            write_acfs(&bridge_root(home), acfs);
            bridge_root(home)
        });
        PollRoots {
            steam_root: steam_root(home).to_string_lossy().into_owned(),
            bottle_steamapps_root: bottle.map(|p| p.to_string_lossy().into_owned()),
            bridge_steamapps_root: bridge.map(|p| p.to_string_lossy().into_owned()),
        }
    }
}

mod reconcile_replay {
    use super::world::*;
    use super::*;

    /// The oracle runs `flipped-to-installed-linux-host` on a Linux host; the host is not recorded in the
    /// case, only in the platform the install reports.
    fn platform_of(id: &str) -> HostPlatform {
        if id.contains("linux-host") {
            HostPlatform::Linux
        } else {
            HostPlatform::Mac
        }
    }

    fn op_of(step: &Json) -> &str {
        jstr(
            step.get("input").expect("input").get("op").expect("op"),
            "op",
        )
    }

    /// A seed with the profile root in place of `<HOME>`.
    fn seeded(fx: &Fixture, case: &Json, home: &str) {
        let denorm = |s: &str| live_str(s, home);
        let (library, synced_at) = seed_of(case);
        let library: Vec<Json> = library.iter().map(|e| map_strings(e, &denorm)).collect();
        fx.seed(&library, synced_at);
        let metadata: Vec<(String, Json)> = seed_metadata_of(case)
            .iter()
            .map(|(k, v)| (k.clone(), map_strings(v, &denorm)))
            .collect();
        if !metadata.is_empty() {
            fx.seed_metadata(&metadata);
        }
    }

    fn input_for(roots: PollRoots, mode: ReconcileMode) -> ReconcileInput {
        let mut input = ReconcileInput::new(roots, mode);
        input.bridge_allowlist = vec![BRIDGE_APP.to_string()];
        input
    }

    /// How many `pushGameToLibrary` leading a boot step's pushes the TS cache load made (one per stored
    /// game): the owner pushes none of them.
    fn drop_cache_load(
        mut want: Vec<(String, Vec<Value>)>,
        stored: usize,
    ) -> Vec<(String, Vec<Value>)> {
        assert!(want.len() >= stored, "the cache load pushed every game");
        for (channel, _) in want.iter().take(stored) {
            assert_eq!(channel, "pushGameToLibrary", "the cache load is pushes");
        }
        want.drain(..stored);
        want
    }

    /// One step's expectation, derived from its recording.
    pub struct Derived {
        pub library: Vec<Json>,
        pub events: Vec<(String, Vec<Value>)>,
        /// The derivation changed the recorded library or events.
        pub changed: bool,
    }

    /// Whether an entry is `is_installed: false` with `install: {}`, the TS's only clear.
    fn cleared_to_nothing(is_installed: Option<&Json>, install: Option<&Json>) -> bool {
        is_installed == Some(&Json::Bool(false)) && install == Some(&parse_text("{}"))
    }

    /// The delta `reconcile-clear-keeps-the-resume-marker`, derived from the recording alone. In a
    /// `refreshInstallState` or `restoreLocalSteamLibrary` step, an app the TS cleared to `install: {}` from
    /// `is_installed: true` (in `before`) whose native manifests in the step's world are not fully installed
    /// (one without bit 4, none with it) keeps `install: {steamResumePending: true}` instead, in the library
    /// and in every push of it in that cleared shape. A restore push of a flipped app still shows it installed,
    /// so it is left alone. An `init` step comes back as recorded.
    pub fn derive_step(step: &Json, before: &[Json]) -> Derived {
        let mut library = jarr(step, "libraryAfter").to_vec();
        let mut events = golden_events(step);
        let op = op_of(step);
        if op != "refreshInstallState" && op != "restoreLocalSteamLibrary" {
            return Derived {
                library,
                events,
                changed: false,
            };
        }
        let native: Vec<(String, u64)> = step
            .get("input")
            .and_then(|i| i.get("world"))
            .and_then(|w| w.get("native"))
            .and_then(Json::as_array)
            .map(|acfs| {
                acfs.iter()
                    .map(|a| {
                        (
                            jstr(a, "appId").to_string(),
                            as_u64(a.get("stateFlags").expect("stateFlags")),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let incomplete_natively = |app: &str| {
            let flags: Vec<u64> = native
                .iter()
                .filter(|(id, _)| id == app)
                .map(|(_, f)| *f)
                .collect();
            flags.iter().any(|f| f & 4 == 0) && !flags.iter().any(|f| f & 4 != 0)
        };
        let was_installed = |app: &str| {
            before
                .iter()
                .find(|e| jopt_str(e, "app_name") == Some(app))
                .and_then(|e| e.get("is_installed"))
                == Some(&Json::Bool(true))
        };
        let marker = parse_text(r#"{"steamResumePending":true}"#);
        let mut qualifying: Vec<String> = Vec::new();
        for entry in &mut library {
            let app = jstr(entry, "app_name").to_string();
            if !cleared_to_nothing(entry.get("is_installed"), entry.get("install"))
                || !was_installed(&app)
                || !incomplete_natively(&app)
            {
                continue;
            }
            let Json::Obj(o) = entry else {
                panic!("{app}: a library entry is not an object");
            };
            o.insert_js("install", marker.clone());
            qualifying.push(app);
        }
        for (channel, args) in &mut events {
            if channel != "pushGameToLibrary" {
                continue;
            }
            let Some(Value::Object(pushed)) = args.first_mut() else {
                continue;
            };
            let app = pushed
                .get("app_name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if qualifying.iter().any(|q| q == app)
                && pushed.get("is_installed") == Some(&Value::Bool(false))
                && pushed.get("install") == Some(&Value::Object(serde_json::Map::new()))
            {
                pushed.insert("install".to_string(), marker.to_value());
            }
        }
        Derived {
            library,
            events,
            changed: !qualifying.is_empty(),
        }
    }

    /// What a replay compared.
    pub struct Replayed {
        pub steps: usize,
        /// The steps whose library bytes differ from the recording.
        pub differing: usize,
        /// The derivation of `reconcile-clear-keeps-the-resume-marker` changed some step.
        pub derived: bool,
    }

    /// Replays one case step by step.
    pub async fn replay(id: &str, case: &Json) -> Replayed {
        let counts = Arc::new(Counts::default());
        let platform = platform_of(id);
        let fx = Fixture::with_host(counting_host(&counts), platform);
        let home = fx.home.root().to_string_lossy().into_owned();
        seeded(&fx, case, &home);
        let mut before = texts(&fx);
        counts.reset();
        let timeline = Timeline::new(platform);
        let owner = fx.open_with_host(Handle::current(), timeline.clone());

        let fs: Arc<dyn ReconcileFs> = Arc::new(SteampollFs);
        let mut compared = 0;
        let mut differing = 0;
        let mut derived_any = false;
        let mut library_before = seed_of(case).0;
        for (n, step) in jarr(case, "steps").iter().enumerate() {
            let input = step.get("input").expect("input");
            let world = world_of(input);
            let roots = write_world(fx.home.root(), &world);
            let derived = derive_step(step, &library_before);
            derived_any |= derived.changed;
            library_before = jarr(step, "libraryAfter").to_vec();
            let want = derived.events;
            let expect = Expect {
                id,
                n,
                step,
                home: &home,
                library: &derived.library,
                delta: SURFACE_PERSIST_CASES.contains(&id)
                    || CLEAR_KEEPS_MARKER_CASES.contains(&id),
            };
            match op_of(step) {
                "init" => {
                    // The parity subset: the surface alone, over the same disk.
                    let token = CancellationToken::new();
                    let deadline = Instant::now() + Duration::from_millis(RECONCILE_BOUND_MS);
                    owner
                        .resume_surface(&fs, &roots, &[], deadline, &token)
                        .await;
                    let stored = jarr(step, "libraryAfter").len();
                    expect.events(timeline.take(), drop_cache_load(want, stored));
                }
                op @ ("refreshInstallState" | "restoreLocalSteamLibrary") => {
                    let mode = if op == "refreshInstallState" {
                        ReconcileMode::Focus
                    } else {
                        ReconcileMode::RestoreLocal
                    };
                    let reply = owner
                        .reconcile_with(Arc::clone(&fs), input_for(roots, mode))
                        .await;
                    assert!(reply.complete, "{id}: step {n}: every root was read");
                    assert_eq!(
                        reply.skipped, world.scan_unavailable,
                        "{id}: step {n}: only an unreadable scan skips the pass"
                    );
                    expect.events(timeline.take(), want);
                    // The Mac arch check follows a native flip to installed unless a live poll owns the
                    // app: the oracle shows the call, the live-poll filter is the shim's.
                    let verdict_called = jarr(step, "rust")
                        .iter()
                        .any(|r| jstr(r, "channel") == "steampoll_mac_arch_verdict");
                    if verdict_called {
                        assert_eq!(reply.flipped_native, [APP], "{id}: step {n}: arch check");
                    } else {
                        assert!(
                            reply.flipped_native.is_empty() || !world.live_polls.is_empty(),
                            "{id}: step {n}: an arch check the oracle did not make"
                        );
                    }
                }
                other => panic!("{id}: step {n}: an op this replay does not know: {other}"),
            }
            assert!(
                owner.flush(Duration::from_secs(10)),
                "{id}: step {n}: flush"
            );
            expect.library(&owner);
            if expect.files(&fx, &counts, &before) {
                differing += 1;
            }
            before = texts(&fx);
            compared += 1;
        }
        Replayed {
            steps: compared,
            differing,
            derived: derived_any,
        }
    }

    /// Boot, once, over the world of a case's first step: the surface and then the diff. Returns the
    /// owner's library, the pushes in order and the reply.
    pub async fn boot_once(
        id: &str,
        case: &Json,
    ) -> (
        Vec<Json>,
        Vec<(String, Vec<Value>)>,
        String,
        gamelib_steamlib::reconcile::ReconcileReply,
    ) {
        let fx = Fixture::new(HostPlatform::Mac);
        let home = fx.home.root().to_string_lossy().into_owned();
        seeded(&fx, case, &home);
        let timeline = Timeline::new(HostPlatform::Mac);
        let owner = fx.open_with_host(Handle::current(), timeline.clone());
        let world = world_of(jarr(case, "steps")[0].get("input").expect("input"));
        let roots = write_world(fx.home.root(), &world);
        let reply = owner
            .reconcile_with(Arc::new(SteampollFs), input_for(roots, ReconcileMode::Boot))
            .await;
        assert!(reply.complete, "{id}: boot");
        assert!(owner.flush(Duration::from_secs(10)), "{id}: flush");
        let library = owner
            .snapshot()
            .games
            .iter()
            .map(|e| map_strings(e, &|s| recorded_str(s, &home)))
            .collect();
        (library, norm_events(timeline.take(), &home), home, reply)
    }

    pub fn is_init(step: &Json) -> bool {
        op_of(step) == "init"
    }

    pub fn is_focus(step: &Json) -> bool {
        op_of(step) == "refreshInstallState"
    }

    pub fn dropped(want: Vec<(String, Vec<Value>)>, stored: usize) -> Vec<(String, Vec<Value>)> {
        drop_cache_load(want, stored)
    }
}

#[tokio::test]
async fn the_focus_reconcile_flips_one_entry_to_uninstalled() {
    // The tracer: one entry the oracle's disk no longer backs, corrected by one focus reconcile from the
    // manifests on disk, one push, and the oracle's bytes.
    let cases = slice_cases("reconcile");
    let (id, case) = cases
        .iter()
        .find(|(id, _)| id == "reconcile--flipped-to-uninstalled")
        .expect("the tracer case is recorded");
    let compared = reconcile_replay::replay(id, case).await.steps;
    assert_eq!(compared, 1);
    let step = &jarr(case, "steps")[0];
    let after = &jarr(step, "libraryAfter")[0];
    assert_eq!(after.get("is_installed"), Some(&Json::Bool(false)));
    assert_eq!(after.get("install"), Some(&parse_text("{}")));
    assert_eq!(jarr(step, "emits").len(), 1, "one correction is one push");
}

#[tokio::test]
async fn golden_reconcile_replays_every_recorded_case() {
    let cases = slice_cases("reconcile");
    let (count, floor) = manifest("reconcile");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(cases.len() as u64 >= floor);
    assert!(
        cases.len() >= RECONCILE_FLOOR,
        "the test's own floor is {RECONCILE_FLOOR}"
    );
    let mut compared = 0;
    let mut moved: Vec<String> = Vec::new();
    for (id, case) in &cases {
        let replayed = reconcile_replay::replay(id, case).await;
        if SURFACE_PERSIST_CASES.contains(&id.as_str())
            || CLEAR_KEEPS_MARKER_CASES.contains(&id.as_str())
        {
            assert!(
                replayed.differing > 0,
                "{id}: a named delta differs from the recording in at least one step"
            );
        }
        if replayed.derived {
            moved.push(id.clone());
        }
        compared += 1;
    }
    assert_eq!(compared, cases.len());
    // The delta is not vacuous, and no unnamed case moves under it.
    moved.sort_unstable();
    assert_eq!(
        moved, CLEAR_KEEPS_MARKER_CASES,
        "the cases reconcile-clear-keeps-the-resume-marker derives"
    );
    report(&format!(
        "golden reconcile: compared {compared} floor {}",
        cases.len()
    ));
}

#[tokio::test]
async fn an_unreadable_size_is_withheld_and_does_not_stop_the_pass() {
    // The delta `reconcile-withholds-an-unreadable-size`: the TS threw on the first manifest like this and
    // skipped every entry after it; the owner flips the entry with no install_size and carries on (quick
    // 261204-qz4). A real `0` is still `0 B`.
    use world::{write_world, Acf, World};
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[game("1000"), game("2000"), game("3000"), game("4000")],
        Some(PINNED_NOW_MS),
    );
    let owner = fx.open(Handle::current());
    let acf = |id: &str, size: &str| Acf {
        app_id: id.to_string(),
        installdir: format!("G{id}"),
        size_on_disk: size.to_string(),
        buildid: Some("1".to_string()),
        state_flags: 4,
    };
    let world = World {
        native: vec![
            acf("1000", "not-a-size"),
            acf("2000", "2048"),
            acf("3000", ""),
            acf("4000", "0"),
        ],
        bottle: None,
        bridge: None,
        scan_unavailable: false,
        live_polls: Vec::new(),
    };
    let roots = write_world(fx.home.root(), &world);
    let reply = owner
        .reconcile(ReconcileInput::new(roots, ReconcileMode::Focus))
        .await;
    assert!(reply.complete && !reply.skipped);
    assert_eq!(reply.upserts.len(), 4, "every entry is corrected");
    let size = |id: &str| {
        owner.get(id).and_then(|e| {
            e.get("install")
                .and_then(|i| i.get("install_size").cloned())
        })
    };
    for id in ["1000", "3000"] {
        let entry = owner.get(id).expect("the entry");
        assert_eq!(
            entry.get("is_installed"),
            Some(&Json::Bool(true)),
            "{id}: installed"
        );
        let path = entry
            .get("install")
            .and_then(|i| i.get("install_path"))
            .and_then(Json::as_str)
            .unwrap_or_default();
        assert!(!path.is_empty(), "{id}: an install path");
        assert_eq!(size(id), None, "{id}: an unreadable size is withheld");
    }
    assert_eq!(size("2000"), Some(Json::Str("2 KiB".to_string())));
    assert_eq!(size("4000"), Some(Json::Str("0 B".to_string())));
}

#[tokio::test]
async fn a_cleared_entry_with_an_incomplete_native_manifest_keeps_its_resume_marker() {
    // The delta `reconcile-clear-keeps-the-resume-marker` (quick 261204-wqi): the TS diff cleared every entry
    // it found uninstalled to `install: {}`, which wiped the marker the boot surface had just announced. The
    // owner keeps `steamResumePending` where a native manifest exists but is not fully installed: the same
    // native-only evidence the surface sets the marker from. A bottle-only manifest still clears to `{}`, no
    // manifest clears to `{}`, and an entry already not installed is never touched.
    use world::{write_world, Acf, World};
    let installed = |id: &str| {
        parse_text(&format!(
            r#"{{"runner":"steam","app_name":"{id}","title":"Test Game {id}","art_cover":"","art_square":"","is_installed":true,"install":{{"install_path":"/nowhere/steamapps/common/G{id}","install_size":"1 MiB","platform":"Mac","version":"100"}},"canRunOffline":false}}"#
        ))
    };
    let fx = Fixture::new(HostPlatform::Mac);
    let seed = [
        installed("1000"),
        installed("2000"),
        installed("3000"),
        game("4000"),
    ];
    fx.seed(&seed, Some(PINNED_NOW_MS));
    let timeline = Timeline::new(HostPlatform::Mac);
    let owner = fx.open_with_host(Handle::current(), timeline.clone());
    let incomplete = |id: &str| Acf {
        app_id: id.to_string(),
        installdir: format!("G{id}"),
        size_on_disk: "1048576".to_string(),
        buildid: Some("100".to_string()),
        state_flags: 1026,
    };
    let world = World {
        native: vec![incomplete("1000"), incomplete("4000")],
        bottle: Some(vec![incomplete("3000")]),
        bridge: None,
        scan_unavailable: false,
        live_polls: Vec::new(),
    };
    let roots = write_world(fx.home.root(), &world);
    assert!(
        roots.bottle_steamapps_root.is_some(),
        "the bottle is provisioned"
    );
    let reply = owner
        .reconcile(ReconcileInput::new(roots, ReconcileMode::Focus))
        .await;
    assert!(reply.complete && !reply.skipped);

    let marker = parse_text(r#"{"steamResumePending":true}"#);
    let empty = parse_text("{}");
    let held = |id: &str| owner.get(id).expect("the entry");
    // 1000: a native manifest at 1026 keeps the marker, in memory.
    assert_eq!(held("1000").get("is_installed"), Some(&Json::Bool(false)));
    assert_eq!(
        held("1000").get("install"),
        Some(&marker),
        "1000: an incomplete native manifest keeps the marker"
    );
    // 2000: no manifest anywhere clears to `{}`.
    assert_eq!(held("2000").get("is_installed"), Some(&Json::Bool(false)));
    assert_eq!(
        held("2000").get("install"),
        Some(&empty),
        "2000: no manifest"
    );
    // 3000: a bottle-only incomplete manifest is not the marker's evidence.
    assert_eq!(held("3000").get("is_installed"), Some(&Json::Bool(false)));
    assert_eq!(
        held("3000").get("install"),
        Some(&empty),
        "3000: a bottle-only incomplete manifest clears to {{}}"
    );
    // 4000: already not installed, so untouched whatever its manifest says.
    assert_eq!(held("4000"), seed[3], "4000: untouched");

    // One push per corrected entry, none for 4000; 1000's push carries the marker.
    let events = timeline.take();
    let pushes_of = |id: &str| -> Vec<Value> {
        events
            .iter()
            .filter(|(c, args)| {
                c == "pushGameToLibrary"
                    && args
                        .first()
                        .and_then(|a| a.get("app_name"))
                        .and_then(Value::as_str)
                        == Some(id)
            })
            .map(|(_, args)| args[0].clone())
            .collect()
    };
    let pushed = pushes_of("1000");
    assert_eq!(pushed.len(), 1, "1000: one push");
    assert_eq!(pushed[0]["is_installed"], Value::Bool(false));
    assert_eq!(pushed[0]["install"], marker.to_value(), "1000: the push");
    assert!(pushes_of("4000").is_empty(), "4000: no push");

    // And on disk after the coalescing flush.
    assert!(owner.flush(Duration::from_secs(10)), "flush");
    let file = parse_text(&fx.file_text("steam_library").expect("steam_library"));
    let on_disk = |id: &str| -> Json {
        jarr(&file, "games")
            .iter()
            .find(|g| jstr(g, "app_name") == id)
            .cloned()
            .expect("the entry on disk")
    };
    assert_eq!(
        on_disk("1000").get("install"),
        Some(&marker),
        "1000: on disk"
    );
    assert_eq!(
        on_disk("2000").get("install"),
        Some(&empty),
        "2000: on disk"
    );
    assert_eq!(
        on_disk("3000").get("install"),
        Some(&empty),
        "3000: on disk"
    );
    assert_eq!(on_disk("4000"), seed[3], "4000: on disk");
}

#[tokio::test]
async fn boot_is_the_surface_then_the_diff_the_goldens_compose() {
    // A6, the delta `boot-runs-install-diff`: the TS boot stops after the surface and the first window focus
    // runs the diff; the owner runs both at boot. The expectation is the oracle's init step and then the
    // focus step it recorded after it, composed from the goldens alone.
    let mut checked = 0;
    let mut corrected = 0;
    for (id, case) in slice_cases("reconcile") {
        let steps = jarr(&case, "steps");
        if !reconcile_replay::is_init(&steps[0]) {
            continue;
        }
        let with_focus = steps.len() > 1 && reconcile_replay::is_focus(&steps[1]);
        let last = if with_focus { &steps[1] } else { &steps[0] };
        let stored = jarr(&steps[0], "libraryAfter").len();
        let mut want = reconcile_replay::dropped(golden_events(&steps[0]), stored);
        // The focus step as the owner runs it: derived where `reconcile-clear-keeps-the-resume-marker` moves it.
        let expected: Vec<Json> = if with_focus {
            let focus = reconcile_replay::derive_step(&steps[1], jarr(&steps[0], "libraryAfter"));
            want.extend(focus.events);
            focus.library
        } else {
            jarr(last, "libraryAfter").to_vec()
        };
        let (library, events, _home, reply) = reconcile_replay::boot_once(&id, &case).await;
        assert_eq!(
            library, expected,
            "{id}: boot leaves what the focus after the TS boot left"
        );
        assert_eq!(
            events, want,
            "{id}: boot's pushes are the surface's, then the diff's"
        );
        // A6 is a real difference where the focus step corrected something: the owner's boot result is
        // not the TS init step's.
        if with_focus && expected.as_slice() != jarr(&steps[0], "libraryAfter") {
            assert_ne!(
                library,
                jarr(&steps[0], "libraryAfter"),
                "{id}: boot runs the diff the TS boot did not"
            );
            corrected += 1;
        }
        if with_focus {
            // The surface announces what the TS boot announced.
            let notified = jarr(&steps[0], "emits")
                .iter()
                .filter(|e| jstr(e, "channel") == "notification:show")
                .count();
            assert_eq!(reply.surfaced.len(), notified, "{id}: surfaced");
        }
        checked += 1;
    }
    assert_eq!(
        corrected, 2,
        "crash-mid-update-incomplete and init-sequence are where boot runs the diff the TS boot did not"
    );
    assert!(
        checked >= 5,
        "the init-led cases (3 art-url, 2 crash, init-sequence): {checked}"
    );
}

// ---------------------------------------------------------------------------------------------
// golden/resume: the init() boot surface
// ---------------------------------------------------------------------------------------------

/// The reader the oracle scripted for these cases: what the downloading scan answered and whether each
/// breadcrumb's manifest is installed, with every call kept in order.
struct ScriptedFs {
    /// `None`: the scan was not answered.
    downloading: Option<Vec<String>>,
    breadcrumb: HashMap<String, bool>,
    calls: Mutex<Vec<String>>,
}

impl ScriptedFs {
    fn from_recorded(step: &Json) -> ScriptedFs {
        let mut downloading = Some(Vec::new());
        let mut breadcrumb = HashMap::new();
        for call in jarr(step, "rust") {
            match jstr(call, "channel") {
                "steampoll_acf_scan_downloading" => {
                    // A scan the oracle left unscripted rejected: the scan was not answered.
                    downloading = call.get("reply").and_then(Json::as_array).map(|ids| {
                        ids.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    });
                }
                "steampoll_breadcrumb_installed_on_disk" => {
                    let args = &jarr(call, "args")[0];
                    breadcrumb.insert(
                        jstr(args, "appId").to_string(),
                        call.get("reply") == Some(&Json::Bool(true)),
                    );
                }
                other => panic!("an oracle call this replay does not script: {other}"),
            }
        }
        ScriptedFs {
            downloading,
            breadcrumb,
            calls: Mutex::new(Vec::new()),
        }
    }

    fn recorded_calls(step: &Json) -> Vec<String> {
        jarr(step, "rust")
            .iter()
            .map(|call| match jstr(call, "channel") {
                "steampoll_acf_scan_downloading" => "scan".to_string(),
                _ => format!("breadcrumb:{}", jstr(&jarr(call, "args")[0], "appId")),
            })
            .collect()
    }
}

impl ReconcileFs for ScriptedFs {
    fn installed(&self, _: &PollRoots, _: AcfSource) -> Result<InstalledMap, String> {
        // Nothing is installed anywhere: the surface replays never reach it, and a boot over entries that
        // are not installed leaves them as they are.
        Ok(InstalledMap::new())
    }
    fn downloading(&self, _: &PollRoots) -> Option<Vec<String>> {
        self.calls.lock().unwrap().push("scan".to_string());
        self.downloading.clone()
    }
    fn breadcrumb_installed(&self, _: &str, app_id: &str) -> bool {
        self.calls
            .lock()
            .unwrap()
            .push(format!("breadcrumb:{app_id}"));
        self.breadcrumb.get(app_id).copied().unwrap_or(false)
    }
    fn read_state(&self, _: &PollRoots, _: &str, _: AcfSource) -> AcfState {
        AcfState::Absent
    }
}

fn is_init_case(case: &Json) -> bool {
    jarr(case, "steps")
        .iter()
        .all(|s| jstr(s.get("input").expect("input"), "op") == "init")
}

#[tokio::test]
async fn golden_resume_init_cases_replay_through_the_boot_surface() {
    let resume_deltas = delta_ids("resume");
    let mut compared = 0;
    for (id, case) in slice_cases("resume") {
        if !is_init_case(&case) {
            continue;
        }
        let counts = Arc::new(Counts::default());
        let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
        let (library, synced_at) = seed_of(&case);
        fx.seed(&library, synced_at);
        let before = texts(&fx);
        counts.reset();
        let timeline = Timeline::new(HostPlatform::Mac);
        let owner = fx.open_with_host(Handle::current(), timeline.clone());

        let step = &jarr(&case, "steps")[0];
        let script = Arc::new(ScriptedFs::from_recorded(step));
        let fs: Arc<dyn ReconcileFs> = script.clone();
        // An app a live in-process install owns is not in the case: the oracle names it in the case id.
        let in_flight: Vec<String> = if id.ends_with("skips-in-flight") {
            vec![APP.to_string()]
        } else {
            Vec::new()
        };
        let roots = PollRoots {
            steam_root: "<HOME>/Steam".to_string(),
            bottle_steamapps_root: None,
            bridge_steamapps_root: None,
        };
        let token = CancellationToken::new();
        let deadline = Instant::now() + Duration::from_millis(RECONCILE_BOUND_MS);
        let (surfaced, complete) = owner
            .resume_surface(&fs, &roots, &in_flight, deadline, &token)
            .await;
        assert!(complete, "{id}: every step ran");
        assert!(owner.flush(Duration::from_secs(10)), "{id}: flush");

        // The reads happened as the oracle's did, in the same order.
        assert_eq!(
            *script.calls.lock().unwrap(),
            ScriptedFs::recorded_calls(step),
            "{id}: the reads"
        );
        let stored = jarr(step, "libraryAfter").len();
        let mut want = golden_events(step);
        assert!(
            want.len() >= stored,
            "{id}: the cache load pushed every game"
        );
        want.drain(..stored);
        assert_eq!(
            timeline.take(),
            want,
            "{id}: surface pushes and notifications"
        );
        let announced = want
            .iter()
            .filter(|(channel, _)| channel == "notification:show")
            .count();
        assert_eq!(
            surfaced.len(),
            announced,
            "{id}: one notification per surfaced app"
        );

        let held: Vec<Json> = owner.snapshot().games;
        assert_eq!(held, jarr(step, "libraryAfter"), "{id}: library");
        let sha = step.get("fileSha256").expect("fileSha256");
        let delta = resume_deltas.contains(id.as_str());
        for name in ["steam_library", "steam_sync"] {
            let now = fx.file_text(name);
            let recorded = jopt_str(sha, name).map(str::to_string);
            let want_sha = if name == "steam_library" {
                let built = Some(sha256_hex(&library_text_after(
                    step,
                    jarr(step, "libraryAfter"),
                )));
                assert_eq!(
                    built != recorded,
                    delta,
                    "{id}: the library bytes differ from the recording exactly when deltas.json names the case"
                );
                built
            } else {
                recorded
            };
            assert_eq!(
                now.as_deref().map(sha256_hex),
                want_sha,
                "{id}: bytes of {name}"
            );
            let want_writes = if now == before[name] {
                0
            } else if delta && name == "steam_library" {
                1
            } else {
                ts_value_writes(step, &format!("store_cache/{name}")).min(1)
            };
            assert_eq!(counts.of(name), want_writes, "{id}: writes of {name}");
        }
        compared += 1;
    }
    assert_eq!(
        compared, RESUME_INIT_FLOOR,
        "the four init cases of golden/resume"
    );
    report(&format!("golden resume(init): compared {compared}"));
}

#[tokio::test]
async fn the_boot_surface_pushes_only_what_it_surfaces() {
    // Pitfall 10: no push of the whole library at boot. Three stored games, one interrupted: one push.
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[game("1000"), game("2000"), game("3000")],
        Some(PINNED_NOW_MS),
    );
    let timeline = Timeline::new(HostPlatform::Mac);
    let owner = fx.open_with_host(Handle::current(), timeline.clone());
    let script = Arc::new(ScriptedFs {
        downloading: Some(vec!["2000".to_string()]),
        breadcrumb: HashMap::new(),
        calls: Mutex::new(Vec::new()),
    });
    let fs: Arc<dyn ReconcileFs> = script;
    let roots = PollRoots {
        steam_root: "/fake/Steam".to_string(),
        bottle_steamapps_root: None,
        bridge_steamapps_root: None,
    };
    let reply = owner
        .reconcile_with(fs, ReconcileInput::new(roots, ReconcileMode::Boot))
        .await;
    let events = timeline.take();
    let pushes: Vec<&(String, Vec<Value>)> = events
        .iter()
        .filter(|(c, _)| c == "pushGameToLibrary")
        .collect();
    assert_eq!(pushes.len(), 1, "only the surfaced game is pushed");
    assert_eq!(reply.surfaced, ["2000"]);
}

#[test]
fn the_recorded_deltas_are_the_ones_the_replays_account_for() {
    let want: std::collections::BTreeSet<String> = [
        "boot-clears-an-unbacked-resume-marker",
        "boot-pushes-no-cache-load",
        "boot-runs-install-diff",
        "surface-persists-the-marker",
        "reconcile-clear-keeps-the-resume-marker",
        "reconcile-coalesces-library-writes",
        "reconcile-withholds-an-unreadable-size",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(delta_ids("reconcile"), want);
    // `surface-persists-the-marker` and `reconcile-clear-keeps-the-resume-marker` each name exactly the cases
    // the replay treats as theirs: the reason is the record of which they are.
    let deltas = parse_file(&golden_dir("reconcile").join("deltas.json"));
    for (delta, cases) in [
        ("surface-persists-the-marker", &SURFACE_PERSIST_CASES[..]),
        (
            "reconcile-clear-keeps-the-resume-marker",
            &CLEAR_KEEPS_MARKER_CASES[..],
        ),
    ] {
        let reason = deltas.get(delta).and_then(Json::as_str).unwrap_or_default();
        let named: Vec<String> = slice_cases("reconcile")
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| reason.contains(id.as_str()))
            .collect();
        let mut want_named: Vec<String> = cases.iter().map(|s| s.to_string()).collect();
        want_named.sort_unstable();
        assert_eq!(
            named, want_named,
            "{delta}: the reason names the cases it covers"
        );
    }
    // Each names its reason in words: a delta without one is a difference nobody explained.
    let deltas = parse_file(&golden_dir("reconcile").join("deltas.json"));
    for id in &want {
        let reason = deltas.get(id).and_then(Json::as_str).unwrap_or_default();
        assert!(reason.len() > 100, "{id}: a delta carries its reason");
    }
}
