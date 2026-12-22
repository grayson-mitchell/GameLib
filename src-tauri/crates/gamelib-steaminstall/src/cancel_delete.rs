//! Cancel and delete (90.1-16): the Rust port of `cancelDelete.ts` (`deleteCancelledSteamInstall`,
//! `changedSinceCheck`, `collectAllowedRoots`) and the `rustSafety.ts` / `refusal.ts` halves it uses.
//!
//! "Delete Files" for a cancelled native download removes exactly the residue a cancelled run leaves:
//! `<steamapps>/common/<installdir>/`, `appmanifest_<appId>.acf` and its `.tmp`. The targets come only
//! from the install-start breadcrumb on the library entry, never re-derived.
//!
//! Pitfall 5 (T-90.1-43): a cancelled re-install must never delete a complete install. Before anything
//! is removed the op refuses when the title was installed when the job started
//! (`steamResumeInstalledAtStart`), when the manifest reports installed or does not parse (WR-07),
//! when the breadcrumb's `steamapps` is not a registered library or a GameLib bottle, when the
//! installdir is unsafe, when gamelib-safety does not answer `yes` for the partial root, and when the
//! root changed on disk since that check (WR-09). Every refusal keeps the files and the breadcrumb.
//!
//! T-90.1-44: every removal goes through `SafetyOps` (`safety_remove_tree`, which re-runs every check
//! itself, D-14); nothing here deletes a file directly. The TS deleted with `rmSync` after its own
//! check; the Rust delete is the guarded one, so the check-to-delete window WR-09 narrowed is closed.
//!
//! The breadcrumb clear goes through `LibOwner::op` (D-17). Nothing here logs a path.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Outcome, RemoveReply, Reply as SafetyReply};
use gamelib_steamfiles::acf;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::bridge_facts::bottle_steamapps_dir;
use crate::delete::{is_numeric_app_id, safety_request, KnownInstall};
use crate::location::{normalize_lexical, sanitize_installdir, steam_libraries};
use crate::ports::InstallCtx;
use crate::progress::{progress_bus_event, PROGRESS_CHANNEL};
use crate::update::{bridge_bottle_name, UpdateSettings};

/// How often the op looks again while a native install of the app is still settling.
pub const CANCEL_DELETE_POLL_MS: u64 = 100;
/// How long it waits for that install to settle before refusing.
pub const CANCEL_DELETE_TIMEOUT_MS: u64 = 60_000;

/// What [`delete_cancelled_install`] takes: the golden `deleteCancelledSteamInstall` op's `input`
/// (`appId`), plus what only the shell knows, as an uninstall takes it (`RemovalInputs`): the
/// cross-store known installs with their titles (`None` is "could not be read", which gamelib-safety
/// answers `unknown`, a refusal) and the settings' protected roots.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelDeleteArgs {
    pub app_id: String,
    #[serde(default)]
    pub known_installs: Option<Vec<KnownInstall>>,
    #[serde(default)]
    pub protected_roots: Vec<String>,
}

impl CancelDeleteArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<CancelDeleteArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| crate::install::INVALID_ARGS.to_string())
    }
}

/// `{ status: 'refused', reason }`, logged as the TS `refuse` was.
fn refuse(app_id: &str, reason: &str) -> Value {
    log::warn!("SteamCancelDelete: refused appId {app_id} — {reason}");
    json!({ "status": "refused", "reason": reason })
}

/// `isNativeInstallInFlight`: the install registry holds a run for the app.
fn in_flight(app_id: &str) -> bool {
    crate::install::run_info(app_id).is_some()
}

/// `collectAllowedRoots`: every registered library's `steamapps`, the Steam bottle's and the app's
/// bridge bottle's, each normalised.
fn collect_allowed_roots(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
) -> Vec<PathBuf> {
    let home = ctx.paths.home.as_path();
    let mut roots: Vec<PathBuf> = steam_libraries(&settings.default_steam_path)
        .into_iter()
        .map(|lib| normalize_lexical(&Path::new(&lib).join("steamapps")))
        .collect();
    roots.extend(
        settings
            .steam_bottle
            .iter()
            .chain(bridge_bottle_name(home, app_id).as_ref())
            .map(|bottle| normalize_lexical(&bottle_steamapps_dir(home, bottle))),
    );
    roots
}

/// `changedSinceCheck` (WR-09): the root's absent/link state on disk no longer matches what
/// gamelib-safety saw. A root that was present and is now gone is not a change (nothing to delete).
/// A root that cannot be read now counts as changed (fail closed; the TS threw, which refused too).
fn changed_since_check(install_root: &Path, checked: Option<(bool, bool)>) -> bool {
    let Some((absent, is_link)) = checked else {
        return false;
    };
    match std::fs::symlink_metadata(install_root) {
        Ok(md) => absent || gamelib_safety::safe_path::is_link_metadata(&md) != is_link,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
    }
}

