//! The uninstall orchestration (98.2-08, 98.2-09): what `uninstallGameCallback` and the routers' `uninstall` did, over ports.
//!
//! The order is the safety property. The stored prefix is checked before the store uninstalls anything; a refusal, a failure
//! or a call that did not answer ends the uninstall with one `done` and nothing more removed; only then go the prefix (or the
//! game's own bottle), the settings and logs, the fix file, and what interrupted moves of the game left behind. Pinned to `tests/fixtures/golden/uninstall/`, recorded from
//! the real TypeScript. The Steam arm is [`steam`].
//!
//! Where this departs from the TypeScript, `golden/uninstall/deltas.json` names it: only a clean answer from the store goes
//! on to any removal, no post-step failure turns a finished uninstall into a failed one, and a failed Steam uninstall
//! ends the tile's spinner.
//!
//! Every removal here is a request to a port: this module touches no file and deletes nothing itself. The guard's inputs
//! come from the census and the app's own settings and paths, never from the game being removed.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

pub mod steam;

use steam::{BridgeRequest, PollSource, SteamRouteRequest, UninstallFailedNotice};

/// The reason words a removal notice may carry (`REMOVAL_REASONS`, `common/types/safety.ts`).
const REMOVAL_REASONS: [&str; 22] = [
    "ok",
    "not-absolute",
    "dot-segment",
    "nul-byte",
    "is-protected-root",
    "is-trust-root",
    "outside-trust-root",
    "no-trust-root",
    "nested-known-install",
    "inside-known-install",
    "known-installs-unreadable",
    "canonicalize-failed",
    "not-a-prefix",
    "folder-looks-shared",
    "delete-failed",
    "rust-invoke-failed",
    "bad-reply",
    "in-use",
    "unsafe-name",
    "guard-objects-after-cxbottle",
    "still-present",
    PREFIX_OF_ANOTHER_GAME,
];
/// Another installed game's settings name this prefix, so its saves are in it.
const PREFIX_OF_ANOTHER_GAME: &str = "prefix-of-another-game";
const BAD_REPLY: &str = "bad-reply";
const NO_ANSWER: &str = "rust-invoke-failed";

const UNINSTALLING: &str = "uninstalling";
const DONE: &str = "done";

/// The store an uninstall is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runner {
    Legendary,
    Gog,
    Nile,
    Sideload,
    Steam,
}

impl Runner {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "legendary" => Some(Runner::Legendary),
            "gog" => Some(Runner::Gog),
            "nile" => Some(Runner::Nile),
            "sideload" => Some(Runner::Sideload),
            "steam" => Some(Runner::Steam),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Runner::Legendary => "legendary",
            Runner::Gog => "gog",
            Runner::Nile => "nile",
            Runner::Sideload => "sideload",
            Runner::Steam => "steam",
        }
    }

    /// The Steam client owns this store's installs (`installHandOffToClient`, `installManagedExternally`): an uninstall
    /// removes no Wine prefix, because a bottled game's prefix is the shared Steam bottle, and it sends no
    /// "uninstalled" notification or final done, because the ACF poller sends both once the manifest is gone.
    fn client_managed(self) -> bool {
        self == Runner::Steam
    }

    /// The store word of the fix file's name (`storeMap`); a sideloaded game has no fix file.
    fn store_name(self) -> Option<&'static str> {
        match self {
            Runner::Legendary => Some("epic"),
            Runner::Gog => Some("gog"),
            Runner::Nile => Some("amazon"),
            Runner::Sideload => None,
            Runner::Steam => Some("steam"),
        }
    }
}

/// What the uninstall box showed about a Steam bridge bottle (quick 261231-cdj), carried to the bridge op unread:
/// this crate takes no Steam crate. `Debug` is hand-written, since the value holds the user's folder names.
#[derive(Clone, Serialize)]
#[serde(transparent)]
pub struct ShownBottle(pub Value);

impl std::fmt::Debug for ShownBottle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ShownBottle(<redacted>)")
    }
}

