//! `isEpicServiceOffline` (`utils.ts`) and its pure decision `checkEpicServiceOffline`
//! (`utils/epicServiceStatus.ts`): whether the Epic status page says Epic, Fortnite or Rocket League is
//! down, so a launch goes offline instead of failing at login.
//!
//! The request is one JSON GET through the engine's [`gamelib_engine::fetch::Fetch`] seam (D-08), so the
//! golden replays the recorded exchanges and no test opens a socket. The app is online when the engine
//! context says so ([`gamelib_engine::ctx::EngineCtx::is_online`], the TS `onlineMonitor.isOnline()`).
//!
//! Prohibition 1: a log line is fixed text. The TS logged the error object (`epic-status-log-fixed-text`
//! in `golden/epic_status/deltas.json`); a request error here is a [`gamelib_engine::fetch::FetchError`]
//! category and nothing else, and the status URL is never in a line.
//!
//! Recorded quirks (D-20, todos filed by 88.1-02), both fixed by quick 261129-21o and each recorded in
//! `golden/epic_status/deltas.json`: the TS counted only the literal status `major` as offline where the
//! status page says `major_outage` (`epic-status-major-outage-is-offline`), and a service the page does not
//! list showed the offline notification and then answered online (`epic-status-absent-component-warns`: now
//! online, no notification, one fixed warning).

use std::time::Duration;

use gamelib_engine::fetch::{FetchError, FetchRequest};
use serde_json::{json, Map, Value};

use crate::ctx::LaunchCtx;

/// The status page the TS asked (`epicStatusApi`).
pub const STATUS_URL: &str = "https://status.epicgames.com/api/v2/components.json";

/// axios's default `Accept`, which the TS sent and the recordings pin.
const ACCEPT: &str = "application/json, text/plain, */*";

/// The shared axios client's timeout (`axiosClient`), connect and body together.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The component statuses that count as offline. The components endpoint's API page
/// (`status.epicgames.com/api/v2`, read 2026-11-29) lists the statuses as `operational`,
/// `degraded_performance`, `partial_outage` and `major_outage`; only `major_outage` is an outage a launch,
/// install or update should stop for. `major` is kept only for the recorded goldens, which drive the offline
/// branch with it; no live response sends it (it is a page-level `status.indicator` word).
pub const OFFLINE_STATUSES: [&str; 2] = ["major_outage", "major"];

/// The services the status page lists that a launch or an install asks about (`type` of the TS).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EpicService {
    #[default]
    EpicGamesStore,
    Fortnite,
    RocketLeague,
}

impl EpicService {
    /// The component name the status page uses, which is also the label the notification shows.
    pub fn name(self) -> &'static str {
        match self {
            EpicService::EpicGamesStore => "Epic Games Store",
            EpicService::Fortnite => "Fortnite",
            EpicService::RocketLeague => "Rocket League",
        }
    }

    /// `None` for anything but the three names, exactly.
    pub fn parse(text: &str) -> Option<EpicService> {
        [
            EpicService::EpicGamesStore,
            EpicService::Fortnite,
            EpicService::RocketLeague,
        ]
        .into_iter()
        .find(|service| service.name() == text)
    }
}

/// Why the status request produced no usable answer, in the vocabulary of the TS `isNetworkLevelFailure`:
/// only a request that went out and got no response at all is "unreachable".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusFailure {
    /// The request went out and no HTTP response came back (DNS, connect, TLS, a reset, a timeout).
    NoResponse,
    /// The request was cancelled.
    Cancelled,
    /// An HTTP response with a non-2xx status.
    Http(u16),
    /// Anything else, as a fixed category word (a body over the cap, an unreadable body).
    Other(&'static str),
}

impl StatusFailure {
    /// `isNetworkLevelFailure`: true only for [`StatusFailure::NoResponse`]. An error that carries an HTTP
    /// response, a cancelled request and a failure raised before sending are all false.
    pub fn is_network_level(&self) -> bool {
        matches!(self, StatusFailure::NoResponse)
    }

