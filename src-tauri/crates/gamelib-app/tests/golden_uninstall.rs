//! Replays the `golden/uninstall` cases against `gamelib_app::uninstall` (98.2-08).
//!
//! The goldens were recorded from the real TypeScript `uninstallGameCallback` and the routers' `uninstall`
//! (`src/backend/testUtils/uninstallOracle/`). A case holds the facts the callback read (`input`) and every call it made
//! in order (`effects`), each Rust request with the reply it was given. The port here answers each call with the recorded
//! reply and fails on the first call that is not the next recorded one.
//!
//! Where the port deliberately departs from the TypeScript, `deltas.json` names the departure, its reason and the effects
//! each affected case has instead.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use gamelib_app::uninstall::steam::{
    BridgeRequest, PollSource, SteamRouteRequest, UninstallFailedNotice,
};
use gamelib_app::uninstall::{
    finish_steam_uninstall, uninstall, Blocked, BottleRequest, KnownInstall, Refusal, Removal,
    Runner, RunnerCall, SafetyRequest, ShownBottle, StatusUpdate, UninstallPorts, UninstallRequest,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 94;

/// The fewest cases each runner replays, so no arm goes unheld by losing its own goldens.
const RUNNER_FLOORS: [(&str, usize); 5] = [
    ("legendary", 28),
    ("gog", 18),
    ("nile", 18),
    ("sideload", 13),
    ("steam", 17),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/uninstall")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The named departures from the TypeScript: for each case they name, its name and the effects expected instead.
fn deltas() -> BTreeMap<String, (String, Value)> {
    let mut cases = BTreeMap::new();
    for (delta, body) in read_json(&family_dir().join("deltas.json"))
        .as_object()
        .unwrap()
    {
        assert!(
            !body["reason"].as_str().unwrap().is_empty(),
            "{delta}: a delta needs a reason"
        );
        for (case, effects) in body["cases"].as_object().unwrap() {
            let previous = cases.insert(case.clone(), (delta.clone(), effects.clone()));
            assert!(previous.is_none(), "{case}: two deltas");
        }
    }
    cases
}

/// Every case of the family: its name and its golden, sorted by name.
fn goldens() -> Vec<(String, Value)> {
    let mut names: Vec<String> = fs::read_dir(family_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "MANIFEST.json" && name != "deltas.json")
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let golden = read_json(&family_dir().join(format!("{name}.json")));
            (name, golden)
        })
        .collect()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_string()
}

/// The recorded paths are `/`-separated; a Windows host joins with `\`.
fn slashed(value: Value) -> Value {
    match value {
        Value::String(s) if s.starts_with("<root>") => Value::String(s.replace('\\', "/")),
        Value::Array(items) => items.into_iter().map(slashed).collect(),
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(k, v)| (k, slashed(v))).collect())
        }
        other => other,
    }
}

/// A recorded effect as the replay compares it: without the reply, and a shortcut request reduced to what the port is
/// handed (the snapshot of the game, whose install path tells a read before the run from one after it).
fn expected_call(effect: &Value) -> Value {
    let mut call = effect.clone();
    let map = call.as_object_mut().unwrap();
    map.remove("reply");
    map.remove("reject");
    let channel = map.get("rust").and_then(Value::as_str).unwrap_or_default();
    if channel.starts_with("shortcuts_") {
        let path = map["args"][0]["game"]
            .get("installPath")
            .cloned()
            .unwrap_or(Value::Null);
        return json!({ "rust": channel, "installPath": path });
    }
    call
}

/// Answers the case's recorded facts, and each call with the reply recorded for it.
struct Scripted<'a> {
    name: &'a str,
    input: &'a Value,
    remaining: RefCell<VecDeque<Value>>,
    ran: Cell<bool>,
    host: Host,
    /// What the leftover removal answers; no golden records it, and none is answered by default.
    leftovers: Vec<Removal>,
    /// For each call of the leftover removal, the effect recorded next when it was made.
    leftover_calls: RefCell<Vec<Value>>,
}

/// What the port answers that no golden records; [`Host::default`] is the recorder's host.
#[derive(Clone, Copy, Default)]
struct Host {
    no_native_roots: bool,
    no_bridge_root: bool,
    bridge_authoritative: bool,
    no_library_title: bool,
}

