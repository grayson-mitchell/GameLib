//! The bottle leg of "Remove all Steam installs" (96.3-12, STM-04; quick 261230-l5r): removes the installs of one
//! title that lie in CrossOver bottles, the shared `GameLibSteam` bottle and the title's own per-game bridge bottle,
//! and only those the user was shown and confirmed. It never removes the Steam library's install: the shell removes
//! that one last, the way Uninstall does, through Steam where it can.
//!
//! **Why a list.** The caller sends the installs the confirmation named, as `copies`: a source (`bottle` or
//! `bridge`), the folder, and, when the whole bottle goes with it, what the confirmation showed the bottle to hold. A removal cannot be taken back, so what is
//! deleted can never be more than what was shown. The list only narrows: every check below still decides, and no
//! path or bottle name from it reaches a remover.
//!
//! The flow:
//!
//! 1. a non-numeric `appName` answers `{ removed: 0, refused: 0, error: 'invalid appId' }` and calls nothing;
//! 2. the installs are enumerated (`steampoll_acf_enumerate_copies`). An enumeration that fails or is no list
//!    answers `error: 'sweep failed'` with nothing removed: there is nothing to compare the list with;
//! 3. each enumerated install, in the order enumerated, is removed on its own and never stops the others:
//!    - one whose source is not listed is not touched and not counted;
//!    - one that is not at the listed path is refused with no call;
//!    - one whose source root the caller could not resolve (a `null` root) is refused with no call;
//!    - the safety pre-check: its state is read (`steampoll_acf_read_state`) and, for an installed one, the folder
//!      is held to the listed one, placed as `<steamapps>/common/<one folder>` and asked of `safety_check_removal`
//!      over the caller's known installs, protected roots and this game's own key;
//!    - the removal (`steampoll_acf_remove_copy`, which owns the deletion and its own guards): `removed` counts
//!      removed, `absent` counts neither, `refused` or an unreachable op counts refused;
//!    - for an entry with `bottleContents`, the bottle is scanned before the removal (one that holds more refuses
//!      the entry with nothing gone, and answers `contentsChanged: true`) and again after it. This app's own
//!      per-game bottle is then removed through the engine's guarded op (`engine_bottle_remove_bridge`, the removal
//!      facts only, never a bottle name). A bottle that is still there afterwards makes the entry count refused,
//!      not removed; one kept because the second scan found more also answers `bottleChanged: true`;
//! 4. with `nativeFollows` there is no closing observation, because the removal that follows settles the entry.
//!    Without it there is one (`steamlib_uninstall_observe`), with the source of the last install whose files went,
//!    else the first listed one: the notice names that source, and only a `bottle` or `bridge` source clears the
//!    forced-Windows flag. An observation that fails answers the counts so far with `error: 'sweep failed'`.
//!
//! So `refused` above zero means that something that was listed is still there. A listed bottle that stayed also
//! answers `bottleLeft: true`: that entry's files are gone, and no later list can name the bottle.
//!
//! The facts only the shell holds (the poll roots, other stores' known installs, the protected roots and names,
//! whether the bridge decides the install state) arrive as the op's arguments, decoded strictly. Rust never reads
//! another store's installs; a `null` known-installs list stays unknown and the safety check refuses on it.
//!
//! Deliberate differences from the TypeScript this ports (`removeAllSteamInstallCopies`), all on the side that
//! deletes less: the native install is not removed here; only listed installs are; a failed enumeration is a
//! failure, not "no installs"; a bottle that stays counts refused; a removal reply that is not `removed`, `absent`
//! or `refused` counts refused; and a sweep takes the app's uninstall flight, so it never runs beside a bridge
//! uninstall of the same app (the second answers `steambridge_uninstall:busy`).
//!
//! Secret hygiene (T-28-04): one log line per outcome, naming the app id (digits only) and a word. Nothing here
//! logs an argument, a path or a record.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use gamelib_steaminstall::bridge_contents::{scan_bridge_bottle, BottleContents};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::delete::{copy_install_root, is_numeric_app_id};
use gamelib_steampoll::acf_state::{copy_confirmed_gone, AcfSource, PollRoots};

use crate::flight::{single_flight, FlightKind};
use crate::install::flow::{log_word, removal_request, REMOVE_BRIDGE_OP};
use crate::install::{self, InstallCtx, RemovalFacts, REMOVAL_PATH_MAX};
use crate::ops::{utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::BridgeCtx;

use super::uninstall::ObserveFacts;
use super::MaintenanceCtx;

/// `steambridge_remove_all_copies`'s channel name.
pub const REMOVE_ALL_COPIES_OP: &str = "steambridge_remove_all_copies";

/// The `error` word of a sweep that could not read the installs, or whose closing observe failed (the
/// TypeScript's own).
pub const SWEEP_FAILED: &str = "sweep failed";

/// The `error` word of an `appName` that is not a numeric app id (the TypeScript's own).
pub const INVALID_APP_ID: &str = "invalid appId";

/// The most installs a sweep is sent: one in the shared bottle and one in the bridge bottle.
const COPIES_MAX: usize = 2;

/// Where a listed install lies. The Steam library is no member: its install is never removed here.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListedSource {
    Bottle,
    Bridge,
}

impl ListedSource {
    /// The source's word on the poll ops.
    fn word(self) -> &'static str {
        match self {
            ListedSource::Bottle => "bottle",
            ListedSource::Bridge => "bridge",
        }
    }
}

/// One install the confirmation listed. No `Debug` (T-28-04): the path holds the user's name.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListedCopy {
    pub source: ListedSource,
    /// The folder as the confirmation named it: an install found anywhere else is refused.
    pub install_path: String,
    /// Set when the whole per-game bottle goes too: what the confirmation showed it to hold, which the bottle is
    /// held to (quick 261231-cdj). `None` keeps the bottle. Only for `bridge`. Required, `null` included.
    #[serde(deserialize_with = "Option::deserialize")]
    pub bottle_contents: Option<BottleContents>,
}

/// `steambridge_remove_all_copies`'s one argument object. The bottle is not an argument: the engine derives the
/// per-game bottle from the app id. `removal` is the guard facts the safety pre-check and the engine removal both
/// read; `observe` holds the poll roots every install's ops use and the closing observe's `bridgeAuthoritative`.
///
/// The `Debug` derive is deliberately absent (T-28-04): the facts hold paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveAllCopiesArgs {
    pub app_name: String,
    /// The removal's guard facts, as the bridge uninstall takes them.
    pub removal: RemovalFacts,
    /// The poll roots (`steamRoot` and the two optional steamapps roots) and `bridgeAuthoritative`.
    pub observe: ObserveFacts,
    /// The installs the user confirmed: one or two, no source twice.
    pub copies: Vec<ListedCopy>,
    /// A native install is removed after this sweep and settles the entry.
    pub native_follows: bool,
}

impl RemoveAllCopiesArgs {
    /// The app name within [`ID_MAX`] (UTF-16 code units, as zod counts), the removal facts within their bounds,
    /// the roots an object, and a list of one or two installs with no source twice, a bounded path each and a
    /// bottle only on `bridge`.
    pub fn within_bounds(&self) -> bool {
        let listed = (1..=COPIES_MAX).contains(&self.copies.len())
            && self.copies.iter().enumerate().all(|(at, copy)| {
                !copy.install_path.is_empty()
                    && utf16_len(&copy.install_path) <= REMOVAL_PATH_MAX
                    && copy.bottle_contents.as_ref().is_none_or(|report| {
                        copy.source == ListedSource::Bridge && report.within_bounds()
                    })
                    && self.copies[..at].iter().all(|o| o.source != copy.source)
            });
        utf16_len(&self.app_name) <= ID_MAX
            && self.removal.within_bounds()
            && self.observe.roots.is_object()
            && listed
    }
}

