//! `SideloadGame.uninstall` (`storeManagers/sideload/games.ts` 188-266): the guarded removal of a sideloaded game.
//!
//! **The order** (the TypeScript's): the renderer is told the game is uninstalling; the library entry is looked up; when the
//! user asked for the files to go and the entry has an executable, the game's folder (the executable's directory) is checked
//! twice by `gamelib-safety` (`check_removal`: the sideload's own check, then the guarded delete's) and removed by
//! `remove_tree`, which re-checks it a third time; a refusal or a failed delete leaves the library entry and the files as they
//! were and tells the user (`removalRefusedNotice`); only then is the entry dropped from `games`, the user notified and the
//! shortcuts, recent-games and Steam entries removed. Those three bookkeeping calls can fail: the uninstall already succeeded,
//! so a failure is a logged warning and never a failed uninstall. **92.3-13 changes one thing in that order:** the three
//! calls run BEFORE the entry is dropped from `games`, so the shortcut ports read the game's title from it (the TypeScript ran them
//! after, told the empty sentinel, and removed nothing). Their order among the shell calls is unchanged.
//!
//! **The drop (92.3 WR-04).** The entry is dropped from a fresh read of `games` under the library lock `add_new_app` also holds,
//! never from the snapshot taken at the start (an add that landed meanwhile would be written over), and a library that cannot be
//! written is a failed uninstall with the entry kept, never `done`.
//!
//! **Fail closed.** A census that could not be read (`known_installs: None`, `knownInstalls: null` on the wire) is `unknown` to
//! the guard and refuses. A rejected call or a reply that does not answer its request (the wrong items, an `overall` that is not
//! the fold of them, a removal whose outcome disagrees with its verdict) reads as `unknown` / `failed`, never as permission
//! (the TypeScript's `rustSafety.ts`, ported as [`checked`] and [`removed`]). This file deletes nothing itself: the folder goes
//! through the port's `remove_tree`, which is `gamelib_safety::remove::remove_tree`.
//!
//! **No log line names a path or a title**: the refusal line carries the op, the outcome and the reason word only.

use std::path::Path;

use gamelib_log::{Level, Prefix};
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Item, Known, Outcome, Reason, Request, Target, TargetKind};
use gamelib_store::json::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ctx::{library_store, KnownInstalls, SideloadCtx};
use crate::library::js_dirname;

/// What the caller knows that this crate does not (D-20: until the census is Rust's, the shell passes it): the cross-store install
/// census, the protected roots and the titles of the games in the census, for a refusal notice that names the other game.
/// `known_installs: None` is a census that could not be read, which `gamelib-safety` answers `unknown`, so the removal refuses.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalInputs {
    #[serde(default)]
    pub known_installs: KnownInstalls,
    #[serde(default)]
    pub protected_roots: Vec<String>,
    /// `titleForKnownKey` per census key.
    #[serde(default)]
    pub known_titles: std::collections::BTreeMap<String, String>,
}

/// `sideload_uninstall`'s one argument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UninstallArgs {
    pub app_name: String,
    #[serde(default)]
    pub delete_files: bool,
    #[serde(default)]
    pub known_installs: KnownInstalls,
    #[serde(default)]
    pub protected_roots: Vec<String>,
    #[serde(default)]
    pub known_titles: std::collections::BTreeMap<String, String>,
}

impl UninstallArgs {
    /// The census, the roots and the titles the caller knows.
    pub fn inputs(&self) -> RemovalInputs {
        RemovalInputs {
            known_installs: self.known_installs.clone(),
            protected_roots: self.protected_roots.clone(),
            known_titles: self.known_titles.clone(),
        }
    }
}

/// `{ stdout, stderr }` with `refused` or `failed` set, as the TypeScript answered.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UninstallResult {
    pub stdout: String,
    pub stderr: String,
    pub refused: bool,
    pub failed: bool,
}

impl UninstallResult {
    fn done() -> UninstallResult {
        UninstallResult::default()
    }

    fn refused(reason: &str) -> UninstallResult {
        UninstallResult {
            stderr: reason.to_string(),
            refused: true,
            ..UninstallResult::default()
        }
    }

    fn failed(reason: &str) -> UninstallResult {
        UninstallResult {
            stderr: reason.to_string(),
            failed: true,
            ..UninstallResult::default()
        }
    }