/// A gamelib-safety answer that is not `yes`: the overall word and the first blocking item's reason
/// and other key.
struct Blocked {
    overall: &'static str,
    reason: String,
    other_key: Option<String>,
}

fn tri_word(t: Tri) -> &'static str {
    match t {
        Tri::Yes => "yes",
        Tri::No => "no",
        Tri::Unknown => "unknown",
    }
}

fn adapter_failure(reason: &str) -> Blocked {
    Blocked {
        overall: "unknown",
        reason: reason.to_string(),
        other_key: None,
    }
}

/// `answersRequest`: one item per target, in order, and an overall that is the Kleene AND of them.
fn answers(ids: &[String], reply: &SafetyReply) -> bool {
    reply.items.len() == ids.len()
        && reply.items.iter().zip(ids).all(|(item, id)| &item.id == id)
        && reply
            .items
            .iter()
            .fold(Tri::Yes, |acc, item| acc.and(item.verdict))
            == reply.overall
}

fn target_ids(request: &Value) -> Vec<String> {
    request["targets"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|t| t["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn blocked_by(reply: &SafetyReply) -> Blocked {
    let item = reply.items.iter().find(|i| i.verdict != Tri::Yes);
    Blocked {
        overall: tri_word(reply.overall),
        reason: item
            .and_then(|i| serde_json::to_value(i.reason).ok())
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "bad-reply".to_string()),
        other_key: item.and_then(|i| i.other_key.clone()),
    }
}

/// `checkRemoval`: the reply on an overall `yes`; an unreachable guard is `rust-invoke-failed` and a
/// reply that does not parse or does not answer the request is `bad-reply`, both `unknown`.
fn check_removal(ctx: &InstallCtx, request: Value) -> Result<SafetyReply, Blocked> {
    let ids = target_ids(&request);
    let raw = ctx
        .safety
        .op("safety_check_removal", request)
        .map_err(|_| adapter_failure("rust-invoke-failed"))?;
    let reply: SafetyReply =
        serde_json::from_value(raw).map_err(|_| adapter_failure("bad-reply"))?;
    if !answers(&ids, &reply) {
        return Err(adapter_failure("bad-reply"));
    }
    if reply.overall != Tri::Yes {
        return Err(blocked_by(&reply));
    }
    Ok(reply)
}

/// What a guarded delete did.
enum Deletion {
    Done,
    /// The guard's own re-check refused: nothing was deleted.
    Refused(Blocked),
    /// A delete ran and stopped part-way, or its effect is unconfirmed.
    Failed,
}

/// `safety_remove_tree`: the guard re-checks every target and deletes only on an overall `yes`. A
/// rejected call or a reply that does not answer the request is `Failed` (unconfirmed), never success.
fn remove_tree(ctx: &InstallCtx, request: Value) -> Deletion {
    let ids = target_ids(&request);
    let Ok(raw) = ctx.safety.op("safety_remove_tree", request) else {
        return Deletion::Failed;
    };
    let Ok(reply) = serde_json::from_value::<RemoveReply>(raw) else {
        return Deletion::Failed;
    };
    let as_reply = SafetyReply {
        overall: reply.overall,
        items: reply.items.clone(),
    };
    if !answers(&ids, &as_reply) {
        return Deletion::Failed;
    }
    match (reply.outcome, reply.overall) {
        (Outcome::Removed, Tri::Yes) => Deletion::Done,
        (Outcome::Refused, overall) if overall != Tri::Yes => {
            Deletion::Refused(blocked_by(&as_reply))
        }
        _ => Deletion::Failed,
    }
}

/// `pushRemovalRefusal` for a cancel: the closed-set `removalRefusedNotice` (the toast names the game,
/// never a path) and one log line naming the check.
fn push_refusal_notice(
    ctx: &InstallCtx,
    app_id: &str,
    args: &CancelDeleteArgs,
    title: Option<&str>,
    blocked: &Blocked,
) {
    let mut payload = Map::new();
    payload.insert("kind".into(), json!("cancel-install"));
    payload.insert("outcome".into(), json!("refused"));
    payload.insert("reason".into(), json!(blocked.reason));
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        payload.insert("title".into(), json!(title));
    }
    payload.insert("appName".into(), json!(app_id));
    payload.insert("runner".into(), json!("steam"));
    // `titleForKnownKey`: the other game's title, from the shell's known-install list.
    let other_title = blocked.other_key.as_ref().and_then(|key| {
        args.known_installs
            .as_ref()?
            .iter()
            .find(|k| &k.key == key)?
            .title
            .clone()
            .filter(|t| !t.is_empty())
    });
    if let Some(other_title) = other_title {
        payload.insert("otherTitle".into(), json!(other_title));
    }
    log::warn!("[safety] cancel-install refused: {}", blocked.reason);
    ctx.frontend.emit(
        "removalRefusedNotice",
        Value::Array(vec![Value::Object(payload)]),
    );
}

