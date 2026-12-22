//! Update detection I/O (90.1-14, SC1): the Rust port of `steam/updateDetection.ts`.
//!
//! What moved here is the I/O of a detection pass: which installs to check (a bridge install lives in
//! its bridge bottle's `steamapps`, found by [`find_bridge_install_bottle`]; a Steam-registered one is
//! read from the native roots), the ACF reads through the poll crate, the Steam-not-running probe, and
//! one batched anonymous PICS read bounded by the refresh or pre-launch timeout. The decision and the
//! per-boot cache stay the 89 owner's (`gamelib-steamlib` `updates.rs`, D-17): the pass asks the owner
//! which apps need PICS (`steamlib_update_needs_pics`), then sends it one observation per app
//! (`steamlib_update_observe`) and answers the states it returns. Every library write goes through
//! [`LibOwner::op`]; nothing here writes a store.
//!
//! A PICS failure never turns a known state into `stale` or `current`: the owner decides that from the
//! `pics` outcome it is sent (`answer`, `timeout`, `failed` or `notAsked`).
//!
//! [`LibOwner::op`]: crate::ports::LibOwner::op

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::bridge_facts::{
    bottle_steamapps_dir, bridge_bottle_name_for, find_bridge_install_bottle,
};
use crate::ports::{InstallCtx, TIMEOUT};
use crate::select::js;
use crate::update_native::is_acf_update_pending;

/// How long an answered PICS build is reused before the owner asks again (the owner applies it; kept
/// here beside the other two so the three TS constants live together).
pub const STEAM_UPDATE_PICS_TTL_MS: u64 = 600_000;
/// The bound on a refresh pass's anonymous connect and PICS read together.
pub const STEAM_UPDATE_REFRESH_TIMEOUT_MS: u64 = 20_000;
/// The bound on the pre-launch pass, so Play never waits long on the network.
pub const STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS: u64 = 3_000;

/// The Steam-process probe's bound (`steamClientProcess.ts` `PROBE_TIMEOUT_MS`).
const PROBE_TIMEOUT_MS: u64 = 5_000;

/// The candidate fields an observation carries, in the TS `observationOf` order.
const CANDIDATE_FIELDS: [&str; 8] = [
    "steamappsDir",
    "buildid",
    "targetBuildId",
    "stateFlags",
    "bytesToDownload",
    "bytesDownloaded",
    "scheduledAutoUpdate",
    "betaKey",
];

/// The settings facts a pass reads, which the shell holds (the TS `config.getSettings()` and
/// `steamBottle.getSteamBottleSettings()`). Not part of any TS caller's arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateSettings {
    /// `defaultSteamPath`: the native Steam root (its `'` characters are dropped, as `nativeSteamRoot`
    /// did).
    pub default_steam_path: String,
    /// The Steam bottle's `wineCrossoverBottle`, `None` when it cannot be resolved (the poll roots then
    /// carry `null` for it, as `resolveOrNull` did).
    pub steam_bottle: Option<String>,
}

/// The TS `detectSteamUpdates` options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DetectArgs {
    /// Only these apps (still in library order); `None` is every installed app.
    #[serde(default)]
    pub app_ids: Option<Vec<String>>,
    /// Ask PICS even inside the TTL.
    #[serde(default)]
    pub force: bool,
    /// The PICS bound; `None` is [`STEAM_UPDATE_REFRESH_TIMEOUT_MS`].
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// The app id and the ACF fields a caller already read with [`AcfSource::Bridge`], handed over
    /// in-process so the check does not read the same manifest again (the update prompt does: one
    /// bridge ACF read per Play, not two). [`classify`] reuses it only for that app id and only when the
    /// fields' `steamappsDir` is the bottle directory `classify` found; a caller whose read answered
    /// nothing hands nothing over, so the check observes the unreadable manifest itself. Never read
    /// from the IPC payload: `skip` keeps it out of deserialisation and `deny_unknown_fields` rejects
    /// a payload that names it.
    #[serde(skip)]
    pub prefetched_bridge_acf: Option<(String, Map<String, Value>)>,
}

/// Where an install lives, which decides how it is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bridge,
    Registered,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Bridge => "bridge",
            Kind::Registered => "registered",
        }
    }
}

/// One install a pass checks (the TS `Candidate`). `fields` is `None` only for a bridge app whose
/// bridge bottle holds it and whose ACF did not read (quick 261203-qaq, merged in 90.2-28).
struct Candidate {
    app_id: String,
    kind: Kind,
    fields: Option<Map<String, Value>>,
}

