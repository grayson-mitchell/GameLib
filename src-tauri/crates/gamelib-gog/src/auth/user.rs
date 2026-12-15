//! The signed-in user's account: `isLoggedIn`, the stored `userData`, and `GOGUser.getUserDetails` (`gog/user.ts`
//! 240-311, 432-434) in Rust (92-15, T-Q34-01).
//!
//! [`user_details`] reads the account from `users.gog.com` with the token (the credentials a sign-in has just
//! exchanged, or the cached ones) and stores `{userId, username, galaxyUserId}` in the config store. The ids come from
//! the credentials and never from the response body, so a manipulated response cannot redirect the playtime session
//! URL to another user's id. Every failure is a logged line and `None`; the log lines are the TS's. An error carries no
//! URL (the request builder holds it, the error never does), and the response body is never logged.

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Num, Obj};
use serde::Serialize;
use serde_json::Value;

use super::credentials;
use crate::ctx::GogCtx;
use crate::http::{send, users_request, Accept, GogHttpError, BARE_AXIOS_TIMEOUT};
use crate::parse::output;
use crate::stores::{store, GogStore};

/// The token and user id a caller already holds (only `login()`, right after its `gogdl auth --code` exchange), so
/// [`user_details`] spawns no `gogdl auth` of its own. `Debug` is `<redacted>`.
#[derive(Clone)]
pub struct GivenCredentials {
    pub access_token: String,
    pub user_id: String,
}

impl std::fmt::Debug for GivenCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// `UserData`: what `getUserDetails` stores and answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserData {
    pub user_id: String,
    pub username: String,
    pub galaxy_user_id: String,
}

impl UserData {
    /// The object as the TS writes it, in its key order.
    fn to_json(&self) -> Json {
        let mut entries = Obj::new();
        entries.insert_js("userId", Json::Str(self.user_id.clone()));
        entries.insert_js("username", Json::Str(self.username.clone()));
        entries.insert_js("galaxyUserId", Json::Str(self.galaxy_user_id.clone()));
        Json::Obj(entries)
    }
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// JS truthiness of a stored value.
fn truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Num(Num::U(n)) => *n != 0,
        Json::Num(Num::I(n)) => *n != 0,
        Json::Num(Num::F(n)) => *n != 0.0 && !n.is_nan(),
        Json::Str(text) => !text.is_empty(),
        Json::Arr(_) | Json::Obj(_) => true,
    }
}

/// `GOGUser.isLoggedIn`: `configStore.get_nodefault('isLoggedIn') || false`. A store that cannot be opened reads as
/// signed out.
pub fn is_logged_in(ctx: &GogCtx) -> bool {
    store(ctx, GogStore::Config)
        .ok()
        .and_then(|config| config.get("isLoggedIn"))
        .is_some_and(|value| truthy(&value))
}

/// The stored `userData` as JSON, when there is one.
pub fn stored_user_data(ctx: &GogCtx) -> Option<Value> {
    store(ctx, GogStore::Config)
        .ok()?
        .get("userData")
        .map(|stored| stored.to_value())
}

/// What axios's error says, as the TS logged it. The bare-axios requests carry the bound of
/// [`BARE_AXIOS_TIMEOUT`] where the TS had none.
fn axios_text(error: &GogHttpError) -> String {
    match error {
        GogHttpError::Timeout => {
            format!("timeout of {}ms exceeded", BARE_AXIOS_TIMEOUT.as_millis())
        }
        other => other.axios_message(),
    }
}

/// `response.data?.username`: the response body is JSON with a non-empty string `username`, else there is none.
fn username_of(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let parsed = output::json_parse(&text).ok()?;
    match output::property(&parsed, "username") {
        Some(gamelib_knownfix::jsvalue::JsValue::String(name)) if !name.is_empty() => {
            Some(name.clone())
        }
        _ => None,
    }
}

