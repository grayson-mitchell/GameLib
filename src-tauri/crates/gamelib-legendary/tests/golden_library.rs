//! The Rust replay of `golden/library` (91-08 recorded 93 cases from the real `LegendaryLibraryManager` over
//! seeded legendary config trees, D-13): the library's disk readers and in-memory state.
//!
//! A case names a seed, `golden/library/seed/<seed>/`, a synthetic config tree. The replay copies it under a
//! disposable profile, builds a context over it with a recording log sink, and runs the calls the golden lists
//! (their labels say what to call) through `dispatch` (or the library function the TS called directly where an
//! op has no channel). Per case it compares what the TS recorded: each call's result or thrown error, the log
//! lines, and the in-memory state afterwards (the library entries and `allGames` sorted by app name,
//! `installedGames` in insertion order). The state is compared as the store crate's ORDERED JSON, so the key order
//! of every `LegendaryGameInfo` (the TS object literal's) is part of the comparison, and so is each number's text.
//!
//! The golden does not record what a case did to the profile between its calls (a metadata file rewritten, an
//! install-info cache seeded): `plan_of` is that table, ported from `library.oracle.test.ts`.
//!
//! `golden/library/deltas.json` names the one difference (Prohibition 1): where the TS logged, or threw, a
//! JavaScript error object, Rust logs the same prefix and a fixed failure category, and answers a fixed error.
//!
//! 91.1-19 fixes the forced reload (`force-reload-keeps-the-old-entry-and-merges-stale-install-fields`): the three cases that
//! recorded the old entry, or the stale install field, replay with the entry dropped and the file's field.
//!
//! 91.1-19 fixes the metadata reader (`load-file-throws-on-metadata-missing-keys`): the four cases that recorded a title with a
//! missing key throwing replay with the title skipped and logged.
//!
//! 91.1-18 adds the third-party list's fixes (`third-party-remove-of-an-absent-app-drops-the-last-entry`, ...): the
//! cases that pinned a quirk the Rust fixed replay with the file expected as the fix leaves it, and the delta names them.
//!
//! The count constant below equals the cases on disk and the committed manifest, so editing the JSON alone cannot
//! lower the bar, and each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, MacArchVerdict, Platform};
use gamelib_legendary::disk::{third_party, Thrown};
use gamelib_legendary::stores;
use gamelib_legendary::testing::{
    golden_dir, manifest_of, RunnerScriptStep, ScriptedEpicStatus, ScriptedMacArchProbe,
    ScriptedRunner,
};
use gamelib_legendary::{dispatch_sync, library};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::{Origin, Store, StoreHost};
use gamelib_store::json::{self, Json, Obj};
use gamelib_store::ops::Op;
use gamelib_store::table::row_for_key;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const LIBRARY_FLOOR: usize = 97;
const SLICE: &str = "library";

/// The case that added an entry the list already holds: the TS wrote it again (three entries after two adds), the Rust
/// does not, so the file stays as the seed had it (`third-party-add-duplicates-and-overwrites-a-corrupt-list`).
const DUPLICATE_ADD_CASE: &str = "library--thirdparty--add-twice-duplicates-the-entry";
/// The case that added to a list that cannot be read: the new list is what the TS recorded, and the unreadable file is
/// kept beside it instead of lost (`third-party-add-duplicates-and-overwrites-a-corrupt-list`).
const CORRUPT_ADD_CASE: &str = "library--thirdparty--add-to-a-corrupt-file-overwrites-it";
const ASIDE_FILE: &str = "third-party-installed.json.corrupt";

/// The cases that removed an app the third-party list does not hold, or removed from a list that cannot be read: the TS
/// rewrote the file (dropped the last entry, wrote `[]`), the Rust leaves it as the seed had it
/// (`third-party-remove-of-an-absent-app-drops-the-last-entry`).
const UNCHANGED_LIST_CASES: [&str; 3] = [
    "library--thirdparty--remove-an-absent-app-drops-the-last-entry",
    "library--thirdparty--remove-from-a-corrupt-file-empties-it",
    "library--thirdparty--remove-from-an-absent-file-writes-an-empty-list",
];

/// The cases that recorded `getGameInfo` throwing for a metadata file with a missing key: the TS threw out of `loadFile`, the
/// Rust logs `Failed to parse metadata for <app>: unexpected-shape` after whatever the TS logged first and answers nothing, as
/// for a file it cannot parse (`load-file-throws-on-metadata-missing-keys`).
const SKIPPED_METADATA_CASES: [&str; 4] = [
    "library--loadfile--categories-missing-throws",
    "library--loadfile--dlc-main-game-without-release-info-throws",
    "library--loadfile--metadata-key-missing-throws",
    "library--loadfile--release-info-missing-throws",
];

/// The cases whose forced reload found the file gone, or the title now skipped: the TS answered the entry from before the reload
/// and kept it, the Rust drops it, so the second call answers nothing and the library is empty afterwards
/// (`force-reload-keeps-the-old-entry-and-merges-stale-install-fields`).
const DROPPED_ON_RELOAD_CASES: [&str; 2] = [
    "library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry",
    "library--getgameinfo--force-reload-of-skipped-title-keeps-old-entry",
];
/// The case whose forced reload followed a change of `installed.json`: the TS answered the stale `save_path` of its in-memory map,
/// the Rust reads the file again and answers the new one.
const STALE_SAVE_PATH_CASE: &str = "library--staleness--save-path-stale-until-refresh-installed";
const STALE_SAVE_PATH_OLD: &str = "/qop/OLD-stale-save-path";
const STALE_SAVE_PATH_NEW: &str = "/qop/NEW-fresh-save-path";

/// The case whose metadata folder holds a file named `.json`: the TS added the empty app name to the account, Rust adds nothing
/// for an empty or dotted name (`legendary-library-ignores-empty-and-dotted-names`), so `allGames` is as recorded without `""`.
const EMPTY_NAME_CASE: &str = "library--loadgamesinaccount--filenames";

/// The cases whose `installed.json` is JSON but not an object (`null`, an array): the TS logged the file as corrupted or keyed the
/// array by index, Rust reads no installs and logs the one warning (`legendary-library-installed-json-is-an-object`).
const NOT_AN_OBJECT_CASES: [&str; 2] = [
    "library--refreshinstalled--null-json-logs-and-is-empty",
    "library--refreshinstalled--array-json-is-keyed-by-index",
];
const NOT_AN_OBJECT_WARNING: &str =
    "legendary installed.json is not an object; reading no installs";
/// The case whose third-party list names an app `installed.json` holds: the TS replaced the installed record with the third-party
/// one, Rust keeps the installed record (`legendary-library-installed-json-is-an-object`).
const INSTALLED_WINS_CASE: &str = "library--refreshinstalled--third-party-appended-last-wins";

/// The case whose title has an empty `releaseInfo`: the TS skipped it as mobile-only (`[].every(...)` is true), Rust keeps it
/// like a title whose release names no platform (`legendary-library-mobile-only-needs-a-mobile-release`), so it answers the entry
/// `NO_PLATFORM_CASE` recorded for `MobileNoPlatform` (the two seeds differ only in names and the release list) and logs the
/// same `No platforms info` warning.
const EMPTY_RELEASE_CASE: &str = "library--loadfile--mobile-empty-release-info-skipped";
const EMPTY_RELEASE_APP: &str = "MobileEmptyRelease";
const NO_PLATFORM_CASE: &str = "library--loadfile--release-info-without-platform-warns";

/// What the fixed forced reload answers at call `index` of a case, where it differs from what the TS recorded (`None`: as recorded).
fn force_reload_answer(id: &str, index: usize) -> Option<Option<Value>> {
    if DROPPED_ON_RELOAD_CASES.contains(&id) && index == 1 {
        return Some(None);
    }
    if id == STALE_SAVE_PATH_CASE && index == 0 {
        return Some(Some(json!(STALE_SAVE_PATH_NEW)));
    }
    None
}

// ---------------------------------------------------------------------------------------------------------
// The rig: a context over a copy of a seed, a recording log sink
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

/// A wall clock that does not move. A cache store's `set` writes the key and then `__timestamp.<key>`, and the second write is
/// a revision of its own only when the clock has ticked since the last one, so a replay that counts the library store's
/// revisions against the writes the TS made needs a clock that stands still (91.1-19: on the wall clock the count was one
/// too high whenever a millisecond boundary fell between the seed and a write, and the Mac arch replays failed at random).
struct FixedClock(u64);

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

fn launch_ctx(
    root: &Path,
    recorder: Arc<Recorder>,
    emitter: Arc<RecordingEmitter>,
    clock: Arc<dyn Clock>,
) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock,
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
        .with_proc(Arc::new(SpecProcRunner))
        .with_emitter(emitter),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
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

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    /// What the renderer was pushed (`pushGameToLibrary`).
    emitter: Arc<RecordingEmitter>,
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

/// A context over a copy of `golden/library/seed/<seed>/`, as the TS rig made one over the fake profile.
fn rig(seed: &str) -> Rig {
    rig_with_clock(seed, Arc::new(SystemClock))
}

/// [`rig`] over the given engine clock.
fn rig_with_clock(seed: &str, clock: Arc<dyn Clock>) -> Rig {
    let home = FakeHome::new("legendary-library-");
    let root = home.root().to_path_buf();
    let recorder = Arc::new(Recorder::default());
    let emitter = Arc::new(RecordingEmitter::new());
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, recorder.clone(), emitter.clone(), clock),
        LegendaryPaths::derive(&root, &root.join("tools"), None),
        Platform::Mac,
        false,
    );
    let seed_dir = golden_dir(SLICE).join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    Rig {
        _home: home,
        ctx,
        recorder,
        emitter,
    }
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan: what the golden does not record
// ---------------------------------------------------------------------------------------------------------

/// What a recorded call returned, narrowed to one field (`getGameInfo(...)?.title` in the TS).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Proj {
    Title,
    IsInstalled,
    SavePath,
}

/// What the TS case did to the profile between its calls.
enum Mutation {
    Write { rel: &'static str, text: String },
    Remove { rel: &'static str },
}

/// What the TS case put in a store before its calls.
enum Setup {
    /// `macArchStore.set('verdicts', { 'legendary:<app>': { mac_arch, checkedAt: 1 } })`
    MacArch {
        app: &'static str,
        verdict: &'static str,
    },
    /// `installStore.set(app, info)`
    InstallInfo { app: &'static str, info: Value },
}

struct Plan {
    /// Whether the TS ran `rig.boot()` (`init()`) before the calls.
    boot: bool,
    setup: Vec<Setup>,
    /// Each applied immediately before the call at its index.
    mutations: Vec<(usize, Mutation)>,
    projections: Vec<(usize, Proj)>,
}

/// `library.oracle.test.ts`'s `metadataFile(app, title, override)`: a whole `metadata/<app>.json` with a
/// made-up catalog entry. Only what the cases that rewrite a file vary is a parameter.
fn metadata_file(app: &str, title: &str, platforms: &[&str], namespace: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "app_name": app,
        "app_title": title,
        "asset_infos": {},
        "base_urls": [],
        "metadata": {
            "ageGatings": {},
            "applicationId": app,
            "categories": [{ "path": "games" }, { "path": "applications" }],
            "creationDate": "2020-01-01T00:00:00.000Z",
            "customAttributes": {},
            "description": format!("{title} is a made-up catalog entry."),
            "developer": "Oracle Studio",
            "developerId": "oracle-studio",
            "endOfSupport": false,
            "entitlementName": app,
            "entitlementType": "EXECUTABLE",
            "eulaIds": ["egstore"],
            "id": format!("{app}-catalog-id"),
            "keyImages": [],
            "lastModifiedDate": "2020-01-01T00:00:00.000Z",
            "namespace": namespace,
            "releaseInfo": [{ "appId": app, "id": format!("{app}-release-id"), "platform": platforms }],
            "status": "ACTIVE",
            "title": title,
            "unsearchable": false
        }
    }))
    .unwrap()
}