/// One Uninstall press.
#[derive(Debug, Clone)]
pub struct UninstallRequest {
    pub app_name: String,
    pub runner: Runner,
    pub should_remove_prefix: bool,
    pub should_remove_setting: bool,
    /// The user accepted GameLib's own uninstall box. Only the Steam route reads it.
    pub confirmed: bool,
    /// What that box showed about the game's bridge bottle; `None` when it showed none, and then only a bottle
    /// holding nothing beyond the game is deleted. Only the bridge route reads it.
    pub bottle: Option<ShownBottle>,
}

/// Another installed game, which no removal may overlap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KnownInstall {
    pub key: String,
    pub path: String,
}

/// One thing the guard is asked about.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: &'static str,
    pub path: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

/// A guard request.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyRequest {
    pub targets: Vec<Target>,
    /// `None` when the census could not be read: the guard then refuses.
    pub known_installs: Option<Vec<KnownInstall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_key: Option<String>,
    pub protected_roots: Vec<String>,
}

/// What the per-game bottle removal is asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BottleRequest {
    pub runner: &'static str,
    pub app_name: String,
    /// The game's stored settings.
    pub stored: Value,
    pub known_installs: Option<Vec<KnownInstall>>,
    pub self_key: String,
    pub protected_roots: Vec<String>,
}

/// Why the guard objected: the first item that was not `yes`.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocked {
    pub reason: Option<String>,
    pub other_key: Option<String>,
}

/// How a guarded delete ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Removal {
    Removed,
    /// Nothing was attempted.
    Refused(Blocked),
    /// A delete ran and its effect is not confirmed clean.
    Failed(Blocked),
}

/// The store's own uninstall, with what it is handed.
#[derive(Debug, Clone)]
pub enum RunnerCall {
    Legendary {
        app_name: String,
    },
    Gog {
        app_name: String,
        should_remove_prefix: bool,
        protected_roots: Vec<String>,
    },
    Nile {
        app_name: String,
    },
    Sideload {
        app_name: String,
        protected_roots: Vec<String>,
    },
}

/// A `gameStatusUpdate` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusUpdate {
    pub app_name: String,
    pub runner: &'static str,
    pub status: &'static str,
}

/// A `removalRefusedNotice` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub kind: &'static str,
    pub outcome: &'static str,
    pub reason: String,
    /// Absent for a reset (it names no single game) and for a bridge refusal of a game the library holds no title for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Absent, with `runner`, for a reset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_title: Option<String>,
}

/// Everything an uninstall reads and does outside this module, for the one game being uninstalled.
pub trait UninstallPorts {
    /// The game as the library holds it at one moment; the shortcut removals read their inputs from it.
    type Game;

    /// The game's display title, never empty (`resolveGameTitle`).
    fn title(&self) -> String;
    /// The game as the library holds it now.
    fn game(&self) -> Self::Game;
    /// The game's stored settings, `None` when they cannot be read.
    fn stored_settings(&self) -> Option<Value>;
    /// The global default Wine prefix.
    fn default_wine_prefix(&self) -> Option<String>;
    /// Every installed game across every store except `excluding`; `None` when a store could not be listed.
    fn known_installs(&self, excluding: Option<&str>) -> Option<Vec<KnownInstall>>;
    /// The key of an installed game other than `excluding` whose own settings name `prefix`, a folder in it or one around it.
    fn prefix_user(&self, prefix: &str, excluding: &str) -> Option<String>;
    /// The protected roots from settings and app paths, never from the game being removed.
    fn protected_roots(&self) -> Vec<String>;
    /// The title of the game a `<runner>:<appName>` key names.
    fn known_title(&self, key: &str) -> Option<String>;
    /// The folder of the per-game settings and logs.
    fn games_config_dir(&self) -> String;
    /// The folder of the downloaded fix files.
    fn fixes_dir(&self) -> String;
    /// Whether an app-data file exists (a settings document written but not yet on disk counts).
    fn app_data_present(&self, path: &str) -> bool;