    /// The wire shape.
    pub fn to_value(&self) -> Value {
        let mut out = json!({ "stdout": self.stdout, "stderr": self.stderr });
        if self.refused {
            out["refused"] = json!(true);
        }
        if self.failed {
            out["failed"] = json!(true);
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------------------
// The adapter (`rustSafety.ts`)
// ---------------------------------------------------------------------------------------------------------

/// One item of a verdict, with its reason as the word the notice and the answer carry (the guard's reasons and the adapter's two).
#[derive(Debug, Clone)]
struct Blocking {
    verdict: Tri,
    reason: String,
    other_key: Option<String>,
}

/// A reply the adapter trusts, or the failure it stands in for.
#[derive(Debug, Clone)]
struct Verdict {
    overall: Tri,
    items: Vec<Blocking>,
}

impl Verdict {
    fn failed(request: &Request, reason: &str) -> Verdict {
        Verdict {
            overall: Tri::Unknown,
            items: request
                .targets
                .iter()
                .map(|_| Blocking {
                    verdict: Tri::Unknown,
                    reason: reason.to_string(),
                    other_key: None,
                })
                .collect(),
        }
    }

    /// The first item that is not `yes`: the one a refusal notice names.
    fn first_blocking(&self) -> Option<&Blocking> {
        self.items.iter().find(|i| i.verdict != Tri::Yes)
    }
}

fn reason_word(reason: Reason) -> String {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "bad-reply".to_string())
}

/// A reply is trusted only when it answers the request it was asked: one item per target in order and an `overall` equal to the
/// fold of its items.
fn answers_request(request: &Request, overall: Tri, items: &[Item]) -> bool {
    items.len() == request.targets.len()
        && request
            .targets
            .iter()
            .zip(items)
            .all(|(target, item)| target.id == item.id)
        && items.iter().fold(Tri::Yes, |acc, i| acc.and(i.verdict)) == overall
}

fn verdict_of(overall: Tri, items: &[Item]) -> Verdict {
    Verdict {
        overall,
        items: items
            .iter()
            .map(|i| Blocking {
                verdict: i.verdict,
                reason: reason_word(i.reason),
                other_key: i.other_key.clone(),
            })
            .collect(),
    }
}

/// `checkRemoval`: read-only. Overall `yes` is the only answer that permits a destructive op.
async fn checked(ctx: &SideloadCtx, request: &Request) -> Verdict {
    match ctx.ports().check_removal(request).await {
        Err(_) => Verdict::failed(request, "rust-invoke-failed"),
        Ok(reply) if answers_request(request, reply.overall, &reply.items) => {
            verdict_of(reply.overall, &reply.items)
        }
        Ok(_) => Verdict::failed(request, "bad-reply"),
    }
}

/// `removeTree`: re-checks and deletes inside the call. A rejection or a reply that does not agree with itself is `failed`: the
/// delete's effect is unconfirmed.
async fn removed(ctx: &SideloadCtx, request: &Request) -> (Outcome, Verdict) {
    match ctx.ports().remove_tree(request).await {
        Err(_) => (
            Outcome::Failed,
            Verdict::failed(request, "rust-invoke-failed"),
        ),
        Ok(reply) => {
            let disagrees = (reply.outcome == Outcome::Removed && reply.overall != Tri::Yes)
                || (reply.outcome == Outcome::Refused && reply.overall == Tri::Yes);
            if disagrees || !answers_request(request, reply.overall, &reply.items) {
                (Outcome::Failed, Verdict::failed(request, "bad-reply"))
            } else {
                (reply.outcome, verdict_of(reply.overall, &reply.items))
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The uninstall
// ---------------------------------------------------------------------------------------------------------

/// The protected roots of a request: the caller's list, then any of `<home>`, `Desktop`, `Documents`, `Downloads` and
/// `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated.
fn protected_roots(ctx: &SideloadCtx, given: &[String]) -> Vec<String> {
    let home = ctx.launch.engine.paths.user_home.clone();
    let floor = std::iter::once(home.to_string_lossy().into_owned()).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| home.join(name).to_string_lossy().into_owned()),
    );
    let mut roots: Vec<String> = Vec::new();
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

fn executable_of(entry: &Json) -> Option<&str> {
    match entry {
        Json::Obj(o) => match o.get("install") {
            Some(Json::Obj(install)) => install.get("executable").and_then(Json::as_str),
            _ => None,
        },
        _ => None,
    }
}

fn text_of<'a>(entry: &'a Json, key: &str) -> Option<&'a str> {
    match entry {
        Json::Obj(o) => o.get(key).and_then(Json::as_str),
        _ => None,
    }
}

/// The caller's census joined with the other sideloaded games (`sideload:<app>`, the folder of the executable), without the
/// title's own entry (its key is the request's `selfKey`). `None` stays `None`: the guard refuses.
fn joined_known(from_caller: &KnownInstalls, games: &[Json], app_name: &str) -> Option<Vec<Known>> {
    let self_key = format!("sideload:{app_name}");
    let mut out: Vec<Known> = from_caller
        .as_ref()?
        .iter()
        .filter(|known| known.key != self_key)
        .cloned()
        .collect();
    for game in games {
        let Some(name) = text_of(game, "app_name") else {
            continue;
        };
        if name == app_name {
            continue;
        }
        let Some(executable) = executable_of(game) else {
            continue;
        };
        let key = format!("sideload:{name}");
        if !out.iter().any(|k| k.key == key) {
            out.push(Known {
                key,
                path: js_dirname(executable),
            });
        }
    }
    Some(out)
}

fn push_refusal(
    ctx: &SideloadCtx,
    outcome: &str,
    reason: &str,
    title: Option<&str>,
    app_name: &str,
    other_title: Option<&str>,
) {
    ctx.log(
        Prefix::Backend,
        Level::Warning,
        &format!("[safety] uninstall {outcome}: {reason}"),
    );
    let mut payload = Map::new();
    payload.insert("kind".into(), json!("uninstall"));
    payload.insert("outcome".into(), json!(outcome));
    payload.insert("reason".into(), json!(reason));
    if let Some(title) = title {
        payload.insert("title".into(), json!(title));
    }
    payload.insert("appName".into(), json!(app_name));
    payload.insert("runner".into(), json!("sideload"));
    if let Some(other) = other_title {
        payload.insert("otherTitle".into(), json!(other));
    }
    ctx.send("removalRefusedNotice", vec![Value::Object(payload)]);
}

/// The fixed line of an uninstall whose library write failed (92.3 WR-04): no path, no title.
const LIBRARY_WRITE_FAILED_LINE: &str =
    "uninstall failed: the sideload library could not be written, the entry stays";

/// Drops `app_name` from `games`, re-reading the list under the library lock so a concurrent add is kept. `Err` when the store
/// cannot be opened or the write is refused. A list without the entry is left as it is.
fn drop_entry(ctx: &SideloadCtx, app_name: &str) -> Result<(), ()> {
    let _guard = ctx.library_guard();
    let store = library_store(ctx).map_err(|_| ())?;
    let fresh: Vec<Json> = match store.get("games") {
        Some(Json::Arr(list)) => list,
        _ => return Ok(()),
    };
    if !fresh
        .iter()
        .any(|g| text_of(g, "app_name") == Some(app_name))
    {
        return Ok(());
    }
    let kept: Vec<Json> = fresh
        .into_iter()
        .filter(|g| text_of(g, "app_name") != Some(app_name))
        .collect();
    store.set("games", Json::Arr(kept)).map_err(|_| ())
}

fn send_status(ctx: &SideloadCtx, app_name: &str, status: &str) {
    ctx.send(
        "gameStatusUpdate",
        vec![json!({ "appName": app_name, "runner": "sideload", "status": status })],
    );
}

/// `SideloadGame.uninstall({ deleteFiles })`.
pub async fn uninstall(
    ctx: &SideloadCtx,
    app_name: &str,
    delete_files: bool,
    inputs: RemovalInputs,
) -> UninstallResult {
    send_status(ctx, app_name, "uninstalling");

    let games: Vec<Json> = match library_store(ctx).ok().and_then(|s| s.get("games")) {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    };
    let info = games
        .iter()
        .find(|g| text_of(g, "app_name") == Some(app_name));
    let title = info.and_then(|g| text_of(g, "title")).map(str::to_string);
    let executable = info.and_then(executable_of).map(str::to_string);

    // The prefix is removed elsewhere, through the guarded path; the only delete here is the game's own folder, and only when
    // the user asked for the files to go.
    if let (true, Some(executable)) = (delete_files, executable.as_deref()) {
        let request = Request {
            targets: vec![Target {
                id: "folder".to_string(),
                path: js_dirname(executable),
                kind: TargetKind::SideloadFolder,
                trust_root: None,
                executable: Path::new(executable)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()),
            }],
            known_installs: joined_known(&inputs.known_installs, &games, app_name),
            self_key: Some(format!("sideload:{app_name}")),
            protected_roots: protected_roots(ctx, &inputs.protected_roots),
        };
        let other_title = |blocking: Option<&Blocking>| -> Option<String> {
            blocking
                .and_then(|b| b.other_key.as_deref())
                .and_then(|key| inputs.known_titles.get(key))
                .cloned()
        };

        // Checked BEFORE the library entry is touched: a refusal leaves the entry and the files alone.
        let check = checked(ctx, &request).await;
        if check.overall != Tri::Yes {
            let blocking = check.first_blocking();
            let reason = blocking.map_or("bad-reply", |b| b.reason.as_str());
            push_refusal(
                ctx,
                "refused",
                reason,
                title.as_deref(),
                app_name,
                other_title(blocking).as_deref(),
            );
            return UninstallResult::refused(reason);
        }

        // `guardedRemoveTree`: check again, then delete only on an overall `yes`.
        let second = checked(ctx, &request).await;
        if second.overall != Tri::Yes {
            let blocking = second.first_blocking();
            let reason = blocking.map_or("bad-reply", |b| b.reason.as_str());
            push_refusal(
                ctx,
                "refused",
                reason,
                title.as_deref(),
                app_name,
                other_title(blocking).as_deref(),
            );
            return UninstallResult::refused(reason);
        }
        let (outcome, reply) = removed(ctx, &request).await;
        if outcome != Outcome::Removed {
            let blocking = reply.first_blocking();
            let reason = blocking.map_or("bad-reply", |b| b.reason.as_str());
            let other = other_title(blocking);
            if outcome == Outcome::Refused {
                // The verdict changed between the two calls and nothing was deleted: a refusal, not a failure.
                push_refusal(
                    ctx,
                    "refused",
                    reason,
                    title.as_deref(),
                    app_name,
                    other.as_deref(),
                );
                return UninstallResult::refused(reason);
            }
            // The delete ran or its effect is unconfirmed: keep the library entry so a retry works.
            push_refusal(
                ctx,
                "failed",
                reason,
                title.as_deref(),
                app_name,
                other.as_deref(),
            );
            return UninstallResult::failed(reason);
        }
    }

    // The bookkeeping runs while the entry is still in `games` (92.3-13): the shortcut ports read the game's title from it, and
    // the TypeScript ran them after the entry left, so they were told the empty sentinel and removed nothing. It never turns a
    // good uninstall into a failure: a failure is a warning, logged after the uninstall's own lines.
    let mut warnings: Vec<String> = Vec::new();
    if let Err(error) = ctx.ports().remove_recent(app_name).await {
        warnings.push(format!(
            "removing {app_name} from recent games failed: Error: {error}"
        ));
    }
    if let Err(error) = ctx.ports().remove_shortcuts(app_name).await {
        warnings.push(format!(
            "removing the shortcuts of {app_name} failed: Error: {error}"
        ));
    }
    if let Err(error) = ctx.ports().remove_steam_shortcut(app_name).await {
        warnings.push(format!(
            "removing {app_name} from Steam failed: Error: {error}"
        ));
    }

    // The entry goes from `games` (92.3 WR-04). The list is re-read under the library lock right before the write: the snapshot
    // above is seconds old by now (the checks, the delete and the bookkeeping all crossed the shell), and filtering it would
    // write over a game `add_new_app` stored meanwhile. A store that cannot be opened or written is a failed uninstall, not
    // `done`: the entry stays, so a retry works.
    if drop_entry(ctx, app_name).is_err() {
        ctx.log(Prefix::Backend, Level::Warning, LIBRARY_WRITE_FAILED_LINE);
        push_refusal(ctx, "failed", "bad-reply", title.as_deref(), app_name, None);
        for warning in warnings {
            ctx.log(Prefix::Backend, Level::Warning, &warning);
        }
        return UninstallResult::failed("bad-reply");
    }

    if let Some(ui) = ctx.ui() {
        let body = ctx.launch.engine.i18n.t_unescaped(
            "notify.uninstalled",
            "Uninstalled",
            &Map::<String, Value>::new(),
        );
        ui.notify(title.as_deref().unwrap_or_default(), &body);
    }

    send_status(ctx, app_name, "done");
    ctx.log(Prefix::Backend, Level::Info, "finished uninstalling");
    for warning in warnings {
        ctx.log(Prefix::Backend, Level::Warning, &warning);
    }
    UninstallResult::done()
}
