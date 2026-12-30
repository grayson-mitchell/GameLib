//! Replays `golden/uninstall` (90.1-08, recorded from the TypeScript `uninstall()` native half) against
//! `uninstall::uninstall_native`.
//!
//! Each step's `input` is `{ appId, mode }`. The replay builds the [`UninstallArgs`] the route shell
//! would send for the case's fake HOME (the poll roots from the seeded `defaultSteamPath` and the
//! default bottle names, no bridge authority, no other store's installs, the home-derived protected
//! roots) and compares:
//!
//! - every `steampoll_*`, `safety_*` and `steamlib_*` call, in order, through the scripted ports;
//! - every helper run (`ps` and `--steam-uninstallapp`), argv and timeout;
//! - the `steamRequestNotice`, `removalRefusedNotice` and `gameStatusUpdate` emits and the opened URL;
//! - `result.result`, the `ExecResult`;
//! - `files.removed`.
//!
//! What is the shell's, and so not compared as recorded:
//!
//! - the pending-adoption record and its page-status push. Where the TS cleared the record it pushed
//!   `steamAdoptionStatusChanged` and wrote `store_cache/steam_pending_adoption.json`. The Rust does the
//!   `steampoll_adoption_unwatch` half and answers `clearPendingAdoption: true`. So that emit is taken
//!   out of the recording before the compare, and the reply must carry the flag exactly when the
//!   recording holds the emit.
//! - `result.entry`, the TS mirror after the owner's push.
//!
//! The deletion. `steampoll_acf_remove_copy` is a scripted Rust op here, so its effect is applied as the
//! recording gives it: the step's `files.removed` are deleted when that call is made. What the replay
//! proves is that the call is made exactly when the TypeScript made it, after the same safety verdict,
//! and that every refusal leaves the seeded install folder on disk.
//!
//! POSIX only. Every case was recorded as `darwin`, and the running check matches folders in `ps`
//! output with POSIX separators. A Windows host would spell the fake HOME with `\`, so the replay does
//! not run there.
#![cfg(unix)]

mod common;
mod helper_port;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::delete::{
    KnownInstall, PollRoots, RemovalInputs, CLEAR_PENDING_ADOPTION, HANDED_OFF_TO_STEAM,
};
use gamelib_steaminstall::location::SYSTEM_STEAM_LIBRARY;
use gamelib_steaminstall::ports::PollOps;
use gamelib_steaminstall::uninstall::{uninstall_native, UninstallArgs, UninstallMode};
use helper_port::HelperPort;
use serde_json::{json, Value};

/// Where the uninstall oracle put the bundled helper.
const HELPER: &str = "GameLib/steam-bridge/gamelib-steam-bridge-helper";

/// The page-status push the shell now owns.
const ADOPTION_STATUS: &str = "steamAdoptionStatusChanged";

/// The scripted poll ops plus the effect of the scripted `remove_copy`: the step's recorded
/// `files.removed` are deleted when it is called.
struct RemoveCopyEffect {
    inner: Arc<Scripted>,
    removes: Mutex<Vec<String>>,
}

impl PollOps for RemoveCopyEffect {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let answer = PollOps::op(self.inner.as_ref(), op, args);
        if op == "steampoll_acf_remove_copy" {
            for path in self.removes.lock().unwrap().drain(..) {
                fs::remove_file(&path).expect("delete a recorded removed file");
            }
        }
        answer
    }
}

/// Every file and link under `root`, as `<HOME>/...` with `/`. Links are listed, never followed.
fn snapshot(home: &FakeHome) -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => walk(&path, out),
                Ok(_) => out.push(path),
                Err(_) => {}
            }
        }
    }
    let mut paths = Vec::new();
    walk(home.path(), &mut paths);
    paths
        .iter()
        .map(|p| home.normalise(&json!(p.to_string_lossy())))
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// `seed.stores.symlinks`: `{ link: target }`, both `<HOME>` paths.
fn seed_symlinks(case: &Case, home: &FakeHome) {
    let stores = case.seed_stores();
    let Some(links) = stores.get("symlinks").and_then(Value::as_object) else {
        return;
    };
    for (link, target) in links {
        let link = home.expand_text(link);
        let target = home.expand_text(target.as_str().unwrap_or_default());
        if let Some(parent) = Path::new(&link).parent() {
            fs::create_dir_all(parent).expect("create a symlink's parent");
        }
        std::os::unix::fs::symlink(&target, &link).expect("seed a symlink");
    }
}