/// `installedFile([mac(app, title, { save_path })])`: one Mac entry in the key order `installedEntry` writes (the
/// order is part of what the replay compares, so the text is spelled out rather than built from a map).
fn installed_file_mac(app: &str, title: &str, save_path: Option<&str>) -> String {
    let save_path = save_path.map_or("null".to_string(), |p| format!("{p:?}"));
    format!(
        r#"{{
  "{app}": {{
    "app_name": "{app}",
    "base_urls": [],
    "can_run_offline": true,
    "egl_guid": "{app}-egl-guid",
    "executable": "{app}.app",
    "install_path": "/Applications/Oracle Games/{title}",
    "install_size": 123456789,
    "install_tags": [],
    "is_dlc": false,
    "launch_parameters": "",
    "needs_verification": false,
    "platform": "Mac",
    "prereq_info": null,
    "requires_ot": false,
    "save_path": {save_path},
    "title": "{title}",
    "version": "1.0.0"
  }}
}}
"#
    )
}

/// `installInfo(launchOptions, ownedDlc)` of the TS test: the least a launch-options case reads.
fn install_info(launch_options: Value, owned_dlc: Value) -> Value {
    json!({
        "game": { "launch_options": launch_options, "owned_dlc": owned_dlc },
        "manifest": { "app_name": "synthetic", "disk_size": 1, "download_size": 1 }
    })
}

fn launch_options_plan(id: &str) -> Option<(&'static str, Option<Value>)> {
    let safe = json!({ "name": "Safe Mode", "parameters": "-safe" });
    let exec = json!({ "app_name": "DlcExec", "title": "Dlc Exec Title" });
    let args = json!({ "app_name": "DlcArgs", "title": "Dlc Args Title" });
    let plain = json!({ "app_name": "DlcPlain", "title": "Dlc Plain Title" });
    let no_metadata = json!({ "app_name": "DlcNoMetadata", "title": "Dlc No Metadata Title" });
    let not_installed =
        json!({ "app_name": "DlcNotInstalled", "title": "Dlc Not Installed Title" });
    let exec_with_args =
        json!({ "app_name": "DlcExecWithArgs", "title": "Dlc Exec With Args Title" });
    let branch = id.strip_prefix("library--getlaunchoptions--")?;
    Some(match branch {
        "not-installed-has-none" => ("LaunchNotInstalled", None),
        "third-party-managed-has-none" => (
            "LaunchManaged",
            Some(install_info(json!([safe]), json!([]))),
        ),
        "launch-options-from-cached-install-info" => {
            ("LaunchBase", Some(install_info(json!([safe]), json!([]))))
        }
        "executable-dlc-is-a-dlc-option" => (
            "LaunchBase",
            Some(install_info(json!([safe]), json!([exec]))),
        ),
        "executable-dlc-ignores-additional-command-line" => (
            "LaunchBase",
            Some(install_info(json!([]), json!([exec_with_args]))),
        ),
        "additional-command-line-dlc-is-a-basic-option" => {
            ("LaunchBase", Some(install_info(json!([]), json!([args]))))
        }
        "dlc-without-additional-command-line-is-skipped" => {
            ("LaunchBase", Some(install_info(json!([]), json!([plain]))))
        }
        "dlc-metadata-missing-warns-and-is-skipped" => (
            "LaunchBase",
            Some(install_info(json!([]), json!([no_metadata]))),
        ),
        "dlc-not-installed-is-skipped" => (
            "LaunchBase",
            Some(install_info(json!([safe]), json!([not_installed]))),
        ),
        "every-kind-of-dlc-in-owned-order" => (
            "LaunchBase",
            Some(install_info(
                json!([safe]),
                json!([
                    args,
                    not_installed,
                    exec,
                    plain,
                    no_metadata,
                    exec_with_args
                ]),
            )),
        ),
        other => panic!("no launch options plan for {other}"),
    })
}

fn plan_of(id: &str) -> Plan {
    let no_boot = [
        "library--init--",
        "library--loadgamesinaccount--",
        "library--refreshinstalled--",
        "library--thirdparty--",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix));
    let mut plan = Plan {
        boot: !no_boot,
        setup: Vec::new(),
        mutations: Vec::new(),
        projections: Vec::new(),
    };
    let normal = "metadata/OracleNormal.json";
    match id {
        "library--getgameinfo--cached-until-force-reload" => {
            plan.projections = vec![(0, Proj::Title), (1, Proj::Title), (2, Proj::Title)];
            plan.mutations = vec![(
                1,
                Mutation::Write {
                    rel: normal,
                    text: metadata_file(
                        "OracleNormal",
                        "Oracle Normal Renamed",
                        &["Mac"],
                        "oracle-namespace",
                    ),
                },
            )];
        }
        "library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry" => {
            plan.projections = vec![(0, Proj::Title), (1, Proj::Title)];
            plan.mutations = vec![(1, Mutation::Remove { rel: normal })];
        }
        "library--getgameinfo--force-reload-of-skipped-title-keeps-old-entry" => {
            plan.projections = vec![(0, Proj::Title), (1, Proj::Title)];
            plan.mutations = vec![(
                1,
                Mutation::Write {
                    rel: normal,
                    text: metadata_file("OracleNormal", "Oracle Normal", &["Windows"], "ue"),
                },
            )];
        }
        "library--loadfile--mac-arch-verdict-recorded" => {
            plan.setup = vec![Setup::MacArch {
                app: "OracleArch",
                verdict: "32",
            }];
        }
        "library--refreshinstalled--corrupted-after-valid-empties-the-set" => {
            plan.mutations = vec![(
                1,
                Mutation::Write {
                    rel: "installed.json",
                    text: "{ not json".to_string(),
                },
            )];
        }
        "library--installstate--true-reloads-with-the-installed-entry" => {
            plan.projections = vec![(0, Proj::IsInstalled)];
            plan.mutations = vec![(
                1,
                Mutation::Write {
                    rel: "installed.json",
                    text: installed_file_mac("OracleState", "Oracle State", None),
                },
            )];
        }
        "library--installstate--false-clears-the-install" => {
            plan.projections = vec![(0, Proj::IsInstalled)];
        }
        "library--staleness--save-path-stale-until-refresh-installed" => {
            plan.projections = vec![(0, Proj::SavePath), (2, Proj::SavePath)];
            plan.mutations = vec![(
                0,
                Mutation::Write {
                    rel: "installed.json",
                    text: installed_file_mac(
                        "Iris",
                        "Phoenix Point",
                        Some("/qop/NEW-fresh-save-path"),
                    ),
                },
            )];
        }
        _ => {
            if let Some((app, Some(info))) = launch_options_plan(id) {
                plan.setup = vec![Setup::InstallInfo { app, info }];
            }
        }
    }
    plan
}

// ---------------------------------------------------------------------------------------------------------
// The calls, from their recorded labels
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Action {
    Init,
    LoadGamesInAccount,
    RefreshInstalled,
    GameInfo { app: String, force: bool },
    InstallState { app: String, installed: bool },
    LaunchOptions { app: String },
    AddThirdParty { app: String, platform: String },
    RemoveThirdParty { app: String },
    GetInstalledGames,
    ApplyMacArch { app: String, verdict: String },
}

/// The call a label names: `getGameInfo("X")`, `getGameInfo("X", true)`, `addInstalledGame(A, Windows)` and the
/// like, with any `after ...` remark after the closing parenthesis dropped.
fn parse_label(label: &str) -> Result<Action, String> {
    let call = &label[..label.find(')').map_or(label.len(), |i| i + 1)];
    match call {
        "init()" => return Ok(Action::Init),
        "loadGamesInAccount()" => return Ok(Action::LoadGamesInAccount),
        "refreshInstalled()" => return Ok(Action::RefreshInstalled),
        "getInstalledGames()" => return Ok(Action::GetInstalledGames),
        _ => {}
    }
    let quoted = |prefix: &str| -> Option<String> {
        call.strip_prefix(prefix)
            .and_then(|r| r.strip_suffix("\")"))
            .map(str::to_string)
    };
    if let Some(args) = call
        .strip_prefix("applyLegendaryMacArch(\"")
        .and_then(|r| r.strip_suffix("\")"))
    {
        let (app, verdict) = args
            .split_once("\", \"")
            .ok_or_else(|| format!("{label}: no verdict"))?;
        return Ok(Action::ApplyMacArch {
            app: app.to_string(),
            verdict: verdict.to_string(),
        });
    }
    if let Some(app) = quoted("getLaunchOptions(\"") {
        return Ok(Action::LaunchOptions { app });
    }
    if let Some(args) = call
        .strip_prefix("installState(\"")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (app, state) = args
            .split_once("\", ")
            .ok_or_else(|| format!("{label}: no state"))?;
        let installed = match state {
            "true" => true,
            "false" => false,
            other => return Err(format!("{label}: state {other:?}")),
        };
        return Ok(Action::InstallState {
            app: app.to_string(),
            installed,
        });
    }
    if let Some(args) = call
        .strip_prefix("addInstalledGame(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (app, platform) = args
            .split_once(", ")
            .ok_or_else(|| format!("{label}: no platform"))?;
        return Ok(Action::AddThirdParty {
            app: app.to_string(),
            platform: platform.to_string(),
        });
    }
    if let Some(app) = call
        .strip_prefix("removeInstalledGame(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return Ok(Action::RemoveThirdParty {
            app: app.to_string(),
        });
    }
    if let Some(args) = call
        .strip_prefix("getGameInfo(\"")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (app, rest) = args
            .split_once('"')
            .ok_or_else(|| format!("{label}: no app name"))?;
        let force = match rest {
            "" => false,
            ", true" => true,
            other => return Err(format!("{label}: unexpected {other:?}")),
        };
        return Ok(Action::GameInfo {
            app: app.to_string(),
            force,
        });
    }
    Err(format!("{label}: not a call this replay knows"))
}

/// What a call came to: its result (`None` is `undefined`), or that it threw (the fixed error the op answers).
enum Outcome {
    Result(Option<Value>),
    Threw(String),
}

fn run_action(rig: &Rig, action: &Action) -> Outcome {
    let ctx = &rig.ctx;
    match action {
        Action::Init => {
            dispatch_sync("legendary_library_init", &[], ctx).expect("library_init answers");
            Outcome::Result(None)
        }
        Action::LoadGamesInAccount => {
            // No op of its own: `legendary_library_init` is this and `refresh_installed` together.
            library::load_games_in_account(ctx);
            Outcome::Result(None)
        }
        Action::RefreshInstalled => {
            dispatch_sync("legendary_refresh_installed", &[], ctx)
                .expect("refresh_installed answers");
            Outcome::Result(None)
        }
        Action::GameInfo { app, force } => {
            let arg = json!({ "appName": app, "forceReload": force });
            match dispatch_sync("legendary_game_info", &[arg], ctx) {
                Ok(Value::Null) => Outcome::Result(None),
                Ok(info) => Outcome::Result(Some(info)),
                Err(error) => Outcome::Threw(error),
            }
        }
        Action::InstallState { app, installed } => {
            match library::install_state(ctx, app, *installed) {
                Ok(()) => Outcome::Result(None),
                Err(Thrown) => Outcome::Threw("install_state:failed".to_string()),
            }
        }
        Action::LaunchOptions { app } => {
            match dispatch_sync(
                "legendary_launch_options",
                &[json!({ "appName": app }), host()],
                ctx,
            ) {
                Ok(options) => Outcome::Result(Some(options)),
                Err(error) => Outcome::Threw(error),
            }
        }
        Action::AddThirdParty { app, platform } => {
            third_party::add_installed_game(ctx, app, platform);
            Outcome::Result(None)
        }
        Action::RemoveThirdParty { app } => match third_party::remove_installed_game(ctx, app) {
            Ok(()) => Outcome::Result(None),
            Err(Thrown) => Outcome::Threw("remove_installed_game:failed".to_string()),
        },
        Action::ApplyMacArch { app, verdict } => {
            dispatch_sync(
                "legendary_apply_mac_arch",
                &[json!({ "appName": app, "verdict": verdict })],
                ctx,
            )
            .expect("apply_mac_arch answers");
            Outcome::Result(None)
        }
        Action::GetInstalledGames => Outcome::Result(Some(Value::Array(
            third_party::get_installed_games(ctx)
                .iter()
                .map(|(name, entry)| json!([name, entry.to_value()]))
                .collect(),
        ))),
    }
}