    /// The category a log line names: fixed text, never a URL or a transport message.
    fn category(&self) -> String {
        match self {
            StatusFailure::NoResponse => "network".to_string(),
            StatusFailure::Cancelled => "cancelled".to_string(),
            StatusFailure::Http(status) => format!("status({status})"),
            StatusFailure::Other(word) => (*word).to_string(),
        }
    }
}

impl From<FetchError> for StatusFailure {
    fn from(error: FetchError) -> StatusFailure {
        match error {
            FetchError::Network => StatusFailure::NoResponse,
            FetchError::Aborted => StatusFailure::Cancelled,
            FetchError::Status(status) => StatusFailure::Http(status),
            FetchError::TooLarge => StatusFailure::Other("too-large"),
            FetchError::FailedToGetHeaders | FetchError::Io => StatusFailure::Other("io"),
        }
    }
}

/// What the TS decision called back: the notification, the unreachable warning or the error line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Callback {
    /// `deps.notify()`.
    Notify,
    /// `deps.onUnreachable(error)`.
    Unreachable,
    /// `deps.onError(error)`, with the category the fixed-text line names.
    Error(String),
    /// The page lists no component for the asked service. No TS callback corresponds to it: the TS called
    /// `notify`, and Rust logs one fixed warning ([`absent_line`]) instead.
    Absent,
}

/// The one line logged when the status page lists no component for `service`: one of three fixed lines, never
/// the URL and nothing from the response (prohibition 1).
pub fn absent_line(service: EpicService) -> String {
    format!(
        "The Epic status page does not list {}, treating it as online",
        service.name()
    )
}

/// The answer of [`check_epic_service_offline`]: whether Epic is offline and the one callback it made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub offline: bool,
    pub callback: Option<Callback>,
}

/// `checkEpicServiceOffline`: the decision over one fetch outcome, with the notification, the log lines and
/// the request left to the caller. `fetched` is the decoded JSON body (`Null` for a body that was not JSON,
/// which axios hands back as a string and the TS then failed on) or why there was none.
pub fn check_epic_service_offline(
    fetched: Result<&Value, &StatusFailure>,
    service: EpicService,
) -> Check {
    let data = match fetched {
        Ok(data) => data,
        Err(failure) if failure.is_network_level() => {
            return Check {
                offline: true,
                callback: Some(Callback::Unreachable),
            }
        }
        Err(failure) => {
            return Check {
                offline: false,
                callback: Some(Callback::Error(failure.category())),
            }
        }
    };
    match decide(data, service) {
        Some(Decision::Found { offline }) => Check {
            offline,
            callback: offline.then_some(Callback::Notify),
        },
        // The component is not listed: online, no notification, one fixed warning (the TS notified).
        Some(Decision::Absent) => Check {
            offline: false,
            callback: Some(Callback::Absent),
        },
        // `data.components` is not iterable, or a listed entry cannot be destructured: a TypeError.
        None => Check {
            offline: false,
            callback: Some(Callback::Error("unexpected-response".to_string())),
        },
    }
}

enum Decision {
    /// The first component named `service` was found; `offline` is its status being in [`OFFLINE_STATUSES`].
    Found { offline: bool },
    /// No component carries the name.
    Absent,
}

/// The loop over `data.components`: the first entry named `service` decides. `None` is the JS `TypeError`:
/// `data` is not an object with an iterable `components`, or an entry is `null`.
fn decide(data: &Value, service: EpicService) -> Option<Decision> {
    let entries = match data.as_object()?.get("components")? {
        Value::Array(entries) => entries,
        // A string is iterable (by character), and no character is an object named `service`.
        Value::String(_) => return Some(Decision::Absent),
        _ => return None,
    };
    for entry in entries {
        // `const { name, status } = null` throws; any other non-object destructures to `undefined`.
        if entry.is_null() {
            return None;
        }
        let Some(object) = entry.as_object() else {
            continue;
        };
        if object.get("name").and_then(Value::as_str) == Some(service.name()) {
            let offline = object
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| OFFLINE_STATUSES.contains(&status));
            return Some(Decision::Found { offline });
        }
    }
    Some(Decision::Absent)
}

