//! The Rust replay of `golden/library` for the library reads (92-09 recorded it from the real `GOGLibraryManager` and `GOGGame`,
//! D-13, D-18): install info, builds and branches, the private branch password, update checks, the pinned flag, the offline
//! installer check, and the small game-info reads (92-19), through `gamelib_gog::library`, over the rig in
//! `library_golden/mod.rs`. 92-18 replays the refresh, overlay and mac-arch cases; 92-20 the boot `init--` ones.
//!
//! **Partition.** A case belongs to this binary when `library_golden::owner_of` says `P92_19` (its prefix is in
//! [`PREFIXES_92_19`](library_golden::PREFIXES_92_19)): 47 cases.
//!
//! **Tracer (D-20).** `install-info--darwin--real-osx` goes through `dispatch("gog_install_info")` over the real recorded
//! `gogdl info` transcript: one run, one library write, one cache key, the answer; asked again on the same context it runs
//! nothing (`tracer install-info miss runs=1 hit runs=0`).
//!
//! **Deltas.** `golden/library/deltas.json` names every deliberate difference. A difference whose delta has not been written yet
//! is held in [`PENDING_DELTAS`] (the case and the facet it skips) and printed as `pending delta: <case>`.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

mod library_golden;

use gamelib_gog::dispatch;
use gamelib_gog::library::branches::get_builds;
use gamelib_gog::library::install_info::{install_info_for, InstallOptions};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::library::reads::product_api;
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use gamelib_store::json::Json;
use library_golden::{
    owner_of, replay_case, BoxFut, CaseHooks, Driven, Expect, Owner, Rig, PREFIXES_92_19,
};
use serde_json::{json, Map, Value};

/// How many cases 92-19 replays: the 15 install-info, 1 branches, 2 builds, 1 branch-password, 6 offline-installer, 1
/// pinned-status, 9 updates, 3 is-native, 1 launch-options, 2 executable, 1 product-api, 1 linux-installer-languages and 4
/// extra-info cases (`PREFIXES_92_19`, measured).
const LIBRARY_READS_FLOOR: usize = 47;

/// A difference held out of the replay until its delta is written: the case and the facet it skips. Empty when the plan is
/// done.
const PENDING_DELTAS: &[(&str, &str)] = &[];

/// The deltas `golden/library/deltas.json` names; the file holds exactly these (92-18's four, 92-19's, and the two 92-20 adds in
/// `golden_library_init.rs`, which this pin of the whole set must list).
const DELTAS: &[&str] = &[
    "gog-gamesdb-404-keeps-cached-entry",
    "gog-install-and-game-info-reads-a-copy",
    "gog-install-info-has-its-own-abort-id",
    "gog-install-info-key-omits-branch-password",
    "gog-install-info-parse-failure-logs-length-only",
    "gog-library-log-no-response-body",
    "gog-library-reconciles-install-state-and-marks-missing-folder",
    "gog-linux-update-unknown-is-not-an-update",
    "gog-manifest-restore-parse-failure-logs-length-only",
    "gog-redist-check-parse-failure-logs-length-only",
    "gog-update-cdn-failure-logs-the-axios-category",
    "gog-update-list-names-the-version-on-offer",
];

/// Delta `gog-update-cdn-failure-logs-the-axios-category`: the cases whose recorded Debug line quotes the Node socket error of a
/// manifest request that got no response. The TS wrote `ignoring ${e}` and the error's message there is
/// `connect ECONNREFUSED <host>:<port>`, which names the CDN's host and port; Rust writes axios's category text, `Network Error`.
const CDN_FAILURE_CASES: &[&str] = &["updates--darwin--cdn-error-is-304"];

/// The start of the Debug line both write for a manifest URL that failed.
const CDN_FAILURE_LINE: &str = "Failed to obtain manifest from CDN for ";

/// The `AxiosError: ` that precedes the message in that line.
const AXIOS_ERROR: &str = "ignoring AxiosError: ";

/// Delta `gog-install-info-parse-failure-logs-length-only`: the cases whose recorded log holds the JS parse error of gogdl's
/// stdout. The TS wrote `Error when parsing JSON file on getInstallInfo <error>` and V8's `SyntaxError` quotes the start of the
/// text it could not parse (`<JSON_PARSE_ERROR excerpt=yes>` in the recording); Rust writes `stdoutLength: <N>`, the UTF-16
/// length of the stdout it parsed, as 92-15 does for `gogdl auth`.
const PARSE_FAILURE_CASES: &[&str] = &["install-info--darwin--unparseable-stdout"];

/// The start of the line both write for an unparseable `gogdl info` stdout.
const PARSE_FAILURE_LINE: &str = "Error when parsing JSON file on getInstallInfo ";

/// Delta `gog-linux-update-unknown-is-not-an-update` (quirk (e) of 92-09): the cases where the recording lists a Linux install as
/// updateable because GOG's product answer failed or listed no Linux installer.
const LINUX_UNKNOWN_CASES: &[&str] = &["updates--darwin--linux-no-product-api"];

/// Delta `gog-install-info-key-omits-branch-password` (quirk (d) of 92-09): the cases whose recorded install-info key ends with
/// the branch password. The TS key was `${app}_${platform}_${branch}_${build}_${password}`; Rust's ends where an empty password
/// would, so the recorded key is expected without its `<TOKEN>`.
const KEY_CASES: &[&str] = &["install-info--darwin--private-branch-password"];

/// The recorded store-write event of an install-info key.
const INSTALL_INFO_SET: &str = "store.installInfoStore.set ";

/// The password the recording shows as a placeholder.
const PASSWORD_SHOWN: &str = "<TOKEN>";

/// Delta `gog-library-reconciles-install-state-and-marks-missing-folder` (D-09): the 92-19 cases that seed an installed record
/// whose install folder the case does not create. Each logs the one Warning when the overlay loads and the game becomes
/// missing, which the recording (made before the mark) does not hold. `offline-installer--darwin--missing-folder-skipped` is
/// the third `premise: D-09` case (92-18's delta text names it for this plan); the nine `updates--` cases and the other
/// offline-installer ones were recorded with an installed game that has no folder at all, and `pinned-status--darwin`'s
/// installed game has none either.
const D09_CASES: &[&str] = &[
    "offline-installer--darwin--missing-folder-skipped",
    "pinned-status--darwin",
    "updates--darwin--cdn-error-is-304",
    "updates--darwin--etag-200-new",
    "updates--darwin--etag-304",
    "updates--darwin--linux-installer-current",
    "updates--darwin--linux-installer-new",
    "updates--darwin--linux-no-product-api",
    "updates--darwin--meta-url-fallback",
    "updates--darwin--offline",
    "updates--darwin--pinned-skipped",
];

/// The Warning the overlay writes when an installed game becomes missing, up to the app name.
const MISSING_FOLDER_LINE: &str = "gog library: install folder missing for ";

/// The runner host argument the CLI appends to a host op.
fn host_arg() -> Value {
    json!({ "env": {}, "path": "" })
}

/// The first game id the recorded steps use.
const GAME_A: &str = "1000000001";

// ---------------------------------------------------------------------------------------------------------
// The entries
// ---------------------------------------------------------------------------------------------------------