impl<'a> Scripted<'a> {
    fn new(name: &'a str, input: &'a Value, effects: &Value) -> Self {
        Scripted {
            name,
            input,
            // `dropSettingsDoc` is left out of every recording: the port has no such call since 98.5-08. It dropped the
            // TypeScript's cached copy of a deleted settings document; the shell's copy goes with the removal's eviction.
            remaining: RefCell::new(
                effects
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|effect| effect.get("dropSettingsDoc").is_none())
                    .cloned()
                    .collect(),
            ),
            ran: Cell::new(false),
            host: Host::default(),
            leftovers: Vec::new(),
            leftover_calls: RefCell::new(Vec::new()),
        }
    }

    /// The next recorded effect, which this call must be.
    fn next(&self, call: Value) -> Value {
        let call = slashed(call);
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: an extra call {call}", self.name));
        assert_eq!(call, expected_call(&effect), "{}", self.name);
        effect
    }

    fn request(&self, channel: &str, args: Value) -> Result<Value, String> {
        let effect = self.next(json!({ "rust": channel, "args": args }));
        match effect.get("reject") {
            Some(message) => Err(text(message)),
            None => Ok(effect["reply"].clone()),
        }
    }

    fn shortcuts(&self, channel: &str, game: &Option<String>) -> Result<(), String> {
        let effect = self.next(json!({ "rust": channel, "installPath": game }));
        match effect.get("reject") {
            Some(message) => Err(text(message)),
            None => Ok(()),
        }
    }
}