    fn send_status(&self, update: &StatusUpdate);
    /// Whether the renderer shows this game as playing, as far as the shell knows (Steam games only).
    fn is_playing(&self) -> bool;
    fn push_refusal(&self, refusal: &Refusal);
    fn notify_uninstalled(&self, title: &str);
    fn notify_uninstall_error(&self, title: &str);
    /// One warning line of fixed words.
    fn warn(&self, line: &str);
    /// Read-only. `Ok` is the only answer that permits a delete.
    fn check_removal(&self, request: &SafetyRequest) -> Result<(), Blocked>;
    /// Checks again and deletes.
    fn remove_tree(&self, request: &SafetyRequest) -> Removal;
    /// Deletes what interrupted moves of the game left behind and forgets their records (quick 261230-l01): one answer
    /// for each folder that was still there.
    fn remove_move_leftovers(&self) -> Vec<Removal>;
    /// `engine_bottle_remove_per_game`: the raw reply, or that the call did not answer.
    fn remove_game_bottle(&self, request: &BottleRequest) -> Result<Value, String>;
    /// The Steam poll roots as the poll reads them, `None` when the asked root cannot be resolved.
    fn poll_roots(&self, source: PollSource) -> Option<Value>;
    /// Whether the bridge copy decides this game's installed state.
    fn bridge_authoritative(&self) -> bool;
    /// `steamlaunch_uninstall`, the Steam uninstall route: its raw reply, or the rejection word.
    fn route_steam(&self, request: &SteamRouteRequest) -> Result<Value, String>;
    /// `steambridge_uninstall`: its raw reply, or the rejection word.
    fn remove_bridge_bottle(&self, request: &BridgeRequest) -> Result<Value, String>;
    /// The bottle names no removal may touch: the stored Steam bottle name and the shared GOG/Epic bottle.
    fn protected_bottle_names(&self) -> Vec<String>;
    /// The library's own title for the game, `None` when it holds none; never a metadata fetch.
    fn library_title(&self) -> Option<String>;
    /// The next notice sequence number.
    fn next_notice_seq(&self) -> u64;
    fn push_uninstall_failed(&self, notice: &UninstallFailedNotice);
    /// The store's uninstall: its raw reply, or that the call failed.
    fn run_uninstall(&self, call: &RunnerCall) -> Result<Value, String>;
    fn remove_shortcuts(&self, game: &Self::Game) -> Result<(), String>;
    fn remove_steam_shortcut(&self, game: &Self::Game) -> Result<(), String>;
    fn forget_game_config(&self, app_name: &str);
    /// Keeps `request` until the uninstall poll ends: [`finish_steam_uninstall`] runs only if it sees the game gone.
    fn await_steam(&self, request: &UninstallRequest);
}

/// One uninstall, from the `uninstalling` status to the terminal one.
pub fn uninstall<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    send_status(ports, request, UNINSTALLING);
    let title = ports.title();

    let removes_prefix = request.should_remove_prefix && !request.runner.client_managed();

    // D-14: the prefix is checked BEFORE the store uninstalls anything, so a refusal leaves the game, its settings and the
    // prefix as they were, and pressing Uninstall again runs the same checks.
    if removes_prefix {
        if let Err(blocked) = check_stored_prefix(request, ports) {
            push_refusal(
                ports,
                request,
                "uninstall",
                "refused",
                Some(&title),
                blocked,
            );
            send_status(ports, request, DONE);
            return;
        }
    }

    match run_store(request, ports) {
        RunEnd::Uninstalled => {}
        RunEnd::Stopped => {
            settle_kept(request, ports);
            return;
        }
        RunEnd::Failed => {
            ports.notify_uninstall_error(&title);
            settle_kept(request, ports);
            return;
        }
        // The user can still press Cancel in Steam's window, so the game's files stay until the poll sees it gone.
        RunEnd::HandedToSteam => {
            ports.await_steam(request);
            return;
        }
    }

    // The game is uninstalled from here on: a refused or failed removal below is reported and does not undo that.
    if removes_prefix {
        remove_prefix(request, ports, &title);
    }
    remove_own_files(request, ports);
    // The ACF poller confirms a Steam uninstall, so it notifies and settles the tile. Its moves leave no record.
    if !request.runner.client_managed() {
        remove_leftovers(request, ports, &title);
        ports.notify_uninstalled(&title);
        send_status(ports, request, DONE);
    }
}