/// `steambridge_remove_all_copies` over the installed install and maintenance contexts (`NOT_READY` while either is
/// missing, before the shell's boot).
pub fn remove_all_copies_op(
    _bridge: &BridgeCtx,
    args: &RemoveAllCopiesArgs,
) -> Result<Value, String> {
    let ictx = install::current().ok_or_else(|| NOT_READY.to_string())?;
    let mctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    remove_all_copies(&ictx, &mctx, args)
}

/// The sweep over explicit contexts (a test's own).
pub fn remove_all_copies(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
) -> Result<Value, String> {
    if !args.within_bounds() {
        return Err(format!("{REMOVE_ALL_COPIES_OP}:bad-args"));
    }
    if ictx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if !is_numeric_app_id(&args.app_name) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: rejected a non-numeric appName");
        return Ok(tally(0, 0, Some(INVALID_APP_ID)));
    }
    single_flight(FlightKind::Uninstall, &args.app_name, || {
        Ok(sweep(ictx, mctx, args))
    })
}

/// `{ removed, refused, error? }`.
fn tally(removed: u32, refused: u32, error: Option<&str>) -> Value {
    let mut out = json!({ "removed": removed, "refused": refused });
    if let Some(error) = error {
        out["error"] = json!(error);
    }
    out
}

/// What one listed install's removal came to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Removed,
    /// The install's files went and the bottle listed with it could not be removed.
    BottleLeft,
    /// The install's files went and the bottle was kept: it holds more than was shown.
    BottleChanged,
    Absent,
    Refused,
    /// The bottle holds more than was shown, so nothing of the entry was touched.
    ContentsChanged,
    /// A delete failed part-way: some of the files are gone.
    PartlyRemoved,
}

/// The sweep, once the flight is led. Never fails: a failure is a count or the `sweep failed` word.
fn sweep(ictx: &InstallCtx, mctx: &MaintenanceCtx, args: &RemoveAllCopiesArgs) -> Value {
    let app = args.app_name.as_str();
    let Some(found) = enumerate(ictx, args) else {
        log::warn!("{REMOVE_ALL_COPIES_OP}: the installs of {app} could not be enumerated");
        return tally(0, 0, Some(SWEEP_FAILED));
    };
    let (mut removed, mut refused) = (0u32, 0u32);
    let mut last_gone = None;
    let (mut bottle_left, mut bottle_changed, mut contents_changed) = (false, false, false);
    for install in found {
        let Some(listed) = args
            .copies
            .iter()
            .find(|copy| copy.source.word() == install.source)
        else {
            continue;
        };
        if install.install_path.as_deref() != Some(listed.install_path.as_str()) {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: {app} {} install is not where it was listed, refused",
                listed.source.word()
            );
            refused += 1;
            continue;
        }
        let outcome = remove_copy(ictx, mctx, args, listed);
        match outcome {
            Outcome::Removed => removed += 1,
            Outcome::BottleLeft => {
                refused += 1;
                bottle_left = true;
            }
            Outcome::BottleChanged => {
                refused += 1;
                (bottle_left, bottle_changed) = (true, true);
            }
            Outcome::ContentsChanged => {
                refused += 1;
                contents_changed = true;
            }
            Outcome::Refused | Outcome::PartlyRemoved => refused += 1,
            Outcome::Absent => {}
        }
        if matches!(
            outcome,
            Outcome::Removed | Outcome::BottleLeft | Outcome::BottleChanged
        ) {
            last_gone = Some(listed.source);
        }
    }
    let observed = match last_gone.or_else(|| args.copies.first().map(|copy| copy.source)) {
        Some(source) if !args.native_follows => mctx.library.uninstall_observe(
            app,
            source.word(),
            &args.observe.roots,
            args.observe.bridge_authoritative,
        ),
        _ => Ok(()),
    };
    let mut out = match observed {
        Ok(()) => {
            log::info!("{REMOVE_ALL_COPIES_OP}: {app} swept, removed {removed}, refused {refused}");
            tally(removed, refused, None)
        }
        Err(_) => {
            log::warn!("{REMOVE_ALL_COPIES_OP}: the observation failed for {app}");
            tally(removed, refused, Some(SWEEP_FAILED))
        }
    };
    for (member, said) in [
        ("bottleLeft", bottle_left),
        ("bottleChanged", bottle_changed),
        ("contentsChanged", contents_changed),
    ] {
        if said {
            out[member] = json!(true);
        }
    }
    out
}

/// The `{ roots, appId }` of the enumeration.
fn enumerate_args(args: &RemoveAllCopiesArgs) -> Value {
    json!({ "roots": args.observe.roots, "appId": args.app_name })
}

/// The `{ roots, appId, source }` of the per-copy ops.
fn copy_args(args: &RemoveAllCopiesArgs, source: &str) -> Value {
    json!({ "roots": args.observe.roots, "appId": args.app_name, "source": source })
}

/// One enumerated install: its source word and where it is.
struct Found {
    source: String,
    install_path: Option<String>,
}

/// Every install the app has, in the order enumerated. `None` when the enumeration failed or answered no list.
fn enumerate(ictx: &InstallCtx, args: &RemoveAllCopiesArgs) -> Option<Vec<Found>> {
    let reply = ictx
        .poll
        .op("steampoll_acf_enumerate_copies", enumerate_args(args))
        .ok()?;
    let text =
        |copy: &Value, member: &str| copy.get(member).and_then(Value::as_str).map(str::to_string);
    Some(
        reply
            .as_array()?
            .iter()
            .filter_map(|copy| {
                Some(Found {
                    source: text(copy, "source")?,
                    install_path: text(copy, "installPath"),
                })
            })
            .collect(),
    )
}

/// Whether the caller resolved the steamapps root `source` reads from. An install whose root is `null` or absent
/// is one the TypeScript threw on (`getBottleSteamappsRoot`, `getBridgeBottleSteamappsRoot`).
fn root_resolved(args: &RemoveAllCopiesArgs, source: ListedSource) -> bool {
    let member = match source {
        ListedSource::Bottle => "bottleSteamappsRoot",
        ListedSource::Bridge => "bridgeSteamappsRoot",
    };
    args.observe
        .roots
        .get(member)
        .and_then(Value::as_str)
        .is_some_and(|root| !root.is_empty())
}

/// Why the game stayed when only the game was to be removed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameStays {
    /// The caller's own check said no, in its own word.
    Gate(&'static str),
    /// The manifest, the safety check or the remover did not clear the folder.
    Unverified,
    /// The manifest says that a download or an update is not finished.
    Unfinished,
    /// A delete failed part-way: some of the game's files are gone.
    PartlyRemoved,
}

/// How the game went.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameGone {
    Removed,
    /// The manifest file is not there: nothing to remove.
    Absent,
}