/// How the one batched PICS read went.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pics {
    /// Each needed app's `depots.branches`, `None` where the answer held no such entry.
    Answer(Vec<(String, Option<Value>)>),
    Timeout,
    Failed,
}

/// The ACF source a poll read names (`AcfSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcfSource {
    Native,
    Bridge,
}

impl AcfSource {
    fn word(self) -> &'static str {
        match self {
            AcfSource::Native => "native",
            AcfSource::Bridge => "bridge",
        }
    }
}

/// `resolveBridgeBottleName`: the bottle an existing bridge install lives in, else the per-game name a
/// new one would take. `None` for a non-numeric app id.
pub(crate) fn bridge_bottle_name(home: &Path, app_id: &str) -> Option<String> {
    find_bridge_install_bottle(home, app_id).or_else(|| bridge_bottle_name_for(app_id))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `pollRootsFor`: the roots a poll read is given. The roots the source does not need are best effort
/// (`null` when this host has none).
pub(crate) fn poll_roots(ctx: &InstallCtx, settings: &UpdateSettings, app_id: &str) -> Value {
    let home = ctx.paths.home.as_path();
    let bottle = settings
        .steam_bottle
        .as_deref()
        .map(|name| path_text(&bottle_steamapps_dir(home, name)));
    let bridge =
        bridge_bottle_name(home, app_id).map(|name| path_text(&bottle_steamapps_dir(home, &name)));
    json!({
        "steamRoot": settings.default_steam_path.replace('\'', ""),
        "bottleSteamappsRoot": bottle,
        "bridgeSteamappsRoot": bridge,
    })
}

/// `fromRust`: the Rust reply with a `null` `targetBuildId` dropped and a falsy `betaKey` dropped (the
/// TS optional fields). `None` for a `null` reply, a non-object or a failed read.
fn acf_fields(reply: Result<Value, String>) -> Option<Map<String, Value>> {
    let mut fields = match reply {
        Ok(Value::Object(fields)) => fields,
        _ => return None,
    };
    if fields.get("targetBuildId").is_some_and(Value::is_null) {
        fields.remove("targetBuildId");
    }
    if !js::truthy(fields.get("betaKey")) {
        fields.remove("betaKey");
    }
    Some(fields)
}

/// `readAcfUpdateState`: one app's ACF update fields from the roots `source` names. `None` for a
/// non-numeric app id (no read is made), an absent or corrupt manifest, or a failed read.
pub fn read_acf_update_state(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    source: AcfSource,
) -> Option<Map<String, Value>> {
    if !js::is_digits(app_id) {
        return None;
    }
    let args = json!({
        "roots": poll_roots(ctx, settings, app_id),
        "appId": app_id,
        "source": source.word(),
    });
    acf_fields(ctx.poll.op("steampoll_acf_read_update", args))
}

/// `readAcfUpdateFieldsFromDir`: one `steamapps` dir's manifest for `app_id`.
fn read_acf_update_from_dir(
    ctx: &InstallCtx,
    steamapps_dir: &str,
    app_id: &str,
) -> Option<Map<String, Value>> {
    if !js::is_digits(app_id) {
        return None;
    }
    acf_fields(ctx.poll.op(
        "steampoll_acf_read_update_from_dir",
        json!({ "steamappsDir": steamapps_dir, "appId": app_id }),
    ))
}

/// `classify`: a bridge install when a bridge bottle holds the app's manifest (its ACF fields `None`
/// when that manifest cannot be read now), else a registered one when a native root's manifest reads.
/// `None` when no bridge bottle holds the app and no native manifest reads.
///
/// `prefetched` is a bridge ACF read the caller already made ([`DetectArgs::prefetched_bridge_acf`]):
/// its fields stand in for the from-directory read when they are for this app and name the same
/// `steamapps` directory, otherwise the manifest is read from the directory as before.
fn classify(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    prefetched: Option<&(String, Map<String, Value>)>,
) -> Option<Candidate> {
    let home = ctx.paths.home.as_path();
    if let Some(bottle) = find_bridge_install_bottle(home, app_id) {
        let dir = path_text(&bottle_steamapps_dir(home, &bottle));
        let reused = prefetched
            .filter(|(id, fields)| {
                id == app_id && fields.get("steamappsDir").and_then(Value::as_str) == Some(&dir)
            })
            .map(|(_, fields)| fields.clone());
        // Present at find time but unreadable now: still a candidate, observed with no ACF fields
        // (`candidate: null`), and the owner reports it unknown/acf-unreadable (quick 261203-qaq).
        return Some(Candidate {
            app_id: app_id.to_string(),
            kind: Kind::Bridge,
            fields: reused.or_else(|| read_acf_update_from_dir(ctx, &dir, app_id)),
        });
    }
    // A native read that answers nothing means no Steam-registered install was found: not a candidate.
    let fields = read_acf_update_state(ctx, settings, app_id, AcfSource::Native)?;
    Some(Candidate {
        app_id: app_id.to_string(),
        kind: Kind::Registered,
        fields: Some(fields),
    })
}

/// `listSteamClientPids` through the shell's [`HelperRun`] (which spawns through `gamelib-proc` and
/// reads only the process table, as the `ps` probe in `delete.rs` does). `None` is "unknown": the probe
/// could not run or answered something unusable, which a caller never reads as "not running".
///
/// On Windows the probe names `C:\Windows\System32\tasklist.exe`: the crate reads no environment, so
/// the TS `SystemRoot` override is not applied (its own fallback is this path).
///
/// [`HelperRun`]: crate::ports::HelperRun
pub fn list_steam_client_pids(ctx: &InstallCtx) -> Option<Vec<u32>> {
    use gamelib_steampoll::steam_process::{parse_pgrep_pids, parse_tasklist_steam_pids};
    let timeout = Duration::from_millis(PROBE_TIMEOUT_MS);
    if ctx.platform == "win32" {
        let argv = [
            r"C:\Windows\System32\tasklist.exe",
            "/FI",
            "IMAGENAME eq steam.exe",
            "/FO",
            "CSV",
            "/NH",
        ];
        let out = ctx.helper.run(argv.map(str::to_string).to_vec(), timeout);
        // tasklist exits 0 whether or not anything matched.
        return (out.code == Some(0)).then(|| parse_tasklist_steam_pids(&out.stdout));
    }
    let argv = if ctx.platform == "darwin" {
        ["/usr/bin/pgrep", "-x", "steam_osx"]
    } else {
        ["pgrep", "-x", "steam"]
    };
    let out = ctx.helper.run(argv.map(str::to_string).to_vec(), timeout);
    // pgrep: 0 = matched, 1 = nothing matched, anything else (or no exit) = unknown.
    match out.code {
        Some(1) => Some(Vec::new()),
        Some(0) => Some(parse_pgrep_pids(&out.stdout)),
        _ => None,
    }
}

/// What the ACF alone says about a registered candidate whose cached state is `stale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AcfVerdict {
    /// Nothing in the ACF contradicts the cached state: the normal path decides.
    NoChange,
    /// The ACF is fully installed, not pending, and at the build the cached state names as the target:
    /// current, with no network (G-90.2-2-STALE).
    ReachedTarget,
    /// The cached state was derived from a pending marker the ACF no longer carries.
    PendingGone,
}