/// One request to the status page, decoded: the JSON body, `Null` when the body is not JSON.
async fn fetch_components(ctx: &LaunchCtx) -> Result<Value, StatusFailure> {
    let request = FetchRequest::get(STATUS_URL)
        .header("Accept", ACCEPT)
        .gamelib_agent(&ctx.engine.app_version)
        .timeout(REQUEST_TIMEOUT);
    let response = ctx
        .engine
        .fetch
        .get(request)
        .await
        .and_then(|response| response.error_for_status())?;
    Ok(serde_json::from_slice(&response.body).unwrap_or(Value::Null))
}

fn log_warn(ctx: &LaunchCtx, line: &str) {
    if let Some(log) = &ctx.engine.log {
        log.warn(line);
    }
}

fn log_error(ctx: &LaunchCtx, line: &str) {
    if let Some(log) = &ctx.engine.log {
        log.error(line);
    }
}

/// `isEpicServiceOffline`: `true` when the app is known to be offline (no request is made), when the page says
/// the service is `major_outage` (or the recorded `major`), or when the page cannot be reached at all. An offline
/// answer from the page shows the notification (`EngineUi::notify`); an HTTP error or an unreadable body
/// answers online with one fixed-text error line. A page that lists no component for `service` answers online
/// with one fixed warning ([`absent_line`]) and no notification.
///
/// "Known to be offline" is [`EngineCtx::known_offline`](gamelib_engine::ctx::EngineCtx::known_offline): inside the
/// online monitor's first probe round its `check-online` is not an answer yet, so the page is asked, and an
/// unreachable page still answers offline. 91.2-32: the Epic library refresh the renderer asks for as it mounts
/// ran in that round and logged `Epic is Offline right now, cannot update game list!` on every boot of an online
/// machine, skipping `legendary list`.
pub async fn epic_service_offline(ctx: &LaunchCtx, service: EpicService) -> bool {
    if ctx.engine.known_offline() {
        return true;
    }
    let fetched = fetch_components(ctx).await;
    let check = check_epic_service_offline(fetched.as_ref(), service);
    match &check.callback {
        None => {}
        Some(Callback::Notify) => notify(ctx, service),
        Some(Callback::Unreachable) => log_warn(
            ctx,
            "Could not reach the Epic status page, treating Epic as offline for this launch/install check",
        ),
        Some(Callback::Absent) => log_warn(ctx, &absent_line(service)),
        Some(Callback::Error(category)) => log_error(
            ctx,
            &format!("Failed to get epic service status with {category}"),
        ),
    }
    check.offline
}

/// The notification: `<type> <epic.offline-notification-title>` and `epic.offline-notification-body`.
fn notify(ctx: &LaunchCtx, service: EpicService) {
    let Some(ui) = &ctx.engine.ui else {
        return;
    };
    let none = Map::<String, Value>::new();
    let title = format!(
        "{} {}",
        service.name(),
        ctx.engine
            .i18n
            .t("epic.offline-notification-title", "offline", &none)
    );
    let body = ctx.engine.i18n.t(
        "epic.offline-notification-body",
        "GameLib will maybe not work probably!",
        &none,
    );
    ui.notify(&title, &body);
}

/// The `launch_epic_service_offline` op's argument: `null` is the default service (`Epic Games Store`),
/// a string is one of the three names, anything else is `None`.
pub(crate) fn service_arg(value: &Value) -> Option<EpicService> {
    match value {
        Value::Null => Some(EpicService::default()),
        Value::String(text) => EpicService::parse(text),
        _ => None,
    }
}