/// Removes the game in the app's bridge bottle and leaves the bottle and everything else in it (quick 261231-cdj),
/// for an uninstall that keeps the bottle and for an install dead end over a bottle that holds more. It is the
/// sweep's [`remove_copy`] over one entry with no bottle, so the path-changed test, the safety check, the
/// shared-folder rule and the remover's own guards all apply. `roots` are the poll roots; `gate` is asked with the
/// game's folder before anything is removed. A manifest that is neither installed nor really gone is not removed.
pub(crate) fn remove_only_the_game(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    app: &str,
    removal: &RemovalFacts,
    roots: &Value,
    gate: impl FnOnce(&Path) -> Result<(), &'static str>,
) -> Result<GameGone, GameStays> {
    let args = RemoveAllCopiesArgs {
        app_name: app.to_string(),
        removal: removal.clone(),
        observe: ObserveFacts {
            roots: roots.clone(),
            bridge_authoritative: false,
        },
        copies: Vec::new(),
        native_follows: true,
    };
    // Without the bridge root a read would find no manifest, which is not the same as no game.
    if !root_resolved(&args, ListedSource::Bridge) {
        return Err(GameStays::Unverified);
    }
    let acf = ictx
        .poll
        .op(
            "steampoll_acf_read_state",
            copy_args(&args, ListedSource::Bridge.word()),
        )
        .map_err(|_| GameStays::Unverified)?;
    // `absent` also stands for a manifest that does not parse, so it counts only when the file is not there.
    let gone = || {
        let roots: PollRoots =
            serde_json::from_value(roots.clone()).map_err(|_| GameStays::Unverified)?;
        if copy_confirmed_gone(&roots, app, AcfSource::Bridge, None) {
            Ok(GameGone::Absent)
        } else {
            Err(GameStays::Unverified)
        }
    };
    match acf.get("state").and_then(Value::as_str) {
        Some("absent") => return gone(),
        Some("installed") => {}
        // A state that is a number was read from a sound manifest.
        Some("downloading") if acf.get("stateFlags").is_some_and(Value::is_u64) => {
            return Err(GameStays::Unfinished)
        }
        _ => return Err(GameStays::Unverified),
    }
    let install_path = acf
        .get("installPath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .ok_or(GameStays::Unverified)?;
    gate(Path::new(install_path)).map_err(GameStays::Gate)?;
    let listed = ListedCopy {
        source: ListedSource::Bridge,
        install_path: install_path.to_string(),
        bottle_contents: None,
    };
    match remove_copy(ictx, mctx, &args, &listed) {
        Outcome::Removed => Ok(GameGone::Removed),
        Outcome::Absent => gone(),
        Outcome::PartlyRemoved => Err(GameStays::PartlyRemoved),
        Outcome::Refused
        | Outcome::ContentsChanged
        | Outcome::BottleLeft
        | Outcome::BottleChanged => Err(GameStays::Unverified),
    }
}

/// `removeSteamInstallCopy` for one listed install: the safety pre-check, the removal, and the per-game bottle
/// when the entry says it goes.
fn remove_copy(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
    listed: &ListedCopy,
) -> Outcome {
    let app = args.app_name.as_str();
    let source = listed.source.word();
    if !root_resolved(args, listed.source) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: {app} has no root for the {source} copy, refused");
        return Outcome::Refused;
    }
    if let Some(reason) = refuse_unsafe_copy(ictx, mctx, args, listed) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: {app} {source} copy refused ({reason})");
        return Outcome::Refused;
    }
    // A bottle that holds more than was shown refuses its entry before any file goes.
    let shown = listed.bottle_contents.as_ref();
    let holds_more =
        |shown: &BottleContents| !shown.allows_deleting(&scan_bridge_bottle(&ictx.user_home, app));
    if shown.is_some_and(holds_more) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: {app} {source} copy refused (contents-changed)");
        return Outcome::ContentsChanged;
    }
    let Ok(reply) = ictx
        .poll
        .op("steampoll_acf_remove_copy", copy_args(args, source))
    else {
        log::warn!(
            "{REMOVE_ALL_COPIES_OP}: {app} {source} copy could not reach the remover, refused"
        );
        return Outcome::Refused;
    };
    match reply.get("status").and_then(Value::as_str) {
        Some("absent") => return Outcome::Absent,
        Some("refused") => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: {app} {source} copy refused by the remover ({})",
                log_word(&reply, "reason")
            );
            return if reply.get("deleteFailed") == Some(&json!(true)) {
                Outcome::PartlyRemoved
            } else {
                Outcome::Refused
            };
        }
        Some("removed") => {}
        _ => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: {app} {source} copy answered nothing readable, refused"
            );
            return Outcome::Refused;
        }
    }
    log::info!("{REMOVE_ALL_COPIES_OP}: {app} {source} copy removed");
    let Some(shown) = shown else {
        return Outcome::Removed;
    };
    // The caller-side bottle step: the remover returns only the per-game candidate, and none after a manifest-only
    // removal. A name that is not this app's own `GameLibSteamBridge-<appId>` is never removed.
    let candidate = reply
        .get("bridgeBottle")
        .and_then(Value::as_str)
        .filter(|_| reply.get("manifestOnly") != Some(&json!(true)));
    let own = candidate.is_some() && candidate == bridge_bottle_name_for(app).as_deref();
    // Looked at again right before the bottle goes: it may have changed while the game's files went. The manifest
    // is gone by now, which the scan reads as no own folder, so an unchanged bottle still matches.
    if holds_more(shown) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: the bottle of {app} is kept (contents-changed)");
        Outcome::BottleChanged
    } else if own && remove_bridge_bottle(ictx, args) {
        Outcome::Removed
    } else {
        log::warn!("{REMOVE_ALL_COPIES_OP}: the listed bottle of {app} is still there");
        Outcome::BottleLeft
    }
}

/// `refuseUnsafeCopy`: `Some(reason)` when the copy must not be removed. A copy that is absent, mid-download or
/// unreadable is left to the remover to report; an installed copy that is no longer where it was listed is refused
/// `path-changed`, and one this cannot place `canonicalize-failed`.
fn refuse_unsafe_copy(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
    listed: &ListedCopy,
) -> Option<String> {
    let source = listed.source.word();
    let acf = match ictx
        .poll
        .op("steampoll_acf_read_state", copy_args(args, source))
    {
        Ok(acf) => acf,
        Err(_) => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the {source} manifests of {} could not be read, state unknown",
                args.app_name
            );
            return None;
        }
    };
    if acf.get("state").and_then(Value::as_str) != Some("installed") {
        return None;
    }
    let install_path = acf
        .get("installPath")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !install_path.is_empty() && install_path != listed.install_path {
        return Some("path-changed".to_string());
    }
    let Some((root, common_root)) = copy_install_root(install_path) else {
        return Some("canonicalize-failed".to_string());
    };
    let request = safety_request(ictx, args, &root, &common_root);
    check_removal(mctx, request).err()
}

/// The protected roots of a request: the caller's list, then any of `<home>`, `Desktop`, `Documents`, `Downloads`
/// and `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated.
fn protected_roots(ictx: &InstallCtx, given: &[String]) -> Vec<String> {
    let home = ictx.user_home.to_string_lossy().into_owned();
    let floor = std::iter::once(home).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| ictx.user_home.join(name).to_string_lossy().into_owned()),
    );
    let mut roots: Vec<String> = Vec::new();
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// `steamSafetyRequest` for one copy: the known installs without this game's own entry (`null` when the caller
/// could not read them, which the guard answers `unknown` and refuses), this game's key and the protected roots.
fn safety_request(
    ictx: &InstallCtx,
    args: &RemoveAllCopiesArgs,
    root: &str,
    common_root: &str,
) -> Value {
    let self_key = &args.removal.self_key;
    let known = match args.removal.known_installs.as_ref() {
        Some(Value::Array(installs)) => Value::Array(
            installs
                .iter()
                .filter(|k| k.get("key").and_then(Value::as_str) != Some(self_key.as_str()))
                .cloned()
                .collect(),
        ),
        _ => Value::Null,
    };
    json!({
        "targets": [{
            "id": "copy",
            "path": root,
            "kind": "game-install",
            "trustRoot": common_root,
        }],
        "knownInstalls": known,
        "selfKey": self_key,
        "protectedRoots": protected_roots(ictx, &args.removal.protected_roots),
    })
}