/// The first item of a guard reply that is not `yes`.
fn blocked(reply: &Value) -> Blocked {
    let item = reply["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["verdict"] != "yes");
    Blocked {
        reason: item.map(|item| text(&item["reason"])),
        other_key: item.and_then(|item| item["otherKey"].as_str().map(str::to_string)),
    }
}

/// What a guard request that never answered reads as.
fn unanswered() -> Blocked {
    Blocked {
        reason: Some("rust-invoke-failed".to_string()),
        other_key: None,
    }
}

impl UninstallPorts for Scripted<'_> {
    /// The install path the game's info held when it was read.
    type Game = Option<String>;

    fn title(&self) -> String {
        text(&self.input["title"])
    }

    fn game(&self) -> Self::Game {
        let when = if self.ran.get() { "after" } else { "before" };
        self.input["game"][when]["installPath"]
            .as_str()
            .map(str::to_string)
    }

    fn stored_settings(&self) -> Option<Value> {
        let stored = &self.input["storedSettings"];
        stored.is_object().then(|| stored.clone())
    }

    fn default_wine_prefix(&self) -> Option<String> {
        self.input["defaultWinePrefix"].as_str().map(str::to_string)
    }

    fn known_installs(&self, excluding: Option<&str>) -> Option<Vec<KnownInstall>> {
        let census = self.input["census"].as_array()?;
        Some(
            census
                .iter()
                .map(|install| KnownInstall {
                    key: text(&install["key"]),
                    path: text(&install["path"]),
                })
                .filter(|install| Some(install.key.as_str()) != excluding)
                .collect(),
        )
    }

    /// No recorded case has two games in one prefix.
    fn prefix_user(&self, _prefix: &str, _excluding: &str) -> Option<String> {
        None
    }

    fn protected_roots(&self) -> Vec<String> {
        vec!["<protectedRoots>".to_string()]
    }

    fn known_title(&self, key: &str) -> Option<String> {
        match self.input["titles"].get(key) {
            Some(title) => Some(text(title)),
            None => key.split_once(':').map(|(_, app)| app.to_string()),
        }
    }

    fn games_config_dir(&self) -> String {
        text(&self.input["gamesConfigDir"])
    }

    fn fixes_dir(&self) -> String {
        text(&self.input["fixesDir"])
    }

    fn app_data_present(&self, path: &str) -> bool {
        let path = path.replace('\\', "/");
        self.input["appDataFiles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file.as_str() == Some(path.as_str()))
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.next(json!({ "frontend": "gameStatusUpdate", "payload": update }));
    }

    fn is_playing(&self) -> bool {
        false
    }

    fn push_refusal(&self, refusal: &Refusal) {
        self.next(json!({ "frontend": "removalRefusedNotice", "payload": refusal }));
    }

    fn notify_uninstalled(&self, title: &str) {
        self.next(json!({ "notify": { "title": title, "body": "notify.uninstalled" } }));
    }

    fn notify_uninstall_error(&self, title: &str) {
        self.next(json!({ "notify": { "title": title, "body": "notify.uninstallError" } }));
    }

    fn warn(&self, line: &str) {
        // A log line carries fixed words only: no path (quick 261120-ux8).
        assert!(!line.contains('/'), "{}: {line}", self.name);
    }

    fn check_removal(&self, request: &SafetyRequest) -> Result<(), Blocked> {
        let reply = self
            .request("safety_check_removal", json!([request]))
            .map_err(|_| unanswered())?;
        if reply["overall"] == "yes" {
            Ok(())
        } else {
            Err(blocked(&reply))
        }
    }

    fn remove_tree(&self, request: &SafetyRequest) -> Removal {
        let Ok(reply) = self.request("safety_remove_tree", json!([request])) else {
            return Removal::Failed(unanswered());
        };
        match reply["outcome"].as_str().unwrap() {
            "removed" => Removal::Removed,
            "refused" => Removal::Refused(blocked(&reply)),
            _ => Removal::Failed(blocked(&reply)),
        }
    }

    fn remove_game_bottle(&self, request: &BottleRequest) -> Result<Value, String> {
        self.request("engine_bottle_remove_per_game", json!([request]))
    }

    fn poll_roots(&self, source: PollSource) -> Option<Value> {
        match source {
            PollSource::Native => (!self.host.no_native_roots).then(|| json!("<pollRoots:native>")),
            PollSource::Bridge => (!self.host.no_bridge_root).then(|| json!("<pollRoots:bridge>")),
        }
    }

    fn bridge_authoritative(&self) -> bool {
        self.host.bridge_authoritative
    }

    fn route_steam(&self, request: &SteamRouteRequest) -> Result<Value, String> {
        self.request("steamlaunch_uninstall", json!([request]))
    }

    fn remove_bridge_bottle(&self, request: &BridgeRequest) -> Result<Value, String> {
        self.request("steambridge_uninstall", json!([request]))
    }

    fn protected_bottle_names(&self) -> Vec<String> {
        vec!["Shared".to_string()]
    }

    fn library_title(&self) -> Option<String> {
        (!self.host.no_library_title).then(|| text(&self.input["title"]))
    }

    fn next_notice_seq(&self) -> u64 {
        let effect = self.next(json!({ "rust": "steampoll_next_notice_seq", "args": [] }));
        effect["reply"].as_u64().unwrap()
    }

    fn push_uninstall_failed(&self, notice: &UninstallFailedNotice) {
        self.next(json!({ "frontend": "steamRequestNotice", "payload": notice }));
    }

    fn remove_move_leftovers(&self) -> Vec<Removal> {
        let next = self.remaining.borrow().front().cloned();
        self.leftover_calls
            .borrow_mut()
            .push(next.unwrap_or(Value::Null));
        self.leftovers.clone()
    }

    fn run_uninstall(&self, call: &RunnerCall) -> Result<Value, String> {
        let (channel, args) = match call {
            RunnerCall::Legendary { app_name } => {
                ("legendary_uninstall", json!([{ "appName": app_name }]))
            }
            RunnerCall::Gog {
                app_name,
                should_remove_prefix,
                protected_roots,
            } => (
                "gog_uninstall",
                json!([
                    app_name,
                    { "shouldRemovePrefix": should_remove_prefix },
                    { "protectedRoots": protected_roots }
                ]),
            ),
            RunnerCall::Nile { app_name } => ("nile_uninstall", json!([app_name])),
            RunnerCall::Sideload {
                app_name,
                protected_roots,
            } => (
                "sideload_uninstall",
                json!([{ "appName": app_name, "protectedRoots": protected_roots }]),
            ),
        };
        let reply = self.request(channel, args);
        self.ran.set(reply.is_ok());
        reply
    }

    fn remove_shortcuts(&self, game: &Self::Game) -> Result<(), String> {
        self.shortcuts("shortcuts_remove", game)
    }

    fn remove_steam_shortcut(&self, game: &Self::Game) -> Result<(), String> {
        self.shortcuts("shortcuts_steam_remove", game)
    }

    fn forget_game_config(&self, app_name: &str) {
        self.next(json!({ "forgetConfig": app_name }));
    }

    fn await_steam(&self, request: &UninstallRequest) {
        self.next(json!({ "awaitSteam": request.app_name }));
    }
}

fn request_of(input: &Value, runner: Runner) -> UninstallRequest {
    UninstallRequest {
        app_name: text(&input["appName"]),
        runner,
        should_remove_prefix: input["shouldRemovePrefix"].as_bool().unwrap(),
        should_remove_setting: input["shouldRemoveSetting"].as_bool().unwrap(),
        confirmed: false,
        bottle: None,
    }
}

/// One case: every recorded effect, in order, and nothing more.
fn replay(name: &str, golden: &Value, effects: &Value) {
    let input = &golden["input"];
    let runner = Runner::parse(&text(&input["runner"]))
        .unwrap_or_else(|| panic!("{name}: a runner with no arm"));
    let port = Scripted::new(name, input, effects);
    uninstall(&request_of(input, runner), &port);
    assert_eq!(
        *port.remaining.borrow(),
        VecDeque::<Value>::new(),
        "{name}: recorded effects never happened"
    );
    // Leftovers go in exactly the cases that end uninstalled: after the last of the game's own files, right before the
    // "uninstalled" notification.
    let uninstalled = effects
        .as_array()
        .unwrap()
        .iter()
        .any(|effect| effect["notify"]["body"] == "notify.uninstalled");
    let called = port.leftover_calls.borrow();
    assert_eq!(called.len(), usize::from(uninstalled), "{name}");
    for next in called.iter() {
        assert_eq!(next["notify"]["body"], "notify.uninstalled", "{name}");
    }
    // The callback always resolved with nothing; the port answers nothing.
    assert_eq!(golden["answer"], Value::Null, "{name}");
}

#[test]
fn every_uninstall_case_replays() {
    let cases = goldens();
    let mut deltas = deltas();
    let (mut replayed, mut departed) = (0, 0);
    let mut by_runner: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, golden) in &cases {
        let runner = golden["input"]["runner"].as_str().unwrap();
        assert!(name.starts_with(&format!("{runner}--")), "{name}");
        let effects = match deltas.remove(name) {
            Some((delta, effects)) => {
                assert_ne!(
                    effects, golden["effects"],
                    "{name}: {delta} changes nothing"
                );
                departed += 1;
                effects
            }
            None => golden["effects"].clone(),
        };
        replay(name, golden, &effects);
        replayed += 1;
        *by_runner.entry(runner).or_default() += 1;
    }
    for (runner, floor) in RUNNER_FLOORS {
        let count = by_runner.get(runner).copied().unwrap_or_default();
        assert!(
            count >= floor,
            "{runner}: {count} cases replayed, below {floor}"
        );
    }
    assert!(
        deltas.is_empty(),
        "deltas naming no replayed case: {:?}",
        deltas.keys()
    );
    // Written past the harness's capture, so the counts show on a passing run too.
    writeln!(
        std::io::stderr(),
        "uninstall goldens: {replayed} replayed ({departed} by a named delta)"
    )
    .unwrap();
    assert!(
        cases.len() >= CASE_FLOOR,
        "{} cases, below the floor {CASE_FLOOR}",
        cases.len()
    );
}