/// StateFlags bit 4: "fully installed".
const ACF_FULLY_INSTALLED: i64 = 4;

/// Whether `fields` (a registered app's ACF) shows the build a cached `stale` state names as its target,
/// fully installed and with no update pending: the game is current by its ACF alone.
pub(crate) fn acf_reached_target(fields: &Map<String, Value>, cached: &Value) -> bool {
    let word = |key: &str| cached.get(key).and_then(Value::as_str);
    if word("kind") != Some("registered")
        || word("state") != Some("stale")
        || is_acf_update_pending(fields)
    {
        return false;
    }
    let build = fields.get("buildid").and_then(Value::as_str);
    let fully_installed = js::to_number(fields.get("stateFlags")) as i64 & ACF_FULLY_INSTALLED != 0;
    fully_installed && build.is_some() && build == word("targetBuild")
}

/// Whether a registered app's ACF contradicts the `stale` state the owner holds for it, with no network
/// (G-90.2-2-STALE). A candidate whose cached state is not `stale`, or whose ACF is still behind the
/// target with its update still pending, is [`AcfVerdict::NoChange`].
fn acf_verdict(ctx: &InstallCtx, c: &Candidate) -> AcfVerdict {
    let (Kind::Registered, Some(fields)) = (c.kind, c.fields.as_ref()) else {
        return AcfVerdict::NoChange;
    };
    let Some(cached) = ctx.owner.update_state(&c.app_id) else {
        return AcfVerdict::NoChange;
    };
    if acf_reached_target(fields, &cached) {
        return AcfVerdict::ReachedTarget;
    }
    let stale_registered = cached.get("kind").and_then(Value::as_str) == Some("registered")
        && cached.get("state").and_then(Value::as_str) == Some("stale");
    let had_pending = cached.get("pending").is_some_and(Value::is_object);
    if stale_registered && had_pending && !is_acf_update_pending(fields) {
        return AcfVerdict::PendingGone;
    }
    AcfVerdict::NoChange
}

