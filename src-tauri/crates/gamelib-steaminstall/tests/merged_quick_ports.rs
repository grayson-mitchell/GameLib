//! The quick-task fixes merged into Phase 90.2 (plan 90.2-28) whose TypeScript owners Phase 90.1 had
//! already deleted, so each fix is carried here in the Rust port instead:
//!
//! - quick 261203-7g0: a native uninstall whose `remove_copy` delete errored (`deleteFailed: true`) is
//!   `failed` with the retry notice, not `refused`; a plain refusal stays `refused`;
//! - quick 261203-qaq: a bridge app whose bridge bottle holds it but whose ACF does not read is observed
//!   with `candidate: null` (and never named in the PICS read) instead of being left out of the pass;
//! - quick 261204-bjt: the launch update prompt's notice body places the game's title unescaped, because
//!   a native message box or notification shows `&amp;` literally;
//! - quick 261223-g2n (89 IN-05): a detection pass the library owner refuses logs `pics=owner-failed`
//!   and a warning with the refusal text, not the word of a failed PICS read.
//!
//! These are not goldens: the TS they would be recorded from no longer exists, so each case is written
//! by hand from the quick task's own TS test. A small world stands in for every port; nothing reaches
//! the network, a process or the real profile (the home is a fresh temp directory per test).

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bottle_steamapps_dir, bridge_bottle_name_for,
};
use gamelib_steaminstall::delete::{remove_native_install_directly, RemovalInputs};
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use gamelib_steaminstall::update::{
    detect_updates, update_prompt_plan, DetectArgs, PromptArgs, UpdateSettings,
};
use serde_json::{json, Value};

const APP: &str = "730";

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct World {
    home: tempfile::TempDir,
    /// The library entry's title for [`APP`].
    title: &'static str,
    /// What a `steampoll_*` op answers, by channel; an unlisted channel answers `null`.
    poll: Mutex<Vec<(&'static str, Value)>>,
    /// What `steamlib_update_observe` answers.
    observe_reply: Value,
    /// The owner op that answers `Err("<op>:no-owner")`; none by default.
    refuse: Option<&'static str>,
    /// Every owner op, poll op and CM read, in order, with its argument.
    calls: Mutex<Vec<(String, Value)>>,
    /// Every frontend emit, as `(channel, payload)`.
    emits: Mutex<Vec<(String, Value)>>,
}

impl World {
    fn new(poll: Vec<(&'static str, Value)>) -> Arc<World> {
        World::titled(poll, "Oracle Game")
    }

    fn titled(poll: Vec<(&'static str, Value)>, title: &'static str) -> Arc<World> {
        World::built(poll, title, None)
    }

    fn built(
        poll: Vec<(&'static str, Value)>,
        title: &'static str,
        refuse: Option<&'static str>,
    ) -> Arc<World> {
        Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            title,
            refuse,
            poll: Mutex::new(poll),
            observe_reply: json!({
                "rev": 1,
                "appId": APP,
                "state": { "appId": APP, "state": "unknown", "reason": "acf-unreadable" }
            }),
            calls: Mutex::new(Vec::new()),
            emits: Mutex::new(Vec::new()),
        })
    }

    fn root(&self) -> PathBuf {
        fs::canonicalize(self.home.path()).expect("canonical home")
    }

    fn ctx(self: &Arc<World>) -> InstallCtx {
        let root = self.root();
        InstallCtx {
            cm: self.clone(),
            owner: self.clone(),
            poll: self.clone(),
            safety: self.clone(),
            jobs: self.clone(),
            frontend: self.clone(),
            opener: self.clone(),
            helper: self.clone(),
            acks: self.clone(),
            sleeper: self.clone(),
            clock: self.clone(),
            paths: InstallPaths {
                home: root.clone(),
                user_data: root.join("GameLib"),
                manifest_cache_dir: root.join("GameLib").join("depot-manifests"),
                locales_dir: root.join("locales"),
            },
            catalog: Arc::new(Catalog::default()),
            platform: "darwin",
            shutdown: Shutdown::new(),
        }
    }

    fn note(&self, what: &str, args: Value) {
        locked(&self.calls).push((what.to_string(), args));
    }

    fn calls_to(&self, what: &str) -> Vec<Value> {
        locked(&self.calls)
            .iter()
            .filter(|(w, _)| w == what)
            .map(|(_, a)| a.clone())
            .collect()
    }

    fn emits_on(&self, channel: &str) -> Vec<Value> {
        locked(&self.emits)
            .iter()
            .filter(|(c, _)| c == channel)
            .map(|(_, p)| p.clone())
            .collect()
    }

    fn inputs(&self) -> RemovalInputs {
        serde_json::from_value(json!({
            "roots": {
                "steamRoot": self.root().join("Steam").to_string_lossy(),
                "bottleSteamappsRoot": null,
                "bridgeSteamappsRoot": null
            },
            "knownInstalls": [],
            "protectedRoots": []
        }))
        .expect("removal inputs")
    }
}

impl InstallCm for World {
    fn acquire(&self, _reason: &str, _app_name: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _reason: &str) -> Option<u32> {
        None
    }
    fn release(&self, _lease_id: u32) {}
    fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn product_info(
        &self,
        _lease_id: u32,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn depot_key(&self, _lease_id: u32, _app_id: u32, _depot_id: u32) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn manifest_request_code(
        &self,
        _lease_id: u32,
        _app_id: u32,
        _depot_id: u32,
        _manifest_id: String,
        _branch: String,
    ) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn content_servers(&self, _lease_id: u32, _app_id: Option<u32>) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.note("anon_product_info", json!(apps));
        Ok(json!({ "ok": false }))
    }
    fn ensure_client_ready(&self, _app_id: &str) -> Value {
        json!({ "status": "ready", "ready": true })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

impl LibOwner for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args);
        if self.refuse == Some(op) {
            return Err(format!("{op}:no-owner"));
        }
        match op {
            "steamlib_update_observe" => Ok(self.observe_reply.clone()),
            "steamlib_update_needs_pics" => Ok(json!({ "needsPics": true })),
            _ => Ok(Value::Null),
        }
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        (app_id == APP)
            .then(|| json!({ "app_name": APP, "title": self.title, "is_installed": true }))
    }
    fn app_ids(&self) -> Vec<String> {
        vec![APP.to_string()]
    }
}

impl PollOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args);
        Ok(locked(&self.poll)
            .iter()
            .find(|(channel, _)| *channel == op)
            .map(|(_, reply)| reply.clone())
            .unwrap_or(Value::Null))
    }
}