#[test]
fn the_manifest_agrees_with_the_cases_and_the_floor() {
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert_eq!(
        manifest["count"].as_u64().unwrap() as usize,
        goldens().len()
    );
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);
}

// The guards no recorded case reaches: each runs one case's input with a changed host or reply.

/// Runs `golden`'s input over `effects` on `host`: every effect, in order, and nothing more.
fn run_on(golden: &Value, effects: &[Value], host: Host, remove_prefix: bool) {
    let mut input = golden["input"].clone();
    if remove_prefix {
        input["shouldRemovePrefix"] = json!(true);
        input["storedSettings"] = json!({ "winePrefix": "/gamelib-golden/prefixes/own", "wineCrossoverBottle": "Shared" });
    }
    let effects = Value::Array(effects.to_vec());
    let mut port = Scripted::new("a guard case", &input, &effects);
    port.host = host;
    uninstall(&request_of(&input, Runner::Steam), &port);
    assert_eq!(*port.remaining.borrow(), VecDeque::<Value>::new());
}

/// A golden and its recorded effects.
fn case(name: &str) -> (Value, Vec<Value>) {
    let golden = read_json(&family_dir().join(format!("{name}.json")));
    let effects = golden["effects"].as_array().unwrap().clone();
    (golden, effects)
}

fn done() -> Value {
    json!({ "frontend": "gameStatusUpdate",
            "payload": { "appName": "999000111", "runner": "steam", "status": "done" } })
}

fn error_notification() -> Value {
    json!({ "notify": { "title": "Test Game", "body": "notify.uninstallError" } })
}