/// What one pass carries into every observation.
struct Pass {
    now_ms: u64,
    steam_not_running: bool,
    force: bool,
}

/// `observationOf`: the owner's `UpdateObservation` for one candidate with `pics` as its outcome. A
/// candidate with no ACF fields is sent as `candidate: null` (the key stays, as the owner requires).
fn observation(c: &Candidate, pass: &Pass, pics: Value) -> Value {
    let candidate = match &c.fields {
        Some(fields) => Value::Object(
            CANDIDATE_FIELDS
                .iter()
                .filter_map(|key| Some((key.to_string(), fields.get(*key)?.clone())))
                .collect(),
        ),
        None => Value::Null,
    };
    json!({
        "appId": c.app_id,
        "kind": c.kind.word(),
        "candidate": candidate,
        "pics": pics,
        "steamNotRunning": pass.steam_not_running,
        "force": pass.force,
        "nowMs": pass.now_ms,
    })
}

/// A Steam app id as the owner's replies spell it (`/^\d{1,10}$/`).
fn is_numeric_app_id(s: &str) -> bool {
    js::is_digits(s) && s.len() <= 10
}

/// The owner's `{ rev, appId, state }` reply, strict like the TS `updateReply` schema: exactly those
/// three keys, `rev` a non-negative integer, `appId` numeric and `state` an object or `null`. `Some` is
/// the state (`Value::Null` when the owner holds none); `None` is a reply that does not match.
fn update_reply_state(reply: &Value) -> Option<Value> {
    let obj = reply.as_object()?;
    if obj.len() != 3 {
        return None;
    }
    obj.get("rev")?.as_u64()?;
    if !is_numeric_app_id(obj.get("appId")?.as_str()?) {
        return None;
    }
    match obj.get("state")? {
        state @ (Value::Object(_) | Value::Null) => Some(state.clone()),
        _ => None,
    }
}

/// `steamlibUpdateNeedsPics`: whether the batched read must name this app. A reply that is not
/// exactly `{ needsPics: boolean }` is taken as "ask", the safe side; an `Err` ends the pass.
fn needs_pics(ctx: &InstallCtx, obs: Value) -> Result<bool, String> {
    let reply = ctx.owner.op("steamlib_update_needs_pics", obs)?;
    Ok(match reply.as_object() {
        Some(obj) if obj.len() == 1 => obj
            .get("needsPics")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        _ => true,
    })
}

/// The one batched anonymous PICS read for `ids`, bounded by `timeout_ms` (connect and read
/// together). `{ ok: false }`, a missing result and any other refusal are `failed`.
fn read_pics(ctx: &InstallCtx, needed: &[&Candidate], timeout_ms: u64) -> Pics {
    let ids: Vec<u32> = needed
        .iter()
        .filter_map(|c| c.app_id.parse::<u32>().ok())
        .collect();
    let reply = ctx.cm.anon_product_info(
        ids,
        Vec::new(),
        true,
        Some(Duration::from_millis(timeout_ms)),
    );
    match reply {
        Err(reason) if reason == TIMEOUT => Pics::Timeout,
        Err(_) => Pics::Failed,
        Ok(reply) if reply.get("ok") == Some(&Value::Bool(true)) => {
            let result = reply.get("result");
            if !js::truthy(result) {
                return Pics::Failed;
            }
            let apps = js::prop(result, "apps");
            Pics::Answer(
                needed
                    .iter()
                    .map(|c| {
                        let appinfo = js::prop(js::prop(apps, &c.app_id), "appinfo");
                        let branches = js::prop(js::prop(appinfo, "depots"), "branches");
                        (c.app_id.clone(), branches.cloned())
                    })
                    .collect(),
            )
        }
        Ok(_) => Pics::Failed,
    }
}

/// The `pics` member of one app's observation after the batched read.
fn pics_outcome(c: &Candidate, asked: bool, pics: Option<&Pics>) -> Value {
    match (asked, pics) {
        (true, Some(Pics::Answer(builds))) => {
            let mut out = json!({ "outcome": "answer" });
            if let Some((_, Some(branches))) = builds.iter().find(|(id, _)| *id == c.app_id) {
                out["branches"] = branches.clone();
            }
            out
        }
        (true, Some(Pics::Timeout)) => json!({ "outcome": "timeout" }),
        (true, Some(Pics::Failed)) => json!({ "outcome": "failed" }),
        _ => json!({ "outcome": "notAsked" }),
    }
}

