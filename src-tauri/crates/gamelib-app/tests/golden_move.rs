//! Replays the `golden/move` cases against `gamelib_app::move_game` (98.2-18).
//!
//! The goldens were recorded from the real TypeScript `moveInstall` handler and each router's `moveInstall`
//! (`src/backend/testUtils/moveOracle/`). A case holds what was asked (`input`) and every call made in order (`effects`),
//! each Rust request with the reply it was given. The port here answers each call with the recorded reply and fails on the
//! first call that is not the next recorded one.
//!
//! Where the port deliberately departs from the TypeScript, `deltas.json` names the departure, its reason and the effects
//! and answer each affected case has instead.
//!
//! A case's `tree` is built under its own temporary directory, which `<HOME>` in the golden stands for: the Steam arm's
//! folder checks read it. Nothing is moved or deleted by anything replayed here.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use gamelib_app::files::Flavour;
use gamelib_app::import::{DialogText, Text};
use gamelib_app::move_game::steam::{MoveAnswer, MoveAppRequest, SteamMovePorts};
use gamelib_app::move_game::{move_game, MoveLevel, MoveLine, MovePorts, MoveRequest};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 88;

/// The fewest cases each runner holds, so no arm goes unheld by losing its own goldens.
const RUNNER_FLOORS: [(&str, usize); 5] = [
    ("legendary", 8),
    ("gog", 13),
    ("nile", 8),
    ("sideload", 2),
    ("steam", 57),
];

/// The runners whose arms are not ported yet. Their cases are counted and skipped. Empty since 98.2-19, and held empty.
const PENDING_RUNNERS: &[&str] = &[];