#[test]
fn without_native_roots_the_route_is_never_asked() {
    let (golden, effects) = case("steam--success");
    let host = Host {
        no_native_roots: true,
        ..Host::default()
    };
    let expected = [effects[0].clone(), error_notification(), done()];
    run_on(&golden, &expected, host, false);
}

/// A hand-over removes none of the game's files; the finish removes what a finished uninstall removed at once.
#[test]
fn a_hand_over_to_steam_leaves_every_file_to_the_finish() {
    for name in ["steam--success", "steam--remove-settings"] {
        let (golden, mut effects) = case(name);
        let route = effects
            .iter()
            .position(|effect| effect["rust"] == "steamlaunch_uninstall")
            .unwrap();
        let removals = effects.split_off(route + 1);
        assert!(!removals.is_empty(), "{name}");
        effects[route]["reply"]["result"]["handedOffToSteam"] = json!(true);
        effects.push(json!({ "awaitSteam": golden["input"]["appName"] }));
        run_on(&golden, &effects, Host::default(), false);

        let removals = Value::Array(removals);
        let port = Scripted::new(name, &golden["input"], &removals);
        finish_steam_uninstall(&request_of(&golden["input"], Runner::Steam), &port);
        assert_eq!(*port.remaining.borrow(), VecDeque::<Value>::new());
    }
}

#[test]
fn an_unreadable_route_answer_never_reaches_a_removal() {
    let (golden, effects) = case("steam--bridge-removed");
    for reply in [
        json!(null),
        json!({}),
        json!({ "route": "bridge" }),
        json!({ "route": "bridge", "bottle": 7 }),
        json!({ "route": "native", "bottle": "b" }),
        json!({ "result": { "stdout": "" } }),
        json!({ "result": { "stdout": "", "stderr": "" }, "route": "bridge" }),
    ] {
        let mut route = effects[1].clone();
        route["reply"] = reply;
        let expected = [effects[0].clone(), route, error_notification(), done()];
        run_on(&golden, &expected, Host::default(), false);
    }
}

/// quick 261231-cdj: the report the box showed reaches the bridge op as it came.
#[test]
fn the_shown_bottle_report_reaches_the_bridge_op() {
    let (golden, mut effects) = case("steam--bridge-removed");
    let shown =
        json!({ "contents": { "found": ["drive_c/Games"], "complete": true }, "keep": true });
    effects[2]["args"][0]["bottle"] = shown.clone();
    let effects = Value::Array(effects);
    let port = Scripted::new("a shown report", &golden["input"], &effects);
    let mut request = request_of(&golden["input"], Runner::Steam);
    request.bottle = Some(ShownBottle(shown));
    assert!(!format!("{request:?}").contains("drive_c"));
    uninstall(&request, &port);
    assert_eq!(*port.remaining.borrow(), VecDeque::<Value>::new());
}

/// quick 261231-cdj: a bottle that holds more than was shown removes nothing, says why and ends stopped.
#[test]
fn a_bottle_that_holds_more_than_was_shown_ends_with_its_own_notice() {
    let (golden, effects) = case("steam--bridge-removed");
    let mut bridge = effects[2].clone();
    bridge.as_object_mut().unwrap().remove("reply");
    bridge["reject"] = json!("steambridge_uninstall:contents-changed");
    let expected = [
        effects[0].clone(),
        effects[1].clone(),
        bridge,
        json!({ "rust": "steampoll_next_notice_seq", "args": [], "reply": 7 }),
        json!({ "frontend": "steamRequestNotice", "payload": {
            "appId": "999000111", "title": "Test Game",
            "kind": "uninstall-refused-bottle-contents", "seq": 7 } }),
        done(),
    ];
    run_on(&golden, &expected, Host::default(), false);
}

/// quick 261231-cdj: an uninstall that keeps the bottle and could not remove the game removes nothing, says why
/// with the notice the Steam uninstall already has for it, and ends stopped.
#[test]
fn a_kept_bottle_whose_game_stayed_ends_with_the_notice_of_why() {
    for (word, kind) in [
        ("steambridge_uninstall:running", "uninstall-refused-running"),
        (
            "steambridge_uninstall:check-failed",
            "uninstall-check-failed",
        ),
        (
            "steambridge_uninstall:unverified",
            "uninstall-refused-unverified",
        ),
        (
            "steambridge_uninstall:unfinished",
            "uninstall-refused-unfinished",
        ),
        // Files are gone by then, so it is the failed uninstall's notice and not a "nothing was deleted" one.
        ("steambridge_uninstall:delete-failed", "uninstall-failed"),
    ] {
        let (golden, effects) = case("steam--bridge-removed");
        let mut bridge = effects[2].clone();
        bridge.as_object_mut().unwrap().remove("reply");
        bridge["reject"] = json!(word);
        let expected = [
            effects[0].clone(),
            effects[1].clone(),
            bridge,
            json!({ "rust": "steampoll_next_notice_seq", "args": [], "reply": 7 }),
            json!({ "frontend": "steamRequestNotice", "payload": {
                "appId": "999000111", "title": "Test Game", "kind": kind, "seq": 7 } }),
            done(),
        ];
        run_on(&golden, &expected, Host::default(), false);
    }
}