/// `getGameInfo(...)?.<field>`: the one field of what the call returned.
fn project(result: Option<Value>, proj: Proj) -> Option<Value> {
    let field = match proj {
        Proj::Title => "title",
        Proj::IsInstalled => "is_installed",
        Proj::SavePath => "save_path",
    };
    result.and_then(|value| value.get(field).cloned())
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// Where the TS logged or threw a JavaScript error object (`golden/library/deltas.json`,
/// `legendary-log-fixed-text`): the prefix before the error text, and the category Rust ends the line with.
fn js_error_split(golden: &str) -> Option<(&str, &'static str)> {
    [
        (" Error: ", "unreadable"),
        (" SyntaxError: ", "invalid-json"),
        (" TypeError: ", "unexpected-shape"),
    ]
    .into_iter()
    .filter_map(|(marker, category)| golden.find(marker).map(|at| (at, category)))
    .min_by_key(|(at, _)| *at)
    .map(|(at, category)| (&golden[..at], category))
}

/// Whether Rust's log text is the golden's with the delta applied.
fn log_text_matches(golden: &str, rust: &str) -> bool {
    match js_error_split(golden) {
        None => golden == rust,
        Some((prefix, category)) => rust == format!("{prefix} {category}"),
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

/// The state the TS recorded, built from the context: the library entries and `allGames` sorted by app name,
/// `installedGames` in insertion order.
fn state_snapshot(ctx: &LegendaryCtx) -> Json {
    let state = ctx.library();
    let pair = |key: &String, value: &Json| Json::Arr(vec![Json::Str(key.clone()), value.clone()]);
    let mut library: Vec<(&String, &Json)> = state.library.iter().collect();
    library.sort_by(|a, b| a.0.cmp(b.0));
    let mut all: Vec<&String> = state.all_games.iter().collect();
    all.sort();
    let mut out = Obj::new();
    out.insert_js(
        "library",
        Json::Arr(library.into_iter().map(|(k, v)| pair(k, v)).collect()),
    );
    out.insert_js(
        "installedGames",
        Json::Arr(
            state
                .installed_games
                .iter()
                .map(|(k, v)| pair(k, v))
                .collect(),
        ),
    );
    out.insert_js(
        "allGames",
        Json::Arr(all.into_iter().map(|a| Json::Str(a.clone())).collect()),
    );
    Json::Obj(out)
}

fn text_of<'a>(value: Option<&'a Json>, what: &str) -> Result<&'a str, String> {
    value
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{what} is not text"))
}

/// The entry a title with an empty `releaseInfo` is kept as: what `NO_PLATFORM_CASE` recorded for its twin seed, with the names
/// of this one.
fn kept_empty_release_entry() -> Json {
    let golden = golden_of(NO_PLATFORM_CASE);
    let recorded = golden
        .get("calls")
        .and_then(Json::as_array)
        .and_then(|calls| calls.first())
        .and_then(|call| call.get("result"))
        .expect("the twin case answers an entry");
    let text = String::from_utf8(json::to_compact_bytes(recorded))
        .unwrap()
        .replace("MobileNoPlatform", EMPTY_RELEASE_APP)
        .replace("Mobile No Platform", "Mobile Empty Release")
        .replace("mobile-no-platform", "mobile-empty-release");
    json::parse(text.as_bytes()).unwrap()
}

/// The entry `app` has in the seed's `installed.json`.
fn seeded_installed_entry(seed: &str, app: &str) -> Json {
    let bytes = std::fs::read(
        golden_dir(SLICE)
            .join("seed")
            .join(seed)
            .join("installed.json"),
    )
    .unwrap();
    json::parse(&bytes)
        .unwrap()
        .get(app)
        .unwrap_or_else(|| panic!("no {app} in the seed's installed.json"))
        .clone()
}

/// One golden case against the Rust library.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    if is_mac_arch_case(id) {
        return replay_mac_arch_case(id, golden);
    }
    let top = golden.as_object().ok_or("the case is not an object")?;
    let seed = text_of(top.get("seed"), "seed")?;
    check(text_of(top.get("case"), "case")? == id, || {
        "the case field is not its id".to_string()
    })?;
    // Nothing in this slice wrote a store or messaged the renderer, and this plan writes no store.
    for key in ["storeWrites", "frontend"] {
        check(
            top.get(key)
                .and_then(Json::as_array)
                .is_some_and(<[Json]>::is_empty),
            || format!("{key} is not empty in the golden"),
        )?;
    }
    const KNOWN_KEYS: [&str; 10] = [
        "case",
        "fn",
        "seed",
        "calls",
        "storeWrites",
        "frontend",
        "logs",
        "state",
        "files",
        "extraAcceptedByLegendaryExtraSchema",
    ];
    for (key, _) in top.iter() {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }
    let plan = plan_of(id);
    let rig = rig(seed);
    let stores = apply_setup(&rig, &plan.setup);
    let seeded_files = config_files(&rig);
    if plan.boot {
        run_action(&rig, &Action::Init);
    }

    let calls = top
        .get("calls")
        .and_then(Json::as_array)
        .ok_or("no calls")?;
    let mut skipped: Vec<String> = Vec::new();
    for (index, expected) in calls.iter().enumerate() {
        let label = text_of(expected.get("call"), "call")?;
        let action = parse_label(label)?;
        for (at, mutation) in &plan.mutations {
            if *at == index {
                apply_mutation(&rig, mutation);
            }
        }
        let outcome = match (
            run_action(&rig, &action),
            plan.projections.iter().find(|p| p.0 == index),
        ) {
            (Outcome::Result(got), Some((_, proj))) => Outcome::Result(project(got, *proj)),
            (other, _) => other,
        };
        let want_threw = expected.get("threw");
        let want_result = expected.get("result");
        // The delta (`load-file-throws-on-metadata-missing-keys`): the TS threw a JavaScript error, Rust answers nothing
        // and logs the skip.
        if SKIPPED_METADATA_CASES.contains(&id) {
            let golden_text = text_of(want_threw, &format!("{label}: threw"))?;
            check(
                js_error_split(&format!("x {golden_text}")).is_some(),
                || format!("{label}: the golden's error is not a JavaScript error text"),
            )?;
            check(matches!(outcome, Outcome::Result(None)), || {
                format!("{label}: Rust did not skip the title")
            })?;
            if let Action::GameInfo { app, .. } = &action {
                skipped.push(app.to_string());
            }
            continue;
        }
        match outcome {
            Outcome::Threw(error) => {
                let golden_text = text_of(want_threw, &format!("{label}: threw"))?;
                // The delta: a JavaScript error text is the engine's wording; Rust answers a fixed error.
                check(
                    js_error_split(&format!("x {golden_text}")).is_some(),
                    || format!("{label}: the golden's error is not a JavaScript error text"),
                )?;
                check(error.ends_with(":failed"), || {
                    format!("{label}: Rust answered {error:?}")
                })?;
            }
            Outcome::Result(got) => {
                check(want_threw.is_none(), || {
                    format!("{label}: the TS threw, Rust answered")
                })?;
                let want = force_reload_answer(id, index)
                    .or_else(|| {
                        (id == EMPTY_RELEASE_CASE)
                            .then(|| Some(kept_empty_release_entry().to_value()))
                    })
                    .unwrap_or_else(|| want_result.map(Json::to_value));
                check(got == want, || {
                    format!("{label} (call {index}): result {got:?}, golden {want:?}")
                })?;
            }
        }
    }

    // The log lines, in order.
    let mut want_logs = top
        .get("logs")
        .and_then(Json::as_array)
        .ok_or("no logs")?
        .to_vec();
    // A skipped title is logged like a file that cannot be parsed, after the lines the TS logged before it threw.
    for app in &skipped {
        want_logs.push(
            json::parse(
                json!({
                    "level": "error",
                    "prefix": "Legendary",
                    "text": format!("Failed to parse metadata for {app}: unexpected-shape"),
                })
                .to_string()
                .as_bytes(),
            )
            .map_err(|_| "the skip's log line".to_string())?,
        );
    }
    // A file that is not an object reads as no installs: its own warning is the only line (the TS's corrupted-file line is gone).
    if NOT_AN_OBJECT_CASES.contains(&id) {
        want_logs = vec![json::parse(
            json!({ "level": "warning", "prefix": "Legendary", "text": NOT_AN_OBJECT_WARNING })
                .to_string()
                .as_bytes(),
        )
        .map_err(|_| "the warning line".to_string())?];
    }
    // A title kept for its empty release list is logged like one whose release names no platform.
    if id == EMPTY_RELEASE_CASE {
        want_logs.push(
            json::parse(
                json!({
                    "level": "warning",
                    "prefix": "Legendary",
                    "text": format!("No platforms info for {EMPTY_RELEASE_APP}"),
                })
                .to_string()
                .as_bytes(),
            )
            .map_err(|_| "the warning line".to_string())?,
        );
    }
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, golden has {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    for (want, (level, prefix, text)) in want_logs.iter().zip(&got_logs) {
        let want_text = text_of(want.get("text"), "log text")?;
        check(
            text_of(want.get("level"), "log level")? == level_name(*level)
                && text_of(want.get("prefix"), "log prefix")? == prefix.as_str()
                && log_text_matches(want_text, text),
            || format!("log {text:?} at {level:?}, golden {want_text:?}"),
        )?;
        // Prohibition 1: no path in a line.
        check(!text.contains('/') && !text.contains('\\'), || {
            format!("log line carries a path: {text:?}")
        })?;
    }

    // The state, ordered: keys and number text count.
    let want_state = top.get("state").ok_or("no state")?;
    // The dropped entry is not in the library.
    let want_state = if DROPPED_ON_RELOAD_CASES.contains(&id) {
        planted(want_state, &["library"], Json::Arr(Vec::new()))
    } else {
        want_state.clone()
    };
    // The empty app name is not in the account.
    let want_state = if id == EMPTY_NAME_CASE {
        let named: Vec<Json> = want_state
            .get("allGames")
            .and_then(Json::as_array)
            .ok_or("no allGames")?
            .iter()
            .filter(|name| name.as_str().is_some_and(|n| !n.is_empty()))
            .cloned()
            .collect();
        planted(&want_state, &["allGames"], Json::Arr(named))
    } else {
        want_state
    };
    // No installs from a file that is not an object; the installed record of an app the third-party list also names stays whole.
    let want_state = if NOT_AN_OBJECT_CASES.contains(&id) {
        planted(&want_state, &["installedGames"], Json::Arr(Vec::new()))
    } else if id == INSTALLED_WINS_CASE {
        planted(
            &want_state,
            &["installedGames", "1", "1"],
            seeded_installed_entry(seed, "InstalledB"),
        )
    } else {
        want_state
    };
    // The kept title is in the library.
    let want_state = if id == EMPTY_RELEASE_CASE {
        planted(
            &want_state,
            &["library"],
            Json::Arr(vec![Json::Arr(vec![
                Json::Str(EMPTY_RELEASE_APP.to_string()),
                kept_empty_release_entry(),
            ])]),
        )
    } else {
        want_state
    };
    let want_state = &want_state;
    let got_state = state_snapshot(&rig.ctx);
    check(&got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(want_state))
        )
    })?;

    // The facets only some cases record.
    if let Some(files) = top.get("files") {
        let Json::Obj(files) = files else {
            return Err("files is not an object".to_string());
        };
        for (name, want) in files.iter() {
            let got = std::fs::read_to_string(rig.ctx.paths.config_dir.join(name))
                .map_or(Json::Null, Json::Str);
            // A fixed removal leaves the list as the seed had it (an absent file stays absent).
            let want = if (UNCHANGED_LIST_CASES.contains(&id) || id == DUPLICATE_ADD_CASE)
                && name == "third-party-installed.json"
            {
                seeded_files.get(name).map_or(Json::Null, |bytes| {
                    Json::Str(String::from_utf8_lossy(bytes).into_owned())
                })
            } else {
                want.clone()
            };
            check(got == want, || {
                format!("file {name}: {got:?}, expected {want:?}")
            })?;
        }
        // The one file this crate writes is the third-party list: every other file is as the seed had it.
        let mut others = config_files(&rig);
        let mut seeded = seeded_files.clone();
        others.remove("third-party-installed.json");
        seeded.remove("third-party-installed.json");
        // An add to a list that cannot be read keeps the unreadable file beside the new list, as the seed had it.
        if id == CORRUPT_ADD_CASE {
            check(
                others.remove(ASIDE_FILE)
                    == seeded_files.get("third-party-installed.json").cloned(),
                || format!("{ASIDE_FILE} is not the unreadable list the seed had"),
            )?;
        } else {
            check(!others.contains_key(ASIDE_FILE), || {
                format!("{ASIDE_FILE} appeared in a case that reads its list")
            })?;
        }
        check(others == seeded, || {
            "a file other than third-party-installed.json changed".to_string()
        })?;
    }
    if let Some(accepted) = top.get("extraAcceptedByLegendaryExtraSchema") {
        let info = dispatch_sync(
            "legendary_game_info",
            &[json!({ "appName": "Iris" })],
            &rig.ctx,
        )
        .map_err(|e| format!("Iris: {e}"))?;
        check(
            Json::Bool(extra_is_accepted(&info["extra"])) == *accepted,
            || {
                format!(
                    "extra {:?} against the golden's {accepted:?}",
                    info["extra"]
                )
            },
        )?;
    }

    // This plan writes no store: what a case seeded is as it was, and what it did not seed is not created.
    for (store, rev) in &stores {
        check(store.rev() == *rev, || "a store was written".to_string())?;
    }
    let user_data = &rig.ctx.launch.engine.paths.user_data;
    for (setup_present, rel) in [
        (
            plan.setup
                .iter()
                .any(|s| matches!(s, Setup::MacArch { .. })),
            "store/mac-arch.json",
        ),
        (
            plan.setup
                .iter()
                .any(|s| matches!(s, Setup::InstallInfo { .. })),
            "store_cache/legendary_install_info.json",
        ),
    ] {
        check(setup_present || !user_data.join(rel).exists(), || {
            format!("{rel} was created")
        })?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// The Mac arch cases (91.1-14): they write the library store and push the renderer, so they have their own replay
// ---------------------------------------------------------------------------------------------------------

const SWEEP_CASE: &str = "library--init--mac-arch-sweep-applies-verdicts";

fn is_mac_arch_case(id: &str) -> bool {
    id.starts_with("library--applymacarch--") || id == SWEEP_CASE
}

/// `seedLibraryStore` of the TS cases: the stored list before an `applyLegendaryMacArch`, in this key order.
const ARCH_STORED: &str = r#"[
  {"app_name":"OracleOther","runner":"legendary","title":"Oracle Other","is_installed":false},
  {"app_name":"OracleArch","runner":"legendary","title":"Oracle Arch Stored","is_installed":true}
]"#;