/// The terminal status of an uninstall that did not happen. A game shown as playing gets none: the renderer ignored
/// `uninstalling` for it, and a `done` would take its Playing status, and Stop with it, while it runs.
fn settle_kept<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    if !ports.is_playing() {
        send_status(ports, request, DONE);
    }
}

/// What interrupted moves left behind goes too; a folder that stayed is told to the user.
fn remove_leftovers<P: UninstallPorts>(request: &UninstallRequest, ports: &P, title: &str) {
    for removal in ports.remove_move_leftovers() {
        let (outcome, blocked) = match removal {
            Removal::Removed => continue,
            Removal::Refused(blocked) => ("refused", blocked),
            Removal::Failed(blocked) => ("failed", blocked),
        };
        let blocked = Blocked {
            reason: blocked.reason.map(|word| notice_reason(&word).to_string()),
            ..blocked
        };
        push_refusal(
            ports,
            request,
            "remove-move-leftover",
            outcome,
            Some(title),
            blocked,
        );
    }
}

/// The end of an uninstall handed to Steam, once the game is gone: the files [`uninstall`] left in place.
pub fn finish_steam_uninstall<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    remove_own_files(request, ports);
}

/// GameLib's own files of the game: the settings and logs when asked for, and the fix file.
fn remove_own_files<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    if request.should_remove_setting {
        remove_settings_and_logs(request, ports);
    }
    remove_fix_file(request, ports);
}

/// How the store's uninstall ended.
enum RunEnd {
    Uninstalled,
    /// Steam was asked to uninstall; the game is still there.
    HandedToSteam,
    /// It declined or failed, and has told the user itself.
    Stopped,
    /// The call did not answer, or answered something unreadable.
    Failed,
}

/// The store's answer (`ExecResult`), as far as the orchestration reads it.
struct StoreReply {
    refused: bool,
    failed: bool,
    error: bool,
    abort: bool,
    handed_to_steam: bool,
}

impl StoreReply {
    /// `None` for an answer that is not an `ExecResult`: what happened to the game is then unknown.
    fn parse(reply: &Value) -> Option<Self> {
        reply.get("stdout")?.as_str()?;
        reply.get("stderr")?.as_str()?;
        let flag = |name: &str| reply.get(name).and_then(Value::as_bool) == Some(true);
        let error = reply.get("error").and_then(Value::as_str);
        Some(StoreReply {
            refused: flag("refused"),
            failed: flag("failed"),
            error: error.is_some_and(|text| !text.is_empty()),
            abort: flag("abort"),
            handed_to_steam: flag("handedOffToSteam"),
        })
    }
}

/// A store op's error as a log line may carry it: one of its fixed words (`nile_uninstall:already-running`), and nothing of a
/// text that could hold a path or an OS message.
fn fixed_word(error: &str) -> &str {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-:".contains(c);
    if !error.is_empty() && error.len() <= 80 && error.chars().all(plain) {
        error
    } else {
        "another error"
    }
}

/// The router's part: the store's uninstall, then its post-steps.
fn run_store<P: UninstallPorts>(request: &UninstallRequest, ports: &P) -> RunEnd {
    let app_name = request.app_name.clone();
    // Nile's post-steps run on the game as it was: afterwards the library holds no install path (92.2-20).
    let before = matches!(request.runner, Runner::Nile).then(|| ports.game());
    let call = match request.runner {
        // Its own route op and post-steps: no store call, no shortcut removal.
        Runner::Steam => return steam::uninstall(request, ports),
        Runner::Legendary => RunnerCall::Legendary { app_name },
        Runner::Gog => RunnerCall::Gog {
            app_name,
            should_remove_prefix: request.should_remove_prefix,
            protected_roots: ports.protected_roots(),
        },
        Runner::Nile => RunnerCall::Nile { app_name },
        Runner::Sideload => RunnerCall::Sideload {
            app_name,
            protected_roots: ports.protected_roots(),
        },
    };
    let reply = match ports.run_uninstall(&call) {
        Ok(reply) => reply,
        Err(error) => {
            ports.warn(&format!(
                "uninstall: the store uninstall did not run ({})",
                fixed_word(&error)
            ));
            return RunEnd::Failed;
        }
    };
    let Some(reply) = StoreReply::parse(&reply) else {
        ports.warn("uninstall: the store uninstall gave an unreadable answer");
        return RunEnd::Failed;
    };
    let end = settle(ports, &reply);
    if !matches!(end, RunEnd::Uninstalled) {
        return end;
    }
    match request.runner {
        Runner::Legendary | Runner::Gog => remove_shortcut_entries(ports, &ports.game()),
        Runner::Nile => {
            if let Some(game) = &before {
                remove_shortcut_entries(ports, game);
            }
        }
        // Rust's sideload uninstall removes them itself, while the library entry is still there.
        // Steam returned above.
        Runner::Sideload | Runner::Steam => {}
    }
    end
}