impl SafetyOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args);
        Err("unused".to_string())
    }
}

impl JobRunner for World {
    fn run(&self, _op: &str, _request: &Value, _host: Arc<dyn JobHost>) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn cancel(&self, _job_id: &str) -> bool {
        false
    }
}

impl Frontend for World {
    fn emit(&self, channel: &str, payload: Value) {
        locked(&self.emits).push((channel.to_string(), payload));
    }
    fn bus(&self, _event: &str, _payload: Value) {}
}

impl Opener for World {
    fn open(&self, url: &str) -> Result<(), String> {
        self.note("open", json!(url));
        Ok(())
    }
}

impl HelperRun for World {
    fn run(&self, argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        self.note("helper", json!(argv));
        HelperOutput::default()
    }
}

impl PromptAcks for World {
    fn get(&self, _app_id: &str) -> Option<String> {
        None
    }
    fn set(&self, _app_id: &str, _target_build: &str) -> Result<(), String> {
        Ok(())
    }
}

impl Sleeper for World {
    fn sleep(&self, _duration: Duration) {}
}

impl Clock for World {
    fn now_ms(&self) -> u64 {
        1_795_953_600_000
    }
}

// ---------------------------------------------------------------------------------------------
// Quick 261203-7g0: a failed delete is a failed uninstall
// ---------------------------------------------------------------------------------------------

/// The poll answers for a direct native removal: the copy reads absent (so the safety pre-check is
/// skipped, as `refuseUnsafeCopy` does) and `remove_copy` refuses with `refused`.
fn removal_world(refused: Value) -> Arc<World> {
    World::new(vec![
        ("steampoll_acf_read_state", json!({ "state": "absent" })),
        ("steampoll_acf_remove_copy", refused),
    ])
}