/// The op's reply: a bare boolean.
pub(crate) fn offline_reply(offline: bool) -> Value {
    json!(offline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn components(entries: Value) -> Value {
        json!({ "components": entries })
    }

    fn check(data: &Value, service: EpicService) -> Check {
        check_epic_service_offline(Ok(data), service)
    }

    #[test]
    fn major_outage_and_the_recorded_major_are_offline_and_notify() {
        for status in ["major_outage", "major"] {
            let data = components(json!([{"name": "Epic Games Store", "status": status}]));
            assert_eq!(
                check(&data, EpicService::EpicGamesStore),
                Check {
                    offline: true,
                    callback: Some(Callback::Notify)
                },
                "{status}"
            );
        }
        for status in [
            "operational",
            "degraded_performance",
            "partial_outage",
            "under_maintenance",
            "",
        ] {
            let data = components(json!([{"name": "Epic Games Store", "status": status}]));
            assert_eq!(
                check(&data, EpicService::EpicGamesStore),
                Check {
                    offline: false,
                    callback: None
                },
                "{status}"
            );
        }
    }

    #[test]
    fn a_service_the_page_does_not_list_answers_online_with_the_absent_warning() {
        for data in [
            components(json!([{"name": "Other", "status": "major_outage"}])),
            components(json!([])),
            json!({"components": "text"}),
        ] {
            assert_eq!(
                check(&data, EpicService::EpicGamesStore),
                Check {
                    offline: false,
                    callback: Some(Callback::Absent)
                },
                "{data}"
            );
        }
    }

    #[test]
    fn the_absent_line_names_the_service_and_never_a_url() {
        assert_eq!(
            absent_line(EpicService::Fortnite),
            "The Epic status page does not list Fortnite, treating it as online"
        );
        for service in [
            EpicService::EpicGamesStore,
            EpicService::Fortnite,
            EpicService::RocketLeague,
        ] {
            let line = absent_line(service);
            for word in ["http", "://", "epicgames"] {
                assert!(!line.contains(word), "{line}");
            }
        }
    }

    #[test]
    fn the_service_argument_selects_the_component_and_the_first_one_wins() {
        let data = components(json!([
            {"name": "Epic Games Store", "status": "operational"},
            {"name": "Fortnite", "status": "major"},
            {"name": "Fortnite", "status": "operational"}
        ]));
        assert!(!check(&data, EpicService::EpicGamesStore).offline);
        assert!(check(&data, EpicService::Fortnite).offline);
    }

    #[test]
    fn a_body_without_an_iterable_components_list_is_the_error_answer() {
        for data in [
            json!({}),
            Value::Null,
            json!([]),
            json!({"components": null}),
            json!({"components": {}}),
            json!({"components": 3}),
            json!({"components": [null]}),
        ] {
            assert_eq!(
                check(&data, EpicService::EpicGamesStore),
                Check {
                    offline: false,
                    callback: Some(Callback::Error("unexpected-response".to_string()))
                },
                "{data}"
            );
        }
    }

    #[test]
    fn only_a_request_with_no_response_is_offline() {
        let unreachable =
            check_epic_service_offline(Err(&StatusFailure::NoResponse), Default::default());
        assert_eq!(
            unreachable,
            Check {
                offline: true,
                callback: Some(Callback::Unreachable)
            }
        );
        for failure in [
            StatusFailure::Cancelled,
            StatusFailure::Http(503),
            StatusFailure::Other("io"),
        ] {
            let got = check_epic_service_offline(Err(&failure), Default::default());
            assert!(!got.offline, "{failure:?}");
            assert!(matches!(got.callback, Some(Callback::Error(_))));
        }
        assert!(StatusFailure::from(FetchError::Network).is_network_level());
        assert!(!StatusFailure::from(FetchError::Status(500)).is_network_level());
    }

    #[test]
    fn an_error_line_names_a_category_and_never_a_url() {
        for failure in [
            StatusFailure::Http(503),
            StatusFailure::Cancelled,
            StatusFailure::Other("too-large"),
        ] {
            assert!(!failure.category().contains("http"), "{failure:?}");
        }
        assert_eq!(StatusFailure::Http(503).category(), "status(503)");
    }

    #[test]
    fn the_service_names_round_trip_and_nothing_else_parses() {
        for service in [
            EpicService::EpicGamesStore,
            EpicService::Fortnite,
            EpicService::RocketLeague,
        ] {
            assert_eq!(EpicService::parse(service.name()), Some(service));
        }
        assert_eq!(EpicService::parse("fortnite"), None);
        assert_eq!(service_arg(&Value::Null), Some(EpicService::EpicGamesStore));
        assert_eq!(service_arg(&json!(1)), None);
    }
}