/// `checkRemoval`: `Ok(())` for an overall `yes`; `Err(reason)` is the first blocking item's reason, or
/// `rust-invoke-failed` for an unreachable guard and `bad-reply` for a reply that does not answer the one target.
fn check_removal(mctx: &MaintenanceCtx, request: Value) -> Result<(), String> {
    let Ok(reply) = mctx.safety.op("safety_check_removal", request) else {
        return Err("rust-invoke-failed".to_string());
    };
    let items = reply.get("items").and_then(Value::as_array);
    let answers = items.is_some_and(|items| {
        items.len() == 1 && items[0].get("id").and_then(Value::as_str) == Some("copy")
    });
    let overall = reply.get("overall").and_then(Value::as_str);
    if !answers || !matches!(overall, Some("yes" | "no" | "unknown")) {
        return Err("bad-reply".to_string());
    }
    if overall == Some("yes") {
        return Ok(());
    }
    Err(items
        .and_then(|items| {
            items
                .iter()
                .find(|i| i.get("verdict").and_then(Value::as_str) != Some("yes"))
        })
        .and_then(|item| item.get("reason").and_then(Value::as_str))
        .filter(|r| {
            !r.is_empty() && r.len() <= 40 && r.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        })
        .unwrap_or("bad-reply")
        .to_string())
}