/// The arguments the route shell would send for this case (see the file doc).
fn args_for(case: &Case, home: &FakeHome, input: &Value) -> UninstallArgs {
    let app_id = input["appId"].as_str().unwrap_or_default().to_string();
    let steam_root = case
        .seed_config()
        .and_then(|c| c["defaultSteamPath"].as_str())
        .map(|p| home.expand_text(p).replace('\'', ""))
        .unwrap_or_default();
    let mode = match input["mode"].as_str() {
        Some("direct") => UninstallMode::Direct,
        Some("delegate") => UninstallMode::Delegate,
        _ => UninstallMode::Gamelib,
    };
    let text = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
    let protected = std::iter::once(home.text())
        .chain(
            ["Desktop", "Documents", "Downloads", "Applications"]
                .iter()
                .map(|n| text(home.path().join(n))),
        )
        .collect();
    UninstallArgs {
        mode,
        native_copy: false,
        expected_path: None,
        inputs: RemovalInputs {
            roots: PollRoots {
                steam_root,
                bottle_steamapps_root: Some(text(bottle_steamapps_dir(
                    home.path(),
                    "GameLibSteam",
                ))),
                bridge_steamapps_root: bridge_bottle_name_for(&app_id)
                    .map(|name| text(bottle_steamapps_dir(home.path(), &name))),
            },
            bridge_authoritative: false,
            known_installs: Some(Vec::<KnownInstall>::new()),
            protected_roots: protected,
        },
        app_id,
    }
}

/// The step with the shell-owned adoption push taken out, and whether the recording held it.
fn without_adoption_push(step: &Step) -> (Step, bool) {
    let mut value = step.value.clone();
    let mut had = false;
    if let Some(emits) = value["emits"].as_array_mut() {
        let before = emits.len();
        emits.retain(|e| e["channel"] != json!(ADOPTION_STATUS));
        had = emits.len() != before;
    }
    (Step { value }, had)
}

/// The seeded install folder of the case's app, when it exists before the step.
fn seeded_install_folder(case: &Case, home: &FakeHome, app_id: &str) -> Option<String> {
    let library = case.seed_library()?;
    let path = library[app_id]["install"]["install_path"].as_str()?;
    let path = home.expand_text(path);
    Path::new(&path).exists().then_some(path)
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    replay_with_sleeps(case).0
}

/// [`replay`], and every sleep the Rust made through the scripted sleeper.
fn replay_with_sleeps(case: &Case) -> (Vec<String>, Vec<Duration>) {
    let home = FakeHome::for_case(case);
    seed_symlinks(case, &home);
    let scripted = Scripted::new(case, &home);
    let helper = HelperPort::new(scripted.clone(), &home, HELPER);
    let poll = Arc::new(RemoveCopyEffect {
        inner: scripted.clone(),
        removes: Mutex::new(Vec::new()),
    });
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.helper = helper.clone();
    ctx.poll = poll.clone();

    let mut problems = Vec::new();
    let mut sleeps = Vec::new();
    for (index, recorded) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, recorded.op());
        if recorded.op() != "uninstallNative" {
            problems.push(format!("{at}: an op this replay does not know"));
            continue;
        }
        let (step, had_adoption_push) = without_adoption_push(recorded);
        let input = step.input().clone();
        let args = args_for(case, &home, &input);
        let removed_want: BTreeSet<String> = step
            .files_removed()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        *poll.removes.lock().unwrap() = removed_want.iter().map(|p| home.expand_text(p)).collect();
        let folder = seeded_install_folder(case, &home, &args.app_id);
        let before = snapshot(&home);

        scripted.begin(&step);
        helper.begin(&step);
        let mut reply = uninstall_native(&ctx, &args);
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        sleeps.extend(scripted.sleeps());

        let cleared = reply
            .as_object_mut()
            .and_then(|r| r.remove(CLEAR_PENDING_ADOPTION))
            == Some(json!(true));
        if cleared != had_adoption_push {
            problems.push(format!(
                "{at}: clearPendingAdoption is {cleared}, the recording's adoption push is {had_adoption_push}"
            ));
        }
        // The TypeScript's answer did not tell a hand-over to Steam, whose poll it had started, from a finished uninstall.
        let handed_over = reply
            .as_object_mut()
            .and_then(|r| r.remove(HANDED_OFF_TO_STEAM))
            == Some(json!(true));
        let polled = json!(step.rust())
            .to_string()
            .contains("steampoll_uninstall_start");
        if handed_over != polled {
            problems.push(format!(
                "{at}: handedOffToSteam is {handed_over}, the recording's poll start is {polled}"
            ));
        }
        let reply = home.normalise(&reply);
        if &reply != step.result().get("result").unwrap_or(&Value::Null) {
            problems.push(format!(
                "{at}: the Rust answered {reply}, the recording says {}",
                step.result()["result"]
            ));
        }

        let after = snapshot(&home);
        let removed: BTreeSet<String> = before.difference(&after).cloned().collect();
        if removed != removed_want {
            problems.push(format!(
                "{at}: removed {removed:?}, the recording removed {removed_want:?}"
            ));
        }
        if step.result()["result"]["refused"] == json!(true) {
            if let Some(folder) = folder.filter(|f| !Path::new(f).exists()) {
                problems.push(format!(
                    "{at}: a refusal left no install folder at {folder}"
                ));
            }
        }
    }
    (problems, sleeps)
}

