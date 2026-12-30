//! The Steam and bridge uninstall arms (98.2-09): `SteamRouterGame.uninstall`, `gatherRemovalFacts` and
//! `driveBridgeUninstall`, over the ports.
//!
//! The removal facts are built here from Rust state through the ports: nothing the renderer sends reaches either guard
//! (T-98.2-21). The route op runs the uninstall the Steam client or GameLib's own native delete handles and answers its
//! result, or says the copy sits in a bridge bottle; then the bridge op removes that one bottle and observes the result.
//!
//! No notice carries a bottle name or a path (T-98.2-22).

use serde::Serialize;
use serde_json::Value;

use super::{
    push_refusal, self_key, settle, Blocked, KnownInstall, RunEnd, ShownBottle, StoreReply,
    UninstallPorts, UninstallRequest, REMOVAL_REASONS,
};

/// The bridge op's rejection for a removed bottle it could not then observe.
const OBSERVE_FAILED: &str = "steambridge_uninstall:observe-failed";

/// The bridge op's rejection when another bridge op holds the title: it removed nothing.
const BUSY: &str = "steambridge_uninstall:busy";

/// The bridge op's rejection when the bottle holds something the uninstall box did not show: it removed nothing.
const CONTENTS_CHANGED: &str = "steambridge_uninstall:contents-changed";

/// The bridge op's rejections when the bottle is kept and the game could not be removed from it, with nothing gone,
/// and the notice of each. `steambridge_uninstall:delete-failed` is not one: files are gone by then, so it ends like
/// any removal that did not complete, with `uninstall-failed`.
const KEPT_BOTTLE_REFUSALS: [(&str, &str); 4] = [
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
];

/// Which copy of a game the poll roots are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollSource {
    /// The native Steam library.
    Native,
    /// The game's own bridge bottle, whose root must then resolve.
    Bridge,
}

/// A known install with its library title, as the Steam route names it in a refusal.
#[derive(Debug, Clone, Serialize)]
pub struct TitledInstall {
    pub key: String,
    pub path: String,
    pub title: Option<String>,
}

/// What the route's removal guard decides on (`gatherRemovalFacts`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalFacts {
    /// The native poll roots, as the poll reads them. Opaque here.
    pub roots: Value,
    /// Whether the bridge copy decides the game's installed state.
    pub bridge_authoritative: bool,
    /// Every other installed game; `None` when a store could not be listed, which the guard refuses.
    pub known_installs: Option<Vec<TitledInstall>>,
    pub protected_roots: Vec<String>,
}

/// What `steamlaunch_uninstall` is asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamRouteRequest {
    pub app_id: String,
    pub facts: RemovalFacts,
    /// The user accepted GameLib's own uninstall box. Left out when `false`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

/// What the bridge bottle's guard decides on (`removalFactsFor`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeRemoval {
    /// Every other installed game; `None` when a store could not be listed, which the guard refuses.
    pub known_installs: Option<Vec<KnownInstall>>,
    pub self_key: String,
    pub protected_roots: Vec<String>,
    /// Bottle names no removal may touch: the Steam bottle and the shared GOG/Epic bottle.
    pub protected_names: Vec<String>,
}

/// What the observation after a removed bottle reads (`observeFactsFor`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObserveFacts {
    /// The bridge poll roots, or the native ones when the bridge root cannot be resolved. Opaque here.
    pub roots: Value,
    pub bridge_authoritative: bool,
}

/// What `steambridge_uninstall` is asked. The bottle is not named: the engine derives it from the app id.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeRequest {
    pub app_id: String,
    pub removal: BridgeRemoval,
    pub observe: ObserveFacts,
    /// The report the user saw, left out when none was shown: the shell then sends the empty, complete one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottle: Option<ShownBottle>,
}

/// A `steamRequestNotice` payload for a bridge uninstall that did not complete.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallFailedNotice {
    pub app_id: String,
    /// The library's title, empty when it holds none.
    pub title: String,
    pub kind: &'static str,
    /// The frontend drops a notice whose seq is not newer than the last it showed.
    pub seq: u64,
}

/// How the bridge removal ended (`parseBridgeUninstallReply`).
enum BridgeReply {
    /// Removed, or there was no bottle.
    Gone,
    Refused(Blocked),
    /// The removal did not complete.
    Error,
}

impl BridgeReply {
    /// Any other shape, and a refusal naming a reason outside the known words, is an error: an unreadable answer is never
    /// a removed bottle.
    fn parse(reply: &Value) -> Self {
        let word = |name: &str| reply.get(name).and_then(Value::as_str);
        let other_key = reply.get("otherKey");
        match word("outcome") {
            Some("removed" | "absent") => BridgeReply::Gone,
            Some("refused") => match word("reason") {
                Some(reason)
                    if REMOVAL_REASONS.contains(&reason)
                        && other_key.map_or(true, Value::is_string) =>
                {
                    BridgeReply::Refused(Blocked {
                        reason: Some(reason.to_string()),
                        other_key: word("otherKey").map(str::to_string),
                    })
                }
                _ => BridgeReply::Error,
            },
            _ => BridgeReply::Error,
        }
    }
}

/// The route's answer.
enum Answer {
    /// The uninstall ran, or was refused, inside the route op.
    Result(StoreReply),
    /// The copy sits in a bridge bottle.
    Bridge,
}