/// Removes this app's own per-game bridge bottle through the engine's guarded op and says whether it is gone. The
/// request carries the app id and the caller's guard facts only; the engine derives the bottle and runs its guard,
/// so the shared bottle cannot be addressed. A refusal or a failure is one warning and the bottle stays.
fn remove_bridge_bottle(ictx: &InstallCtx, args: &RemoveAllCopiesArgs) -> bool {
    let app = args.app_name.as_str();
    match ictx
        .engine
        .op(REMOVE_BRIDGE_OP, removal_request(app, &args.removal))
    {
        Ok(reply) => match reply.get("outcome").and_then(Value::as_str) {
            Some("removed" | "absent") => return true,
            Some(outcome @ ("refused" | "invalid" | "failed" | "error")) => log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place ({outcome}, {})",
                log_word(&reply, "reason")
            ),
            _ => log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place (unreadable answer)"
            ),
        },
        Err(_) => log::warn!(
            "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place (the engine was unreachable)"
        ),
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::test_fakes::MFake;
    use super::*;
    use crate::install::ports::InstallPollOps;
    use crate::install::test_fakes::{
        bridge_ctx, bridge_steamapps, home_with_game, DiskPoll, Fake,
    };
    use crate::ports::BridgeEngine;
    use gamelib_steaminstall::ports::SafetyOps;
    use std::collections::{BTreeMap, VecDeque};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const HOME: &str = "/gamelib-steambridge-test-home";

    fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One scripted world for the three ports the sweep reaches by name: the steampoll ops, the engine and the
    /// safety guard. Every call is logged as `(channel, arguments)` in order across the three.
    struct Rig {
        calls: Mutex<Vec<(String, Value)>>,
        enumerate: Mutex<Result<Value, String>>,
        state: Mutex<BTreeMap<String, Result<Value, String>>>,
        remove: Mutex<BTreeMap<String, Result<Value, String>>>,
        safety: Mutex<VecDeque<Result<Value, String>>>,
        engine: Mutex<Result<Value, String>>,
        /// A `drive_c` that gains a folder while the bridge install's files are removed.
        on_remove: Mutex<Option<std::path::PathBuf>>,
    }

    fn installed(path: &str) -> Value {
        json!({ "state": "installed", "stateFlags": 4, "installPath": path })
    }

    fn removed(bridge_bottle: Value, manifest_only: bool) -> Value {
        json!({
            "status": "removed", "manifestOnly": manifest_only, "bridgeBottle": bridge_bottle
        })
    }

    /// Where the world's install of `source` lies.
    fn folder(source: &str) -> String {
        format!("/{source}/steamapps/common/Hoard")
    }

    /// One listed install, as the confirmation named it.
    fn listed(source: &str, with_bottle: bool) -> Value {
        // An entry whose bottle goes carries what the box showed it to hold; here, nothing beyond the game.
        let report = with_bottle.then(BottleContents::nothing);
        json!({ "source": source, "installPath": folder(source), "bottleContents": report })
    }

    fn yes() -> Value {
        json!({
            "overall": "yes",
            "items": [{ "id": "copy", "verdict": "yes", "reason": "ok" }]
        })
    }

    impl Rig {
        /// A world with the three sources enumerated, every install under its own `common/Hoard`, every
        /// safety check `yes` and every removal `removed` (the bridge one naming its own bottle).
        fn new(app: &str) -> Arc<Rig> {
            let rig = Rig {
                calls: Mutex::new(Vec::new()),
                enumerate: Mutex::new(Ok(json!([
                    { "source": "native", "installPath": folder("native") },
                    { "source": "bottle", "installPath": folder("bottle") },
                    { "source": "bridge", "installPath": folder("bridge") }
                ]))),
                state: Mutex::new(BTreeMap::new()),
                remove: Mutex::new(BTreeMap::new()),
                safety: Mutex::new(VecDeque::new()),
                engine: Mutex::new(Ok(json!({ "outcome": "removed" }))),
                on_remove: Mutex::new(None),
            };
            for source in ["native", "bottle", "bridge"] {
                locked(&rig.state).insert(source.to_string(), Ok(installed(&folder(source))));
                let bottle = if source == "bridge" {
                    json!(format!("GameLibSteamBridge-{app}"))
                } else {
                    Value::Null
                };
                locked(&rig.remove).insert(source.to_string(), Ok(removed(bottle, false)));
            }
            Arc::new(rig)
        }

        fn names(&self) -> Vec<String> {
            locked(&self.calls).iter().map(|(c, _)| c.clone()).collect()
        }

        fn calls_of(&self, channel: &str) -> Vec<Value> {
            locked(&self.calls)
                .iter()
                .filter(|(c, _)| c == channel)
                .map(|(_, a)| a.clone())
                .collect()
        }
    }

    impl InstallPollOps for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args.clone()));
            let source = args["source"].as_str().unwrap_or_default().to_string();
            match op {
                "steampoll_acf_enumerate_copies" => locked(&self.enumerate).clone(),
                "steampoll_acf_read_state" => locked(&self.state)
                    .get(&source)
                    .cloned()
                    .unwrap_or_else(|| Err("unscripted".to_string())),
                "steampoll_acf_remove_copy" => {
                    if source == "bridge" {
                        if let Some(drive_c) = locked(&self.on_remove).as_ref() {
                            add_folder(drive_c, "Arrived");
                        }
                    }
                    locked(&self.remove)
                        .get(&source)
                        .cloned()
                        .unwrap_or_else(|| Err("unscripted".to_string()))
                }
                _ => Err("unscripted".to_string()),
            }
        }
    }

    impl BridgeEngine for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args));
            locked(&self.engine).clone()
        }
    }

    impl SafetyOps for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args));
            locked(&self.safety)
                .pop_front()
                .unwrap_or_else(|| Ok(yes()))
        }
    }

    fn call(app: &str) -> Value {
        json!({
            "appName": app,
            "removal": {
                "knownInstalls": [
                    { "key": "gog:x", "path": "/Games/X" },
                    { "key": format!("steam:{app}"), "path": "/steam/steamapps/common/Hoard" }
                ],
                "selfKey": format!("steam:{app}"),
                "protectedRoots": ["/protected"],
                "protectedNames": ["GameLib"]
            },
            "observe": {
                "roots": {
                    "steamRoot": "/native",
                    "bottleSteamappsRoot": "/bottle/steamapps",
                    "bridgeSteamappsRoot": "/bridge/steamapps"
                },
                "bridgeAuthoritative": false
            },
            "copies": [listed("bottle", false), listed("bridge", true)],
            "nativeFollows": false
        })
    }

    fn args(v: Value) -> RemoveAllCopiesArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    /// Every world sweeps an app of its own: the flight table is process-wide and the tests run side by side.
    static NEXT_APP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(910_000);

    struct World {
        app: String,
        rig: Arc<Rig>,
        m: Arc<MFake>,
        ictx: InstallCtx,
        mctx: MaintenanceCtx,
    }

    impl World {
        fn new() -> World {
            let app = NEXT_APP.fetch_add(1, Ordering::SeqCst).to_string();
            let rig = Rig::new(&app);
            let fake = Fake::new();
            let m = MFake::new();
            let mut ictx = fake.ctx("darwin");
            ictx.poll = rig.clone();
            ictx.engine = rig.clone();
            let mut mctx = m.ctx();
            mctx.safety = rig.clone();
            World {
                app,
                rig,
                m,
                ictx,
                mctx,
            }
        }

        fn run(&self, payload: Value) -> Result<Value, String> {
            remove_all_copies(&self.ictx, &self.mctx, &args(payload))
        }

        /// The payload for this world's app.
        fn call(&self) -> Value {
            call(&self.app)
        }

        fn sweep(&self) -> Value {
            self.run(self.call()).expect("the sweep answered")
        }
    }

    fn counts(answer: &Value) -> (u64, u64) {
        (
            answer["removed"].as_u64().unwrap(),
            answer["refused"].as_u64().unwrap(),
        )
    }

    /// The sources of the calls on `channel`, in order.
    fn sources_of(w: &World, channel: &str) -> Vec<Value> {
        w.rig
            .calls_of(channel)
            .iter()
            .map(|a| a["source"].clone())
            .collect()
    }

    /// The sources of the closing observations made.
    fn observed(w: &World) -> Vec<String> {
        locked(&w.m.observes)
            .iter()
            .map(|(_, source, _, _)| source.clone())
            .collect()
    }

    #[test]
    fn a_sweep_removes_the_listed_installs_in_enumeration_order_then_observes_once() {
        let w = World::new();
        let out = w.sweep();
        assert_eq!(out, json!({ "removed": 2, "refused": 0 }));
        assert_eq!(
            w.rig.names(),
            [
                "steampoll_acf_enumerate_copies",
                "steampoll_acf_read_state",
                "safety_check_removal",
                "steampoll_acf_remove_copy",
                "steampoll_acf_read_state",
                "safety_check_removal",
                "steampoll_acf_remove_copy",
                "engine_bottle_remove_bridge",
            ]
        );
        assert_eq!(
            locked(&w.m.observes).clone(),
            vec![(
                w.app.clone(),
                "bridge".to_string(),
                w.call()["observe"]["roots"].clone(),
                false
            )]
        );
    }

    #[test]
    fn every_per_copy_call_carries_the_roots_the_app_and_the_copys_own_source() {
        let w = World::new();
        w.sweep();
        let roots = w.call()["observe"]["roots"].clone();
        assert_eq!(
            w.rig.calls_of("steampoll_acf_enumerate_copies"),
            vec![json!({ "roots": roots, "appId": w.app })]
        );
        for channel in ["steampoll_acf_read_state", "steampoll_acf_remove_copy"] {
            for call in w.rig.calls_of(channel) {
                assert_eq!(call["roots"], roots);
                assert_eq!(call["appId"], json!(w.app));
            }
            assert_eq!(sources_of(&w, channel), [json!("bottle"), json!("bridge")]);
        }
    }

    /// A temp home holding the world's bridge bottle with a file under each of `folders` in its `drive_c`.
    fn bottle_home(w: &mut World, folders: &[&str]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
            home.path(),
            &format!("GameLibSteamBridge-{}", w.app),
        )
        .join("drive_c");
        std::fs::create_dir_all(&drive_c).unwrap();
        for folder in folders {
            add_folder(&drive_c, folder);
        }
        w.ictx.user_home = home.path().to_path_buf();
        home
    }

    fn add_folder(drive_c: &Path, folder: &str) {
        std::fs::create_dir_all(drive_c.join(folder)).unwrap();
        std::fs::write(drive_c.join(folder).join("a"), "x").unwrap();
    }

    /// quick 261231-cdj: a bottle that holds more than its entry listed refuses the entry before its files go.
    #[test]
    fn a_bottle_holding_more_than_listed_refuses_its_entry_before_any_file_goes() {
        let mut w = World::new();
        let _home = bottle_home(&mut w, &["Games"]);
        assert_eq!(
            w.sweep(),
            json!({ "removed": 1, "refused": 1, "contentsChanged": true })
        );
        assert_eq!(
            sources_of(&w, "steampoll_acf_remove_copy"),
            [json!("bottle")]
        );
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    /// The bottle is looked at again after the game's files went: one that changed meanwhile stays.
    #[test]
    fn a_bottle_that_changes_while_the_games_files_go_stays() {
        let mut w = World::new();
        let home = bottle_home(&mut w, &[]);
        let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
            home.path(),
            &format!("GameLibSteamBridge-{}", w.app),
        )
        .join("drive_c");
        *locked(&w.rig.on_remove) = Some(drive_c);
        // WR-04: kept for what it holds, which is not the same as a deletion that failed.
        assert_eq!(
            w.sweep(),
            json!({ "removed": 1, "refused": 1, "bottleLeft": true, "bottleChanged": true })
        );
        assert_eq!(
            sources_of(&w, "steampoll_acf_remove_copy"),
            [json!("bottle"), json!("bridge")]
        );
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    /// The enumeration of one bridge install; its manifest and its removal are the real ones on disk.
    struct OnDisk {
        install_path: String,
        disk: DiskPoll,
    }

    impl InstallPollOps for OnDisk {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            match op {
                "steampoll_acf_enumerate_copies" => Ok(json!([
                    { "source": "bridge", "installPath": self.install_path }
                ])),
                _ => self.disk.op(op, args),
            }
        }
    }

    /// IN-04: the second scan runs after the game and its manifest are really gone, and an unchanged bottle still
    /// matches what was listed.
    #[test]
    fn a_bottle_goes_after_its_real_game_and_manifest_went() {
        let mut w = World::new();
        let home = home_with_game(&w.app, &["Games"]);
        let steamapps = bridge_steamapps(home.path(), &w.app);
        let install_path = steamapps
            .join("common")
            .join("Hoard")
            .to_string_lossy()
            .into_owned();
        w.ictx.user_home = home.path().to_path_buf();
        w.ictx.poll = Arc::new(OnDisk {
            install_path: install_path.clone(),
            disk: DiskPoll::default(),
        });
        let mut payload = w.call();
        payload["observe"]["roots"]["bridgeSteamappsRoot"] = json!(steamapps);
        payload["copies"] = json!([{
            "source": "bridge",
            "installPath": install_path,
            "bottleContents": { "found": ["drive_c/Games"], "complete": true }
        }]);
        assert_eq!(
            w.run(payload).unwrap(),
            json!({ "removed": 1, "refused": 0 })
        );
        assert!(!steamapps.join("common/Hoard").exists());
        assert!(!steamapps
            .join(format!("appmanifest_{}.acf", w.app))
            .exists());
        assert_eq!(w.rig.calls_of("engine_bottle_remove_bridge").len(), 1);
    }

    /// An entry without a report never removes a bottle, whatever the remover names.
    #[test]
    fn an_entry_without_a_report_removes_the_files_and_no_bottle() {
        let mut w = World::new();
        let _home = bottle_home(&mut w, &["Games"]);
        let mut payload = w.call();
        payload["copies"] = json!([listed("bridge", false)]);
        assert_eq!(
            w.run(payload).unwrap(),
            json!({ "removed": 1, "refused": 0 })
        );
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    /// A report is only for the bridge entry, and stays within its bounds.
    #[test]
    fn a_report_on_another_source_or_over_its_bounds_is_bad_args() {
        let w = World::new();
        for (source, found) in [("bottle", 0), ("bridge", 51)] {
            let mut payload = w.call();
            let mut entry = listed(source, false);
            entry["bottleContents"] =
                json!({ "found": vec!["drive_c/A"; found], "complete": true });
            payload["copies"] = json!([entry]);
            assert_eq!(
                w.run(payload),
                Err("steambridge_remove_all_copies:bad-args".to_string()),
                "{source}"
            );
        }
        assert!(w.rig.names().is_empty());
    }

    #[test]
    fn an_install_that_was_not_listed_is_not_touched_and_not_counted() {
        for (only, with_bottle) in [("bottle", false), ("bridge", true)] {
            let w = World::new();
            let mut payload = w.call();
            payload["copies"] = json!([listed(only, with_bottle)]);
            assert_eq!(
                w.run(payload).unwrap(),
                json!({ "removed": 1, "refused": 0 })
            );
            for channel in ["steampoll_acf_read_state", "steampoll_acf_remove_copy"] {
                assert_eq!(sources_of(&w, channel), [json!(only)], "{only}");
            }
            assert_eq!(observed(&w), [only]);
        }
        // A source this op does not know is not listed either.
        let w = World::new();
        *locked(&w.rig.enumerate) = Ok(json!([
            { "source": "shared", "installPath": folder("bottle") }
        ]));
        assert_eq!(counts(&w.sweep()), (0, 0));
        assert!(w.rig.calls_of("steampoll_acf_remove_copy").is_empty());
    }

    #[test]
    fn the_bottle_goes_only_when_the_entry_says_so() {
        let w = World::new();
        let mut payload = w.call();
        payload["copies"] = json!([listed("bridge", false)]);
        assert_eq!(counts(&w.run(payload).unwrap()), (1, 0));
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    #[test]
    fn an_install_found_somewhere_else_is_refused_with_no_removal_call() {
        for moved in [
            json!("/bottle/steamapps/common/Other"),
            json!(""),
            Value::Null,
        ] {
            let w = World::new();
            *locked(&w.rig.enumerate) = Ok(json!([
                { "source": "bottle", "installPath": moved },
                { "source": "bridge", "installPath": folder("bridge") }
            ]));
            assert_eq!(counts(&w.sweep()), (1, 1), "{moved}");
            assert_eq!(
                sources_of(&w, "steampoll_acf_remove_copy"),
                [json!("bridge")]
            );
        }
        // Moved between the enumeration and the read: the read's folder decides too.
        let w = World::new();
        locked(&w.rig.state).insert(
            "bottle".to_string(),
            Ok(installed("/bottle/steamapps/common/Other")),
        );
        assert_eq!(counts(&w.sweep()), (1, 1));
        assert_eq!(
            sources_of(&w, "steampoll_acf_remove_copy"),
            [json!("bridge")]
        );
    }

    #[test]
    fn a_listed_install_that_is_gone_is_counted_neither_way() {
        let w = World::new();
        *locked(&w.rig.enumerate) =
            Ok(json!([{ "source": "bridge", "installPath": folder("bridge") }]));
        assert_eq!(w.sweep(), json!({ "removed": 1, "refused": 0 }));
        let w = World::new();
        *locked(&w.rig.enumerate) = Ok(json!([]));
        assert_eq!(w.sweep(), json!({ "removed": 0, "refused": 0 }));
        // Nothing went: the first listed source is observed.
        assert_eq!(observed(&w), ["bottle"]);
    }

    #[test]
    fn unreadable_known_installs_stay_unknown_on_the_wire_and_never_become_an_empty_list() {
        let w = World::new();
        let mut payload = w.call();
        payload["removal"]["knownInstalls"] = Value::Null;
        w.run(payload).expect("answered");
        for request in w.rig.calls_of("safety_check_removal") {
            assert_eq!(request["knownInstalls"], Value::Null);
        }
        // A facts object that omits the member is the same: unknown.
        let w = World::new();
        let mut payload = w.call();
        payload["removal"]
            .as_object_mut()
            .unwrap()
            .remove("knownInstalls");
        w.run(payload).expect("answered");
        for request in w.rig.calls_of("safety_check_removal") {
            assert_eq!(request["knownInstalls"], Value::Null);
        }
        // And what the engine's own request carries is the bridge uninstall's: null, never `[]`.
        assert_eq!(
            w.rig.calls_of("engine_bottle_remove_bridge")[0]["knownInstalls"],
            Value::Null
        );
    }

    #[test]
    fn the_safety_request_places_the_copy_drops_this_games_own_entry_and_floors_the_roots() {
        let w = World::new();
        w.sweep();
        let requests = w.rig.calls_of("safety_check_removal");
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0],
            json!({
                "targets": [{
                    "id": "copy",
                    "path": "/bottle/steamapps/common/Hoard",
                    "kind": "game-install",
                    "trustRoot": "/bottle/steamapps/common"
                }],
                "knownInstalls": [{ "key": "gog:x", "path": "/Games/X" }],
                "selfKey": format!("steam:{}", w.app),
                "protectedRoots": [
                    "/protected",
                    HOME,
                    Path::new(HOME).join("Desktop").to_string_lossy(),
                    Path::new(HOME).join("Documents").to_string_lossy(),
                    Path::new(HOME).join("Downloads").to_string_lossy(),
                    Path::new(HOME).join("Applications").to_string_lossy(),
                ]
            })
        );
    }

    #[test]
    fn a_non_numeric_app_name_answers_invalid_app_id_and_calls_nothing() {
        for app in ["../70", "7x", "", " 70", "70 "] {
            let w = World::new();
            let out = w.run(call(app)).expect("answered");
            assert_eq!(
                out,
                json!({ "removed": 0, "refused": 0, "error": "invalid appId" }),
                "{app:?}"
            );
            assert!(w.rig.names().is_empty(), "{app:?}");
            assert_eq!(w.m.observe_count(), 0, "{app:?}");
        }
    }

    #[test]
    fn a_failed_enumeration_removes_nothing_and_answers_sweep_failed() {
        for reply in [
            Err("steampoll unreachable".to_string()),
            Ok(json!({ "copies": [] })),
            Ok(Value::Null),
        ] {
            let w = World::new();
            *locked(&w.rig.enumerate) = reply.clone();
            assert_eq!(
                w.sweep(),
                json!({ "removed": 0, "refused": 0, "error": "sweep failed" }),
                "{reply:?}"
            );
            assert_eq!(w.rig.names(), ["steampoll_acf_enumerate_copies"]);
            assert_eq!(w.m.observe_count(), 0);
        }
    }

    #[test]
    fn a_failed_closing_observe_answers_the_counts_so_far_with_sweep_failed() {
        let w = World::new();
        w.m.observe_fails.store(true, Ordering::SeqCst);
        assert_eq!(
            w.sweep(),
            json!({ "removed": 2, "refused": 0, "error": "sweep failed" })
        );
        assert_eq!(w.m.observe_count(), 1);
    }

    #[test]
    fn with_a_native_removal_to_follow_there_is_no_closing_observe() {
        let w = World::new();
        w.m.observe_fails.store(true, Ordering::SeqCst);
        let mut payload = w.call();
        payload["nativeFollows"] = json!(true);
        assert_eq!(
            w.run(payload).unwrap(),
            json!({ "removed": 2, "refused": 0 })
        );
        assert_eq!(w.m.observe_count(), 0);
    }

    #[test]
    fn the_closing_observe_names_the_last_install_whose_files_went_else_the_first_listed() {
        // The bridge one stays, so the bottle one was the last to go.
        let w = World::new();
        locked(&w.rig.remove).insert("bridge".to_string(), Ok(json!({ "status": "refused" })));
        assert_eq!(counts(&w.sweep()), (1, 1));
        assert_eq!(observed(&w), ["bottle"]);
        // Nothing goes: the first listed, whatever the enumeration order.
        let w = World::new();
        for source in ["bottle", "bridge"] {
            locked(&w.rig.remove).insert(source.to_string(), Ok(json!({ "status": "refused" })));
        }
        let mut payload = w.call();
        payload["copies"] = json!([listed("bridge", true), listed("bottle", false)]);
        assert_eq!(counts(&w.run(payload).unwrap()), (0, 2));
        assert_eq!(observed(&w), ["bridge"]);
    }

    #[test]
    fn a_bridge_copy_removes_only_the_apps_own_per_game_bottle_through_the_engine() {
        let w = World::new();
        w.sweep();
        let engine = w.rig.calls_of("engine_bottle_remove_bridge");
        assert_eq!(engine.len(), 1);
        assert_eq!(
            engine[0],
            json!({
                "appId": w.app,
                "knownInstalls": [
                    { "key": "gog:x", "path": "/Games/X" },
                    { "key": format!("steam:{}", w.app), "path": "/steam/steamapps/common/Hoard" }
                ],
                "selfKey": format!("steam:{}", w.app),
                "protectedRoots": ["/protected"],
                "protectedNames": ["GameLib"]
            })
        );
        let mut keys: Vec<&str> = engine[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "appId",
                "knownInstalls",
                "protectedNames",
                "protectedRoots",
                "selfKey"
            ],
            "the request never names a bottle"
        );
    }

    #[test]
    fn a_bottle_name_that_is_not_this_apps_own_is_never_addressed() {
        for name in [
            json!("GameLibSteam"),
            json!("GameLibSteamBridge-71"),
            json!("GameLibSteamBridge"),
            json!("../GameLibSteamBridge-70"),
            json!(70),
            Value::Null,
        ] {
            let w = World::new();
            locked(&w.rig.remove).insert("bridge".to_string(), Ok(removed(name.clone(), false)));
            // The listed bottle is still there, so the entry counts refused.
            assert_eq!(counts(&w.sweep()), (1, 1), "{name}");
            assert!(
                w.rig.calls_of("engine_bottle_remove_bridge").is_empty(),
                "{name}"
            );
        }
        // A manifest-only removal leaves the bottle alone too.
        let w = World::new();
        locked(&w.rig.remove).insert(
            "bridge".to_string(),
            Ok(removed(
                json!(format!("GameLibSteamBridge-{}", w.app)),
                true,
            )),
        );
        assert_eq!(counts(&w.sweep()), (1, 1));
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    #[test]
    fn a_bottle_the_engine_refuses_or_fails_is_left_and_the_entry_counts_refused() {
        let answers: Vec<Result<Value, String>> = vec![
            Ok(json!({ "outcome": "refused", "reason": "in-use" })),
            Ok(json!({ "outcome": "failed", "reason": "delete-failed" })),
            Ok(json!({ "outcome": "invalid" })),
            Ok(json!("removed")),
            Ok(Value::Null),
            Err("engine-unreachable".to_string()),
        ];
        for answer in answers {
            let w = World::new();
            *locked(&w.rig.engine) = answer.clone();
            let out = w.sweep();
            assert_eq!(counts(&out), (1, 1), "{answer:?}");
            assert_eq!(out["bottleLeft"], json!(true), "{answer:?}");
            assert_eq!(w.rig.calls_of("engine_bottle_remove_bridge").len(), 1);
            // The install's files went, so it is still the observed one.
            assert_eq!(observed(&w), ["bridge"]);
        }
        // A bottle that was already gone is not "still there".
        let w = World::new();
        *locked(&w.rig.engine) = Ok(json!({ "outcome": "absent" }));
        assert_eq!(w.sweep(), json!({ "removed": 2, "refused": 0 }));
    }

    #[test]
    fn a_copy_the_safety_check_does_not_clear_is_refused_before_its_removal_and_the_others_go_on() {
        let blocked: Vec<Result<Value, String>> = vec![
            Ok(json!({
                "overall": "no",
                "items": [{ "id": "copy", "verdict": "no", "reason": "inside-known-install" }]
            })),
            Ok(json!({
                "overall": "unknown",
                "items": [{ "id": "copy", "verdict": "unknown", "reason": "unknown-installs" }]
            })),
            Err("rust-invoke-failed".to_string()),
            Ok(json!({ "overall": "yes", "items": [] })),
            Ok(json!({ "overall": "yes", "items": [{ "id": "other", "verdict": "yes" }] })),
            Ok(json!({ "overall": "maybe", "items": [{ "id": "copy", "verdict": "yes" }] })),
            Ok(json!("yes")),
        ];
        for verdict in blocked {
            let w = World::new();
            // The bottle install (the first check) is the blocked one.
            *locked(&w.rig.safety) = VecDeque::from(vec![verdict.clone(), Ok(yes())]);
            assert_eq!(counts(&w.sweep()), (1, 1), "{verdict:?}");
            assert_eq!(
                sources_of(&w, "steampoll_acf_remove_copy"),
                [json!("bridge")],
                "{verdict:?}"
            );
            assert_eq!(w.rig.calls_of("engine_bottle_remove_bridge").len(), 1);
            assert_eq!(w.m.observe_count(), 1);
        }
    }

    #[test]
    fn an_installed_copy_that_cannot_be_placed_is_refused_without_a_safety_call() {
        for path in [
            "/bottle/steamapps/Hoard",
            "/bottle/steamapps/common/Hoard/nested/Deep",
            "/bottle/steamapps/common/..",
        ] {
            let w = World::new();
            *locked(&w.rig.enumerate) = Ok(json!([
                { "source": "bottle", "installPath": path },
                { "source": "bridge", "installPath": folder("bridge") }
            ]));
            locked(&w.rig.state).insert("bottle".to_string(), Ok(installed(path)));
            let mut payload = w.call();
            payload["copies"][0]["installPath"] = json!(path);
            assert_eq!(counts(&w.run(payload).unwrap()), (1, 1), "{path:?}");
            let checked = w.rig.calls_of("safety_check_removal").len();
            assert_eq!(checked, 1, "{path:?}: only the placeable install is asked");
            assert_eq!(
                sources_of(&w, "steampoll_acf_remove_copy"),
                [json!("bridge")],
                "{path:?}: the unplaced install is never removed"
            );
        }
        // An installed state that names no folder is refused the same way.
        let w = World::new();
        locked(&w.rig.state).insert("bottle".to_string(), Ok(installed("")));
        assert_eq!(counts(&w.sweep()), (1, 1));
        assert_eq!(w.rig.calls_of("safety_check_removal").len(), 1);
    }

    #[test]
    fn a_copy_that_is_not_installed_or_unreadable_is_left_to_the_remover_with_no_safety_call() {
        for state in [
            Ok(json!({ "state": "downloading", "stateFlags": 1026 })),
            Ok(json!({ "state": "absent" })),
            Ok(json!({ "state": "unknown" })),
            Ok(json!("installed")),
            Err("steampoll unreachable".to_string()),
        ] {
            let w = World::new();
            locked(&w.rig.state).insert("bottle".to_string(), state.clone());
            assert_eq!(counts(&w.sweep()), (2, 0), "{state:?}");
            assert_eq!(w.rig.calls_of("safety_check_removal").len(), 1, "{state:?}");
            assert_eq!(w.rig.calls_of("steampoll_acf_remove_copy").len(), 2);
        }
    }

    #[test]
    fn an_absent_copy_counts_neither_and_a_refused_or_unreadable_removal_counts_refused() {
        let cases: Vec<(Result<Value, String>, (u64, u64))> = vec![
            (Ok(json!({ "status": "absent" })), (1, 0)),
            (
                Ok(json!({ "status": "refused", "reason": "install in progress" })),
                (1, 1),
            ),
            (Err("steampoll unreachable".to_string()), (1, 1)),
            (Ok(json!({ "status": "wat" })), (1, 1)),
            (Ok(json!("removed")), (1, 1)),
            (Ok(Value::Null), (1, 1)),
        ];
        for (reply, want) in cases {
            let w = World::new();
            locked(&w.rig.remove).insert("bottle".to_string(), reply.clone());
            assert_eq!(counts(&w.sweep()), want, "{reply:?}");
            assert_eq!(w.m.observe_count(), 1, "{reply:?}");
        }
    }

    #[test]
    fn a_copy_whose_root_the_caller_could_not_resolve_is_refused_with_no_call_for_it() {
        for (member, source) in [
            ("bottleSteamappsRoot", "bottle"),
            ("bridgeSteamappsRoot", "bridge"),
        ] {
            for root in [Value::Null, json!("")] {
                let w = World::new();
                let mut payload = w.call();
                payload["observe"]["roots"][member] = root.clone();
                assert_eq!(counts(&w.run(payload).unwrap()), (1, 1), "{member} {root}");
                for channel in ["steampoll_acf_read_state", "steampoll_acf_remove_copy"] {
                    assert!(
                        sources_of(&w, channel).iter().all(|s| *s != source),
                        "{member}: no {channel} for the unresolved root"
                    );
                }
            }
        }
        // A member the facts omit is the same as a null one.
        let w = World::new();
        let mut payload = w.call();
        payload["observe"]["roots"]
            .as_object_mut()
            .unwrap()
            .remove("bridgeSteamappsRoot");
        assert_eq!(counts(&w.run(payload).unwrap()), (1, 1));
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    #[test]
    fn the_op_decodes_strictly_and_answers_bad_args_for_a_bad_bound() {
        let with = |path: &[&str], value: Value| {
            let mut v = call("70");
            let mut slot = &mut v;
            for key in path {
                slot = &mut slot[*key];
            }
            *slot = value;
            v
        };
        let undecodable = vec![
            with(&["bottle"], json!("../x")),
            with(&["bottleName"], json!("GameLibSteamBridge")),
            with(&["removal", "bottle"], json!("x")),
            with(&["observe", "source"], json!("native")),
            with(&["observe", "bridgeAuthoritative"], json!("yes")),
            with(&["appName"], json!(70)),
            with(&["appId"], json!("70")),
            with(&["observe"], json!(null)),
            with(&["nativeFollows"], json!("true")),
            with(&["copies"], json!(null)),
            with(
                &["copies"],
                json!([{ "source": "native", "installPath": "/x", "bottleContents": null }]),
            ),
            with(
                &["copies"],
                json!([{ "source": "bottle", "installPath": "/x" }]),
            ),
            with(
                &["copies"],
                json!([{ "source": "bottle", "installPath": "/x", "bottleContents": null, "bottle": "B" }]),
            ),
        ];
        for v in undecodable {
            assert!(
                serde_json::from_value::<RemoveAllCopiesArgs>(v.clone()).is_err(),
                "{v}"
            );
        }
        for member in ["observe", "copies", "nativeFollows"] {
            let mut missing = call("70");
            missing.as_object_mut().unwrap().remove(member);
            assert!(
                serde_json::from_value::<RemoveAllCopiesArgs>(missing).is_err(),
                "{member}"
            );
        }
        for v in [
            with(&["appName"], json!("9".repeat(ID_MAX + 1))),
            with(&["observe", "roots"], json!("/steam")),
            with(&["observe", "roots"], json!(["/steam"])),
            with(&["removal", "selfKey"], json!("k".repeat(4097))),
            with(&["copies"], json!([])),
            with(
                &["copies"],
                json!([
                    listed("bottle", false),
                    listed("bridge", true),
                    listed("bridge", true)
                ]),
            ),
            with(
                &["copies"],
                json!([listed("bridge", true), listed("bridge", false)]),
            ),
            with(&["copies"], json!([listed("bottle", true)])),
            with(
                &["copies"],
                json!([{ "source": "bottle", "installPath": "", "bottleContents": null }]),
            ),
            with(
                &["copies"],
                json!([{ "source": "bottle", "installPath": "p".repeat(4097), "bottleContents": null }]),
            ),
        ] {
            let a = args(v.clone());
            assert!(!a.within_bounds(), "{v}");
            let w = World::new();
            assert_eq!(
                remove_all_copies(&w.ictx, &w.mctx, &a),
                Err("steambridge_remove_all_copies:bad-args".to_string())
            );
            assert!(w.rig.names().is_empty());
        }
    }

    #[test]
    fn after_shutdown_began_the_op_answers_shutting_down_and_touches_nothing() {
        use gamelib_core::shutdown::Shutdown;
        let w = World::new();
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let mut ictx = w.ictx.clone();
        ictx.shutdown = shutdown;
        assert_eq!(
            remove_all_copies(&ictx, &w.mctx, &args(call("70"))),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(w.rig.names().is_empty());
        assert_eq!(w.m.observe_count(), 0);
    }

    #[test]
    fn the_op_answers_not_ready_while_either_context_is_missing() {
        let _i = install::SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let _m = super::super::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        install::reset_for_test();
        super::super::reset_for_test();
        let bridge = bridge_ctx();
        let a = args(call("70"));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        let w = World::new();
        install::install_for_test(Arc::new(w.ictx.clone()));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        install::reset_for_test();
        super::super::install_for_test(Arc::new(w.mctx.clone()));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        super::super::reset_for_test();
        assert!(w.rig.names().is_empty());
    }

    #[test]
    fn a_sweep_shares_the_uninstall_flight_so_it_never_runs_beside_an_uninstall_of_the_same_app() {
        let w = World::new();
        let inner = single_flight(FlightKind::Uninstall, &w.app, || Ok(json!(w.run(w.call()))))
            .expect("the outer flight ran");
        assert_eq!(
            inner,
            json!({ "Err": "steambridge_uninstall:busy" }),
            "the second is refused"
        );
        assert!(w.rig.names().is_empty(), "the refused sweep ran nothing");
        // Another app is not held up by it.
        let other = single_flight(FlightKind::Uninstall, "919999", || {
            Ok(json!(w.run(w.call())))
        })
        .expect("the outer flight ran");
        assert_eq!(other, json!({ "Ok": { "removed": 2, "refused": 0 } }));
    }
}