#[test]
fn a_remove_copy_whose_delete_failed_is_a_failed_uninstall_with_the_retry_notice() {
    let world = removal_world(json!({
        "status": "refused",
        "source": "native",
        "reason": "manifest remove failed",
        "deleteFailed": true
    }));
    let result = remove_native_install_directly(&world.ctx(), APP, &world.inputs());

    assert_eq!(
        result,
        json!({
            "stdout": "",
            "stderr": "Failed to remove native install: manifest remove failed for appId 730",
            "failed": true
        }),
        "failed, not refused, and the pending-adoption record is kept (no clear flag)"
    );
    let notices = world.emits_on("steamRequestNotice");
    assert_eq!(notices.len(), 1, "one retry notice: {notices:?}");
    assert_eq!(notices[0][0]["kind"], json!("uninstall-failed"));
    assert_eq!(notices[0][0]["appId"], json!(APP));
    // The caller sends the one `done` for a `failed` answer; this path sends none itself.
    assert!(world.emits_on("gameStatusUpdate").is_empty());
    // Nothing completes the uninstall: no adoption unwatch, no owner observe.
    assert!(world.calls_to("steampoll_adoption_unwatch").is_empty());
    assert!(world.calls_to("steamlib_uninstall_observe").is_empty());
}

#[test]
fn a_remove_copy_refusal_without_a_failed_delete_stays_refused() {
    for refused in [
        json!({ "status": "refused", "source": "native", "reason": "remove failed", "deleteFailed": false }),
        // A reply recorded before 261203-7g0 carries no flag (golden/uninstall's remove-failed case).
        json!({ "status": "refused", "source": "native", "reason": "remove failed" }),
    ] {
        let world = removal_world(refused);
        let result = remove_native_install_directly(&world.ctx(), APP, &world.inputs());

        assert_eq!(
            result,
            json!({
                "stdout": "",
                "stderr": "Refused to uninstall: remove failed for appId 730",
                "refused": true
            })
        );
        // 90.3-04: a guard refusal says so, with the unverified kind (the reason stays in the log).
        let notices = world.emits_on("steamRequestNotice");
        assert_eq!(notices.len(), 1, "the refusal shows one notice");
        assert_eq!(notices[0][0]["kind"], json!("uninstall-refused-unverified"));
        assert_eq!(
            world.emits_on("gameStatusUpdate").len(),
            1,
            "the refusal settles the tile"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Quick 261203-qaq: an unreadable bridge ACF is observed, not dropped
// ---------------------------------------------------------------------------------------------

/// A ready bridge bottle for [`APP`] whose `steamapps` holds its manifest file.
fn seed_bridge_bottle(world: &World) {
    let home = world.root();
    let bottle = bridge_bottle_name_for(APP).expect("a numeric app id has a bridge bottle name");
    let dir = bottle_dir(&home, &bottle);
    fs::create_dir_all(&dir).expect("bottle dir");
    fs::write(dir.join("cxbottle.conf"), "").expect("cxbottle.conf");
    let steamapps = bottle_steamapps_dir(&home, &bottle);
    fs::create_dir_all(&steamapps).expect("bridge steamapps");
    fs::write(steamapps.join(format!("appmanifest_{APP}.acf")), "").expect("the manifest");
}

fn settings(world: &World) -> UpdateSettings {
    UpdateSettings {
        default_steam_path: world.root().join("Steam").to_string_lossy().into_owned(),
        steam_bottle: None,
    }
}

#[test]
fn a_bridge_app_whose_acf_does_not_read_is_observed_with_no_candidate() {
    // `steampoll_acf_read_update_from_dir` answers `null`: the manifest is there but does not read.
    let world = World::new(Vec::new());
    seed_bridge_bottle(&world);

    let states = detect_updates(
        &world.ctx(),
        &settings(&world),
        &DetectArgs {
            app_ids: None,
            force: false,
            timeout_ms: None,
            prefetched_bridge_acf: None,
        },
    );

    let observed = world.calls_to("steamlib_update_observe");
    assert_eq!(
        observed.len(),
        1,
        "one observation for the app: {observed:?}"
    );
    assert_eq!(observed[0]["appId"], json!(APP));
    assert_eq!(observed[0]["kind"], json!("bridge"));
    assert_eq!(
        observed[0].get("candidate"),
        Some(&Value::Null),
        "the candidate key is sent, as null"
    );
    assert_eq!(observed[0]["pics"], json!({ "outcome": "notAsked" }));
    assert!(
        world.calls_to("steamlib_update_needs_pics").is_empty(),
        "an app with no ACF fields is never asked about"
    );
    assert!(
        world.calls_to("anon_product_info").is_empty(),
        "no PICS read"
    );
    assert_eq!(
        states,
        json!([{ "appId": APP, "state": "unknown", "reason": "acf-unreadable" }]),
        "the owner's state comes back instead of the app being left out"
    );
}

/// The bridge bottle's `steamapps` directory as the check spells it (the `steamappsDir` field).
fn bridge_steamapps_text(world: &World) -> String {
    let bottle = bridge_bottle_name_for(APP).expect("a bridge bottle name");
    bottle_steamapps_dir(&world.root(), &bottle)
        .to_string_lossy()
        .into_owned()
}

/// Runs one detection pass with `prefetched` handed over, the directory read answering `buildid` 111, and
/// returns the world so the caller can read the calls made.
fn detect_with_prefetched(
    prefetched: impl FnOnce(&str) -> (String, serde_json::Map<String, Value>),
) -> Arc<World> {
    let world = World::new(Vec::new());
    seed_bridge_bottle(&world);
    let dir = bridge_steamapps_text(&world);
    locked(&world.poll).push((
        "steampoll_acf_read_update_from_dir",
        json!({ "steamappsDir": dir, "buildid": "111", "stateFlags": 4 }),
    ));
    detect_updates(
        &world.ctx(),
        &settings(&world),
        &DetectArgs {
            app_ids: None,
            force: false,
            timeout_ms: None,
            prefetched_bridge_acf: Some(prefetched(&dir)),
        },
    );
    world
}

fn acf_fields_of(value: Value) -> serde_json::Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        other => panic!("not an object: {other}"),
    }
}

#[test]
fn a_prefetched_bridge_acf_for_this_app_and_directory_is_reused_without_a_read() {
    let world = detect_with_prefetched(|dir| {
        (
            APP.to_string(),
            acf_fields_of(json!({ "steamappsDir": dir, "buildid": "222", "stateFlags": 4 })),
        )
    });

    assert!(
        world
            .calls_to("steampoll_acf_read_update_from_dir")
            .is_empty(),
        "a matching hand-over stands in for the directory read"
    );
    let observed = world.calls_to("steamlib_update_observe");
    assert_eq!(observed.len(), 1, "one observation: {observed:?}");
    assert_eq!(observed[0]["candidate"]["buildid"], json!("222"));
}

#[test]
fn a_prefetched_bridge_acf_for_another_app_falls_back_to_the_directory_read() {
    let world = detect_with_prefetched(|dir| {
        (
            "440".to_string(),
            acf_fields_of(json!({ "steamappsDir": dir, "buildid": "222", "stateFlags": 4 })),
        )
    });

    assert_eq!(
        world.calls_to("steampoll_acf_read_update_from_dir").len(),
        1,
        "the other app's hand-over is not used"
    );
    let observed = world.calls_to("steamlib_update_observe");
    assert_eq!(observed.len(), 1, "one observation: {observed:?}");
    assert_eq!(
        observed[0]["candidate"]["buildid"],
        json!("111"),
        "the observation carries the on-disk fields"
    );
}

#[test]
fn a_prefetched_bridge_acf_for_another_steamapps_dir_falls_back_to_the_directory_read() {
    let world = detect_with_prefetched(|_| {
        (
            APP.to_string(),
            acf_fields_of(json!({
                "steamappsDir": "/elsewhere/steamapps",
                "buildid": "222",
                "stateFlags": 4
            })),
        )
    });

    assert_eq!(
        world.calls_to("steampoll_acf_read_update_from_dir").len(),
        1,
        "a hand-over naming another directory is not used"
    );
    let observed = world.calls_to("steamlib_update_observe");
    assert_eq!(observed.len(), 1, "one observation: {observed:?}");
    assert_eq!(
        observed[0]["candidate"]["buildid"],
        json!("111"),
        "the observation carries the on-disk fields"
    );
}

#[test]
fn an_app_with_no_bridge_bottle_and_no_native_manifest_is_still_left_out() {
    let world = World::new(Vec::new());

    let states = detect_updates(
        &world.ctx(),
        &settings(&world),
        &DetectArgs {
            app_ids: None,
            force: false,
            timeout_ms: None,
            prefetched_bridge_acf: None,
        },
    );

    assert!(world.calls_to("steamlib_update_observe").is_empty());
    assert_eq!(states, json!([]));
}

// ---------------------------------------------------------------------------------------------
// Quick 261204-bjt: its TS twin `updateLaunchPrompt.ts` was deleted in 90.1-26, so the case is here.
// ---------------------------------------------------------------------------------------------

#[test]
fn the_update_prompt_notice_places_the_title_unescaped() {
    let world = World::titled(Vec::new(), "Rock & Roll <Deluxe>");

    let plan = update_prompt_plan(
        &world.ctx(),
        &settings(&world),
        &PromptArgs {
            app_id: APP.to_string(),
            in_flight: true,
            queued_update: false,
            queue_running: false,
        },
    );

    assert_eq!(plan["kind"], json!("abort-notice"));
    assert_eq!(plan["title"], json!("Rock & Roll <Deluxe>"));
    let body = plan["body"].as_str().expect("a rendered body");
    assert!(
        body.starts_with("Rock & Roll <Deluxe> is updating."),
        "the title is placed as given, not HTML-escaped: {body}"
    );
}

// ---------------------------------------------------------------------------------------------
// Quick 261223-g2n (89 IN-05): an owner refusal has its own outcome word
// ---------------------------------------------------------------------------------------------

thread_local! {
    /// The log lines of this test's thread. `detect_updates` runs wholly on the calling thread, so the
    /// parallel tests stay apart.
    static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LINES.with(|lines| {
            lines
                .borrow_mut()
                .push(format!("{} {}", record.level(), record.args()));
        });
    }
    fn flush(&self) {}
}