/// `detectSteamUpdates`: one detection pass over the installed library (or `args.app_ids` of it), in
/// library order. Answers the states the owner returned, as a JSON array: an app with no readable ACF
/// and no bridge bottle holding it, or whose owner reply does not match, is left out; a bridge app
/// whose ACF cannot be read is observed with no candidate and comes back unknown (quick 261203-qaq).
/// Any owner refusal ends the pass with the states answered so far, as the TS `catch` did.
///
/// The summary log line names one outcome word, `pics=`: `ok` (the batched PICS read answered, or none
/// was needed), `timeout` and `failed` (the Steam side: the PICS read did not answer in time, or did not
/// answer usably) and `owner-failed` (our side: the library owner refused `needs_pics` or the
/// observation, with a warning holding its refusal text; 89 IN-05).
pub fn detect_updates(ctx: &InstallCtx, settings: &UpdateSettings, args: &DetectArgs) -> Value {
    let mut results: Vec<Value> = Vec::new();
    let outcome = run_pass(ctx, settings, args, &mut results);
    let count = |state: &str| {
        results
            .iter()
            .filter(|r| r.get("state").and_then(Value::as_str) == Some(state))
            .count()
    };
    log::info!(
        "Steam: update check apps={} stale={} unknown={} pics={outcome}",
        results.len(),
        count("stale"),
        count("unknown")
    );
    Value::Array(results)
}

/// The body of [`detect_updates`]; answers the outcome word the log line names: `ok`, `timeout` or
/// `failed` for the PICS read, `owner-failed` when the library owner refused.
fn run_pass(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &DetectArgs,
    results: &mut Vec<Value>,
) -> &'static str {
    let mut candidates = Vec::new();
    for app_id in ctx.owner.app_ids() {
        if args.app_ids.as_ref().is_some_and(|w| !w.contains(&app_id)) {
            continue;
        }
        let installed = ctx
            .owner
            .entry(&app_id)
            .is_some_and(|e| js::truthy(e.get("is_installed")));
        if !installed {
            continue;
        }
        if let Some(c) = classify(ctx, settings, &app_id, args.prefetched_bridge_acf.as_ref()) {
            candidates.push(c);
        }
    }

    let now_ms = ctx.clock.now_ms();
    // Registered installs are asked about PICS only when Steam is definitely not running, so the probe
    // runs only when there is one; a failed probe (`None`) counts as running.
    let steam_pids = candidates
        .iter()
        .any(|c| c.kind == Kind::Registered)
        .then(|| list_steam_client_pids(ctx))
        .flatten();
    let pass = Pass {
        now_ms,
        steam_not_running: steam_pids.is_some_and(|p| p.is_empty()),
        force: args.force,
    };

    // G-90.2-2-STALE: the ACF answers a cached `stale` state without the network when it reached the
    // target (answered current, PICS not asked) or no longer carries the pending marker the state was
    // derived from (the state is forgotten, so a failed PICS read cannot keep it).
    let mut acf_led = Vec::with_capacity(candidates.len());
    for c in &candidates {
        match acf_verdict(ctx, c) {
            AcfVerdict::NoChange => acf_led.push(false),
            AcfVerdict::ReachedTarget => acf_led.push(true),
            AcfVerdict::PendingGone => {
                let _ = invalidate_update_state(ctx, &c.app_id);
                acf_led.push(false);
            }
        }
    }

    // The owner holds the cache, so it says which candidates the one batched call has to name. An app
    // with no ACF fields is never asked about (the owner's answer would be false), and `asked` stays
    // aligned with `candidates`.
    let mut asked = Vec::with_capacity(candidates.len());
    for (c, led) in candidates.iter().zip(&acf_led) {
        if c.fields.is_none() {
            asked.push(false);
            continue;
        }
        // The owner is asked for every app, as the TS did (the goldens record that call); an ACF-led
        // app only has its answer dropped, so PICS is never read for it.
        match needs_pics(ctx, observation(c, &pass, json!({ "outcome": "notAsked" }))) {
            Ok(ask) => asked.push(ask && !*led),
            Err(refusal) => {
                return owner_refused("steamlib_update_needs_pics", &c.app_id, &refusal)
            }
        }
    }
    let needed: Vec<&Candidate> = candidates
        .iter()
        .zip(&asked)
        .filter_map(|(c, ask)| ask.then_some(c))
        .collect();
    let pics = (!needed.is_empty()).then(|| {
        read_pics(
            ctx,
            &needed,
            args.timeout_ms.unwrap_or(STEAM_UPDATE_REFRESH_TIMEOUT_MS),
        )
    });
    let mut outcome = match &pics {
        None | Some(Pics::Answer(_)) => "ok",
        Some(Pics::Timeout) => "timeout",
        Some(Pics::Failed) => "failed",
    };

    // One observation per app, in turn: an app's decision starts from what its own last one left.
    for ((c, ask), led) in candidates.iter().zip(&asked).zip(&acf_led) {
        // An ACF-led app is observed as "Steam running, nothing asked": the owner's own rule for that
        // is current from the ACF alone.
        let obs = if *led {
            let by_acf = Pass {
                steam_not_running: false,
                ..pass
            };
            observation(c, &by_acf, json!({ "outcome": "notAsked" }))
        } else {
            observation(c, &pass, pics_outcome(c, *ask, pics.as_ref()))
        };
        let reply = match ctx.owner.op("steamlib_update_observe", obs) {
            Ok(reply) => reply,
            Err(refusal) => {
                outcome = owner_refused("steamlib_update_observe", &c.app_id, &refusal);
                break;
            }
        };
        match update_reply_state(&reply) {
            Some(Value::Null) => {}
            Some(state) => results.push(state),
            None => log::warn!(
                "steam library shim: steamlib_update_observe answered a reply that is not {{ rev, appId, state }}"
            ),
        }
    }
    outcome
}