fn host_guard() {
    // The native-root check reads the system Steam library; on a host that has one the replay would
    // read the host's own Steam, so it refuses to run there, as the recorder does.
    assert!(
        !Path::new(SYSTEM_STEAM_LIBRARY).exists(),
        "{SYSTEM_STEAM_LIBRARY} exists on this host; uninstall cannot replay here"
    );
}

#[test]
fn the_setting_on_delete_runs_in_rust_through_the_guarded_removal() {
    host_guard();
    let (cases, _) = load_family("uninstall").expect("golden/uninstall loads");
    let case = cases
        .iter()
        .find(|c| c.id == "uninstall--gamelib-delete-ok")
        .expect("the tracer case is recorded");
    let step = &case.steps()[0];
    assert!(
        step.rust()
            .iter()
            .any(|e| e["channel"] == json!("safety_check_removal")),
        "the tracer records its safety check"
    );
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_uninstall_case_does_what_the_typescript_did() {
    host_guard();
    let (cases, manifest) = load_family("uninstall").expect("golden/uninstall loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "uninstall");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("uninstall", compared, manifest.floor);
}

#[test]
fn every_refusal_keeps_the_install_and_removes_nothing() {
    host_guard();
    let (cases, _) = load_family("uninstall").expect("golden/uninstall loads");
    let mut refusals = 0;
    for case in &cases {
        for step in case.steps() {
            if step.result()["result"]["refused"] != json!(true) {
                continue;
            }
            refusals += 1;
            assert!(
                step.files_removed().is_empty(),
                "{}: a refusal recorded a removal",
                case.id
            );
        }
    }
    assert!(refusals >= 14, "only {refusals} refusal steps");
}

/// 90.3-04 (todo 5): the completion tick that fails once after the files went is retried once after a
/// bounded wait through the sleeper; a retry that answers ok is a plain success, no notice. The case is
/// `observe-rejected-fails` with its second observe answered, the way `delete-ok` records it.
#[test]
fn an_observe_that_fails_once_then_succeeds_answers_ok_with_no_notice() {
    host_guard();
    let (cases, _) = load_family("uninstall").expect("golden/uninstall loads");
    let mut case = cases
        .iter()
        .find(|c| c.id == "uninstall--gamelib-observe-rejected-fails")
        .expect("the observe-rejected case is recorded")
        .clone();
    let step = &mut case.value["steps"][0];
    let rust = step["rust"].as_array_mut().expect("rust calls");
    let observes: Vec<usize> = rust
        .iter()
        .enumerate()
        .filter(|(_, c)| c["channel"] == json!("steamlib_uninstall_observe"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(observes.len(), 2, "the recording rejects the tick twice");
    rust[observes[1]]
        .as_object_mut()
        .expect("call")
        .remove("reject");
    rust[observes[1]]["reply"] = json!({
        "rev": 2002,
        "entry": { "app_name": "730", "is_installed": false, "runner": "steam" }
    });
    rust.retain(|c| c["channel"] != json!("steampoll_next_notice_seq"));
    step["emits"]
        .as_array_mut()
        .expect("emits")
        .retain(|e| e["channel"] != json!("steamRequestNotice"));
    step["result"]["result"] = json!({ "stdout": "", "stderr": "" });

    let (problems, sleeps) = replay_with_sleeps(&case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        sleeps,
        vec![Duration::from_millis(250)],
        "one bounded wait before the one retry"
    );
}
