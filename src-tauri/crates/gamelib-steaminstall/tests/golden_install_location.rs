//! Replays `golden/install_location` (90.1-01, recorded from the TypeScript install-location, installdir,
//! ACF and bridge-bottle code) against `location.rs` and `bridge_facts.rs`.
//!
//! A step's `op` names the TypeScript function the oracle called and its `input` the arguments; the
//! replay calls the Rust port with the same arguments, over the case's seeded fake HOME, and compares
//! the step's `result`. A thrown error is compared as `{ threw, message }`. The one CM read
//! (`steamcm_anon_product_info`) goes through the scripted ports, which check it against the
//! recording. An op this replay does not know fails the case, naming the op.
//!
//! Paths. The cases ran under each recorded `platform` on a POSIX host, so a recorded path uses `/`.
//! On Windows the Rust joins with `\`, so a path-valued field is compared with its separators turned to
//! `/`; nothing else is rewritten (an error message quoting `foo\bar` stays as it is).

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_steaminstall::bridge_facts::{
    bridge_bottle_name_for, find_bridge_install_bottle, is_bridge_bottle_ready,
};
use gamelib_steaminstall::location::{
    fallback_installdir_for, list_steam_library_targets, read_acf_installdir,
    read_acf_installed_depots, resolve_steam_install_target, resolve_steam_library_root,
    sanitize_installdir, SYSTEM_STEAM_LIBRARY,
};
use gamelib_steaminstall::ports::{Acquired, InstallCm};
use serde_json::{json, Value};

/// The recorded `openSession: null`: no signed-in session is open, so the authenticated installdir
/// fallback finds none. Every other call goes to the scripted ports and is checked against the
/// recording.
struct NoOpenSession(Arc<Scripted>);

impl InstallCm for NoOpenSession {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        self.0.acquire(reason, app_name)
    }
    fn acquire_open(&self, _reason: &str) -> Option<u32> {
        None
    }
    fn release(&self, lease_id: u32) {
        self.0.release(lease_id)
    }
    fn licenses(&self, lease_id: u32) -> Result<Value, String> {
        self.0.licenses(lease_id)
    }
    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.0
            .product_info(lease_id, apps, packages, incl_tokens, timeout)
    }
    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        self.0.depot_key(lease_id, app_id, depot_id)
    }
    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        self.0
            .manifest_request_code(lease_id, app_id, depot_id, manifest_id, branch)
    }
    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String> {
        self.0.content_servers(lease_id, app_id)
    }
    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.0
            .anon_product_info(apps, packages, incl_tokens, timeout)
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        self.0.ensure_client_ready(app_id)
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        self.0.persisted_steam_id64()
    }
}

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or_default()
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// `{ threw, message }`, as the oracle records a thrown error.
fn threw(kind: &str, message: impl std::fmt::Display) -> Value {
    json!({ "threw": kind, "message": message.to_string() })
}

/// The case's `defaultSteamPath` setting, `<HOME>` expanded.
fn default_steam_path(case: &Case, home: &FakeHome) -> Result<String, String> {
    case.seed_config()
        .and_then(|config| config["defaultSteamPath"].as_str())
        .map(|path| home.expand_text(path))
        .ok_or_else(|| format!("{}: no seed.config.defaultSteamPath", case.id))
}

/// A path-valued string with `/` separators (see the file doc).
fn slashes(value: Value) -> Value {
    match value {
        Value::String(s) if cfg!(windows) => Value::String(s.replace('\\', "/")),
        other => other,
    }
}