/// A case that seeds a library entry saying it is installed, with no installed record behind it (the recorded state of a
/// `Map` the test filled by hand), is read as not installed by Rust (D-09). The case replays with the record the entry's own
/// `install` holds put in the installed map first, which is also what the recording's `memory.installedGames` shows empty
/// where Rust's holds it: [`expect`] expects it.
fn claimed_records(case: &Value) -> Vec<(String, Value)> {
    case["input"]["seed"]["memoryLibrary"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| {
            entry["is_installed"] == true && case["input"]["seed"]["installed"].is_null()
        })
        .filter_map(|entry| {
            Some((
                entry["app_name"].as_str()?.to_string(),
                entry["install"].clone(),
            ))
        })
        .collect()
}

fn put_claimed_records(rig: &Rig, case: &Value) {
    let mut state = rig.ctx.library().lock();
    for (app, install) in claimed_records(case) {
        state
            .installed_games
            .insert(app, Json::from(rig.roots.expand_value(&install)));
    }
}

/// `installedGames` entries of `case`'s expected memory with the claimed records added, in app-name order.
fn with_claimed_records(case: &Value, expected: &mut Expect) {
    let claimed = claimed_records(case);
    if claimed.is_empty() {
        return;
    }
    let mut installed: Vec<Value> = expected.memory["installedGames"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    installed.extend(claimed.into_iter().map(|(_, install)| install));
    installed.sort_by(|a, b| {
        a["appName"]
            .as_str()
            .unwrap_or("")
            .cmp(b["appName"].as_str().unwrap_or(""))
    });
    expected.memory["installedGames"] = Value::Array(installed);
}

async fn drive_install_info(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let args = &case["input"]["args"];
    let app = args["appName"].as_str().ok_or("appName")?;
    let platform = args.get("platform").cloned().unwrap_or(Value::Null);
    let options = args.get("options").cloned().unwrap_or(Value::Null);
    let answer = match case["input"]["seed"]["languages"].as_array() {
        // The recorded UI language: the catalog the rig builds is the default one, so the languages are handed over.
        Some(languages) => {
            let wanted: Vec<String> = languages
                .iter()
                .filter_map(|l| l.as_str().map(str::to_string))
                .collect();
            let options: Option<InstallOptions> = if options.is_null() {
                None
            } else {
                Some(serde_json::from_value(options).map_err(|e| e.to_string())?)
            };
            install_info_for(
                &rig.ctx,
                &rig.host(),
                app,
                platform.as_str(),
                options.as_ref(),
                &wanted,
            )
            .await
            .map_or(Value::Null, |info| info.to_value())
        }
        None => dispatch(
            "gog_install_info",
            &[json!(app), platform, options, host_arg()],
            &rig.ctx,
        )
        .await
        .map_err(|e| format!("{name}: {e}"))?,
    };
    let result = if name.starts_with("branches--") {
        json!({
            "branches": answer["game"]["branches"].clone(),
            "builds": answer["manifest"]["builds"].clone(),
        })
    } else {
        answer
    };
    Ok(driven(result))
}

fn driven(result: Value) -> Driven {
    Driven {
        result,
        extra: Map::new(),
        rust_calls: 0,
    }
}

async fn drive_builds(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let args = &case["input"]["args"];
    let app = args["appName"].as_str().ok_or("appName")?;
    let platform = args["platform"].as_str().ok_or("platform")?;
    let token = args["accessToken"]
        .as_str()
        .map(gamelib_gog::command::Secret::new);
    let data = get_builds(&rig.ctx, app, platform, token.as_ref())
        .await
        .map_err(|e| format!("{name}: http: {e}"))?;
    Ok(driven(data.to_value()))
}

async fn drive_branch_password(rig: &Rig, case: &Value) -> Result<Driven, String> {
    let mut out = Vec::new();
    for step in case["input"]["args"]["steps"].as_array().ok_or("steps")? {
        match step["call"].as_str().ok_or("call")? {
            "getBranchPassword" => {
                rig.trace.note("call getBranchPassword");
                out.push(
                    dispatch("gog_branch_password_get", &[json!(GAME_A)], &rig.ctx)
                        .await
                        .map_err(|e| e.to_string())?,
                );
            }
            _ => {
                let password = step["password"].as_str().ok_or("password")?;
                let shown = if password.is_empty() {
                    "(empty)"
                } else {
                    "<TOKEN>"
                };
                rig.trace.note(format!("call setBranchPassword {shown}"));
                dispatch(
                    "gog_branch_password_set",
                    &[json!(GAME_A), json!(password)],
                    &rig.ctx,
                )
                .await
                .map_err(|e| e.to_string())?;
                out.push(Value::Null);
            }
        }
    }
    Ok(driven(Value::Array(out)))
}

/// The recorded `pinnedProbe`: the pinned flag of the first game in the library as a read shows it, in the installed map, and how
/// many pushes the renderer has had. An absent flag is an absent key.
fn pinned_probe(rig: &Rig) -> Value {
    let state = rig.ctx.library().lock();
    let mut probe = Map::new();
    if let Some(flag) = state.game_overlaid(GAME_A).and_then(|game| {
        game.get("install")
            .and_then(|i| i.get("pinnedVersion"))
            .cloned()
    }) {
        probe.insert("library".to_string(), flag.to_value());
    }
    if let Some(flag) = state
        .installed_games
        .get(GAME_A)
        .and_then(|record| record.get("pinnedVersion"))
    {
        probe.insert("installed".to_string(), flag.to_value());
    }
    probe.insert(
        "pushed".to_string(),
        json!(rig.emitter.pushed.lock().unwrap().len()),
    );
    Value::Object(probe)
}

async fn drive_pinned(rig: &Rig, case: &Value) -> Result<Driven, String> {
    refresh_installed(&rig.ctx);
    let mut out = Vec::new();
    for step in case["input"]["args"]["steps"].as_array().ok_or("steps")? {
        let app = step["appName"].as_str().ok_or("appName")?;
        let status = step["status"].as_bool().ok_or("status")?;
        rig.trace
            .note(format!("call changeVersionPinnedStatus {app} {status}"));
        dispatch(
            "gog_change_pinned_status",
            &[json!(app), json!(status)],
            &rig.ctx,
        )
        .await
        .map_err(|e| e.to_string())?;
        out.push(json!({ "appName": app, "status": status, "after": pinned_probe(rig) }));
    }
    Ok(driven(Value::Array(out)))
}

async fn drive_offline_installer(rig: &Rig, case: &Value) -> Result<Driven, String> {
    let app = case["input"]["args"]["appName"].as_str().ok_or("appName")?;
    refresh_installed(&rig.ctx);
    dispatch(
        "gog_check_offline_installer",
        &[json!(app), host_arg()],
        &rig.ctx,
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(driven(Value::Null))
}

async fn drive_updates(rig: &Rig) -> Result<Driven, String> {
    refresh_installed(&rig.ctx);
    let answer = dispatch("gog_list_updateable", &[host_arg()], &rig.ctx).await?;
    Ok(driven(names_of(&answer)?))
}

/// Delta `gog-update-list-names-the-version-on-offer`: the names of the update list's entries, which is what the recording
/// holds. An entry whose keys are not exactly `appName` and `target` fails.
fn names_of(answer: &Value) -> Result<Value, String> {
    let entries = answer.as_array().ok_or("the update list is not a list")?;
    let names = entries
        .iter()
        .map(|entry| {
            let mut keys: Vec<&str> = entry
                .as_object()
                .map(|object| object.keys().map(String::as_str).collect())
                .unwrap_or_default();
            keys.sort_unstable();
            match keys == ["appName", "target"] {
                true => Ok(entry["appName"].clone()),
                false => Err(format!("not an update list entry: {entry}")),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(names))
}

/// The steps of a table case, each noted as `call <name>` first, as the recording's `callEach` did.
async fn drive_table(rig: &Rig, case: &Value, name: &str) -> Result<Driven, String> {
    let steps = case["input"]["args"]["steps"].as_array().ok_or("steps")?;
    let mut out = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let app = step["appName"].as_str().unwrap_or(GAME_A);
        let entry = match name.split("--").next().unwrap_or_default() {
            "is-native" => {
                rig.trace.note(format!("call isNative {app}"));
                let native = dispatch("gog_is_native", &[json!(app)], &rig.ctx).await?;
                json!({ "appName": app, "native": native })
            }
            "launch-options" => {
                let call = format!("getLaunchOptions {app}");
                rig.trace.note(format!("call {call}"));
                let options = dispatch("gog_launch_options", &[json!(app)], &rig.ctx).await?;
                json!({ "call": call, "result": options })
            }
            "executable" => {
                rig.trace.note(format!("call getExecutable {app}"));
                match dispatch("gog_executable", &[json!(app)], &rig.ctx).await {
                    // The recording turned every `\` into `/` (a Windows path is read on any host).
                    Ok(Value::String(path)) => {
                        json!({ "appName": app, "value": path.replace('\\', "/") })
                    }
                    Ok(other) => json!({ "appName": app, "value": other }),
                    Err(text) => json!({ "appName": app, "threw": format!("Error: {text}") }),
                }
            }
            "product-api" => {
                const CALLS: [&str; 4] = [
                    "getProductApi",
                    "getProductApi expand",
                    "getProductApi token",
                    "getProductApi error",
                ];
                let call = CALLS[index];
                rig.trace.note(format!("call {call}"));
                let expand: Vec<String> = step["expand"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.as_str().map(str::to_string))
                    .collect();
                let expand: Vec<&str> = expand.iter().map(String::as_str).collect();
                let token = step["accessToken"]
                    .as_str()
                    .map(gamelib_gog::command::Secret::new);
                let result = product_api(&rig.ctx, GAME_A, &expand, token.as_ref())
                    .await
                    .map_or(Value::Null, |response| response.to_json().to_value());
                json!({ "call": call, "result": result })
            }
            "linux-installer-languages" => {
                dispatch("gog_linux_installer_languages", &[json!(GAME_A)], &rig.ctx).await?
            }
            other => {
                return Err(format!(
                    "{name}: a table family this replay does not drive: {other}"
                ))
            }
        };
        out.push(entry);
    }
    Ok(driven(Value::Array(out)))
}

async fn drive(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    put_claimed_records(rig, case);
    let family = name.split("--").next().unwrap_or_default();
    match family {
        "install-info" | "branches" => drive_install_info(rig, name, case).await,
        "builds" => drive_builds(rig, name, case).await,
        "branch-password" => drive_branch_password(rig, case).await,
        "pinned-status" => drive_pinned(rig, case).await,
        "offline-installer" => drive_offline_installer(rig, case).await,
        "updates" => drive_updates(rig).await,
        "extra-info" => {
            let app = case["input"]["args"]["appName"].as_str().ok_or("appName")?;
            let answer = dispatch("gog_extra_info", &[json!(app)], &rig.ctx).await?;
            Ok(driven(answer))
        }
        "is-native"
        | "launch-options"
        | "executable"
        | "product-api"
        | "linux-installer-languages" => drive_table(rig, case, name).await,
        other => Err(format!("{name}: no entry of this replay drives {other}")),
    }
}

fn drive_boxed<'a>(
    rig: &'a Rig,
    name: &'a str,
    case: &'a Value,
) -> BoxFut<'a, Result<Driven, String>> {
    Box::pin(drive(rig, name, case))
}

// ---------------------------------------------------------------------------------------------------------
// What a case is expected to show
// ---------------------------------------------------------------------------------------------------------

/// The installed records a case seeds whose folder the case does not create (`dirs`, or a file under it), by app name, once each.
fn seeded_missing_folders(case: &Value) -> Vec<String> {
    let seed = &case["input"]["seed"];
    let dirs: Vec<&str> = seed["dirs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let files: Vec<&str> = seed["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, _)| path.as_str())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    for record in seed["installed"].as_array().into_iter().flatten() {
        let Some(app) = record["appName"].as_str().filter(|a| !a.is_empty()) else {
            continue;
        };
        let Some(path) = record["install_path"].as_str().filter(|p| !p.is_empty()) else {
            continue;
        };
        let exists = dirs.contains(&path)
            || files
                .iter()
                .any(|file| file.starts_with(&format!("{path}/")));
        if !exists && !seen.iter().any(|s| s == app) {
            seen.push(app.to_string());
        }
    }
    seen
}