/// What a store's answer means for the orchestration: only a clean one goes on to any removal.
fn settle<P: UninstallPorts>(ports: &P, reply: &StoreReply) -> RunEnd {
    if reply.refused || reply.failed {
        return RunEnd::Stopped;
    }
    if reply.error {
        ports.warn("uninstall: the store uninstall answered an error");
        return RunEnd::Failed;
    }
    if reply.abort {
        return RunEnd::Stopped;
    }
    if reply.handed_to_steam {
        return RunEnd::HandedToSteam;
    }
    RunEnd::Uninstalled
}

/// The desktop and menu shortcuts, then the Steam non-Steam entry. The game is already uninstalled, so a failure is a
/// warning, and one step's failure never skips the other (92.3 WR-08).
fn remove_shortcut_entries<P: UninstallPorts>(ports: &P, game: &P::Game) {
    if ports.remove_shortcuts(game).is_err() {
        ports.warn("uninstall: could not remove the shortcuts");
    }
    if ports.remove_steam_shortcut(game).is_err() {
        ports.warn("uninstall: could not remove the Steam shortcut entry");
    }
}

fn send_status<P: UninstallPorts>(ports: &P, request: &UninstallRequest, status: &'static str) {
    ports.send_status(&StatusUpdate {
        app_name: request.app_name.clone(),
        runner: request.runner.as_str(),
        status,
    });
}

fn push_refusal<P: UninstallPorts>(
    ports: &P,
    request: &UninstallRequest,
    kind: &'static str,
    outcome: &'static str,
    title: Option<&str>,
    blocked: Blocked,
) {
    let other_title = blocked
        .other_key
        .as_deref()
        .and_then(|key| ports.known_title(key))
        .filter(|other| !other.is_empty());
    ports.push_refusal(&Refusal {
        kind,
        outcome,
        reason: blocked.reason.unwrap_or_else(|| BAD_REPLY.to_string()),
        title: title.map(str::to_string),
        app_name: Some(request.app_name.clone()),
        runner: Some(request.runner.as_str()),
        other_title,
    });
}

/// `<runner>:<appName>`: the census entry that is the game itself.
fn self_key(request: &UninstallRequest) -> String {
    format!("{}:{}", request.runner.as_str(), request.app_name)
}

/// The stored Wine prefix an uninstall may remove: the game's own. A game that stores none, or stores the shared default
/// prefix (which holds every game without one of its own), has no target (D-19). The pre-check and the removal both ask
/// this, so they cannot disagree.
fn prefix_target<P: UninstallPorts>(ports: &P, stored: &Value) -> Option<String> {
    let prefix = stored.get("winePrefix")?.as_str()?;
    let shared = ports.default_wine_prefix();
    (!prefix.is_empty() && shared.as_deref() != Some(prefix)).then(|| prefix.to_string())
}

fn prefix_request<P: UninstallPorts>(
    request: &UninstallRequest,
    ports: &P,
    prefix: String,
) -> SafetyRequest {
    let self_key = self_key(request);
    SafetyRequest {
        targets: vec![Target {
            id: "prefix",
            path: prefix,
            kind: "prefix",
            trust_root: None,
        }],
        known_installs: ports.known_installs(Some(&self_key)),
        self_key: Some(self_key),
        protected_roots: ports.protected_roots(),
    }
}