/// `seedSweepStores`: the stored list before the sweep.
const SWEEP_STORED: &str = r#"[
  {"app_name":"SweepA","runner":"legendary","title":"Sweep A"},
  {"app_name":"SweepB","runner":"legendary","title":"Sweep B"}
]"#;

/// The stored `legendary_library` list in the order the TS rig records it (sorted by app name).
fn stored_library_sorted(ctx: &LegendaryCtx) -> Json {
    let mut games = stores::get_library(ctx);
    games.sort_by_key(|game| {
        game.get("app_name")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    });
    Json::Arr(games)
}

/// One Mac arch golden against the Rust port: each call's result, the library store's writes, what the renderer was
/// pushed, the log lines, the in-memory state, the verdicts the Mac arch store holds, and (the sweep) what the probe
/// was asked.
fn replay_mac_arch_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = golden.as_object().ok_or("the case is not an object")?;
    let seed = text_of(top.get("seed"), "seed")?;
    check(text_of(top.get("case"), "case")? == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 9] = [
        "case",
        "fn",
        "seed",
        "calls",
        "processCalls",
        "storeWrites",
        "frontend",
        "logs",
        "state",
    ];
    for (key, _) in top.iter() {
        check(
            KNOWN_KEYS.contains(&key.as_str()) || key == "verdicts",
            || format!("the golden has a facet this replay does not compare: {key}"),
        )?;
    }

    let sweep = id == SWEEP_CASE;
    // A clock that stands still, so a write of the library store after the seed is one revision (see `FixedClock`).
    let mut rig = rig_with_clock(seed, Arc::new(FixedClock(1_700_000_000_000)));
    let probe = Arc::new(
        ScriptedMacArchProbe::new()
            .with("SweepA", MacArchVerdict::Bits64)
            .with("SweepB", MacArchVerdict::Bits64),
    );
    if sweep {
        rig.ctx = rig.ctx.clone().with_mac_arch_probe(probe.clone());
        apply_setup(
            &rig,
            &[Setup::MacArch {
                app: "SweepRecorded",
                verdict: "64",
            }],
        );
    }
    let library_store = rig
        .ctx
        .launch
        .engine
        .host
        .open_cache(
            &rig.ctx.launch.engine.paths.user_data.join("store_cache"),
            "legendary_library",
        )
        .map_err(|e| format!("legendary_library store: {e}"))?;
    let before_seed = library_store.rev();
    let seeded = json::parse((if sweep { SWEEP_STORED } else { ARCH_STORED }).as_bytes())
        .map_err(|e| format!("seed: {e:?}"))?;
    let Json::Arr(seeded) = seeded else {
        return Err("seed is not a list".to_string());
    };
    stores::set_library(&rig.ctx, seeded).map_err(|_| "seeding the library store".to_string())?;
    check(library_store.rev() > before_seed, || {
        "seeding did not write the library store".to_string()
    })?;
    // A write of the key now it exists moves the store's revision by one (the seeding one made the key).
    let per_write = 1;
    let after_seed = library_store.rev();
    let boot = matches!(
        id,
        "library--applymacarch--cached-and-stored" | "library--applymacarch--not-in-library"
    );
    if boot {
        run_action(&rig, &Action::Init);
    }

    let calls = top
        .get("calls")
        .and_then(Json::as_array)
        .ok_or("no calls")?;
    for expected in calls {
        let label = text_of(expected.get("call"), "call")?;
        let action = parse_label(label)?;
        let Outcome::Result(got) = run_action(&rig, &action) else {
            return Err(format!("{label}: Rust threw"));
        };
        let want = expected.get("result").map(Json::to_value);
        // A result that is an entry is compared whole: it carries the verdict the sweep recorded.
        check(got == want, || {
            format!("{label}: result {got:?}, golden {want:?}")
        })?;
    }

    // The library store: as many writes as the TS made, ending on the list the last of them wrote.
    let writes = top
        .get("storeWrites")
        .and_then(Json::as_array)
        .ok_or("no storeWrites")?;
    check(
        library_store.rev() - after_seed == per_write * writes.len() as u64,
        || {
            format!(
                "the library store moved by {} revisions, the golden has {} writes of {per_write}",
                library_store.rev() - after_seed,
                writes.len()
            )
        },
    )?;
    if let Some(last) = writes.last() {
        let want = last.get("value").ok_or("a write without a value")?;
        let got = stored_library_sorted(&rig.ctx);
        check(&got == want, || {
            format!(
                "the stored list differs.\nRust:   {}\ngolden: {}",
                String::from_utf8_lossy(&json::to_compact_bytes(&got)),
                String::from_utf8_lossy(&json::to_compact_bytes(want))
            )
        })?;
    }

    // What the renderer was pushed, in order.
    let want_frontend = top
        .get("frontend")
        .and_then(Json::as_array)
        .ok_or("no frontend")?;
    let got_frontend = rig.emitter.pushed();
    check(want_frontend.len() == got_frontend.len(), || {
        format!(
            "{} pushes, golden has {}: {got_frontend:?}",
            got_frontend.len(),
            want_frontend.len()
        )
    })?;
    for (want, (channel, args)) in want_frontend.iter().zip(&got_frontend) {
        let want_channel = text_of(want.get("channel"), "frontend channel")?;
        let want_payload = want.get("payload").ok_or("a push without a payload")?;
        check(
            want_channel == channel && args.len() == 1 && args[0] == want_payload.to_value(),
            || format!("push {channel} {args:?}, golden {want_channel} {want_payload:?}"),
        )?;
    }

    // The log lines, in order.
    let want_logs = top.get("logs").and_then(Json::as_array).ok_or("no logs")?;
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, golden has {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    for (want, (level, prefix, text)) in want_logs.iter().zip(&got_logs) {
        let want_text = text_of(want.get("text"), "log text")?;
        check(
            text_of(want.get("level"), "log level")? == level_name(*level)
                && text_of(want.get("prefix"), "log prefix")? == prefix.as_str()
                && want_text == text,
            || format!("log {text:?} at {level:?}, golden {want_text:?}"),
        )?;
    }

    // The in-memory state, ordered: the patched entry keeps the key order of the TS object.
    let want_state = top.get("state").ok_or("no state")?;
    let got_state = state_snapshot(&rig.ctx);
    check(&got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(want_state))
        )
    })?;

    if sweep {
        // The verdicts the Mac arch store holds after the sweep, by key.
        let store = open_store(&rig, "store/mac-arch");
        let Some(Json::Obj(verdicts)) = store.get("verdicts") else {
            return Err("the Mac arch store has no verdicts".to_string());
        };
        let got: BTreeMap<String, String> = verdicts
            .iter()
            .map(|(key, entry)| {
                (
                    key.clone(),
                    entry
                        .get("mac_arch")
                        .and_then(Json::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect();
        let Some(Json::Obj(want)) = top.get("verdicts") else {
            return Err("the golden has no verdicts".to_string());
        };
        let want: BTreeMap<String, String> = want
            .iter()
            .map(|(key, v)| (key.clone(), v.as_str().unwrap_or_default().to_string()))
            .collect();
        check(got == want, || format!("verdicts {got:?}, golden {want:?}"))?;
        // What the probe was asked: the binary the TS ran `lipo -archs` on, once per probed title, in order.
        let want_asked: Vec<String> = top
            .get("processCalls")
            .and_then(Json::as_array)
            .ok_or("no processCalls")?
            .iter()
            .filter(|c| c.get("command").and_then(Json::as_str) == Some("lipo"))
            .filter_map(|c| {
                c.get("args")
                    .and_then(Json::as_array)
                    .and_then(|a| a.get(1))
                    .and_then(Json::as_str)
                    .map(str::to_string)
            })
            .collect();
        let got_asked: Vec<String> = probe
            .asked()
            .into_iter()
            .map(|(_, path, exe)| format!("{path}/Contents/MacOS/{}", exe.unwrap_or_default()))
            .collect();
        check(got_asked == want_asked, || {
            format!("the probe was asked {got_asked:?}, the TS probed {want_asked:?}")
        })?;
    }
    Ok(())
}

/// What `legendaryGameInfoSchema.shape.extra` accepts of an entry's `extra`: `about` with a text description and
/// short description, a `reqs` array and a text `storeUrl` (the strict object of `gameInfoSchema.ts`; the zod
/// schema itself is TypeScript).
fn extra_is_accepted(extra: &Value) -> bool {
    let about = &extra["about"];
    about["description"].is_string()
        && about["shortDescription"].is_string()
        && extra["reqs"].is_array()
        && extra["storeUrl"].is_string()
        && extra.as_object().is_some_and(|o| {
            o.keys()
                .all(|k| ["about", "reqs", "storeUrl"].contains(&k.as_str()))
        })
}

// ---------------------------------------------------------------------------------------------------------
// The profile: setup, mutations, snapshots
// ---------------------------------------------------------------------------------------------------------

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `Date()` as Node prints it, in UTC: what the TS `CacheStore` writes beside every value.
fn js_date_text(ms: u64) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = (ms / 1_000) as i64;
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{} {} {day:02} {year} {:02}:{:02}:{:02} GMT+0000 (Coordinated Universal Time)",
        DAYS[((days + 4).rem_euclid(7)) as usize],
        MONTHS[(month - 1) as usize],
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60
    )
}

fn open_store(rig: &Rig, key: &str) -> Arc<Store> {
    let row = row_for_key(key).unwrap_or_else(|| panic!("no store row {key}"));
    let path = rig
        .ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{}.json", row.name.as_deref().unwrap()));
    rig.ctx.launch.engine.host.open_row(row, path).unwrap()
}

fn set_in(store: &Store, key: &str, value: Json) {
    store
        .apply(
            Op::Set {
                key: key.to_string(),
                value,
            },
            Origin::Rust,
        )
        .unwrap_or_else(|e| panic!("seeding {key}: {e:?}"));
}

/// Seeds what the TS case put in a store, and answers each seeded store with the revision it is at, so the case
/// can prove it never wrote one.
fn apply_setup(rig: &Rig, setup: &[Setup]) -> Vec<(Arc<Store>, u64)> {
    let mut stores = Vec::new();
    for item in setup {
        match item {
            Setup::MacArch { app, verdict } => {
                let store = open_store(rig, "store/mac-arch");
                let entry = json::parse(
                    format!(r#"{{"legendary:{app}":{{"mac_arch":"{verdict}","checkedAt":1}}}}"#)
                        .as_bytes(),
                )
                .unwrap();
                set_in(&store, "verdicts", entry);
                stores.push((store.clone(), store.rev()));
            }
            Setup::InstallInfo { app, info } => {
                let store = open_store(rig, "store_cache/legendary_install_info");
                set_in(&store, app, Json::from(info.clone()));
                let now = rig.ctx.launch.engine.clock.now_ms();
                set_in(
                    &store,
                    &format!("__timestamp.{app}"),
                    Json::Str(js_date_text(now)),
                );
                stores.push((store.clone(), store.rev()));
            }
        }
    }
    stores
}

fn apply_mutation(rig: &Rig, mutation: &Mutation) {
    match mutation {
        Mutation::Write { rel, text } => {
            let target = rig.ctx.paths.config_dir.join(rel);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, text).unwrap();
        }
        Mutation::Remove { rel } => {
            std::fs::remove_file(rig.ctx.paths.config_dir.join(rel)).unwrap()
        }
    }
}

/// Every file under the config directory, by relative path.
fn config_files(rig: &Rig) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(
        &rig.ctx.paths.config_dir,
        &rig.ctx.paths.config_dir,
        &mut out,
    );
    out
}