/// Delta `gog-library-reconciles-install-state-and-marks-missing-folder`: every installed record the case seeds whose folder the
/// case does not create is one Warning Rust writes (once, when it becomes missing) beyond the recording's lines. A case
/// that seeds one and is not named by the delta fails.
fn missing_folder_warnings(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    for app in seeded_missing_folders(case) {
        if !D09_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: an installed game with no folder that no delta names: {app}"
            ));
        }
        expected.extra_logs.push((
            "warning".to_string(),
            "Gog".to_string(),
            format!("{MISSING_FOLDER_LINE}{app}"),
        ));
    }
    Ok(())
}

/// Delta `gog-install-info-key-omits-branch-password`: a recorded install-info key that ends with the password is expected
/// without it, in the write event of the timeline and in the persisted cache (`store.after`). A key with a password in a case no
/// delta names fails.
fn key_omits_the_password(name: &str, expected: &mut Expect) -> Result<(), String> {
    let named = KEY_CASES.contains(&name);
    for event in &mut expected.timeline {
        let Some(key) = event.strip_prefix(INSTALL_INFO_SET) else {
            continue;
        };
        if let Some(without) = key.strip_suffix(PASSWORD_SHOWN) {
            if !named {
                return Err(format!(
                    "{name}: timeline: a key with a password that no delta names: {key}"
                ));
            }
            *event = format!("{INSTALL_INFO_SET}{without}");
        }
    }
    if let Some(entries) = expected.store_after["installInfo"].as_object_mut() {
        let renamed: Map<String, Value> = std::mem::take(entries)
            .into_iter()
            .map(|(key, value)| {
                let key = match key.strip_suffix(PASSWORD_SHOWN) {
                    Some(without) if named => without.to_string(),
                    _ => key,
                };
                (key, value)
            })
            .collect();
        *entries = renamed;
    }
    Ok(())
}

/// Delta `gog-linux-update-unknown-is-not-an-update`: the Linux install the recording lists as updateable on no answer is
/// expected not listed, and the count line says so.
fn unknown_is_not_an_update(name: &str, expected: &mut Expect) {
    if !LINUX_UNKNOWN_CASES.contains(&name) {
        return;
    }
    let listed = expected.result.as_array().map_or(0, Vec::len);
    expected.result = json!([]);
    let recorded = format!("Found {listed} game(s) to update");
    for line in &mut expected.logs {
        if line.text == recorded {
            line.text = "Found 0 game(s) to update".to_string();
        }
    }
}