/// The check before the store runs. Nothing to check is permission.
fn check_stored_prefix<P: UninstallPorts>(
    request: &UninstallRequest,
    ports: &P,
) -> Result<(), Blocked> {
    let target = ports
        .stored_settings()
        .and_then(|stored| prefix_target(ports, &stored));
    match target {
        Some(prefix) => check_prefix(request, ports, prefix).map(|_| ()),
        None => Ok(()),
    }
}

/// The guard's check and, first, that no other game uses the prefix: the guard knows where games are installed, not which
/// prefix each runs in. The checked request is the answer.
fn check_prefix<P: UninstallPorts>(
    request: &UninstallRequest,
    ports: &P,
    prefix: String,
) -> Result<SafetyRequest, Blocked> {
    if let Some(other) = ports.prefix_user(&prefix, &self_key(request)) {
        return Err(Blocked {
            reason: Some(PREFIX_OF_ANOTHER_GAME.to_string()),
            other_key: Some(other),
        });
    }
    let guarded = prefix_request(request, ports, prefix);
    ports.check_removal(&guarded).map(|()| guarded)
}

/// Check first, delete only when nothing objects.
fn guarded_remove<P: UninstallPorts>(ports: &P, request: &SafetyRequest) -> Removal {
    match ports.check_removal(request) {
        Ok(()) => ports.remove_tree(request),
        Err(blocked) => Removal::Refused(blocked),
    }
}

/// The game's own per-game bottle when it has one, else its stored prefix.
fn remove_prefix<P: UninstallPorts>(request: &UninstallRequest, ports: &P, title: &str) {
    // Without the stored settings no path is known, so there is nothing this could delete.
    let Some(stored) = ports.stored_settings() else {
        return;
    };
    let (kind, removal) = match remove_own_bottle(request, ports, &stored) {
        Some(removal) => ("remove-bottle", removal),
        None => {
            let Some(prefix) = prefix_target(ports, &stored) else {
                return;
            };
            let removal = match check_prefix(request, ports, prefix) {
                Ok(guarded) => ports.remove_tree(&guarded),
                Err(blocked) => Removal::Refused(blocked),
            };
            ("remove-prefix", removal)
        }
    };
    match removal {
        Removal::Removed => {}
        Removal::Refused(blocked) => {
            push_refusal(ports, request, kind, "refused", Some(title), blocked)
        }
        Removal::Failed(blocked) => {
            push_refusal(ports, request, kind, "failed", Some(title), blocked)
        }
    }
}

/// `None` when the game has no bottle of its own, so nothing was touched. A call that did not answer, or answered
/// something unreadable, is a failure: the bottle's state is unconfirmed.
fn remove_own_bottle<P: UninstallPorts>(
    request: &UninstallRequest,
    ports: &P,
    stored: &Value,
) -> Option<Removal> {
    let self_key = self_key(request);
    let reply = ports.remove_game_bottle(&BottleRequest {
        runner: request.runner.as_str(),
        app_name: request.app_name.clone(),
        stored: stored.clone(),
        known_installs: ports.known_installs(Some(&self_key)),
        self_key,
        protected_roots: ports.protected_roots(),
    });
    let failed = |reason: &str| {
        Removal::Failed(Blocked {
            reason: Some(reason.to_string()),
            other_key: None,
        })
    };
    let Ok(reply) = reply else {
        // Fixed words only: the error can carry a path.
        ports.warn("removePrefix: the per-game bottle removal did not answer");
        return Some(failed(NO_ANSWER));
    };
    let word = |name: &str| reply.get(name).and_then(Value::as_str);
    let reason = word("reason").map(notice_reason);
    let other_key = reply.get("otherKey");
    match (word("outcome"), reason) {
        (Some("not-bottle-backed"), _) => None,
        (Some("removed"), _) => Some(Removal::Removed),
        (Some("refused"), Some(reason)) if other_key.map_or(true, Value::is_string) => {
            Some(Removal::Refused(Blocked {
                reason: Some(reason.to_string()),
                other_key: word("otherKey").map(str::to_string),
            }))
        }
        (Some("failed"), Some(reason)) => Some(failed(reason)),
        _ => {
            ports.warn("removePrefix: the per-game bottle removal gave an unreadable answer");
            Some(failed(BAD_REPLY))
        }
    }
}