fn golden_of(id: &str) -> Json {
    let path = golden_dir(SLICE).join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

const TRACER: &str = "library--loadfile--normal-installed-mac";

#[test]
fn tracer_replays_the_seeded_mac_game() {
    replay_case(TRACER, &golden_of(TRACER)).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn the_floor_equals_the_manifest_and_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, LIBRARY_FLOOR, "MANIFEST count");
    assert_eq!(floor, LIBRARY_FLOOR, "MANIFEST floor");
    let on_disk = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("library--") && n.ends_with(".json"))
        .count();
    assert_eq!(on_disk, LIBRARY_FLOOR, "case files on disk");
}

/// Replaces the value at `path` in a copy of `golden`. A path segment is an object key or an array index.
fn planted(golden: &Json, path: &[&str], with: Json) -> Json {
    fn walk(node: &mut Json, path: &[&str], with: Json) {
        let Some((head, rest)) = path.split_first() else {
            *node = with;
            return;
        };
        let child = match node {
            Json::Obj(fields) => fields.get_mut(head),
            Json::Arr(items) => head.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        };
        walk(
            child.unwrap_or_else(|| panic!("no {head} on the way")),
            rest,
            with,
        );
    }
    let mut copy = golden.clone();
    walk(&mut copy, path, with);
    copy
}

/// Every comparison must be able to fail: each edit below is a copy of the tracer case that Rust must refuse.
#[test]
fn a_planted_mismatch_in_any_part_of_a_case_fails_the_replay() {
    let golden = golden_of(TRACER);
    assert!(
        replay_case(TRACER, &golden).is_ok(),
        "the unedited case passes"
    );
    let text = |s: &str| Json::Str(s.to_string());
    let edits: Vec<(&str, Json)> = vec![
        (
            "a call result",
            planted(&golden, &["calls", "0", "result", "title"], text("Other")),
        ),
        (
            "a call label",
            planted(
                &golden,
                &["calls", "0", "call"],
                text("getGameInfo(\"Other\")"),
            ),
        ),
        (
            "an entry of the state",
            planted(
                &golden,
                &["state", "library", "0", "1", "developer"],
                text("Somebody Else"),
            ),
        ),
        (
            "a number of the state",
            planted(
                &golden,
                &["state", "installedGames", "0", "1", "install_size"],
                json::parse(b"123456790").unwrap(),
            ),
        ),
        (
            "the game list",
            planted(&golden, &["state", "allGames"], Json::Arr(vec![])),
        ),
        (
            "a log line that Rust did not write",
            planted(
                &golden,
                &["logs"],
                json::parse(br#"[{"level":"warning","prefix":"Legendary","text":"x"}]"#).unwrap(),
            ),
        ),
    ];
    for (what, edited) in edits {
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "{what} was not caught"
        );
    }
    // Key order is part of the bytes: the same keys in another order are not the same entry.
    let Json::Obj(entry) = golden
        .get("state")
        .and_then(|s| s.get("library"))
        .and_then(|l| l.as_array())
        .and_then(|l| l.first())
        .and_then(|p| p.as_array())
        .and_then(|p| p.get(1))
        .cloned()
        .expect("the tracer entry")
    else {
        panic!("the entry is not an object")
    };
    let mut reversed = Obj::new();
    let mut fields: Vec<(&String, &Json)> = entry.iter().collect();
    fields.reverse();
    for (k, v) in fields {
        reversed.insert_js(k.clone(), v.clone());
    }
    let reordered = planted(
        &golden,
        &["state", "library", "0", "1"],
        Json::Obj(reversed),
    );
    assert!(
        replay_case(TRACER, &reordered).is_err(),
        "a reordered entry was not caught"
    );
}