/// Logs the owner refusal that ends a detection pass and answers its outcome word. The refusal text is
/// the owner's own short `op:kind` code.
fn owner_refused(op: &str, app_id: &str, refusal: &str) -> &'static str {
    log::warn!("Steam: update check stopped, {op} refused for appId {app_id}: {refusal}");
    "owner-failed"
}

/// One owner op that answers `{ rev, appId, state }`: the state it left (`None` when it holds none, its
/// reply does not match, or it refused). A refusal is logged by op and swallowed: the callers run these
/// after the work is done, and a state left behind only costs one more detection pass.
fn update_op(ctx: &InstallCtx, op: &str, args: Value, app_id: &str) -> Option<Value> {
    match ctx.owner.op(op, args) {
        Ok(reply) => match update_reply_state(&reply) {
            Some(Value::Null) => None,
            Some(state) => Some(state),
            None => {
                log::warn!(
                    "steam library shim: {op} answered a reply that is not {{ rev, appId, state }}"
                );
                None
            }
        },
        Err(_) => {
            log::warn!("Steam: {op} refused for appId {app_id}");
            None
        }
    }
}

/// `invalidateSteamUpdateState`: the owner forgets `app_id`'s update state and the time PICS last
/// answered for it (after a committed update, or a game found already current).
pub fn invalidate_update_state(ctx: &InstallCtx, app_id: &str) -> Option<Value> {
    update_op(
        ctx,
        "steamlib_update_invalidate",
        json!({ "appId": app_id }),
        app_id,
    )
}

/// `recordSteamUpdateEstimate`: attaches a computed size estimate to `app_id`'s update state. An app
/// with no state keeps none; the caller still has the estimate it computed.
pub fn record_update_estimate(ctx: &InstallCtx, app_id: &str, estimate: &Value) -> Option<Value> {
    update_op(
        ctx,
        "steamlib_update_set_estimate",
        json!({ "appId": app_id, "estimate": estimate }),
        app_id,
    )
}

// ---------------------------------------------------------------------------------------------
// The pre-launch update prompt (user ruling 2): the decision and the ack are Rust's; the dialog and
// the queue add stay with the TS caller (90.2).
// ---------------------------------------------------------------------------------------------

/// What a prompt payload that does not decode answers. No ack is written for it (T-90.1-36).
pub const INVALID_ARGS: &str = "invalid-args";

/// StateFlags bit 4: "fully installed". A bridge ACF without it is an interrupted update commit.
const STATE_FLAG_FULLY_INSTALLED: i64 = 4;

/// `updatePromptAck.ts` `NUMERIC`: an app id or build id the ack document holds.
fn is_ack_number(s: &str) -> bool {
    js::is_digits(s) && s.len() <= 20
}

/// The facts the TS caller holds about its own download queue and in-flight installs. Strict: an
/// unknown member, a non-boolean fact or a non-numeric app id does not decode.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PromptArgs {
    pub app_id: String,
    /// A bridge install or update of this app is downloading or committing (and was not aborted).
    pub in_flight: bool,
    /// An `update` element for this app waits in the download queue.
    pub queued_update: bool,
    /// The download queue is running (not paused or idle).
    pub queue_running: bool,
}