/// The argument of each move op the shell puts the census into (`CENSUS_OPS`, `safety_dispatch.rs`).
const CENSUS_SLOTS: [(&str, usize); 3] = [
    ("legendary_move_install", 0),
    ("gog_move_install", 2),
    ("nile_move_install", 2),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/move")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The named departures from the TypeScript: for each case they name, what is expected instead.
fn deltas() -> BTreeMap<String, Value> {
    let mut cases = BTreeMap::new();
    for (delta, body) in read_json(&family_dir().join("deltas.json"))
        .as_object()
        .unwrap()
    {
        assert!(
            !body["reason"].as_str().unwrap().is_empty(),
            "{delta}: a delta needs a reason"
        );
        for (case, expected) in body["cases"].as_object().unwrap() {
            let previous = cases.insert(case.clone(), expected.clone());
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

/// `value` with every `<HOME>` in every string replaced by `root`.
fn homed(value: &Value, root: &str) -> Value {
    match value {
        Value::String(text) => Value::String(text.replace("<HOME>", root)),
        Value::Array(items) => Value::Array(items.iter().map(|item| homed(item, root)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), homed(item, root)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The temporary directory of one case, holding its tree. Its read-only folders are made writable again and the whole
/// directory removed on drop.
struct Tree {
    root: PathBuf,
    read_only: Vec<PathBuf>,
}

impl Tree {
    /// Builds `tree` under a fresh directory. Every entry must be under `<HOME>`.
    fn build(name: &str, tree: &Value) -> Tree {
        let made = std::env::temp_dir().join(format!(
            "gamelib-app-golden-move-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(&made).unwrap();
        let mut built = Tree {
            root: fs::canonicalize(&made).unwrap(),
            read_only: Vec::new(),
        };
        let at = |root: &Path, entry: &Value| {
            let path = text(entry);
            let rest = path
                .strip_prefix("<HOME>")
                .unwrap_or_else(|| panic!("{name}: {path} is outside the case's directory"));
            root.join(rest.trim_start_matches('/'))
        };
        for entry in tree.as_array().unwrap() {
            if let Some(dir) = entry.get("dir") {
                fs::create_dir_all(at(&built.root, dir)).unwrap();
            } else if let Some(file) = entry.get("file") {
                let file = at(&built.root, file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "").unwrap();
            } else if let Some(link) = entry.get("link") {
                let link = at(&built.root, link);
                fs::create_dir_all(link.parent().unwrap()).unwrap();
                #[cfg(unix)]
                std::os::unix::fs::symlink(at(&built.root, &entry["to"]), link).unwrap();
            } else {
                let folder = at(&built.root, &entry["readOnly"]);
                built.read_only.push(folder);
            }
        }
        for folder in &built.read_only {
            set_mode(folder, 0o500);
        }
        built
    }

    fn root(&self) -> &str {
        self.root.to_str().unwrap()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        for folder in &self.read_only {
            set_mode(folder, 0o700);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(unix)]
fn set_mode(folder: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_mode(_folder: &Path, _mode: u32) {}

/// Answers each call with what is recorded for it.
struct Scripted<'a> {
    name: &'a str,
    golden: &'a Value,
    remaining: RefCell<VecDeque<Value>>,
    /// The library's recorded install folder, which a reconcile rewrites.
    install_path: RefCell<Option<String>>,
}

impl Scripted<'_> {
    /// The next recorded effect, which this call must be. A Rust request is compared without its reply.
    fn next(&self, call: Value) -> Value {
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: an extra call {call}", self.name));
        let mut expected = effect.clone();
        let map = expected.as_object_mut().unwrap();
        map.remove("reply");
        map.remove("reject");
        map.remove("cancelled");
        assert_eq!(call, expected, "{}", self.name);
        effect
    }

    /// A Rust request's recorded answer: its reply, or the rejection.
    fn answered(effect: &Value) -> Result<Value, String> {
        match effect.get("reject") {
            Some(message) => Err(text(message)),
            None => Ok(effect["reply"].clone()),
        }
    }

    fn app_id(&self) -> &str {
        self.golden["input"]["appName"].as_str().unwrap()
    }

    /// The inline default the TypeScript asked a key with, when it gave one, is the port's default.
    fn check_default(&self, shown: &Text) {
        if let Some(recorded) = self.golden["texts"][shown.key].as_str() {
            assert_eq!(shown.default, recorded, "{}: {}", self.name, shown.key);
        }
    }
}

impl MovePorts for Scripted<'_> {
    fn exiting(&self) -> bool {
        false
    }

    fn flavour(&self) -> Flavour {
        Flavour::Posix
    }

    fn title(&self) -> String {
        text(&self.golden["input"]["title"])
    }

    fn protected_roots(&self) -> Vec<String> {
        vec!["<protectedRoots>".to_string()]
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.next(json!({ "frontend": "gameStatusUpdate", "payload": update }));
    }

    fn notify(&self, title: &str, body: &Text) {
        self.check_default(body);
        self.next(json!({ "notify": { "title": title, "body": body.key } }));
    }

    fn show_dialog(&self, dialog: &DialogText, error: Option<&str>) {
        self.check_default(&dialog.title);
        self.check_default(&dialog.message);
        let message = if dialog.message.default.contains("{{error}}") {
            let values = match error {
                Some(error) => json!({ "error": error }),
                None => json!({}),
            };
            format!("{} {values}", dialog.message.key)
        } else {
            dialog.message.key.to_string()
        };
        self.next(json!({
            "frontend": "showDialog",
            "title": dialog.title.key,
            "message": message,
            "type": "ERROR"
        }));
    }

    fn log(&self, line: &MoveLine) {
        let level = match line.level {
            MoveLevel::Error => "error",
            MoveLevel::Warning => "warning",
            MoveLevel::Info => "info",
        };
        self.next(json!({ "log": { "level": level, "message": line.message } }));
    }

    fn run_move(&self, op: &'static str, args: Vec<Value>) -> Result<Value, String> {
        let slot = CENSUS_SLOTS
            .iter()
            .find(|(name, _)| *name == op)
            .unwrap_or_else(|| panic!("{}: {op} takes no census", self.name))
            .1;
        let census = args[slot]
            .as_object()
            .unwrap_or_else(|| panic!("{}: {op} has no census argument", self.name));
        assert!(
            !census.contains_key("knownInstalls"),
            "{}: the census is the shell's",
            self.name
        );
        let effect = self.next(json!({ "rust": op, "args": args }));
        Self::answered(&effect)
    }
}

/// The Steam arm's ports, answered from the case: its recorded replies and, for the bridge lookup, its tree.
impl SteamMovePorts for Scripted<'_> {
    fn is_mac(&self) -> bool {
        self.golden["input"]["platform"] == "darwin"
    }

    fn bridge_install(&self) -> bool {
        let home = text(&self.golden["input"]["userHome"]);
        let app_id = self.app_id();
        let bottle = Path::new(&home).join(format!(
            "Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-{app_id}"
        ));
        let manifest =
            format!("drive_c/Program Files (x86)/Steam/steamapps/appmanifest_{app_id}.acf");
        bottle.join("cxbottle.conf").exists() && bottle.join(manifest).exists()
    }

    fn acf_listed(&self) -> bool {
        let effect = self.next(json!({
            "rust": "steampoll_acf_read_update",
            "args": [{ "roots": "<pollRoots:native>", "appId": self.app_id(), "source": "native" }]
        }));
        Self::answered(&effect).is_ok_and(|reply| !reply.is_null())
    }

    fn running_app_id(&self) -> u64 {
        let effect = self.next(json!({
            "rust": "steampoll_read_running_app_id",
            "args": [{ "strict": false }]
        }));
        Self::answered(&effect).map_or(0, |reply| reply.as_u64().unwrap())
    }

    fn library_targets(&self) -> Result<Value, String> {
        let effect = self.next(json!({ "rust": "steaminstall_library_targets", "args": [] }));
        Self::answered(&effect)
    }

    fn install_path(&self) -> Option<String> {
        self.install_path.borrow().clone()
    }

    /// Fails where the recorded move failed before Steam was asked: the next effect is then that failure's line.
    fn begin_request(&self) -> Result<(), String> {
        let prefix = format!("SteamGame.moveInstall failed for appId {}: ", self.app_id());
        let remaining = self.remaining.borrow();
        let failure = remaining
            .front()
            .and_then(|effect| effect["log"]["message"].as_str())
            .and_then(|message| message.strip_prefix(&prefix));
        match failure {
            Some(message) => Err(message.to_string()),
            None => Ok(()),
        }
    }

    /// A recorded cancel is followed by the cancel op, which the shell's port sends while the request runs.
    fn request_move(&self, request: &MoveAppRequest) -> MoveAnswer {
        let effect = self.next(json!({ "rust": "steaminstall_helper_request", "args": [request] }));
        let cancelled = effect["cancelled"] == true;
        if cancelled {
            self.next(json!({
                "rust": "steaminstall_cancel",
                "args": [{ "appId": self.app_id() }]
            }));
        }
        MoveAnswer {
            reply: Self::answered(&effect),
            cancelled,
        }
    }

    fn reconcile(&self) {
        let effect =
            self.next(json!({ "rust": "steamlib_reconcile", "args": [{ "mode": "focus" }] }));
        if let Some(path) = effect["reply"]["installPath"].as_str() {
            *self.install_path.borrow_mut() = Some(path.to_string());
        }
    }
}

#[test]
fn every_golden_move_is_reproduced() {
    let cases = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert!(cases.len() >= CASE_FLOOR, "{} cases", cases.len());
    assert_eq!(manifest["count"].as_u64().unwrap() as usize, cases.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);
    for (runner, floor) in RUNNER_FLOORS {
        let held = cases
            .iter()
            .filter(|(_, golden)| golden["input"]["runner"] == runner)
            .count();
        assert!(held >= floor, "{runner}: {held} cases, floor {floor}");
    }

    assert_eq!(PENDING_RUNNERS, [] as [&str; 0], "every arm is ported");
    let mut deltas = deltas();
    let mut replayed = 0usize;
    let mut pending = 0usize;
    for (name, golden) in &cases {
        let runner = text(&golden["input"]["runner"]);
        if PENDING_RUNNERS.contains(&runner.as_str()) {
            pending += 1;
            continue;
        }
        // The Steam move is macOS only; its trees need symlinks and read-only modes a Windows runner cannot build.
        if cfg!(windows) && runner == "steam" {
            deltas.remove(name);
            pending += 1;
            continue;
        }
        let tree = Tree::build(name, &golden["tree"]);
        let golden = &homed(golden, tree.root());
        let input = &golden["input"];
        let delta = deltas.remove(name).map(|delta| homed(&delta, tree.root()));
        let expected = match &delta {
            Some(delta) => {
                assert_ne!(
                    delta["effects"], golden["effects"],
                    "{name}: a delta that changes nothing"
                );
                delta
            }
            None => golden,
        };
        let ports = Scripted {
            name,
            golden,
            install_path: RefCell::new(input["installPath"].as_str().map(str::to_string)),
            remaining: RefCell::new(
                expected["effects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .cloned()
                    .collect(),
            ),
        };
        let request = MoveRequest {
            app_name: text(&input["appName"]),
            runner: Runner::parse(&runner).unwrap(),
            path: text(&input["path"]),
        };
        let answer = match move_game(&request, &ports) {
            Ok(()) => Value::Null,
            Err(message) => json!({ "rejected": message }),
        };
        assert_eq!(answer, expected["answer"], "{name}");
        let left = ports.remaining.borrow();
        assert!(left.is_empty(), "{name}: not called {left:?}");
        replayed += 1;
    }

    // A delta for a case that is not replayed would name nothing.
    let unused: Vec<&String> = deltas.keys().collect();
    assert!(
        unused.is_empty(),
        "deltas with no replayed case: {unused:?}"
    );
    assert_eq!(replayed + pending, cases.len());
    writeln!(
        std::io::stderr(),
        "golden_move: {replayed} replayed, {pending} pending in {PENDING_RUNNERS:?}"
    )
    .unwrap();
}