/// The Mac arch replay compares its own facets, and each can fail: a changed store write, push, log line, verdict, probe
/// ask or state is refused.
#[test]
fn a_planted_mismatch_in_the_mac_arch_cases_fails_the_replay() {
    let text = |s: &str| Json::Str(s.to_string());
    let both = "library--applymacarch--cached-and-stored";
    let sweep = SWEEP_CASE;
    for id in [both, sweep] {
        replay_case(id, &golden_of(id)).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let cases: Vec<(&str, &str, Vec<&str>, Json)> = vec![
        (
            "a stored list written with another verdict",
            both,
            vec!["storeWrites", "1", "value", "0", "mac_arch"],
            text("32"),
        ),
        (
            "a push of another title",
            both,
            vec!["frontend", "0", "payload", "app_name"],
            text("Other"),
        ),
        (
            "the in-memory entry's verdict",
            both,
            vec!["state", "library", "0", "1", "mac_arch"],
            text("32"),
        ),
        (
            "a log line",
            sweep,
            vec!["logs", "0", "text"],
            text("macArch: SweepA native build is 32-bit"),
        ),
        (
            "a recorded verdict",
            sweep,
            vec!["verdicts", "legendary:SweepA"],
            text("32"),
        ),
        (
            "a probed binary",
            sweep,
            vec!["processCalls", "0", "args", "1"],
            text("/Applications/Oracle Games/Elsewhere"),
        ),
    ];
    for (what, id, path, with) in cases {
        let edited = planted(&golden_of(id), &path, with);
        assert!(
            replay_case(id, &edited).is_err(),
            "{what} was not caught in {id}"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// Every case
// ---------------------------------------------------------------------------------------------------------

fn case_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n.starts_with("library--"))
        .collect();
    ids.sort();
    ids
}

/// Every golden/library case, the staleness titles included, replays; the count is the manifest's.
#[test]
fn every_golden_library_case_replays() {
    let ids = case_ids();
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_case(id, &golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!(
        "golden library: compared {} floor {LIBRARY_FLOOR}",
        ids.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        ids.len(),
        failures.join("\n\n")
    );
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(
        ids.len(),
        count,
        "cases compared against the manifest count"
    );
    assert!(ids.len() >= floor && ids.len() >= LIBRARY_FLOOR);
    // Every staleness title of getGameInfoForceReloadStaleness.test.ts has its named case.
    for id in [
        "library--staleness--save-path-stale-until-refresh-installed",
        "library--staleness--description-omitted-defaults-to-empty",
        "library--staleness--description-null-defaults-to-empty",
    ] {
        assert!(ids.iter().any(|i| i == id), "{id} is not replayed");
    }
}

/// The edits below reach the facets the tracer does not: logs and their delta, a thrown error, a file the case
/// writes, a projected field, a stale cache and an order.
#[test]
fn a_planted_mismatch_in_the_other_facets_fails_the_replay() {
    let text = |s: &str| Json::Str(s.to_string());
    let cases: Vec<(&str, Vec<(&str, Json)>)> = vec![
        (
            "library--refreshinstalled--corrupted-file-logs-and-is-empty",
            vec![
                (
                    "the error class of a log line",
                    planted(
                        &golden_of("library--refreshinstalled--corrupted-file-logs-and-is-empty"),
                        &["logs", "0", "text"],
                        text("Corrupted installed.json file, cannot load installed games TypeError: x"),
                    ),
                ),
                (
                    "the prefix of a log line",
                    planted(
                        &golden_of("library--refreshinstalled--corrupted-file-logs-and-is-empty"),
                        &["logs", "0", "text"],
                        text("Corrupted installed.json files, cannot load installed games SyntaxError: x"),
                    ),
                ),
                (
                    "the level of a log line",
                    planted(
                        &golden_of("library--refreshinstalled--corrupted-file-logs-and-is-empty"),
                        &["logs", "0", "level"],
                        text("warning"),
                    ),
                ),
            ],
        ),
        (
            "library--loadfile--categories-missing-throws",
            vec![(
                "a call that threw becoming a result",
                planted(
                    &golden_of("library--loadfile--categories-missing-throws"),
                    &["calls", "0"],
                    json::parse(br#"{"call":"getGameInfo(\"OracleNoCategories\")","result":{}}"#)
                        .unwrap(),
                ),
            )],
        ),
        (
            "library--thirdparty--remove-an-absent-app-drops-the-last-entry",
            vec![(
                "the state after the call",
                planted(
                    &golden_of("library--thirdparty--remove-an-absent-app-drops-the-last-entry"),
                    &["state", "installedGames"],
                    json::parse(br#"[["ThirdA",{}]]"#).unwrap(),
                ),
            )],
        ),
        (
            "library--getgameinfo--cached-until-force-reload",
            vec![(
                "a projected title (the cache must not reload by itself)",
                planted(
                    &golden_of("library--getgameinfo--cached-until-force-reload"),
                    &["calls", "1", "result"],
                    text("Oracle Normal Renamed"),
                ),
            )],
        ),
        (
            "library--getlaunchoptions--every-kind-of-dlc-in-owned-order",
            vec![(
                "the order of the launch options",
                planted(
                    &golden_of("library--getlaunchoptions--every-kind-of-dlc-in-owned-order"),
                    &["calls", "0", "result"],
                    json::parse(br#"[{"name":"Safe Mode","parameters":"-safe"}]"#).unwrap(),
                ),
            )],
        ),
        (
            "library--staleness--description-null-defaults-to-empty",
            vec![(
                "the schema verdict",
                planted(
                    &golden_of("library--staleness--description-null-defaults-to-empty"),
                    &["extraAcceptedByLegendaryExtraSchema"],
                    Json::Bool(false),
                ),
            )],
        ),
    ];
    for (id, edits) in cases {
        assert!(
            replay_case(id, &golden_of(id)).is_ok(),
            "{id} replays unedited"
        );
        for (what, edited) in edits {
            assert!(
                replay_case(id, &edited).is_err(),
                "{id}: {what} was not caught"
            );
        }
    }
}

/// `third-party-add-duplicates-and-overwrites-a-corrupt-list` is a real difference only while the TS golden recorded a
/// duplicate entry, and the unreadable list is kept beside the new one.
#[test]
fn the_add_cases_differ_from_what_the_ts_recorded() {
    let duplicate = golden_of(DUPLICATE_ADD_CASE);
    let recorded_list = |golden: &Json| {
        golden
            .get("files")
            .and_then(|files| files.get("third-party-installed.json"))
            .and_then(Json::as_str)
            .unwrap()
            .to_string()
    };
    let recorded = recorded_list(&duplicate);
    assert_eq!(
        recorded.matches("ThirdA").count(),
        3,
        "the TS recorded the entry three times"
    );
    replay_case(DUPLICATE_ADD_CASE, &duplicate).unwrap_or_else(|e| panic!("{e}"));
    // The unreadable list is moved aside, not lost: a replay that expected no aside file would fail.
    let corrupt = golden_of(CORRUPT_ADD_CASE);
    replay_case(CORRUPT_ADD_CASE, &corrupt).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(recorded_list(&corrupt), r#"[["ThirdNew","Mac"]]"#);
}

/// `third-party-remove-of-an-absent-app-drops-the-last-entry` is a real difference only while the TS golden holds
/// bytes other than the seed's: each case recorded the file rewritten, and the replay expects it untouched.
#[test]
fn the_unchanged_list_cases_differ_from_what_the_ts_recorded() {
    for id in UNCHANGED_LIST_CASES {
        let golden = golden_of(id);
        let recorded = golden
            .get("files")
            .and_then(|files| files.get("third-party-installed.json"))
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("{id}: no recorded file"));
        let seed = text_of(golden.get("seed"), "seed").unwrap();
        let seeded = std::fs::read_to_string(
            golden_dir(SLICE)
                .join("seed")
                .join(seed)
                .join("third-party-installed.json"),
        )
        .ok();
        assert_ne!(
            seeded.as_deref(),
            Some(recorded),
            "{id}: the TS left the file as the seed had it, so the delta is not one"
        );
        replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// `load-file-throws-on-metadata-missing-keys` is a real difference only while the TS golden recorded a throw: the four cases
/// recorded `threw`, and the replay expects the title skipped, with the log line the skip adds.
#[test]
fn the_skipped_metadata_cases_differ_from_what_the_ts_recorded() {
    for id in SKIPPED_METADATA_CASES {
        let golden = golden_of(id);
        let calls = golden.get("calls").and_then(Json::as_array).unwrap();
        assert_eq!(calls.len(), 1, "{id}");
        assert!(
            calls[0].get("threw").is_some(),
            "{id}: the TS did not throw"
        );
        replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
        // The skip's log line is part of the comparison: a golden that already held it would be a replay that
        // expects it twice.
        let with_the_line = planted(
            &golden,
            &["logs"],
            Json::Arr(
                golden
                    .get("logs")
                    .and_then(Json::as_array)
                    .unwrap()
                    .iter()
                    .cloned()
                    .chain(std::iter::once(
                        json::parse(
                            br#"{"level":"error","prefix":"Legendary","text":"Failed to parse metadata for X: unexpected-shape"}"#,
                        )
                        .unwrap(),
                    ))
                    .collect(),
            ),
        );
        assert!(
            replay_case(id, &with_the_line).is_err(),
            "{id}: an extra recorded log line was not caught"
        );
    }
}

/// `force-reload-keeps-the-old-entry-and-merges-stale-install-fields` is a real difference only while the TS golden recorded the old
/// entry and the stale field: the replay expects other answers, and the golden holds the recorded ones.
#[test]
fn the_force_reload_cases_differ_from_what_the_ts_recorded() {
    for id in DROPPED_ON_RELOAD_CASES {
        let golden = golden_of(id);
        let calls = golden.get("calls").and_then(Json::as_array).unwrap();
        assert_eq!(
            calls[1].get("result").and_then(Json::as_str),
            Some("Oracle Normal"),
            "{id}: the TS answered the entry from before the reload"
        );
        let library = golden
            .get("state")
            .and_then(|state| state.get("library"))
            .and_then(Json::as_array)
            .unwrap();
        assert_eq!(library.len(), 1, "{id}: the TS kept the entry");
        replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    }
    let golden = golden_of(STALE_SAVE_PATH_CASE);
    let calls = golden.get("calls").and_then(Json::as_array).unwrap();
    assert_eq!(
        calls[0].get("result").and_then(Json::as_str),
        Some(STALE_SAVE_PATH_OLD),
        "the TS answered the stale save path of its in-memory map"
    );
    assert_eq!(
        calls[2].get("result").and_then(Json::as_str),
        Some(STALE_SAVE_PATH_NEW)
    );
    replay_case(STALE_SAVE_PATH_CASE, &golden).unwrap_or_else(|e| panic!("{e}"));
}

/// `legendary-library-ignores-empty-and-dotted-names` is a real difference only while the TS golden recorded the empty name,
/// and reading the same folder twice answers the same account.
#[test]
fn the_empty_name_case_differs_from_what_the_ts_recorded() {
    let golden = golden_of(EMPTY_NAME_CASE);
    let recorded: Vec<&str> = golden
        .get("state")
        .and_then(|state| state.get("allGames"))
        .and_then(Json::as_array)
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert!(recorded.contains(&""), "the TS recorded the empty name");
    replay_case(EMPTY_NAME_CASE, &golden).unwrap_or_else(|e| panic!("{e}"));

    // The probe edge: the folder read twice gives the same account, with a dotted file beside the others.
    let rig = rig("metadata-dir-files");
    std::fs::write(rig.ctx.paths.metadata_dir.join(".hidden.json"), "{}").unwrap();
    library::load_games_in_account(&rig.ctx);
    let first: Vec<String> = rig.ctx.library().all_games.iter().cloned().collect();
    assert_eq!(first, ["OracleA", "OracleB", "dotted.app.name"]);
    library::load_games_in_account(&rig.ctx);
    let second: Vec<String> = rig.ctx.library().all_games.iter().cloned().collect();
    assert_eq!(first, second);
}

/// `legendary-library-installed-json-is-an-object` is a real difference only while the TS golden recorded the corrupted-file line,
/// the index keys and the replaced record; a number, text or a boolean reads as no installs too, with the one warning.
#[test]
fn the_installed_json_cases_differ_from_what_the_ts_recorded() {
    let null = golden_of(NOT_AN_OBJECT_CASES[0]);
    let logs = null.get("logs").and_then(Json::as_array).unwrap();
    assert!(logs[0]
        .get("text")
        .and_then(Json::as_str)
        .is_some_and(|text| text.starts_with("Corrupted installed.json file")));
    let array = golden_of(NOT_AN_OBJECT_CASES[1]);
    let keyed = array
        .get("state")
        .and_then(|state| state.get("installedGames"))
        .and_then(Json::as_array)
        .unwrap();
    assert_eq!(keyed.len(), 2, "the TS keyed the array by index");
    for id in NOT_AN_OBJECT_CASES {
        replay_case(id, &golden_of(id)).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    let recorded = golden_of(INSTALLED_WINS_CASE);
    let replaced = recorded
        .get("state")
        .and_then(|state| state.get("installedGames"))
        .and_then(Json::as_array)
        .unwrap();
    assert_eq!(
        replaced[1].as_array().unwrap()[1]
            .get("platform")
            .and_then(Json::as_str),
        Some("Linux"),
        "the TS recorded the third-party entry in place of the installed one"
    );
    replay_case(INSTALLED_WINS_CASE, &recorded).unwrap_or_else(|e| panic!("{e}"));

    // Every other JSON that is not an object reads the same way: no installs and the one warning, never the corrupted line.
    for body in [
        "null",
        "[]",
        r#"[{"app_name":"A"}]"#,
        "7",
        r#""text""#,
        "true",
    ] {
        let rig = rig("installed-null");
        std::fs::write(&rig.ctx.paths.installed_json, body).unwrap();
        library::refresh_installed(&rig.ctx);
        assert!(rig.ctx.library().installed_games.is_empty(), "{body}");
        let lines = rig.recorder.lines.lock().unwrap().clone();
        assert_eq!(lines.len(), 1, "{body}: {lines:?}");
        assert_eq!(lines[0].0, Level::Warning, "{body}");
        assert_eq!(lines[0].2, NOT_AN_OBJECT_WARNING, "{body}");
    }
}

/// An app that `installed.json` and the third-party list both hold keeps the installed record, whichever file names it first.
#[test]
fn an_installed_record_is_never_replaced_by_a_third_party_one() {
    let rig = rig("third-party-appended");
    library::refresh_installed(&rig.ctx);
    let state = rig.ctx.library();
    let names: Vec<&String> = state.installed_games.keys().collect();
    assert_eq!(names, ["InstalledA", "InstalledB", "ThirdC"]);
    let kept = &state.installed_games["InstalledB"];
    assert_eq!(kept.get("platform").and_then(Json::as_str), Some("Mac"));
    assert_eq!(
        kept.get("install_path").and_then(Json::as_str),
        Some("/Applications/Oracle Games/Installed B")
    );
    assert_eq!(
        state.installed_games["ThirdC"]
            .get("platform")
            .and_then(Json::as_str),
        Some("Windows")
    );
}

/// `legendary-library-mobile-only-needs-a-mobile-release` is a real difference only while the TS golden recorded the empty-release
/// title skipped; a title is mobile-only only with a release, and every release naming only mobile platforms.
#[test]
fn the_empty_release_case_differs_from_what_the_ts_recorded() {
    let golden = golden_of(EMPTY_RELEASE_CASE);
    let calls = golden.get("calls").and_then(Json::as_array).unwrap();
    assert!(calls[0].get("result").is_none(), "the TS skipped the title");
    replay_case(EMPTY_RELEASE_CASE, &golden).unwrap_or_else(|e| panic!("{e}"));

    // The three shapes of a release list, over the twin seeds' metadata with its release list replaced.
    let rig = rig("mobile");
    library::load_games_in_account(&rig.ctx);
    let kept = |releases: &str| -> bool {
        let path = rig.ctx.paths.metadata_dir.join("MobileEmptyRelease.json");
        let mut metadata: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        metadata["metadata"]["releaseInfo"] = serde_json::from_str(releases).unwrap();
        std::fs::write(&path, metadata.to_string()).unwrap();
        let answer = dispatch_sync(
            "legendary_game_info",
            &[json!({ "appName": "MobileEmptyRelease", "forceReload": true })],
            &rig.ctx,
        )
        .unwrap();
        !answer.is_null()
    };
    assert!(kept("[]"), "an empty release list keeps the title");
    assert!(
        kept(r#"[{}]"#),
        "a release with no platform keeps the title"
    );
    assert!(
        kept(r#"[{"platform":[]}]"#),
        "a release that names no platform keeps the title"
    );
    assert!(
        !kept(r#"[{"platform":["iOS"]}]"#),
        "an iOS-only release skips it"
    );
    assert!(
        !kept(r#"[{"platform":["iOS"]},{"platform":["Android"]}]"#),
        "mobile-only releases skip it"
    );
    assert!(
        kept(r#"[{"platform":["iOS"]},{"platform":["Windows"]}]"#),
        "a desktop release keeps it"
    );
}

/// `legendary-library-mac-save-folder-before-install`: a title the metadata lists a Mac release for reads `CloudSaveFolder_MAC`
/// before it is installed, on a Mac host only; an install on another platform keeps the folder it had. The goldens (whose
/// cloud-save seed lists Windows releases only) replay as recorded.
#[test]
fn a_mac_title_reads_its_cloud_save_folder_before_it_is_installed() {
    const MAC_FOLDER: &str = "~/Library/Application Support/Oracle";
    // (app, release platforms, host) -> (cloud_save_enabled, save_folder).
    let answer = |app: &str, platforms: &str, host: Platform| -> (bool, String, bool) {
        let rig = rig("cloud-save");
        let path = rig.ctx.paths.metadata_dir.join(format!("{app}.json"));
        let mut metadata: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        metadata["metadata"]["releaseInfo"][0]["platform"] =
            serde_json::from_str(platforms).unwrap();
        std::fs::write(&path, metadata.to_string()).unwrap();
        let mut ctx = rig.ctx.clone();
        ctx.platform = host;
        library::load_games_in_account(&ctx);
        library::refresh_installed(&ctx);
        let info = dispatch_sync(
            "legendary_game_info",
            &[json!({ "appName": app, "forceReload": false })],
            &ctx,
        )
        .unwrap();
        (
            info["cloud_save_enabled"].as_bool().unwrap(),
            info["save_folder"].as_str().unwrap().to_string(),
            info["is_mac_native"].as_bool().unwrap(),
        )
    };
    let not_installed = "CloudMacAttributeNotInstalled";
    assert_eq!(
        answer(not_installed, r#"["Windows","Mac"]"#, Platform::Mac),
        (true, MAC_FOLDER.to_string(), true),
        "a Mac release on a Mac host reads the Mac folder before install"
    );
    assert_eq!(
        answer(not_installed, r#"["Windows"]"#, Platform::Mac),
        (false, String::new(), false),
        "no Mac release, no Mac folder"
    );
    for host in [Platform::Linux, Platform::Windows] {
        assert_eq!(
            answer(not_installed, r#"["Windows","Mac"]"#, host),
            (false, String::new(), true),
            "{host:?}: the Mac folder is for a Mac host"
        );
    }
    // Installed on another platform: the install's platform decides, as recorded.
    assert_eq!(
        answer(
            "CloudMacAttributeInstalledWindows",
            r#"["Windows","Mac"]"#,
            Platform::Mac
        ),
        (false, String::new(), false),
        "an install on Windows keeps the Windows folder"
    );
}

/// `deltas.json` names exactly the known differences (the log fixed-text rule, and the watcher that Rust arms at
/// boot even when `installed.json` is absent), and the replay's two rules for the first hold on their own.
#[test]
fn deltas_names_exactly_the_known_differences() {
    let bytes = std::fs::read(golden_dir(SLICE).join("deltas.json")).unwrap();
    let Json::Obj(deltas) = json::parse(&bytes).unwrap() else {
        panic!("deltas.json is not an object")
    };
    let keys: Vec<&str> = deltas.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "force-reload-keeps-the-old-entry-and-merges-stale-install-fields",
            "legendary-library-ignores-empty-and-dotted-names",
            "legendary-library-installed-json-is-an-object",
            "legendary-library-mac-save-folder-before-install",
            "legendary-library-mobile-only-needs-a-mobile-release",
            "legendary-log-fixed-text",
            "load-file-throws-on-metadata-missing-keys",
            "third-party-add-duplicates-and-overwrites-a-corrupt-list",
            "third-party-remove-of-an-absent-app-drops-the-last-entry",
            "third-party-write-is-not-atomic",
            "watcher-absent-at-boot",
            "watcher-keeps-installed-on-corrupt"
        ]
    );
    // Read by name, so a key added in sorted order does not move the others (the list above pins the order).
    let delta = |name: &str| {
        deltas
            .get(name)
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("no delta {name}"))
    };
    let adding = delta("third-party-add-duplicates-and-overwrites-a-corrupt-list");
    for case in [DUPLICATE_ADD_CASE, CORRUPT_ADD_CASE] {
        assert!(adding.contains(case), "the delta does not name {case}");
    }
    assert!(
        adding.contains(ASIDE_FILE),
        "the delta does not name the aside file"
    );
    let removal = delta("third-party-remove-of-an-absent-app-drops-the-last-entry");
    for case in UNCHANGED_LIST_CASES {
        let name = case.strip_prefix("library--thirdparty--").unwrap();
        assert!(removal.contains(name), "the delta does not name {name}");
    }
    let watcher = delta("watcher-absent-at-boot");
    assert!(
        watcher.contains("tests/watcher.rs"),
        "the watcher delta names the test that pins it"
    );
    let corrupt = delta("watcher-keeps-installed-on-corrupt");
    assert!(
        corrupt.contains("tests/watcher.rs"),
        "the corrupt-file delta names the test that pins it"
    );
    let reloading = delta("force-reload-keeps-the-old-entry-and-merges-stale-install-fields");
    for case in DROPPED_ON_RELOAD_CASES
        .iter()
        .chain(std::iter::once(&STALE_SAVE_PATH_CASE))
    {
        let name = case.strip_prefix("library--").unwrap();
        assert!(reloading.contains(name), "the delta does not name {name}");
    }
    let skipping = delta("load-file-throws-on-metadata-missing-keys");
    for case in SKIPPED_METADATA_CASES {
        let name = case.strip_prefix("library--loadfile--").unwrap();
        assert!(skipping.contains(name), "the delta does not name {name}");
    }
    let names = delta("legendary-library-ignores-empty-and-dotted-names");
    assert!(
        names.contains(EMPTY_NAME_CASE),
        "the delta does not name {EMPTY_NAME_CASE}"
    );
    let installed = delta("legendary-library-installed-json-is-an-object");
    for case in NOT_AN_OBJECT_CASES
        .iter()
        .chain(std::iter::once(&INSTALLED_WINS_CASE))
    {
        let name = case.strip_prefix("library--refreshinstalled--").unwrap();
        assert!(installed.contains(name), "the delta does not name {name}");
    }
    let mac = delta("legendary-library-mac-save-folder-before-install");
    for named in [
        "cloud-save-folder-mac-ignored-when-not-installed",
        "a_mac_title_reads_its_cloud_save_folder_before_it_is_installed",
        "clean_title_equals_the_typescript_over_the_recorded_corpus",
    ] {
        assert!(mac.contains(named), "the delta does not name {named}");
    }
    let mobile = delta("legendary-library-mobile-only-needs-a-mobile-release");
    assert!(
        mobile.contains(
            EMPTY_RELEASE_CASE
                .strip_prefix("library--loadfile--")
                .unwrap()
        ),
        "the delta does not name {EMPTY_RELEASE_CASE}"
    );
    let prose = delta("legendary-log-fixed-text");
    assert!(
        prose.contains("Prohibition 1"),
        "the delta names its reason"
    );

    // The rule for a line the TS ended with the JavaScript error object.
    assert!(log_text_matches(
        "Failed to parse metadata for X: Error: ENOENT: no such file or directory, open '<CONFIG>/m.json'",
        "Failed to parse metadata for X: unreadable"
    ));
    assert!(log_text_matches(
        "Corrupted installed.json file, cannot load installed games SyntaxError: <JSON parse error>",
        "Corrupted installed.json file, cannot load installed games invalid-json"
    ));
    assert!(log_text_matches(
        "Failed to read third-party-installed.json TypeError: thirdPartyData.map is not a function",
        "Failed to read third-party-installed.json unexpected-shape"
    ));
    // A line the TS wrote whole is compared whole, and a wrong category is not the delta.
    assert!(log_text_matches(
        "Incomplete metadata for X",
        "Incomplete metadata for X"
    ));
    assert!(!log_text_matches(
        "Incomplete metadata for X",
        "Incomplete metadata for Y"
    ));
    assert!(!log_text_matches(
        "Failed to parse metadata for X: Error: ENOENT: x",
        "Failed to parse metadata for X: invalid-json"
    ));
    assert!(!log_text_matches(
        "Failed to parse metadata for X: Error: ENOENT: x",
        "Failed to parse metadata for X: Error: ENOENT: x"
    ));
}

// ---------------------------------------------------------------------------------------------------------
// What the goldens cannot say
// ---------------------------------------------------------------------------------------------------------

/// What the scripted runner needs to resolve a binary: the user's alternative legendary, which it never runs.
fn with_scripted_runner(rig: &mut Rig, script: Vec<RunnerScriptStep>) -> Arc<ScriptedRunner> {
    std::fs::write(
        rig._home.root().join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let runner = ScriptedRunner::new(script, vec![]);
    rig.ctx = rig
        .ctx
        .clone()
        .with_runner(runner.clone())
        .with_epic_status(ScriptedEpicStatus::new(false));
    runner
}

/// The runner host the shell would append to `legendary_launch_options` (nothing of the process environment).
fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

fn op(rig: &Rig, name: &str, args: &[Value]) -> Result<Value, String> {
    dispatch_sync(name, args, &rig.ctx)
}

/// 91.1-19, `load-file-throws-on-metadata-missing-keys` (T-91.1-43): a refresh over an account whose first titles have
/// metadata with keys missing skips and logs each of them and loads the title after them, where the TS stopped at the
/// first and left the rest out of the library.
#[test]
fn a_refresh_skips_the_titles_with_missing_keys_and_loads_the_rest() {
    let mut rig = rig("metadata-unusable");
    // `Z...` sorts after the seed's four unusable `Oracle...` titles.
    std::fs::write(
        rig.ctx.paths.metadata_dir.join("ZGood.json"),
        metadata_file("ZGood", "Z Good", &["Windows"], "oracle-namespace"),
    )
    .unwrap();
    std::fs::write(&rig.ctx.paths.user_json, "{}").unwrap();
    with_scripted_runner(
        &mut rig,
        vec![RunnerScriptStep::new(
            &["list", "--third-party"],
            "list-third-party",
        )],
    );
    op(&rig, "legendary_refresh", &[host()]).unwrap();
    let state = rig.ctx.library();
    let loaded: Vec<&String> = state.library.keys().collect();
    assert_eq!(loaded, ["ZGood"]);
    assert_eq!(state.all_games.len(), 5);
    drop(state);
    let errors: Vec<String> = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(level, _, _)| *level == Level::Error)
        .map(|(_, _, text)| text.clone())
        .collect();
    for app in [
        "OracleNoCategories",
        "OracleNoMetadataKey",
        "OracleNoRelease",
    ] {
        let line = format!("Failed to parse metadata for {app}: unexpected-shape");
        assert!(errors.contains(&line), "{line} is not logged: {errors:?}");
    }
    // The title `loadAll` used to throw at no longer ends the sweep with the bare shape line.
    assert!(!errors.iter().any(|line| line == "unexpected-shape"));
}

/// 91.1-19, `force-reload-keeps-the-old-entry-and-merges-stale-install-fields`: the entry a forced reload drops is dropped from
/// the mirror too (the snapshot the renderer's mirror pulls), and an `installed.json` that cannot be read at the reload leaves
/// the installed set as it was, where a plain refresh would empty it.
#[test]
fn a_forced_reload_drops_the_entry_from_the_mirror_and_keeps_the_installed_set_when_the_file_is_unreadable(
) {
    let rig = rig("normal-game");
    op(&rig, "legendary_library_init", &[]).unwrap();
    let info = |force: bool| {
        op(
            &rig,
            "legendary_game_info",
            &[json!({ "appName": "OracleNormal", "forceReload": force })],
        )
        .unwrap()
    };
    assert_eq!(info(false)["title"], "Oracle Normal");
    let games_of = |snapshot: Value| snapshot["games"].as_array().unwrap().len();
    assert_eq!(
        games_of(op(&rig, "legendary_library_snapshot", &[]).unwrap()),
        1
    );

    // An installed.json that cannot be read: the reload still answers, and the installed set is not emptied.
    std::fs::write(&rig.ctx.paths.installed_json, "{ not json").unwrap();
    assert_eq!(info(true)["title"], "Oracle Normal");
    assert_eq!(rig.ctx.library().installed_games.len(), 1);
    let kept = "Corrupted installed.json file, keeping the installed games already loaded unexpected-shape";
    let logged = |text: &str| {
        rig.recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .any(|(level, _, line)| *level == Level::Error && line == text)
    };
    assert!(
        logged(kept) || logged(&kept.replace("unexpected-shape", "invalid-json")),
        "{:?}",
        rig.recorder.lines.lock().unwrap()
    );

    // The file is gone: the entry goes from the library and from the mirror.
    std::fs::remove_file(rig.ctx.paths.metadata_dir.join("OracleNormal.json")).unwrap();
    assert_eq!(info(true), Value::Null);
    assert!(rig.ctx.library().library.is_empty());
    assert_eq!(
        games_of(op(&rig, "legendary_library_snapshot", &[]).unwrap()),
        0
    );
}

/// 91.1-19, `refresh-reads-installed-json-twice` (T-91.1-60): a refresh reads `installed.json` once. Each read of a corrupt file
/// logs one line, so the lines counted are the reads (the TS read it in `refreshLegendary` and again in `refresh`, and logged twice).
#[test]
fn a_refresh_reads_installed_json_once() {
    let mut rig = rig("normal-game");
    std::fs::write(&rig.ctx.paths.installed_json, "{ not json").unwrap();
    std::fs::write(&rig.ctx.paths.user_json, "{}").unwrap();
    with_scripted_runner(
        &mut rig,
        vec![RunnerScriptStep::new(
            &["list", "--third-party"],
            "list-third-party",
        )],
    );
    op(&rig, "legendary_refresh", &[host()]).unwrap();
    let reads = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, text)| text.starts_with("Corrupted installed.json file"))
        .count();
    assert_eq!(reads, 1, "installed.json was read {reads} times");
    // The title still loads: the refresh did what it did before, once.
    assert!(rig.ctx.library().library.contains_key("OracleNormal"));
}

/// The names of `metadata/` come in byte order whatever order the files were made in (Node's `readdirSync`).
#[test]
fn load_games_in_account_takes_the_names_in_byte_order() {
    let rig = rig("not-installed-windows");
    let metadata = &rig.ctx.paths.metadata_dir;
    std::fs::remove_dir_all(metadata).unwrap();
    std::fs::create_dir_all(metadata).unwrap();
    // (Names that differ only in case would be one file on a case-insensitive file system.)
    for name in ["zeta", "Mid", "alpha", "Beta", "a.b", "9nine", "Yank"] {
        std::fs::write(metadata.join(format!("{name}.json")), "{}").unwrap();
    }
    std::fs::write(metadata.join("readme.txt"), "not metadata").unwrap();
    library::load_games_in_account(&rig.ctx);
    let names: Vec<String> = rig.ctx.library().all_games.iter().cloned().collect();
    assert_eq!(
        names,
        ["9nine", "Beta", "Mid", "Yank", "a.b", "alpha", "zeta"]
    );
}

#[test]
fn the_games_list_is_the_loaded_library_in_load_order() {
    let rig = rig("init-two-games");
    op(&rig, "legendary_library_init", &[]).unwrap();
    assert_eq!(op(&rig, "legendary_games_list", &[]), Ok(json!([])));
    for app in ["OracleTwo", "OracleOne"] {
        op(&rig, "legendary_game_info", &[json!({ "appName": app })]).unwrap();
    }
    let list = op(&rig, "legendary_games_list", &[]).unwrap();
    let titles: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Oracle Two", "Oracle One"]);
}

#[test]
fn a_bad_argument_is_the_fixed_text_and_an_app_name_cannot_leave_the_metadata_folder() {
    let rig = rig("not-installed-windows");
    let secret = "/Users/someone/secret-profile-path";
    for name in [
        "legendary_library_init",
        "legendary_refresh_installed",
        "legendary_games_list",
    ] {
        for bad in [vec![json!(secret)], vec![json!({ "n": secret })]] {
            assert_eq!(op(&rig, name, &bad), Err(format!("{name}:bad-args")));
        }
    }
    for name in ["legendary_game_info", "legendary_launch_options"] {
        let want = Err(format!("{name}:bad-args"));
        for bad in [
            vec![],
            vec![json!(secret)],
            vec![json!({})],
            vec![json!({ "appName": 5 })],
            vec![json!({ "appName": "X", "extra": secret })],
            vec![json!({ "appName": "X" }), json!(1)],
            vec![json!({ "appName": "../../outside" })],
            vec![json!({ "appName": "a/b" })],
            vec![json!({ "appName": "a\\b" })],
            vec![json!({ "appName": "a\u{0}b" })],
        ] {
            assert_eq!(op(&rig, name, &bad), want, "{bad:?}");
            // `legendary_launch_options` also takes the runner host: the same refusals with a host present, so
            // the app name rule itself is what answers.
            if name == "legendary_launch_options" && bad.len() == 1 {
                let with_host = [bad[0].clone(), host()];
                assert_eq!(op(&rig, name, &with_host), want, "{with_host:?}");
            }
        }
    }
    assert_eq!(
        op(
            &rig,
            "legendary_game_info",
            &[json!({ "appName": "X", "forceReload": "yes" })]
        ),
        Err("legendary_game_info:bad-args".to_string())
    );
}

/// T-91-27: a DLC name from a cached install info that climbs out of the metadata folder is not read.
#[test]
fn a_dlc_app_name_that_climbs_out_of_the_metadata_folder_is_not_read() {
    let rig = rig("launch-options");
    // A file where the climbing name would land: `metadata/../../x.json` is `<legendaryConfig>/x.json`.
    let outside = rig.ctx.paths.config_dir.parent().unwrap().join("x.json");
    std::fs::write(
        &outside,
        r#"{"metadata":{"customAttributes":{"AdditionalCommandLine":{"value":"-pwned"}}}}"#,
    )
    .unwrap();
    apply_mutation(
        &rig,
        &Mutation::Write {
            rel: "installed.json",
            text: r#"{"LaunchBase":{"app_name":"LaunchBase","platform":"Windows","executable":"Game.exe"},"../../x":{"app_name":"../../x","executable":""}}"#.to_string(),
        },
    );
    let info = install_info(
        json!([]),
        json!([{ "app_name": "../../x", "title": "Climber" }]),
    );
    apply_setup(
        &rig,
        &[Setup::InstallInfo {
            app: "LaunchBase",
            info,
        }],
    );
    op(&rig, "legendary_library_init", &[]).unwrap();
    let options = op(
        &rig,
        "legendary_launch_options",
        &[json!({ "appName": "LaunchBase" }), host()],
    )
    .unwrap();
    assert_eq!(options, json!([]));
    let logs = rig.recorder.lines.lock().unwrap().clone();
    assert!(
        logs.iter().any(|(level, _, text)| *level == Level::Warning
            && text
                == "Failed to load DLC metadata for ../../x (base game is LaunchBase): unreadable"),
        "{logs:?}"
    );
}

/// 91.1-13: a title with no usable cached install info asks legendary (`getInstallInfo`, as the TS
/// `getLaunchOptions` awaits it) instead of answering the fixed `install-info-not-cached` refusal. The cached cases
/// never run it. `golden/library_runner` pins the uncached answer against the TS.
#[test]
fn launch_options_ask_legendary_only_when_the_cached_install_info_is_not_usable() {
    let mut rig = rig("launch-options");
    let runner = with_scripted_runner(
        &mut rig,
        vec![RunnerScriptStep::for_subcommand("info", "info-json-Iris").repeating()],
    );
    op(&rig, "legendary_library_init", &[]).unwrap();
    let ask = || {
        op(
            &rig,
            "legendary_launch_options",
            &[json!({ "appName": "LaunchBase" }), host()],
        )
    };
    let safe = json!([{ "name": "Safe Mode", "parameters": "-safe" }]);
    let info = install_info(safe.clone(), json!([]));
    let seed = |info: &Value| {
        apply_setup(
            &rig,
            &[Setup::InstallInfo {
                app: "LaunchBase",
                info: info.clone(),
            }],
        )
    };

    // No cached info: legendary is asked (once) and its answer is the options (Iris has none).
    assert_eq!(ask(), Ok(json!([])));
    assert_eq!(runner.calls().len(), 1);
    // The answer was cached with a manifest, so the next ask runs nothing.
    assert_eq!(ask(), Ok(json!([])));
    assert_eq!(runner.calls().len(), 1);

    // Fresh, it answers from the cache and runs nothing.
    let stores = seed(&info);
    assert_eq!(ask(), Ok(safe.clone()));
    assert_eq!(runner.calls().len(), 1);
    // Five hours old: still fresh.
    let store = &stores[0].0;
    let now = rig.ctx.launch.engine.clock.now_ms();
    set_in(
        store,
        "__timestamp.LaunchBase",
        Json::Str(js_date_text(now - 5 * 60 * 60 * 1_000)),
    );
    assert_eq!(ask(), Ok(safe.clone()));
    assert_eq!(runner.calls().len(), 1);
    // Seven hours old: older than the six an entry lives, so it is absent and legendary is asked.
    set_in(
        store,
        "__timestamp.LaunchBase",
        Json::Str(js_date_text(now - 7 * 60 * 60 * 1_000)),
    );
    assert_eq!(ask(), Ok(json!([])));
    assert_eq!(runner.calls().len(), 2);
    // No timestamp: absent, like `CacheStore.get`.
    let stores = seed(&info);
    stores[0]
        .0
        .apply(
            Op::Delete {
                key: "__timestamp.LaunchBase".to_string(),
            },
            Origin::Rust,
        )
        .unwrap();
    assert_eq!(ask(), Ok(json!([])));
    assert_eq!(runner.calls().len(), 3);
    // An entry with no manifest is not usable either.
    let mut bare = info;
    bare.as_object_mut().unwrap().remove("manifest");
    seed(&bare);
    assert_eq!(ask(), Ok(json!([])));
    assert_eq!(runner.calls().len(), 4);
    assert!(runner.misses().is_empty(), "{:?}", runner.misses());
}

/// 91.1-13: when `getInstallInfo` throws, the op answers its message (the TS `getLaunchOptions` rejects with it).
#[test]
fn launch_options_answer_the_thrown_message_when_the_install_info_is_unusable() {
    let mut rig = rig("launch-options");
    with_scripted_runner(
        &mut rig,
        vec![RunnerScriptStep::for_subcommand("info", "list-third-party").repeating()],
    );
    op(&rig, "legendary_library_init", &[]).unwrap();
    let answer = op(
        &rig,
        "legendary_launch_options",
        &[json!({ "appName": "LaunchBase" }), host()],
    );
    let message = answer.expect_err("a non-JSON answer is a failure");
    assert!(
        message.starts_with("Failed to parse install info for LaunchBase with: "),
        "{message}"
    );
}

/// T-91-28: a malformed document is a logged, empty or skipped result, never a panic.
#[test]
fn malformed_files_never_panic() {
    let rig = rig("normal-game");
    op(&rig, "legendary_library_init", &[]).unwrap();
    let not_panic = |result: &Result<Value, String>| {
        assert!(
            !matches!(result, Err(e) if e.ends_with(":panic")),
            "{result:?}"
        );
    };
    for text in [
        "",
        "[]",
        "null",
        "5",
        "\"text\"",
        "{}",
        "{\"metadata\":null}",
        "{\"metadata\":[]}",
        "{\"metadata\":{\"categories\":[null]}}",
        "{\"metadata\":{\"categories\":[],\"releaseInfo\":[null]}}",
        "{\"metadata\":{\"categories\":[],\"releaseInfo\":[{\"platform\":\"Mac\"}]}}",
        "{\"metadata\":{\"categories\":[],\"releaseInfo\":[{}],\"title\":5}}",
        "{\"metadata\":{\"categories\":[],\"releaseInfo\":[{}],\"title\":\"T\",\"keyImages\":[null]}}",
        "{\"metadata\":{\"categories\":[],\"releaseInfo\":[{}],\"title\":\"T\",\"dlcItemList\":5}}",
        "\u{feff}{}",
    ] {
        apply_mutation(
            &rig,
            &Mutation::Write {
                rel: "metadata/OracleNormal.json",
                text: text.to_string(),
            },
        );
        not_panic(&op(
            &rig,
            "legendary_game_info",
            &[json!({ "appName": "OracleNormal", "forceReload": true })],
        ));
    }
    for text in ["", "[", "null", "5", "\"abc\"", "[null]", "{\"a\":null}"] {
        for rel in ["installed.json", "third-party-installed.json"] {
            apply_mutation(
                &rig,
                &Mutation::Write {
                    rel,
                    text: text.to_string(),
                },
            );
        }
        not_panic(&op(&rig, "legendary_refresh_installed", &[]));
        let _ = third_party::remove_installed_game(&rig.ctx, "OracleNormal");
        third_party::add_installed_game(&rig.ctx, "OracleNormal", "Mac");
    }
    // A directory where a file belongs is an unreadable file, not a crash.
    let dir = rig.ctx.paths.installed_json.clone();
    std::fs::remove_file(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::fs::remove_file(&rig.ctx.paths.third_party_installed_json).unwrap();
    not_panic(&op(&rig, "legendary_refresh_installed", &[]));
    assert!(rig.ctx.library().installed_games.is_empty());
}