/// A refusal from gamelib-safety: the notice, then the refused result naming the verdict.
fn refuse_blocked(
    ctx: &InstallCtx,
    app_id: &str,
    args: &CancelDeleteArgs,
    title: Option<&str>,
    blocked: &Blocked,
) -> Value {
    push_refusal_notice(ctx, app_id, args, title, blocked);
    refuse(
        app_id,
        &format!(
            "safety check answered {}: {}",
            blocked.overall, blocked.reason
        ),
    )
}

/// A non-blank string field of the breadcrumb.
fn breadcrumb_text<'a>(install: Option<&'a Value>, key: &str) -> Option<&'a str> {
    install?
        .get(key)?
        .as_str()
        .filter(|s| !crate::select::js::trim(s).is_empty())
}

/// `deleteCancelledSteamInstall`: removes the partial native install of a cancelled download and
/// clears the breadcrumb, answering `{ status: 'deleted' }` (with `keptSharedDirectory: true` when a
/// shared installdir kept its tree and only this app's manifest went), or `{ status: 'refused', reason }` with
/// every file and the breadcrumb kept. Never fails.
pub fn delete_cancelled_install(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &CancelDeleteArgs,
) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        return refuse(app_id, "invalid appId");
    }

    // A cancel is not synchronous: the run writes its incomplete mark and leaves the registry after
    // the stop, so wait for it to settle before reading the breadcrumb (bounded).
    let start = ctx.clock.now_ms();
    while in_flight(app_id) {
        if ctx.clock.now_ms().saturating_sub(start) >= CANCEL_DELETE_TIMEOUT_MS {
            return refuse(app_id, "native install still settling");
        }
        ctx.sleeper
            .sleep(Duration::from_millis(CANCEL_DELETE_POLL_MS));
    }

    let allowed_roots = collect_allowed_roots(ctx, settings, app_id);
    // CR-01: from here to the breadcrumb clear the app is reserved in the install registry, so an
    // install of it that arrives meanwhile waits for the delete instead of racing the removal (the TS
    // critical section). A run that registered since the settle wait is still "install restarted".
    let Some(_reservation) = crate::install::reserve_for_delete(ctx, app_id) else {
        return refuse(app_id, "install restarted");
    };

    let entry = ctx.owner.entry(app_id);
    let install = entry.as_ref().and_then(|e| e.get("install"));
    if install.and_then(|i| i.get("steamResumePending")) != Some(&json!(true)) {
        return refuse(app_id, "no resumable partial install recorded");
    }
    // Guard 1: a cancelled job's finalize may have downgraded the manifest since, so the on-disk
    // check below cannot be trusted alone.
    if install.and_then(|i| i.get("steamResumeInstalledAtStart")) == Some(&json!(true)) {
        return refuse(app_id, "title was installed when the job started");
    }
    let (Some(target), Some(installdir)) = (
        breadcrumb_text(install, "steamResumeTargetSteamappsDir"),
        breadcrumb_text(install, "steamResumeInstalldir"),
    ) else {
        return refuse(app_id, "breadcrumb incomplete");
    };

    let steamapps_root = normalize_lexical(Path::new(target));
    if !allowed_roots.contains(&steamapps_root) {
        return refuse(app_id, "steamapps dir is not a known library or bottle");
    }
    match sanitize_installdir(Some(installdir), app_id, &steamapps_root) {
        Ok(clean) if clean == installdir => {}
        Ok(_) => return refuse(app_id, "installdir changed by sanitizer"),
        Err(_) => return refuse(app_id, "unsafe installdir"),
    }
    let common_root = steamapps_root.join("common");
    let install_root = normalize_lexical(&common_root.join(installdir));
    if install_root.parent() != Some(common_root.as_path())
        || install_root == common_root
        || install_root == steamapps_root
    {
        return refuse(app_id, "installdir not a single segment under common/");
    }

    let manifest_path = Path::new(target).join(format!("appmanifest_{app_id}.acf"));
    let read = acf::read_acf(&manifest_path);
    if read.exists
        && read.parsed
        && read
            .record
            .as_ref()
            .and_then(|r| r.state_flags)
            .unwrap_or(0)
            & 4
            != 0
    {
        return refuse(app_id, "manifest reports installed");
    }
    // WR-07: a manifest that exists but does not parse cannot prove the title is not installed.
    if read.exists && !read.parsed {
        return refuse(app_id, "manifest unparseable");
    }

    let conflicting: Vec<String> = match ctx.poll.op(
        "steampoll_acf_find_other_manifests",
        json!({ "steamappsDir": target, "installdir": installdir, "appId": app_id }),
    ) {
        Ok(Value::Array(ids)) => ids
            .iter()
            .map(|id| crate::select::js::to_string(Some(id)))
            .collect(),
        // T-75-55, tightened by 90.3 (todo 8): a scan that cannot run must not read as "no conflict",
        // and it must not delete anything either. The TS turned it into a shared-folder keep, which still
        // removed the manifest and the breadcrumb and left the partial tree untracked and invisible. Now
        // the whole delete is refused before anything is removed, so the partial stays resumable.
        _ => return refuse(app_id, "conflict check failed"),
    };

    let title = entry
        .as_ref()
        .and_then(|e| e.get("title"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let root_text = install_root.to_string_lossy().into_owned();
    let common_text = common_root.to_string_lossy().into_owned();
    // Phase 82 (D-16): only a root about to be deleted is asked about; a shared installdir removes
    // the manifest alone. WR-09: the verdict's absent/link state is re-asserted before the delete.
    let mut checked: Option<(bool, bool)> = None;
    if conflicting.is_empty() {
        let request = safety_request(
            ctx,
            app_id,
            args.known_installs.as_deref(),
            &args.protected_roots,
            json!([{
                "id": "partial",
                "path": root_text,
                "kind": "game-install",
                "trustRoot": common_text,
            }]),
        );
        match check_removal(ctx, request) {
            Ok(reply) => {
                // IN-12: a `yes` that carries no item for the root gives nothing to re-assert
                // against, so it must refuse rather than let the delete proceed unchecked.
                let Some(item) = reply.items.iter().find(|i| i.id == "partial") else {
                    return refuse(
                        app_id,
                        "safety verdict carried no item for the install root",
                    );
                };
                checked = Some((item.absent, item.is_link));
            }
            Err(blocked) => {
                return refuse_blocked(ctx, app_id, args, title.as_deref(), &blocked);
            }
        }
    }

    // Nothing can have started meanwhile: the reservation holds the app until this op returns.
    let steamapps_text = steamapps_root.to_string_lossy().into_owned();
    let manifest_text = manifest_path.to_string_lossy().into_owned();
    let mut targets = Vec::new();
    if conflicting.is_empty() {
        if changed_since_check(&install_root, checked) {
            return refuse(app_id, "install root changed since the safety check");
        }
        targets.push(json!({
            "id": "partial",
            "path": root_text,
            "kind": "game-install",
            "trustRoot": common_text,
        }));
    } else {
        log::warn!(
            "SteamCancelDelete: appId {app_id} installdir shared with {}; keeping directory",
            conflicting.join(", ")
        );
    }
    targets.push(json!({
        "id": "manifest-tmp",
        "path": format!("{manifest_text}.tmp"),
        "kind": "game-support",
        "trustRoot": steamapps_text,
    }));
    targets.push(json!({
        "id": "manifest",
        "path": manifest_text,
        "kind": "game-support",
        "trustRoot": steamapps_text,
    }));
    let request = safety_request(
        ctx,
        app_id,
        args.known_installs.as_deref(),
        &args.protected_roots,
        Value::Array(targets),
    );
    match remove_tree(ctx, request) {
        Deletion::Done => {}
        Deletion::Refused(blocked) => {
            return refuse_blocked(ctx, app_id, args, title.as_deref(), &blocked);
        }
        Deletion::Failed => {
            log::warn!("SteamCancelDelete: delete failed for appId {app_id}");
            return json!({ "status": "refused", "reason": "delete failed" });
        }
    }

    if let Err(e) = ctx
        .owner
        .op("steamlib_resume", json!({ "appId": app_id, "op": "clear" }))
    {
        return refuse(app_id, &format!("unexpected error: Error: {e}"));
    }
    // D-UAT-11: a zero, not a deleted key, so every mounted progress view drops the stale percent.
    let payload = json!({
        "appName": app_id,
        "runner": "steam",
        "status": "done",
        "progress": { "percent": 0, "bytes": "0.00MB", "eta": "" },
    });
    ctx.frontend.emit(PROGRESS_CHANNEL, payload.clone());
    ctx.frontend.bus(&progress_bus_event(app_id), payload);
    log::info!("SteamCancelDelete: removed partial install for appId {app_id}");
    // 90.3 D-04: a shared installdir kept its tree and lost only this app's manifest, so the answer
    // says so and the caller can tell the user the folder stayed.
    if conflicting.is_empty() {
        json!({ "status": "deleted" })
    } else {
        json!({ "status": "deleted", "keptSharedDirectory": true })
    }
}