/// The UTF-16 length of the trimmed stdout the case's `index`th scripted reply prints (what the runner hands the parser).
fn scripted_stdout_length(case: &Value, index: usize) -> Option<usize> {
    let chunks = case["reply"][index]["chunks"].as_array()?;
    let text: String = chunks
        .iter()
        .filter(|chunk| chunk["pipe"] == "stdout")
        .filter_map(|chunk| chunk["text"].as_str())
        .collect();
    Some(
        text.trim_matches(gamelib_log::format::is_js_space)
            .encode_utf16()
            .count(),
    )
}

/// Delta `gog-install-info-parse-failure-logs-length-only`: each recorded parse-error line is expected as the length of the
/// scripted stdout, read from the case's own reply, never from Rust's line. A parse-error line in a case no delta names fails.
fn parse_failure_logs_length_only(
    name: &str,
    case: &Value,
    expected: &mut Expect,
) -> Result<(), String> {
    for line in &mut expected.logs {
        if !line.text.starts_with(PARSE_FAILURE_LINE) || !line.text.contains("<JSON_PARSE_ERROR") {
            continue;
        }
        if !PARSE_FAILURE_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: a parse error line that no delta names: {}",
                line.text
            ));
        }
        let length = scripted_stdout_length(case, 0).ok_or_else(|| {
            format!("{name}: logs: a parse error line with no scripted stdout behind it")
        })?;
        line.text = format!("{PARSE_FAILURE_LINE}stdoutLength: {length}");
    }
    Ok(())
}

/// Delta `gog-update-cdn-failure-logs-the-axios-category`: a recorded line that quotes a Node socket error is expected as axios's
/// `Network Error`, for a request the recording shows got no response (status 0). A Node error text in a case no delta names, or
/// for a request that did get a response, fails.
fn cdn_failure_logs_the_category(
    name: &str,
    case: &Value,
    expected: &mut Expect,
) -> Result<(), String> {
    for line in &mut expected.logs {
        let Some(at) = line
            .text
            .find(AXIOS_ERROR)
            .filter(|_| line.text.starts_with(CDN_FAILURE_LINE))
        else {
            continue;
        };
        let message = &line.text[at + AXIOS_ERROR.len()..];
        if !message.starts_with("connect ") {
            continue;
        }
        if !CDN_FAILURE_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: a socket error line that no delta names: {}",
                line.text
            ));
        }
        let no_response = case["http"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|exchange| exchange["response"]["status"] == 0);
        if !no_response {
            return Err(format!(
                "{name}: logs: a socket error line with no failed request behind it"
            ));
        }
        line.text = format!("{}Network Error", &line.text[..at + AXIOS_ERROR.len()]);
    }
    Ok(())
}

/// What a case is expected to show, with the deltas applied.
fn expect(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    cdn_failure_logs_the_category(name, case, expected)?;
    parse_failure_logs_length_only(name, case, expected)?;
    unknown_is_not_an_update(name, expected);
    key_omits_the_password(name, expected)?;
    missing_folder_warnings(name, case, expected)?;
    with_claimed_records(case, expected);
    for (pending, facet) in PENDING_DELTAS {
        if *pending == name {
            expected.pending.push(facet);
        }
    }
    Ok(())
}

fn hooks() -> CaseHooks {
    CaseHooks {
        drive: drive_boxed,
        expect,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

fn read_cases() -> Vec<(String, Value)> {
    golden_cases("library")
        .into_iter()
        .filter(|(name, _)| owner_of(name) == Some(Owner::P92_19))
        .collect()
}

#[test]
fn the_prefixes_are_the_thirteen_the_plan_names() {
    assert_eq!(PREFIXES_92_19.len(), 13);
    assert_eq!(
        read_cases().len(),
        LIBRARY_READS_FLOOR,
        "92-19's cases, measured"
    );
}

/// Nothing is held out of the replay: every difference is a named delta with its reason.
#[test]
fn pending_deltas_is_empty() {
    assert!(PENDING_DELTAS.is_empty(), "{PENDING_DELTAS:?}");
}

#[test]
fn the_manifest_counts_the_cases_on_disk_and_its_floor_is_never_lowered() {
    let (count, floor) = manifest_of(&golden_dir("library"));
    assert_eq!(golden_cases("library").len(), count);
    assert_eq!(
        floor, 93,
        "the manifest floor is 92-09's and is never lowered"
    );
}

/// The tracer: one `gogdl info` run for a miss, the library entry learns its folder name, the answer is cached under one key,
/// and the same question again is answered from the cache with no run.
#[tokio::test(start_paused = true)]
async fn tracer_gog_install_info_runs_info_once_caches_it_and_answers_from_cache() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "install-info--darwin--real-osx")
        .expect("the tracer case");
    // Every field of the recording, through the rig.
    replay_case(&name, &case, &hooks())
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    // And the cache: the same context asked twice.
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let args = [json!("1769415595"), json!("osx"), Value::Null, host_arg()];
    let first = dispatch("gog_install_info", &args, &rig.ctx)
        .await
        .expect("the miss answers");
    let miss_runs = rig.runner.calls().len();
    let cached = cache(&rig.ctx, GogCache::InstallInfo)
        .unwrap()
        .entries()
        .len();
    let second = dispatch("gog_install_info", &args, &rig.ctx)
        .await
        .expect("the hit answers");
    let hit_runs = rig.runner.calls().len() - miss_runs;
    assert_eq!(first, second, "the cache answers what the run answered");
    assert_eq!((miss_runs, cached, hit_runs), (1, 1, 0));
    println!("tracer install-info miss runs={miss_runs} hit runs={hit_runs}");
}

/// One family count: every 92-19 case, at the floor.
#[tokio::test(start_paused = true)]
async fn golden_library_replays_every_92_19_case_at_the_floor() {
    let cases = read_cases();
    let mut compared = 0;
    for (name, case) in &cases {
        replay_case(name, case, &hooks())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        compared += 1;
    }
    assert_eq!(compared, cases.len());
    assert_floor("library reads", compared, LIBRARY_READS_FLOOR);
}

/// The D-09 cases this file names are exactly the 92-19 ones that seed an installed record with no folder behind it.
#[test]
fn the_d09_list_names_the_cases_that_seed_an_installed_game_with_no_folder() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(_, case)| !seeded_missing_folders(case).is_empty())
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, D09_CASES);
}