impl PromptArgs {
    /// Decodes a shell payload; `Err(`[`INVALID_ARGS`]`)` for anything malformed.
    pub fn decode(payload: &Value) -> Result<PromptArgs, String> {
        let args: PromptArgs =
            serde_json::from_value(payload.clone()).map_err(|_| INVALID_ARGS.to_string())?;
        if !is_numeric_app_id(&args.app_id) {
            return Err(INVALID_ARGS.to_string());
        }
        Ok(args)
    }
}

/// The dialog answer the TS caller reports back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromptAnswer {
    /// Button 0, a dismissal or an OK-only fallback: launch the build installed.
    PlayAnyway,
    /// Button 1: the caller queues the update and does not launch.
    UpdateNow,
    /// Button 2: launch, and do not ask again for this target build.
    DontAskAgain,
}

/// [`update_prompt_answer`]'s arguments. Strict, like [`PromptArgs`].
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnswerArgs {
    pub app_id: String,
    pub target_build: String,
    pub answer: PromptAnswer,
}

impl AnswerArgs {
    /// Decodes a shell payload; `Err(`[`INVALID_ARGS`]`)` for anything malformed.
    pub fn decode(payload: &Value) -> Result<AnswerArgs, String> {
        let args: AnswerArgs =
            serde_json::from_value(payload.clone()).map_err(|_| INVALID_ARGS.to_string())?;
        if !is_numeric_app_id(&args.app_id) || !is_ack_number(&args.target_build) {
            return Err(INVALID_ARGS.to_string());
        }
        Ok(args)
    }
}

fn copy(ctx: &InstallCtx, key: &str, default: &str, params: Value) -> String {
    let params = params.as_object().cloned().unwrap_or_default();
    ctx.catalog.t(key, default, &params)
}

/// [`copy`] with `interpolation: { escapeValue: false }`: the prompt's body reaches the native message
/// box or a notification, which show text as given, so the title and build are placed unescaped (quick
/// 261204-bjt, merged in 90.2-28; its TS twin `updateLaunchPrompt.ts` was deleted in 90.1-26).
pub(crate) fn copy_plain(ctx: &InstallCtx, key: &str, default: &str, params: Value) -> String {
    let params = params.as_object().cloned().unwrap_or_default();
    ctx.catalog.t_unescaped(key, default, &params)
}

/// `{ kind: 'abort-notice', messageKey, title, body }`: the notice the caller shows instead of
/// launching. `title` is the game's title, `body` the rendered message.
fn abort_notice(ctx: &InstallCtx, title: &str, key: &str, default: &str) -> Value {
    json!({
        "kind": "abort-notice",
        "messageKey": key,
        "title": title,
        "body": copy_plain(ctx, key, default, json!({ "title": title })),
    })
}

/// `readUpdatePromptAck`: the build `app_id`'s prompt was acknowledged at, when both are numeric.
fn read_ack(ctx: &InstallCtx, app_id: &str) -> Option<String> {
    if !is_ack_number(app_id) {
        return None;
    }
    ctx.acks.get(app_id).filter(|build| is_ack_number(build))
}

/// `hasPartialUpdate`: the depot crate's delta temps ledger for `app_id` survives in `steamapps_dir`
/// (written only when a paused run kept SHA-verified temps). Any failure reads as "no ledger".
fn has_partial_update(steamapps_dir: Option<&str>, app_id: &str) -> bool {
    steamapps_dir.is_some_and(|dir| {
        Path::new(dir)
            .join("gamelib-delta")
            .join(format!("{app_id}.temps.json"))
            .exists()
    })
}