#[test]
fn a_bridge_uninstall_never_touches_the_stored_prefix() {
    // A bottled game's stored prefix is the shared Steam bottle: asked to remove it, the uninstall does nothing more.
    let (golden, effects) = case("steam--bridge-removed");
    run_on(&golden, &effects, Host::default(), true);
}

#[test]
fn the_observation_falls_back_to_the_native_roots() {
    let (golden, mut effects) = case("steam--bridge-removed");
    effects[2]["args"][0]["observe"]["roots"] = json!("<pollRoots:native>");
    let host = Host {
        no_bridge_root: true,
        ..Host::default()
    };
    run_on(&golden, &effects, host, false);
}

#[test]
fn bridge_authority_reaches_the_route_and_the_observation() {
    let (golden, mut effects) = case("steam--bridge-removed");
    effects[1]["args"][0]["facts"]["bridgeAuthoritative"] = json!(true);
    effects[2]["args"][0]["observe"]["bridgeAuthoritative"] = json!(true);
    let host = Host {
        bridge_authoritative: true,
        ..Host::default()
    };
    run_on(&golden, &effects, host, false);
}

#[test]
fn a_game_with_no_library_title_is_named_by_nothing() {
    let host = Host {
        no_library_title: true,
        ..Host::default()
    };
    let (golden, mut effects) = case("steam--bridge-error");
    effects[4]["payload"]["title"] = json!("");
    run_on(&golden, &effects, host, false);

    let (golden, mut effects) = case("steam--bridge-refused");
    effects[3]["payload"]
        .as_object_mut()
        .unwrap()
        .remove("title");
    // The TS sent done twice here (the named delta).
    effects.pop();
    run_on(&golden, &effects, host, false);
}

#[test]
fn a_bridge_refusal_outside_the_known_words_is_a_failure() {
    let (golden, effects) = case("steam--bridge-error");
    for reply in [
        json!({ "outcome": "refused", "reason": "made-up" }),
        json!({ "outcome": "refused" }),
        json!({ "outcome": "refused", "reason": "in-use", "otherKey": 7 }),
    ] {
        let mut effects = effects.clone();
        effects[2]["reply"] = reply;
        run_on(&golden, &effects, Host::default(), false);
    }
}

/// A folder an interrupted move left that stayed is told to the user, and the uninstall still ends as a finished one.
#[test]
fn a_leftover_that_stayed_pushes_one_refusal_and_the_uninstall_still_finishes() {
    let (golden, mut effects) = case("legendary--success");
    let input = &golden["input"];
    let notify = effects
        .iter()
        .position(|effect| effect["notify"]["body"] == "notify.uninstalled")
        .unwrap();
    let refusal = |outcome: &str, reason: &str| {
        json!({ "frontend": "removalRefusedNotice",
                "payload": { "kind": "remove-move-leftover", "outcome": outcome, "reason": reason,
                             "title": input["title"], "appName": input["appName"], "runner": "legendary" } })
    };
    // A word the notice does not know reads as `bad-reply`.
    effects.splice(
        notify..notify,
        [
            refusal("refused", "bad-reply"),
            refusal("failed", "delete-failed"),
        ],
    );
    let effects = Value::Array(effects);
    let mut port = Scripted::new("a leftover that stayed", input, &effects);
    let blocked = |reason: &str| Blocked {
        reason: Some(reason.to_string()),
        other_key: None,
    };
    port.leftovers = vec![
        Removal::Removed,
        Removal::Refused(blocked("holds-another-leftover")),
        Removal::Failed(blocked("delete-failed")),
    ];
    uninstall(&request_of(input, Runner::Legendary), &port);
    assert_eq!(*port.remaining.borrow(), VecDeque::<Value>::new());
    assert_eq!(port.leftover_calls.borrow().len(), 1);
}