/// Runs one detection pass over a bridge app with a readable ACF, so the owner is asked, with
/// `refuse` as the owner op that refuses. Answers the world, the states and the pass's log lines.
fn detect_refusing(refuse: Option<&'static str>) -> (Arc<World>, Value, Vec<String>) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });

    let world = World::built(Vec::new(), "Oracle Game", refuse);
    seed_bridge_bottle(&world);
    let dir = bridge_steamapps_text(&world);
    locked(&world.poll).push((
        "steampoll_acf_read_update_from_dir",
        json!({ "steamappsDir": dir, "buildid": "111", "stateFlags": 4 }),
    ));
    LINES.with(|lines| lines.borrow_mut().clear());
    let states = detect_updates(
        &world.ctx(),
        &settings(&world),
        &DetectArgs {
            app_ids: None,
            force: false,
            timeout_ms: None,
            prefetched_bridge_acf: None,
        },
    );
    let lines = LINES.with(|lines| lines.take());
    (world, states, lines)
}

/// The pass's one summary line.
fn summary_of(lines: &[String]) -> &str {
    let summaries: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("INFO Steam: update check apps="))
        .collect();
    assert_eq!(summaries.len(), 1, "one summary line: {lines:?}");
    summaries[0]
}

fn warns_of_refusal(lines: &[String], op: &str) -> bool {
    let refusal = format!("{op}:no-owner");
    let app = format!("appId {APP}");
    lines
        .iter()
        .any(|l| l.starts_with("WARN ") && l.contains(&refusal) && l.contains(&app))
}