/// `gateBridgeLaunchOnUpdate`'s decision, branch for branch, from the facts the caller passes. Never
/// touches the download queue and shows nothing. Answers one of:
///
/// - `{ kind: 'abort-notice', messageKey, title, body }`: an interrupted update commit (ACF bit 4
///   clear), an update in flight, or an update queued with the queue running;
/// - `{ kind: 'launch' }`: no update known (including any PICS failure or timeout within the 3 s
///   pre-launch bound), or the user already acknowledged this target build;
/// - `{ kind: 'ask', messageKey, title, message, targetBuild }`: the caller shows the three-button
///   dialog and reports the answer to [`update_prompt_answer`];
/// - `{ kind: 'invalid-args' }` for a non-numeric app id.
///
/// Steam-registered games never reach this (D-07): the caller asks only for bridge launches.
///
/// The bridge ACF is read once: the prompt's own read is handed to the update check
/// ([`DetectArgs::prefetched_bridge_acf`]), which would otherwise read the same manifest again.
pub fn update_prompt_plan(ctx: &InstallCtx, settings: &UpdateSettings, args: &PromptArgs) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        return json!({ "kind": INVALID_ARGS });
    }
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title").and_then(Value::as_str).map(str::to_string))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| app_id.to_string());

    let acf = read_acf_update_state(ctx, settings, app_id, AcfSource::Bridge);
    if let Some(fields) = &acf {
        let flags = js::to_number(fields.get("stateFlags")) as i64;
        if flags & STATE_FLAG_FULLY_INSTALLED == 0 {
            return abort_notice(
                ctx,
                &title,
                "gamelib:steam.update.prompt.finishFirst",
                "Finish updating {{title}} before you play. Resume it from Downloads.",
            );
        }
    }
    if args.in_flight {
        return abort_notice(
            ctx,
            &title,
            "gamelib:steam.update.prompt.updating",
            "{{title}} is updating. Play it when the update finishes, or pause the update in Downloads.",
        );
    }
    if args.queued_update {
        // A queued update never reaches the dialog, so Update now cannot add a second element for
        // the same app. A running queue will finish it; a paused one needs resuming first.
        return if args.queue_running {
            abort_notice(
                ctx,
                &title,
                "gamelib:steam.update.prompt.queued",
                "An update for {{title}} is waiting in Downloads. Play after it finishes, or remove it from the queue.",
            )
        } else {
            abort_notice(
                ctx,
                &title,
                "gamelib:steam.update.prompt.queuedPaused",
                "An update for {{title}} is waiting in Downloads, but downloads are paused. Resume downloads to update it, or remove it from the queue.",
            )
        };
    }

    let states = detect_updates(
        ctx,
        settings,
        &DetectArgs {
            app_ids: Some(vec![app_id.to_string()]),
            force: true,
            timeout_ms: Some(STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS),
            // The prompt's own bridge read, so the check does not read the same manifest again. `Some`
            // only when that read answered fields: an unreadable manifest hands nothing over and the
            // check observes it for itself (research pitfall 4).
            prefetched_bridge_acf: acf.clone().map(|fields| (app_id.to_string(), fields)),
        },
    );
    let state = states.as_array().and_then(|s| s.first());
    let target_build = match state {
        Some(s) if s.get("state").and_then(Value::as_str) == Some("stale") => {
            match s.get("targetBuild").and_then(Value::as_str) {
                Some(build) if !build.is_empty() => build.to_string(),
                _ => return json!({ "kind": "launch" }),
            }
        }
        _ => return json!({ "kind": "launch" }),
    };
    if read_ack(ctx, app_id).as_deref() == Some(target_build.as_str()) {
        return json!({ "kind": "launch" });
    }

    let steamapps_dir = acf
        .as_ref()
        .and_then(|f| f.get("steamappsDir"))
        .and_then(Value::as_str);
    let params = json!({ "title": title, "targetBuild": target_build });
    let (key, default) = if has_partial_update(steamapps_dir, app_id) {
        (
            "gamelib:steam.update.prompt.messagePartial",
            "{{title}} has a partly downloaded update (build {{targetBuild}}). Update now to resume it, or play the build you have?",
        )
    } else {
        (
            "gamelib:steam.update.prompt.message",
            "{{title}} has an update (build {{targetBuild}}). Update now, or play the build you have?",
        )
    };
    json!({
        "kind": "ask",
        "messageKey": key,
        "title": copy(ctx, "gamelib:steam.update.prompt.title", "Update available", Value::Null),
        "message": copy_plain(ctx, key, default, params),
        "targetBuild": target_build,
    })
}

/// The answer to an `ask` plan. `dont-ask-again` records the ack for `target_build` through
/// [`PromptAcks`] (only when both ids are numeric; a failed write only means the prompt shows again)
/// and launches; `play-anyway` launches; `update-now` answers `{ kind: 'queue-update' }`: the caller
/// adds the update to its queue and does not launch.
///
/// [`PromptAcks`]: crate::ports::PromptAcks
pub fn update_prompt_answer(ctx: &InstallCtx, args: &AnswerArgs) -> Value {
    match args.answer {
        PromptAnswer::UpdateNow => json!({ "kind": "queue-update" }),
        PromptAnswer::PlayAnyway => json!({ "kind": "launch" }),
        PromptAnswer::DontAskAgain => {
            let numeric = is_ack_number(&args.app_id) && is_ack_number(&args.target_build);
            if numeric && ctx.acks.set(&args.app_id, &args.target_build).is_err() {
                log::warn!(
                    "Steam: could not record the update prompt ack for appId {}",
                    args.app_id
                );
            }
            json!({ "kind": "launch" })
        }
    }
}