/// `<HOME>` for the profile's path as [`slashes`] spells it: on Windows the path-valued fields were
/// rewritten with `/` before [`FakeHome::normalise`] looked for the profile's `\`-separated path.
fn home_token(home: &FakeHome, value: &Value) -> Value {
    if !cfg!(windows) {
        return value.clone();
    }
    let slashed = home.text().replace('\\', "/");
    match value {
        Value::String(s) => Value::String(s.replace(&slashed, HOME_TOKEN)),
        Value::Array(items) => Value::Array(items.iter().map(|v| home_token(home, v)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), home_token(home, v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// [`slashes`] over the path-valued members of a library target or an install target.
fn path_fields(mut value: Value) -> Value {
    if let Value::Array(items) = value {
        return Value::Array(items.into_iter().map(path_fields).collect());
    }
    if let Value::Object(map) = &mut value {
        for key in ["path", "steamappsDir", "targetSteamappsDir"] {
            if let Some(field) = map.remove(key) {
                map.insert(key.to_string(), slashes(field));
            }
        }
    }
    value
}

fn run_step(case: &Case, home: &FakeHome, step: &Step) -> Result<Value, String> {
    let input = &home.expand(step.input());
    let user_home = |input: &Value| -> Result<(), String> {
        if Path::new(text(input, "userHome")) == home.path() {
            Ok(())
        } else {
            Err("userHome is not the case's fake HOME".to_string())
        }
    };
    match step.op() {
        "readAcfInstalldir" => Ok(json!(read_acf_installdir(
            Path::new(text(input, "steamappsDir")),
            text(input, "appId"),
        ))),
        "readAcfInstalledDepots" => to_json(read_acf_installed_depots(
            Path::new(text(input, "steamappsDir")),
            text(input, "appId"),
        )),
        "bridgeBottleNameFor" => Ok(json!(bridge_bottle_name_for(text(input, "appId")))),
        "isBridgeBottleReady" => {
            user_home(input)?;
            Ok(json!(is_bridge_bottle_ready(
                home.path(),
                text(input, "bottleName")
            )))
        }
        "findBridgeInstallBottle" => {
            user_home(input)?;
            Ok(json!(find_bridge_install_bottle(
                home.path(),
                text(input, "appId")
            )))
        }
        "fallbackInstalldirFor" => Ok(json!(fallback_installdir_for(text(input, "appId")))),
        "sanitizeInstalldir" => Ok(
            match sanitize_installdir(
                input["candidate"].as_str(),
                text(input, "appId"),
                Path::new(text(input, "steamappsDir")),
            ) {
                Ok(installdir) => json!(installdir),
                Err(e) => threw("UnsafeInstalldirError", e),
            },
        ),
        "listSteamLibraryTargets" => Ok(path_fields(to_json(list_steam_library_targets(
            &default_steam_path(case, home)?,
        ))?)),
        "resolveSteamLibraryRoot" => Ok(slashes(json!(resolve_steam_library_root(
            &default_steam_path(case, home)?,
            input["overridePath"].as_str(),
        )))),
        "resolveSteamInstallTarget" => {
            if !input["openSession"].is_null() {
                return Err("a recorded open session; this replay models none".to_string());
            }
            let scripted = Scripted::new(case, home);
            let mut ctx = build_ctx(case, &scripted, home);
            ctx.cm = Arc::new(NoOpenSession(scripted.clone()));
            scripted.begin(step);
            let result = match resolve_steam_install_target(
                &ctx,
                &default_steam_path(case, home)?,
                text(input, "appId"),
                input["args"]["path"].as_str(),
            ) {
                Ok(target) => path_fields(to_json(target)?),
                Err(e) => threw(e.kind(), e),
            };
            scripted.finish().map_err(|problems| problems.join("; "))?;
            Ok(result)
        }
        other => Err(format!("an op this replay does not know: {other}")),
    }
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        match run_step(case, &home, step) {
            Ok(result) => {
                let result = home_token(&home, &home.normalise(&result));
                if &result != step.result() {
                    problems.push(format!(
                        "{} step {index} ({}): the Rust answered {result}, the recording says {}",
                        case.id,
                        step.op(),
                        step.result()
                    ));
                }
            }
            Err(e) => problems.push(format!("{} step {index} ({}): {e}", case.id, step.op())),
        }
    }
    problems
}

#[test]
fn every_install_location_case_answers_what_the_typescript_answered() {
    // The library list always reads the system Steam library; on a host that has one, the replay would
    // read the host's own Steam, so it refuses to run there, as the recorder does.
    assert!(
        !Path::new(SYSTEM_STEAM_LIBRARY).exists(),
        "{SYSTEM_STEAM_LIBRARY} exists on this host; install_location cannot replay here"
    );
    let (cases, manifest) = load_family("install_location").expect("golden/install_location loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "install_location");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("install_location", compared, manifest.floor);
}

#[test]
fn every_unsafe_installdir_case_answers_the_recorded_rejection() {
    let (cases, _) = load_family("install_location").expect("golden/install_location loads");
    let mut rejections = 0;
    for case in cases
        .iter()
        .filter(|c| c.id.contains("sanitize-unsafe-") || c.id.contains("target-unsafe-"))
    {
        for step in case.steps() {
            assert_eq!(
                step.result()["threw"],
                json!("UnsafeInstalldirError"),
                "{}: an unsafe case that was not recorded as a rejection",
                case.id
            );
            rejections += 1;
        }
        assert!(replay(case).is_empty(), "{}", replay(case).join("\n"));
    }
    assert!(
        rejections >= 18,
        "only {rejections} unsafe-installdir steps"
    );
}