/// A word the notice can carry; one the vocabulary lacks reads as `bad-reply`.
fn notice_reason(word: &str) -> &str {
    if REMOVAL_REASONS.contains(&word) {
        word
    } else {
        BAD_REPLY
    }
}

/// `<dir>/<name>` with `.` and `..` resolved lexically, as `path.join` built it. `name` holds the renderer's appName, so it
/// never replaces the folder (`Path::join` would, for a name that starts at a root); the guard's trust root is what keeps
/// the result inside `dir`.
fn file_in(dir: &str, name: &str) -> String {
    let mut out = PathBuf::new();
    for part in Path::new(&format!("{dir}/{name}")).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.to_string_lossy().into_owned()
}

/// GameLib's own per-game files, deleted through the guard with their folder as the trust root. Only the files that exist
/// are sent; `None` when there is none.
fn remove_app_data<P: UninstallPorts>(
    ports: &P,
    op: &str,
    trust_root: &str,
    candidates: &[(&'static str, String)],
) -> Option<Removal> {
    let targets: Vec<Target> = candidates
        .iter()
        .filter(|(_, path)| ports.app_data_present(path))
        .map(|(id, path)| Target {
            id,
            path: path.clone(),
            kind: "app-data",
            trust_root: Some(trust_root.to_string()),
        })
        .collect();
    if targets.is_empty() {
        return None;
    }
    let removed = guarded_remove(
        ports,
        &SafetyRequest {
            targets,
            known_installs: ports.known_installs(None),
            self_key: None,
            protected_roots: ports.protected_roots(),
        },
    );
    let objection = match &removed {
        Removal::Removed => None,
        Removal::Refused(blocked) => Some(("refused", blocked)),
        Removal::Failed(blocked) => Some(("failed", blocked)),
    };
    if let Some((outcome, blocked)) = objection {
        let reason = blocked.reason.as_deref().unwrap_or(BAD_REPLY);
        ports.warn(&format!("[safety] {op} {outcome}: {reason}"));
    }
    Some(removed)
}

/// The settings document and the logs. The cached copy of the settings goes only when the files did.
fn remove_settings_and_logs<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    let dir = ports.games_config_dir();
    let app = &request.app_name;
    let files = [
        ("settings", file_in(&dir, &format!("{app}.json"))),
        ("log", file_in(&dir, &format!("{app}.log"))),
        (
            "last-play-log",
            file_in(&dir, &format!("{app}-lastPlay.log")),
        ),
    ];
    if remove_app_data(ports, "remove-settings", &dir, &files) == Some(Removal::Removed) {
        ports.forget_game_config(app);
    }
}

/// The downloaded fix file, re-fetched at the next install. Local and bundled fixes live elsewhere.
fn remove_fix_file<P: UninstallPorts>(request: &UninstallRequest, ports: &P) {
    let Some(store) = request.runner.store_name() else {
        return;
    };
    let dir = ports.fixes_dir();
    let path = file_in(&dir, &format!("{}-{store}.json", request.app_name));
    remove_app_data(ports, "remove-fix-file", &dir, &[("fix-file", path)]);
}

#[cfg(test)]
mod tests {
    use super::{file_in, fixed_word};

    #[test]
    fn only_a_fixed_word_of_a_store_error_is_logged() {
        let refused = "nile_uninstall:already-running";
        assert_eq!(fixed_word(refused), refused);
        for text in ["", "C:\\Users\\me: denied", "/home/me", "Access is denied"] {
            assert_eq!(fixed_word(text), "another error", "{text}");
        }
    }

    #[test]
    fn an_app_name_never_replaces_the_folder() {
        let file = |name: &str| file_in("/a/GamesConfig", name).replace('\\', "/");
        assert_eq!(file("app.json"), "/a/GamesConfig/app.json");
        assert_eq!(file("/etc/passwd"), "/a/GamesConfig/etc/passwd");
        assert_eq!(file("../config.json"), "/a/config.json");
        assert_eq!(file("./x/../app.log"), "/a/GamesConfig/app.log");
    }
}