#[test]
fn a_refused_needs_pics_is_reported_as_the_owners_failure() {
    let op = "steamlib_update_needs_pics";
    let (world, states, lines) = detect_refusing(Some(op));

    assert!(
        summary_of(&lines).ends_with("pics=owner-failed"),
        "{lines:?}"
    );
    assert!(warns_of_refusal(&lines, op), "{lines:?}");
    assert_eq!(states, json!([]));
    assert!(
        world.calls_to("anon_product_info").is_empty(),
        "no PICS read"
    );
    assert!(
        world.calls_to("steamlib_update_observe").is_empty(),
        "no observation"
    );
}

#[test]
fn a_refused_observation_is_reported_as_the_owners_failure() {
    let op = "steamlib_update_observe";
    let (_world, states, lines) = detect_refusing(Some(op));

    assert!(
        summary_of(&lines).ends_with("pics=owner-failed"),
        "{lines:?}"
    );
    assert!(warns_of_refusal(&lines, op), "{lines:?}");
    assert_eq!(states, json!([]));
}

#[test]
fn a_failed_pics_read_is_still_reported_as_failed() {
    let (world, _states, lines) = detect_refusing(None);

    assert_eq!(world.calls_to("anon_product_info"), vec![json!([730])]);
    assert!(summary_of(&lines).ends_with("pics=failed"), "{lines:?}");
}