#[test]
fn deltas_json_names_exactly_the_deltas_this_file_names() {
    let bytes = std::fs::read(golden_dir("library").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = DELTAS.to_vec();
    want.sort_unstable();
    assert_eq!(
        keys, want,
        "deltas.json and the replays name the same deltas"
    );
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

/// A case with one field edited fails naming the case and the field, for each facet the replay compares (82 D-05).
#[tokio::test(start_paused = true)]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("library");
    let find = |wanted: &str| {
        cases
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("{wanted}"))
    };
    type Edit = fn(&mut Value);
    let edits: [(&str, &str, Edit); 12] = [
        ("install-info--darwin--real-osx", "result", |c| {
            c["result"]["game"]["title"] = json!("Other");
        }),
        ("install-info--darwin--real-osx", "runnerCalls", |c| {
            c["runnerCalls"][0]["commandParts"][2] = json!("other");
        }),
        ("install-info--darwin--real-osx", "timeline", |c| {
            c["timeline"][2] = json!("store.installInfoStore.set other");
        }),
        ("install-info--darwin--cache-hit", "logs", |c| {
            c["logs"][0]["text"] = json!("Got it from cache");
        }),
        ("builds--darwin--token", "http", |c| {
            c["http"][0]["request"]["url"] = json!(
                "https://content-system.gog.com/products/1/os/windows/builds?generation=2&_version=2"
            );
        }),
        ("install-info--darwin--real-osx", "store.after", |c| {
            c["store"]["after"]["installInfo"] = json!({});
        }),
        ("install-info--darwin--real-osx", "store.before", |c| {
            c["store"]["before"]["games"] = json!([]);
        }),
        (
            "offline-installer--darwin--dlc-changed-manifest-rewritten",
            "memory",
            |c| {
                c["memory"]["installedGames"][0]["installedDLCs"] = json!([]);
            },
        ),
        (
            "offline-installer--darwin--dlc-changed-manifest-rewritten",
            "disk",
            |c| {
                c["disk"][2]["text"] = json!("{}");
            },
        ),
        ("pinned-status--darwin", "emits", |c| {
            c["emits"][0]["payload"]["title"] = json!("Other");
        }),
        ("updates--darwin--etag-200-new", "result", |c| {
            c["result"] = json!([]);
        }),
        ("updates--darwin--etag-200-new", "sleeps", |c| {
            c["sleeps"] = json!([2000]);
        }),
    ];
    for (name, field, edit) in edits {
        let original = find(name);
        // The unedited copy replays.
        replay_case(name, &original, &hooks())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let mut copy = original;
        edit(&mut copy);
        let err = replay_case(name, &copy, &hooks()).await.expect_err(field);
        assert!(err.contains(name) && err.contains(field), "{field}: {err}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// The branch password (T-92-97, D-21)
// ---------------------------------------------------------------------------------------------------------

/// A password no recording holds, so a leak is a string that can be found.
const PLANTED: &str = "pw-PLANTED-19";

/// Every text the crate wrote or sent anywhere a person could read it: the general log, the gog runner log, the timeline, what
/// the renderer was pushed and what the UI was sent.
fn everything_written(rig: &Rig) -> String {
    let mut text = String::new();
    for line in rig.recorder.lines.lock().unwrap().iter() {
        text.push_str(&line.text);
        text.push('\n');
    }
    for line in rig.recorder.runner_log.lock().unwrap().iter() {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(&rig.trace.all().join("\n"));
    text.push_str(&format!("{:?}", rig.emitter.pushed.lock().unwrap()));
    text.push_str(&format!("{:?}", rig.ui.frames.lock().unwrap()));
    text
}

fn planted_rig(name: &str) -> (Rig, Value) {
    let (_, mut case) = golden_cases("library")
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the case");
    case["input"]["seed"]["privateBranches"] = json!({ GAME_A: PLANTED });
    (
        library_golden::build_rig(name, &case).expect("the rig"),
        case,
    )
}

/// The planted password reaches `gogdl` after `--password` and is in no log, no answer, no error and no cache key (T-92-97).
#[tokio::test(start_paused = true)]
async fn a_planted_branch_password_is_only_in_the_argv_and_the_password_answer() {
    // A successful info run, an unparseable one and a failed one: the three ways the TS logged around the run.
    for name in [
        "install-info--darwin--private-branch-password",
        "install-info--darwin--unparseable-stdout",
        "install-info--darwin--unknown-app",
    ] {
        let (rig, case) = planted_rig(name);
        let app = case["input"]["args"]["appName"]
            .as_str()
            .unwrap()
            .to_string();
        // The password is stored for the first game; the unknown-app case runs another one, so store it under that name too.
        store(&rig.ctx, GogStore::PrivateBranches)
            .unwrap()
            .set(&app, Json::Str(PLANTED.to_string()))
            .unwrap();
        let answer = dispatch(
            "gog_install_info",
            &[json!(app), json!("windows"), Value::Null, host_arg()],
            &rig.ctx,
        )
        .await;
        let shown = format!("{answer:?}");
        assert!(!shown.contains(PLANTED), "{name}: the answer: {shown}");
        let written = everything_written(&rig);
        assert!(!written.contains(PLANTED), "{name}: written: {written}");
        // Nor is it in the cache key or the install info cached under it.
        let cached = format!(
            "{:?}",
            cache(&rig.ctx, GogCache::InstallInfo).unwrap().entries()
        );
        assert!(!cached.contains(PLANTED), "{name}: cached: {cached}");
        // The runner was handed it, once, after `--password`.
        let calls = rig.runner.calls();
        let argv = &calls[0].command_parts;
        let at = argv
            .iter()
            .position(|w| w == "--password")
            .expect("--password");
        assert_eq!(argv[at + 1], PLANTED, "{name}");
        assert_eq!(
            argv.iter().filter(|w| w.contains(PLANTED)).count(),
            1,
            "{name}"
        );
    }
}

/// The planted password is in the builds query and nowhere an error or a log can carry it; a failed request names a category.
#[tokio::test(start_paused = true)]
async fn the_builds_request_error_names_no_password() {
    let quick = library_golden::quick(None);
    dispatch(
        "gog_branch_password_set",
        &[json!(GAME_A), json!(PLANTED)],
        &quick.ctx,
    )
    .await
    .expect("stored");
    let error = get_builds(&quick.ctx, GAME_A, "windows", None)
        .await
        .expect_err("no network");
    for shown in [
        format!("{error}"),
        format!("{error:?}"),
        error.axios_message(),
    ] {
        assert!(!shown.contains(PLANTED), "{shown}");
    }
    assert_eq!(error.axios_message(), "Network Error");
    // The password is answered by one op and no other.
    let answer = dispatch("gog_branch_password_get", &[json!(GAME_A)], &quick.ctx)
        .await
        .expect("answers");
    assert_eq!(answer, json!(PLANTED));
    assert!(!everything_written_quick(&quick).contains(PLANTED));
    // And a `Secret` prints as nothing.
    let secret = gamelib_gog::command::Secret::new(PLANTED);
    assert!(!format!("{secret:?}").contains(PLANTED));
}

fn everything_written_quick(quick: &library_golden::Quick) -> String {
    let mut text = String::new();
    for line in quick.recorder.lines.lock().unwrap().iter() {
        text.push_str(&line.text);
    }
    text.push_str(&quick.trace.all().join("\n"));
    text
}

/// `gog_branch_password_set`: an empty app, a password past 1024 UTF-16 units or a wrong argument is the fixed `bad-args`, and
/// nothing is stored.
#[tokio::test(start_paused = true)]
async fn a_branch_password_set_with_bad_arguments_stores_nothing() {
    let quick = library_golden::quick(None);
    let op = "gog_branch_password_set";
    let too_long = "x".repeat(1025);
    // 513 characters, each two UTF-16 units: 1026 units.
    let astral = "\u{1F600}".repeat(513);
    let cases: [Vec<Value>; 7] = [
        vec![json!(""), json!("pw")],
        vec![json!(GAME_A), json!(too_long)],
        vec![json!(GAME_A), json!(astral)],
        vec![json!(GAME_A)],
        vec![json!(GAME_A), json!(7)],
        vec![json!(GAME_A), json!("pw"), json!("extra")],
        vec![json!("x".repeat(4097)), json!("pw")],
    ];
    for args in cases {
        let error = dispatch(op, &args, &quick.ctx).await.expect_err("bad args");
        assert_eq!(error, "gog_branch_password_set:bad-args");
    }
    let stored = store(&quick.ctx, GogStore::PrivateBranches)
        .unwrap()
        .snapshot();
    assert!(stored.is_empty(), "{stored:?}");
    // The limit itself is fine: 1024 units, and an empty password (which clears it).
    for password in ["x".repeat(1024), String::new()] {
        dispatch(op, &[json!(GAME_A), json!(password)], &quick.ctx)
            .await
            .expect("stored");
    }
    let empty = dispatch("gog_branch_password_get", &[json!(GAME_A)], &quick.ctx)
        .await
        .unwrap();
    assert_eq!(empty, json!(""));
    // The getter takes one non-empty name.
    for args in [vec![], vec![json!("")], vec![json!(GAME_A), json!(1)]] {
        assert_eq!(
            dispatch("gog_branch_password_get", &args, &quick.ctx).await,
            Err("gog_branch_password_get:bad-args".to_string())
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// The op arguments
// ---------------------------------------------------------------------------------------------------------

/// Every op of this plan decodes strictly: no arguments, an extra one, a mistyped one and an app name that is not a plain name
/// are the fixed `<op>:bad-args`, and what was sent is never echoed.
#[tokio::test(start_paused = true)]
async fn every_read_op_refuses_bad_arguments_with_the_fixed_text() {
    let quick = library_golden::quick(None);
    let hostile = "../../etc/passwd?x=1";
    let host = host_arg();
    let name_ops = [
        "gog_is_native",
        "gog_launch_options",
        "gog_executable",
        "gog_linux_installer_languages",
        "gog_extra_info",
    ];
    for op in name_ops {
        for args in [
            vec![],
            vec![json!(hostile)],
            vec![json!(GAME_A), json!(1)],
            vec![json!(7)],
        ] {
            let error = dispatch(op, &args, &quick.ctx).await.expect_err(op);
            assert_eq!(error, format!("{op}:bad-args"));
            assert!(!error.contains("passwd"));
        }
    }
    let table: [(&str, Vec<Vec<Value>>); 5] = [
        (
            "gog_product_api",
            vec![
                vec![],
                vec![json!(hostile), json!([])],
                vec![json!(GAME_A)],
                vec![json!(GAME_A), json!("downloads")],
            ],
        ),
        (
            "gog_change_pinned_status",
            vec![
                vec![],
                vec![json!(hostile), json!(true)],
                vec![json!(GAME_A), json!("yes")],
            ],
        ),
        (
            "gog_check_offline_installer",
            vec![
                vec![],
                vec![json!(hostile), host.clone()],
                vec![json!(GAME_A)],
            ],
        ),
        (
            "gog_list_updateable",
            vec![
                vec![],
                vec![json!(GAME_A)],
                vec![host.clone(), host.clone()],
            ],
        ),
        (
            "gog_install_info",
            vec![
                vec![],
                vec![host.clone()],
                vec![json!(hostile), host.clone()],
                vec![json!(GAME_A), json!(3), Value::Null, host.clone()],
                vec![
                    json!(GAME_A),
                    json!("windows"),
                    json!({ "branch": 1 }),
                    host.clone(),
                ],
                vec![
                    json!(GAME_A),
                    json!("windows"),
                    json!({ "nope": 1 }),
                    host.clone(),
                ],
                vec![
                    json!(GAME_A),
                    json!("windows"),
                    Value::Null,
                    host.clone(),
                    host.clone(),
                ],
            ],
        ),
    ];
    for (op, argument_lists) in table {
        for args in argument_lists {
            let error = dispatch(op, &args, &quick.ctx).await.expect_err(op);
            assert_eq!(error, format!("{op}:bad-args"), "{args:?}");
        }
    }
    // The optional middle arguments of install info may be left out (the host is always last).
    for args in [
        vec![json!(GAME_A), host.clone()],
        vec![json!(GAME_A), json!("windows"), host.clone()],
        vec![
            json!(GAME_A),
            json!("windows"),
            json!({ "branch": "beta" }),
            host.clone(),
        ],
    ] {
        let answer = dispatch("gog_install_info", &args, &quick.ctx).await;
        // Signed out, so nothing is run: the answer is null, not an argument error.
        assert_eq!(answer, Ok(Value::Null), "{args:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// The gogdl manifest restore (T-92-99, T-92-100)
// ---------------------------------------------------------------------------------------------------------

fn init_case(name: &str) -> Value {
    golden_cases("library")
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, case)| case)
        .unwrap_or_else(|| panic!("{name}"))
}

/// The two restore cases 92-20 replays at boot, run here through `create_missing_gogdl_manifest` itself: the credentials run,
/// then the import, the builds, the manifest, and the file the recording left on disk.
#[tokio::test(start_paused = true)]
async fn the_manifest_restore_leaves_the_file_the_recorded_boot_cases_left() {
    for name in [
        "init--darwin--manifest-restore-gen1",
        "init--darwin--manifest-restore-gen2",
    ] {
        let case = init_case(name);
        let rig = library_golden::build_rig(name, &case).expect("the rig");
        std::fs::create_dir_all(&rig.ctx.paths.manifests_dir).unwrap();
        refresh_installed(&rig.ctx);
        let host = rig.host();
        let credentials = gamelib_gog::auth::credentials::get(&rig.ctx, &host)
            .await
            .expect("credentials");
        let token = credentials
            .access_token()
            .map(gamelib_gog::command::Secret::new);
        gamelib_gog::library::manifest::create_missing_gogdl_manifest(
            &rig.ctx,
            &host,
            "1769415595",
            token.as_ref(),
        )
        .await;
        library_golden::same(
            name,
            "disk",
            library_golden::snapshot_disk(&rig),
            case["disk"].clone(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(rig.runner.calls().len(), 2, "{name}: auth then import");
        rig.replay
            .finish()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let logs: Vec<String> = rig
            .recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .map(|l| l.text.clone())
            .filter(|t| t.starts_with("Unable to get"))
            .collect();
        assert!(logs.is_empty(), "{name}: {logs:?}");
    }
}

/// A gen-2 body that inflates past the cap writes nothing and is one fixed line (the cap lowered so a small body overruns).
#[tokio::test(start_paused = true)]
async fn a_manifest_that_inflates_past_the_cap_writes_nothing() {
    let name = "init--darwin--manifest-restore-gen2";
    let case = init_case(name);
    let rig = library_golden::build_rig(name, &case).expect("the rig");
    std::fs::create_dir_all(&rig.ctx.paths.manifests_dir).unwrap();
    refresh_installed(&rig.ctx);
    let host = rig.host();
    let credentials = gamelib_gog::auth::credentials::get(&rig.ctx, &host)
        .await
        .unwrap();
    let token = credentials
        .access_token()
        .map(gamelib_gog::command::Secret::new);
    gamelib_gog::library::manifest::restore(&rig.ctx, &host, "1769415595", token.as_ref(), 8).await;
    let files: Vec<String> = std::fs::read_dir(&rig.ctx.paths.manifests_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(files.is_empty(), "nothing is written: {files:?}");
    let lines: Vec<String> = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|l| l.text.clone())
        .collect();
    assert!(
        lines.contains(
            &"Unable to get data of 1769415595: the manifest is larger than allowed".to_string()
        ),
        "{lines:?}"
    );
}

/// An app name with a separator or `..` writes no manifest and makes no run.
#[tokio::test(start_paused = true)]
async fn an_app_name_that_is_not_a_plain_segment_writes_no_manifest() {
    let quick = library_golden::quick(None);
    std::fs::create_dir_all(&quick.ctx.paths.manifests_dir).unwrap();
    let host = gamelib_launch::runner::call_runner::RunnerHost::default();
    for name in ["../escape", "a/b", "a\\b", "..", "x..y", ""] {
        {
            let mut state = quick.ctx.library().lock();
            state.installed_games.insert(
                name.to_string(),
                Json::from(
                    json!({ "appName": name, "install_path": "/nowhere", "platform": "osx" }),
                ),
            );
        }
        gamelib_gog::library::manifest::create_missing_gogdl_manifest(
            &quick.ctx, &host, name, None,
        )
        .await;
    }
    let root = quick.root.path();
    let mut found = Vec::new();
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "escape" || name == "b" {
                found.push(path.display().to_string());
            }
            if path.is_dir() {
                walk(&path, found);
            }
        }
    }
    walk(root, &mut found);
    assert!(found.is_empty(), "{found:?}");
    let lines = quick.recorder.lines.lock().unwrap();
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.text == "Unable to get data of a game: its app name is not a plain name")
            .count(),
        6
    );
    assert!(lines.iter().all(|l| !l.text.contains("escape")));
}

// ---------------------------------------------------------------------------------------------------------
// Delta `gog-install-info-key-omits-branch-password`
// ---------------------------------------------------------------------------------------------------------

/// The delta names exactly the cases whose recorded key ends with the password.
#[test]
fn the_key_delta_names_the_cases_whose_recorded_key_holds_a_password() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(_, case)| {
            case["timeline"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|event| event.starts_with(INSTALL_INFO_SET) && event.ends_with(PASSWORD_SHOWN))
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, KEY_CASES);
}

/// The written key holds no password and no `<TOKEN>` (the builds query and the `info` argv keep it: gogdl and GOG need it), and
/// is the key a read without a password has always had.
#[tokio::test(start_paused = true)]
async fn install_info_key_holds_no_password() {
    use gamelib_gog::library::install_info::install_info_key;
    assert_eq!(
        install_info_key(GAME_A, "windows", "null", None),
        "1000000001_windows_null_undefined_"
    );
    assert_eq!(
        install_info_key(GAME_A, "osx", "beta", Some("4242")),
        "1000000001_osx_beta_4242_"
    );
    // Through a run: the key written under a planted password is the key of no password.
    let (rig, _) = planted_rig("install-info--darwin--private-branch-password");
    dispatch(
        "gog_install_info",
        &[json!(GAME_A), json!("windows"), Value::Null, host_arg()],
        &rig.ctx,
    )
    .await
    .expect("answers");
    let keys: Vec<String> = cache(&rig.ctx, GogCache::InstallInfo)
        .unwrap()
        .entries()
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    assert_eq!(keys, ["1000000001_windows_null_undefined_"]);
    let argv = &rig.runner.calls()[0].command_parts;
    assert!(
        argv.iter().any(|w| w == PLANTED),
        "gogdl is still given the password"
    );
}

/// A set password drops the app's cached install info and no other app's, so the next read runs `info` again.
#[tokio::test(start_paused = true)]
async fn a_set_password_drops_the_apps_cached_install_info_so_the_next_read_runs_info() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "install-info--darwin--cache-hit")
        .expect("the cache-hit case");
    let mut case = case;
    // Two apps' keys: one of the case's app, one of another whose name starts with the same digits.
    let cached = case["input"]["seed"]["installInfo"]["1000000001_windows_null_undefined_"].clone();
    case["input"]["seed"]["installInfo"]["10000000011_windows_null_undefined_"] = cached.clone();
    case["input"]["seed"]["installInfo"]["1000000002_windows_null_undefined_"] = cached;
    let rig = library_golden::build_rig(&name, &case).expect("the rig");
    let keys = |rig: &Rig| -> Vec<String> {
        cache(&rig.ctx, GogCache::InstallInfo)
            .unwrap()
            .entries()
            .into_iter()
            .map(|(key, _)| key)
            .collect()
    };
    assert_eq!(keys(&rig).len(), 3);
    // A hit: nothing runs.
    let args = [json!(GAME_A), json!("windows"), Value::Null, host_arg()];
    dispatch("gog_install_info", &args, &rig.ctx)
        .await
        .expect("hit");
    assert!(rig.runner.calls().is_empty());
    dispatch(
        "gog_branch_password_set",
        &[json!(GAME_A), json!("another-password")],
        &rig.ctx,
    )
    .await
    .expect("stored");
    assert_eq!(
        keys(&rig),
        [
            "10000000011_windows_null_undefined_",
            "1000000002_windows_null_undefined_"
        ]
    );
    // The next read is a miss: it runs `gogdl info` (the case scripts no reply, so the run ends with nothing printed).
    let answer = dispatch("gog_install_info", &args, &rig.ctx)
        .await
        .expect("miss");
    assert_eq!(answer, Value::Null);
    assert_eq!(rig.runner.calls().len(), 1, "the miss ran gogdl info once");
}

// ---------------------------------------------------------------------------------------------------------
// Delta `gog-linux-update-unknown-is-not-an-update`
// ---------------------------------------------------------------------------------------------------------

/// The delta names the cases whose recorded result lists a Linux install whose product answer did not say it differs: the
/// installed platform is `linux` and the product request did not answer 200 with a Linux installer.
#[test]
fn the_linux_delta_names_the_cases_that_list_an_install_on_no_answer() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(name, _)| name.starts_with("updates--"))
        .filter(|(_, case)| {
            let linux = case["input"]["seed"]["installed"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|record| record["platform"] == "linux");
            let answered_with_a_linux_installer =
                case["http"].as_array().into_iter().flatten().any(|e| {
                    e["response"]["status"] == 200
                        && e["response"]["body"].as_str().is_some_and(|body| {
                            body.contains("\"os\":\"linux\"") || body.contains("\"os\": \"linux\"")
                        })
                });
            linux
                && !answered_with_a_linux_installer
                && case["result"].as_array().is_some_and(|r| !r.is_empty())
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, LINUX_UNKNOWN_CASES);
}

/// A Linux install is updateable only when GOG's Linux installer has another version: no answer and no Linux installer are not
/// updates, the same version is not, another version is.
#[tokio::test(start_paused = true)]
async fn a_linux_install_is_updateable_only_when_the_installer_version_differs() {
    let (name, case) = golden_cases("library")
        .into_iter()
        .find(|(name, _)| name == "updates--darwin--linux-installer-new")
        .expect("the case");
    let installers = |list: &str| json!(format!("{{\"downloads\":{{\"installers\":[{list}]}}}}"));
    let linux = |version: &str| {
        format!("{{\"os\":\"linux\",\"version\":\"{version}\",\"language\":\"en-US\"}}")
    };
    let windows = "{\"os\":\"windows\",\"version\":\"1.0\",\"language\":\"en-US\"}".to_string();
    let offered = |target: Value| json!([{ "appName": GAME_A, "target": target }]);
    let unnamed = "{\"os\":\"linux\",\"language\":\"en-US\"}".to_string();
    let numbered = "{\"os\":\"linux\",\"version\":2,\"language\":\"en-US\"}".to_string();
    let answers = [
        (installers(&linux("1.0")), json!([])),
        (installers(&linux("2.0")), offered(json!("2.0"))),
        (installers(&unnamed), offered(Value::Null)),
        (installers(&numbered), offered(Value::Null)),
        (installers(&windows), json!([])),
        (installers(""), json!([])),
        (json!("not json"), json!([])),
    ];
    for (body, expected) in answers {
        let mut case = case.clone();
        case["http"][0]["response"]["body"] = body.clone();
        let rig = library_golden::build_rig(&name, &case).expect("the rig");
        refresh_installed(&rig.ctx);
        let answer = dispatch("gog_list_updateable", &[host_arg()], &rig.ctx)
            .await
            .expect("answers");
        assert_eq!(answer, expected, "{body}");
    }
    // No answer at all (the request fails).
    let mut failed = case.clone();
    failed["http"][0]["response"]["status"] = json!(500);
    let rig = library_golden::build_rig(&name, &failed).expect("the rig");
    refresh_installed(&rig.ctx);
    let answer = dispatch("gog_list_updateable", &[host_arg()], &rig.ctx)
        .await
        .expect("answers");
    assert_eq!(answer, json!([]));
}

/// The update list names the version on offer: the etag of the manifest the CDN served, quotes included, and none when the
/// manifest came without one. A manifest that is not modified, and a CDN that does not answer, are no update.
#[tokio::test(start_paused = true)]
async fn an_updateable_install_names_the_etag_of_the_served_manifest() {
    let case_of = |wanted: &str| {
        golden_cases("library")
            .into_iter()
            .find(|(name, _)| name == wanted)
            .expect("the case")
    };
    let (name, served) = case_of("updates--darwin--etag-200-new");
    let mut without_etag = served.clone();
    without_etag["http"][1]["response"]["headers"] = json!({});
    let mut not_modified = served.clone();
    not_modified["http"][1]["response"]["status"] = json!(304);
    let (unanswered_name, unanswered) = case_of("updates--darwin--cdn-error-is-304");
    for (name, case, expected) in [
        (
            &name,
            served,
            json!([{ "appName": GAME_A, "target": "\"e2\"" }]),
        ),
        (
            &name,
            without_etag,
            json!([{ "appName": GAME_A, "target": null }]),
        ),
        (&name, not_modified, json!([])),
        (&unanswered_name, unanswered, json!([])),
    ] {
        let rig = library_golden::build_rig(name, &case).expect("the rig");
        refresh_installed(&rig.ctx);
        let answer = dispatch("gog_list_updateable", &[host_arg()], &rig.ctx)
            .await
            .expect("answers");
        assert_eq!(answer, expected, "{name}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// Delta `gog-install-info-parse-failure-logs-length-only`
// ---------------------------------------------------------------------------------------------------------

/// The delta names exactly the cases whose recorded logs hold a JS parse error of the install info.
#[test]
fn the_parse_failure_delta_names_the_cases_whose_recorded_logs_hold_a_parse_error() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(_, case)| {
            case["logs"].as_array().into_iter().flatten().any(|l| {
                l["text"].as_str().is_some_and(|t| {
                    t.starts_with(PARSE_FAILURE_LINE) && t.contains("<JSON_PARSE_ERROR")
                })
            })
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, PARSE_FAILURE_CASES);
}

/// The length comes from the scripted stdout: a longer stdout is a longer length, and no text of it is in the line.
#[tokio::test(start_paused = true)]
async fn the_parse_failure_line_carries_the_length_of_the_stdout_and_none_of_its_text() {
    let name = "install-info--darwin--unparseable-stdout";
    let (_, case) = golden_cases("library")
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the case");
    let mut longer = case.clone();
    longer["reply"][0]["chunks"][0]["text"] =
        json!("{\"access_token\": \"leaky-secret-text\" and more\n");
    let rig = library_golden::build_rig(name, &longer).expect("the rig");
    dispatch(
        "gog_install_info",
        &[json!(GAME_A), json!("windows"), Value::Null, host_arg()],
        &rig.ctx,
    )
    .await
    .expect("answers");
    let written = everything_written(&rig);
    assert!(!written.contains("leaky-secret-text"), "{written}");
    assert!(
        written.contains("Error when parsing JSON file on getInstallInfo stdoutLength: 45"),
        "{written}"
    );
    // The replay of the edited case expects that length (so the expectation follows the reply, not Rust's line).
    replay_case(
        name,
        &{
            let mut edited = longer.clone();
            edited["runnerCalls"] = case["runnerCalls"].clone();
            edited
        },
        &hooks(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
}

// ---------------------------------------------------------------------------------------------------------
// Delta `gog-update-cdn-failure-logs-the-axios-category`
// ---------------------------------------------------------------------------------------------------------

/// The delta names exactly the cases whose recorded Debug line quotes a Node socket error.
#[test]
fn the_cdn_delta_names_the_cases_whose_recorded_line_quotes_a_socket_error() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(_, case)| {
            case["logs"].as_array().into_iter().flatten().any(|l| {
                l["text"].as_str().is_some_and(|t| {
                    t.starts_with(CDN_FAILURE_LINE) && t.contains("ignoring AxiosError: connect ")
                })
            })
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, CDN_FAILURE_CASES);
}

/// A request that got a response is logged by its status, as recorded (`Request failed with status code 500`), and one that got
/// none by the category: neither names a host, a port or a URL.
#[tokio::test(start_paused = true)]
async fn a_failed_manifest_request_is_logged_by_its_category_and_never_names_a_host() {
    for (name, wanted) in [
        (
            "updates--darwin--cdn-error-is-304",
            "ignoring AxiosError: Network Error",
        ),
        (
            "updates--darwin--meta-url-fallback",
            "ignoring AxiosError: Request failed with status code 500",
        ),
    ] {
        let (_, case) = golden_cases("library")
            .into_iter()
            .find(|(n, _)| n == name)
            .expect("the case");
        let rig = library_golden::build_rig(name, &case).expect("the rig");
        refresh_installed(&rig.ctx);
        dispatch("gog_list_updateable", &[host_arg()], &rig.ctx)
            .await
            .expect("answers");
        let lines: Vec<String> = rig
            .recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .map(|l| l.text.clone())
            .filter(|t| t.starts_with(CDN_FAILURE_LINE))
            .collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].ends_with(wanted), "{name}: {}", lines[0]);
        for leak in ["oracle.invalid", "cdn.gog.invalid", "443", "https://"] {
            assert!(!lines[0].contains(leak), "{name}: {}", lines[0]);
        }
    }
}