impl Answer {
    /// `{ result }` or `{ route: 'bridge', bottle }` and nothing else; `None` for any other shape, which must never
    /// reach a bridge removal.
    fn parse(reply: &Value) -> Option<Self> {
        let map = reply.as_object()?;
        if map.len() == 1 {
            return StoreReply::parse(map.get("result")?).map(Answer::Result);
        }
        let bridge = map.len() == 2
            && map.get("route").and_then(Value::as_str) == Some("bridge")
            && map.get("bottle").is_some_and(Value::is_string);
        bridge.then_some(Answer::Bridge)
    }
}

/// Every installed game but this one, each with its title; `None` when the census is unavailable.
fn titled_installs<P: UninstallPorts>(
    ports: &P,
    installs: Option<Vec<KnownInstall>>,
) -> Option<Vec<TitledInstall>> {
    installs.map(|installs| {
        installs
            .into_iter()
            .map(|install| TitledInstall {
                title: ports.known_title(&install.key),
                key: install.key,
                path: install.path,
            })
            .collect()
    })
}

/// The route op over the removal facts, and what its answer means.
pub(super) fn uninstall<P: UninstallPorts>(request: &UninstallRequest, ports: &P) -> RunEnd {
    let Some(roots) = ports.poll_roots(PollSource::Native) else {
        ports.warn("uninstall: the Steam poll roots are not available");
        return RunEnd::Failed;
    };
    let installs = ports.known_installs(Some(&super::self_key(request)));
    let facts = RemovalFacts {
        roots,
        bridge_authoritative: ports.bridge_authoritative(),
        known_installs: titled_installs(ports, installs),
        protected_roots: ports.protected_roots(),
    };
    let answer = ports
        .route_steam(&SteamRouteRequest {
            app_id: request.app_name.clone(),
            facts,
            confirmed: request.confirmed,
        })
        .ok()
        .as_ref()
        .and_then(Answer::parse);
    match answer {
        Some(Answer::Result(reply)) => settle(ports, &reply),
        Some(Answer::Bridge) => uninstall_bridge(request, ports),
        None => {
            ports.warn("uninstall: the Steam uninstall route did not answer");
            RunEnd::Failed
        }
    }
}

/// Removes a bridge game's own per-game bottle and nothing else. A refusal and a failure each tell the user here and end
/// with the one done status; a removed bottle whose observation failed is a failed uninstall.
fn uninstall_bridge<P: UninstallPorts>(request: &UninstallRequest, ports: &P) -> RunEnd {
    // Such an id without a bridge root never reaches an observation: the removal answers its name guard first.
    let Some(roots) = ports
        .poll_roots(PollSource::Bridge)
        .or_else(|| ports.poll_roots(PollSource::Native))
    else {
        ports.warn("uninstall: the Steam poll roots are not available");
        return RunEnd::Failed;
    };
    let self_key = self_key(request);
    let reply = ports.remove_bridge_bottle(&BridgeRequest {
        app_id: request.app_name.clone(),
        removal: BridgeRemoval {
            known_installs: ports.known_installs(Some(&self_key)),
            self_key,
            protected_roots: ports.protected_roots(),
            protected_names: ports.protected_bottle_names(),
        },
        observe: ObserveFacts {
            roots,
            bridge_authoritative: ports.bridge_authoritative(),
        },
        bottle: request.bottle.clone(),
    });
    let reply = match reply {
        Ok(reply) => BridgeReply::parse(&reply),
        Err(rejection) if rejection == OBSERVE_FAILED => {
            ports.warn("uninstall: the bridge uninstall could not observe the removal");
            return RunEnd::Failed;
        }
        // 95.3 WR-02: not a failed removal, so the notice says why and offers no retry over leftover files.
        Err(rejection) if rejection == BUSY => {
            ports.warn("uninstall: another bridge operation holds the title; nothing was removed");
            push_notice(request, ports, "uninstall-refused-installing");
            return RunEnd::Stopped;
        }
        // The notice says to uninstall again, which shows the new list.
        Err(rejection) if rejection == CONTENTS_CHANGED => {
            ports.warn(
                "uninstall: the bridge bottle holds more than was shown; nothing was removed",
            );
            push_notice(request, ports, "uninstall-refused-bottle-contents");
            return RunEnd::Stopped;
        }
        Err(rejection) => {
            let kept = KEPT_BOTTLE_REFUSALS
                .iter()
                .find(|(word, _)| *word == rejection);
            if let Some((_, kind)) = kept {
                ports.warn("uninstall: the game was not removed from its bridge bottle");
                push_notice(request, ports, kind);
                return RunEnd::Stopped;
            }
            BridgeReply::Error
        }
    };
    match reply {
        BridgeReply::Gone => RunEnd::Uninstalled,
        BridgeReply::Refused(blocked) => {
            let title = ports.library_title();
            push_refusal(
                ports,
                request,
                "remove-bottle",
                "refused",
                title.as_deref(),
                blocked,
            );
            RunEnd::Stopped
        }
        BridgeReply::Error => {
            ports.warn("uninstall: the bridge bottle was not removed");
            push_notice(request, ports, "uninstall-failed");
            RunEnd::Stopped
        }
    }
}

/// The `steamRequestNotice` of a bridge uninstall that removed nothing or did not complete.
fn push_notice<P: UninstallPorts>(request: &UninstallRequest, ports: &P, kind: &'static str) {
    ports.push_uninstall_failed(&UninstallFailedNotice {
        app_id: request.app_name.clone(),
        title: ports.library_title().unwrap_or_default(),
        kind,
        seq: ports.next_notice_seq(),
    });
}