/// `GOGUser.getUserDetails`: `given` is the token and id a sign-in just exchanged; without it the cached credentials
/// are used (which may run `gogdl auth`, bounded by the caller through the abort id of [`credentials::ABORT_ID`]).
/// `None` is every failure, each with its line.
pub async fn user_details(
    ctx: &GogCtx,
    host: &RunnerHost,
    given: Option<&GivenCredentials>,
) -> Option<UserData> {
    if !ctx.launch.engine.is_online() {
        log(
            ctx,
            Level::Error,
            "Unable to login information, Heroic offline",
        );
        return None;
    }
    log(ctx, Level::Info, "Checking if login is valid");
    if !is_logged_in(ctx) {
        log(ctx, Level::Warning, "User is not logged in");
        return None;
    }
    let (token, user_id) = match given {
        Some(given) => (given.access_token.clone(), given.user_id.clone()),
        None => {
            let resolved = credentials::get(ctx, host).await;
            (
                resolved
                    .as_ref()
                    .and_then(|c| c.access_token())
                    .unwrap_or_default()
                    .to_string(),
                resolved
                    .as_ref()
                    .and_then(|c| c.user_id())
                    .unwrap_or_default()
                    .to_string(),
            )
        }
    };
    if token.is_empty() {
        log(
            ctx,
            Level::Error,
            "No credentials, can't get login information",
        );
        return None;
    }
    if user_id.is_empty() {
        log(
            ctx,
            Level::Error,
            "No user_id in credentials, can't get login information",
        );
        return None;
    }

    let request = users_request(&user_id, &token, &ctx.launch.info.app_version);
    let response = match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) => response,
        Err(error) => {
            log(
                ctx,
                Level::Error,
                &format!(
                    "Error getting login information AxiosError: {}",
                    axios_text(&error)
                ),
            );
            return None;
        }
    };
    let Some(username) = username_of(&response.body) else {
        log(
            ctx,
            Level::Error,
            "No username in users.gog.com/users response, not persisting userData",
        );
        return None;
    };

    // T-Q34-01: the ids are the credentials' own, never the response body's.
    let config = store(ctx, GogStore::Config).ok();
    let previous = config
        .as_ref()
        .and_then(|config| config.get("userData"))
        .and_then(|stored| match stored {
            Json::Obj(entries) => entries
                .get("galaxyUserId")
                .and_then(Json::as_str)
                .map(str::to_string),
            _ => None,
        });
    if let Some(previous) = previous.filter(|id| !id.is_empty() && *id != user_id) {
        log(
            ctx,
            Level::Warning,
            &format!(
                "GOG userData.galaxyUserId drifted from a previously stored value -- GOG playtime session URLs are about to change. previous={previous} new={user_id}"
            ),
        );
    }

    let data = UserData {
        galaxy_user_id: user_id.clone(),
        user_id,
        username,
    };
    let saved = config.is_some_and(|config| config.set("userData", data.to_json()).is_ok());
    if !saved {
        log(
            ctx,
            Level::Error,
            "Could not save the username to the config file",
        );
        return None;
    }
    log(ctx, Level::Info, "Saved username to config file");
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_truthiness_of_a_stored_value() {
        assert!(!truthy(&Json::Null));
        assert!(!truthy(&Json::Bool(false)));
        assert!(!truthy(&Json::Str(String::new())));
        assert!(!truthy(&Json::Num(Num::U(0))));
        assert!(truthy(&Json::Bool(true)));
        assert!(truthy(&Json::Str("x".into())));
        assert!(truthy(&Json::Num(Num::I(-1))));
        assert!(truthy(&Json::Arr(Vec::new())));
    }

    #[test]
    fn the_username_is_a_non_empty_string_member_of_a_json_body() {
        assert_eq!(
            username_of(br#"{"username":"Player"}"#).as_deref(),
            Some("Player")
        );
        for body in [
            &br#"{"username":""}"#[..],
            br#"{"username":5}"#,
            br#"{}"#,
            br#"[]"#,
            b"not json",
            b"",
        ] {
            assert_eq!(username_of(body), None, "{body:?}");
        }
    }

    #[test]
    fn user_data_is_written_in_the_ts_key_order_and_given_credentials_are_redacted() {
        let data = UserData {
            user_id: "1".into(),
            username: "n".into(),
            galaxy_user_id: "1".into(),
        };
        let keys: Vec<String> = match data.to_json() {
            Json::Obj(entries) => entries.iter().map(|(k, _)| k.clone()).collect(),
            _ => Vec::new(),
        };
        assert_eq!(keys, ["userId", "username", "galaxyUserId"]);
        let given = GivenCredentials {
            access_token: "tok-PLANTED-5".into(),
            user_id: "1".into(),
        };
        assert_eq!(format!("{given:?}"), "<redacted>");
    }

    #[test]
    fn a_bare_axios_timeout_says_the_bound_it_has() {
        assert_eq!(
            axios_text(&GogHttpError::Timeout),
            "timeout of 30000ms exceeded"
        );
        assert_eq!(axios_text(&GogHttpError::Network), "Network Error");
        assert_eq!(
            axios_text(&GogHttpError::Status(401)),
            "Request failed with status code 401"
        );
    }
}
